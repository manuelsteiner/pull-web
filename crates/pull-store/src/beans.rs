use pull_domain::{Invalid, new_id};
use sqlx::FromRow;

use crate::{Error, Result, Store, now};

#[derive(Debug, Clone, FromRow)]
pub struct Roaster {
    pub id: String,
    pub name: String,
    pub url: Option<String>,
    pub note: String,
}

/// A bag as stored.
#[derive(Debug, Clone, FromRow)]
pub struct BeanRow {
    pub id: String,
    pub name: String,
    pub origin: String,
    pub roaster_id: Option<String>,
    pub target_g: i64,
    pub dose_dg: Option<i64>,
    pub roast_date: Option<String>,
    pub bag_g: Option<i64>,
    pub url: Option<String>,
    pub note: String,
    /// The flavour profile, notes joined with ", " (pull_domain::flavour).
    pub aromatics: String,
    /// Origin details (pull_domain::bean::DETAILS); "" when unknown.
    pub country: String,
    pub region: String,
    pub farm: String,
    pub farmer: String,
    pub variety: String,
    pub processing: String,
    pub elevation: String,
    /// espresso, filter or omni; None: not stated.
    pub roasting_type: Option<String>,
    pub decaffeinated: bool,
    /// The owner's rating of the bag, 1–5 drops.
    pub rating: Option<i64>,
    /// What the bag cost, in cents.
    pub price_ct: Option<i64>,
    /// The roaster's cup score, in tenths of a point.
    pub cup_score_d: Option<i64>,
    pub archived_at: Option<i64>,
    /// light, medium or dark (pull_domain::roast); None: not set.
    pub roast_level: Option<String>,
    /// The bag's own resting window (days off roast); None: its level's.
    pub rest_from: Option<i64>,
    pub rest_to: Option<i64>,
    /// In the freezer from this day (`YYYY-MM-DD`); None: never frozen.
    pub frozen_on: Option<String>,
    /// Out of the freezer on this day; None with `frozen_on`: still in.
    pub thawed_on: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A bag with what the screens need next to it.
#[derive(Debug, Clone, FromRow)]
pub struct Bean {
    #[sqlx(flatten)]
    pub row: BeanRow,
    pub roaster_name: Option<String>,
    /// Espresso shots of this bag (not deleted).
    pub shots: i64,
    /// Filter brews of this bag (not deleted).
    pub brews: i64,
    /// Coffee used by every method, 0.1 g.
    pub used_dg: i64,
    /// The last five espresso / filter doses, 0.1 g, comma-separated.
    pub shot_doses: Option<String>,
    pub brew_doses: Option<String>,
    /// The latest espresso shot.
    pub last_pulled_at: Option<i64>,
    /// The latest filter brew.
    pub last_brewed_at: Option<i64>,
    pub cover_id: Option<String>,
    pub cover_sha: Option<String>,
    pub cutout_id: Option<String>,
    pub cutout_sha: Option<String>,
    pub last_grind: Option<String>,
    /// Duration of the bag's latest shot (any source, not deleted), 0.1 s.
    pub last_shot_ds: Option<i64>,
    /// The latest filter brew, as JSON ([`Bean::last_brew`] reads it).
    pub last_brew_json: Option<String>,
    /// The window it uses: its own, else its level's from Settings; None
    /// without either. Filled after loading.
    #[sqlx(skip)]
    pub rest_window: Option<pull_domain::roast::RestWindow>,
}

/// A bag's latest filter brew: what it was brewed with, for its page.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct LastBrew {
    pub id: String,
    pub at: i64,
    pub method: String,
    /// The brewer's name; None without a brewer (or a deleted one).
    pub brewer: Option<String>,
    pub dose_dg: Option<i64>,
    pub water_dg: Option<i64>,
    pub grind: String,
}

impl Bean {
    pub fn last_brew(&self) -> Option<LastBrew> {
        self.last_brew_json.as_deref().and_then(|j| serde_json::from_str(j).ok())
    }
}

impl BeanRow {
    /// The short line under the name: its own (`origin`), else country
    /// and process.
    pub fn origin_line(&self) -> String {
        pull_domain::bean::origin_line(&self.origin, &self.country, &self.processing)
    }

