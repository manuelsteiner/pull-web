//! PULL's use cases. The hub API, the phone/web API, the web pages and (later)
//! MCP all call this; none of them talks to the store directly.
#![forbid(unsafe_code)]

// Vendored OpenSSL (static) for webauthn-rs; see the workspace Cargo.toml.
use openssl as _;

mod auth;
pub mod fetch;
mod hub;
mod oauth;
mod oidc;
mod passkey;
mod push;
mod stats;
mod curves;
mod machines;
pub mod lamarzocco;
mod pre_extraction;
mod machine_cloud;
mod care;
pub use care::{CareDue, CareRun, CareState};
pub use pull_store::{CareAdded, CareEntry, NewCare};
mod firmware;
mod kettle;
pub use kettle::{KettleSettings, KettleSettingsPatch, KettleState, KettleStatus};
pub use pull_store::{KETTLE_KINDS, Kettle, KettleInput};

use std::{path::Path, sync::Arc};

use pull_media::{Files, MediaError, Variant};
use pull_store::{Bean, BeanInput, Brew, BrewEdit, Image, NewImage, ShotQuery, Store};
use tokio::sync::broadcast;

pub use auth::{Session, hash_password};
pub use hub::{HubBattery, HubShot, HubState, MAX_LOG, ShotOutcome};
pub use oauth::{Authorize, AuthorizeError, AuthorizeRequest, OAuthError, Registered, Registration, SCOPE, TokenRequest};
pub use oidc::{OidcConfig, OidcOutcome};
pub use passkey::PasskeyInfo;
pub use push::Notice;
pub use pull_store::PushSubscription;
pub use machines::{MachineInput, check_ble_token};
pub use machine_cloud::{MachineChange, SmartStandby, WakeUp, view as machine_cloud_view};
pub use pre_extraction::{InOut as PreInOut, OutOnly as PreOutOnly, PreChange, PreError, view as pre_extraction_view};
pub use firmware::{FirmwareOverview, signature_ok};
pub use pull_store::{Channel as FirmwareChannel, Release};
pub use pull_store::{CurveFacts, CurveRow, Machine};
pub use stats::{AgeBucket, BeanLine, BeanStats, BrewOverview, BrewSummary, DialPoint, GearLine, Setup, summarize_brews, Day, FlowSummary, Overview, Period, Summary, grind_number, month_start, summarize, week_start};
pub use pull_store::OidcIdentity;
pub use pull_store::{ACCESS_TTL, TokenPair};
/// WebAuthn types the web pages exchange with the browser.
pub mod webauthn {
    pub use webauthn_rs::prelude::{CreationChallengeResponse, PublicKeyCredential, RegisterPublicKeyCredential, RequestChallengeResponse};
}
pub use pull_store::{Device, DeviceKind, Hub, HubLog, Roaster, now};

/// "4k7q 9mxd" → "4K7Q-9MXD".
fn normalize_code(code: &str) -> String {
    let raw: String = code.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase()).collect();
    if raw.len() == 8 { format!("{}-{}", &raw[..4], &raw[4..]) } else { raw }
}

/// What changed, published after the write committed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    BeanChanged(String),
    ShotCreated(String),
    ShotChanged(String),
    /// A filter brew was saved, edited or deleted (never a shot event: the
    /// hub and today's app only know shots).
    BrewChanged(String),
    /// A brewer or recipe changed.
    GearChanged,
    PickChanged(String),
    PickSeen(String),
    HubOnline(String, bool),
    /// A machine, its token, or a hub's machine changed (the hub state carries it).
    MachineChanged(String),
    /// "Get logs" pressed for this hub, or it sent logs.
    HubLogs(String),
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not found")]
    NotFound,
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Conflict(String),
    #[error("unauthorized")]
    Unauthorized,
    #[error("{0}")]
    Media(#[from] MediaError),
    #[error("internal error")]
    Internal(String),
}

impl From<pull_store::Error> for Error {
    fn from(e: pull_store::Error) -> Self {
        match e {
            pull_store::Error::NotFound => Error::NotFound,
            pull_store::Error::Conflict(m) => Error::Conflict(m),
            pull_store::Error::Invalid(i) => Error::Invalid(i.0),
            other => {
                tracing::error!("store: {other}");
                Error::Internal(other.to_string())
            }
        }
    }
}

