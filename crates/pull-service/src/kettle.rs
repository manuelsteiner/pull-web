//! Smart kettles: today the Fellow Stagg EKG Pro, through the command page
//! its firmware serves on the LAN (`http://<address>/cli?cmd=…`, no login).
//! HTTP devices go through pull-web (as the Micra's cloud does); the app,
//! the watch and the web only ever talk to pull-web.
//!
//! Only these commands are ever sent: `state`, `prts` (read), `setsetting`
//! for the settings below, `setaltitudem`, `setunitsc`/`setunitsf`,
//! `setstate S_Heat`/`S_Off`, and the dial steps `w`/`q`. The page also
//! offers reset, Wi-Fi erase and firmware flashing; those stay untouched.
//!
//! What the kettle taught us (21 Dec 2026, firmware 1.1.75SSP):
//! - `state` gives `mode=` (S_Off, S_StartupToTempr, S_Heat, S_Hold,
//!   S_Standby), `tempr=` (the water now; `nan` off the base) and
//!   `temprT=` (the target). Lifted off the base reads S_Standby + nan.
//! - The reading lags the water by several degrees, so "ready" is the
//!   kettle's own S_Hold, never a comparison of temperatures.
//! - `setsetting settempr N` takes whole °F whatever the units. Exact half
//!   degrees only come from the dial (`w`/`q`, 0.5 °C a step), and the dial
//!   only counts while the kettle heats or holds. So a target is written
//!   in °F at once and nudged onto the half degree once it heats, one step
//!   at a time, reading the target back after each.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use serde::Serialize;

use crate::{Error, Pull, Result};

/// What the kettle is doing, for the chip and the settings page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KettleState {
    Off,
    /// Switched on, getting to temperature.
    Heating,
    /// At the target and holding it.
    Ready,
    /// Off the base (no temperature).
    Lifted,
    /// Not answering.
    Offline,
    /// A mode we haven't seen yet (see `mode`).
    Other,
}

impl KettleState {
    pub fn label(self) -> &'static str {
        match self {
            KettleState::Off => "Off",
            KettleState::Heating => "Heating",
            KettleState::Ready => "Ready",
            KettleState::Lifted => "Off the base",
            KettleState::Offline => "Not reachable",
            KettleState::Other => "On",
        }
    }
}

/// The kettle's own settings (`prts`).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct KettleSettings {
    /// Minutes it holds the temperature (0: off).
    pub hold_min: i64,
    /// Chime volume 0–10 (0: off).
    pub chime: i64,
    pub pre_boil: bool,
    pub altitude_m: i64,
    /// Display in °C (else °F).
    pub celsius: bool,
    /// 0 off, 1 digital, 2 analog.
    pub clock_mode: i64,
}

/// A change to the settings; `None` leaves one as it is.
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct KettleSettingsPatch {
    pub hold_min: Option<i64>,
    pub chime: Option<i64>,
    pub pre_boil: Option<bool>,
    pub altitude_m: Option<i64>,
    pub celsius: Option<bool>,
    pub clock_mode: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KettleStatus {
    pub state: KettleState,
    /// The raw mode (`S_Heat`…), for the curious and for modes we don't know.
    pub mode: Option<String>,
    /// The water now, °C (None off the base or offline).
    pub temp_c: Option<f64>,
    /// The target, °C.
    pub target_c: Option<f64>,
    /// A target asked for that the kettle doesn't show exactly yet (it is
    /// put on the half degree once the kettle heats).
    pub pending_target_c: Option<f64>,
    /// When this was read (unix s).
    pub at: i64,
    pub error: Option<String>,
}

impl KettleStatus {
    fn offline(error: String) -> KettleStatus {
        KettleStatus { state: KettleState::Offline, mode: None, temp_c: None, target_c: None, pending_target_c: None, at: crate::now(), error: Some(error) }
    }
}

/// `key=value` lines from a command's reply (the page wraps them in a form
/// and log lines).
fn field<'a>(body: &'a str, key: &str) -> Option<&'a str> {
    body.lines().find_map(|l| l.trim().strip_prefix(key)?.strip_prefix('=').map(str::trim))
}

/// "88.157149 C" → °C (a reading in °F is converted; `nan` is None).
fn temp(v: &str) -> Option<f64> {
    let mut it = v.split_whitespace();
    let n: f64 = it.next()?.parse().ok()?;
    if !n.is_finite() {
        return None;
    }
    Some(match it.next() {
        Some("F") => (n - 32.0) / 1.8,
        _ => n,
    })
}