    /// Origin details that are set, as (label, value), in form order.
    pub fn details(&self) -> Vec<(&'static str, &str)> {
        pull_domain::bean::DETAILS.iter().map(|(k, l, _)| (*l, self.detail(k))).filter(|(_, v)| !v.is_empty()).collect()
    }

    pub fn detail(&self, field: &str) -> &str {
        match field {
            "country" => &self.country,
            "region" => &self.region,
            "farm" => &self.farm,
            "farmer" => &self.farmer,
            "variety" => &self.variety,
            "processing" => &self.processing,
            "elevation" => &self.elevation,
            _ => "",
        }
    }
}

impl Bean {
    pub fn freeze(&self) -> Option<pull_domain::roast::Freeze> {
        pull_domain::roast::Freeze::parse(self.row.frozen_on.as_deref(), self.row.thawed_on.as_deref())
    }

    /// In the freezer on `today` (days since 1970).
    pub fn frozen(&self, today: i64) -> bool {
        self.freeze().is_some_and(|f| f.frozen_on(today))
    }

    /// Days in the freezer since roasting, by `today`; 0 without a roast
    /// date or a freeze.
    pub fn frozen_days(&self, today: i64) -> i64 {
        let roast = self.row.roast_date.as_deref().and_then(pull_domain::rules::parse_day);
        roast.zip(self.freeze()).map_or(0, |(r, f)| f.days(r, today))
    }

    /// Where the bag is in its window today (freezer days left out); None
    /// without a roast date or a window.
    pub fn rest_at(&self, today: i64) -> Option<pull_domain::roast::Rest> {
        let roast = self.row.roast_date.as_deref().and_then(pull_domain::rules::parse_day)?;
        Some(pull_domain::roast::rest_today(self.rest_window?, roast, self.freeze(), today))
    }

    /// Grams left and about how many shots and/or brews.
    pub fn left(&self) -> pull_domain::rules::BagLeft {
        let list = |s: &Option<String>| -> Vec<i64> { s.as_deref().unwrap_or("").split(',').filter_map(|d| d.trim().parse().ok()).collect() };
        let (sd, bd) = (list(&self.shot_doses), list(&self.brew_doses));
        pull_domain::rules::bag_left(&pull_domain::rules::BagUse {
            bag_g: self.row.bag_g,
            used_dg: self.used_dg,
            shots: self.shots,
            brews: self.brews,
            roasting_type: self.row.roasting_type.as_deref(),
            shot_doses: &sd,
            brew_doses: &bd,
            dose_dg: self.row.dose_dg,
        })
    }

    /// "112 g left · about 6 shots or 7 brews" (see `bag_left_text`).
    pub fn left_text(&self) -> String {
        pull_domain::rules::bag_left_text(&self.left(), self.shots, self.brews)
    }
}

/// Fields a client may set on a bag. `None` = leave as is (on update).
#[derive(Debug, Clone, Default)]
pub struct BeanInput {
    pub name: Option<String>,
    pub origin: Option<String>,
    /// Roaster by name; created if new. `Some("")` clears it.
    pub roaster: Option<String>,
    pub target_g: Option<i64>,
    pub dose_dg: Option<Option<i64>>,
    pub roast_date: Option<Option<String>>,
    pub bag_g: Option<Option<i64>>,
    pub url: Option<Option<String>>,
    pub note: Option<String>,
    /// Flavour notes, separated by commas; `Some("")` clears them.
    pub aromatics: Option<String>,
    /// Origin details; `Some("")` clears one.
    pub country: Option<String>,
    pub region: Option<String>,
    pub farm: Option<String>,
    pub farmer: Option<String>,
    pub variety: Option<String>,
    pub processing: Option<String>,
    pub elevation: Option<String>,
    /// espresso, filter, omni; `Some(None)` clears it.
    pub roasting_type: Option<Option<String>>,
    pub decaffeinated: Option<bool>,
    /// 1–5; `Some(None)` clears it.
    pub rating: Option<Option<i64>>,
    pub price_ct: Option<Option<i64>>,
    pub cup_score_d: Option<Option<i64>>,
    /// light, medium, dark; `Some(None)` clears it.
    pub roast_level: Option<Option<String>>,
    /// The bag's own window `(from, to)`; `Some(None)` goes back to the level's.
    pub rest_window: Option<Option<(i64, i64)>>,
    /// Frozen on, thawed on (None: still frozen); `Some(None)` clears it.
    pub freeze: Option<Option<(String, Option<String>)>>,
}

