//! Everything else La Marzocco's cloud offers for the machine: power, the
//! boilers, cleaning, plumb-in, standby, the schedule, and what it reports
//! (status, firmware, Wi-Fi, counters).
//!
//! The machine stays the source of truth (the hub changes power, the coffee
//! temperature, steam and standby over Bluetooth too): this keeps what was
//! last read and when, writes only on a deliberate change, and reads back
//! to confirm. Nothing is pushed from here on its own.

use std::time::Duration;

use pull_store::Machine;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    Pull,
    lamarzocco::{Client, LmError, redact},
    pre_extraction::PreError,
};

/// Settings, schedule and counters change rarely: read them this often
/// (and after a change, and on "Read again"); the dashboard every poll.
pub const DETAILS_EVERY: i64 = 30 * 60;
const CONFIRM: Duration = Duration::from_secs(10);

/// The output of a dashboard widget.
fn widget<'a>(ov: &'a Value, code: &str) -> Option<&'a Value> {
    ov.pointer("/dashboard/widgets")?.as_array()?.iter().find(|w| w["code"] == code).map(|w| &w["output"])
}

fn ms_to_s(v: &Value) -> Value {
    v.as_i64().map(|ms| json!(ms / 1000)).unwrap_or(Value::Null)
}

/// What the dashboard and the details say, cleaned up for the page and the
/// app. `None` without a La Marzocco login or before the first read.
pub fn view(m: &Machine) -> Option<Value> {
    m.lm_username.as_ref()?;
    let ov: Value = serde_json::from_str(m.lm_overview.as_deref()?).ok()?;
    let status = widget(&ov, "CMMachineStatus");
    let coffee = widget(&ov, "CMCoffeeBoiler");
    let steam = widget(&ov, "CMSteamBoilerLevel");
    let backflush = widget(&ov, "CMBackFlush");
    let settings = ov.get("settings").filter(|v| v.is_object());
    let sched = ov.get("scheduling").filter(|v| v.is_object());
    let counter = ov.get("counter").filter(|v| v.is_object());
    let supported = |o: Option<&Value>, k: &str| o.and_then(|o| o.get(k)).and_then(Value::as_bool).unwrap_or(false);
    Some(json!({
        "connected": ov.pointer("/dashboard/connected").and_then(Value::as_bool).unwrap_or(false),
        "status": status.map(|s| json!({
            "status": s["status"],
            "mode": s["mode"],
            "modes": s["availableModes"],
            "brewing_since": ms_to_s(&s["brewingStartTime"]),
            "last_coffee_at": ms_to_s(&s["lastCoffee"]),
            "last_flush_at": ms_to_s(&s["lastFlush"]),
        })),
        "coffee_boiler": coffee.map(|c| json!({
            "status": c["status"],
            "target": c["targetTemperature"],
            "min": c["targetTemperatureMin"],
            "max": c["targetTemperatureMax"],
            "step": c["targetTemperatureStep"],
            "ready_at": ms_to_s(&c["readyStartTime"]),
        })),
        "steam_boiler": steam.map(|s| json!({
            "status": s["status"],
            "enabled": s["enabled"],
            "can_switch": s["enabledSupported"],
            "level": s["targetLevel"],
            "levels": if s["targetLevelSupported"].as_bool().unwrap_or(false) { json!(["Level1", "Level2", "Level3"]) } else { Value::Null },
            "ready_at": ms_to_s(&s["readyStartTime"]),
        })),
        "backflush": backflush.map(|b| json!({ "status": b["status"], "last_started_at": ms_to_s(&b["lastCleaningStartTime"]) })),
        "plumb_in": settings.filter(|s| supported(Some(s), "plumbInSupported")).map(|s| json!({ "on": s["isPlumbedIn"] })),
        "firmware": settings.map(|s| {
            s["actualFirmwares"].as_array().map(|a| a.iter().map(|f| json!({ "part": f["type"], "version": f["buildVersion"], "status": f["status"] })).collect::<Vec<_>>()).unwrap_or_default()
        }),
        "auto_update": settings.map(|s| s["autoUpdate"].clone()),
        "wifi_rssi": settings.map(|s| s["wifiRssi"].clone()),
        "smart_standby": sched.filter(|s| supported(Some(s), "smartStandBySupported")).map(|s| {
            let ss = &s["smartStandBy"];
            json!({ "enabled": ss["enabled"], "minutes": ss["minutes"], "min": ss["minutesMin"], "max": ss["minutesMax"], "after": ss["after"], "afters": ["LastBrewing", "PowerOn"] })
        }),
        "early_start": sched.filter(|s| supported(Some(s), "earlyStartSupported")).map(|s| json!({ "enabled": s["earlyStart"]["enabled"] })),
        "wake_ups": sched.filter(|s| supported(Some(s), "smartWakeUpSleepSupported")).map(|s| {
            let w = &s["smartWakeUpSleep"];
            json!({
                "steam_supported": w["steamBoilerSupported"],
                "schedules": w["schedules"].as_array().map(|a| a.iter().map(|x| json!({
                    "id": x["id"], "enabled": x["enabled"], "on_minute": x["onTimeMinutes"], "off_minute": x["offTimeMinutes"], "steam": x["steamBoiler"], "days": x["days"],
                })).collect::<Vec<_>>()).unwrap_or_default(),
            })
        }),
        "counters": counter.map(|c| json!({ "coffees": c["totalCoffee"], "flushes": c["totalFlush"] })),
        "error": m.lm_error,
        "at": ov["dashboard_at"],
        "details_at": ov["details_at"],
    }))
}

