//! Machine care: the log and when a backflush is due (pull_domain::care).
//!
//! There are no counters: the due state comes from the log. Backflush counts
//! from the last backflush or detergent backflush (a detergent run ends with
//! water), detergent from the last detergent backflush; "since" is the
//! machine's shots after it, or the local days.

use pull_store::{CareAdded, CareEntry, Machine, NewCare};
use serde::Serialize;
use serde_json::Value;

use crate::{Error, Event, Pull, Result};

/// One kind's due state, in the machine's unit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CareDue {
    pub due: bool,
    /// shots or days
    pub unit: String,
    /// Shots or days since the last one.
    pub since: i64,
    /// Until due; 0 when due.
    pub left: i64,
    pub every: i64,
    /// The last one (unix s); null when none was logged (counted from when
    /// tracking began).
    pub last_at: Option<i64>,
}

/// Kinds without an interval are left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
pub struct CareState {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backflush: Option<CareDue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detergent: Option<CareDue>,
}

pub struct CareRun {
    pub id: String,
    pub kind: String,
    pub at: Option<i64>,
    pub cycles: Option<i64>,
    pub duration_s: Option<i64>,
}

impl Pull {
    pub async fn hub_care_machine(&self, hub_id: &str) -> Result<String> {
        let hub = self.store().hub(hub_id).await?;
        self.hub_machine(hub.machine_id.as_deref()).await?
            .map(|m| m.id)
            .ok_or_else(|| Error::Conflict("This hub has no machine on the server.".into()))
    }

    /// Record a completed run with its controller's identity and retry ID.
    pub async fn record_care_run(&self, device: &pull_store::Device, machine_id: String, run: CareRun) -> Result<CareAdded> {
        if !pull_domain::care::HUB_KINDS.contains(&run.kind.as_str()) {
            return Err(Error::Invalid("kind must be flush, backflush or detergent.".into()));
        }
        let now = crate::now();
        let (source, at) = match device.kind() {
            pull_store::DeviceKind::Hub => {
                // Older hubs can send a clock that is unset or slightly ahead.
                ("hub", run.at.filter(|at| *at > 1_600_000_000).map(|at| at.min(now + 600)).unwrap_or(now))
            }
            pull_store::DeviceKind::Phone => ("app", run.at.unwrap_or(now).min(now)),
            _ => return Err(Error::Unauthorized),
        };
        self.log_care(&NewCare {
            id: Some(run.id),
            machine_id,
            kind: run.kind,
            at,
            source: source.into(),
            device_id: Some(device.id.clone()),
            cycles: run.cycles,
            duration_s: run.duration_s,
            note: String::new(),
        }).await
    }

    pub async fn care_state(&self, m: &Machine) -> Result<CareState> {
        let only = self.store().machines().await?.len() == 1;
        let start = m.care_from.unwrap_or(m.created_at);
        let tz = self.local_tz().await;
        let today = tz.day(crate::now());
        let mut out = CareState::default();
        for (kinds, every, slot) in [
            (&["backflush", "detergent"][..], m.backflush_every, &mut out.backflush),
            (&["detergent"][..], m.detergent_every, &mut out.detergent),
        ] {
            let Some(every) = every else { continue };
            let last = self.store().last_care(&m.id, kinds).await?;
            let from = last.unwrap_or(start);
            let since = if m.care_unit == "days" { (today - tz.day(from)).max(0) } else { self.store().machine_shots_since(&m.id, only, from).await? };
            let (due, left) = pull_domain::care::due(every, since);
            *slot = Some(CareDue { due, unit: m.care_unit.clone(), since, left, every, last_at: last });
        }
        Ok(out)
    }

    pub async fn care_log(&self, machine_id: &str, limit: i64) -> Result<Vec<CareEntry>> {
        self.store().machine(machine_id).await?;
        Ok(self.store().care_entries(machine_id, limit).await?)
    }

    /// Log an entry; the hub's state carries the new due state.
    pub async fn log_care(&self, c: &NewCare) -> Result<CareAdded> {
        self.store().machine(&c.machine_id).await?;
        let r = self.store().add_care(c).await?;
        if matches!(r, CareAdded::New(_)) {
            tracing::info!(machine = %c.machine_id, kind = %c.kind, source = %c.source, "care logged");
            self.emit(Event::MachineChanged(c.machine_id.clone()));
        }
        Ok(r)
    }

    pub async fn edit_care(&self, machine_id: &str, id: &str, kind: &str, note: &str) -> Result<()> {
        self.store().edit_care(machine_id, id, kind, note).await?;
        self.emit(Event::MachineChanged(machine_id.to_owned()));
        Ok(())
    }

    /// Returns the trash entry for undo.
    pub async fn delete_care(&self, machine_id: &str, id: &str) -> Result<String> {
        let t = self.store().delete_care(machine_id, id).await?;
        self.emit(Event::MachineChanged(machine_id.to_owned()));
        Ok(t)
    }

    pub async fn set_care_settings(&self, machine_id: &str, unit: &str, backflush_every: Option<i64>, detergent_every: Option<i64>) -> Result<()> {
        self.store().set_care_settings(machine_id, unit, backflush_every, detergent_every).await?;
        self.emit(Event::MachineChanged(machine_id.to_owned()));
        Ok(())
    }

    /// `POST /hub/care`: a cleaning run the hub finished, on its machine.
    /// `{"id", "kind": "flush"|"backflush"|"detergent", "at"?, "cycles"?, "duration_s"?}`
    pub async fn hub_care(&self, hub: &pull_store::Device, b: &Value) -> Result<CareAdded> {
        let o = b.as_object().ok_or_else(|| Error::Invalid("Body must be an object.".into()))?;
        let id = o.get("id").and_then(Value::as_str).ok_or_else(|| Error::Invalid("id is required (15 characters [a-z0-9]).".into()))?;
        let kind = o.get("kind").and_then(Value::as_str).filter(|k| pull_domain::care::HUB_KINDS.contains(k)).ok_or_else(|| Error::Invalid("kind must be flush, backflush or detergent.".into()))?;
        let int = |k: &str| -> Result<Option<i64>> {
            match o.get(k) {
                None | Some(Value::Null) => Ok(None),
                Some(v) => v.as_i64().map(Some).ok_or_else(|| Error::Invalid(format!("{k} must be a whole number."))),
            }
        };
        let run = CareRun {
            id: id.to_owned(),
            kind: kind.to_owned(),
            at: int("at")?,
            cycles: int("cycles")?,
            duration_s: int("duration_s")?,
        };
        self.record_care_run(hub, self.hub_care_machine(&hub.id).await?, run).await
    }

    /// The machine's own backflush program as La Marzocco reports it, once
    /// per start time. Logged as water: the cloud doesn't say whether
    /// detergent was used (the entry can be changed on the web).
    pub(crate) async fn note_machine_backflush(&self, machine_id: &str, at: i64) {
        let r = self
            .log_care(&NewCare {
                id: None,
                machine_id: machine_id.to_owned(),
                kind: "backflush".into(),
                at,
                source: "machine".into(),
                device_id: None,
                cycles: None,
                duration_s: None,
                note: String::new(),
            })
            .await;
        if let Err(e) = r {
            tracing::warn!("machine backflush not logged: {e}");
        }
    }
}
