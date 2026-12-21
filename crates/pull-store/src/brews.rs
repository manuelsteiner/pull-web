use pull_domain::{Ended, Source};
use sqlx::FromRow;

use crate::{Error, Result, Store, now};

#[derive(Debug, Clone, FromRow)]
pub struct Brew {
    pub id: String,
    pub method: String,
    pub bean_id: Option<String>,
    pub bean_name: Option<String>,
    pub roaster_name: Option<String>,
    pub started_at: Option<i64>,
    pub duration_ds: i64,
    pub yield_dg: Option<i64>,
    pub target_g: Option<i64>,
    pub source: Option<String>,
    pub ended: Option<String>,
    pub dose_dg: Option<i64>,
    pub grind: String,
    pub rating: Option<i64>,
    pub note: String,
    pub device_id: Option<String>,
    pub device_name: Option<String>,
    pub device_kind: Option<String>,
    pub device_platform: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    /// Pre-brewing it was pulled with, in 0.1 s (pump on, pause).
    pub pre_brew_in_ds: Option<i64>,
    pub pre_brew_out_ds: Option<i64>,
    /// The coffee boiler at the pull, °C (from the hub).
    pub boiler_current_c: Option<f64>,
    pub boiler_target_c: Option<f64>,
    /// The puck prep steps with the tools' names, as JSON (see [`Brew::prep`]).
    pub prep_json: String,
    /// The grinder `grind` was set on.
    pub grinder_id: Option<String>,
    pub grinder_name: Option<String>,
    /// Filter brews: the brewer (V60, AeroPress…), water poured (0.1 g),
    /// water temperature, and the recipe as brewed.
    pub brewer_id: Option<String>,
    pub brewer_name: Option<String>,
    pub water_dg: Option<i64>,
    pub water_temp_c: Option<f64>,
    pub recipe_id: Option<String>,
    pub recipe_name: Option<String>,
    pub recipe: String,
    /// Espresso: the machine it was made on.
    pub machine_id: Option<String>,
    pub machine_name: Option<String>,
    /// Filter: the kettle that heated the water.
    pub kettle_id: Option<String>,
    pub kettle_name: Option<String>,
}

impl Brew {
    /// An espresso shot (as opposed to a filter brew).
    pub fn is_shot(&self) -> bool {
        self.method == "espresso"
    }

    /// `(in, out)` in 0.1 s, when the shot had pre-brewing.
    pub fn pre_brew(&self) -> Option<(i64, i64)> {
        Some((self.pre_brew_in_ds?, self.pre_brew_out_ds?))
    }

    /// The puck prep steps, in order.
    pub fn prep(&self) -> Vec<crate::PrepStep> {
        serde_json::from_str(&self.prep_json).unwrap_or_default()
    }

    /// Start time, or the server's receive time when the clock wasn't set.
    pub fn when(&self) -> i64 {
        self.started_at.unwrap_or(self.created_at)
    }
}

/// A shot as a device uploads it.
#[derive(Debug, Clone)]
pub struct NewBrew {
    pub id: String,
    pub device_id: Option<String>,
    pub started_at: Option<i64>,
    pub duration_ds: i64,
    pub yield_dg: Option<i64>,
    pub target_g: Option<i64>,
    pub bean_id: Option<String>,
    pub source: Option<Source>,
    pub ended: Ended,
    pub rating: Option<i64>,
    pub grind: Option<String>,
    pub dose_dg: Option<i64>,
    pub note: Option<String>,
    /// Pre-brewing `(in, out)` in 0.1 s.
    pub pre_brew: Option<(i64, i64)>,
    /// The coffee boiler at the pull, °C: `(current, target)`.
    pub boiler: Option<pull_domain::shot::Boiler>,
    /// The machine, if the sender knows it ([`Store::machine_for_new`]).
    pub machine_id: Option<String>,
}

/// An edit from the phone, web or MCP. `None` = unchanged.
#[derive(Debug, Clone, Default)]
pub struct BrewEdit {
    pub bean_id: Option<Option<String>>,
    pub dose_dg: Option<Option<i64>>,
    pub grind: Option<String>,
    pub rating: Option<Option<i64>>,
    pub note: Option<String>,
    pub yield_dg: Option<Option<i64>>,
    /// The whole list of steps, in order (empty: no prep).
    pub prep: Option<Vec<crate::PrepEntry>>,
    /// The grinder (`Some(None)`: none). A grind nobody typed follows it.
    pub grinder_id: Option<Option<String>>,
    /// Espresso only: the machine (`Some(None)`: none).
    pub machine_id: Option<Option<String>>,
    /// The coffee boiler `(current, target)` °C, both parts at once
    /// (`Some(None)`: both cleared). Checked by the caller (0–150 °C).
    pub boiler: Option<Option<pull_domain::shot::Boiler>>,
    // Filter brews only (refused on a shot):
    /// A filter method; espresso and filter never turn into each other.
    pub method: Option<String>,
    pub brewer_id: Option<Option<String>>,
    /// The kettle (`Some(None)`: none).
    pub kettle_id: Option<Option<String>>,
    pub water_dg: Option<Option<i64>>,
    pub water_temp_c: Option<Option<f64>>,
    /// The recipe picked (`Some(None)`: none). Its text is copied into
    /// `recipe` unless `recipe` is given too.
    pub recipe_id: Option<Option<String>>,
    /// The recipe as brewed (free text).
    pub recipe: Option<String>,
    pub started_at: Option<i64>,
    pub duration_ds: Option<i64>,
}