/// Keep only what the page uses from the dashboard (and drop secrets).
fn slim_dashboard(d: &Value) -> Value {
    json!({ "connected": d["connected"], "widgets": d["widgets"] })
}

impl Pull {
    /// Fold a fresh dashboard (and, when due or `details`, the settings,
    /// schedule and counters) into the stored overview.
    pub(crate) async fn update_overview(&self, m: &Machine, client: &Client, serial: &str, dashboard: &Value, details: bool) {
        let mut ov: Map<String, Value> = m.lm_overview.as_deref().and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();
        let now = crate::now();
        let mut fresh = redact(slim_dashboard(dashboard));
        // Away, La Marzocco sends only the status widget: keep the others
        // as last read (shown dimmed), take what it did send.
        if dashboard["connected"].as_bool() == Some(false) {
            let mut widgets: Vec<Value> = ov.get("dashboard").and_then(|d| d["widgets"].as_array().cloned()).unwrap_or_default();
            for w in fresh["widgets"].as_array().cloned().unwrap_or_default() {
                match widgets.iter_mut().find(|x| x["code"] == w["code"]) {
                    Some(x) => *x = w,
                    None => widgets.push(w),
                }
            }
            fresh["widgets"] = Value::Array(widgets);
        }
        ov.insert("dashboard".into(), fresh);
        ov.insert("dashboard_at".into(), json!(now));
        let due = details || ov.get("details_at").and_then(Value::as_i64).is_none_or(|t| now - t >= DETAILS_EVERY);
        // Offline the details answer with what was last known; keep ours.
        if due && dashboard["connected"].as_bool() != Some(false) {
            if let Ok(v) = client.thing(serial, "settings").await {
                let keep = ["actualFirmwares", "autoUpdate", "autoUpdateSupported", "isPlumbedIn", "plumbInSupported", "wifiRssi"];
                ov.insert("settings".into(), redact(Value::Object(keep.iter().filter_map(|k| v.get(*k).map(|x| ((*k).to_owned(), x.clone()))).collect())));
            }
            if let Ok(v) = client.thing(serial, "scheduling").await {
                let keep = ["smartStandBy", "smartStandBySupported", "earlyStart", "earlyStartSupported", "smartWakeUpSleep", "smartWakeUpSleepSupported"];
                ov.insert("scheduling".into(), redact(Value::Object(keep.iter().filter_map(|k| v.get(*k).map(|x| ((*k).to_owned(), x.clone()))).collect())));
            }
            if let Ok(v) = client.thing(serial, "stats/COFFEE_AND_FLUSH_COUNTER/1").await {
                ov.insert("counter".into(), redact(v.get("output").cloned().unwrap_or(Value::Null)));
            }
            ov.insert("details_at".into(), json!(now));
        }
        let ov = Value::Object(ov);
        let last_backflush = widget(&ov, "CMBackFlush").and_then(|b| b["lastCleaningStartTime"].as_i64()).map(|ms| ms / 1000).filter(|t| *t > 1_600_000_000);
        let _ = self.store().set_machine_lm_overview(&m.id, &ov.to_string()).await;
        if let Some(at) = last_backflush {
            self.note_machine_backflush(&m.id, at).await;
        }
    }
}

/// One change on the machine page (or from the app), any subset; applied in
/// this order, each confirmed by reading back.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MachineChange {
    /// On (`BrewingMode`) or standby.
    pub power: Option<bool>,
    pub coffee_target: Option<f64>,
    pub steam: Option<bool>,
    pub steam_level: Option<String>,
    pub plumb_in: Option<bool>,
    pub smart_standby: Option<SmartStandby>,
    pub early_start: Option<bool>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SmartStandby {
    pub enabled: Option<bool>,
    pub minutes: Option<i64>,
    pub after: Option<String>,
}

/// A wake-up/sleep schedule to add.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WakeUp {
    pub on_minute: i64,
    pub off_minute: i64,
    #[serde(default)]
    pub steam: bool,
    pub days: Vec<String>,
}

