//! Grinders (migration 0024): a shot's grind is plain text, read as "this
//! setting on this grinder".

use serde::Serialize;
use sqlx::FromRow;

use crate::{Error, Result, Store, now};

#[derive(Debug, Clone, PartialEq, Eq, FromRow, Serialize)]
pub struct Grinder {
    pub id: String,
    pub name: String,
    pub note: String,
    pub archived_at: Option<i64>,
    /// New shots without an earlier grinder take this one.
    pub default_for_new: bool,
    pub created_at: i64,
    /// Shots on it (not deleted).
    pub shots: i64,
    /// The chosen drawing; None: automatic.
    pub picture: Option<String>,
}

impl Grinder {
    /// The drawing to show (`pull_domain::pictures`).
    pub fn picture_shown(&self) -> &'static str {
        pull_domain::pictures::shown(pull_domain::pictures::Kind::Grinder, self.picture.as_deref(), &[&self.name, &self.note], None)
    }
}

const SELECT: &str = "SELECT g.id, g.name, g.note, g.archived_at, g.default_for_new != 0 AS default_for_new, g.created_at, g.picture,
  (SELECT COUNT(*) FROM brews s WHERE s.grinder_id = g.id AND s.deleted_at IS NULL) AS shots
FROM grinders g";

fn check(name: &str, note: &str) -> Result<()> {
    if name.trim().is_empty() || name.chars().count() > 60 {
        return Err(pull_domain::Invalid::new("A grinder's name is 1 to 60 characters.").into());
    }
    if note.chars().count() > 500 {
        return Err(pull_domain::Invalid::new("The note is at most 500 characters.").into());
    }
    Ok(())
}

impl Store {
    /// In use first (the default on top), then by name.
    pub async fn grinders(&self) -> Result<Vec<Grinder>> {
        Ok(sqlx::query_as::<_, Grinder>(q!("{SELECT} ORDER BY g.archived_at IS NOT NULL, g.default_for_new DESC, g.name COLLATE NOCASE")).fetch_all(&self.pool).await?)
    }

    pub async fn grinder(&self, id: &str) -> Result<Grinder> {
        sqlx::query_as::<_, Grinder>(q!("{SELECT} WHERE g.id = ?")).bind(id).fetch_optional(&self.pool).await?.ok_or(Error::NotFound)
    }

    async fn grinder_name_free(&self, name: &str, except: &str) -> Result<()> {
        let taken: Option<String> = sqlx::query_scalar("SELECT id FROM grinders WHERE name = ? COLLATE NOCASE AND id != ?").bind(name).bind(except).fetch_optional(&self.pool).await?;
        if taken.is_some() {
            return Err(Error::Conflict(format!("There is already a grinder named {name}.")));
        }
        Ok(())
    }

    pub async fn add_grinder(&self, name: &str, note: &str, device: Option<&str>) -> Result<Grinder> {
        let (name, note) = (name.trim(), note.trim());
        check(name, note)?;
        self.grinder_name_free(name, "").await?;
        let id = pull_domain::new_id();
        let t = now();
        sqlx::query("INSERT INTO grinders (id, name, note, created_at, updated_at) VALUES (?, ?, ?, ?, ?)").bind(&id).bind(name).bind(note).bind(t).bind(t).execute(&self.pool).await?;
        self.change("grinder", &id, "upsert", device).await?;
        self.grinder(&id).await
    }

    pub async fn edit_grinder(&self, id: &str, name: &str, note: &str, device: Option<&str>) -> Result<Grinder> {
        let (name, note) = (name.trim(), note.trim());
        check(name, note)?;
        self.grinder(id).await?;
        self.grinder_name_free(name, id).await?;
        sqlx::query("UPDATE grinders SET name = ?, note = ?, updated_at = ? WHERE id = ?").bind(name).bind(note).bind(now()).bind(id).execute(&self.pool).await?;
        self.change("grinder", id, "upsert", device).await?;
        self.grinder(id).await
    }

    /// Archive (not offered for new shots, no longer the default) or bring back.
    pub async fn archive_grinder(&self, id: &str, archived: bool, device: Option<&str>) -> Result<()> {
        self.grinder(id).await?;
        sqlx::query("UPDATE grinders SET archived_at = ?, default_for_new = CASE WHEN ? THEN 0 ELSE default_for_new END, updated_at = ? WHERE id = ?")
            .bind(archived.then(now))
            .bind(archived)
            .bind(now())
            .bind(id)
            .execute(&self.pool)
            .await?;
        self.change("grinder", id, "upsert", device).await
    }

    /// Make this the default for new shots (or clear it with `false`).
    pub async fn set_default_grinder(&self, id: &str, default: bool, device: Option<&str>) -> Result<()> {
        let g = self.grinder(id).await?;
        if default && g.archived_at.is_some() {
            return Err(pull_domain::Invalid::new("Bring the grinder back before making it the default.").into());
        }
        let mut tx = self.pool.begin().await?;
        if default {
            sqlx::query("UPDATE grinders SET default_for_new = 0 WHERE default_for_new = 1").execute(&mut *tx).await?;
        }
        sqlx::query("UPDATE grinders SET default_for_new = ?, updated_at = ? WHERE id = ?").bind(default as i64).bind(now()).bind(id).execute(&mut *tx).await?;
        tx.commit().await?;
        self.change("grinder", id, "upsert", device).await
    }

    /// Only a grinder no shot used; otherwise archive it.
    pub async fn delete_grinder(&self, id: &str, device: Option<&str>) -> Result<String> {
        let g = self.grinder(id).await?;
        let any: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM brews WHERE grinder_id = ?").bind(id).fetch_one(&self.pool).await?;
        if any > 0 {
            return Err(Error::Conflict(format!("{} has {} brew(s); archive it instead.", g.name, any)));
        }
        let mut tx = self.pool.begin().await?;
        let payload = serde_json::json!([crate::trash::step("grinders", crate::trash::snapshot(&mut tx, "grinders", "id", id).await?)]);
        sqlx::query("DELETE FROM grinders WHERE id = ?").bind(id).execute(&mut *tx).await?;
        let t = Store::put_trash(&mut tx, "rows", &g.name, Some("grinder"), Some(id), &payload.to_string(), &[]).await?;
        tx.commit().await?;
        self.change("grinder", id, "delete", device).await?;
        Ok(t)
    }

    /// The grinder a new shot gets: the last shot's (whatever the bag; the
    /// grinder is the person's equipment), else the default one. Filter
    /// brews don't count (they may well use another grinder).
    pub async fn grinder_for_new(&self, except: &str) -> Result<Option<String>> {
        let last: Option<Option<String>> = sqlx::query_scalar(
            "SELECT grinder_id FROM brews WHERE id != ? AND deleted_at IS NULL AND grinder_id IS NOT NULL AND method = 'espresso'
             ORDER BY COALESCE(started_at, created_at) DESC, created_at DESC LIMIT 1",
        )
        .bind(except)
        .fetch_optional(&self.pool)
        .await?;
        if let Some(Some(g)) = last {
            return Ok(Some(g));
        }
        Ok(sqlx::query_scalar("SELECT id FROM grinders WHERE default_for_new = 1 AND archived_at IS NULL").fetch_optional(&self.pool).await?)
    }
}
