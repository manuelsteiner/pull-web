//! Prep: the owner's tools and each brew's steps (migration 0020). Tools
//! serve espresso (puck prep), filter (papers, rinse, water) or both
//! (migration 0033).

use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::{Error, Result, Store, now};

/// A distributor, WDT, a tamper, a puck screen… with the setting it
/// usually runs at.
#[derive(Debug, Clone, PartialEq, Eq, FromRow, Serialize)]
pub struct PrepTool {
    pub id: String,
    pub name: String,
    /// What a new step with this tool starts with (e.g. a distributor's setting).
    pub setting: String,
    pub note: String,
    pub archived_at: Option<i64>,
    /// Shots that used it.
    pub shots: i64,
    /// `espresso`, `filter` or `both`.
    pub mode: String,
    /// The chosen drawing; None: automatic.
    pub picture: Option<String>,
}

impl PrepTool {
    /// The drawing to show (`pull_domain::pictures`).
    pub fn picture_shown(&self) -> &'static str {
        pull_domain::pictures::shown(pull_domain::pictures::Kind::Prep, self.picture.as_deref(), &[&self.name, &self.note], None)
    }

    /// Offered for espresso shots (puck prep).
    pub fn for_espresso(&self) -> bool {
        self.mode != "filter"
    }

    /// Offered for filter brews.
    pub fn for_filter(&self) -> bool {
        self.mode != "espresso"
    }
}

/// The modes a prep tool can serve.
pub const PREP_MODES: [&str; 3] = ["espresso", "filter", "both"];

/// One step of a shot's prep, as stored: the tool and its setting then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrepEntry {
    pub tool: String,
    #[serde(default)]
    pub setting: String,
}

/// One step as shown: with the tool's current name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrepStep {
    pub tool_id: String,
    pub name: String,
    #[serde(default)]
    pub setting: String,
}

impl PrepStep {
    /// "Cera+ 4", "WDT".
    pub fn label(&self) -> String {
        if self.setting.is_empty() { self.name.clone() } else { format!("{} {}", self.name, self.setting) }
    }
}

/// "Cera+ 4 · WDT · Tamp", or empty.
pub fn prep_label(steps: &[PrepStep]) -> String {
    steps.iter().map(PrepStep::label).collect::<Vec<_>>().join(" · ")
}

pub(crate) fn check_text(what: &str, v: &str, max: usize) -> Result<()> {
    if v.chars().count() > max || v.chars().any(char::is_control) {
        return Err(pull_domain::Invalid::new(format!("{what} must be at most {max} characters")).into());
    }
    Ok(())
}

const TOOL: &str = "SELECT t.id, t.name, t.setting, t.note, t.archived_at, t.mode, t.picture,
  (SELECT COUNT(*) FROM brews s, json_each(s.prep) j WHERE s.deleted_at IS NULL AND j.value->>'tool' = t.id) AS shots
FROM prep_tools t";

impl Store {
    /// All tools, in use first, then by name.
    pub async fn prep_tools(&self) -> Result<Vec<PrepTool>> {
        Ok(sqlx::query_as::<_, PrepTool>(q!("{TOOL} ORDER BY t.archived_at IS NOT NULL, t.name COLLATE NOCASE")).fetch_all(&self.pool).await?)
    }

    pub async fn prep_tool(&self, id: &str) -> Result<PrepTool> {
        sqlx::query_as::<_, PrepTool>(q!("{TOOL} WHERE t.id = ?")).bind(id).fetch_optional(&self.pool).await?.ok_or(Error::NotFound)
    }

    fn check_tool(name: &str, setting: &str, note: &str) -> Result<()> {
        if name.trim().is_empty() {
            return Err(pull_domain::Invalid::new("A tool needs a name.").into());
        }
        check_text("The name", name, 40)?;
        check_text("The setting", setting, 40)?;
        check_text("The note", note, 200)
    }

    async fn name_free(&self, name: &str, except: &str) -> Result<()> {
        let taken: Option<String> = sqlx::query_scalar("SELECT id FROM prep_tools WHERE name = ? COLLATE NOCASE AND id != ?").bind(name).bind(except).fetch_optional(&self.pool).await?;
        if taken.is_some() {
            return Err(Error::Conflict(format!("There is already a tool named {name}.")));
        }
        Ok(())
    }

    pub async fn add_prep_tool(&self, name: &str, setting: &str, note: &str) -> Result<PrepTool> {
        let (name, setting, note) = (name.trim(), setting.trim(), note.trim());
        Self::check_tool(name, setting, note)?;
        self.name_free(name, "").await?;
        let id = pull_domain::id::new_id();
        let t = now();
        sqlx::query("INSERT INTO prep_tools (id, name, setting, note, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?)")
            .bind(&id)
            .bind(name)
            .bind(setting)
            .bind(note)
            .bind(t)
            .bind(t)
            .execute(&self.pool)
            .await?;
        self.change("prep_tool", &id, "upsert", None).await?;
        self.prep_tool(&id).await
    }

