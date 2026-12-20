//! Weight curves. The owner of a shot (the hub for its own shots, the app
//! for the ones it started) sends the curve with the shot; a hub that only
//! watched a run sends it on its own (`POST /hub/runs`), and it's attached
//! to the owner's record once that arrives. A bad curve is ignored, never
//! the shot.

use pull_domain::curve::{self, ALGO, Curve};
use pull_store::{CurveRow, HubRun, NewRun};
use serde_json::{Map, Value, json};

use crate::{Device, Error, Event, Pull, Result};

impl Pull {
    /// Store `samples` / `samples_total` from the owner's body on the shot.
    /// `None`: the body had no `samples`; `Some(true)`: ignored (logged).
    /// A hub's curve already on the shot stays when it lost fewer samples.
    pub async fn attach_curve(&self, shot_id: &str, body: &Map<String, Value>) -> Result<Option<bool>> {
        let shot = self.shot(shot_id).await?;
        match curve::parse(body.get("samples"), body.get("samples_total"), shot.duration_ds) {
            Ok(None) => Ok(None),
            Ok(Some(c)) => {
                if !c.notes.is_empty() {
                    tracing::warn!("shot {shot_id}: curve repaired: {}", c.notes.join("; "));
                }
                let lost = c.total - c.samples.len() as i64;
                if let Some(old) = self.store().curve(shot_id).await?
                    && old.origin == "hub"
                    && old.lost() < lost
                {
                    tracing::info!("shot {shot_id}: kept the hub's curve ({} lost) over the owner's ({lost} lost)", old.lost());
                    return Ok(Some(false));
                }
                let d = curve::derive(&c.samples, shot.duration_ds, shot.pre_brew());
                self.store().put_curve(shot_id, &c, ALGO, &d).await?;
                self.emit(Event::ShotChanged(shot_id.to_owned()));
                Ok(Some(false))
            }
            Err(why) => {
                tracing::warn!("shot {shot_id}: curve ignored: {why}");
                Ok(Some(true))
            }
        }
    }

    /// A filter brew's curve and taps from the owner's body (`samples`,
    /// `samples_total`, `marks`). Like [`Pull::attach_curve`], a bad curve
    /// never costs the brew: `Some(true)` says it was ignored.
    pub async fn attach_brew_curve(&self, brew_id: &str, body: &Map<String, Value>) -> Result<Option<bool>> {
        let brew = self.filter_brew(brew_id).await?;
        let out = match curve::parse_brew(body.get("samples"), body.get("samples_total"), brew.duration_ds) {
            Ok(None) => None,
            Ok(Some(c)) => {
                if !c.notes.is_empty() {
                    tracing::warn!("brew {brew_id}: curve repaired: {}", c.notes.join("; "));
                }
                let f = pull_domain::brew::facts(&c.samples, brew.duration_ds);
                // The shot columns hold the brew's pour rates; no first drops.
                let d = curve::Derived { mean_flow: f.pour_rate, peak_flow: f.peak_rate, ..Default::default() };
                self.store().put_curve(brew_id, &c, ALGO, &d).await?;
                Some(false)
            }
            Err(why) => {
                tracing::warn!("brew {brew_id}: curve ignored: {why}");
                Some(true)
            }
        };
        if let Some(m) = body.get("marks")
            && self.store().curve(brew_id).await?.is_some()
        {
            match pull_domain::brew::marks(m) {
                Ok(marks) => self.store().set_curve_marks(brew_id, &marks).await?,
                Err(why) => tracing::warn!("brew {brew_id}: marks ignored: {why}"),
            }
        }
        if out == Some(false) {
            self.emit(Event::BrewChanged(brew_id.to_owned()));
        }
        Ok(out)
    }

    pub async fn curve(&self, shot_id: &str) -> Result<Option<CurveRow>> {
        Ok(self.store().curve(shot_id).await?)
    }

    /// Derive again what an older algorithm stored (at startup).
    pub async fn refresh_curves(&self) -> Result<usize> {
        let stale = self.store().stale_curves(ALGO).await?;
        for c in &stale {
            // Filter brews keep their own numbers (pull_domain::brew).
            if self.store().brew(&c.shot_id).await.is_ok_and(|b| !b.is_shot()) {
                continue;
            }
            let (stop, pre) = self.store().brew(&c.shot_id).await.map(|b| (b.duration_ds, b.pre_brew())).unwrap_or((0, None));
            self.store().set_curve_derived(&c.shot_id, ALGO, &curve::derive(&c.points(), stop, pre)).await?;
        }
        // Filter brews: their pour rates, when the rules changed.
        for (c, stop) in self.store().filter_brew_curves().await? {
            let f = pull_domain::brew::facts(&c.points(), stop);
            if (c.mean_flow, c.peak_flow) != (f.pour_rate, f.peak_rate) {
                let d = curve::Derived { mean_flow: f.pour_rate, peak_flow: f.peak_rate, ..Default::default() };
                self.store().set_curve_derived(&c.shot_id, ALGO, &d).await?;
            }
        }
        Ok(stale.len())
    }

