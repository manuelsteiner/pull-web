use pull_domain::{Ended, Source, rules};
use sqlx::FromRow;

use crate::{Error, Result, Store, now};

#[derive(Debug, Clone, FromRow)]
pub struct Brew {
    pub id: String,
    pub method: String,
    pub bean_id: Option<String>,
    pub bean_name: Option<String>,
    pub roaster_name: Option<String>,
    pub started_at: Option<i64>,
    pub duration_ds: i64,
    pub yield_dg: Option<i64>,
    pub target_g: Option<i64>,
    pub source: Option<String>,
    pub ended: Option<String>,
    pub dose_dg: Option<i64>,
    pub grind: String,
    pub rating: Option<i64>,
    pub note: String,
    pub device_id: Option<String>,
    pub device_name: Option<String>,
    pub device_kind: Option<String>,
    pub device_platform: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    /// Pre-brewing it was pulled with, in 0.1 s (pump on, pause).
    pub pre_brew_in_ds: Option<i64>,
    pub pre_brew_out_ds: Option<i64>,
    /// The coffee boiler at the pull, °C (from the hub).
    pub boiler_current_c: Option<f64>,
    pub boiler_target_c: Option<f64>,
    /// The puck prep steps with the tools' names, as JSON (see [`Brew::prep`]).
    pub prep_json: String,
    /// The grinder `grind` was set on.
    pub grinder_id: Option<String>,
    pub grinder_name: Option<String>,
}

impl Brew {
    /// `(in, out)` in 0.1 s, when the shot had pre-brewing.
    pub fn pre_brew(&self) -> Option<(i64, i64)> {
        Some((self.pre_brew_in_ds?, self.pre_brew_out_ds?))
    }

    /// The puck prep steps, in order.
    pub fn prep(&self) -> Vec<crate::PrepStep> {
        serde_json::from_str(&self.prep_json).unwrap_or_default()
    }

    /// Start time, or the server's receive time when the clock wasn't set.
    pub fn when(&self) -> i64 {
        self.started_at.unwrap_or(self.created_at)
    }
}

/// A shot as a device uploads it.
#[derive(Debug, Clone)]
pub struct NewBrew {
    pub id: String,
    pub device_id: Option<String>,
    pub started_at: Option<i64>,
    pub duration_ds: i64,
    pub yield_dg: Option<i64>,
    pub target_g: Option<i64>,
    pub bean_id: Option<String>,
    pub source: Option<Source>,
    pub ended: Ended,
    pub rating: Option<i64>,
    pub grind: Option<String>,
    pub dose_dg: Option<i64>,
    pub note: Option<String>,
    /// Pre-brewing `(in, out)` in 0.1 s.
    pub pre_brew: Option<(i64, i64)>,
    /// The coffee boiler at the pull, °C: `(current, target)`.
    pub boiler: Option<pull_domain::shot::Boiler>,
}

/// An edit from the phone, web or MCP. `None` = unchanged.
#[derive(Debug, Clone, Default)]
pub struct BrewEdit {
    pub bean_id: Option<Option<String>>,
    pub dose_dg: Option<Option<i64>>,
    pub grind: Option<String>,
    pub rating: Option<Option<i64>>,
    pub note: Option<String>,
    pub yield_dg: Option<Option<i64>>,
    /// The whole list of steps, in order (empty: no prep).
    pub prep: Option<Vec<crate::PrepEntry>>,
    /// The grinder (`Some(None)`: none). A grind nobody typed follows it.
    pub grinder_id: Option<Option<String>>,
}

#[derive(Debug, Clone, Default)]
pub struct ShotQuery {
    pub bean_id: Option<String>,
    /// Cursor: shots strictly before this (when, id).
    pub before: Option<(i64, String)>,
    pub limit: i64,
}

