//! Firmware releases and what each update folder serves (see
//! `pull_domain::firmware`).

use pull_domain::firmware::Manifest;
use sqlx::FromRow;

use crate::{Error, Result, Store, now};

#[derive(Debug, Clone, FromRow)]
pub struct Release {
    pub id: String,
    pub product: String,
    pub version: String,
    pub build: i64,
    pub file: String,
    pub size: i64,
    pub sha256: String,
    /// The uploaded `manifest.json`, byte for byte.
    pub manifest: String,
    pub notes: Option<String>,
    pub uploaded_at: i64,
}

/// A folder devices fetch from. The stable ones (`hub`, `shotstopper`)
/// have a row once something was served there; named ones from creation.
#[derive(Debug, Clone, FromRow)]
pub struct Channel {
    pub channel: String,
    pub product: String,
    /// `None`: empty, the manifest is a 404.
    pub release_id: Option<String>,
    pub set_at: Option<i64>,
    pub manifest_fetched_at: Option<i64>,
    pub image_fetched_at: Option<i64>,
    pub created_at: i64,
}

const CH_COLS: &str = "channel, product, release_id, set_at, manifest_fetched_at, image_fetched_at, created_at";

const COLS: &str = "id, product, version, build, file, size, sha256, manifest, notes, uploaded_at";

impl Store {
    /// Newest build first.
    pub async fn releases(&self) -> Result<Vec<Release>> {
        Ok(sqlx::query_as::<_, Release>(q!("SELECT {COLS} FROM firmware_releases ORDER BY product, build DESC")).fetch_all(&self.pool).await?)
    }

    pub async fn release(&self, id: &str) -> Result<Release> {
        sqlx::query_as::<_, Release>(q!("SELECT {COLS} FROM firmware_releases WHERE id = ?")).bind(id).fetch_optional(&self.pool).await?.ok_or(Error::NotFound)
    }

    pub async fn release_by_file(&self, product: &str, file: &str) -> Result<Release> {
        sqlx::query_as::<_, Release>(q!("SELECT {COLS} FROM firmware_releases WHERE product = ? AND file = ?"))
            .bind(product)
            .bind(file)
            .fetch_optional(&self.pool)
            .await?
            .ok_or(Error::NotFound)
    }

    pub async fn release_by_build(&self, product: &str, build: i64) -> Result<Option<Release>> {
        Ok(sqlx::query_as::<_, Release>(q!("SELECT {COLS} FROM firmware_releases WHERE product = ? AND build = ?")).bind(product).bind(build).fetch_optional(&self.pool).await?)
    }

