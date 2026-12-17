//! The hub API's use cases (contract: pull-hub/docs/hub-api.md).

use pull_domain::{is_id, rules, shot::hub_source_ended};
use pull_store::{Created, NewBrew};
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::{Device, Error, Event, Pull, Result, now};

#[derive(Debug, Clone, Serialize)]
pub struct HubState {
    pub version: String,
    pub server_time: i64,
    pub tz_offset_s: i64,
    pub tz: String,
    pub beans: Vec<StateBean>,
    pub pick: Option<StatePick>,
    /// The machine this hub controls, with its BLE token (null without one).
    pub machine: Option<StateMachine>,
    /// "Get logs" pressed at (unix s): upload them (POST /hub/logs) if newer
    /// than the last request answered. Null when nothing is asked.
    pub logs_wanted: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StateBean {
    pub id: String,
    pub name: String,
    /// The line under the name: the bag's own, else "country, process".
    pub origin: String,
    /// Decaf: the hub may mark it. Today's firmware ignores it.
    pub decaffeinated: bool,
    pub target_g: i64,
    pub added_at: i64,
    pub last_pulled_at: Option<i64>,
    pub image: Option<String>,
    /// YYYY-MM-DD, or null.
    pub roast_date: Option<String>,
    /// light, medium, dark, or null (no window).
    pub roast_level: Option<String>,
    /// The espresso window in days after roasting, `[from, to]` inclusive:
    /// the bag's own, else its degree's from Settings, moved on by the days
    /// the bag spent in the freezer; null without either. The hub counts
    /// days in its own time zone.
    pub rest_days: Option<[i64; 2]>,
    /// The bag's latest shot (any source, not deleted), 0.1 s; null without one.
    pub last_shot_ds: Option<i64>,
}

#[derive(Clone, Serialize)]
pub struct StateMachine {
    pub id: String,
    pub name: String,
    pub model: String,
    pub serial: String,
    /// Secret; the hub keeps a copy and never sends it back.
    pub ble_token: Option<String>,
    /// Pre-brewing / pre-infusion through La Marzocco's cloud; null
    /// without a La Marzocco login (see `pre_extraction::view`).
    pub pre_extraction: Option<Value>,
    /// When a backflush is due (crate::care); kinds without an interval left out.
    pub care: crate::CareState,
}

impl std::fmt::Debug for StateMachine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StateMachine").field("id", &self.id).field("name", &self.name).field("ble_token", &self.ble_token.as_ref().map(|_| "<set>")).finish()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct StatePick {
    pub bean_id: String,
    pub at: Option<i64>,
}

/// A validated `POST /hub/shots` body.
#[derive(Debug, Clone)]
pub struct HubShot(NewBrew);

/// What `POST /hub/shots` answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShotOutcome {
    Created { id: String, bean_missing: bool },
    Again { id: String },
}

fn int(b: &Map<String, Value>, name: &str, optional: bool) -> Result<Option<i64>> {
    match b.get(name) {
        None | Some(Value::Null) if optional => Ok(None),
        None | Some(Value::Null) => Err(Error::Invalid(format!("{name} is required."))),
        Some(Value::Number(n)) => match n.as_i64() {
            Some(v) if v >= 0 && n.is_i64() => Ok(Some(v)),
            _ => Err(Error::Invalid(format!("{name} must be a non-negative integer."))),
        },
        Some(_) => Err(Error::Invalid(format!("{name} must be a non-negative integer."))),
    }
}

fn opt_str<'a>(b: &'a Map<String, Value>, name: &str) -> Result<Option<&'a str>> {
    match b.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(_) => Err(Error::Invalid(format!("{name} must be a string."))),
    }
}

impl HubShot {
    pub fn parse(device: &Device, body: &Value) -> Result<HubShot> {
        let b = body.as_object().ok_or_else(|| Error::Invalid("body must be a JSON object.".into()))?;
        let id = match b.get("id") {
            Some(Value::String(s)) if is_id(s) => s.clone(),
            _ => return Err(Error::Invalid("id must be 15 characters [a-z0-9].".into())),
        };
        let (source, ended) = hub_source_ended(opt_str(b, "source")?, opt_str(b, "ended")?, opt_str(b, "stopped_by")?)?;
        let bean_id = match b.get("bean_id") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => Some(s.clone()),
            Some(_) => return Err(Error::Invalid("bean_id must be a string or null.".into())),
        };
        Ok(HubShot(NewBrew {
            // The hub's assigned machine (Store::machine_for_new).
            machine_id: None,
            id,
            device_id: Some(device.id.clone()),
            started_at: int(b, "started_at", true)?,
            duration_ds: int(b, "duration_ds", false)?.unwrap_or(0),
            yield_dg: int(b, "yield_dg", true)?,
            target_g: int(b, "target_g", true)?,
            bean_id,
            source,
            ended,
            rating: None,
            grind: None,
            dose_dg: None,
            note: None,
            // A bad pre_brew is dropped, never the shot (a 400 would make
            // the hub's queue throw the shot away).
            pre_brew: pull_domain::shot::pre_brew(b.get("pre_brew")).unwrap_or_else(|why| {
                tracing::warn!("shot {}: pre_brew ignored: {why}", b.get("id").and_then(serde_json::Value::as_str).unwrap_or("?"));
                None
            }),
            // Likewise the boiler reading: dropped if odd, never the shot.
            boiler: pull_domain::shot::boiler(b.get("boiler")).unwrap_or_else(|why| {
                tracing::warn!("shot {}: boiler ignored: {why}", b.get("id").and_then(serde_json::Value::as_str).unwrap_or("?"));
                None
            }),
        }))
    }
}