impl From<pull_domain::Invalid> for Error {
    fn from(e: pull_domain::Invalid) -> Self {
        Error::Invalid(e.0)
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

struct Inner {
    store: Store,
    files: Files,
    events: broadcast::Sender<Event>,
    online: std::sync::Mutex<std::collections::HashMap<String, usize>>,
    public_url: std::sync::RwLock<Option<String>>,
    ceremonies: passkey::Ceremonies,
    oidc: oidc::Flows,
    push_any_endpoint: std::sync::atomic::AtomicBool,
    failed_logins: std::sync::Mutex<Vec<i64>>,
    failed_pairs: std::sync::Mutex<Vec<i64>>,
    lm: lamarzocco::Clients,
    lm_base: std::sync::RwLock<String>,
    lm_snapshots: std::sync::Mutex<std::collections::HashSet<String>>,
    /// Log uploads per hub in the last hour (rate limit).
    log_uploads: std::sync::Mutex<std::collections::HashMap<String, Vec<i64>>>,
    kettles: kettle::Kettles,
}

/// A shot entered by hand.
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct HandShot {
    pub bean_id: Option<String>,
    pub started_at: i64,
    pub duration_ds: i64,
    pub yield_dg: Option<i64>,
    pub dose_dg: Option<i64>,
    pub grind: Option<String>,
    pub rating: Option<i64>,
    #[serde(default)]
    pub note: String,
    /// The machine; missing, the hub picks ([`pull_store::Store::machine_for_new`]).
    #[serde(default)]
    pub machine_id: Option<String>,
    /// The coffee boiler `(current, target)` °C, checked by the caller
    /// (`pull_domain::shot::boiler_edit`).
    #[serde(skip)]
    pub boiler: Option<pull_domain::shot::Boiler>,
}

/// The application: cheap to clone, shared by every front door.
#[derive(Clone)]
pub struct Pull(Arc<Inner>);

impl Pull {
    pub fn new(store: Store, files: Files) -> Pull {
        let (events, _) = broadcast::channel(256);
        Pull(Arc::new(Inner { store, files, events, online: Default::default(), public_url: Default::default(), ceremonies: Default::default(), oidc: Default::default(), push_any_endpoint: Default::default(), failed_logins: Default::default(), failed_pairs: Default::default(), lm: Default::default(), lm_base: std::sync::RwLock::new(lamarzocco::BASE_URL.to_owned()), lm_snapshots: Default::default(), log_uploads: Default::default(), kettles: Default::default() }))
    }

    pub async fn open(data_dir: &Path) -> Result<Pull> {
        std::fs::create_dir_all(data_dir).map_err(|e| Error::Internal(e.to_string()))?;
        let store = Store::open(&data_dir.join("pull.db")).await?;
        Ok(Pull::new(store, Files::new(data_dir.join("files"))))
    }

    /// The external base URL (`https://host`), when set (`--public-url`).
    pub fn set_public_url(&self, url: Option<String>) {
        if let Ok(mut p) = self.0.public_url.write() {
            *p = url.map(|u| u.trim_end_matches('/').to_owned()).filter(|u| !u.is_empty());
        }
    }

    /// The base URL clients see: the configured one, else from the request's
    /// `Host` (plain http; fine on the LAN, set `--public-url` behind TLS).
    pub fn base_url(&self, host: Option<&str>) -> String {
        if let Some(u) = self.0.public_url.read().ok().and_then(|p| p.clone()) {
            return u;
        }
        format!("http://{}", host.unwrap_or("localhost"))
    }

    pub fn store(&self) -> &Store {
        &self.0.store
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.0.events.subscribe()
    }

    fn emit(&self, e: Event) {
        let _ = self.0.events.send(e);
    }

    // --- Devices ---------------------------------------------------------

    pub async fn device_by_token(&self, token: &str) -> Result<Option<Device>> {
        Ok(self.0.store.device_by_token(token).await?)
    }

    pub async fn create_hub(&self, name: &str, tz_offset_s: i64, tz: &str) -> Result<(Device, String)> {
        let (d, token) = self.0.store.create_device(DeviceKind::Hub, name).await?;
        self.0.store.set_hub_tz(&d.id, Some(tz_offset_s), Some(tz)).await?;
        if let Some(zone) = pull_domain::zone::guess(tz) {
            self.0.store.set_hub_zone(&d.id, zone).await?;
        }
        Ok((d, token))
    }

    /// A new hub with its time zone picked by IANA name.
    pub async fn create_hub_in(&self, name: &str, zone: &str) -> Result<(Device, String)> {
        let rule = pull_domain::zone::rule(zone).ok_or_else(|| Error::Invalid("Unknown time zone.".into()))?;
        let (d, token) = self.0.store.create_device(DeviceKind::Hub, name).await?;
        self.0.store.set_hub_tz(&d.id, Some(0), Some(rule)).await?;
        self.0.store.set_hub_zone(&d.id, zone).await?;
        Ok((d, token))
    }

    pub async fn create_device(&self, kind: DeviceKind, name: &str) -> Result<(Device, String)> {
        Ok(self.0.store.create_device(kind, name).await?)
    }

    pub async fn devices(&self) -> Result<Vec<Device>> {
        Ok(self.0.store.devices().await?)
    }

    pub async fn revoke_device(&self, id: &str) -> Result<()> {
        self.0.store.revoke_device(id).await?;
        Ok(self.0.store.delete_oauth_tokens(id).await?)
    }

    pub async fn hub(&self, id: &str) -> Result<Hub> {
        Ok(self.0.store.hub(id).await?)
    }

    pub async fn hubs(&self) -> Result<Vec<Hub>> {
        Ok(self.0.store.hubs().await?)
    }

    pub async fn set_hub_tz(&self, name: &str, tz: &str) -> Result<Hub> {
        let hub = self.0.store.hub_by_name(name).await?;
        self.0.store.set_hub_tz(&hub.id, None, Some(tz)).await?;
        self.emit(Event::PickChanged(hub.id.clone()));
        Ok(self.0.store.hub(&hub.id).await?)
    }

    /// The hub has an open event stream (tracked in memory).
    pub fn hub_online(&self, hub: &str) -> bool {
        self.0.online.lock().map(|m| m.get(hub).copied().unwrap_or(0) > 0).unwrap_or(false)
    }

    pub fn hub_stream(&self, hub: &str, open: bool) {
        let changed = {
            let Ok(mut m) = self.0.online.lock() else {
                return;
            };
            let n = m.entry(hub.to_owned()).or_insert(0);
            let before = *n > 0;
            if open {
                *n += 1;
            } else {
                *n = n.saturating_sub(1);
            }
            before != (*n > 0)
        };
        if changed {
            self.emit(Event::HubOnline(hub.to_owned(), open));
        }
    }

    /// Set the shared pick for a hub from the phone or web (now).
    pub async fn pick(&self, hub: &str, bean: Option<&str>, by: Option<&str>) -> Result<bool> {
        if let Some(b) = bean {
            if !self.0.store.bean_exists(b).await? {
                return Err(Error::NotFound);
            }
            // A bag in the freezer isn't offered to the hub.
            if self.0.store.bean(b).await?.frozen(self.local_tz().await.day(now())) {
                return Err(pull_domain::Invalid::new("that bag is in the freezer; set its thawed date first").into());
            }
        }
        let applied = self.0.store.set_pick(hub, bean, now(), by).await?;
        if applied {
            self.emit(Event::PickChanged(hub.to_owned()));
        }
        Ok(applied)
    }

    /// After a shot is saved or changed: picks it outlived are cleared
    /// ([`pull_store::Store::expire_picks`]) and their hubs told. Never fails
    /// the shot.
    pub async fn expire_picks(&self) {
        match self.0.store.expire_picks().await {
            Ok(hubs) => {
                for h in hubs {
                    self.emit(Event::PickChanged(h));
                }
            }
            Err(error) => tracing::warn!(%error, "could not clear outlived picks"),
        }
    }

    // --- Beans -----------------------------------------------------------

    pub async fn beans(&self, archived: Option<bool>) -> Result<Vec<Bean>> {
        Ok(self.0.store.beans(archived).await?)
    }

    /// Bags in the Beans list's order ([`pull_domain::lineup`]): open ones
    /// by last pull, then up next by readiness, then finished ones.
    pub async fn beans_in_order(&self, archived: Option<bool>, tz: &pull_domain::tz::Tz) -> Result<Vec<Bean>> {
        let mut v = self.beans(archived).await?;
        let today = tz.day(now());
        pull_domain::lineup::sort(&mut v, |b| lineup_bag(b, today));
        Ok(v)
    }

    /// The Beans list's order: as [`Pull::beans_in_order`], but a filter
    /// brew opens a bag as a shot does, and the open bags go by their last
    /// use of either kind. The hub, its page and the shot pickers keep the
    /// espresso order.
    pub async fn beans_by_use(&self, archived: Option<bool>, tz: &pull_domain::tz::Tz) -> Result<Vec<Bean>> {
        let mut v = self.beans(archived).await?;
        let today = tz.day(now());
        pull_domain::lineup::sort(&mut v, |b| used_bag(b, today));
        Ok(v)
    }

    pub async fn bean(&self, id: &str) -> Result<Bean> {
        Ok(self.0.store.bean(id).await?)
    }

    pub async fn grinders(&self) -> Result<Vec<pull_store::Grinder>> {
        Ok(self.0.store.grinders().await?)
    }

    pub async fn grinder(&self, id: &str) -> Result<pull_store::Grinder> {
        Ok(self.0.store.grinder(id).await?)
    }

    pub async fn add_grinder(&self, name: &str, note: &str, device: Option<&str>) -> Result<pull_store::Grinder> {
        Ok(self.0.store.add_grinder(name, note, device).await?)
    }

    pub async fn edit_grinder(&self, id: &str, name: &str, note: &str, device: Option<&str>) -> Result<pull_store::Grinder> {
        Ok(self.0.store.edit_grinder(id, name, note, device).await?)
    }

    pub async fn archive_grinder(&self, id: &str, archived: bool, device: Option<&str>) -> Result<()> {
        Ok(self.0.store.archive_grinder(id, archived, device).await?)
    }

    pub async fn set_default_grinder(&self, id: &str, default: bool, device: Option<&str>) -> Result<()> {
        Ok(self.0.store.set_default_grinder(id, default, device).await?)
    }

    /// Returns the trash entry for undo.
    pub async fn delete_grinder(&self, id: &str, device: Option<&str>) -> Result<String> {
        Ok(self.0.store.delete_grinder(id, device).await?)
    }

    pub async fn prep_tools(&self) -> Result<Vec<pull_store::PrepTool>> {
        Ok(self.0.store.prep_tools().await?)
    }

    pub async fn prep_tool(&self, id: &str) -> Result<pull_store::PrepTool> {
        Ok(self.0.store.prep_tool(id).await?)
    }

    pub async fn add_prep_tool(&self, name: &str, setting: &str, note: &str) -> Result<pull_store::PrepTool> {
        Ok(self.0.store.add_prep_tool(name, setting, note).await?)
    }

    pub async fn edit_prep_tool(&self, id: &str, name: &str, setting: &str, note: &str) -> Result<pull_store::PrepTool> {
        Ok(self.0.store.edit_prep_tool(id, name, setting, note).await?)
    }

    pub async fn set_prep_tool_mode(&self, id: &str, mode: &str) -> Result<pull_store::PrepTool> {
        Ok(self.0.store.set_prep_tool_mode(id, mode).await?)
    }

    pub async fn archive_prep_tool(&self, id: &str, archived: bool) -> Result<()> {
        Ok(self.0.store.archive_prep_tool(id, archived).await?)
    }

    /// Returns the trash entry for undo.
    pub async fn delete_prep_tool(&self, id: &str) -> Result<String> {
        Ok(self.0.store.delete_prep_tool(id).await?)
    }

    pub async fn roasters(&self) -> Result<Vec<Roaster>> {
        Ok(self.0.store.roasters().await?)
    }

    pub async fn roaster(&self, id: &str) -> Result<Roaster> {
        Ok(self.0.store.roaster(id).await?)
    }

    /// Roasters whose name contains `query` (case- and accent-insensitive,
    /// ignoring spaces and punctuation), best match first.
    pub async fn find_roasters(&self, query: &str) -> Result<Vec<Roaster>> {
        fn fold(s: &str) -> String {
            s.chars()
                .flat_map(char::to_lowercase)
                .map(|c| match c {
                    'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
                    'è' | 'é' | 'ê' | 'ë' => 'e',
                    'ì' | 'í' | 'î' | 'ï' => 'i',
                    'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => 'o',
                    'ù' | 'ú' | 'û' | 'ü' => 'u',
                    'ñ' => 'n',
                    'ç' => 'c',
                    'ß' => 's',
                    c => c,
                })
                .filter(|c| c.is_alphanumeric())
                .collect()
        }
        let q = fold(query);
        let mut hits: Vec<(u8, Roaster)> = self
            .roasters()
            .await?
            .into_iter()
            .filter_map(|r| {
                let n = fold(&r.name);
                let rank = if n == q {
                    0
                } else if n.starts_with(&q) || q.starts_with(&n) {
                    1
                } else if n.contains(&q) || (!n.is_empty() && q.contains(&n)) {
                    2
                } else {
                    return None;
                };
                Some((rank, r))
            })
            .collect();
        hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));
        Ok(hits.into_iter().map(|(_, r)| r).collect())
    }

