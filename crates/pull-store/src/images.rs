use sqlx::FromRow;

use crate::{Error, Result, Store, now};

#[derive(Debug, Clone, FromRow)]
pub struct Image {
    pub id: String,
    pub bean_id: String,
    pub role: String,
    pub position: i64,
    pub sha256: String,
    pub mime: String,
    pub width: i64,
    pub height: i64,
    pub bytes: i64,
    pub transparent: i64,
}

pub struct NewImage<'a> {
    pub sha256: &'a str,
    pub mime: &'a str,
    pub width: u32,
    pub height: u32,
    pub bytes: usize,
    pub transparent: bool,
}

const COLS: &str = "id, bean_id, role, position, sha256, mime, width, height, bytes, transparent";

impl Store {
    pub async fn images(&self, bean: &str) -> Result<Vec<Image>> {
        Ok(sqlx::query_as::<_, Image>(q!("SELECT {COLS} FROM images WHERE bean_id = ? ORDER BY role, position, created_at")).bind(bean).fetch_all(&self.pool).await?)
    }

    pub async fn image(&self, id: &str) -> Result<Image> {
        sqlx::query_as::<_, Image>(q!("SELECT {COLS} FROM images WHERE id = ?")).bind(id).fetch_optional(&self.pool).await?.ok_or(Error::NotFound)
    }

    /// Add a photo (at the end) or replace the cutout. Returns the image and,
    /// for a replaced cutout, the old file's sha (to delete if unused).
    pub async fn add_image(&self, bean: &str, cutout: bool, img: NewImage<'_>) -> Result<(Image, Option<String>)> {
        if !self.bean_exists(bean).await? {
            return Err(Error::NotFound);
        }
        let mut old = None;
        let mut tx = self.pool.begin().await?;
        let position = if cutout {
            old = sqlx::query_scalar::<_, String>("SELECT sha256 FROM images WHERE bean_id = ? AND role = 'cutout'").bind(bean).fetch_optional(&mut *tx).await?;
            sqlx::query("DELETE FROM images WHERE bean_id = ? AND role = 'cutout'").bind(bean).execute(&mut *tx).await?;
            0
        } else {
            let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM images WHERE bean_id = ? AND role = 'photo'").bind(bean).fetch_one(&mut *tx).await?;
            if n >= 10 {
                return Err(Error::Conflict("A bag has at most 10 photos.".into()));
            }
            n
        };
        let id = pull_domain::new_id();
        sqlx::query(
            "INSERT INTO images (id, bean_id, role, position, sha256, mime, width, height, bytes, transparent, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(bean)
        .bind(if cutout { "cutout" } else { "photo" })
        .bind(position)
        .bind(img.sha256)
        .bind(img.mime)
        .bind(img.width as i64)
        .bind(img.height as i64)
        .bind(img.bytes as i64)
        .bind(img.transparent as i64)
        .bind(now())
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE beans SET updated_at = ? WHERE id = ?").bind(now()).bind(bean).execute(&mut *tx).await?;
        tx.commit().await?;
        self.change("image", &id, "upsert", None).await?;
        Ok((self.image(&id).await?, old))
    }

    /// Delete an image; returns its sha.
    pub async fn delete_image(&self, id: &str) -> Result<Image> {
        let img = self.image(id).await?;
        sqlx::query("DELETE FROM images WHERE id = ?").bind(id).execute(&self.pool).await?;
        // Close the gap in the photo order.
        if img.role == "photo" {
            sqlx::query("UPDATE images SET position = position - 1 WHERE bean_id = ? AND role = 'photo' AND position > ?")
                .bind(&img.bean_id)
                .bind(img.position)
                .execute(&self.pool)
                .await?;
        }
        sqlx::query("UPDATE beans SET updated_at = ? WHERE id = ?").bind(now()).bind(&img.bean_id).execute(&self.pool).await?;
        self.change("image", id, "delete", None).await?;
        Ok(img)
    }

    /// Make a photo the cover (position 0), keeping the others in order.
    pub async fn make_cover(&self, id: &str) -> Result<()> {
        let img = self.image(id).await?;
        let mut tx = self.pool.begin().await?;
        sqlx::query("UPDATE images SET position = position + 1 WHERE bean_id = ? AND role = 'photo' AND position < ?")
            .bind(&img.bean_id)
            .bind(img.position)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE images SET position = 0 WHERE id = ?").bind(id).execute(&mut *tx).await?;
        tx.commit().await?;
        self.change("image", id, "upsert", None).await
    }

    /// Whether any image still uses a file.
    pub async fn sha_in_use(&self, sha: &str) -> Result<bool> {
        Ok(sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM images WHERE sha256 = ?").bind(sha).fetch_one(&self.pool).await? > 0)
    }
}