impl BeanInput {
    /// The origin details as (field, value).
    fn details(&self) -> [(&'static str, &Option<String>); 7] {
        [
            ("country", &self.country),
            ("region", &self.region),
            ("farm", &self.farm),
            ("farmer", &self.farmer),
            ("variety", &self.variety),
            ("processing", &self.processing),
            ("elevation", &self.elevation),
        ]
    }
}

const BEAN_SELECT: &str = "
SELECT b.*, r.name AS roaster_name,
  (SELECT COUNT(*) FROM brews s WHERE s.bean_id = b.id AND s.deleted_at IS NULL AND s.method = 'espresso') AS shots,
  (SELECT COUNT(*) FROM brews s WHERE s.bean_id = b.id AND s.deleted_at IS NULL AND s.method != 'espresso') AS brews,
  (SELECT COALESCE(SUM(s.dose_dg), 0) FROM brews s WHERE s.bean_id = b.id AND s.deleted_at IS NULL) AS used_dg,
  (SELECT GROUP_CONCAT(d) FROM (SELECT s.dose_dg AS d FROM brews s WHERE s.bean_id = b.id AND s.deleted_at IS NULL AND s.method = 'espresso' AND s.dose_dg > 0
     ORDER BY COALESCE(s.started_at, s.created_at) DESC LIMIT 5)) AS shot_doses,
  (SELECT GROUP_CONCAT(d) FROM (SELECT s.dose_dg AS d FROM brews s WHERE s.bean_id = b.id AND s.deleted_at IS NULL AND s.method != 'espresso' AND s.dose_dg > 0
     ORDER BY COALESCE(s.started_at, s.created_at) DESC LIMIT 5)) AS brew_doses,
  (SELECT MAX(COALESCE(s.started_at, s.created_at)) FROM brews s WHERE s.bean_id = b.id AND s.deleted_at IS NULL AND s.method = 'espresso') AS last_pulled_at,
  (SELECT MAX(COALESCE(s.started_at, s.created_at)) FROM brews s WHERE s.bean_id = b.id AND s.deleted_at IS NULL AND s.method != 'espresso') AS last_brewed_at,
  (SELECT i.id FROM images i WHERE i.bean_id = b.id AND i.role = 'photo' ORDER BY i.position, i.created_at LIMIT 1) AS cover_id,
  (SELECT i.sha256 FROM images i WHERE i.bean_id = b.id AND i.role = 'photo' ORDER BY i.position, i.created_at LIMIT 1) AS cover_sha,
  (SELECT i.id FROM images i WHERE i.bean_id = b.id AND i.role = 'cutout') AS cutout_id,
  (SELECT i.sha256 FROM images i WHERE i.bean_id = b.id AND i.role = 'cutout') AS cutout_sha,
  (SELECT s.grind FROM brews s WHERE s.bean_id = b.id AND s.deleted_at IS NULL AND s.grind != '' AND s.method = 'espresso'
     ORDER BY COALESCE(s.started_at, s.created_at) DESC LIMIT 1) AS last_grind,
  (SELECT s.duration_ds FROM brews s WHERE s.bean_id = b.id AND s.deleted_at IS NULL AND s.method = 'espresso'
     ORDER BY COALESCE(s.started_at, s.created_at) DESC, s.created_at DESC LIMIT 1) AS last_shot_ds,
  (SELECT json_object('id', s.id, 'at', COALESCE(s.started_at, s.created_at), 'method', s.method, 'brewer', w.name,
            'dose_dg', s.dose_dg, 'water_dg', s.water_dg, 'grind', s.grind)
     FROM brews s LEFT JOIN brewers w ON w.id = s.brewer_id
     WHERE s.bean_id = b.id AND s.deleted_at IS NULL AND s.method != 'espresso'
     ORDER BY COALESCE(s.started_at, s.created_at) DESC, s.created_at DESC LIMIT 1) AS last_brew_json
FROM beans b LEFT JOIN roasters r ON r.id = b.roaster_id";

fn check_date(d: &str) -> Result<()> {
    let ok = d.len() == 10
        && d.as_bytes()[4] == b'-'
        && d.as_bytes()[7] == b'-'
        && d.split('-').all(|p| p.bytes().all(|c| c.is_ascii_digit()))
        && d[5..7].parse::<u8>().is_ok_and(|m| (1..=12).contains(&m))
        && d[8..10].parse::<u8>().is_ok_and(|x| (1..=31).contains(&x));
    if ok { Ok(()) } else { Err(Invalid::new("roast date must be YYYY-MM-DD").into()) }
}

fn check_freeze(frozen: &str, thawed: Option<&str>) -> Result<()> {
    check_date(frozen).map_err(|_| Invalid::new("frozen date must be YYYY-MM-DD"))?;
    if let Some(t) = thawed {
        check_date(t).map_err(|_| Invalid::new("thawed date must be YYYY-MM-DD"))?;
        if t < frozen {
            return Err(Invalid::new("a bag is thawed on or after the day it was frozen").into());
        }
    }
    Ok(())
}

fn validate(i: &BeanInput) -> Result<()> {
    if let Some(a) = &i.aromatics {
        pull_domain::flavour::normalize(a)?;
    }
    for (k, v) in i.details() {
        if let Some(v) = v {
            pull_domain::bean::check_detail(k, v.trim())?;
        }
    }
    if let Some(Some(t)) = &i.roasting_type
        && !pull_domain::bean::is_roasting_type(t)
    {
        return Err(Invalid::new("roast type must be espresso, filter or omni").into());
    }
    if let Some(Some(r)) = i.rating {
        pull_domain::bean::check_rating(r)?;
    }
    if let Some(Some(p)) = i.price_ct {
        pull_domain::bean::check_price(p)?;
    }
    if let Some(Some(c)) = i.cup_score_d {
        pull_domain::bean::check_cup_score(c)?;
    }
    if let Some(n) = &i.name
        && (n.trim().is_empty() || n.chars().count() > 80)
    {
        return Err(Invalid::new("name must be 1 to 80 characters").into());
    }
    if let Some(o) = &i.origin
        && o.chars().count() > 120
    {
        return Err(Invalid::new("origin must be at most 120 characters").into());
    }
    if let Some(t) = i.target_g
        && !(1..=255).contains(&t)
    {
        return Err(Invalid::new("target must be 1 to 255 g").into());
    }
    if let Some(Some(d)) = i.dose_dg
        && !(10..=400).contains(&d)
    {
        return Err(Invalid::new("dose must be 1.0 to 40.0 g").into());
    }
    if let Some(Some(b)) = i.bag_g
        && !(0..=5000).contains(&b)
    {
        return Err(Invalid::new("bag size must be 0 to 5000 g").into());
    }
    if let Some(Some(d)) = &i.roast_date {
        check_date(d)?;
    }
    if let Some(Some(l)) = &i.roast_level
        && !pull_domain::roast::is_level(l)
    {
        return Err(Invalid::new("roast level must be light, medium or dark").into());
    }
    if let Some(Some((f, t))) = i.rest_window {
        pull_domain::roast::check_window(f, t)?;
    }
    if let Some(Some((f, t))) = &i.freeze {
        check_freeze(f, t.as_deref())?;
    }
    if let Some(n) = &i.note
        && n.chars().count() > 2000
    {
        return Err(Invalid::new("note must be at most 2000 characters").into());
    }
    Ok(())
}

impl Store {
    pub async fn roasters(&self) -> Result<Vec<Roaster>> {
        Ok(sqlx::query_as::<_, Roaster>("SELECT id, name, url, note FROM roasters ORDER BY name COLLATE NOCASE").fetch_all(&self.pool).await?)
    }

