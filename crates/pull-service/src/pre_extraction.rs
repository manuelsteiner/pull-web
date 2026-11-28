//! A machine's pre-brewing / pre-infusion through La Marzocco's cloud. Read
//! every few minutes and after each change, cached on the machine record, so
//! `/hub/state` stays fast; changed on request and confirmed by reading back.

use std::{sync::Arc, time::Duration};

use base64::{Engine, engine::general_purpose::STANDARD as B64};
use pull_store::Machine;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    Error, Event, Pull, Result,
    lamarzocco::{Client, Installation, LmError, PreBrew},
};

/// How often the cache is refreshed from La Marzocco.
pub const POLL: Duration = Duration::from_secs(180);
/// How long a change may take to show on La Marzocco's dashboard.
const CONFIRM: Duration = Duration::from_secs(10);

/// A change, any subset. Times only for the mode active afterwards.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreChange {
    pub mode: Option<String>,
    pub prebrew: Option<InOut>,
    pub preinfusion: Option<OutOnly>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InOut {
    #[serde(rename = "in")]
    pub seconds_in: Option<f64>,
    #[serde(rename = "out")]
    pub seconds_out: Option<f64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutOnly {
    #[serde(rename = "out")]
    pub seconds_out: Option<f64>,
}

/// Why a change didn't happen; `code()` is what the hub sees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreError {
    /// The machine has no La Marzocco login.
    NotConfigured,
    /// `inactive_mode` or `range` (with a message for people).
    Invalid(&'static str, String),
    Lm(LmError),
    NotFound,
}

impl PreError {
    pub fn code(&self) -> &'static str {
        match self {
            PreError::NotConfigured => "not_configured",
            PreError::Invalid(c, _) => c,
            PreError::Lm(e) => e.code(),
            PreError::NotFound => "not_found",
        }
    }

    pub fn message(&self) -> String {
        match self {
            PreError::NotConfigured => "Add the La Marzocco login first.".into(),
            PreError::Invalid(_, m) => m.clone(),
            PreError::Lm(e) => e.message(),
            PreError::NotFound => "No such machine.".into(),
        }
    }
}

impl From<LmError> for PreError {
    fn from(e: LmError) -> Self {
        PreError::Lm(e)
    }
}

fn r1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// The hub's and the app's view (hub-api.md, `machine.pre_extraction`):
/// `None` without a login.
pub fn view(m: &Machine) -> Option<Value> {
    m.lm_username.as_ref()?;
    let state: Option<PreBrew> = m.lm_state.as_deref().and_then(|s| serde_json::from_str(s).ok());
    Some(match state {
        Some(p) => {
            // A mode the machine doesn't offer (a Micra not plumbed in has
            // no pre-infusion) has no times and no limits.
            let has = |m: &str| p.modes.is_empty() || p.modes.iter().any(|x| x == m);
            let prebrew = has("PreBrewing").then(|| json!({ "in": r1(p.prebrew.seconds_in), "out": r1(p.prebrew.seconds_out) }));
            let preinfusion = has("PreInfusion").then(|| json!({ "out": r1(p.preinfusion.seconds_out) }));
            json!({
                "mode": p.mode,
                "modes": p.modes,
                "prebrew": prebrew,
                "preinfusion": preinfusion,
                "limits": {
                    "prebrew": has("PreBrewing").then(|| json!({ "in": [p.prebrew.min_in, p.prebrew.max_in], "out": [p.prebrew.min_out, p.prebrew.max_out] })),
                    "preinfusion": has("PreInfusion").then(|| json!({ "out": [p.preinfusion.min_out, p.preinfusion.max_out] })),
                },
                "step": p.prebrew.step,
                "error": m.lm_error,
                "at": m.lm_read_at,
            })
        }
        None => json!({ "mode": null, "modes": null, "prebrew": null, "preinfusion": null, "limits": null, "step": null, "error": m.lm_error, "at": m.lm_read_at }),
    })
}

fn strip_at(mut v: Value) -> Value {
    if let Some(o) = v.as_object_mut() {
        o.remove("at");
        o.remove("details_at");
    }
    v
}

/// The view without `at`, for the hub state's version.
pub fn view_for_version(m: &Machine) -> Option<Value> {
    view(m).map(|mut v| {
        if let Some(o) = v.as_object_mut() {
            o.remove("at");
        }
        v
    })
}