/// A filter brew from the app (`source` phone) or typed in (`source` None).
/// Fields left `None` take the carry-over ([`Store::brew_defaults`]).
#[derive(Debug, Clone, Default)]
pub struct NewFilterBrew {
    pub id: String,
    pub device_id: Option<String>,
    pub source: Option<Source>,
    /// A filter method; `None` takes the brewer's.
    pub method: Option<String>,
    pub brewer_id: Option<String>,
    /// The kettle (`Some(None)`: none); `None` takes the last brew's, else the default.
    pub kettle_id: Option<Option<String>>,
    pub bean_id: Option<String>,
    pub started_at: Option<i64>,
    pub duration_ds: i64,
    pub water_dg: Option<i64>,
    pub dose_dg: Option<i64>,
    pub yield_dg: Option<i64>,
    pub grinder_id: Option<Option<String>>,
    pub grind: Option<String>,
    pub water_temp_c: Option<f64>,
    pub recipe_id: Option<Option<String>>,
    pub recipe: Option<String>,
    pub prep: Option<Vec<crate::PrepEntry>>,
    pub rating: Option<i64>,
    pub note: Option<String>,
}

/// What a new filter brew starts from: the last filter brew of the bag,
/// else the last filter brew (the gear is the person's, the dose follows
/// the coffee). Prep comes from the last brew with the same brewer.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BrewDefaults {
    pub brewer_id: Option<String>,
    pub method: Option<String>,
    pub dose_dg: Option<i64>,
    pub water_dg: Option<i64>,
    pub grinder_id: Option<String>,
    pub grind: String,
    pub water_temp_c: Option<f64>,
    pub recipe_id: Option<String>,
    pub recipe: String,
    pub prep: Vec<crate::PrepEntry>,
}

/// Which brews a list shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BrewMode {
    /// Everything.
    #[default]
    All,
    /// Espresso shots (Pull).
    Shots,
    /// Filter brews (Brew).
    Filter,
}

impl BrewMode {
    pub fn parse(s: &str) -> Option<BrewMode> {
        match s {
            "all" | "" => Some(BrewMode::All),
            "pull" | "espresso" | "shots" => Some(BrewMode::Shots),
            "brew" | "filter" => Some(BrewMode::Filter),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            BrewMode::All => "all",
            BrewMode::Shots => "pull",
            BrewMode::Filter => "brew",
        }
    }

    fn sql(self) -> &'static str {
        match self {
            BrewMode::All => "",
            BrewMode::Shots => " AND s.method = 'espresso'",
            BrewMode::Filter => " AND s.method != 'espresso'",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct BrewQuery {
    pub mode: BrewMode,
    pub bean_id: Option<String>,
    pub brewer_id: Option<String>,
    /// Cursor: brews strictly before this (when, id).
    pub before: Option<(i64, String)>,
    pub limit: i64,
}

#[derive(Debug, Clone, Default)]
pub struct ShotQuery {
    pub bean_id: Option<String>,
    /// Cursor: shots strictly before this (when, id).
    pub before: Option<(i64, String)>,
    pub limit: i64,
}

const SELECT: &str = "
SELECT s.id, s.method, s.bean_id, b.name AS bean_name, r.name AS roaster_name, s.started_at, s.duration_ds, s.yield_dg,
  s.target_g, s.source, s.ended, s.dose_dg, s.grind, s.rating, s.note, s.device_id, d.name AS device_name, d.kind AS device_kind,
  d.platform AS device_platform,
  s.created_at, s.updated_at, s.deleted_at, s.pre_brew_in_ds, s.pre_brew_out_ds, s.boiler_current_c, s.boiler_target_c,
  (SELECT json_group_array(json_object('tool_id', j.value->>'tool', 'name', COALESCE(t.name, '?'), 'setting', COALESCE(j.value->>'setting', '')) ORDER BY j.key)
     FROM json_each(s.prep) j LEFT JOIN prep_tools t ON t.id = j.value->>'tool') AS prep_json,
  s.grinder_id, g.name AS grinder_name,
  s.brewer_id, w.name AS brewer_name, s.water_dg, s.water_temp_c, s.recipe_id, rc.name AS recipe_name, s.recipe,
  s.machine_id, mc.name AS machine_name, s.kettle_id, kt.name AS kettle_name
FROM brews s
LEFT JOIN grinders g ON g.id = s.grinder_id
LEFT JOIN kettles kt ON kt.id = s.kettle_id
LEFT JOIN machines mc ON mc.id = s.machine_id
LEFT JOIN brewers w ON w.id = s.brewer_id
LEFT JOIN recipes rc ON rc.id = s.recipe_id
LEFT JOIN beans b ON b.id = s.bean_id
LEFT JOIN roasters r ON r.id = b.roaster_id
LEFT JOIN devices d ON d.id = s.device_id";

/// Outcome of a device upload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Created {
    /// Stored; `bean_missing` when the bean id was unknown and dropped.
    New { bean_missing: bool },
    /// This device already sent this id.
    Again,
}

impl Store {
    pub async fn brew(&self, id: &str) -> Result<Brew> {
        sqlx::query_as::<_, Brew>(q!("{SELECT} WHERE s.id = ?")).bind(id).fetch_optional(&self.pool).await?.ok_or(Error::NotFound)
    }

