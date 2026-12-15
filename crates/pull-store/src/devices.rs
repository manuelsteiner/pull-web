use pull_domain::{new_id, new_token, token_hash};
use sqlx::FromRow;

use crate::{Error, Result, Store, now};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind {
    Hub,
    Phone,
    Agent,
}

impl DeviceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            DeviceKind::Hub => "hub",
            DeviceKind::Phone => "phone",
            DeviceKind::Agent => "agent",
        }
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct Device {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub version: Option<String>,
    pub created_at: i64,
    pub last_seen_at: Option<i64>,
    pub revoked_at: Option<i64>,
    /// Apps only: "iphone", "watch" or "ipad" (what /pair or /login said).
    pub platform: Option<String>,
}

impl Device {
    pub fn kind(&self) -> DeviceKind {
        match self.kind.as_str() {
            "hub" => DeviceKind::Hub,
            "phone" => DeviceKind::Phone,
            _ => DeviceKind::Agent,
        }
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct Hub {
    pub id: String,
    pub name: String,
    pub version: Option<String>,
    pub last_seen_at: Option<i64>,
    pub tz_offset_s: i64,
    pub tz: String,
    pub tz_name: String,
    pub pick_bean_id: Option<String>,
    pub pick_at: Option<i64>,
    pub pick_by: Option<String>,
    pub pick_seen_at: Option<i64>,
    pub machine_id: Option<String>,
    /// "Get logs" pressed at (unix s); cleared when the hub answers.
    pub logs_wanted: Option<i64>,
    /// The last battery report (`X-Battery`), 0 to 100.
    pub battery_percent: Option<i64>,
    /// The last power report (`X-Power`): "battery", "charging" or "charged".
    pub power: Option<String>,
    /// When the hub last reported either (unix s).
    pub battery_at: Option<i64>,
}

const HUB_COLS: &str = "d.id, d.name, d.version, d.last_seen_at, h.tz_offset_s, h.tz, h.tz_name, h.pick_bean_id, h.pick_at, h.pick_by, h.pick_seen_at, h.machine_id, h.logs_wanted, h.battery_percent, h.power, h.battery_at";

impl Store {
    /// A new device; returns it and its token (shown once, only the hash is stored).
    pub async fn create_device(&self, kind: DeviceKind, name: &str) -> Result<(Device, String)> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 60 {
            return Err(pull_domain::Invalid::new("name must be 1 to 60 characters").into());
        }
        let token = new_token();
        let id = new_id();
        let mut tx = self.pool.begin().await?;
        sqlx::query("INSERT INTO devices (id, kind, name, token_hash, created_at) VALUES (?, ?, ?, ?, ?)")
            .bind(&id)
            .bind(kind.as_str())
            .bind(name)
            .bind(token_hash(&token))
            .bind(now())
            .execute(&mut *tx)
            .await?;
        if kind == DeviceKind::Hub {
            sqlx::query("INSERT INTO hubs (device_id) VALUES (?)").bind(&id).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok((self.device(&id).await?, token))
    }

    pub async fn device(&self, id: &str) -> Result<Device> {
        sqlx::query_as::<_, Device>("SELECT id, kind, name, version, created_at, last_seen_at, revoked_at, platform FROM devices WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or(Error::NotFound)
    }

    pub async fn devices(&self) -> Result<Vec<Device>> {
        Ok(sqlx::query_as::<_, Device>(
            "SELECT id, kind, name, version, created_at, last_seen_at, revoked_at, platform FROM devices ORDER BY kind, created_at",
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// The device for a bearer token, unless revoked.
    pub async fn device_by_token(&self, token: &str) -> Result<Option<Device>> {
        Ok(sqlx::query_as::<_, Device>(
            "SELECT id, kind, name, version, created_at, last_seen_at, revoked_at, platform FROM devices WHERE token_hash = ? AND revoked_at IS NULL",
        )
        .bind(token_hash(token))
        .fetch_optional(&self.pool)
        .await?)
    }

    /// An app device's platform: "iphone", "watch" or "ipad".
    pub async fn set_device_platform(&self, id: &str, platform: &str) -> Result<()> {
        if !matches!(platform, "iphone" | "watch" | "ipad") {
            return Err(pull_domain::Invalid::new("platform is iphone, watch or ipad").into());
        }
        sqlx::query("UPDATE devices SET platform = ? WHERE id = ? AND kind = 'phone'").bind(platform).bind(id).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn revoke_device(&self, id: &str) -> Result<()> {
        sqlx::query("UPDATE devices SET revoked_at = ? WHERE id = ? AND revoked_at IS NULL").bind(now()).bind(id).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn touch_device(&self, id: &str, version: Option<&str>) -> Result<()> {
        sqlx::query("UPDATE devices SET last_seen_at = ?, version = COALESCE(?, version) WHERE id = ?")
            .bind(now())
            .bind(version)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// A hub's battery report. Nothing reported leaves the last one as it was
    /// (older firmware sends neither); a report replaces both values.
    pub async fn set_hub_battery(&self, id: &str, percent: Option<u8>, power: Option<&str>) -> Result<()> {
        if percent.is_none() && power.is_none() {
            return Ok(());
        }
        if percent.is_some_and(|p| p > 100) || power.is_some_and(|p| !matches!(p, "battery" | "charging" | "charged")) {
            return Err(pull_domain::Invalid::new("battery is 0 to 100, power is battery, charging or charged").into());
        }
        sqlx::query("UPDATE hubs SET battery_percent = ?, power = ?, battery_at = ? WHERE device_id = ?")
            .bind(percent)
            .bind(power)
            .bind(now())
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn hub(&self, id: &str) -> Result<Hub> {
        sqlx::query_as::<_, Hub>(q!("SELECT {HUB_COLS} FROM hubs h JOIN devices d ON d.id = h.device_id WHERE d.id = ?"))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or(Error::NotFound)
    }

    pub async fn hub_by_name(&self, name: &str) -> Result<Hub> {
        sqlx::query_as::<_, Hub>(q!("SELECT {HUB_COLS} FROM hubs h JOIN devices d ON d.id = h.device_id WHERE d.name = ?"))
            .bind(name)
            .fetch_optional(&self.pool)
            .await?
            .ok_or(Error::NotFound)
    }

    pub async fn hubs(&self) -> Result<Vec<Hub>> {
        Ok(sqlx::query_as::<_, Hub>(q!(
            "SELECT {HUB_COLS} FROM hubs h JOIN devices d ON d.id = h.device_id WHERE d.revoked_at IS NULL ORDER BY d.created_at"
        ))
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn set_hub_tz(&self, id: &str, tz_offset_s: Option<i64>, tz: Option<&str>) -> Result<()> {
        if let Some(tz) = tz
            && !tz.is_empty()
            && pull_domain::tz::Tz::parse(tz).is_none()
        {
            return Err(pull_domain::Invalid::new("tz must be a POSIX TZ rule like CET-1CEST,M3.5.0,M10.5.0/3").into());
        }
        sqlx::query("UPDATE hubs SET tz_offset_s = COALESCE(?, tz_offset_s), tz = COALESCE(?, tz) WHERE device_id = ?")
            .bind(tz_offset_s)
            .bind(tz)
            .bind(id)
            .execute(&self.pool)
            .await?;
        self.change("hub", id, "upsert", None).await
    }

    /// Set a hub's time zone from an IANA name; the POSIX rule follows from it.
    pub async fn set_hub_zone(&self, id: &str, zone: &str) -> Result<()> {
        let rule = pull_domain::zone::rule(zone).ok_or_else(|| pull_domain::Invalid::new("unknown time zone"))?;
        let offset = pull_domain::tz::Tz::parse(rule).map(|t| t.offset_at(now())).unwrap_or(0);
        sqlx::query("UPDATE hubs SET tz_name = ?, tz = ?, tz_offset_s = ? WHERE device_id = ?")
            .bind(zone)
            .bind(rule)
            .bind(offset)
            .bind(id)
            .execute(&self.pool)
            .await?;
        self.change("hub", id, "upsert", None).await
    }

    pub async fn rename_device(&self, id: &str, name: &str) -> Result<()> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 60 {
            return Err(pull_domain::Invalid::new("name must be 1 to 60 characters").into());
        }
        sqlx::query("UPDATE devices SET name = ? WHERE id = ?").bind(name).bind(id).execute(&self.pool).await?;
        Ok(())
    }

    /// A new token for a device (the old one stops working). Returns it once.
    pub async fn rotate_token(&self, id: &str) -> Result<String> {
        let token = new_token();
        let res = sqlx::query("UPDATE devices SET token_hash = ?, revoked_at = NULL WHERE id = ?").bind(token_hash(&token)).bind(id).execute(&self.pool).await?;
        if res.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        Ok(token)
    }

    /// Set the shared pick; last change wins by `at`. Returns whether it applied.
    pub async fn set_pick(&self, hub: &str, bean: Option<&str>, at: i64, by: Option<&str>) -> Result<bool> {
        let res = sqlx::query(
            "UPDATE hubs SET pick_bean_id = ?, pick_at = ?, pick_by = ?, pick_seen_at = NULL
             WHERE device_id = ? AND (pick_at IS NULL OR pick_at <= ?)",
        )
        .bind(bean)
        .bind(at)
        .bind(by)
        .bind(hub)
        .bind(at)
        .execute(&self.pool)
        .await?;
        if res.rows_affected() > 0 {
            self.change("hub", hub, "upsert", by).await?;
        }
        Ok(res.rows_affected() > 0)
    }

    /// Clear the picks a shot has outlived, as the hub does: a pick counts
    /// until a shot of a bag in use (not archived, not deleted) is pulled at
    /// or after it (`started_at`, else when it was saved). `pick_at` stays,
    /// so a hub's late pick from before still loses. Returns the hubs cleared.
    pub async fn expire_picks(&self) -> Result<Vec<String>> {
        let hubs: Vec<(String,)> = sqlx::query_as(
            "UPDATE hubs SET pick_bean_id = NULL, pick_seen_at = NULL
             WHERE pick_bean_id IS NOT NULL
               AND pick_at <= (SELECT MAX(COALESCE(s.started_at, s.created_at)) FROM brews s JOIN beans b ON b.id = s.bean_id
                               WHERE s.deleted_at IS NULL AND s.method = 'espresso' AND b.archived_at IS NULL)
             RETURNING device_id",
        )
        .fetch_all(&self.pool)
        .await?;
        for (id,) in &hubs {
            self.change("hub", id, "upsert", None).await?;
        }
        Ok(hubs.into_iter().map(|(id,)| id).collect())
    }

    pub async fn mark_pick_seen(&self, hub: &str) -> Result<bool> {
        let res = sqlx::query("UPDATE hubs SET pick_seen_at = ? WHERE device_id = ? AND pick_bean_id IS NOT NULL AND pick_seen_at IS NULL")
            .bind(now())
            .bind(hub)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only the SHA-256 of a token is stored (pull-hub's
    /// `test_token_is_stored_hashed`).
    #[tokio::test]
    async fn the_token_is_stored_hashed() {
        let s = Store::memory().await.unwrap();
        let (d, token) = s.create_device(DeviceKind::Hub, "kitchen").await.unwrap();
        let row: (String,) = sqlx::query_as("SELECT token_hash FROM devices WHERE id = ?").bind(&d.id).fetch_one(&s.pool).await.unwrap();
        // token_hash is the hex SHA-256 (tested in pull-domain).
        assert_eq!(row.0, token_hash(&token));
        assert_eq!(row.0.len(), 64);
        let dump: Vec<(String,)> = sqlx::query_as("SELECT id || name || token_hash FROM devices").fetch_all(&s.pool).await.unwrap();
        assert!(dump.iter().all(|r| !r.0.contains(&token)));
    }
}
