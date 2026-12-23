//! Kettles (migration 0035): what heated a filter brew's water. A plain
//! kettle is a name; a smart one has a kind and an address pull-web talks
//! to (`pull_service::kettle`). One may be the default for new brews.

use serde::Serialize;
use sqlx::FromRow;

use crate::{Error, Result, Store, now};

/// The smart kinds pull-web can talk to: (kind, label).
pub const KETTLE_KINDS: [(&str, &str); 1] = [("stagg_ekg_pro", "Fellow Stagg EKG Pro")];

#[derive(Debug, Clone, PartialEq, Eq, FromRow, Serialize)]
pub struct Kettle {
    pub id: String,
    pub name: String,
    /// A smart kind (`KETTLE_KINDS`), or None for a plain kettle.
    pub kind: Option<String>,
    /// Host name or IP of a smart kettle ('' for a plain one).
    pub address: String,
    pub note: String,
    /// New brews without an earlier kettle take this one.
    pub default_for_new: bool,
    pub archived_at: Option<i64>,
    pub created_at: i64,
    /// Brews with it (not deleted).
    pub brews: i64,
    /// The chosen drawing; None: automatic.
    pub picture: Option<String>,
}

impl Kettle {
    /// The drawing to show (`pull_domain::pictures`); a smart kettle's type
    /// says more than its name.
    pub fn picture_shown(&self) -> &'static str {
        pull_domain::pictures::shown(pull_domain::pictures::Kind::Kettle, self.picture.as_deref(), &[self.kind_label().unwrap_or(""), &self.name, &self.note], None)
    }

    /// Smart: a known kind and an address to reach it at.
    pub fn smart(&self) -> bool {
        self.kind.is_some() && !self.address.is_empty()
    }

    pub fn kind_label(&self) -> Option<&'static str> {
        let k = self.kind.as_deref()?;
        KETTLE_KINDS.iter().find(|(id, _)| *id == k).map(|(_, l)| *l)
    }
}

/// A kettle as typed (web form, API).
#[derive(Debug, Clone, Default)]
pub struct KettleInput {
    pub name: String,
    pub kind: Option<String>,
    pub address: String,
    pub note: String,
}

const SELECT: &str = "SELECT k.id, k.name, k.kind, k.address, k.note, k.default_for_new != 0 AS default_for_new, k.archived_at, k.created_at, k.picture,
  (SELECT COUNT(*) FROM brews s WHERE s.kettle_id = k.id AND s.deleted_at IS NULL) AS brews
FROM kettles k";

/// A host name or an IPv4/IPv6 address, nothing else (no scheme, path or
/// port tricks: pull-web builds the URL itself).
fn check_address(a: &str) -> bool {
    a.len() <= 200 && a.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'))
}

fn check(k: &KettleInput) -> Result<KettleInput> {
    let name = k.name.trim().to_owned();
    let note = k.note.trim().to_owned();
    let address = k.address.trim().trim_start_matches("http://").trim_end_matches('/').to_owned();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(pull_domain::Invalid::new("A kettle's name is 1 to 60 characters.").into());
    }
    crate::prep::check_text("The note", &note, 200)?;
    let kind = k.kind.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
    if let Some(kd) = &kind
        && !KETTLE_KINDS.iter().any(|(id, _)| id == kd)
    {
        return Err(pull_domain::Invalid::new("Unknown kettle type.").into());
    }
    if kind.is_some() && address.is_empty() {
        return Err(pull_domain::Invalid::new("A smart kettle needs its address (a host name or IP).").into());
    }
    if !check_address(&address) {
        return Err(pull_domain::Invalid::new("The address is a host name or IP, like fellow-ekg-pro.lan or 192.168.1.40.").into());
    }
    let address = if kind.is_some() { address } else { String::new() };
    Ok(KettleInput { name, kind, address, note })
}

impl Store {
    /// In use first (the default on top), then by name.
    pub async fn kettles(&self) -> Result<Vec<Kettle>> {
        Ok(sqlx::query_as::<_, Kettle>(q!("{SELECT} ORDER BY k.archived_at IS NOT NULL, k.default_for_new DESC, k.name COLLATE NOCASE")).fetch_all(&self.pool).await?)
    }

    pub async fn kettle(&self, id: &str) -> Result<Kettle> {
        sqlx::query_as::<_, Kettle>(q!("{SELECT} WHERE k.id = ?")).bind(id).fetch_optional(&self.pool).await?.ok_or(Error::NotFound)
    }

    async fn kettle_name_free(&self, name: &str, except: &str) -> Result<()> {
        let taken: Option<String> = sqlx::query_scalar("SELECT id FROM kettles WHERE name = ? COLLATE NOCASE AND id != ?").bind(name).bind(except).fetch_optional(&self.pool).await?;
        if taken.is_some() {
            return Err(Error::Conflict(format!("There is already a kettle named {name}.")));
        }
        Ok(())
    }