    async fn default_dose(&self, bean: Option<&str>) -> Result<Option<i64>> {
        Ok(sqlx::query_scalar("SELECT dose_dg FROM beans WHERE id = ?")
            .bind(bean)
            .fetch_optional(&self.pool)
            .await?
            .flatten())
    }

    /// The last recorded setting on this grinder, regardless of the bag.
    async fn last_grind(&self, grinder: Option<&str>, except: &str) -> Result<String> {
        Ok(sqlx::query_scalar(
            "SELECT grind FROM brews WHERE grinder_id IS ? AND grind != '' AND id != ?
               AND deleted_at IS NULL AND method = 'espresso'
             ORDER BY COALESCE(started_at, created_at) DESC, created_at DESC, id DESC LIMIT 1",
        )
        .bind(grinder)
        .bind(except)
        .fetch_optional(&self.pool)
        .await?
        .unwrap_or_default())
    }

    async fn existing_brew_upload(&self, b: &NewBrew) -> Result<Option<Created>> {
        let row: Option<(Option<String>, bool, String)> = sqlx::query_as("SELECT device_id, source IS NULL, method FROM brews WHERE id = ?").bind(&b.id).fetch_optional(&self.pool).await?;
        match row.map(|(d, m, method)| (d, m, method == "espresso")) {
            None => Ok(None),
            Some((_, _, false)) => Err(Error::Conflict("That id is a filter brew.".into())),
            Some((device, _, _)) if device != b.device_id => Err(Error::Conflict("Shot id already used by another device.".into())),
            Some((_, manual, _)) if manual != b.source.is_none() => Err(Error::Conflict("Shot id already used for a different entry type.".into())),
            Some(_) => Ok(Some(Created::Again)),
        }
    }

    /// A retry must match the original device and entry type.
    pub async fn create_brew(&self, b: &NewBrew) -> Result<Created> {
        if let Some(existing) = self.existing_brew_upload(b).await? {
            return Ok(existing);
        }
        let mut bean_missing = false;
        let bean = match &b.bean_id {
            Some(id) if !id.is_empty() => {
                if self.bean_exists(id).await? {
                    Some(id.clone())
                } else {
                    bean_missing = true;
                    None
                }
            }
            _ => None,
        };
        let grinder = self.grinder_for_new(&b.id).await?;
        let dose = self.default_dose(bean.as_deref()).await?;
        let grind = self.last_grind(grinder.as_deref(), &b.id).await?;
        let prep = self.default_prep(&b.id).await?;
        let machine = self.machine_for_new(b.machine_id.as_deref(), b.device_id.as_deref()).await?;
        let t = now();
        let inserted = sqlx::query(
            "INSERT INTO brews (id, bean_id, started_at, duration_ds, yield_dg, target_g, source, ended, dose_dg, grind, rating, note,
               device_id, created_at, updated_at, grind_set_by_hand, dose_set_by_hand, pre_brew_in_ds, pre_brew_out_ds, boiler_current_c, boiler_target_c, prep, grinder_id, machine_id)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO NOTHING",
        )
        .bind(&b.id)
        .bind(&bean)
        .bind(b.started_at)
        .bind(b.duration_ds)
        .bind(b.yield_dg)
        .bind(b.target_g)
        .bind(b.source.map(Source::as_str))
        .bind(b.ended.as_str())
        .bind(b.dose_dg.or(dose))
        .bind(b.grind.clone().unwrap_or(grind))
        .bind(b.rating)
        .bind(b.note.as_deref().unwrap_or(""))
        .bind(&b.device_id)
        .bind(t)
        .bind(t)
        .bind(b.grind.is_some() as i64)
        .bind(b.dose_dg.is_some() as i64)
        .bind(b.pre_brew.map(|p| p.0))
        .bind(b.pre_brew.map(|p| p.1))
        .bind(b.boiler.and_then(|b| b.0))
        .bind(b.boiler.and_then(|b| b.1))
        .bind(prep)
        .bind(&grinder)
        .bind(&machine)
        .execute(&self.pool)
        .await?;
        if inserted.rows_affected() == 0 {
            return self.existing_brew_upload(b).await?
                .ok_or_else(|| Error::Conflict("Shot id already in use.".into()));
        }
        self.change("brew", &b.id, "upsert", b.device_id.as_deref()).await?;
        Ok(Created::New { bean_missing })
    }