    /// Find a roaster by name (case-insensitive) or create it.
    pub async fn roaster_by_name(&self, name: &str, create: bool) -> Result<Option<Roaster>> {
        let name = name.trim();
        if let Some(r) = sqlx::query_as::<_, Roaster>("SELECT id, name, url, note FROM roasters WHERE name = ? COLLATE NOCASE")
            .bind(name)
            .fetch_optional(&self.pool)
            .await?
        {
            return Ok(Some(r));
        }
        if !create || name.is_empty() {
            return Ok(None);
        }
        if name.chars().count() > 80 {
            return Err(Invalid::new("roaster name must be at most 80 characters").into());
        }
        let id = new_id();
        let t = now();
        sqlx::query("INSERT INTO roasters (id, name, created_at, updated_at) VALUES (?, ?, ?, ?)")
            .bind(&id)
            .bind(name)
            .bind(t)
            .bind(t)
            .execute(&self.pool)
            .await?;
        self.change("roaster", &id, "upsert", None).await?;
        Ok(Some(Roaster { id, name: name.to_owned(), url: None, note: String::new() }))
    }

    pub async fn roaster(&self, id: &str) -> Result<Roaster> {
        sqlx::query_as::<_, Roaster>("SELECT id, name, url, note FROM roasters WHERE id = ?").bind(id).fetch_optional(&self.pool).await?.ok_or(Error::NotFound)
    }

