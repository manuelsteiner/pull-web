//! Runs a hub saw but didn't start: no record of their own, only the curve,
//! kept until the owner's record (an app's shot) arrives and gets it.

use pull_domain::curve::Curve;
use sqlx::FromRow;

use crate::{Brew, Result, Store, now};

/// How close the starts must be (s) when both have a clock.
pub const RUN_WINDOW_S: i64 = 5;
/// Without a hub clock: the shot started at most this long before the run arrived.
pub const RUN_NO_CLOCK_S: i64 = 120;
/// Pending runs are kept this long (the watch may save on its next open).
pub const RUN_TTL: i64 = 14 * 86400;

#[derive(Debug, Clone, FromRow)]
pub struct HubRun {
    pub id: String,
    pub hub_id: String,
    pub run_id: String,
    pub started_at: Option<i64>,
    pub duration_ds: i64,
    pub yield_dg: Option<i64>,
    pub ended: Option<String>,
    /// JSON `[[t_ds, w_dg], …]`.
    pub samples: String,
    pub n: i64,
    pub samples_total: i64,
    pub shot_id: Option<String>,
    pub attached_at: Option<i64>,
    pub created_at: i64,
    pub boiler_current_c: Option<f64>,
    pub boiler_target_c: Option<f64>,
}

impl HubRun {
    pub fn curve(&self) -> Curve {
        Curve { samples: serde_json::from_str(&self.samples).unwrap_or_default(), total: self.samples_total, notes: Vec::new() }
    }

    pub fn lost(&self) -> i64 {
        self.samples_total - self.n
    }
}

/// A run as the hub sent it.
pub struct NewRun<'a> {
    pub run_id: &'a str,
    pub started_at: Option<i64>,
    pub duration_ds: i64,
    pub yield_dg: Option<i64>,
    pub ended: Option<&'a str>,
    pub curve: &'a Curve,
    pub boiler: Option<pull_domain::shot::Boiler>,
}

const COLS: &str = "id, hub_id, run_id, started_at, duration_ds, yield_dg, ended, samples, n, samples_total, shot_id, attached_at, created_at, boiler_current_c, boiler_target_c";

impl Store {
    /// Keep a run; the same `run_id` from the same hub again returns the
    /// stored one (`false`: not new).
    pub async fn put_hub_run(&self, hub_id: &str, r: &NewRun<'_>) -> Result<(HubRun, bool)> {
        let json = serde_json::to_string(&r.curve.samples.iter().map(|(t, w)| [*t, *w]).collect::<Vec<_>>()).unwrap_or_else(|_| "[]".into());
        let res = sqlx::query(
            "INSERT INTO hub_runs (id, hub_id, run_id, started_at, duration_ds, yield_dg, ended, samples, n, samples_total, created_at, boiler_current_c, boiler_target_c)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT (hub_id, run_id) DO NOTHING",
        )
        .bind(pull_domain::new_id())
        .bind(hub_id)
        .bind(r.run_id)
        .bind(r.started_at)
        .bind(r.duration_ds)
        .bind(r.yield_dg)
        .bind(r.ended)
        .bind(json)
        .bind(r.curve.samples.len() as i64)
        .bind(r.curve.total)
        .bind(now())
        .bind(r.boiler.and_then(|b| b.0))
        .bind(r.boiler.and_then(|b| b.1))
        .execute(&self.pool)
        .await?;
        let run = sqlx::query_as::<_, HubRun>(q!("SELECT {COLS} FROM hub_runs WHERE hub_id = ? AND run_id = ?")).bind(hub_id).bind(r.run_id).fetch_one(&self.pool).await?;
        Ok((run, res.rows_affected() == 1))
    }

    pub async fn hub_run(&self, id: &str) -> Result<HubRun> {
        sqlx::query_as::<_, HubRun>(q!("SELECT {COLS} FROM hub_runs WHERE id = ?")).bind(id).fetch_optional(&self.pool).await?.ok_or(crate::Error::NotFound)
    }