    /// The hub's own correction: bean (its done-screen swipe) and/or the late
    /// yield. A bean change takes the new bean's dose unless typed by hand. Only shots this device saved. Returns `bean_missing`.
    pub async fn hub_patch(&self, device: &str, id: &str, bean: Option<Option<String>>, yield_dg: Option<i64>) -> Result<bool> {
        let row = sqlx::query_as::<_, (Option<String>, i64)>("SELECT device_id, dose_set_by_hand FROM brews WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        let Some((Some(owner), dose_hand)) = row else { return Err(Error::NotFound) };
        if owner != device {
            return Err(Error::NotFound);
        }
        let mut bean_missing = false;
        if let Some(bean) = bean {
            let bean = match bean {
                Some(b) if !b.is_empty() => {
                    if self.bean_exists(&b).await? {
                        Some(b)
                    } else {
                        bean_missing = true;
                        None
                    }
                }
                _ => None,
            };
            let dose = self.default_dose(bean.as_deref()).await?;
            sqlx::query(
                "UPDATE brews SET bean_id = ?,
                   dose_dg = CASE WHEN ? THEN dose_dg ELSE ? END,
                   updated_at = ? WHERE id = ?",
            )
            .bind(&bean)
            .bind(dose_hand != 0)
            .bind(dose)
            .bind(now())
            .bind(id)
            .execute(&self.pool)
            .await?;
        }
        if let Some(y) = yield_dg {
            sqlx::query("UPDATE brews SET yield_dg = ?, updated_at = ? WHERE id = ?").bind(y).bind(now()).bind(id).execute(&self.pool).await?;
        }
        self.change("brew", id, "upsert", Some(device)).await?;
        Ok(bean_missing)
    }

    /// An edit from the phone, web or MCP. A bean correction fills dose and
    /// grind from the new bean only where nobody typed a value.
    pub async fn edit_brew(&self, id: &str, e: &BrewEdit, device: Option<&str>) -> Result<Brew> {
        let cur = self.brew(id).await?;
        // Reads first: the transaction below holds the only connection in tests.
        if let Some(Some(g)) = &e.grinder_id {
            self.grinder(g).await.map_err(|_| pull_domain::Invalid::new("unknown grinder"))?;
        }
        let dose = if let Some(bean) = &e.bean_id {
            if let Some(id) = bean && !self.bean_exists(id).await? {
                return Err(pull_domain::Invalid::new("unknown bean").into());
            }
            self.default_dose(bean.as_deref()).await?
        } else {
            None
        };
        let grind = match &e.grinder_id {
            Some(grinder) if cur.is_shot() => Some(self.last_grind(grinder.as_deref(), id).await?),
            Some(grinder) => Some(self.last_filter_grind(grinder.as_deref(), id).await?),
            None => None,
        };
        let prep = match &e.prep {
            Some(p) => Some(self.clean_prep(p).await?),
            None => None,
        };
        let filter_fields = e.method.is_some()
            || e.brewer_id.is_some()
            || e.kettle_id.is_some()
            || e.water_dg.is_some()
            || e.water_temp_c.is_some()
            || e.recipe_id.is_some()
            || e.recipe.is_some()
            || e.started_at.is_some()
            || e.duration_ds.is_some();
        if filter_fields && cur.is_shot() {
            return Err(pull_domain::Invalid::new("method, brewer, water, recipe and times are for filter brews").into());
        }
        if let Some(m) = &e.machine_id {
            if !cur.is_shot() {
                return Err(pull_domain::Invalid::new("a machine is for espresso shots").into());
            }
            if let Some(m) = m {
                self.machine(m).await.map_err(|_| pull_domain::Invalid::new("unknown machine"))?;
            }
        }
        if let Some(m) = &e.method
            && pull_domain::brew::Method::parse_filter(m).is_none()
        {
            return Err(pull_domain::Invalid::new("method must be a filter method").into());
        }
        if let Some(Some(b)) = &e.brewer_id {
            self.brewer(b).await.map_err(|_| pull_domain::Invalid::new("unknown brewer"))?;
        }
        if let Some(Some(k)) = &e.kettle_id {
            self.kettle(k).await.map_err(|_| pull_domain::Invalid::new("unknown kettle"))?;
        }
        if let Some(Some(w)) = e.water_dg
            && !(0..=50000).contains(&w)
        {
            return Err(pull_domain::Invalid::new("water must be 0 to 5000 g").into());
        }
        if let Some(Some(t)) = e.water_temp_c
            && !(0.0..=100.0).contains(&t)
        {
            return Err(pull_domain::Invalid::new("water temperature must be 0 to 100 °C").into());
        }
        if let Some(d) = e.duration_ds
            && !(1..=36000).contains(&d)
        {
            return Err(pull_domain::Invalid::new("time must be 0.1 s to 60 minutes").into());
        }
        let recipe_text = match (&e.recipe_id, &e.recipe) {
            (_, Some(t)) => {
                if t.chars().count() > 4000 {
                    return Err(pull_domain::Invalid::new("recipe must be at most 4000 characters").into());
                }
                Some(t.trim().replace("\r\n", "\n"))
            }
            (Some(Some(r)), None) => Some(self.recipe(r).await.map_err(|_| pull_domain::Invalid::new("unknown recipe"))?.text),
            _ => None,
        };
        if let (Some(Some(r)), Some(_)) = (&e.recipe_id, &e.recipe) {
            self.recipe(r).await.map_err(|_| pull_domain::Invalid::new("unknown recipe"))?;
        }
        let mut tx = self.pool.begin().await?;
        if let Some(m) = &e.method {
            sqlx::query("UPDATE brews SET method = ? WHERE id = ?").bind(m).bind(id).execute(&mut *tx).await?;
        }
        if let Some(b) = &e.brewer_id {
            sqlx::query("UPDATE brews SET brewer_id = ? WHERE id = ?").bind(b).bind(id).execute(&mut *tx).await?;
        }
        if let Some(k) = &e.kettle_id {
            sqlx::query("UPDATE brews SET kettle_id = ? WHERE id = ?").bind(k).bind(id).execute(&mut *tx).await?;
        }
        if let Some(w) = e.water_dg {
            sqlx::query("UPDATE brews SET water_dg = ? WHERE id = ?").bind(w).bind(id).execute(&mut *tx).await?;
        }
        if let Some(t) = e.water_temp_c {
            sqlx::query("UPDATE brews SET water_temp_c = ? WHERE id = ?").bind(t.map(|t| (t * 10.0).round() / 10.0)).bind(id).execute(&mut *tx).await?;
        }
        if let Some(r) = &e.recipe_id {
            sqlx::query("UPDATE brews SET recipe_id = ? WHERE id = ?").bind(r).bind(id).execute(&mut *tx).await?;
        }
        if let Some(t) = &recipe_text {
            sqlx::query("UPDATE brews SET recipe = ? WHERE id = ?").bind(t).bind(id).execute(&mut *tx).await?;
        }
        if let Some(t) = e.started_at {
            sqlx::query("UPDATE brews SET started_at = ? WHERE id = ?").bind(t).bind(id).execute(&mut *tx).await?;
        }
        if let Some(d) = e.duration_ds {
            sqlx::query("UPDATE brews SET duration_ds = ? WHERE id = ?").bind(d).bind(id).execute(&mut *tx).await?;
        }
        if let Some(g) = &e.grinder_id {
            sqlx::query("UPDATE brews SET grinder_id = ? WHERE id = ?").bind(g).bind(id).execute(&mut *tx).await?;
        }
        if let Some(m) = &e.machine_id {
            sqlx::query("UPDATE brews SET machine_id = ? WHERE id = ?").bind(m).bind(id).execute(&mut *tx).await?;
        }
        if let Some(grind) = grind {
            sqlx::query("UPDATE brews SET grind = CASE WHEN grind_set_by_hand = 1 THEN grind ELSE ? END WHERE id = ?").bind(grind).bind(id).execute(&mut *tx).await?;
        }
        if let Some(bean) = &e.bean_id {
            sqlx::query(
                "UPDATE brews SET bean_id = ?,
                   dose_dg = CASE WHEN dose_set_by_hand = 1 THEN dose_dg ELSE ? END WHERE id = ?",
            )
            .bind(bean)
            .bind(dose)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        }
        if let Some(d) = e.dose_dg {
            let max = if cur.is_shot() { 400 } else { 2000 };
            if let Some(v) = d
                && !(0..=max).contains(&v)
            {
                return Err(pull_domain::Invalid::new(format!("dose must be 0 to {}.0 g", max / 10)).into());
            }
            sqlx::query("UPDATE brews SET dose_dg = ?, dose_set_by_hand = 1 WHERE id = ?").bind(d).bind(id).execute(&mut *tx).await?;
        }
        if let Some(g) = &e.grind {
            if g.chars().count() > 40 {
                return Err(pull_domain::Invalid::new("grind must be at most 40 characters").into());
            }
            sqlx::query("UPDATE brews SET grind = ?, grind_set_by_hand = 1 WHERE id = ?").bind(g.trim()).bind(id).execute(&mut *tx).await?;
        }
        if let Some(p) = prep {
            sqlx::query("UPDATE brews SET prep = ?, prep_set_by_hand = 1 WHERE id = ?").bind(p).bind(id).execute(&mut *tx).await?;
        }
        if let Some(r) = e.rating {
            if let Some(v) = r {
                pull_domain::Rating::new(v)?;
            }
            sqlx::query("UPDATE brews SET rating = ? WHERE id = ?").bind(r).bind(id).execute(&mut *tx).await?;
        }
        if let Some(n) = &e.note {
            if n.chars().count() > 2000 {
                return Err(pull_domain::Invalid::new("note must be at most 2000 characters").into());
            }
            sqlx::query("UPDATE brews SET note = ? WHERE id = ?").bind(n).bind(id).execute(&mut *tx).await?;
        }
        if let Some(y) = e.yield_dg {
            sqlx::query("UPDATE brews SET yield_dg = ? WHERE id = ?").bind(y).bind(id).execute(&mut *tx).await?;
        }
        if let Some(b) = e.boiler {
            let (c, t) = b.unwrap_or((None, None));
            sqlx::query("UPDATE brews SET boiler_current_c = ?, boiler_target_c = ? WHERE id = ?").bind(c).bind(t).bind(id).execute(&mut *tx).await?;
        }
        sqlx::query("UPDATE brews SET updated_at = ? WHERE id = ?").bind(now()).bind(&cur.id).execute(&mut *tx).await?;
        tx.commit().await?;
        self.change("brew", id, "upsert", device).await?;
        self.brew(id).await
    }

    pub async fn delete_brew(&self, id: &str, undo: bool, device: Option<&str>) -> Result<()> {
        let res = sqlx::query("UPDATE brews SET deleted_at = ?, updated_at = ? WHERE id = ?")
            .bind((!undo).then(now))
            .bind(now())
            .bind(id)
            .execute(&self.pool)
            .await?;
        if res.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        self.change("brew", id, if undo { "upsert" } else { "delete" }, device).await
    }

    /// Shots a device saved with their time (start, else receipt) in
    /// `from..=to` (unix s), and nothing else.
    pub async fn device_shot_ids(&self, device_id: &str, from: i64, to: i64) -> Result<Vec<String>> {
        Ok(sqlx::query_scalar("SELECT id FROM brews WHERE device_id = ? AND COALESCE(started_at, created_at) BETWEEN ? AND ? ORDER BY COALESCE(started_at, created_at)")
            .bind(device_id)
            .bind(from)
            .bind(to)
            .fetch_all(&self.pool)
            .await?)
    }

    /// Delete these shots for good (their curves go with them); the change
    /// feed records each as deleted so apps drop them.
    pub async fn purge_brews(&self, ids: &[String]) -> Result<u64> {
        let mut tx = self.pool.begin().await?;
        let t = now();
        let mut n = 0;
        for id in ids {
            n += sqlx::query("DELETE FROM brews WHERE id = ?").bind(id).execute(&mut *tx).await?.rows_affected();
            sqlx::query("INSERT INTO changes (entity, entity_id, op, device_id, at) VALUES ('brew', ?, 'delete', NULL, ?)").bind(id).bind(t).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(n)
    }

    /// Shots, newest first, not deleted.
    pub async fn shots(&self, q: &ShotQuery) -> Result<Vec<Brew>> {
        self.brews(&BrewQuery { mode: BrewMode::Shots, bean_id: q.bean_id.clone(), brewer_id: None, before: q.before.clone(), limit: q.limit }).await
    }

    /// Brews of a mode, newest first, not deleted.
    pub async fn brews(&self, q: &BrewQuery) -> Result<Vec<Brew>> {
        let mut sql = format!("{SELECT} WHERE s.deleted_at IS NULL{}", q.mode.sql());
        if q.bean_id.is_some() {
            sql.push_str(" AND s.bean_id = ?");
        }
        if q.brewer_id.is_some() {
            sql.push_str(" AND s.brewer_id = ?");
        }
        if q.before.is_some() {
            sql.push_str(" AND (COALESCE(s.started_at, s.created_at), s.id) < (?, ?)");
        }
        sql.push_str(" ORDER BY COALESCE(s.started_at, s.created_at) DESC, s.id DESC LIMIT ?");
        let mut query = sqlx::query_as::<_, Brew>(sqlx::AssertSqlSafe(sql));
        if let Some(b) = &q.bean_id {
            query = query.bind(b);
        }
        if let Some(b) = &q.brewer_id {
            query = query.bind(b);
        }
        if let Some((w, id)) = &q.before {
            query = query.bind(*w).bind(id);
        }
        Ok(query.bind(if q.limit > 0 { q.limit } else { 50 }).fetch_all(&self.pool).await?)
    }

    /// Find comparison candidates across shot history, including finished bags.
    pub async fn search_comparison_shots(&self, exclude_id: &str, term: &str, day: Option<std::ops::Range<i64>>) -> Result<Vec<Brew>> {
        Ok(sqlx::query_as::<_, Brew>(q!("{SELECT}
            WHERE s.deleted_at IS NULL AND s.method = 'espresso' AND s.id != ?
              AND (instr(lower(COALESCE(b.name, '') || ' ' || COALESCE(r.name, '') || ' ' || COALESCE(s.note, '')), lower(?)) > 0
                   OR (COALESCE(s.started_at, s.created_at) >= ? AND COALESCE(s.started_at, s.created_at) < ?))
            ORDER BY COALESCE(s.started_at, s.created_at) DESC, s.id DESC LIMIT 50"))
            .bind(exclude_id)
            .bind(day.is_none().then_some(term))
            .bind(day.as_ref().map(|day| day.start))
            .bind(day.map(|day| day.end))
            .fetch_all(&self.pool)
            .await?)
    }

    /// A hub-saved shot matching a phone's view of it: identical duration,
    /// start within `window_s` (or, without a start, received within it).
    pub async fn match_shots(&self, duration_ds: i64, started_at: Option<i64>, ended_after: Option<i64>, window_s: i64) -> Result<Vec<Brew>> {
        let window = window_s.clamp(0, 600);
        let rows = if let Some(t) = started_at {
            sqlx::query_as::<_, Brew>(q!(
                "{SELECT} WHERE s.deleted_at IS NULL AND s.duration_ds = ? AND s.started_at BETWEEN ? AND ? AND d.kind = 'hub' ORDER BY s.started_at"
            ))
            .bind(duration_ds)
            .bind(t - window)
            .bind(t + window)
            .fetch_all(&self.pool)
            .await?
        } else if let Some(t) = ended_after {
            sqlx::query_as::<_, Brew>(q!(
                "{SELECT} WHERE s.deleted_at IS NULL AND s.duration_ds = ? AND s.created_at BETWEEN ? AND ? AND d.kind = 'hub' ORDER BY s.created_at"
            ))
            .bind(duration_ds)
            .bind(t)
            .bind(t + window)
            .fetch_all(&self.pool)
            .await?
        } else {
            Vec::new()
        };
        Ok(rows)
    }
}

impl Store {
    /// The last setting on this grinder among filter brews.
    async fn last_filter_grind(&self, grinder: Option<&str>, except: &str) -> Result<String> {
        Ok(sqlx::query_scalar(
            "SELECT grind FROM brews WHERE grinder_id IS ? AND grind != '' AND id != ?
               AND deleted_at IS NULL AND method != 'espresso'
             ORDER BY COALESCE(started_at, created_at) DESC, created_at DESC, id DESC LIMIT 1",
        )
        .bind(grinder)
        .bind(except)
        .fetch_optional(&self.pool)
        .await?
        .unwrap_or_default())
    }

    /// What a new filter brew of this bag (and brewer, when picked) starts
    /// from; see [`BrewDefaults`]. `except`: the brew itself.
    pub async fn brew_defaults(&self, bean: Option<&str>, brewer: Option<&str>, except: &str) -> Result<BrewDefaults> {
        type Row = (Option<String>, String, Option<i64>, Option<i64>, Option<String>, String, Option<f64>, Option<String>, String);
        const COLS: &str = "brewer_id, method, dose_dg, water_dg, grinder_id, grind, water_temp_c, recipe_id, recipe";
        let order = "ORDER BY COALESCE(started_at, created_at) DESC, created_at DESC, id DESC LIMIT 1";
        let base = "deleted_at IS NULL AND method != 'espresso' AND id != ?";
        // The brewer given wins; then the bag's last brew, then the last brew.
        let mut last: Option<Row> = None;
        if let Some(w) = brewer {
            last = sqlx::query_as(q!("SELECT {COLS} FROM brews WHERE {base} AND brewer_id = ? AND bean_id IS ? {order}")).bind(except).bind(w).bind(bean).fetch_optional(&self.pool).await?;
            if last.is_none() {
                last = sqlx::query_as(q!("SELECT {COLS} FROM brews WHERE {base} AND brewer_id = ? {order}")).bind(except).bind(w).fetch_optional(&self.pool).await?;
            }
        }
        if last.is_none() && bean.is_some() {
            last = sqlx::query_as(q!("SELECT {COLS} FROM brews WHERE {base} AND bean_id = ? {order}")).bind(except).bind(bean).fetch_optional(&self.pool).await?;
        }
        if last.is_none() {
            last = sqlx::query_as(q!("SELECT {COLS} FROM brews WHERE {base} {order}")).bind(except).fetch_optional(&self.pool).await?;
        }
        let mut d = match last {
            Some((brewer_id, method, dose_dg, water_dg, grinder_id, grind, water_temp_c, recipe_id, recipe)) => {
                BrewDefaults { brewer_id, method: Some(method), dose_dg, water_dg, grinder_id, grind, water_temp_c, recipe_id, recipe, prep: Vec::new() }
            }
            None => BrewDefaults { grinder_id: self.grinder_for_new_filter().await?, ..BrewDefaults::default() },
        };
        if let Some(w) = brewer {
            if d.brewer_id.as_deref() != Some(w) {
                d.brewer_id = Some(w.to_owned());
                d.recipe_id = None;
                d.recipe = String::new();
            }
            d.method = self.brewer(w).await.ok().map(|b| b.method);
        }
        // An archived brewer or recipe is not offered again.
        if let Some(w) = &d.brewer_id
            && self.brewer(w).await.map(|b| b.archived_at.is_some()).unwrap_or(true)
        {
            d.brewer_id = None;
        }
        if let Some(r) = &d.recipe_id
            && self.recipe(r).await.map(|r| r.archived_at.is_some()).unwrap_or(true)
        {
            d.recipe_id = None;
        }
        // Prep: the routine with this brewer (its paper), else none.
        let prep: Option<String> = match &d.brewer_id {
            Some(w) => sqlx::query_scalar(q!("SELECT prep FROM brews WHERE {base} AND brewer_id = ? {order}")).bind(except).bind(w).fetch_optional(&self.pool).await?,
            None => None,
        };
        d.prep = prep.and_then(|p| serde_json::from_str(&p).ok()).unwrap_or_default();
        Ok(d)
    }

    /// A filter brew's grinder when none came before: the last filter
    /// brew's, else the default grinder.
    async fn grinder_for_new_filter(&self) -> Result<Option<String>> {
        let last: Option<Option<String>> = sqlx::query_scalar(
            "SELECT grinder_id FROM brews WHERE deleted_at IS NULL AND grinder_id IS NOT NULL AND method != 'espresso'
             ORDER BY COALESCE(started_at, created_at) DESC, created_at DESC LIMIT 1",
        )
        .fetch_optional(&self.pool)
        .await?;
        if let Some(Some(g)) = last {
            return Ok(Some(g));
        }
        Ok(sqlx::query_scalar("SELECT id FROM grinders WHERE default_for_new = 1 AND archived_at IS NULL").fetch_optional(&self.pool).await?)
    }

    async fn existing_filter_upload(&self, b: &NewFilterBrew) -> Result<Option<Created>> {
        let row: Option<(Option<String>, String)> = sqlx::query_as("SELECT device_id, method FROM brews WHERE id = ?").bind(&b.id).fetch_optional(&self.pool).await?;
        match row {
            None => Ok(None),
            Some((_, m)) if m == "espresso" => Err(Error::Conflict("That id is an espresso shot.".into())),
            Some((device, _)) if device != b.device_id => Err(Error::Conflict("Brew id already used by another device.".into())),
            Some(_) => Ok(Some(Created::Again)),
        }
    }

    /// A filter brew. A retry from the same device answers `Again`.
    pub async fn create_filter_brew(&self, b: &NewFilterBrew) -> Result<Created> {
        if !pull_domain::is_id(&b.id) {
            return Err(pull_domain::Invalid::new("id must be 15 characters [a-z0-9]").into());
        }
        if let Some(existing) = self.existing_filter_upload(b).await? {
            return Ok(existing);
        }
        if !(1..=36000).contains(&b.duration_ds) {
            return Err(pull_domain::Invalid::new("time must be 0.1 s to 60 minutes").into());
        }
        if b.water_dg.is_some_and(|w| !(0..=50000).contains(&w)) || b.yield_dg.is_some_and(|w| !(0..=50000).contains(&w)) {
            return Err(pull_domain::Invalid::new("water and beverage are 0 to 5000 g").into());
        }
        if b.dose_dg.is_some_and(|d| !(0..=2000).contains(&d)) {
            return Err(pull_domain::Invalid::new("dose must be 0 to 200 g").into());
        }
        if b.water_temp_c.is_some_and(|t| !(0.0..=100.0).contains(&t)) {
            return Err(pull_domain::Invalid::new("water temperature must be 0 to 100 °C").into());
        }
        if let Some(r) = b.rating {
            pull_domain::Rating::new(r)?;
        }
        if b.note.as_ref().is_some_and(|n| n.chars().count() > 2000) || b.grind.as_ref().is_some_and(|g| g.chars().count() > 40) || b.recipe.as_ref().is_some_and(|r| r.chars().count() > 4000) {
            return Err(pull_domain::Invalid::new("Use up to 2000 characters for the note, 40 for the grind and 4000 for the recipe.").into());
        }
        let mut bean_missing = false;
        let bean = match &b.bean_id {
            Some(id) if !id.is_empty() => {
                if self.bean_exists(id).await? {
                    Some(id.clone())
                } else {
                    bean_missing = true;
                    None
                }
            }
            _ => None,
        };
        let brewer = match &b.brewer_id {
            Some(w) => Some(self.brewer(w).await.map_err(|_| pull_domain::Invalid::new("unknown brewer"))?),
            None => None,
        };
        let method = match (&b.method, &brewer) {
            (Some(m), _) => pull_domain::brew::Method::parse_filter(m).ok_or_else(|| pull_domain::Invalid::new("method must be a filter method"))?,
            (None, Some(w)) => w.method(),
            (None, None) => {
                return Err(pull_domain::Invalid::new("a filter brew needs a method or a brewer").into());
            }
        };
        let d = self.brew_defaults(bean.as_deref(), b.brewer_id.as_deref(), &b.id).await?;
        let grinder = match &b.grinder_id {
            Some(Some(g)) => Some(self.grinder(g).await.map_err(|_| pull_domain::Invalid::new("unknown grinder"))?.id),
            Some(None) => None,
            None => d.grinder_id.clone(),
        };
        let grind = match &b.grind {
            Some(g) => g.trim().to_owned(),
            None if grinder == d.grinder_id => d.grind.clone(),
            None => self.last_filter_grind(grinder.as_deref(), &b.id).await?,
        };
        let recipe_id = match &b.recipe_id {
            Some(Some(r)) => Some(self.recipe(r).await.map_err(|_| pull_domain::Invalid::new("unknown recipe"))?.id),
            Some(None) => None,
            None if b.recipe.is_none() => d.recipe_id.clone(),
            None => None,
        };
        let recipe = match (&b.recipe, &recipe_id, &b.recipe_id) {
            (Some(t), _, _) => t.trim().replace("\r\n", "\n"),
            (None, Some(r), Some(_)) => self.recipe(r).await?.text,
            (None, _, None) => d.recipe.clone(),
            _ => String::new(),
        };
        let prep = match &b.prep {
            Some(p) => self.clean_prep(p).await?,
            None => serde_json::to_string(&d.prep).expect("serializes"),
        };
        let kettle = match &b.kettle_id {
            Some(Some(k)) => Some(self.kettle(k).await.map_err(|_| pull_domain::Invalid::new("unknown kettle"))?.id),
            Some(None) => None,
            None => self.kettle_for_new(&b.id).await?,
        };
        let t = now();
        let inserted = sqlx::query(
            "INSERT INTO brews (id, method, bean_id, started_at, duration_ds, yield_dg, source, dose_dg, grind, rating, note, device_id,
               created_at, updated_at, grind_set_by_hand, dose_set_by_hand, prep, prep_set_by_hand, grinder_id,
               brewer_id, water_dg, water_temp_c, recipe_id, recipe, kettle_id)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO NOTHING",
        )
        .bind(&b.id)
        .bind(method.as_str())
        .bind(&bean)
        .bind(b.started_at)
        .bind(b.duration_ds)
        .bind(b.yield_dg)
        .bind(b.source.map(Source::as_str))
        .bind(b.dose_dg.or(d.dose_dg))
        .bind(&grind)
        .bind(b.rating)
        .bind(b.note.as_deref().unwrap_or("").trim())
        .bind(&b.device_id)
        .bind(t)
        .bind(t)
        .bind(b.grind.is_some() as i64)
        .bind(b.dose_dg.is_some() as i64)
        .bind(prep)
        .bind(b.prep.is_some() as i64)
        .bind(&grinder)
        .bind(&b.brewer_id)
        .bind(b.water_dg)
        .bind(b.water_temp_c.or(d.water_temp_c).map(|t| (t * 10.0).round() / 10.0))
        .bind(&recipe_id)
        .bind(&recipe)
        .bind(&kettle)
        .execute(&self.pool)
        .await?;
        if inserted.rows_affected() == 0 {
            return self.existing_filter_upload(b).await?.ok_or_else(|| Error::Conflict("Brew id already in use.".into()));
        }
        self.change("brew", &b.id, "upsert", b.device_id.as_deref()).await?;
        Ok(Created::New { bean_missing })
    }
}