    /// A roaster by exact name (case-insensitive), created if new; then the
    /// URL is set when given.
    pub async fn create_roaster(&self, name: &str, url: Option<&str>, device: Option<&str>) -> Result<Roaster> {
        let r = self.0.store.roaster_by_name(name, true).await?.ok_or_else(|| Error::Invalid("A roaster needs a name.".into()))?;
        match url {
            Some(u) => Ok(self.0.store.update_roaster(&r.id, None, Some(Some(u)), device).await?),
            None => Ok(r),
        }
    }

    pub async fn update_roaster(&self, id: &str, name: Option<&str>, url: Option<Option<&str>>, device: Option<&str>) -> Result<Roaster> {
        Ok(self.0.store.update_roaster(id, name, url, device).await?)
    }

    pub async fn delete_roaster(&self, id: &str, device: Option<&str>) -> Result<()> {
        Ok(self.0.store.delete_roaster(id, device).await?)
    }

    pub async fn create_bean(&self, input: &BeanInput, device: Option<&str>) -> Result<Bean> {
        let b = self.0.store.create_bean(input, device).await?;
        self.emit(Event::BeanChanged(b.row.id.clone()));
        Ok(b)
    }

    pub async fn update_bean(&self, id: &str, input: &BeanInput, device: Option<&str>) -> Result<Bean> {
        let b = self.0.store.update_bean(id, input, device).await?;
        self.emit(Event::BeanChanged(id.to_owned()));
        Ok(b)
    }