    /// Change a roaster's name or URL (`None` = unchanged).
    pub async fn update_roaster(&self, id: &str, name: Option<&str>, url: Option<Option<&str>>, device: Option<&str>) -> Result<Roaster> {
        let cur = self.roaster(id).await?;
        let name = name.map(str::trim).unwrap_or(&cur.name);
        if name.is_empty() || name.chars().count() > 80 {
            return Err(Invalid::new("roaster name must be 1 to 80 characters").into());
        }
        let url = url.unwrap_or(cur.url.as_deref()).map(str::trim).filter(|u| !u.is_empty());
        if let Some(u) = url
            && !(u.starts_with("https://") || u.starts_with("http://"))
        {
            return Err(Invalid::new("url must start with http:// or https://").into());
        }
        sqlx::query("UPDATE roasters SET name = ?, url = ?, updated_at = ? WHERE id = ?").bind(name).bind(url).bind(now()).bind(id).execute(&self.pool).await?;
        self.change("roaster", id, "upsert", device).await?;
        self.roaster(id).await
    }

    /// Delete a roaster no bag uses.
    pub async fn delete_roaster(&self, id: &str, device: Option<&str>) -> Result<()> {
        let used: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM beans WHERE roaster_id = ?").bind(id).fetch_one(&self.pool).await?;
        if used > 0 {
            return Err(Error::Conflict(format!("{used} bag(s) use this roaster.")));
        }
        let res = sqlx::query("DELETE FROM roasters WHERE id = ?").bind(id).execute(&self.pool).await?;
        if res.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        self.change("roaster", id, "delete", device).await
    }

    pub async fn bean(&self, id: &str) -> Result<Bean> {
        let mut b = sqlx::query_as::<_, Bean>(q!("{BEAN_SELECT} WHERE b.id = ?")).bind(id).fetch_optional(&self.pool).await?.ok_or(Error::NotFound)?;
        self.fill_windows(std::slice::from_mut(&mut b)).await?;
        Ok(b)
    }

    /// The bag of the same coffee (name and roaster) bought before this one.
    pub async fn previous_bag(&self, id: &str) -> Result<Option<Bean>> {
        let cur = self.bean(id).await?.row;
        let mut b = sqlx::query_as::<_, Bean>(q!(
            "{BEAN_SELECT} WHERE b.name = ? COLLATE NOCASE AND b.roaster_id IS ? AND b.id != ? AND b.created_at <= ? ORDER BY b.created_at DESC LIMIT 1"
        ))
        .bind(&cur.name)
        .bind(&cur.roaster_id)
        .bind(id)
        .bind(cur.created_at)
        .fetch_optional(&self.pool)
        .await?;
        if let Some(b) = b.as_mut() {
            self.fill_windows(std::slice::from_mut(b)).await?;
        }
        Ok(b)
    }

    /// Each degree's resting window from Settings (the defaults until set).
    pub async fn rest_windows(&self) -> Result<pull_domain::roast::Windows> {
        Ok(self.setting("rest_windows").await?.map(|s| pull_domain::roast::Windows::parse(&s)).unwrap_or_default())
    }

    pub async fn set_rest_windows(&self, w: &pull_domain::roast::Windows) -> Result<()> {
        for (f, t) in w.0 {
            pull_domain::roast::check_window(f, t)?;
        }
        self.set_setting("rest_windows", &w.to_json().to_string()).await
    }