fn check(v: f64, lo: f64, hi: f64, step: f64, what: &str) -> Result<f64, PreError> {
    let steps = v / step;
    if !v.is_finite() || v < lo - 1e-9 || v > hi + 1e-9 || (steps - steps.round()).abs() > 1e-6 {
        return Err(PreError::Invalid("range", format!("{what} must be {lo}–{hi} s in steps of {step} s.")));
    }
    Ok(r1(v))
}

impl Pull {
    /// For tests: talk to another La Marzocco server.
    pub fn set_lm_base(&self, url: &str) {
        if let Ok(mut b) = self.0.lm_base.write() {
            *b = url.to_owned();
        }
        if let Ok(mut c) = self.0.lm.0.lock() {
            c.clear();
        }
    }

    /// This server's installation, made and stored on first use.
    async fn lm_installation(&self) -> Result<(Installation, bool)> {
        if let Some((id, key, registered)) = self.store().lm_installation().await?
            && let Some(i) = B64.decode(&key).ok().and_then(|der| Installation::from_der(&id, &der)) {
                return Ok((i, registered.is_some()));
            }
        let i = Installation::generate();
        self.store().put_lm_installation(&i.id, &B64.encode(i.private_der())).await?;
        Ok((i, false))
    }

    /// The client for a machine's login (made once per login).
    async fn lm_client(&self, m: &Machine) -> Result<Arc<Client>, PreError> {
        let (Some(user), Some(pass)) = (m.lm_username.as_deref(), m.lm_password.as_deref()) else { return Err(PreError::NotConfigured) };
        let key = format!("{}\u{0}{user}\u{0}{}", m.id, pull_domain::token_hash(pass));
        if let Some(c) = self.0.lm.0.lock().ok().and_then(|c| c.get(&key).cloned()) {
            return Ok(c);
        }
        let (install, registered) = self.lm_installation().await.map_err(|_| PreError::Lm(LmError::Unreachable("installation".into())))?;
        let base = self.0.lm_base.read().map(|b| b.clone()).unwrap_or_else(|_| crate::lamarzocco::BASE_URL.into());
        let client = Arc::new(Client::new(&base, user, pass, install));
        if !registered {
            client.register().await?;
            let _ = self.store().lm_installation_registered().await;
        }
        if let Ok(mut c) = self.0.lm.0.lock() {
            c.retain(|k, _| !k.starts_with(&format!("{}\u{0}", m.id)));
            c.insert(key, client.clone());
        }
        Ok(client)
    }

    /// Set (or with `None` remove) a machine's La Marzocco login and read
    /// its pre-brewing with it. `Ok(Some(why))`: stored, but the first read
    /// failed.
    pub async fn set_lm_login(&self, machine_id: &str, login: Option<(&str, &str)>) -> Result<Option<PreError>> {
        let login = match login {
            Some((u, p)) => {
                let (u, p) = (u.trim(), p);
                if u.is_empty() || p.is_empty() {
                    return Err(Error::Invalid("Enter the La Marzocco email and password.".into()));
                }
                if u.len() > 200 || p.len() > 200 {
                    return Err(Error::Invalid("That login is too long.".into()));
                }
                Some((u, p))
            }
            None => None,
        };
        self.store().set_machine_lm_login(machine_id, login).await?;
        self.emit(Event::MachineChanged(machine_id.to_owned()));
        if login.is_some() {
            return Ok(self.refresh_pre_extraction(machine_id).await.err());
        }
        Ok(None)
    }

    /// Read the pre-brewing from La Marzocco into the cache. A failure keeps
    /// the last values and records why.
    pub async fn refresh_pre_extraction(&self, machine_id: &str) -> Result<Option<Value>, PreError> {
        self.refresh_machine(machine_id, false).await
    }