    pub async fn archive_bean(&self, id: &str, archived: bool, device: Option<&str>) -> Result<()> {
        self.0.store.set_archived(id, archived, device).await?;
        self.emit(Event::BeanChanged(id.to_owned()));
        Ok(())
    }

    pub async fn rebuy_bean(&self, id: &str, roast_date: Option<String>, device: Option<&str>) -> Result<Bean> {
        let b = self.0.store.rebuy_bean(id, roast_date, device).await?;
        self.emit(Event::BeanChanged(b.row.id.clone()));
        Ok(b)
    }

    /// Returns the trash entry for undo; the bag's image files stay until
    /// it expires (`purge_trash`).
    pub async fn delete_bean(&self, id: &str, device: Option<&str>) -> Result<String> {
        let t = self.0.store.delete_bean(id, device).await?;
        self.emit(Event::BeanChanged(id.to_owned()));
        Ok(t)
    }

    // --- Undo --------------------------------------------------------------

    /// A delete that can still be undone.
    pub async fn trashed(&self, id: &str) -> Result<pull_store::Trashed> {
        Ok(self.0.store.trashed(id).await?)
    }

    /// Delete a shot from the web, keeping an undo entry.
    pub async fn delete_shot_undoable(&self, id: &str) -> Result<String> {
        let s = self.shot(id).await?;
        self.delete_shot(id, false, None).await?;
        Ok(self.0.store.trash_note("shot", "Shot", Some(&s.id), &s.id).await?)
    }

    /// Back to the suggested resting windows, keeping the old ones for undo.
    pub async fn reset_rest_windows(&self) -> Result<String> {
        let old = self.rest_windows().await?;
        self.set_rest_windows(&pull_domain::roast::Windows::default()).await?;
        let json = old.to_json().to_string();
        Ok(self.0.store.trash_note("rest_windows", "Resting windows", None, &json).await?)
    }

    /// Undo a delete; returns what it was.
    pub async fn undo(&self, id: &str) -> Result<pull_store::Trashed> {
        let t = self.0.store.trashed(id).await?;
        match t.kind.as_str() {
            "shot" => {
                self.delete_shot(&t.payload, true, None).await?;
                self.0.store.forget_trash(&t.id).await?;
            }
            "rest_windows" => {
                let w = pull_domain::roast::Windows::parse(&t.payload);
                self.set_rest_windows(&w).await?;
                self.0.store.forget_trash(&t.id).await?;
            }
            _ => {
                self.0.store.restore_rows(&t).await?;
                match t.entity.as_deref() {
                    Some("bean") => self.emit(Event::BeanChanged(t.entity_id.clone().unwrap_or_default())),
                    _ => self.emit(Event::BeanChanged(String::new())),
                }
            }
        }
        Ok(t)
    }

    /// Drop expired undo entries and the image files only they held.
    pub async fn purge_trash(&self) -> Result<()> {
        for sha in self.0.store.purge_trash().await? {
            self.remove_file_if_unused(&sha).await;
        }
        Ok(())
    }

