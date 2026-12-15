//! A machine's care log (migration 0022).

use serde::Serialize;
use sqlx::FromRow;

use crate::{Error, Result, Store, now};

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct CareEntry {
    pub id: String,
    pub machine_id: String,
    pub kind: String,
    pub at: i64,
    pub source: String,
    pub device_id: Option<String>,
    pub device_name: Option<String>,
    pub cycles: Option<i64>,
    pub duration_s: Option<i64>,
    pub note: String,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct NewCare {
    /// The originating device's id, else a new one.
    pub id: Option<String>,
    pub machine_id: String,
    pub kind: String,
    pub at: i64,
    pub source: String,
    pub device_id: Option<String>,
    pub cycles: Option<i64>,
    pub duration_s: Option<i64>,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CareAdded {
    New(String),
    /// This device already sent this id.
    Again(String),
}

const SELECT: &str = "SELECT c.id, c.machine_id, c.kind, c.at, c.source, c.device_id, d.name AS device_name, c.cycles, c.duration_s, c.note, c.created_at
FROM machine_care c LEFT JOIN devices d ON d.id = c.device_id";

impl Store {
    /// Newest first.
    pub async fn care_entries(&self, machine_id: &str, limit: i64) -> Result<Vec<CareEntry>> {
        Ok(sqlx::query_as::<_, CareEntry>(q!("{SELECT} WHERE c.machine_id = ? ORDER BY c.at DESC, c.created_at DESC LIMIT ?"))
            .bind(machine_id)
            .bind(limit)
            .fetch_all(&self.pool)
            .await?)
    }

    pub async fn add_care(&self, c: &NewCare) -> Result<CareAdded> {
        if !pull_domain::care::is_kind(&c.kind) {
            return Err(pull_domain::Invalid::new("unknown care kind").into());
        }
        if c.note.chars().count() > 500 {
            return Err(pull_domain::Invalid::new("note must be at most 500 characters").into());
        }
        if c.cycles.is_some_and(|n| !(0..=100).contains(&n)) || c.duration_s.is_some_and(|n| !(0..=3600).contains(&n)) {
            return Err(pull_domain::Invalid::new("cycles must be 0 to 100 and duration_s 0 to 3600").into());
        }
        if c.id.as_ref().is_some_and(|id| !pull_domain::is_id(id)) {
            return Err(pull_domain::Invalid::new("id must be 15 characters [a-z0-9]").into());
        }
        let id = c.id.clone().unwrap_or_else(pull_domain::new_id);
        let mut tx = self.pool.begin().await?;
        let r = sqlx::query(
            "INSERT INTO machine_care (id, machine_id, kind, at, source, device_id, cycles, duration_s, note, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT DO NOTHING",
        )
        .bind(&id)
        .bind(&c.machine_id)
        .bind(&c.kind)
        .bind(c.at)
        .bind(&c.source)
        .bind(&c.device_id)
        .bind(c.cycles)
        .bind(c.duration_s)
        .bind(c.note.trim())
        .bind(now())
        .execute(&mut *tx)
        .await?;
        if r.rows_affected() != 0 {
            tx.commit().await?;
            return Ok(CareAdded::New(id));
        }
        if c.id.is_some() {
            // Check the winning row after insert so concurrent writers cannot both claim it.
            let previous: Option<(String, Option<String>)> = sqlx::query_as("SELECT machine_id, device_id FROM machine_care WHERE id = ?")
                .bind(&id)
                .fetch_optional(&mut *tx)
                .await?;
            if previous != Some((c.machine_id.clone(), c.device_id.clone())) {
                return Err(Error::Conflict("Care id already used by another device or machine.".into()));
            }
        }
        tx.commit().await?;
        Ok(CareAdded::Again(id))
    }

    /// Change an entry's kind or note (e.g. the machine's program was a detergent run).
    pub async fn edit_care(&self, machine_id: &str, id: &str, kind: &str, note: &str) -> Result<()> {
        if !pull_domain::care::is_kind(kind) || note.chars().count() > 500 {
            return Err(pull_domain::Invalid::new("unknown kind, or a note over 500 characters").into());
        }
        let r = sqlx::query("UPDATE machine_care SET kind = ?, note = ? WHERE id = ? AND machine_id = ?").bind(kind).bind(note.trim()).bind(id).bind(machine_id).execute(&self.pool).await?;
        if r.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        Ok(())
    }

    /// Returns the trash entry for undo.
    pub async fn delete_care(&self, machine_id: &str, id: &str) -> Result<String> {
        let mut tx = self.pool.begin().await?;
        let rows = crate::trash::snapshot(&mut tx, "machine_care", "id", id).await?;
        let r = sqlx::query("DELETE FROM machine_care WHERE id = ? AND machine_id = ?").bind(id).bind(machine_id).execute(&mut *tx).await?;
        if r.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        let t = Store::put_trash(&mut tx, "rows", "Care entry", None, None, &serde_json::json!([crate::trash::step("machine_care", rows)]).to_string(), &[]).await?;
        tx.commit().await?;
        Ok(t)
    }

    /// The latest entry of any of these kinds (unix s).
    pub async fn last_care(&self, machine_id: &str, kinds: &[&str]) -> Result<Option<i64>> {
        let list = kinds.iter().map(|k| format!("'{}'", k.replace('\'', ""))).collect::<Vec<_>>().join(", ");
        Ok(sqlx::query_scalar(q!("SELECT MAX(at) FROM machine_care WHERE machine_id = ? AND kind IN ({list})")).bind(machine_id).fetch_one(&self.pool).await?)
    }

    /// Shots on this machine after `since`: every shot when it is the only
    /// machine, else the shots of the hubs set to it.
    pub async fn machine_shots_since(&self, machine_id: &str, only_machine: bool, since: i64) -> Result<i64> {
        let sql = if only_machine {
            "SELECT COUNT(*) FROM brews WHERE deleted_at IS NULL AND method = 'espresso' AND COALESCE(started_at, created_at) > ?"
        } else {
            "SELECT COUNT(*) FROM brews b JOIN hubs h ON h.device_id = b.device_id
             WHERE b.deleted_at IS NULL AND b.method = 'espresso' AND COALESCE(b.started_at, b.created_at) > ? AND h.machine_id = ?"
        };
        let q = sqlx::query_scalar(sql).bind(since);
        let q = if only_machine { q } else { q.bind(machine_id) };
        Ok(q.fetch_one(&self.pool).await?)
    }

    pub async fn set_care_settings(&self, machine_id: &str, unit: &str, backflush_every: Option<i64>, detergent_every: Option<i64>) -> Result<()> {
        if !pull_domain::care::UNITS.contains(&unit) {
            return Err(pull_domain::Invalid::new("unit must be shots or days").into());
        }
        let ok = |v: Option<i64>| v.is_none_or(|n| (1..=pull_domain::care::MAX_EVERY).contains(&n));
        if !ok(backflush_every) || !ok(detergent_every) {
            return Err(pull_domain::Invalid::new("an interval is 1 to 1000").into());
        }
        let r = sqlx::query("UPDATE machines SET care_unit = ?, backflush_every = ?, detergent_every = ?, updated_at = ? WHERE id = ?")
            .bind(unit)
            .bind(backflush_every)
            .bind(detergent_every)
            .bind(now())
            .bind(machine_id)
            .execute(&self.pool)
            .await?;
        if r.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        Ok(())
    }
}
