//! Undo for deletes: what a delete removed, kept for a while (`trash`).

use serde_json::Value;
use sqlx::{Row, SqliteConnection};

use crate::{Error, Result, Store, now};

/// How long a delete can be undone.
pub const TRASH_TTL: i64 = 24 * 3600;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Trashed {
    pub id: String,
    pub kind: String,
    /// What the toast names: "Shot", "Ethiopia Guji", "Log".
    pub label: String,
    pub entity: Option<String>,
    pub entity_id: Option<String>,
    pub payload: String,
    pub files: String,
    pub created_at: i64,
}

/// The tables a delete may keep rows of (names go into SQL text).
const TABLES: [&str; 9] = ["beans", "images", "grinders", "prep_tools", "machine_care", "hub_logs", "brewers", "recipes", "kettles"];

/// A table's columns, in order.
async fn columns(c: &mut SqliteConnection, table: &str) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar("SELECT name FROM pragma_table_info(?) ORDER BY cid").bind(table).fetch_all(&mut *c).await?)
}

fn ident(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

/// The rows of `table` where `col = val`, as a JSON array.
pub(crate) async fn snapshot(c: &mut SqliteConnection, table: &str, col: &str, val: &str) -> Result<Value> {
    debug_assert!(TABLES.contains(&table));
    let cols = columns(c, table).await?;
    let obj = cols.iter().map(|k| format!("'{}', {}", k.replace('\'', "''"), ident(k))).collect::<Vec<_>>().join(", ");
    let sql = format!("SELECT COALESCE(json_group_array(json_object({obj})), '[]') FROM {} WHERE {} = ?", ident(table), ident(col));
    let s: String = sqlx::query_scalar(sqlx::AssertSqlSafe(sql)).bind(val).fetch_one(&mut *c).await?;
    Ok(serde_json::from_str(&s).unwrap_or(Value::Array(vec![])))
}

/// One step of a 'rows' payload.
pub(crate) fn step(table: &str, rows: Value) -> Value {
    serde_json::json!({ "t": table, "rows": rows })
}

impl Store {
    /// Keep a delete for undo; returns the entry's id.
    pub(crate) async fn put_trash(c: &mut SqliteConnection, kind: &str, label: &str, entity: Option<&str>, entity_id: Option<&str>, payload: &str, files: &[String]) -> Result<String> {
        let id = pull_domain::new_id();
        sqlx::query("INSERT INTO trash (id, kind, label, entity, entity_id, payload, files, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(&id)
            .bind(kind)
            .bind(label)
            .bind(entity)
            .bind(entity_id)
            .bind(payload)
            .bind(serde_json::to_string(files).unwrap_or_else(|_| "[]".into()))
            .bind(now())
            .execute(&mut *c)
            .await?;
        Ok(id)
    }

    /// Keep something deleted elsewhere (a shot, a setting) for undo.
    pub async fn trash_note(&self, kind: &str, label: &str, entity_id: Option<&str>, payload: &str) -> Result<String> {
        let mut c = self.pool.acquire().await?;
        Store::put_trash(&mut c, kind, label, None, entity_id, payload, &[]).await
    }

    /// A trash entry that can still be undone.
    pub async fn trashed(&self, id: &str) -> Result<Trashed> {
        sqlx::query_as::<_, Trashed>("SELECT id, kind, label, entity, entity_id, payload, files, created_at FROM trash WHERE id = ? AND created_at > ?")
            .bind(id)
            .bind(now() - TRASH_TTL)
            .fetch_optional(&self.pool)
            .await?
            .ok_or(Error::NotFound)
    }

    /// Put a 'rows' entry back and drop it from the trash. Other kinds are
    /// put back by the caller, which then calls `forget_trash`.
    pub async fn restore_rows(&self, t: &Trashed) -> Result<()> {
        let steps: Vec<Value> = serde_json::from_str(&t.payload).map_err(|_| Error::Conflict("This can't be undone.".into()))?;
        let mut tx = self.pool.begin().await?;
        for s in &steps {
            let table = s["t"].as_str().unwrap_or_default();
            if !TABLES.contains(&table) {
                return Err(Error::Conflict("This can't be undone.".into()));
            }
            let rows = s["rows"].to_string();
            let cols = columns(&mut tx, table).await?;
            if cols.is_empty() {
                return Err(Error::Conflict("This can't be undone.".into()));
            }
            let names = cols.iter().map(|k| ident(k)).collect::<Vec<_>>().join(", ");
            let vals = cols.iter().map(|k| format!("value ->> '$.\"{}\"'", k.replace('"', "").replace('\'', "''"))).collect::<Vec<_>>().join(", ");
            let sql = format!("INSERT INTO {} ({names}) SELECT {vals} FROM json_each(?)", ident(table));
            sqlx::query(sqlx::AssertSqlSafe(sql)).bind(rows).execute(&mut *tx).await.map_err(|e| match e {
                sqlx::Error::Database(d) if d.is_unique_violation() => Error::Conflict("Can't undo: something with the same name exists now.".into()),
                e => e.into(),
            })?;
        }
        sqlx::query("DELETE FROM trash WHERE id = ?").bind(&t.id).execute(&mut *tx).await?;
        tx.commit().await?;
        if let (Some(e), Some(id)) = (&t.entity, &t.entity_id) {
            self.change(e, id, "upsert", None).await?;
        }
        Ok(())
    }

    pub async fn forget_trash(&self, id: &str) -> Result<()> {
        sqlx::query("DELETE FROM trash WHERE id = ?").bind(id).execute(&self.pool).await?;
        Ok(())
    }

    /// Drop expired entries; returns the image files they held back.
    pub async fn purge_trash(&self) -> Result<Vec<String>> {
        let cut = now() - TRASH_TTL;
        let rows = sqlx::query("SELECT files FROM trash WHERE created_at <= ?").bind(cut).fetch_all(&self.pool).await?;
        let files = rows.iter().flat_map(|r| serde_json::from_str::<Vec<String>>(r.get::<&str, _>(0)).unwrap_or_default()).collect();
        sqlx::query("DELETE FROM trash WHERE created_at <= ?").bind(cut).execute(&self.pool).await?;
        Ok(files)
    }

    /// Image files still held by a trash entry (not to be removed yet).
    pub async fn trash_holds_file(&self, sha: &str) -> Result<bool> {
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM trash t, json_each(t.files) f WHERE f.value = ?").bind(sha).fetch_one(&self.pool).await?;
        Ok(n > 0)
    }
}

#[cfg(test)]
mod tests {
    use crate::{BeanInput, NewImage, Store};

    #[tokio::test]
    async fn a_deleted_bag_comes_back_with_its_images() {
        let s = Store::memory().await.unwrap();
        let b = s.create_bean(&BeanInput { name: Some("Test Blend".into()), target_g: Some(36), roast_level: Some(Some("medium".into())), ..Default::default() }, None).await.unwrap();
        let sha = "a".repeat(64);
        s.add_image(&b.row.id, true, NewImage { sha256: &sha, mime: "image/png", width: 10, height: 20, bytes: 99, transparent: true }).await.unwrap();
        let t = s.delete_bean(&b.row.id, None).await.unwrap();
        assert!(s.bean(&b.row.id).await.is_err());
        assert!(s.trash_holds_file(&sha).await.unwrap());
        let entry = s.trashed(&t).await.unwrap();
        assert_eq!(entry.label, "Test Blend");
        s.restore_rows(&entry).await.unwrap();
        let back = s.bean(&b.row.id).await.unwrap();
        assert_eq!(back.row.roast_level.as_deref(), Some("medium"));
        let imgs = s.images(&b.row.id).await.unwrap();
        assert_eq!((imgs.len(), imgs[0].width, imgs[0].transparent), (1, 10, 1));
        assert!(s.trashed(&t).await.is_err(), "an undone entry is gone");
    }

    #[tokio::test]
    async fn undo_refuses_a_name_taken_since() {
        let s = Store::memory().await.unwrap();
        let g = s.add_grinder("Test Grinder", "", None).await.unwrap();
        let t = s.delete_grinder(&g.id, None).await.unwrap();
        s.add_grinder("test grinder", "", None).await.unwrap();
        let e = s.restore_rows(&s.trashed(&t).await.unwrap()).await.unwrap_err();
        assert!(matches!(e, crate::Error::Conflict(_)));
    }
}