    // --- Images ----------------------------------------------------------

    pub async fn images(&self, bean: &str) -> Result<Vec<Image>> {
        Ok(self.0.store.images(bean).await?)
    }

    pub async fn image(&self, id: &str) -> Result<Image> {
        Ok(self.0.store.image(id).await?)
    }

    /// Store an upload as a photo or as the hub cutout.
    pub async fn add_image(&self, bean: &str, data: Vec<u8>, cutout: bool) -> Result<Image> {
        Ok(self.add_image_noted(bean, data, cutout).await?.0)
    }

    /// As [`Pull::add_image`]; the flag says the cutout's bag is small
    /// (under `pull_media::CUTOUT_MIN` px), so it was kept uncropped and a
    /// bigger image would look sharper.
    pub async fn add_image_noted(&self, bean: &str, data: Vec<u8>, cutout: bool) -> Result<(Image, bool)> {
        let files = self.0.files.clone();
        let checked = tokio::task::spawn_blocking(move || files.store(&data, cutout)).await.map_err(|e| Error::Internal(e.to_string()))??;
        let (img, old) = self
            .0
            .store
            .add_image(
                bean,
                cutout,
                NewImage {
                    sha256: &checked.sha256,
                    mime: checked.mime,
                    width: checked.width,
                    height: checked.height,
                    bytes: 0,
                    transparent: checked.transparent,
                },
            )
            .await?;
        if let Some(sha) = old {
            self.remove_file_if_unused(&sha).await;
        }
        // Pre-build what the hub and the lists ask for first.
        let files = self.0.files.clone();
        let sha = checked.sha256.clone();
        tokio::task::spawn_blocking(move || {
            if cutout {
                let _ = files.variant(&sha, Variant::Hub, true);
            }
            let _ = files.variant(&sha, Variant::Thumb, cutout);
        });
        self.emit(Event::BeanChanged(bean.to_owned()));
        Ok((img, checked.small))
    }

    /// Download an image (http(s), public addresses only, 10 MB) and store it.
    pub async fn add_image_from_url(&self, bean: &str, url: &str, cutout: bool) -> Result<(Image, bool)> {
        if !self.0.store.bean_exists(bean).await? {
            return Err(Error::NotFound);
        }
        let (data, _) = fetch::get(url, pull_media::MAX_BYTES).await?;
        self.add_image_noted(bean, data, cutout).await
    }

    pub async fn delete_image(&self, id: &str) -> Result<()> {
        let img = self.0.store.delete_image(id).await?;
        self.remove_file_if_unused(&img.sha256).await;
        self.emit(Event::BeanChanged(img.bean_id));
        Ok(())
    }

    pub async fn make_cover(&self, id: &str) -> Result<()> {
        let img = self.0.store.image(id).await?;
        self.0.store.make_cover(id).await?;
        self.emit(Event::BeanChanged(img.bean_id));
        Ok(())
    }

    async fn remove_file_if_unused(&self, sha: &str) {
        if let (Ok(false), Ok(false)) = (self.0.store.sha_in_use(sha).await, self.0.store.trash_holds_file(sha).await) {
            self.0.files.remove(sha);
        }
    }

    /// Bytes of an image variant (or the original) with its content type.
    pub async fn image_bytes(&self, img: &Image, variant: Option<Variant>) -> Result<(Vec<u8>, String)> {
        let files = self.0.files.clone();
        let sha = img.sha256.clone();
        let mime = img.mime.clone();
        let alpha = img.role == "cutout";
        tokio::task::spawn_blocking(move || match variant {
            Some(v) => files.variant(&sha, v, alpha).map(|(b, m)| (b, m.to_owned())),
            None => files.original(&sha).map(|b| (b, mime)),
        })
        .await
        .map_err(|e| Error::Internal(e.to_string()))?
        .map_err(Error::from)
    }

    // --- Shots -----------------------------------------------------------

    pub async fn shots(&self, q: &ShotQuery) -> Result<Vec<Brew>> {
        Ok(self.0.store.shots(q).await?)
    }

    pub async fn search_comparison_shots(&self, exclude_id: &str, term: &str, day: Option<std::ops::Range<i64>>) -> Result<Vec<Brew>> {
        Ok(self.0.store.search_comparison_shots(exclude_id, term, day).await?)
    }

    /// An espresso shot. A filter brew is not a shot (`NotFound`): every
    /// shot endpoint and page stays espresso-only, as today's app expects.
    pub async fn shot(&self, id: &str) -> Result<Brew> {
        let b = self.0.store.brew(id).await?;
        if !b.is_shot() {
            return Err(Error::NotFound);
        }
        Ok(b)
    }

    /// Any brew, shot or filter.
    pub async fn brew(&self, id: &str) -> Result<Brew> {
        Ok(self.0.store.brew(id).await?)
    }

    /// A shot typed in by hand (no hub, no phone): when, how long, how much.
    pub async fn add_shot_by_hand(&self, s: HandShot) -> Result<Brew> {
        let (_, shot) = self.save_hand_shot(s, pull_domain::new_id(), None).await?;
        Ok(shot)
    }

