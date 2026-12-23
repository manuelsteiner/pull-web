//! Espresso machines and their BLE token.

use sqlx::FromRow;

use crate::{Error, Result, Store, now};

#[derive(Clone, FromRow)]
pub struct Machine {
    pub id: String,
    pub name: String,
    pub model: String,
    pub serial: String,
    /// Secret: only for the owner's hub and app. Never logged (see `Debug`).
    pub ble_token: Option<String>,
    pub token_set_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    /// La Marzocco account (write-only; the password never leaves).
    pub lm_username: Option<String>,
    pub lm_password: Option<String>,
    pub lm_serial: Option<String>,
    /// Last read pre-brewing (JSON), error code and when.
    pub lm_state: Option<String>,
    pub lm_error: Option<String>,
    pub lm_read_at: Option<i64>,
    /// What La Marzocco reports besides pre-brewing (JSON, secrets removed).
    pub lm_overview: Option<String>,
    /// shots or days; both care intervals use it.
    pub care_unit: String,
    /// Backflush / detergent backflush every N units; None: not tracked.
    pub backflush_every: Option<i64>,
    pub detergent_every: Option<i64>,
    /// Counting starts here while nothing was logged (None: created_at).
    pub care_from: Option<i64>,
    pub note: String,
    /// Archived: kept for its shots, offered for no new ones.
    pub archived_at: Option<i64>,
    /// Espresso shots made on it (not deleted).
    pub shots: i64,
    /// The chosen drawing; None: automatic.
    pub picture: Option<String>,
}

impl Machine {
    /// The drawing to show (`pull_domain::pictures`).
    pub fn picture_shown(&self) -> &'static str {
        pull_domain::pictures::shown(pull_domain::pictures::Kind::Machine, self.picture.as_deref(), &[&self.model, &self.name], None)
    }
}

impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Machine")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("model", &self.model)
            .field("serial", &self.serial)
            .field("ble_token", &self.ble_token.as_ref().map(|_| "<set>"))
            .field("token_set_at", &self.token_set_at)
            .field("lm_username", &self.lm_username)
            .field("lm_password", &self.lm_password.as_ref().map(|_| "<set>"))
            .field("lm_error", &self.lm_error)
            .finish()
    }
}

const COLS: &str = "id, name, model, serial, ble_token, token_set_at, created_at, updated_at, lm_username, lm_password, lm_serial, lm_state, lm_error, lm_read_at, lm_overview, care_unit, backflush_every, detergent_every, care_from, note, archived_at, picture,
  (SELECT COUNT(*) FROM brews b WHERE b.machine_id = machines.id AND b.deleted_at IS NULL) AS shots";

impl Store {
    /// The drawing of a piece of gear; None: automatic.
    pub async fn set_picture(&self, kind: pull_domain::pictures::Kind, id: &str, picture: Option<&str>, device: Option<&str>) -> Result<()> {
        use pull_domain::pictures::Kind;
        let (sql, entity) = match kind {
            Kind::Brewer => ("UPDATE brewers SET picture = ?, updated_at = ? WHERE id = ?", Some("brewer")),
            Kind::Machine => ("UPDATE machines SET picture = ?, updated_at = ? WHERE id = ?", None),
            Kind::Prep => ("UPDATE prep_tools SET picture = ?, updated_at = ? WHERE id = ?", Some("prep_tool")),
            Kind::Grinder => ("UPDATE grinders SET picture = ?, updated_at = ? WHERE id = ?", Some("grinder")),
            Kind::Kettle => ("UPDATE kettles SET picture = ?, updated_at = ? WHERE id = ?", Some("kettle")),
        };
        if sqlx::query(sql).bind(picture).bind(now()).bind(id).execute(&self.pool).await?.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        match entity {
            Some(e) => self.change(e, id, "upsert", device).await,
            None => Ok(()),
        }
    }

    pub async fn machines(&self) -> Result<Vec<Machine>> {
        Ok(sqlx::query_as::<_, Machine>(q!("SELECT {COLS} FROM machines ORDER BY created_at, id")).fetch_all(&self.pool).await?)
    }

    pub async fn machine(&self, id: &str) -> Result<Machine> {
        sqlx::query_as::<_, Machine>(q!("SELECT {COLS} FROM machines WHERE id = ?")).bind(id).fetch_optional(&self.pool).await?.ok_or(Error::NotFound)
    }