    /// Runs this hub sent in the last hour (rate limit).
    pub async fn hub_runs_last_hour(&self, hub_id: &str) -> Result<i64> {
        Ok(sqlx::query_scalar("SELECT COUNT(*) FROM hub_runs WHERE hub_id = ? AND created_at > ?").bind(hub_id).bind(now() - 3600).fetch_one(&self.pool).await?)
    }

    /// App shots this run could belong to: espresso, not deleted, saved by
    /// an app, the same duration, a start close enough.
    pub async fn run_candidates(&self, run: &HubRun) -> Result<Vec<String>> {
        let (lo, hi) = match run.started_at {
            Some(t) => (t - RUN_WINDOW_S, t + RUN_WINDOW_S),
            None => (run.created_at - RUN_NO_CLOCK_S, run.created_at),
        };
        Ok(sqlx::query_scalar(
            "SELECT s.id FROM brews s JOIN devices d ON d.id = s.device_id
             WHERE s.deleted_at IS NULL AND s.method = 'espresso' AND d.kind = 'phone' AND s.duration_ds = ? AND s.started_at BETWEEN ? AND ?",
        )
        .bind(run.duration_ds)
        .bind(lo)
        .bind(hi)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Pending runs that could belong to this shot.
    pub async fn runs_for_shot(&self, s: &Brew) -> Result<Vec<HubRun>> {
        let Some(t) = s.started_at else { return Ok(Vec::new()) };
        Ok(sqlx::query_as::<_, HubRun>(q!(
            "SELECT {COLS} FROM hub_runs WHERE attached_at IS NULL AND duration_ds = ?
               AND ((started_at BETWEEN ? AND ?) OR (started_at IS NULL AND created_at BETWEEN ? AND ?))"
        ))
        .bind(s.duration_ds)
        .bind(t - RUN_WINDOW_S)
        .bind(t + RUN_WINDOW_S)
        .bind(t)
        .bind(t + RUN_NO_CLOCK_S)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Pending runs that started near `t` (any duration): for an app that
    /// lost the shot's time and asks the hub's.
    pub async fn runs_near(&self, t: i64, window_s: i64) -> Result<Vec<HubRun>> {
        let w = window_s.clamp(0, 600);
        Ok(sqlx::query_as::<_, HubRun>(q!("SELECT {COLS} FROM hub_runs WHERE attached_at IS NULL AND started_at BETWEEN ? AND ? ORDER BY started_at"))
            .bind(t - w)
            .bind(t + w)
            .fetch_all(&self.pool)
            .await?)
    }

    pub async fn mark_run_attached(&self, id: &str, shot_id: &str) -> Result<()> {
        sqlx::query("UPDATE hub_runs SET shot_id = ?, attached_at = ? WHERE id = ?").bind(shot_id).bind(now()).bind(id).execute(&self.pool).await?;
        Ok(())
    }

    /// A run's boiler onto its shot, only where the shot has none (`true`:
    /// copied).
    pub async fn fill_brew_boiler(&self, shot_id: &str, run: &HubRun) -> Result<bool> {
        if run.boiler_current_c.is_none() && run.boiler_target_c.is_none() {
            return Ok(false);
        }
        let res = sqlx::query(
            "UPDATE brews SET boiler_current_c = ?, boiler_target_c = ?, updated_at = ?
             WHERE id = ? AND boiler_current_c IS NULL AND boiler_target_c IS NULL",
        )
        .bind(run.boiler_current_c)
        .bind(run.boiler_target_c)
        .bind(now())
        .bind(shot_id)
        .execute(&self.pool)
        .await?;
        let copied = res.rows_affected() == 1;
        if copied {
            self.change("brew", shot_id, "upsert", None).await?;
        }
        Ok(copied)
    }

    /// Drop runs older than [`RUN_TTL`], attached or not.
    pub async fn purge_hub_runs(&self) -> Result<u64> {
        Ok(sqlx::query("DELETE FROM hub_runs WHERE created_at < ?").bind(now() - RUN_TTL).execute(&self.pool).await?.rows_affected())
    }
}