    /// Read the machine from La Marzocco: the dashboard (pre-brewing, status,
    /// boilers) always, settings/schedule/counters when due or `details`.
    /// A failure keeps the last values and records why. Answers with the
    /// pre-extraction view.
    pub async fn refresh_machine(&self, machine_id: &str, details: bool) -> Result<Option<Value>, PreError> {
        let m = self.store().machine(machine_id).await.map_err(|_| PreError::NotFound)?;
        let before = (view_for_version(&m), crate::machine_cloud::view(&m).map(strip_at));
        let (serial, read) = self.read_lm(&m, details).await;
        match &read {
            Ok(p) => {
                let state = serde_json::to_string(p).unwrap_or_default();
                let err = (!p.connected).then_some("offline");
                let _ = self.store().set_machine_lm_read(machine_id, serial.as_deref(), Some(&state), err).await;
            }
            Err(PreError::Lm(e)) => {
                let _ = self.store().set_machine_lm_read(machine_id, serial.as_deref(), None, Some(e.code())).await;
            }
            Err(_) => {}
        }
        let m = self.store().machine(machine_id).await.map_err(|_| PreError::NotFound)?;
        if (view_for_version(&m), crate::machine_cloud::view(&m).map(strip_at)) != before {
            self.emit(Event::MachineChanged(machine_id.to_owned()));
        }
        read.map(|_| view(&m))
    }

    pub(crate) async fn lm_client_for(&self, m: &Machine) -> Result<Arc<Client>, PreError> {
        self.lm_client(m).await
    }

    /// The serial it answered for (also when the machine is away), and the
    /// pre-brewing or why not.
    async fn read_lm(&self, m: &Machine, details: bool) -> (Option<String>, Result<PreBrew, PreError>) {
        let client = match self.lm_client(m).await {
            Ok(c) => c,
            Err(e) => return (None, Err(e)),
        };
        let serial = match m.lm_serial.clone().or_else(|| Some(m.serial.trim().to_owned()).filter(|s| !s.is_empty())) {
            Some(s) => s,
            None => match client.first_machine().await {
                Ok(s) => s,
                Err(e) => return (None, Err(e.into())),
            },
        };
        let dash = match client.dashboard(&serial).await {
            Ok(d) => d,
            Err(e) => return (Some(serial), Err(e.into())),
        };
        self.update_overview(m, &client, &serial, &dash, details).await;
        let read = crate::lamarzocco::prebrew_from(&serial, &dash);
        // A snapshot the first time the machine is seen away and seen
        // connected, so what a connected one reports is on record.
        match &read {
            Ok(p) => self.save_snapshot(&client, &m.id, &serial, p.connected).await,
            Err(LmError::Offline) => self.save_snapshot(&client, &m.id, &serial, false).await,
            Err(_) => {}
        }
        (Some(serial), read.map_err(Into::into))
    }

    /// Once per machine and run (and on "Read again"), what La Marzocco
    /// reports for it, secrets removed, to `<data>/lm-snapshot-<machine>.json`.
    async fn save_snapshot(&self, client: &Client, machine_id: &str, serial: &str, connected: bool) {
        let first = self.0.lm_snapshots.lock().map(|mut s| s.insert(format!("{machine_id}:{connected}"))).unwrap_or(false);
        if !first {
            return;
        }
        let snap = client.snapshot(serial).await;
        let codes: Vec<&str> = snap["dashboard"]["widgets"].as_array().map(|a| a.iter().filter_map(|w| w["code"].as_str()).collect()).unwrap_or_default();
        tracing::info!(connected, ?codes, "la marzocco: the machine's widgets");
        let dir = self.0.files.root().parent().map(std::path::Path::to_path_buf).unwrap_or_else(|| self.0.files.root().to_path_buf());
        let path = dir.join(format!("lm-snapshot-{machine_id}-{}.json", if connected { "on" } else { "off" }));
        match std::fs::write(&path, serde_json::to_vec_pretty(&snap).unwrap_or_default()) {
            Ok(()) => tracing::info!(path = %path.display(), "la marzocco: snapshot saved"),
            Err(e) => tracing::warn!(%e, "la marzocco: snapshot not saved"),
        }
    }

    /// Take a new snapshot at the next read.
    pub fn forget_snapshot(&self, machine_id: &str) {
        if let Ok(mut s) = self.0.lm_snapshots.lock() {
            s.retain(|k| !k.starts_with(&format!("{machine_id}:")));
        }
    }