    /// Rename or change the default setting; shots show the new name, their
    /// settings stay as they were.
    pub async fn edit_prep_tool(&self, id: &str, name: &str, setting: &str, note: &str) -> Result<PrepTool> {
        let (name, setting, note) = (name.trim(), setting.trim(), note.trim());
        Self::check_tool(name, setting, note)?;
        self.prep_tool(id).await?;
        self.name_free(name, id).await?;
        sqlx::query("UPDATE prep_tools SET name = ?, setting = ?, note = ?, updated_at = ? WHERE id = ?")
            .bind(name)
            .bind(setting)
            .bind(note)
            .bind(now())
            .bind(id)
            .execute(&self.pool)
            .await?;
        self.change("prep_tool", id, "upsert", None).await?;
        self.prep_tool(id).await
    }

    /// Which brews it is offered for: `espresso`, `filter` or `both`.
    pub async fn set_prep_tool_mode(&self, id: &str, mode: &str) -> Result<PrepTool> {
        if !PREP_MODES.contains(&mode) {
            return Err(pull_domain::Invalid::new("mode must be espresso, filter or both").into());
        }
        let r = sqlx::query("UPDATE prep_tools SET mode = ?, updated_at = ? WHERE id = ?").bind(mode).bind(now()).bind(id).execute(&self.pool).await?;
        if r.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        self.change("prep_tool", id, "upsert", None).await?;
        self.prep_tool(id).await
    }

    /// Archive (no longer offered for new steps) or bring back. Shots keep it.
    pub async fn archive_prep_tool(&self, id: &str, archived: bool) -> Result<()> {
        let r = sqlx::query("UPDATE prep_tools SET archived_at = ?, updated_at = ? WHERE id = ?").bind(archived.then(now)).bind(now()).bind(id).execute(&self.pool).await?;
        if r.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        self.change("prep_tool", id, "upsert", None).await
    }

    /// Only a tool no shot used; otherwise archive it.
    pub async fn delete_prep_tool(&self, id: &str) -> Result<String> {
        let t = self.prep_tool(id).await?;
        let any: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM brews s, json_each(s.prep) j WHERE j.value->>'tool' = ?").bind(id).fetch_one(&self.pool).await?;
        if any > 0 {
            return Err(Error::Conflict(format!("{} is part of {} brew(s); archive it instead.", t.name, any)));
        }
        let mut tx = self.pool.begin().await?;
        let payload = serde_json::json!([crate::trash::step("prep_tools", crate::trash::snapshot(&mut tx, "prep_tools", "id", id).await?)]);
        sqlx::query("DELETE FROM prep_tools WHERE id = ?").bind(id).execute(&mut *tx).await?;
        let tr = Store::put_trash(&mut tx, "rows", &t.name, Some("prep_tool"), Some(id), &payload.to_string(), &[]).await?;
        tx.commit().await?;
        self.change("prep_tool", id, "delete", None).await?;
        Ok(tr)
    }

    /// Steps checked and cleaned: known tools, settings trimmed; as many
    /// as the owner likes. A step without a setting takes the tool's.
    pub async fn clean_prep(&self, steps: &[PrepEntry]) -> Result<String> {
        let mut out = Vec::with_capacity(steps.len());
        for s in steps {
            let tool = match self.prep_tool(&s.tool).await {
                Ok(t) => t,
                Err(Error::NotFound) => {
                    return Err(pull_domain::Invalid::new("unknown prep tool").into());
                }
                Err(e) => return Err(e),
            };
            let setting = s.setting.trim();
            check_text("A prep setting", setting, 40)?;
            out.push(PrepEntry { tool: tool.id, setting: if setting.is_empty() { tool.setting } else { setting.to_owned() } });
        }
        Ok(serde_json::to_string(&out).expect("serializes"))
    }

    /// The steps a new shot starts with: those of the last shot, whatever
    /// the bag (prep is the routine and the gear, not the bean's). `except`
    /// is the shot itself.
    pub async fn default_prep(&self, except: &str) -> Result<String> {
        let last: Option<String> = sqlx::query_scalar(
            "SELECT prep FROM brews WHERE id != ? AND deleted_at IS NULL AND method = 'espresso' ORDER BY COALESCE(started_at, created_at) DESC, created_at DESC LIMIT 1",
        )
        .bind(except)
        .fetch_optional(&self.pool)
        .await?;
        Ok(last.unwrap_or_else(|| "[]".into()))
    }
}