    /// The app retries a manual entry with the same ID and paired device.
    pub async fn add_app_shot_by_hand(&self, s: HandShot, id: String, device: String) -> Result<(bool, Brew)> {
        if !pull_domain::is_id(&id) {
            return Err(Error::Invalid("id must be 15 characters [a-z0-9].".into()));
        }
        if s.note.chars().count() > 2000 || s.grind.as_ref().is_some_and(|g| g.chars().count() > 40) {
            return Err(Error::Invalid("Use up to 2000 characters for the note and 40 for the grind.".into()));
        }
        match self.shot(&id).await {
            Ok(shot) if shot.source.is_none() && shot.device_id.as_deref() == Some(device.as_str()) => {
                return Ok((false, shot));
            }
            Ok(_) => return Err(Error::Conflict("Shot id already in use.".into())),
            Err(Error::NotFound) => {}
            Err(e) => return Err(e),
        }
        if let Some(bean) = &s.bean_id {
            self.bean(bean).await?;
        }
        self.save_hand_shot(s, id, Some(device)).await
    }

    async fn save_hand_shot(&self, s: HandShot, id: String, device: Option<String>) -> Result<(bool, Brew)> {
        if s.duration_ds <= 0 || s.duration_ds > 6000 {
            return Err(Error::Invalid("The time is between 0.1 and 600 seconds.".into()));
        }
        if s.yield_dg.is_some_and(|y| !(1..=10000).contains(&y)) || s.dose_dg.is_some_and(|d| !(1..=1000).contains(&d)) {
            return Err(Error::Invalid("That weight doesn't look right.".into()));
        }
        if let Some(r) = s.rating {
            pull_domain::Rating::new(r).map_err(|e| Error::Invalid(e.0))?;
        }
        if s.started_at > now() + 300 {
            return Err(Error::Invalid("That's in the future.".into()));
        }
        let new = pull_store::NewBrew {
            id: id.clone(),
            device_id: device,
            started_at: Some(s.started_at),
            duration_ds: s.duration_ds,
            yield_dg: s.yield_dg,
            target_g: None,
            bean_id: s.bean_id,
            source: None,
            ended: pull_domain::Ended::Manual,
            rating: s.rating,
            grind: s.grind.filter(|g| !g.trim().is_empty()),
            dose_dg: s.dose_dg,
            note: Some(s.note).filter(|n| !n.trim().is_empty()),
            pre_brew: None,
            boiler: s.boiler,
            machine_id: s.machine_id,
        };
        let created = matches!(self.0.store.create_brew(&new).await?, pull_store::Created::New { .. });
        if created {
            self.emit(Event::ShotCreated(id.clone()));
            self.expire_picks().await;
        }
        let shot = self.shot(&id).await?;
        if shot.source.is_some() {
            return Err(Error::Conflict("Shot id already used for a recorded shot.".into()));
        }
        Ok((created, shot))
    }

    pub async fn edit_shot(&self, id: &str, e: &BrewEdit, device: Option<&str>) -> Result<Brew> {
        self.shot(id).await?;
        let b = self.0.store.edit_brew(id, e, device).await?;
        self.emit(Event::ShotChanged(id.to_owned()));
        self.expire_picks().await;
        Ok(b)
    }

    pub async fn delete_shot(&self, id: &str, undo: bool, device: Option<&str>) -> Result<()> {
        self.shot(id).await?;
        self.0.store.delete_brew(id, undo, device).await?;
        self.emit(Event::ShotChanged(id.to_owned()));
        // An undone delete brings a shot back.
        self.expire_picks().await;
        Ok(())
    }

    /// Delete a hub's shots between two times for good (bench soak runs):
    /// curves go with them, its logs stay. Returns how many.
    pub async fn delete_hub_shots(&self, hub_id: &str, from: i64, to: i64) -> Result<u64> {
        if to < from {
            return Err(Error::Invalid("The end is before the start.".into()));
        }
        self.0.store.hub(hub_id).await?;
        let ids = self.0.store.device_shot_ids(hub_id, from, to).await?;
        let n = self.0.store.purge_brews(&ids).await?;
        for id in ids {
            self.emit(Event::ShotChanged(id));
        }
        tracing::info!(hub = hub_id, from, to, deleted = n, "shots deleted by range");
        Ok(n)
    }

    pub async fn match_shots(&self, duration_ds: i64, started_at: Option<i64>, ended_after: Option<i64>, window_s: i64) -> Result<Vec<Brew>> {
        Ok(self.0.store.match_shots(duration_ds, started_at, ended_after, window_s).await?)
    }

    // --- Filter brews ------------------------------------------------------

    /// Brews of a mode (all, shots, filter), newest first.
    pub async fn brews(&self, q: &pull_store::BrewQuery) -> Result<Vec<Brew>> {
        Ok(self.0.store.brews(q).await?)
    }

    /// A filter brew. A shot is not a filter brew (`NotFound`).
    pub async fn filter_brew(&self, id: &str) -> Result<Brew> {
        let b = self.0.store.brew(id).await?;
        if b.is_shot() {
            return Err(Error::NotFound);
        }
        Ok(b)
    }

    pub async fn brew_defaults(&self, bean: Option<&str>, brewer: Option<&str>) -> Result<pull_store::BrewDefaults> {
        Ok(self.0.store.brew_defaults(bean, brewer, "").await?)
    }

    /// Save a filter brew (app upload or typed in). `(created, brew)`.
    pub async fn add_filter_brew(&self, b: &pull_store::NewFilterBrew) -> Result<(pull_store::Created, Brew)> {
        let created = self.0.store.create_filter_brew(b).await?;
        if matches!(created, pull_store::Created::New { .. }) {
            self.emit(Event::BrewChanged(b.id.clone()));
        }
        Ok((created, self.filter_brew(&b.id).await?))
    }