const SELECT: &str = "
SELECT s.id, s.method, s.bean_id, b.name AS bean_name, r.name AS roaster_name, s.started_at, s.duration_ds, s.yield_dg,
  s.target_g, s.source, s.ended, s.dose_dg, s.grind, s.rating, s.note, s.device_id, d.name AS device_name, d.kind AS device_kind,
  d.platform AS device_platform,
  s.created_at, s.updated_at, s.deleted_at, s.pre_brew_in_ds, s.pre_brew_out_ds, s.boiler_current_c, s.boiler_target_c,
  (SELECT json_group_array(json_object('tool_id', j.value->>'tool', 'name', COALESCE(t.name, '?'), 'setting', COALESCE(j.value->>'setting', '')) ORDER BY j.key)
     FROM json_each(s.prep) j LEFT JOIN prep_tools t ON t.id = j.value->>'tool') AS prep_json,
  s.grinder_id, g.name AS grinder_name
FROM brews s
LEFT JOIN grinders g ON g.id = s.grinder_id
LEFT JOIN beans b ON b.id = s.bean_id
LEFT JOIN roasters r ON r.id = b.roaster_id
LEFT JOIN devices d ON d.id = s.device_id";

/// Outcome of a device upload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Created {
    /// Stored; `bean_missing` when the bean id was unknown and dropped.
    New { bean_missing: bool },
    /// This device already sent this id.
    Again,
}

impl Store {
    pub async fn brew(&self, id: &str) -> Result<Brew> {
        sqlx::query_as::<_, Brew>(q!("{SELECT} WHERE s.id = ?")).bind(id).fetch_optional(&self.pool).await?.ok_or(Error::NotFound)
    }

    /// Dose from the bean; grind from the last shot of this bag on the same
    /// grinder, else of the same coffee (name + roaster) on it. A grind from
    /// another grinder means nothing here.
    pub async fn defaults_for(&self, bean_id: &str, grinder: Option<&str>, except: &str) -> Result<(Option<i64>, String)> {
        let row = sqlx::query_as::<_, (Option<i64>, String, Option<String>)>("SELECT dose_dg, name, roaster_id FROM beans WHERE id = ?")
            .bind(bean_id)
            .fetch_optional(&self.pool)
            .await?;
        let Some((dose, name, roaster)) = row else { return Ok((None, String::new())) };
        let same_bag: Option<String> = sqlx::query_scalar(
            "SELECT grind FROM brews WHERE bean_id = ? AND grinder_id IS ? AND grind != '' AND id != ? AND deleted_at IS NULL
             ORDER BY COALESCE(started_at, created_at) DESC, created_at DESC LIMIT 1",
        )
        .bind(bean_id)
        .bind(grinder)
        .bind(except)
        .fetch_optional(&self.pool)
        .await?;
        let same_coffee: Option<String> = sqlx::query_scalar(
            "SELECT s.grind FROM brews s JOIN beans b ON b.id = s.bean_id
             WHERE b.name = ? AND b.roaster_id IS ? AND s.grinder_id IS ? AND s.grind != '' AND s.id != ? AND s.deleted_at IS NULL
             ORDER BY COALESCE(s.started_at, s.created_at) DESC, s.created_at DESC LIMIT 1",
        )
        .bind(&name)
        .bind(&roaster)
        .bind(grinder)
        .bind(except)
        .fetch_optional(&self.pool)
        .await?;
        Ok((dose, rules::default_grind(same_bag, same_coffee)))
    }

    async fn existing_brew_upload(&self, b: &NewBrew) -> Result<Option<Created>> {
        let row: Option<(Option<String>, bool)> =
            sqlx::query_as("SELECT device_id, source IS NULL FROM brews WHERE id = ?")
                .bind(&b.id)
                .fetch_optional(&self.pool)
                .await?;
        match row {
            None => Ok(None),
            Some((device, _)) if device != b.device_id => Err(Error::Conflict("Shot id already used by another device.".into())),
            Some((_, manual)) if manual != b.source.is_none() => Err(Error::Conflict("Shot id already used for a different entry type.".into())),
            Some(_) => Ok(Some(Created::Again)),
        }
    }