    /// `POST /hub/runs`: a run this hub saw but didn't start. Answers
    /// `{"id", "attached_to"}`, or `{"id": null, "samples_ignored": true}`
    /// for a curve that doesn't parse (never an error: the hub's queue
    /// would drop it). Repeats of a `run_id` answer the stored run.
    pub async fn hub_run(&self, hub: &Device, b: &Map<String, Value>) -> Result<(Value, bool)> {
        let run_id = match b.get("run_id") {
            Some(Value::String(s)) if (1..=40).contains(&s.chars().count()) => s.as_str(),
            _ => {
                return Err(Error::Invalid("run_id is a string of 1 to 40 characters.".into()));
            }
        };
        let duration_ds = b.get("duration_ds").and_then(Value::as_i64).filter(|d| (0..=36_000).contains(d))
            .ok_or_else(|| Error::Invalid("duration_ds is a whole number of 0.1 s.".into()))?;
        let started_at = b.get("started_at").and_then(Value::as_i64).filter(|t| *t > 0);
        let yield_dg = b.get("yield_dg").and_then(Value::as_i64).filter(|y| (0..=20_000).contains(y));
        let ended = match b.get("ended").and_then(Value::as_str) {
            Some(e @ ("auto" | "manual")) => Some(e),
            Some(other) => {
                tracing::warn!("hub {}: run {run_id}: ended {other:?} dropped", hub.name);
                None
            }
            None => None,
        };
        let c: Curve = match curve::parse(b.get("samples"), b.get("samples_total"), duration_ds) {
            Ok(Some(c)) => {
                if !c.notes.is_empty() {
                    tracing::warn!("hub {}: run {run_id}: curve repaired: {}", hub.name, c.notes.join("; "));
                }
                c
            }
            Ok(None) => {
                tracing::warn!("hub {}: run {run_id} without samples ignored", hub.name);
                return Ok((json!({ "id": null, "attached_to": null, "samples_ignored": true }), false));
            }
            Err(why) => {
                tracing::warn!("hub {}: run {run_id}: curve ignored: {why}", hub.name);
                return Ok((json!({ "id": null, "attached_to": null, "samples_ignored": true }), false));
            }
        };
        // Like on /hub/shots: an odd boiler reading is dropped, never the run.
        let boiler = curve_boiler(hub, run_id, b.get("boiler"));
        let (run, created) = self.store().put_hub_run(&hub.id, &NewRun { run_id, started_at, duration_ds, yield_dg, ended, curve: &c, boiler }).await?;
        let attached = if created && run.attached_at.is_none() { self.try_attach_run(&run).await? } else { run.shot_id.clone() };
        Ok((json!({ "id": run.id, "attached_to": attached, "samples_ignored": false }), created))
    }

    /// Attach a pending run when exactly one app shot fits; else it waits.
    async fn try_attach_run(&self, run: &HubRun) -> Result<Option<String>> {
        let ids = self.store().run_candidates(run).await?;
        match ids.as_slice() {
            [id] => {
                self.attach_run_to(run, id).await?;
                Ok(Some(id.clone()))
            }
            [] => Ok(None),
            more => {
                tracing::info!("run {}: {} shots fit, left pending", run.id, more.len());
                Ok(None)
            }
        }
    }

    /// An app shot was saved or its time changed: attach a pending run that
    /// fits it alone.
    pub async fn attach_pending_runs(&self, shot_id: &str) -> Result<()> {
        let shot = self.store().brew(shot_id).await?;
        if shot.deleted_at.is_some() || shot.method != "espresso" {
            return Ok(());
        }
        if let [run] = self.store().runs_for_shot(&shot).await?.as_slice()
            && self.store().run_candidates(run).await?.as_slice() == [shot_id.to_owned()]
        {
            self.attach_run_to(run, shot_id).await?;
        }
        Ok(())
    }

    /// The run's curve goes on the shot unless the shot's own lost no more
    /// samples; either way the run is settled.
    async fn attach_run_to(&self, run: &HubRun, shot_id: &str) -> Result<()> {
        let shot = self.store().brew(shot_id).await?;
        // The hub's boiler reading where the app saved none.
        let boiler = self.store().fill_brew_boiler(shot_id, run).await?;
        let keep_old = match self.store().curve(shot_id).await? {
            Some(old) => old.lost() <= run.lost(),
            None => false,
        };
        if !keep_old {
            let c = run.curve();
            let d = curve::derive(&c.samples, shot.duration_ds, shot.pre_brew());
            self.store().put_curve_from(shot_id, &c, ALGO, &d, "hub").await?;
            self.store().curve_changed(shot_id).await?;
        }
        if boiler || !keep_old {
            self.emit(Event::ShotChanged(shot_id.to_owned()));
        }
        self.store().mark_run_attached(&run.id, shot_id).await?;
        Ok(())
    }

    /// Pending hub runs that started near `t`.
    pub async fn runs_near(&self, t: i64, window_s: i64) -> Result<Vec<HubRun>> {
        Ok(self.store().runs_near(t, window_s).await?)
    }
}

fn curve_boiler(hub: &Device, run_id: &str, v: Option<&Value>) -> Option<pull_domain::shot::Boiler> {
    pull_domain::shot::boiler(v).unwrap_or_else(|why| {
        tracing::warn!("hub {}: run {run_id}: boiler ignored: {why}", hub.name);
        None
    })
}