    pub async fn edit_filter_brew(&self, id: &str, e: &BrewEdit, device: Option<&str>) -> Result<Brew> {
        self.filter_brew(id).await?;
        let b = self.0.store.edit_brew(id, e, device).await?;
        self.emit(Event::BrewChanged(id.to_owned()));
        Ok(b)
    }

    pub async fn delete_filter_brew(&self, id: &str, undo: bool, device: Option<&str>) -> Result<()> {
        self.filter_brew(id).await?;
        self.0.store.delete_brew(id, undo, device).await?;
        self.emit(Event::BrewChanged(id.to_owned()));
        Ok(())
    }

    /// Delete a filter brew from the web, keeping an undo entry.
    pub async fn delete_filter_brew_undoable(&self, id: &str) -> Result<String> {
        let b = self.filter_brew(id).await?;
        self.delete_filter_brew(id, false, None).await?;
        Ok(self.0.store.trash_note("shot", "Brew", Some(&b.id), &b.id).await?)
    }

    /// The drawing of a brewer, machine or prep tool, by its key; empty:
    /// automatic, the one the name says.
    pub async fn set_picture(&self, kind: pull_domain::pictures::Kind, id: &str, key: &str, device: Option<&str>) -> Result<()> {
        let picture = pull_domain::pictures::check(kind, key).map_err(|e| Error::Invalid(e.0))?;
        self.0.store.set_picture(kind, id, picture, device).await?;
        self.emit(match kind {
            pull_domain::pictures::Kind::Machine => Event::MachineChanged(id.to_owned()),
            _ => Event::GearChanged,
        });
        Ok(())
    }

    pub async fn brewers(&self) -> Result<Vec<pull_store::Brewer>> {
        Ok(self.0.store.brewers().await?)
    }

    pub async fn brewer(&self, id: &str) -> Result<pull_store::Brewer> {
        Ok(self.0.store.brewer(id).await?)
    }

    pub async fn add_brewer(&self, name: &str, method: &str, note: &str, device: Option<&str>) -> Result<pull_store::Brewer> {
        let w = self.0.store.add_brewer(name, method, note, device).await?;
        self.emit(Event::GearChanged);
        Ok(w)
    }

    pub async fn edit_brewer(&self, id: &str, name: &str, method: &str, note: &str, device: Option<&str>) -> Result<pull_store::Brewer> {
        let w = self.0.store.edit_brewer(id, name, method, note, device).await?;
        self.emit(Event::GearChanged);
        Ok(w)
    }

    pub async fn archive_brewer(&self, id: &str, archived: bool, device: Option<&str>) -> Result<()> {
        self.0.store.archive_brewer(id, archived, device).await?;
        self.emit(Event::GearChanged);
        Ok(())
    }

    pub async fn delete_brewer(&self, id: &str, device: Option<&str>) -> Result<String> {
        let t = self.0.store.delete_brewer(id, device).await?;
        self.emit(Event::GearChanged);
        Ok(t)
    }

    pub async fn kettles(&self) -> Result<Vec<pull_store::Kettle>> {
        Ok(self.0.store.kettles().await?)
    }

    pub async fn kettle(&self, id: &str) -> Result<pull_store::Kettle> {
        Ok(self.0.store.kettle(id).await?)
    }

    pub async fn add_kettle(&self, k: &pull_store::KettleInput, device: Option<&str>) -> Result<pull_store::Kettle> {
        let k = self.0.store.add_kettle(k, device).await?;
        self.emit(Event::GearChanged);
        Ok(k)
    }

    pub async fn edit_kettle(&self, id: &str, k: &pull_store::KettleInput, device: Option<&str>) -> Result<pull_store::Kettle> {
        let k = self.0.store.edit_kettle(id, k, device).await?;
        self.emit(Event::GearChanged);
        Ok(k)
    }

    pub async fn archive_kettle(&self, id: &str, archived: bool, device: Option<&str>) -> Result<()> {
        self.0.store.archive_kettle(id, archived, device).await?;
        self.emit(Event::GearChanged);
        Ok(())
    }

    pub async fn set_default_kettle(&self, id: &str, default: bool, device: Option<&str>) -> Result<()> {
        self.0.store.set_default_kettle(id, default, device).await?;
        self.emit(Event::GearChanged);
        Ok(())
    }

    pub async fn delete_kettle(&self, id: &str, device: Option<&str>) -> Result<String> {
        let t = self.0.store.delete_kettle(id, device).await?;
        self.emit(Event::GearChanged);
        Ok(t)
    }

    pub async fn kettle_for_new(&self) -> Result<Option<String>> {
        Ok(self.0.store.kettle_for_new("").await?)
    }

    /// Put every filter brew without a kettle on this one.
    pub async fn backfill_kettle(&self, id: &str) -> Result<u64> {
        let n = self.0.store.backfill_kettle(id).await?;
        self.emit(Event::GearChanged);
        Ok(n)
    }

    pub async fn recipes(&self) -> Result<Vec<pull_store::Recipe>> {
        Ok(self.0.store.recipes().await?)
    }

    pub async fn recipe(&self, id: &str) -> Result<pull_store::Recipe> {
        Ok(self.0.store.recipe(id).await?)
    }

    pub async fn add_recipe(&self, r: &pull_store::RecipeInput, device: Option<&str>) -> Result<pull_store::Recipe> {
        let x = self.0.store.add_recipe(r, device).await?;
        self.emit(Event::GearChanged);
        Ok(x)
    }

    pub async fn edit_recipe(&self, id: &str, r: &pull_store::RecipeInput, device: Option<&str>) -> Result<pull_store::Recipe> {
        let x = self.0.store.edit_recipe(id, r, device).await?;
        self.emit(Event::GearChanged);
        Ok(x)
    }

