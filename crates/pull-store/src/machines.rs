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
            .finish()
    }
}

const COLS: &str = "id, name, model, serial, ble_token, token_set_at, created_at, updated_at";

impl Store {
    pub async fn machines(&self) -> Result<Vec<Machine>> {
        Ok(sqlx::query_as::<_, Machine>(q!("SELECT {COLS} FROM machines ORDER BY created_at, id")).fetch_all(&self.pool).await?)
    }

    pub async fn machine(&self, id: &str) -> Result<Machine> {
        sqlx::query_as::<_, Machine>(q!("SELECT {COLS} FROM machines WHERE id = ?")).bind(id).fetch_optional(&self.pool).await?.ok_or(Error::NotFound)
    }

    pub async fn create_machine(&self, name: &str, model: &str, serial: &str, ble_token: Option<&str>) -> Result<Machine> {
        let id = pull_domain::new_id();
        let t = now();
        sqlx::query("INSERT INTO machines (id, name, model, serial, ble_token, token_set_at, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(&id)
            .bind(name)
            .bind(model)
            .bind(serial)
            .bind(ble_token)
            .bind(ble_token.map(|_| t))
            .bind(t)
            .bind(t)
            .execute(&self.pool)
            .await?;
        self.machine(&id).await
    }

    pub async fn update_machine(&self, id: &str, name: &str, model: &str, serial: &str) -> Result<Machine> {
        let r = sqlx::query("UPDATE machines SET name = ?, model = ?, serial = ?, updated_at = ? WHERE id = ?")
            .bind(name)
            .bind(model)
            .bind(serial)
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

    pub async fn delete_machine(&self, id: &str) -> Result<()> {
        let r = sqlx::query("DELETE FROM machines WHERE id = ?").bind(id).execute(&self.pool).await?;
        if r.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        Ok(())
    }

    pub async fn set_hub_machine(&self, hub_id: &str, machine_id: Option<&str>) -> Result<()> {
        let r = sqlx::query("UPDATE hubs SET machine_id = ? WHERE device_id = ?").bind(machine_id).bind(hub_id).execute(&self.pool).await?;
        if r.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        Ok(())
    }
}