    pub async fn create_machine(&self, name: &str, model: &str, serial: &str, note: &str, ble_token: Option<&str>) -> Result<Machine> {
        let id = pull_domain::new_id();
        let t = now();
        sqlx::query("INSERT INTO machines (id, name, model, serial, note, ble_token, token_set_at, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(&id)
            .bind(name)
            .bind(model)
            .bind(serial)
            .bind(note)
            .bind(ble_token)
            .bind(ble_token.map(|_| t))
            .bind(t)
            .bind(t)
            .execute(&self.pool)
            .await?;
        self.machine(&id).await
    }

    pub async fn update_machine(&self, id: &str, name: &str, model: &str, serial: &str, note: &str) -> Result<Machine> {
        let r = sqlx::query("UPDATE machines SET name = ?, model = ?, serial = ?, note = ?, updated_at = ? WHERE id = ?")
            .bind(name)
            .bind(model)
            .bind(serial)
            .bind(note)
            .bind(now())
            .bind(id)
            .execute(&self.pool)
            .await?;
        if r.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        self.machine(id).await
    }

    /// Replace (or with `None` clear) the BLE token.
    pub async fn set_machine_token(&self, id: &str, ble_token: Option<&str>) -> Result<()> {
        let t = now();
        let r = sqlx::query("UPDATE machines SET ble_token = ?, token_set_at = ?, updated_at = ? WHERE id = ?")
            .bind(ble_token)
            .bind(ble_token.map(|_| t))
            .bind(t)
            .bind(id)
            .execute(&self.pool)
            .await?;
        if r.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        Ok(())
    }

    /// Archive (or bring back) a machine.
    pub async fn archive_machine(&self, id: &str, archived: bool) -> Result<Machine> {
        let t = now();
        let r = sqlx::query("UPDATE machines SET archived_at = CASE WHEN ? THEN COALESCE(archived_at, ?) END, updated_at = ? WHERE id = ?")
            .bind(archived)
            .bind(t)
            .bind(t)
            .bind(id)
            .execute(&self.pool)
            .await?;
        if r.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        self.machine(id).await
    }

    /// Only a machine no shot was made on (archive it otherwise).
    pub async fn delete_machine(&self, id: &str) -> Result<()> {
        let m = self.machine(id).await?;
        if m.shots > 0 {
            let s = if m.shots == 1 { "1 shot".to_owned() } else { format!("{} shots", m.shots) };
            return Err(Error::Conflict(format!("{} has {s}; archive it instead.", m.name)));
        }
        let r = sqlx::query("DELETE FROM machines WHERE id = ?").bind(id).execute(&self.pool).await?;
        if r.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        Ok(())
    }

    /// Set (or with `None` remove) the La Marzocco login; what was read
    /// with the old one is dropped.
    pub async fn set_machine_lm_login(&self, id: &str, login: Option<(&str, &str)>) -> Result<()> {
        let r = sqlx::query("UPDATE machines SET lm_username = ?, lm_password = ?, lm_serial = NULL, lm_state = NULL, lm_error = NULL, lm_read_at = NULL, lm_overview = NULL, updated_at = ? WHERE id = ?")
            .bind(login.map(|l| l.0))
            .bind(login.map(|l| l.1))
            .bind(now())
            .bind(id)
            .execute(&self.pool)
            .await?;
        if r.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        Ok(())
    }

    /// What La Marzocco said last: `state` (kept when `None`), the error
    /// code (cleared when `None`), the serial it answered for.
    pub async fn set_machine_lm_read(&self, id: &str, serial: Option<&str>, state: Option<&str>, error: Option<&str>) -> Result<()> {
        sqlx::query("UPDATE machines SET lm_serial = COALESCE(?, lm_serial), lm_state = COALESCE(?, lm_state), lm_error = ?, lm_read_at = ? WHERE id = ?")
            .bind(serial)
            .bind(state)
            .bind(error)
            .bind(now())
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn set_machine_lm_overview(&self, id: &str, overview: &str) -> Result<()> {
        sqlx::query("UPDATE machines SET lm_overview = ? WHERE id = ?").bind(overview).bind(id).execute(&self.pool).await?;
        Ok(())
    }

    /// The installation id and key (base64 PKCS#8 DER), and whether it was
    /// registered.
    pub async fn lm_installation(&self) -> Result<Option<(String, String, Option<i64>)>> {
        Ok(sqlx::query_as("SELECT installation_id, private_key, registered_at FROM lm_installation WHERE id = 1").fetch_optional(&self.pool).await?)
    }

    pub async fn put_lm_installation(&self, installation_id: &str, private_key: &str) -> Result<()> {
        sqlx::query("INSERT OR REPLACE INTO lm_installation (id, installation_id, private_key, registered_at) VALUES (1, ?, ?, NULL)")
            .bind(installation_id)
            .bind(private_key)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn lm_installation_registered(&self) -> Result<()> {
        sqlx::query("UPDATE lm_installation SET registered_at = ? WHERE id = 1").bind(now()).execute(&self.pool).await?;
        Ok(())
    }

    /// The machine a new shot was made on: the one given (if it exists),
    /// else a hub's assigned machine, else (from anyone else) the last
    /// shot's, else the only machine not archived.
    pub async fn machine_for_new(&self, given: Option<&str>, device: Option<&str>) -> Result<Option<String>> {
        if let Some(m) = given.filter(|m| !m.is_empty()) {
            let known: Option<String> = sqlx::query_scalar("SELECT id FROM machines WHERE id = ?").bind(m).fetch_optional(&self.pool).await?;
            if known.is_some() {
                return Ok(known);
            }
        }
        let hub: Option<Option<String>> = sqlx::query_scalar("SELECT machine_id FROM hubs WHERE device_id = ?").bind(device).fetch_optional(&self.pool).await?;
        match hub {
            Some(Some(m)) => return Ok(Some(m)),
            Some(None) => {}
            None => {
                let last: Option<String> = sqlx::query_scalar(
                    "SELECT s.machine_id FROM brews s JOIN machines m ON m.id = s.machine_id AND m.archived_at IS NULL
                      WHERE s.method = 'espresso' AND s.deleted_at IS NULL
                      ORDER BY COALESCE(s.started_at, s.created_at) DESC, s.created_at DESC LIMIT 1",
                )
                .fetch_optional(&self.pool)
                .await?;
                if last.is_some() {
                    return Ok(last);
                }
            }
        }
        let active: Vec<String> = sqlx::query_scalar("SELECT id FROM machines WHERE archived_at IS NULL LIMIT 2").fetch_all(&self.pool).await?;
        Ok(if active.len() == 1 { active.into_iter().next() } else { None })
    }

    pub async fn set_hub_machine(&self, hub_id: &str, machine_id: Option<&str>) -> Result<()> {
        let r = sqlx::query("UPDATE hubs SET machine_id = ? WHERE device_id = ?").bind(machine_id).bind(hub_id).execute(&self.pool).await?;
        if r.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        Ok(())
    }
}