    pub async fn add_release(&self, m: &Manifest, manifest: &str) -> Result<Release> {
        let id = pull_domain::new_id();
        sqlx::query("INSERT INTO firmware_releases (id, product, version, build, file, size, sha256, manifest, notes, uploaded_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(&id)
            .bind(&m.product)
            .bind(&m.version)
            .bind(m.build)
            .bind(&m.file)
            .bind(m.size)
            .bind(&m.sha256)
            .bind(manifest)
            .bind(&m.notes)
            .bind(now())
            .execute(&self.pool)
            .await?;
        self.release(&id).await
    }

    pub async fn delete_release(&self, id: &str) -> Result<()> {
        sqlx::query("DELETE FROM firmware_releases WHERE id = ?").bind(id).execute(&self.pool).await?;
        Ok(())
    }

    /// Releases that still use this image.
    pub async fn releases_with_sha(&self, sha256: &str) -> Result<i64> {
        Ok(sqlx::query_scalar("SELECT count(*) FROM firmware_releases WHERE sha256 = ?").bind(sha256).fetch_one(&self.pool).await?)
    }

    pub async fn channels(&self) -> Result<Vec<Channel>> {
        Ok(sqlx::query_as::<_, Channel>(q!("SELECT {CH_COLS} FROM firmware_folders ORDER BY channel")).fetch_all(&self.pool).await?)
    }

    pub async fn channel(&self, channel: &str) -> Result<Option<Channel>> {
        Ok(sqlx::query_as::<_, Channel>(q!("SELECT {CH_COLS} FROM firmware_folders WHERE channel = ?")).bind(channel).fetch_optional(&self.pool).await?)
    }

    /// A new, empty channel.
    pub async fn create_channel(&self, channel: &str, product: &str) -> Result<()> {
        sqlx::query("INSERT INTO firmware_folders (channel, product, created_at) VALUES (?, ?, ?)")
            .bind(channel)
            .bind(product)
            .bind(now())
            .execute(&self.pool)
            .await
            .map_err(|e| match e {
                sqlx::Error::Database(d) if d.is_unique_violation() => Error::Conflict("A channel with that name exists already.".into()),
                other => other.into(),
            })?;
        Ok(())
    }

    pub async fn delete_channel(&self, channel: &str) -> Result<()> {
        sqlx::query("DELETE FROM firmware_folders WHERE channel = ?").bind(channel).execute(&self.pool).await?;
        Ok(())
    }

    /// Serve `release_id` from `channel` (or nothing with `None`). A stable
    /// folder gets its row on first use.
    pub async fn set_channel(&self, channel: &str, product: &str, release_id: Option<&str>) -> Result<()> {
        let t = now();
        sqlx::query(
            "INSERT INTO firmware_folders (channel, product, release_id, set_at, created_at) VALUES (?, ?, ?, ?, ?)
             ON CONFLICT (channel) DO UPDATE SET release_id = excluded.release_id, set_at = excluded.set_at",
        )
        .bind(channel)
        .bind(product)
        .bind(release_id)
        .bind(release_id.map(|_| t))
        .bind(t)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// A device read the manifest (`image = false`) or the image.
    pub async fn channel_fetched(&self, channel: &str, image: bool) -> Result<()> {
        let sql = if image { "UPDATE firmware_folders SET image_fetched_at = ? WHERE channel = ?" } else { "UPDATE firmware_folders SET manifest_fetched_at = ? WHERE channel = ?" };
        sqlx::query(sql).bind(now()).bind(channel).execute(&self.pool).await?;
        Ok(())
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct FirmwareKey {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
}

impl Store {
    /// A new upload key; the token is returned once, only its hash kept.
    pub async fn create_firmware_key(&self, name: &str) -> Result<(FirmwareKey, String)> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 60 {
            return Err(pull_domain::Invalid::new("The name is 1 to 60 characters.").into());
        }
        let id = pull_domain::new_id();
        let token = pull_domain::new_token();
        sqlx::query("INSERT INTO firmware_keys (id, name, token_hash, created_at) VALUES (?, ?, ?, ?)")
            .bind(&id)
            .bind(name)
            .bind(pull_domain::token_hash(&token))
            .bind(now())
            .execute(&self.pool)
            .await?;
        Ok((FirmwareKey { id, name: name.to_owned(), created_at: now(), last_used_at: None }, token))
    }

    pub async fn firmware_keys(&self) -> Result<Vec<FirmwareKey>> {
        Ok(sqlx::query_as::<_, FirmwareKey>("SELECT id, name, created_at, last_used_at FROM firmware_keys WHERE revoked_at IS NULL ORDER BY created_at").fetch_all(&self.pool).await?)
    }

    pub async fn revoke_firmware_key(&self, id: &str) -> Result<()> {
        sqlx::query("UPDATE firmware_keys SET revoked_at = ? WHERE id = ?").bind(now()).bind(id).execute(&self.pool).await?;
        Ok(())
    }

    /// The live key for this token (and mark it used).
    pub async fn firmware_key_by_token(&self, token: &str) -> Result<Option<FirmwareKey>> {
        let k = sqlx::query_as::<_, FirmwareKey>("SELECT id, name, created_at, last_used_at FROM firmware_keys WHERE token_hash = ? AND revoked_at IS NULL")
            .bind(pull_domain::token_hash(token))
            .fetch_optional(&self.pool)
            .await?;
        if let Some(k) = &k {
            sqlx::query("UPDATE firmware_keys SET last_used_at = ? WHERE id = ?").bind(now()).bind(&k.id).execute(&self.pool).await?;
        }
        Ok(k)
    }
}