    /// A retry must match the original device and entry type.
    pub async fn create_brew(&self, b: &NewBrew) -> Result<Created> {
        if let Some(existing) = self.existing_brew_upload(b).await? {
            return Ok(existing);
        }
        let mut bean_missing = false;
        let bean = match &b.bean_id {
            Some(id) if !id.is_empty() => {
                if self.bean_exists(id).await? {
                    Some(id.clone())
                } else {
                    bean_missing = true;
                    None
                }
            }
            _ => None,
        };
        let grinder = self.grinder_for_new(&b.id).await?;
        let (dose, grind) = match &bean {
            Some(id) => self.defaults_for(id, grinder.as_deref(), &b.id).await?,
            None => (None, String::new()),
        };
        let prep = self.default_prep(&b.id).await?;
        let t = now();
        let inserted = sqlx::query(
            "INSERT INTO brews (id, bean_id, started_at, duration_ds, yield_dg, target_g, source, ended, dose_dg, grind, rating, note,
               device_id, created_at, updated_at, grind_set_by_hand, dose_set_by_hand, pre_brew_in_ds, pre_brew_out_ds, boiler_current_c, boiler_target_c, prep, grinder_id)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO NOTHING",
        )
        .bind(&b.id)
        .bind(&bean)
        .bind(b.started_at)
        .bind(b.duration_ds)
        .bind(b.yield_dg)
        .bind(b.target_g)
        .bind(b.source.map(Source::as_str))
        .bind(b.ended.as_str())
        .bind(b.dose_dg.or(dose))
        .bind(b.grind.clone().unwrap_or(grind))
        .bind(b.rating)
        .bind(b.note.as_deref().unwrap_or(""))
        .bind(&b.device_id)
        .bind(t)
        .bind(t)
        .bind(b.grind.is_some() as i64)
        .bind(b.dose_dg.is_some() as i64)
        .bind(b.pre_brew.map(|p| p.0))
        .bind(b.pre_brew.map(|p| p.1))
        .bind(b.boiler.and_then(|b| b.0))
        .bind(b.boiler.and_then(|b| b.1))
        .bind(prep)
        .bind(&grinder)
        .execute(&self.pool)
        .await?;
        if inserted.rows_affected() == 0 {
            return self.existing_brew_upload(b).await?
                .ok_or_else(|| Error::Conflict("Shot id already in use.".into()));
        }
        self.change("brew", &b.id, "upsert", b.device_id.as_deref()).await?;
        Ok(Created::New { bean_missing })
    }

    /// The hub's own correction: bean (its done-screen swipe) and/or the late
    /// yield. A bean change takes the new bean's dose and grind for fields
    /// nobody typed. Only shots this device saved. Returns `bean_missing`.
    pub async fn hub_patch(&self, device: &str, id: &str, bean: Option<Option<String>>, yield_dg: Option<i64>) -> Result<bool> {
        let row = sqlx::query_as::<_, (Option<String>, i64, i64, Option<String>)>("SELECT device_id, grind_set_by_hand, dose_set_by_hand, grinder_id FROM brews WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        let Some((Some(owner), grind_hand, dose_hand, grinder)) = row else { return Err(Error::NotFound) };
        if owner != device {
            return Err(Error::NotFound);
        }
        let mut bean_missing = false;
        if let Some(bean) = bean {
            let bean = match bean {
                Some(b) if !b.is_empty() => {
                    if self.bean_exists(&b).await? {
                        Some(b)
                    } else {
                        bean_missing = true;
                        None
                    }
                }
                _ => None,
            };
            let (dose, grind) = match &bean {
                Some(b) => self.defaults_for(b, grinder.as_deref(), id).await?,
                None => (None, String::new()),
            };
            sqlx::query(
                "UPDATE brews SET bean_id = ?,
                   dose_dg = CASE WHEN ? THEN dose_dg ELSE ? END,
                   grind = CASE WHEN ? THEN grind ELSE ? END,
                   updated_at = ? WHERE id = ?",
            )
            .bind(&bean)
            .bind(dose_hand != 0)
            .bind(dose)
            .bind(grind_hand != 0)
            .bind(grind)
            .bind(now())
            .bind(id)
            .execute(&self.pool)
            .await?;
        }
        if let Some(y) = yield_dg {
            sqlx::query("UPDATE brews SET yield_dg = ?, updated_at = ? WHERE id = ?").bind(y).bind(now()).bind(id).execute(&self.pool).await?;
        }
        self.change("brew", id, "upsert", Some(device)).await?;
        Ok(bean_missing)
    }

    /// An edit from the phone, web or MCP. A bean correction fills dose and
    /// grind from the new bean only where nobody typed a value.
    pub async fn edit_brew(&self, id: &str, e: &BrewEdit, device: Option<&str>) -> Result<Brew> {
        let cur = self.brew(id).await?;
        // Reads first: the transaction below holds the only connection in tests.
        if let Some(Some(g)) = &e.grinder_id {
            self.grinder(g).await.map_err(|_| pull_domain::Invalid::new("unknown grinder"))?;
        }
        // The grinder after this edit; a new bean or grinder refills what nobody typed.
        let grinder: Option<String> = e.grinder_id.clone().unwrap_or(cur.grinder_id.clone());
        let bean_after: Option<String> = e.bean_id.clone().unwrap_or(cur.bean_id.clone());
        let defaults = if e.bean_id.is_some() || e.grinder_id.is_some() {
            match &bean_after {
                Some(b) => {
                    if !self.bean_exists(b).await? {
                        return Err(pull_domain::Invalid::new("unknown bean").into());
                    }
                    Some(self.defaults_for(b, grinder.as_deref(), id).await?)
                }
                None => Some((None, String::new())),
            }
        } else {
            None
        };
        let prep = match &e.prep {
            Some(p) => Some(self.clean_prep(p).await?),
            None => None,
        };
        let mut tx = self.pool.begin().await?;
        if let Some(g) = &e.grinder_id {
            sqlx::query("UPDATE brews SET grinder_id = ? WHERE id = ?").bind(g).bind(id).execute(&mut *tx).await?;
        }
        if e.grinder_id.is_some() && e.bean_id.is_none() {
            // Only the grinder changed: the grind follows it unless typed.
            let grind = defaults.as_ref().map(|d| d.1.clone()).unwrap_or_default();
            sqlx::query("UPDATE brews SET grind = CASE WHEN grind_set_by_hand = 1 THEN grind ELSE ? END WHERE id = ?").bind(grind).bind(id).execute(&mut *tx).await?;
        }
        if let (Some(bean), Some((dose, grind))) = (&e.bean_id, defaults) {
            sqlx::query(
                "UPDATE brews SET bean_id = ?,
                   dose_dg = CASE WHEN dose_set_by_hand = 1 THEN dose_dg ELSE ? END,
                   grind = CASE WHEN grind_set_by_hand = 1 THEN grind ELSE ? END WHERE id = ?",
            )
            .bind(bean)
            .bind(dose)
            .bind(grind)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        }
        if let Some(d) = e.dose_dg {
            if let Some(v) = d
                && !(0..=400).contains(&v)
            {
                return Err(pull_domain::Invalid::new("dose must be 0 to 40.0 g").into());
            }
            sqlx::query("UPDATE brews SET dose_dg = ?, dose_set_by_hand = 1 WHERE id = ?").bind(d).bind(id).execute(&mut *tx).await?;
        }
        if let Some(g) = &e.grind {
            if g.chars().count() > 40 {
                return Err(pull_domain::Invalid::new("grind must be at most 40 characters").into());
            }
            sqlx::query("UPDATE brews SET grind = ?, grind_set_by_hand = 1 WHERE id = ?").bind(g.trim()).bind(id).execute(&mut *tx).await?;
        }
        if let Some(p) = prep {
            sqlx::query("UPDATE brews SET prep = ?, prep_set_by_hand = 1 WHERE id = ?").bind(p).bind(id).execute(&mut *tx).await?;
        }
        if let Some(r) = e.rating {
            if let Some(v) = r {
                pull_domain::Rating::new(v)?;
            }
            sqlx::query("UPDATE brews SET rating = ? WHERE id = ?").bind(r).bind(id).execute(&mut *tx).await?;
        }
        if let Some(n) = &e.note {
            if n.chars().count() > 2000 {
                return Err(pull_domain::Invalid::new("note must be at most 2000 characters").into());
            }
            sqlx::query("UPDATE brews SET note = ? WHERE id = ?").bind(n).bind(id).execute(&mut *tx).await?;
        }
        if let Some(y) = e.yield_dg {
            sqlx::query("UPDATE brews SET yield_dg = ? WHERE id = ?").bind(y).bind(id).execute(&mut *tx).await?;
        }
        sqlx::query("UPDATE brews SET updated_at = ? WHERE id = ?").bind(now()).bind(&cur.id).execute(&mut *tx).await?;
        tx.commit().await?;
        self.change("brew", id, "upsert", device).await?;
        self.brew(id).await
    }

    pub async fn delete_brew(&self, id: &str, undo: bool, device: Option<&str>) -> Result<()> {
        let res = sqlx::query("UPDATE brews SET deleted_at = ?, updated_at = ? WHERE id = ?")
            .bind((!undo).then(now))
            .bind(now())
            .bind(id)
            .execute(&self.pool)
            .await?;
        if res.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        self.change("brew", id, if undo { "upsert" } else { "delete" }, device).await
    }

    /// Shots a device saved with their time (start, else receipt) in
    /// `from..=to` (unix s), and nothing else.
    pub async fn device_shot_ids(&self, device_id: &str, from: i64, to: i64) -> Result<Vec<String>> {
        Ok(sqlx::query_scalar("SELECT id FROM brews WHERE device_id = ? AND COALESCE(started_at, created_at) BETWEEN ? AND ? ORDER BY COALESCE(started_at, created_at)")
            .bind(device_id)
            .bind(from)
            .bind(to)
            .fetch_all(&self.pool)
            .await?)
    }

    /// Delete these shots for good (their curves go with them); the change
    /// feed records each as deleted so apps drop them.
    pub async fn purge_brews(&self, ids: &[String]) -> Result<u64> {
        let mut tx = self.pool.begin().await?;
        let t = now();
        let mut n = 0;
        for id in ids {
            n += sqlx::query("DELETE FROM brews WHERE id = ?").bind(id).execute(&mut *tx).await?.rows_affected();
            sqlx::query("INSERT INTO changes (entity, entity_id, op, device_id, at) VALUES ('brew', ?, 'delete', NULL, ?)").bind(id).bind(t).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(n)
    }

    /// Shots, newest first, not deleted.
    pub async fn shots(&self, q: &ShotQuery) -> Result<Vec<Brew>> {
        let mut sql = format!("{SELECT} WHERE s.deleted_at IS NULL AND s.method = 'espresso'");
        if q.bean_id.is_some() {
            sql.push_str(" AND s.bean_id = ?");
        }
        if q.before.is_some() {
            sql.push_str(" AND (COALESCE(s.started_at, s.created_at), s.id) < (?, ?)");
        }
        sql.push_str(" ORDER BY COALESCE(s.started_at, s.created_at) DESC, s.id DESC LIMIT ?");
        let mut query = sqlx::query_as::<_, Brew>(sqlx::AssertSqlSafe(sql));
        if let Some(b) = &q.bean_id {
            query = query.bind(b);
        }
        if let Some((w, id)) = &q.before {
            query = query.bind(*w).bind(id);
        }
        Ok(query.bind(if q.limit > 0 { q.limit } else { 50 }).fetch_all(&self.pool).await?)
    }

    /// A hub-saved shot matching a phone's view of it: identical duration,
    /// start within `window_s` (or, without a start, received within it).
    pub async fn match_shots(&self, duration_ds: i64, started_at: Option<i64>, ended_after: Option<i64>, window_s: i64) -> Result<Vec<Brew>> {
        let window = window_s.clamp(0, 600);
        let rows = if let Some(t) = started_at {
            sqlx::query_as::<_, Brew>(q!(
                "{SELECT} WHERE s.deleted_at IS NULL AND s.duration_ds = ? AND s.started_at BETWEEN ? AND ? AND d.kind = 'hub' ORDER BY s.started_at"
            ))
            .bind(duration_ds)
            .bind(t - window)
            .bind(t + window)
            .fetch_all(&self.pool)
            .await?
        } else if let Some(t) = ended_after {
            sqlx::query_as::<_, Brew>(q!(
                "{SELECT} WHERE s.deleted_at IS NULL AND s.duration_ds = ? AND s.created_at BETWEEN ? AND ? AND d.kind = 'hub' ORDER BY s.created_at"
            ))
            .bind(duration_ds)
            .bind(t)
            .bind(t + window)
            .fetch_all(&self.pool)
            .await?
        } else {
            Vec::new()
        };
        Ok(rows)
    }
}