    /// Change the pre-brewing and wait until La Marzocco shows it.
    pub async fn set_pre_extraction(&self, machine_id: &str, change: &PreChange) -> Result<Value, PreError> {
        let m = self.store().machine(machine_id).await.map_err(|_| PreError::NotFound)?;
        if m.lm_username.is_none() {
            return Err(PreError::NotConfigured);
        }
        let client = self.lm_client(&m).await?;
        // Validate against what La Marzocco says now.
        let (serial, cur) = match self.read_lm(&m, false).await {
            (Some(serial), Ok(p)) => (serial, p),
            (_, Err(e)) => {
                let _ = self.refresh_pre_extraction(machine_id).await;
                return Err(e);
            }
            (None, Ok(_)) => return Err(PreError::Lm(LmError::Unreachable("no serial".into()))),
        };
        if !cur.connected {
            let _ = self.refresh_pre_extraction(machine_id).await;
            return Err(PreError::Lm(LmError::Offline));
        }
        let mode = change.mode.clone().unwrap_or_else(|| cur.mode.clone());
        if !cur.modes.is_empty() && !cur.modes.contains(&mode) {
            return Err(PreError::Invalid("range", format!("The machine has no mode \"{mode}\".")));
        }
        let times = match (&change.prebrew, &change.preinfusion) {
            (Some(_), Some(_)) => return Err(PreError::Invalid("inactive_mode", "Only the active mode's times can be set.".into())),
            (Some(pb), None) => {
                if mode != "PreBrewing" {
                    return Err(PreError::Invalid("inactive_mode", "Pre-brewing times can only be set while pre-brewing is on.".into()));
                }
                let t = &cur.prebrew;
                let i = check(pb.seconds_in.unwrap_or(t.seconds_in), t.min_in, t.max_in, t.step, "Water on")?;
                let o = check(pb.seconds_out.unwrap_or(t.seconds_out), t.min_out, t.max_out, t.step, "The pause")?;
                Some((i, o))
            }
            (None, Some(pi)) => {
                if mode != "PreInfusion" {
                    return Err(PreError::Invalid("inactive_mode", "Pre-infusion time can only be set while pre-infusion is on.".into()));
                }
                let t = &cur.preinfusion;
                let o = check(pi.seconds_out.unwrap_or(t.seconds_out), t.min_out, t.max_out, t.step, "Pre-infusion")?;
                // In isn't used for pre-infusion; sent back as La Marzocco has it.
                Some((t.seconds_in, o))
            }
            (None, None) => None,
        };
        let res: Result<(), PreError> = async {
            if mode != cur.mode {
                client.set_mode(&serial, &mode).await?;
                self.confirm(&client, &serial, |p| p.mode == mode).await?;
            }
            if let Some((i, o)) = times {
                client.set_times(&serial, i, o).await?;
                let pre = mode == "PreBrewing";
                self.confirm(&client, &serial, |p| {
                    let t = if pre { &p.prebrew } else { &p.preinfusion };
                    (r1(t.seconds_out) - o).abs() < 1e-6 && (!pre || (r1(t.seconds_in) - i).abs() < 1e-6)
                })
                .await?;
            }
            Ok(())
        }
        .await;
        let after = self.refresh_pre_extraction(machine_id).await;
        res?;
        Ok(after?.unwrap_or(Value::Null))
    }

    async fn confirm(&self, client: &Client, serial: &str, ok: impl Fn(&PreBrew) -> bool) -> Result<(), PreError> {
        let until = tokio::time::Instant::now() + CONFIRM;
        loop {
            if client.prebrew(serial).await.is_ok_and(|p| ok(&p)) {
                return Ok(());
            }
            if tokio::time::Instant::now() >= until {
                return Err(PreError::Lm(LmError::Timeout));
            }
            tokio::time::sleep(Duration::from_millis(1000)).await;
        }
    }

    /// Accept La Marzocco's privacy policy for the machine's account, then
    /// read again.
    pub async fn accept_lm_policy(&self, machine_id: &str) -> Result<(), PreError> {
        let m = self.store().machine(machine_id).await.map_err(|_| PreError::NotFound)?;
        self.lm_client(&m).await?.accept_policy().await?;
        self.refresh_pre_extraction(machine_id).await.map(|_| ())
    }

    /// Keep every machine's reading fresh (started from `main`).
    pub async fn poll_pre_extraction(self) {
        loop {
            if let Ok(ms) = self.store().machines().await {
                for m in ms.iter().filter(|m| m.lm_username.is_some()) {
                    let _ = self.refresh_pre_extraction(&m.id).await;
                }
            }
            tokio::time::sleep(POLL).await;
        }
    }
}