    async fn fill_windows(&self, beans: &mut [Bean]) -> Result<()> {
        let w = self.rest_windows().await?;
        for b in beans {
            b.rest_window = pull_domain::roast::effective(b.row.rest_from.zip(b.row.rest_to), b.row.roast_level.as_deref(), &w);
        }
        Ok(())
    }

    pub async fn bean_exists(&self, id: &str) -> Result<bool> {
        Ok(sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM beans WHERE id = ?").bind(id).fetch_one(&self.pool).await? > 0)
    }

    /// Bags, newest first. `archived`: `Some(false)` only in use, `Some(true)` only archived.
    pub async fn beans(&self, archived: Option<bool>) -> Result<Vec<Bean>> {
        let filter = match archived {
            Some(false) => " WHERE b.archived_at IS NULL",
            Some(true) => " WHERE b.archived_at IS NOT NULL",
            None => "",
        };
        let mut v = sqlx::query_as::<_, Bean>(q!("{BEAN_SELECT}{filter} ORDER BY b.created_at DESC, b.id")).fetch_all(&self.pool).await?;
        self.fill_windows(&mut v).await?;
        Ok(v)
    }

    async fn roaster_id_for(&self, roaster: &Option<String>) -> Result<Option<Option<String>>> {
        Ok(match roaster {
            None => None,
            Some(n) if n.trim().is_empty() => Some(None),
            Some(n) => Some(self.roaster_by_name(n, true).await?.map(|r| r.id)),
        })
    }

    pub async fn create_bean(&self, i: &BeanInput, device: Option<&str>) -> Result<Bean> {
        validate(i)?;
        let name = i.name.as_deref().map(str::trim).filter(|n| !n.is_empty()).ok_or_else(|| Invalid::new("name is required"))?;
        let roaster_id = self.roaster_id_for(&i.roaster).await?.flatten();
        // Defaults from the last bag of the same coffee, else 36 g / 18 g.
        let prev = sqlx::query_as::<_, (i64, Option<i64>)>(
            "SELECT target_g, dose_dg FROM beans WHERE name = ? AND roaster_id IS ? ORDER BY created_at DESC LIMIT 1",
        )
        .bind(name)
        .bind(&roaster_id)
        .fetch_optional(&self.pool)
        .await?;
        let target = i.target_g.or(prev.map(|p| p.0)).unwrap_or(36);
        let dose = match i.dose_dg {
            Some(d) => d,
            None => prev.and_then(|p| p.1).or(Some(180)),
        };
        let id = pull_domain::new_id();
        let t = now();
        sqlx::query(
            "INSERT INTO beans (id, name, origin, roaster_id, target_g, dose_dg, roast_date, bag_g, url, note, created_at, updated_at, roast_level, rest_from, rest_to, frozen_on, thawed_on, aromatics,
               country, region, farm, farmer, variety, processing, elevation, roasting_type, decaffeinated, rating, price_ct, cup_score_d)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(name)
        .bind(i.origin.as_deref().unwrap_or("").trim())
        .bind(&roaster_id)
        .bind(target)
        .bind(dose)
        .bind(i.roast_date.clone().flatten())
        .bind(i.bag_g.flatten())
        .bind(i.url.clone().flatten())
        .bind(i.note.as_deref().unwrap_or(""))
        .bind(t)
        .bind(t)
        .bind(i.roast_level.clone().flatten())
        .bind(i.rest_window.flatten().map(|w| w.0))
        .bind(i.rest_window.flatten().map(|w| w.1))
        .bind(i.freeze.clone().flatten().map(|f| f.0))
        .bind(i.freeze.clone().flatten().and_then(|f| f.1))
        .bind(pull_domain::flavour::normalize(i.aromatics.as_deref().unwrap_or(""))?)
        .bind(i.country.as_deref().unwrap_or("").trim())
        .bind(i.region.as_deref().unwrap_or("").trim())
        .bind(i.farm.as_deref().unwrap_or("").trim())
        .bind(i.farmer.as_deref().unwrap_or("").trim())
        .bind(i.variety.as_deref().unwrap_or("").trim())
        .bind(i.processing.as_deref().unwrap_or("").trim())
        .bind(i.elevation.as_deref().unwrap_or("").trim())
        .bind(i.roasting_type.clone().flatten())
        .bind(i.decaffeinated.unwrap_or(false))
        .bind(i.rating.flatten())
        .bind(i.price_ct.flatten())
        .bind(i.cup_score_d.flatten())
        .execute(&self.pool)
        .await?;
        self.change("bean", &id, "upsert", device).await?;
        self.bean(&id).await
    }

    pub async fn update_bean(&self, id: &str, i: &BeanInput, device: Option<&str>) -> Result<Bean> {
        validate(i)?;
        let cur = self.bean(id).await?.row;
        let roaster_id = match self.roaster_id_for(&i.roaster).await? {
            Some(r) => r,
            None => cur.roaster_id.clone(),
        };
        sqlx::query(
            "UPDATE beans SET name = ?, origin = ?, roaster_id = ?, target_g = ?, dose_dg = ?, roast_date = ?, bag_g = ?, url = ?, note = ?, updated_at = ?,
               roast_level = ?, rest_from = ?, rest_to = ?, frozen_on = ?, thawed_on = ?, aromatics = ?,
               country = ?, region = ?, farm = ?, farmer = ?, variety = ?, processing = ?, elevation = ?,
               roasting_type = ?, decaffeinated = ?, rating = ?, price_ct = ?, cup_score_d = ? WHERE id = ?",
        )
        .bind(i.name.as_deref().map(str::trim).unwrap_or(&cur.name))
        .bind(i.origin.as_deref().map(str::trim).unwrap_or(&cur.origin))
        .bind(&roaster_id)
        .bind(i.target_g.unwrap_or(cur.target_g))
        .bind(i.dose_dg.unwrap_or(cur.dose_dg))
        .bind(i.roast_date.clone().unwrap_or(cur.roast_date))
        .bind(i.bag_g.unwrap_or(cur.bag_g))
        .bind(i.url.clone().unwrap_or(cur.url))
        .bind(i.note.as_deref().unwrap_or(&cur.note))
        .bind(now())
        .bind(i.roast_level.clone().unwrap_or(cur.roast_level))
        .bind(i.rest_window.map(|w| w.map(|w| w.0)).unwrap_or(cur.rest_from))
        .bind(i.rest_window.map(|w| w.map(|w| w.1)).unwrap_or(cur.rest_to))
        .bind(match &i.freeze { Some(f) => f.as_ref().map(|f| f.0.clone()), None => cur.frozen_on })
        .bind(match &i.freeze { Some(f) => f.as_ref().and_then(|f| f.1.clone()), None => cur.thawed_on })
        .bind(match &i.aromatics { Some(a) => pull_domain::flavour::normalize(a)?, None => cur.aromatics.clone() })
        .bind(i.country.as_deref().map(str::trim).unwrap_or(&cur.country))
        .bind(i.region.as_deref().map(str::trim).unwrap_or(&cur.region))
        .bind(i.farm.as_deref().map(str::trim).unwrap_or(&cur.farm))
        .bind(i.farmer.as_deref().map(str::trim).unwrap_or(&cur.farmer))
        .bind(i.variety.as_deref().map(str::trim).unwrap_or(&cur.variety))
        .bind(i.processing.as_deref().map(str::trim).unwrap_or(&cur.processing))
        .bind(i.elevation.as_deref().map(str::trim).unwrap_or(&cur.elevation))
        .bind(i.roasting_type.clone().unwrap_or(cur.roasting_type.clone()))
        .bind(i.decaffeinated.unwrap_or(cur.decaffeinated))
        .bind(i.rating.unwrap_or(cur.rating))
        .bind(i.price_ct.unwrap_or(cur.price_ct))
        .bind(i.cup_score_d.unwrap_or(cur.cup_score_d))
        .bind(id)
        .execute(&self.pool)
        .await?;
        self.change("bean", id, "upsert", device).await?;
        self.bean(id).await
    }

    pub async fn set_archived(&self, id: &str, archived: bool, device: Option<&str>) -> Result<()> {
        let t = now();
        let res = sqlx::query("UPDATE beans SET archived_at = ?, updated_at = ? WHERE id = ?")
            .bind(archived.then_some(t))
            .bind(t)
            .bind(id)
            .execute(&self.pool)
            .await?;
        if res.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        self.change("bean", id, "upsert", device).await
    }

    /// A rebuy: a new bag copied from `id` with a new roast date.
    pub async fn rebuy_bean(&self, id: &str, roast_date: Option<String>, device: Option<&str>) -> Result<Bean> {
        let b = self.bean(id).await?;
        let input = BeanInput {
            name: Some(b.row.name),
            origin: Some(b.row.origin),
            roaster: Some(b.roaster_name.unwrap_or_default()),
            target_g: Some(b.row.target_g),
            dose_dg: Some(b.row.dose_dg),
            roast_date: Some(roast_date),
            bag_g: Some(b.row.bag_g),
            url: Some(b.row.url),
            note: Some(b.row.note),
            aromatics: Some(b.row.aromatics),
            country: Some(b.row.country),
            region: Some(b.row.region),
            farm: Some(b.row.farm),
            farmer: Some(b.row.farmer),
            variety: Some(b.row.variety),
            processing: Some(b.row.processing),
            elevation: Some(b.row.elevation),
            roasting_type: Some(b.row.roasting_type),
            decaffeinated: Some(b.row.decaffeinated),
            // A new bag gets its own rating.
            rating: None,
            price_ct: Some(b.row.price_ct),
            cup_score_d: Some(b.row.cup_score_d),
            roast_level: Some(b.row.roast_level),
            rest_window: Some(b.row.rest_from.zip(b.row.rest_to)),
            // A new bag hasn't been in the freezer.
            freeze: None,
        };
        let nb = self.create_bean(&input, device).await?;
        // The same coffee looks the same: its photos and hub cutout come
        // along. Files are stored once by sha256, so these are new rows on
        // the same files (a file goes only when no row uses it).
        let mut tx = self.pool.begin().await?;
        let rows: Vec<(String, i64, String, String, i64, i64, i64, i64)> =
            sqlx::query_as("SELECT role, position, sha256, mime, width, height, bytes, transparent FROM images WHERE bean_id = ? ORDER BY role, position, created_at")
                .bind(id)
                .fetch_all(&mut *tx)
                .await?;
        let at = now();
        for (role, position, sha, mime, w, h, bytes, transparent) in rows {
            sqlx::query("INSERT INTO images (id, bean_id, role, position, sha256, mime, width, height, bytes, transparent, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)")
                .bind(new_id())
                .bind(&nb.row.id)
                .bind(role)
                .bind(position)
                .bind(sha)
                .bind(mime)
                .bind(w)
                .bind(h)
                .bind(bytes)
                .bind(transparent)
                .bind(at)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(nb)
    }

    /// Delete a bag without shots; with shots it must be archived instead.
    /// Its images' files stay until the trash entry (the returned id) expires.
    pub async fn delete_bean(&self, id: &str, device: Option<&str>) -> Result<String> {
        let shots: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM brews WHERE bean_id = ?").bind(id).fetch_one(&self.pool).await?;
        if shots > 0 {
            return Err(Error::Conflict("This bag has brews: archive it instead.".into()));
        }
        let mut tx = self.pool.begin().await?;
        let name: Option<String> = sqlx::query_scalar("SELECT name FROM beans WHERE id = ?").bind(id).fetch_optional(&mut *tx).await?;
        let Some(name) = name else {
            return Err(Error::NotFound);
        };
        let shas: Vec<String> = sqlx::query_scalar("SELECT sha256 FROM images WHERE bean_id = ?").bind(id).fetch_all(&mut *tx).await?;
        let payload = serde_json::json!([
            crate::trash::step("beans", crate::trash::snapshot(&mut tx, "beans", "id", id).await?),
            crate::trash::step("images", crate::trash::snapshot(&mut tx, "images", "bean_id", id).await?),
        ]);
        sqlx::query("DELETE FROM beans WHERE id = ?").bind(id).execute(&mut *tx).await?;
        let t = Store::put_trash(&mut tx, "rows", &name, Some("bean"), Some(id), &payload.to_string(), &shas).await?;
        tx.commit().await?;
        self.change("bean", id, "delete", device).await?;
        Ok(t)
    }
}