/// A command, its body, and how the view shows it took.
type Step = (&'static str, Value, Box<dyn Fn(&Value) -> bool + Send + Sync>);

const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

fn bad(msg: impl Into<String>) -> PreError {
    PreError::Invalid("range", msg.into())
}

impl Pull {
    /// The machine, its client and serial, and its current view (read now).
    async fn cloud_ready(&self, machine_id: &str) -> Result<(Machine, std::sync::Arc<Client>, String, Value), PreError> {
        let m = self.store().machine(machine_id).await.map_err(|_| PreError::NotFound)?;
        if m.lm_username.is_none() {
            return Err(PreError::NotConfigured);
        }
        let _ = self.refresh_machine(machine_id, true).await;
        let m = self.store().machine(machine_id).await.map_err(|_| PreError::NotFound)?;
        let v = view(&m).ok_or(PreError::Lm(LmError::Unreachable("nothing read yet".into())))?;
        if !v["connected"].as_bool().unwrap_or(false) {
            return Err(PreError::Lm(LmError::Offline));
        }
        let client = self.lm_client_for(&m).await?;
        let serial = m.lm_serial.clone().unwrap_or_default();
        Ok((m, client, serial, v))
    }

    /// Change machine settings through La Marzocco; answers with the view
    /// once every change shows there.
    pub async fn set_machine_settings(&self, machine_id: &str, c: &MachineChange) -> Result<Value, PreError> {
        let (_, client, serial, v) = self.cloud_ready(machine_id).await?;
        // Check everything first, then send.
        let mut steps: Vec<Step> = Vec::new();
        if let Some(on) = c.power {
            let mode = if on { "BrewingMode" } else { "StandBy" };
            steps.push(("CoffeeMachineChangeMode", json!({ "mode": mode }), Box::new(move |v: &Value| v.pointer("/status/mode") == Some(&json!(mode)))));
        }
        if let Some(t) = c.coffee_target {
            let b = &v["coffee_boiler"];
            let (lo, hi, step) = (b["min"].as_f64().unwrap_or(80.0), b["max"].as_f64().unwrap_or(100.0), b["step"].as_f64().unwrap_or(0.1));
            let steps_n = t / step;
            if b.is_null() || !t.is_finite() || t < lo - 1e-9 || t > hi + 1e-9 || (steps_n - steps_n.round()).abs() > 1e-6 {
                return Err(bad(format!("The coffee temperature must be {lo}–{hi} °C in steps of {step}.")));
            }
            let t = (t * 10.0).round() / 10.0;
            steps.push(("CoffeeMachineSettingCoffeeBoilerTargetTemperature", json!({ "boilerIndex": 1, "targetTemperature": t }), Box::new(move |v: &Value| v.pointer("/coffee_boiler/target").and_then(Value::as_f64).is_some_and(|x| (x - t).abs() < 0.05))));
        }
        if let Some(on) = c.steam {
            if v["steam_boiler"].is_null() || v["steam_boiler"]["can_switch"] == false {
                return Err(bad("This machine's steam boiler can't be switched from here."));
            }
            steps.push(("CoffeeMachineSettingSteamBoilerEnabled", json!({ "boilerIndex": 1, "enabled": on }), Box::new(move |v: &Value| v.pointer("/steam_boiler/enabled") == Some(&json!(on)))));
        }
        if let Some(level) = c.steam_level.clone() {
            if !v["steam_boiler"]["levels"].as_array().is_some_and(|a| a.iter().any(|l| l == level.as_str())) {
                return Err(bad("Steam levels are Level1, Level2 and Level3."));
            }
            let l2 = level.clone();
            steps.push(("CoffeeMachineSettingSteamBoilerTargetLevel", json!({ "boilerIndex": 1, "targetLevel": level }), Box::new(move |v: &Value| v.pointer("/steam_boiler/level") == Some(&json!(l2)))));
        }
        if let Some(on) = c.plumb_in {
            if v["plumb_in"].is_null() {
                return Err(bad("This machine has no plumb-in setting."));
            }
            steps.push(("CoffeeMachineSettingPlumbIn", json!({ "enabled": on }), Box::new(move |v: &Value| v.pointer("/plumb_in/on") == Some(&json!(on)))));
        }
        if let Some(ss) = &c.smart_standby {
            let cur = &v["smart_standby"];
            if cur.is_null() {
                return Err(bad("This machine has no smart standby."));
            }
            let enabled = ss.enabled.unwrap_or(cur["enabled"].as_bool().unwrap_or(false));
            let minutes = ss.minutes.unwrap_or(cur["minutes"].as_i64().unwrap_or(30));
            let after = ss.after.clone().unwrap_or_else(|| cur["after"].as_str().unwrap_or("LastBrewing").to_owned());
            let (lo, hi) = (cur["min"].as_i64().unwrap_or(1), cur["max"].as_i64().unwrap_or(240));
            if !(lo..=hi).contains(&minutes) {
                return Err(bad(format!("Standby after {lo}–{hi} minutes.")));
            }
            if !["LastBrewing", "PowerOn"].contains(&after.as_str()) {
                return Err(bad("Standby counts from LastBrewing or PowerOn."));
            }
            let a2 = after.clone();
            steps.push((
                "CoffeeMachineSettingSmartStandBy",
                json!({ "enabled": enabled, "minutes": minutes, "after": after }),
                Box::new(move |v: &Value| v.pointer("/smart_standby/enabled") == Some(&json!(enabled)) && v.pointer("/smart_standby/minutes") == Some(&json!(minutes)) && v.pointer("/smart_standby/after") == Some(&json!(a2))),
            ));
        }
        if let Some(on) = c.early_start {
            if v["early_start"].is_null() {
                return Err(bad("This machine has no early start."));
            }
            steps.push(("CoffeeMachineSettingEarlyStart", json!({ "enabled": on }), Box::new(move |v: &Value| v.pointer("/early_start/enabled") == Some(&json!(on)))));
        }
        for (name, body, ok) in steps {
            client.command(&serial, name, body).await?;
            self.confirm_view(machine_id, ok).await?;
        }
        self.machine_view(machine_id).await
    }

    /// Start a backflush: the machine must be on; La Marzocco accepting the
    /// command is the answer (the cleaning takes minutes).
    pub async fn start_backflush(&self, machine_id: &str) -> Result<Value, PreError> {
        let (_, client, serial, v) = self.cloud_ready(machine_id).await?;
        if v["backflush"].is_null() {
            return Err(bad("This machine has no backflush program."));
        }
        client.command(&serial, "CoffeeMachineBackFlushStartCleaning", json!({ "enabled": true })).await?;
        let _ = self.refresh_machine(machine_id, false).await;
        self.machine_view(machine_id).await
    }

    pub async fn add_wake_up(&self, machine_id: &str, w: &WakeUp) -> Result<Value, PreError> {
        let (_, client, serial, v) = self.cloud_ready(machine_id).await?;
        if v["wake_ups"].is_null() {
            return Err(bad("This machine has no wake-up schedule."));
        }
        if !(0..1440).contains(&w.on_minute) || !(0..1440).contains(&w.off_minute) {
            return Err(bad("Times are minutes after midnight, 0–1439."));
        }
        if w.days.is_empty() || w.days.iter().any(|d| !DAYS.contains(&d.as_str())) {
            return Err(bad("Pick at least one day (Monday … Sunday)."));
        }
        let before = v["wake_ups"]["schedules"].as_array().map(Vec::len).unwrap_or(0);
        client.command(&serial, "CoffeeMachineSettingWakeUpSchedule", json!({ "enabled": true, "onTimeMinutes": w.on_minute, "offTimeMinutes": w.off_minute, "steamBoiler": w.steam, "days": w.days })).await?;
        self.confirm_view(machine_id, move |v: &Value| v.pointer("/wake_ups/schedules").and_then(Value::as_array).is_some_and(|a| a.len() > before)).await?;
        self.machine_view(machine_id).await
    }

    pub async fn delete_wake_up(&self, machine_id: &str, schedule_id: &str) -> Result<Value, PreError> {
        let (_, client, serial, _) = self.cloud_ready(machine_id).await?;
        client.command(&serial, "CoffeeMachineDeleteWakeUpSchedule", json!({ "id": schedule_id })).await?;
        let id = schedule_id.to_owned();
        self.confirm_view(machine_id, move |v: &Value| !v.pointer("/wake_ups/schedules").and_then(Value::as_array).is_some_and(|a| a.iter().any(|s| s["id"] == id.as_str()))).await?;
        self.machine_view(machine_id).await
    }

    /// The view as stored now.
    pub async fn machine_view(&self, machine_id: &str) -> Result<Value, PreError> {
        let m = self.store().machine(machine_id).await.map_err(|_| PreError::NotFound)?;
        Ok(view(&m).unwrap_or(Value::Null))
    }

    /// Read again (details too) until `ok` holds, for up to 10 s.
    async fn confirm_view(&self, machine_id: &str, ok: impl Fn(&Value) -> bool) -> Result<(), PreError> {
        let until = tokio::time::Instant::now() + CONFIRM;
        loop {
            let _ = self.refresh_machine(machine_id, true).await;
            if self.machine_view(machine_id).await.is_ok_and(|v| ok(&v)) {
                return Ok(());
            }
            if tokio::time::Instant::now() >= until {
                return Err(PreError::Lm(LmError::Timeout));
            }
            tokio::time::sleep(Duration::from_millis(1000)).await;
        }
    }
}
