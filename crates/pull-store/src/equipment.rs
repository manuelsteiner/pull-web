//! Filter brewing gear (migration 0033): brewers (V60, Origami, AeroPress…,
//! each of one method) and recipes (free text whose timed lines become
//! cues, see `pull_domain::brew::cues`).

use pull_domain::brew::Method;
use serde::Serialize;
use sqlx::FromRow;

use crate::{Error, Result, Store, now};

#[derive(Debug, Clone, PartialEq, Eq, FromRow, Serialize)]
pub struct Brewer {
    pub id: String,
    pub name: String,
    /// A filter method (`pull_domain::brew::Method`).
    pub method: String,
    pub note: String,
    pub archived_at: Option<i64>,
    pub created_at: i64,
    /// Brews with it (not deleted).
    pub brews: i64,
    /// The chosen drawing; None: automatic.
    pub picture: Option<String>,
}

impl Brewer {
    /// The drawing to show (`pull_domain::pictures`).
    pub fn picture_shown(&self) -> &'static str {
        pull_domain::pictures::shown(pull_domain::pictures::Kind::Brewer, self.picture.as_deref(), &[&self.name], Some(&self.method))
    }

    pub fn method(&self) -> Method {
        Method::parse(&self.method).unwrap_or(Method::Other)
    }
}

#[derive(Debug, Clone, Default, PartialEq, FromRow, Serialize)]
pub struct Recipe {
    pub id: String,
    pub name: String,
    pub method: String,
    /// What the text is written for (0.1 g), so weights can be scaled.
    pub dose_dg: Option<i64>,
    pub water_dg: Option<i64>,
    pub water_temp_c: Option<f64>,
    pub text: String,
    pub source_url: Option<String>,
    pub archived_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    /// Brews that used it (not deleted).
    pub brews: i64,
}

impl Recipe {
    pub fn method(&self) -> Method {
        Method::parse(&self.method).unwrap_or(Method::Other)
    }
}

/// A recipe as typed (web form, API, MCP).
#[derive(Debug, Clone, Default)]
pub struct RecipeInput {
    pub name: String,
    pub method: String,
    pub dose_dg: Option<i64>,
    pub water_dg: Option<i64>,
    pub water_temp_c: Option<f64>,
    pub text: String,
    pub source_url: Option<String>,
}

const BREWER: &str = "SELECT w.id, w.name, w.method, w.note, w.archived_at, w.created_at, w.picture,
  (SELECT COUNT(*) FROM brews s WHERE s.brewer_id = w.id AND s.deleted_at IS NULL) AS brews
FROM brewers w";

const RECIPE: &str = "SELECT r.id, r.name, r.method, r.dose_dg, r.water_dg, r.water_temp_c, r.text, r.source_url, r.archived_at, r.created_at, r.updated_at,
  (SELECT COUNT(*) FROM brews s WHERE s.recipe_id = r.id AND s.deleted_at IS NULL) AS brews
FROM recipes r";

fn filter_method(m: &str) -> Result<Method> {
    Method::parse_filter(m).ok_or_else(|| pull_domain::Invalid::new("method must be one of pourover, aeropress, immersion, hybrid, moka, siphon, turkish, coldbrew, other").into())
}

fn check_brewer(name: &str, note: &str) -> Result<()> {
    if name.trim().is_empty() || name.chars().count() > 60 {
        return Err(pull_domain::Invalid::new("A brewer's name is 1 to 60 characters.").into());
    }
    crate::prep::check_text("The note", note, 200)
}

fn check_recipe(r: &RecipeInput) -> Result<()> {
    if r.name.trim().is_empty() || r.name.chars().count() > 80 {
        return Err(pull_domain::Invalid::new("A recipe's name is 1 to 80 characters.").into());
    }
    filter_method(&r.method)?;
    if r.text.chars().count() > 4000 {
        return Err(pull_domain::Invalid::new("The recipe is at most 4000 characters.").into());
    }
    if r.dose_dg.is_some_and(|d| !(10..=2000).contains(&d)) {
        return Err(pull_domain::Invalid::new("The dose is 1 to 200 g.").into());
    }
    if r.water_dg.is_some_and(|w| !(100..=50000).contains(&w)) {
        return Err(pull_domain::Invalid::new("The water is 10 to 5000 g.").into());
    }
    if r.water_temp_c.is_some_and(|t| !(0.0..=100.0).contains(&t)) {
        return Err(pull_domain::Invalid::new("The water temperature is 0 to 100 °C.").into());
    }
    if let Some(u) = &r.source_url
        && (u.chars().count() > 500 || !(u.starts_with("https://") || u.starts_with("http://")))
    {
        return Err(pull_domain::Invalid::new("The source is a web address (http or https), at most 500 characters.").into());
    }
    Ok(())
}