/// Parse a `state` reply.
pub fn parse_state(body: &str) -> Option<KettleStatus> {
    let mode = field(body, "mode")?.to_owned();
    let temp_c = field(body, "tempr").and_then(temp);
    let target_c = field(body, "temprT").and_then(temp);
    let state = match mode.as_str() {
        "S_Off" => KettleState::Off,
        "S_Heat" | "S_StartupToTempr" => KettleState::Heating,
        "S_Hold" => KettleState::Ready,
        "S_Standby" if temp_c.is_none() => KettleState::Lifted,
        _ => KettleState::Other,
    };
    Some(KettleStatus { state, mode: Some(mode), temp_c, target_c, pending_target_c: None, at: crate::now(), error: None })
}

/// Parse a `prts` reply (`st: hold=30` lines).
pub fn parse_settings(body: &str) -> Option<KettleSettings> {
    let get = |k: &str| -> Option<i64> {
        body.lines().find_map(|l| l.trim().strip_prefix("st:")?.trim().strip_prefix(k)?.strip_prefix('=')?.split_whitespace().next()?.parse().ok())
    };
    Some(KettleSettings {
        hold_min: get("hold")?,
        chime: get("chime").unwrap_or(0),
        pre_boil: get("boil").unwrap_or(0) != 0,
        altitude_m: get("altitude").unwrap_or(0),
        celsius: get("units").unwrap_or(1) != 0,
        clock_mode: get("clockmode").unwrap_or(0),
    })
}

/// °C to the whole °F `setsetting settempr` takes.
pub fn whole_f(c: f64) -> i64 {
    (c * 1.8 + 32.0).round() as i64
}

/// Targets: 40–100 °C in half degrees.
pub fn check_target(c: f64) -> Result<f64> {
    if !(40.0..=100.0).contains(&c) {
        return Err(Error::Invalid("The kettle's temperature is 40 to 100 °C.".into()));
    }
    Ok((c * 2.0).round() / 2.0)
}

/// Close enough to call a target set (the kettle reports half degrees).
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.2
}

/// Per kettle: one command at a time, the last reading, and a target the
/// kettle doesn't show exactly yet.
#[derive(Default)]
pub(crate) struct Kettles {
    locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    last: Mutex<HashMap<String, (Instant, KettleStatus)>>,
    pending: Mutex<HashMap<String, f64>>,
}

/// Readings younger than this are served from memory (each request to the
/// kettle takes about a second).
const FRESH: Duration = Duration::from_millis(1500);

fn client() -> &'static reqwest::Client {
    static C: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    C.get_or_init(|| reqwest::Client::builder().timeout(Duration::from_secs(4)).no_proxy().build().expect("client"))
}

async fn command(address: &str, cmd: &str) -> std::result::Result<String, String> {
    let url = format!("http://{address}/cli?cmd={}", cmd.split(' ').map(|w| urlencode(w)).collect::<Vec<_>>().join("+"));
    let res = client().get(&url).send().await.map_err(|e| if e.is_timeout() { "No answer from the kettle.".to_owned() } else { format!("Can't reach the kettle at {address}.") })?;
    if !res.status().is_success() {
        return Err(format!("The kettle answered {}.", res.status()));
    }
    let body = res.text().await.map_err(|_| "The kettle's answer was cut off.".to_owned())?;
    if !body.contains(&format!("command '{}' ret 0", cmd.split(' ').next().unwrap_or(""))) {
        return Err("The kettle didn't take the command.".into());
    }
    Ok(body)
}

fn urlencode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-') { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

impl Pull {
    async fn smart_kettle(&self, id: &str) -> Result<pull_store::Kettle> {
        let k = self.0.store.kettle(id).await?;
        if !k.smart() {
            return Err(Error::Invalid(format!("{} isn't a smart kettle.", k.name)));
        }
        Ok(k)
    }

    fn kettle_lock(&self, id: &str) -> Arc<tokio::sync::Mutex<()>> {
        self.0.kettles.locks.lock().expect("lock").entry(id.to_owned()).or_default().clone()
    }

    fn pending_target(&self, id: &str) -> Option<f64> {
        self.0.kettles.pending.lock().expect("lock").get(id).copied()
    }