/// What a hub says about its power on `GET /hub/state` (`X-Battery`,
/// `X-Power`). Odd values are dropped here, never the request.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HubBattery<'a> {
    pub percent: Option<u8>,
    pub power: Option<&'a str>,
}

impl<'a> HubBattery<'a> {
    pub fn parse(battery: Option<&str>, power: Option<&'a str>) -> Self {
        let percent = battery.and_then(|b| b.trim().parse::<u8>().ok()).filter(|p| *p <= 100);
        let power = power.map(str::trim).filter(|p| matches!(*p, "battery" | "charging" | "charged"));
        HubBattery { percent, power }
    }
}

impl Pull {
    /// `GET /hub/state`: also stores the firmware version and the battery
    /// report, and marks the pick seen.
    pub async fn hub_state(&self, hub: &Device, firmware: Option<&str>, battery: HubBattery<'_>) -> Result<HubState> {
        self.store().touch_device(&hub.id, firmware.map(|f| &f[..f.len().min(40)])).await?;
        self.store().set_hub_battery(&hub.id, battery.percent, battery.power).await?;
        let mut st = self.hub_state_body(&hub.id).await?;
        if st.pick.is_some() && self.store().mark_pick_seen(&hub.id).await? {
            self.emit(Event::PickSeen(hub.id.clone()));
        }
        st.server_time = now();
        Ok(st)
    }

    /// The state without side effects (also used by `/hub/events` for the version).
    pub async fn hub_state_body(&self, hub_id: &str) -> Result<HubState> {
        let hub = self.store().hub(hub_id).await?;
        let mut beans = self.store().beans(Some(false)).await?;
        // The hub's day: bags in the freezer stay off it, and the days a
        // thawed bag spent there move its window on.
        let today = match pull_domain::tz::Tz::parse(&hub.tz) {
            Some(tz) => tz.day(now()),
            None => self.local_tz().await.day(now()),
        };
        beans.retain(|b| !b.frozen(today));
        // The hub is espresso: bags roasted for filter only stay off it
        // (espresso, omni and untyped ones are shown, as in the app's Pull).
        beans.retain(|b| b.row.roasting_type.as_deref() != Some("filter"));
        // The hub's carousel expects PocketBase's order: oldest first.
        beans.sort_by(|a, b| a.row.created_at.cmp(&b.row.created_at).then(a.row.id.cmp(&b.row.id)));
        let beans: Vec<StateBean> = beans
            .into_iter()
            .map(|b| StateBean {
                rest_days: b.rest_window.map(|w| {
                    let frozen = b.frozen_days(today);
                    [w.from + frozen, w.to + frozen]
                }),
                image: b.cutout_sha.as_ref().map(|sha| format!("/hub/beans/{}/image?v={}", b.row.id, &sha[..12])),
                origin: b.row.origin_line(),
                decaffeinated: b.row.decaffeinated,
                id: b.row.id,
                name: b.row.name,
                target_g: b.row.target_g,
                added_at: b.row.created_at,
                last_pulled_at: b.last_pulled_at,
                last_shot_ds: b.last_shot_ds,
                roast_date: b.row.roast_date,
                roast_level: b.row.roast_level,
            })
            .collect();
        let pick = hub.pick_bean_id.clone().map(|bean_id| StatePick { bean_id, at: hub.pick_at });
        let machine = match self.hub_machine(hub.machine_id.as_deref()).await? {
            Some(m) => {
                let pre_extraction = crate::pre_extraction::view(&m);
                let care = self.care_state(&m).await?;
                Some(StateMachine { id: m.id, name: m.name, model: m.model, serial: m.serial, ble_token: m.ble_token, pre_extraction, care })
            }
            None => None,
        };
        let mut st = HubState { version: String::new(), server_time: 0, tz_offset_s: hub.tz_offset_s, tz: hub.tz, beans, pick, machine, logs_wanted: hub.logs_wanted };
        let mut v = serde_json::to_value(&st).map_err(|e| Error::Internal(e.to_string()))?;
        if let Some(o) = v.as_object_mut() {
            o.remove("version");
            o.remove("server_time");
            // When La Marzocco was last read is not a change.
            if let Some(pe) = o.get_mut("machine").and_then(|m| m.get_mut("pre_extraction")).and_then(Value::as_object_mut) {
                pe.remove("at");
            }
        }
        st.version = rules::state_version(&v);
        Ok(st)
    }