    /// The first kettle becomes the default.
    pub async fn add_kettle(&self, k: &KettleInput, device: Option<&str>) -> Result<Kettle> {
        let k = check(k)?;
        self.kettle_name_free(&k.name, "").await?;
        let id = pull_domain::new_id();
        let t = now();
        let first: i64 = sqlx::query_scalar("SELECT COUNT(*) = 0 FROM kettles").fetch_one(&self.pool).await?;
        sqlx::query("INSERT INTO kettles (id, name, kind, address, note, default_for_new, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(&id)
            .bind(&k.name)
            .bind(&k.kind)
            .bind(&k.address)
            .bind(&k.note)
            .bind(first)
            .bind(t)
            .bind(t)
            .execute(&self.pool)
            .await?;
        self.change("kettle", &id, "upsert", device).await?;
        self.kettle(&id).await
    }

    pub async fn edit_kettle(&self, id: &str, k: &KettleInput, device: Option<&str>) -> Result<Kettle> {
        let k = check(k)?;
        self.kettle(id).await?;
        self.kettle_name_free(&k.name, id).await?;
        sqlx::query("UPDATE kettles SET name = ?, kind = ?, address = ?, note = ?, updated_at = ? WHERE id = ?")
            .bind(&k.name)
            .bind(&k.kind)
            .bind(&k.address)
            .bind(&k.note)
            .bind(now())
            .bind(id)
            .execute(&self.pool)
            .await?;
        self.change("kettle", id, "upsert", device).await?;
        self.kettle(id).await
    }

    /// Archive (not offered for new brews, no longer the default) or bring back.
    pub async fn archive_kettle(&self, id: &str, archived: bool, device: Option<&str>) -> Result<()> {
        self.kettle(id).await?;
        sqlx::query("UPDATE kettles SET archived_at = ?, default_for_new = CASE WHEN ? THEN 0 ELSE default_for_new END, updated_at = ? WHERE id = ?")
            .bind(archived.then(now))
            .bind(archived)
            .bind(now())
            .bind(id)
            .execute(&self.pool)
            .await?;
        self.change("kettle", id, "upsert", device).await
    }

    /// Make this the default for new brews (or clear it with `false`).
    pub async fn set_default_kettle(&self, id: &str, default: bool, device: Option<&str>) -> Result<()> {
        let k = self.kettle(id).await?;
        if default && k.archived_at.is_some() {
            return Err(pull_domain::Invalid::new("Bring the kettle back before making it the default.").into());
        }
        let mut tx = self.pool.begin().await?;
        if default {
            sqlx::query("UPDATE kettles SET default_for_new = 0 WHERE default_for_new = 1").execute(&mut *tx).await?;
        }
        sqlx::query("UPDATE kettles SET default_for_new = ?, updated_at = ? WHERE id = ?").bind(default as i64).bind(now()).bind(id).execute(&mut *tx).await?;
        tx.commit().await?;
        self.change("kettle", id, "upsert", device).await
    }

    /// Only a kettle no brew used; otherwise archive it.
    pub async fn delete_kettle(&self, id: &str, device: Option<&str>) -> Result<String> {
        let k = self.kettle(id).await?;
        let any: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM brews WHERE kettle_id = ?").bind(id).fetch_one(&self.pool).await?;
        if any > 0 {
            return Err(Error::Conflict(format!("{} has {} brew(s); archive it instead.", k.name, any)));
        }
        let mut tx = self.pool.begin().await?;
        let payload = serde_json::json!([crate::trash::step("kettles", crate::trash::snapshot(&mut tx, "kettles", "id", id).await?)]);
        sqlx::query("DELETE FROM kettles WHERE id = ?").bind(id).execute(&mut *tx).await?;
        let t = Store::put_trash(&mut tx, "rows", &k.name, Some("kettle"), Some(id), &payload.to_string(), &[]).await?;
        tx.commit().await?;
        self.change("kettle", id, "delete", device).await?;
        Ok(t)
    }

    /// The kettle a new filter brew gets: the last filter brew's, else the
    /// default one (archived kettles are skipped).
    pub async fn kettle_for_new(&self, except: &str) -> Result<Option<String>> {
        let last: Option<Option<String>> = sqlx::query_scalar(
            "SELECT s.kettle_id FROM brews s JOIN kettles k ON k.id = s.kettle_id
             WHERE s.id != ? AND s.deleted_at IS NULL AND s.method != 'espresso' AND k.archived_at IS NULL
             ORDER BY COALESCE(s.started_at, s.created_at) DESC, s.created_at DESC, s.rowid DESC LIMIT 1",
        )
        .bind(except)
        .fetch_optional(&self.pool)
        .await?;
        if let Some(Some(k)) = last {
            return Ok(Some(k));
        }
        Ok(sqlx::query_scalar("SELECT id FROM kettles WHERE default_for_new = 1 AND archived_at IS NULL").fetch_optional(&self.pool).await?)
    }

    /// Put every filter brew without a kettle on this one (the first smart
    /// kettle, when all brews so far used it). Returns how many changed.
    pub async fn backfill_kettle(&self, id: &str) -> Result<u64> {
        self.kettle(id).await?;
        let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM brews WHERE method != 'espresso' AND kettle_id IS NULL AND deleted_at IS NULL").fetch_all(&self.pool).await?;
        for b in &ids {
            sqlx::query("UPDATE brews SET kettle_id = ?, updated_at = ? WHERE id = ?").bind(id).bind(now()).bind(b).execute(&self.pool).await?;
            self.change("brew", b, "upsert", None).await?;
        }
        Ok(ids.len() as u64)
    }
}