    fn remember(&self, id: &str, mut s: KettleStatus) -> KettleStatus {
        s.pending_target_c = self.pending_target(id);
        self.0.kettles.last.lock().expect("lock").insert(id.to_owned(), (Instant::now(), s.clone()));
        s
    }

    /// Read `state` (the caller holds the lock).
    async fn read_state(&self, address: &str) -> KettleStatus {
        match command(address, "state").await {
            Ok(body) => parse_state(&body).unwrap_or_else(|| KettleStatus::offline("The kettle's answer had no state.".into())),
            Err(e) => KettleStatus::offline(e),
        }
    }

    /// While it heats or holds, step the dial onto a pending target, one
    /// step at a time, reading the target back after each; give up after a
    /// few steps or a step that didn't move it the right way.
    async fn settle_target(&self, id: &str, address: &str, mut s: KettleStatus) -> KettleStatus {
        let Some(want) = self.pending_target(id) else {
            return s;
        };
        for _ in 0..8 {
            let Some(have) = s.target_c else { break };
            if same(have, want) {
                self.0.kettles.pending.lock().expect("lock").remove(id);
                return s;
            }
            if !matches!(s.state, KettleState::Heating | KettleState::Ready) {
                return s;
            }
            let up = want > have;
            if command(address, if up { "w" } else { "q" }).await.is_err() {
                return s;
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
            let next = self.read_state(address).await;
            let moved = match next.target_c {
                Some(t) => if up { t > have } else { t < have },
                None => false,
            };
            s = next;
            if !moved {
                tracing::warn!(kettle = id, want, have, "kettle dial step didn't move the target; stopping");
                self.0.kettles.pending.lock().expect("lock").remove(id);
                return s;
            }
        }
        if s.target_c.is_some_and(|t| same(t, want)) {
            self.0.kettles.pending.lock().expect("lock").remove(id);
        }
        s
    }

    /// The kettle now (a reading at most 1.5 s old). A target waiting for
    /// the half degree is put there once the kettle heats.
    pub async fn kettle_status(&self, id: &str) -> Result<KettleStatus> {
        let k = self.smart_kettle(id).await?;
        if let Some((t, s)) = self.0.kettles.last.lock().expect("lock").get(id)
            && t.elapsed() < FRESH
        {
            return Ok(s.clone());
        }
        let lock = self.kettle_lock(id);
        let _g = lock.lock().await;
        if let Some((t, s)) = self.0.kettles.last.lock().expect("lock").get(id)
            && t.elapsed() < FRESH
        {
            return Ok(s.clone());
        }
        let s = self.read_state(&k.address).await;
        let s = self.settle_target(id, &k.address, s).await;
        Ok(self.remember(id, s))
    }

    /// Set the target (40–100 °C, half degrees): whole °F at once, the half
    /// degree once the kettle heats (now, if it already does).
    pub async fn kettle_set_target(&self, id: &str, c: f64) -> Result<KettleStatus> {
        let k = self.smart_kettle(id).await?;
        let c = check_target(c)?;
        let lock = self.kettle_lock(id);
        let _g = lock.lock().await;
        command(&k.address, &format!("setsetting settempr {}", whole_f(c))).await.map_err(Error::Conflict)?;
        self.0.kettles.pending.lock().expect("lock").insert(id.to_owned(), c);
        tokio::time::sleep(Duration::from_millis(300)).await;
        let s = self.read_state(&k.address).await;
        let s = self.settle_target(id, &k.address, s).await;
        Ok(self.remember(id, s))
    }

    /// Switch heating on (only ever on a person's tap) or off.
    pub async fn kettle_power(&self, id: &str, on: bool) -> Result<KettleStatus> {
        let k = self.smart_kettle(id).await?;
        let lock = self.kettle_lock(id);
        let _g = lock.lock().await;
        command(&k.address, if on { "setstate S_Heat" } else { "setstate S_Off" }).await.map_err(Error::Conflict)?;
        tokio::time::sleep(Duration::from_millis(500)).await;
        let s = self.read_state(&k.address).await;
        let s = self.settle_target(id, &k.address, s).await;
        Ok(self.remember(id, s))
    }

    pub async fn kettle_settings(&self, id: &str) -> Result<KettleSettings> {
        let k = self.smart_kettle(id).await?;
        let lock = self.kettle_lock(id);
        let _g = lock.lock().await;
        let body = command(&k.address, "prts").await.map_err(Error::Conflict)?;
        parse_settings(&body).ok_or_else(|| Error::Conflict("The kettle's settings couldn't be read.".into()))
    }

    pub async fn kettle_update_settings(&self, id: &str, p: &KettleSettingsPatch) -> Result<KettleSettings> {
        let k = self.smart_kettle(id).await?;
        let range = |v: i64, lo: i64, hi: i64, what: &str| if (lo..=hi).contains(&v) { Ok(v) } else { Err(Error::Invalid(format!("{what} is {lo} to {hi}."))) };
        let mut cmds = Vec::new();
        if let Some(v) = p.hold_min {
            cmds.push(format!("setsetting hold {}", range(v, 0, 60, "The hold time")?));
        }
        if let Some(v) = p.chime {
            cmds.push(format!("setsetting chime {}", range(v, 0, 10, "The chime volume")?));
        }
        if let Some(v) = p.pre_boil {
            cmds.push(format!("setsetting boil {}", v as i64));
        }
        if let Some(v) = p.altitude_m {
            cmds.push(format!("setaltitudem {}", range(v, 0, 9999, "The altitude")?));
        }
        if let Some(v) = p.celsius {
            cmds.push(if v { "setunitsc".to_owned() } else { "setunitsf".to_owned() });
        }
        if let Some(v) = p.clock_mode {
            cmds.push(format!("setsetting clockmode {}", range(v, 0, 2, "The clock mode")?));
        }
        {
            let lock = self.kettle_lock(id);
            let _g = lock.lock().await;
            for c in &cmds {
                command(&k.address, c).await.map_err(Error::Conflict)?;
            }
        }
        self.kettle_settings(id).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAT: &str = "
            <form action=\"cli\" method=\"GET\">
            </form>
            I (1640440) Cli: cmd len 5: 'state'
scrname=wnd
value=167
mode=S_Heat
tempr=88.157149 C
temprB=99.459999 C
temprT=83.888885 C
ketl= ho 0 wd 0 nw 0 ipb 0 bf 0 tr 0
temps=183 F
units=1
I (1640460) Cli: command 'state' ret 0
";

    #[test]
    fn reads_the_state() {
        let s = parse_state(HEAT).unwrap();
        assert_eq!(s.state, KettleState::Heating);
        assert_eq!(s.mode.as_deref(), Some("S_Heat"));
        assert!((s.temp_c.unwrap() - 88.157).abs() < 0.01);
        assert!((s.target_c.unwrap() - 83.889).abs() < 0.01);
        // temprT, not tempr; tempr, not temprB.
        let lifted = HEAT.replace("mode=S_Heat", "mode=S_Standby").replace("tempr=88.157149 C", "tempr=nan C");
        let l = parse_state(&lifted).unwrap();
        assert_eq!((l.state, l.temp_c), (KettleState::Lifted, None));
        assert_eq!(parse_state(&HEAT.replace("mode=S_Heat", "mode=S_Hold")).unwrap().state, KettleState::Ready);
        assert_eq!(parse_state(&HEAT.replace("mode=S_Heat", "mode=S_Off")).unwrap().state, KettleState::Off);
        assert_eq!(parse_state(&HEAT.replace("mode=S_Heat", "mode=S_Calib")).unwrap().state, KettleState::Other);
        assert!(parse_state("Forbidden").is_none());
    }

    #[test]
    fn reads_the_settings() {
        let body = "prt_settings 0x3ffc58d4\nst: clockmode=0\nst: altitude=240 m\nst: settempr=186 2C (93.000000 C 199.399994 F)\nst: hold=30\nst: chime=10\nst: units=1\nst: boil=0\nsettings print end\n";
        assert_eq!(parse_settings(body).unwrap(), KettleSettings { hold_min: 30, chime: 10, pre_boil: false, altitude_m: 240, celsius: true, clock_mode: 0 });
    }

    #[test]
    fn targets_in_half_degrees_and_whole_fahrenheit() {
        assert_eq!(check_target(92.4).unwrap(), 92.5);
        assert_eq!(check_target(93.0).unwrap(), 93.0);
        assert!(check_target(39.0).is_err() && check_target(101.0).is_err());
        assert_eq!(whole_f(93.0), 199);
        assert_eq!(whole_f(92.5), 199);
        assert_eq!(whole_f(85.0), 185);
    }

    #[test]
    fn only_safe_characters_reach_the_url() {
        assert_eq!(urlencode("settempr"), "settempr");
        assert_eq!(urlencode("a&b"), "a%26b");
    }
}