    pub async fn hub_create_shot(&self, shot: HubShot) -> Result<ShotOutcome> {
        let id = shot.0.id.clone();
        match self.store().create_brew(&shot.0).await? {
            Created::New { bean_missing } => {
                self.emit(Event::ShotCreated(id.clone()));
                self.expire_picks().await;
                Ok(ShotOutcome::Created { id, bean_missing })
            }
            Created::Again => Ok(ShotOutcome::Again { id }),
        }
    }

    /// `PATCH /hub/shots/{id}`: `bean_id` and/or `yield_dg`. Returns `bean_missing`.
    pub async fn hub_patch_shot(&self, hub: &Device, id: &str, body: &Value) -> Result<bool> {
        let b = body.as_object().ok_or_else(|| Error::Invalid("body must be a JSON object.".into()))?;
        let bean = match b.get("bean_id") {
            None => None,
            Some(Value::Null) => Some(None),
            Some(Value::String(s)) => Some(Some(s.clone())),
            Some(_) => return Err(Error::Invalid("bean_id must be a string or null.".into())),
        };
        let yield_dg = if b.contains_key("yield_dg") { int(b, "yield_dg", false)? } else { None };
        let missing = self.store().hub_patch(&hub.id, id, bean, yield_dg).await?;
        self.emit(Event::ShotChanged(id.to_owned()));
        // The done screen's bean swipe can give a beanless shot its bag.
        self.expire_picks().await;
        Ok(missing)
    }

    /// `PUT /hub/pick` (next hub release): the hub's swipe; last change wins.
    pub async fn hub_put_pick(&self, hub: &Device, body: &Value) -> Result<Value> {
        let b = body.as_object().ok_or_else(|| Error::Invalid("body must be a JSON object.".into()))?;
        let bean = match b.get("bean_id") {
            Some(Value::String(s)) => Some(s.as_str()),
            Some(Value::Null) => None,
            _ => return Err(Error::Invalid("bean_id must be a string or null.".into())),
        };
        let at = int(b, "at", true)?.unwrap_or_else(now);
        if let Some(bean) = bean
            && !self.store().bean_exists(bean).await?
        {
            return Err(Error::NotFound);
        }
        let applied = self.store().set_pick(&hub.id, bean, at, Some(&hub.id)).await?;
        if applied {
            self.emit(Event::PickChanged(hub.id.clone()));
            // A swipe from its queue can be older than a shot since.
            self.expire_picks().await;
        }
        let h = self.store().hub(&hub.id).await?;
        Ok(json!({ "applied": applied, "pick": h.pick_bean_id.map(|id| json!({ "bean_id": id, "at": h.pick_at })) }))
    }
}

/// Largest log upload.
pub const MAX_LOG: usize = 64 * 1024;
/// Uploads per hub per hour.
const LOGS_PER_HOUR: i64 = 30;

impl Pull {
    /// `POST /hub/logs`: store the text (secrets this server knows blanked
    /// out). `reason`: `request` (answers "Get logs") or `crash`.
    pub async fn hub_upload_log(&self, hub: &Device, reason: &str, build: Option<i64>, uptime_ms: Option<i64>, body: &[u8]) -> Result<String> {
        // request, crash, soak, …: a short lowercase word, shown as-is.
        let ok = reason.len() <= 24 && reason.starts_with(|c: char| c.is_ascii_lowercase()) && reason.chars().all(|c| c.is_ascii_lowercase() || c == '-');
        if !ok {
            return Err(Error::Invalid("X-Pull-Reason must match [a-z][a-z-]{0,23} (request, crash, soak, …).".into()));
        }
        if body.len() > MAX_LOG {
            return Err(Error::Invalid("Logs are 64 KB at most.".into()));
        }
        let t = now();
        let allowed = self.0.log_uploads.lock().map(|mut m| {
            let v = m.entry(hub.id.clone()).or_default();
            v.retain(|at| t - at < 3600);
            let ok = (v.len() as i64) < LOGS_PER_HOUR;
            if ok {
                v.push(t);
            }
            ok
        });
        if !allowed.unwrap_or(true) {
            return Err(Error::Conflict("Too many log uploads; try again in an hour.".into()));
        }
        let mut text = String::from_utf8_lossy(body).into_owned();
        // A safety net: the hub keeps secrets out, but a BLE token must never be stored.
        for m in self.store().machines().await? {
            if let Some(t) = m.ble_token.filter(|t| text.contains(t.as_str())) {
                text = text.replace(&t, "<ble token removed>");
                tracing::warn!(hub = %hub.name, "hub logs: a BLE token was in the text; removed");
            }
        }
        let id = self.store().add_hub_log(&hub.id, reason, build, uptime_ms, &text).await?;
        tracing::info!(hub = %hub.name, reason, bytes = text.len(), "hub logs received");
        self.emit(Event::HubLogs(hub.id.clone()));
        Ok(id)
    }

    /// "Get logs": the hub uploads at its next state fetch (it fetches when awake).
    pub async fn want_hub_logs(&self, hub_id: &str) -> Result<()> {
        self.store().want_hub_logs(hub_id, Some(now())).await?;
        self.emit(Event::HubLogs(hub_id.to_owned()));
        Ok(())
    }
}