    pub async fn archive_recipe(&self, id: &str, archived: bool, device: Option<&str>) -> Result<()> {
        self.0.store.archive_recipe(id, archived, device).await?;
        self.emit(Event::GearChanged);
        Ok(())
    }

    pub async fn delete_recipe(&self, id: &str, device: Option<&str>) -> Result<String> {
        let t = self.0.store.delete_recipe(id, device).await?;
        self.emit(Event::GearChanged);
        Ok(t)
    }

    pub async fn rest_windows(&self) -> Result<pull_domain::roast::Windows> {
        Ok(self.0.store.rest_windows().await?)
    }

    /// Each roast level's resting window; the hub state and the beans carry
    /// the new windows, so they hear of it.
    pub async fn set_rest_windows(&self, w: &pull_domain::roast::Windows) -> Result<()> {
        self.0.store.set_rest_windows(w).await?;
        self.emit(Event::BeanChanged(String::new()));
        Ok(())
    }

    /// The web's time zone (Settings), as an IANA name.
    pub async fn time_zone(&self) -> String {
        match self.0.store.setting("time_zone").await.ok().flatten() {
            Some(z) if pull_domain::zone::rule(&z).is_some() => z,
            _ => "Europe/Vienna".into(),
        }
    }

    pub async fn set_time_zone(&self, zone: &str) -> Result<()> {
        if pull_domain::zone::rule(zone).is_none() {
            return Err(Error::Invalid("Unknown time zone.".into()));
        }
        Ok(self.0.store.set_setting("time_zone", zone).await?)
    }

    /// Local time for grouping shots by day and showing times.
    pub async fn local_tz(&self) -> pull_domain::tz::Tz {
        let zone = self.time_zone().await;
        pull_domain::zone::rule(&zone).and_then(pull_domain::tz::Tz::parse).unwrap_or(pull_domain::tz::Tz::fixed(0))
    }

    /// Set a hub's time zone by IANA name (the POSIX rule follows).
    pub async fn set_hub_zone(&self, hub: &str, zone: &str) -> Result<()> {
        self.0.store.set_hub_zone(hub, zone).await?;
        self.emit(Event::PickChanged(hub.to_owned()));
        Ok(())
    }

    /// A pairing code for a phone ("4K7Q-9MXD"), valid five minutes, once.
    pub async fn new_pairing_code(&self) -> Result<(String, i64)> {
        const A: &[u8] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
        let raw: String = {
            let mut rng = rand::rng();
            (0..8).map(|_| A[rand::Rng::random_range(&mut rng, 0..A.len())] as char).collect()
        };
        let code = format!("{}-{}", &raw[..4], &raw[4..]);
        let expires = now() + 300;
        self.0.store.add_pairing_code(&code, expires).await?;
        Ok((code, expires))
    }

    pub async fn pairing_code_used(&self, code: &str) -> Result<bool> {
        Ok(self.0.store.pairing_code_used(&normalize_code(code)).await?)
    }

    /// Pair a phone with a code from the web: a new phone device and its token.
    /// Use a pairing code. After 20 wrong codes in 15 minutes every try is
    /// refused until the window clears, as with passwords.
    pub async fn pair(&self, code: &str, name: &str, app_version: Option<&str>) -> Result<(Device, String)> {
        let t = now();
        let recent = self.0.failed_pairs.lock().map(|mut v| {
            v.retain(|at| t - at < 900);
            v.len()
        });
        if recent.unwrap_or(0) >= 20 {
            tracing::warn!("pairing: too many wrong codes, refusing for now");
            return Err(Error::Conflict("Too many wrong codes. Wait a few minutes.".into()));
        }
        if !self.0.store.use_pairing_code(&normalize_code(code)).await? {
            if let Ok(mut v) = self.0.failed_pairs.lock() {
                v.push(t);
            }
            return Err(Error::Unauthorized);
        }
        let name = Some(name.trim()).filter(|n| !n.is_empty()).unwrap_or("Phone");
        let (d, token) = self.0.store.create_device(DeviceKind::Phone, name).await?;
        self.0.store.touch_device(&d.id, app_version).await?;
        Ok((d, token))
    }

    pub async fn changes_since(&self, since: i64, limit: i64) -> Result<(Vec<pull_store::Change>, i64)> {
        let list = self.0.store.changes_since(since, limit).await?;
        let last = self.0.store.last_change_seq().await?;
        Ok((list, last))
    }

    pub async fn rename_device(&self, id: &str, name: &str) -> Result<()> {
        Ok(self.0.store.rename_device(id, name).await?)
    }

    pub async fn rotate_token(&self, id: &str) -> Result<String> {
        Ok(self.0.store.rotate_token(id).await?)
    }
}

/// What [`pull_domain::lineup`] needs of a bag, `today` as days since 1970.
/// [`lineup_bag`] with filter brews counted as use.
pub fn used_bag(b: &Bean, today: i64) -> pull_domain::lineup::Bag<'_> {
    pull_domain::lineup::Bag { shots: b.shots + b.brews, last_pulled_at: b.last_pulled_at.max(b.last_brewed_at), ..lineup_bag(b, today) }
}

pub fn lineup_bag(b: &Bean, today: i64) -> pull_domain::lineup::Bag<'_> {
    pull_domain::lineup::Bag {
        archived_at: b.row.archived_at,
        shots: b.shots,
        last_pulled_at: b.last_pulled_at,
        rest: b.rest_at(today),
        roast_date: b.row.roast_date.as_deref(),
        created_at: b.row.created_at,
        name: &b.row.name,
    }
}