impl Store {
    // --- Brewers -----------------------------------------------------------

    /// In use first, then by name.
    pub async fn brewers(&self) -> Result<Vec<Brewer>> {
        Ok(sqlx::query_as::<_, Brewer>(q!("{BREWER} ORDER BY w.archived_at IS NOT NULL, w.name COLLATE NOCASE")).fetch_all(&self.pool).await?)
    }

    pub async fn brewer(&self, id: &str) -> Result<Brewer> {
        sqlx::query_as::<_, Brewer>(q!("{BREWER} WHERE w.id = ?")).bind(id).fetch_optional(&self.pool).await?.ok_or(Error::NotFound)
    }

    async fn brewer_name_free(&self, name: &str, except: &str) -> Result<()> {
        let taken: Option<String> = sqlx::query_scalar("SELECT id FROM brewers WHERE name = ? COLLATE NOCASE AND id != ?").bind(name).bind(except).fetch_optional(&self.pool).await?;
        if taken.is_some() {
            return Err(Error::Conflict(format!("There is already a brewer named {name}.")));
        }
        Ok(())
    }

    pub async fn add_brewer(&self, name: &str, method: &str, note: &str, device: Option<&str>) -> Result<Brewer> {
        let (name, note) = (name.trim(), note.trim());
        check_brewer(name, note)?;
        let method = filter_method(method)?;
        self.brewer_name_free(name, "").await?;
        let id = pull_domain::new_id();
        let t = now();
        sqlx::query("INSERT INTO brewers (id, name, method, note, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?)")
            .bind(&id)
            .bind(name)
            .bind(method.as_str())
            .bind(note)
            .bind(t)
            .bind(t)
            .execute(&self.pool)
            .await?;
        self.change("brewer", &id, "upsert", device).await?;
        self.brewer(&id).await
    }

    /// Name, method and note. Brews keep their own method.
    pub async fn edit_brewer(&self, id: &str, name: &str, method: &str, note: &str, device: Option<&str>) -> Result<Brewer> {
        let (name, note) = (name.trim(), note.trim());
        check_brewer(name, note)?;
        let method = filter_method(method)?;
        self.brewer(id).await?;
        self.brewer_name_free(name, id).await?;
        sqlx::query("UPDATE brewers SET name = ?, method = ?, note = ?, updated_at = ? WHERE id = ?").bind(name).bind(method.as_str()).bind(note).bind(now()).bind(id).execute(&self.pool).await?;
        self.change("brewer", id, "upsert", device).await?;
        self.brewer(id).await
    }

    /// Archive (not offered for new brews) or bring back.
    pub async fn archive_brewer(&self, id: &str, archived: bool, device: Option<&str>) -> Result<()> {
        let r = sqlx::query("UPDATE brewers SET archived_at = ?, updated_at = ? WHERE id = ?").bind(archived.then(now)).bind(now()).bind(id).execute(&self.pool).await?;
        if r.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        self.change("brewer", id, "upsert", device).await
    }

    /// Only a brewer no brew used; otherwise archive it.
    pub async fn delete_brewer(&self, id: &str, device: Option<&str>) -> Result<String> {
        let w = self.brewer(id).await?;
        let any: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM brews WHERE brewer_id = ?").bind(id).fetch_one(&self.pool).await?;
        if any > 0 {
            return Err(Error::Conflict(format!("{} has {} brew(s); archive it instead.", w.name, any)));
        }
        let mut tx = self.pool.begin().await?;
        let payload = serde_json::json!([crate::trash::step("brewers", crate::trash::snapshot(&mut tx, "brewers", "id", id).await?)]);
        sqlx::query("DELETE FROM brewers WHERE id = ?").bind(id).execute(&mut *tx).await?;
        let t = Store::put_trash(&mut tx, "rows", &w.name, Some("brewer"), Some(id), &payload.to_string(), &[]).await?;
        tx.commit().await?;
        self.change("brewer", id, "delete", device).await?;
        Ok(t)
    }

    // --- Recipes -----------------------------------------------------------

