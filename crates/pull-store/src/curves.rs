//! Weight curves (see `pull_domain::curve`).

use pull_domain::curve::{Curve, Derived};
use sqlx::FromRow;

use crate::{Result, Store, now};

#[derive(Debug, Clone, FromRow)]
pub struct CurveRow {
    pub shot_id: String,
    /// JSON `[[t_ds, w_dg], …]`.
    pub samples: String,
    pub n: i64,
    pub samples_total: i64,
    pub algo: i64,
    pub first_drops_ds: Option<i64>,
    pub mean_flow: Option<f64>,
    pub peak_flow: Option<f64>,
    pub end_flow: Option<f64>,
    pub created_at: i64,
    /// Weight (0.1 g) at the end of pre-brewing, when it reached 1 g.
    pub prebrew_dg: Option<i64>,
    pub updated_at: i64,
    /// "owner" (sent by whoever saved the shot) or "hub" (a hub that only watched).
    pub origin: String,
    /// Taps during a filter brew, JSON `[[t_ds, "bloom"], …]`.
    pub marks: String,
}

impl CurveRow {
    /// Samples the ShotStopper produced that never arrived.
    pub fn lost(&self) -> i64 {
        self.samples_total - self.n
    }
}

impl CurveRow {
    pub fn points(&self) -> Vec<(i64, i64)> {
        serde_json::from_str(&self.samples).unwrap_or_default()
    }

    pub fn marks(&self) -> Vec<(i64, String)> {
        serde_json::from_str(&self.marks).unwrap_or_default()
    }
}

/// The derived values only, for stats over many shots.
#[derive(Debug, Clone, FromRow)]
pub struct CurveFacts {
    pub shot_id: String,
    pub first_drops_ds: Option<i64>,
    pub mean_flow: Option<f64>,
    pub peak_flow: Option<f64>,
    pub end_flow: Option<f64>,
}

const COLS: &str = "shot_id, samples, n, samples_total, algo, first_drops_ds, mean_flow, peak_flow, end_flow, created_at, prebrew_dg, updated_at, origin, marks";

impl Store {
    /// A shot's curve changed: bump it and note it in the change feed, so
    /// apps fetch the curve again.
    pub async fn curve_changed(&self, shot_id: &str) -> Result<()> {
        sqlx::query("UPDATE brews SET updated_at = ? WHERE id = ?").bind(now()).bind(shot_id).execute(&self.pool).await?;
        self.change("brew", shot_id, "upsert", None).await
    }

    /// Store or replace a shot's curve, sent by its owner.
    pub async fn put_curve(&self, shot_id: &str, c: &Curve, algo: i64, d: &Derived) -> Result<()> {
        self.put_curve_from(shot_id, c, algo, d, "owner").await
    }

    /// Store or replace a shot's curve; `origin` is "owner" or "hub".
    pub async fn put_curve_from(&self, shot_id: &str, c: &Curve, algo: i64, d: &Derived, origin: &str) -> Result<()> {
        let json = serde_json::to_string(&c.samples.iter().map(|(t, w)| [*t, *w]).collect::<Vec<_>>()).unwrap_or_else(|_| "[]".into());
        let t = now();
        sqlx::query(
            "INSERT INTO shot_curves (shot_id, samples, n, samples_total, algo, first_drops_ds, mean_flow, peak_flow, end_flow, prebrew_dg, created_at, updated_at, origin)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (shot_id) DO UPDATE SET samples = excluded.samples, n = excluded.n, samples_total = excluded.samples_total,
               algo = excluded.algo, first_drops_ds = excluded.first_drops_ds, mean_flow = excluded.mean_flow,
               peak_flow = excluded.peak_flow, end_flow = excluded.end_flow, prebrew_dg = excluded.prebrew_dg, updated_at = excluded.updated_at,
               origin = excluded.origin",
        )
        .bind(shot_id)
        .bind(json)
        .bind(c.samples.len() as i64)
        .bind(c.total)
        .bind(algo)
        .bind(d.first_drops_ds)
        .bind(d.mean_flow)
        .bind(d.peak_flow)
        .bind(d.end_flow)
        .bind(d.prebrew_dg)
        .bind(t)
        .bind(t)
        .bind(origin)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn curve(&self, shot_id: &str) -> Result<Option<CurveRow>> {
        Ok(sqlx::query_as::<_, CurveRow>(q!("SELECT {COLS} FROM shot_curves WHERE shot_id = ?")).bind(shot_id).fetch_optional(&self.pool).await?)
    }

    /// Taps during a filter brew, `[[t_ds, kind]]`.
    pub async fn set_curve_marks(&self, shot_id: &str, marks: &[(i64, String)]) -> Result<()> {
        let json = serde_json::to_string(&marks.iter().map(|(t, k)| serde_json::json!([t, k])).collect::<Vec<_>>()).unwrap_or_else(|_| "[]".into());
        sqlx::query("UPDATE shot_curves SET marks = ?, updated_at = ? WHERE shot_id = ?").bind(json).bind(now()).bind(shot_id).execute(&self.pool).await?;
        Ok(())
    }

    /// Derived values of every curve of a live shot.
    pub async fn curve_facts(&self) -> Result<Vec<CurveFacts>> {
        Ok(sqlx::query_as::<_, CurveFacts>(
            "SELECT c.shot_id, c.first_drops_ds, c.mean_flow, c.peak_flow, c.end_flow FROM shot_curves c JOIN brews b ON b.id = c.shot_id WHERE b.deleted_at IS NULL AND b.method = 'espresso'",
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// Every filter brew's curve with its duration (their numbers come from
    /// `pull_domain::brew`, refreshed at startup).
    pub async fn filter_brew_curves(&self) -> Result<Vec<(CurveRow, i64)>> {
        let rows = sqlx::query_as::<_, CurveRow>(
            "SELECT c.shot_id, c.samples, c.n, c.samples_total, c.algo, c.first_drops_ds, c.mean_flow, c.peak_flow, c.end_flow, c.created_at, c.prebrew_dg, c.updated_at, c.origin, c.marks \
             FROM shot_curves c JOIN brews b ON b.id = c.shot_id WHERE b.method != 'espresso'",
        )
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            let d: i64 = sqlx::query_scalar("SELECT duration_ds FROM brews WHERE id = ?").bind(&r.shot_id).fetch_one(&self.pool).await?;
            out.push((r, d));
        }
        Ok(out)
    }

    /// Curves derived by an older algorithm.
    pub async fn stale_curves(&self, algo: i64) -> Result<Vec<CurveRow>> {
        Ok(sqlx::query_as::<_, CurveRow>(q!("SELECT {COLS} FROM shot_curves WHERE algo < ?")).bind(algo).fetch_all(&self.pool).await?)
    }

    pub async fn set_curve_derived(&self, shot_id: &str, algo: i64, d: &Derived) -> Result<()> {
        sqlx::query("UPDATE shot_curves SET algo = ?, first_drops_ds = ?, mean_flow = ?, peak_flow = ?, end_flow = ?, prebrew_dg = ? WHERE shot_id = ?")
            .bind(algo)
            .bind(d.first_drops_ds)
            .bind(d.mean_flow)
            .bind(d.peak_flow)
            .bind(d.end_flow)
            .bind(d.prebrew_dg)
            .bind(shot_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