    /// In use first, then by method and name.
    pub async fn recipes(&self) -> Result<Vec<Recipe>> {
        Ok(sqlx::query_as::<_, Recipe>(q!("{RECIPE} ORDER BY r.archived_at IS NOT NULL, r.method, r.name COLLATE NOCASE")).fetch_all(&self.pool).await?)
    }

    pub async fn recipe(&self, id: &str) -> Result<Recipe> {
        sqlx::query_as::<_, Recipe>(q!("{RECIPE} WHERE r.id = ?")).bind(id).fetch_optional(&self.pool).await?.ok_or(Error::NotFound)
    }

    async fn recipe_name_free(&self, name: &str, except: &str) -> Result<()> {
        let taken: Option<String> = sqlx::query_scalar("SELECT id FROM recipes WHERE name = ? COLLATE NOCASE AND id != ?").bind(name).bind(except).fetch_optional(&self.pool).await?;
        if taken.is_some() {
            return Err(Error::Conflict(format!("There is already a recipe named {name}.")));
        }
        Ok(())
    }

    fn clean_recipe(r: &RecipeInput) -> RecipeInput {
        RecipeInput {
            name: r.name.trim().to_owned(),
            method: r.method.trim().to_owned(),
            text: r.text.trim().replace("\r\n", "\n"),
            source_url: r.source_url.as_ref().map(|u| u.trim().to_owned()).filter(|u| !u.is_empty()),
            ..r.clone()
        }
    }

    pub async fn add_recipe(&self, r: &RecipeInput, device: Option<&str>) -> Result<Recipe> {
        let r = Self::clean_recipe(r);
        check_recipe(&r)?;
        self.recipe_name_free(&r.name, "").await?;
        let id = pull_domain::new_id();
        let t = now();
        sqlx::query("INSERT INTO recipes (id, name, method, dose_dg, water_dg, water_temp_c, text, source_url, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(&id)
            .bind(&r.name)
            .bind(&r.method)
            .bind(r.dose_dg)
            .bind(r.water_dg)
            .bind(r.water_temp_c)
            .bind(&r.text)
            .bind(&r.source_url)
            .bind(t)
            .bind(t)
            .execute(&self.pool)
            .await?;
        self.change("recipe", &id, "upsert", device).await?;
        self.recipe(&id).await
    }

    /// Brews keep the text they were brewed with.
    pub async fn edit_recipe(&self, id: &str, r: &RecipeInput, device: Option<&str>) -> Result<Recipe> {
        let r = Self::clean_recipe(r);
        check_recipe(&r)?;
        self.recipe(id).await?;
        self.recipe_name_free(&r.name, id).await?;
        sqlx::query("UPDATE recipes SET name = ?, method = ?, dose_dg = ?, water_dg = ?, water_temp_c = ?, text = ?, source_url = ?, updated_at = ? WHERE id = ?")
            .bind(&r.name)
            .bind(&r.method)
            .bind(r.dose_dg)
            .bind(r.water_dg)
            .bind(r.water_temp_c)
            .bind(&r.text)
            .bind(&r.source_url)
            .bind(now())
            .bind(id)
            .execute(&self.pool)
            .await?;
        self.change("recipe", id, "upsert", device).await?;
        self.recipe(id).await
    }

    pub async fn archive_recipe(&self, id: &str, archived: bool, device: Option<&str>) -> Result<()> {
        let r = sqlx::query("UPDATE recipes SET archived_at = ?, updated_at = ? WHERE id = ?").bind(archived.then(now)).bind(now()).bind(id).execute(&self.pool).await?;
        if r.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        self.change("recipe", id, "upsert", device).await
    }

    /// Brews that used it keep their copy of the text; the link goes.
    pub async fn delete_recipe(&self, id: &str, device: Option<&str>) -> Result<String> {
        let r = self.recipe(id).await?;
        let mut tx = self.pool.begin().await?;
        let payload = serde_json::json!([crate::trash::step("recipes", crate::trash::snapshot(&mut tx, "recipes", "id", id).await?)]);
        sqlx::query("DELETE FROM recipes WHERE id = ?").bind(id).execute(&mut *tx).await?;
        let t = Store::put_trash(&mut tx, "rows", &r.name, Some("recipe"), Some(id), &payload.to_string(), &[]).await?;
        tx.commit().await?;
        self.change("recipe", id, "delete", device).await?;
        Ok(t)
    }
}
