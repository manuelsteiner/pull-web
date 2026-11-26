//! PULL's use cases. The hub API, the phone/web API, the web pages and (later)
//! MCP all call this; none of them talks to the store directly.
#![forbid(unsafe_code)]

mod auth;
mod hub;

use std::{path::Path, sync::Arc};

use pull_media::{Files, MediaError, Variant};
use pull_store::{Bean, BeanInput, Brew, BrewEdit, Image, NewImage, ShotQuery, Store};
use tokio::sync::broadcast;

pub use auth::hash_password;
pub use hub::{HubShot, HubState, ShotOutcome};
pub use pull_store::{Device, DeviceKind, Hub, Roaster, now};

/// What changed, published after the write committed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    BeanChanged(String),
    ShotCreated(String),
    ShotChanged(String),
    PickChanged(String),
    PickSeen(String),
    HubOnline(String, bool),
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
}

/// The application: cheap to clone, shared by every front door.
#[derive(Clone)]
pub struct Pull(Arc<Inner>);

impl Pull {
    pub fn new(store: Store, files: Files) -> Pull {
        let (events, _) = broadcast::channel(256);
        Pull(Arc::new(Inner { store, files, events, online: Default::default() }))
    }

    pub async fn open(data_dir: &Path) -> Result<Pull> {
        std::fs::create_dir_all(data_dir).map_err(|e| Error::Internal(e.to_string()))?;
        let store = Store::open(&data_dir.join("pull.db")).await?;
        Ok(Pull::new(store, Files::new(data_dir.join("files"))))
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
        Ok(self.0.store.revoke_device(id).await?)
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
            let Ok(mut m) = self.0.online.lock() else { return };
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
        if let Some(b) = bean
            && !self.0.store.bean_exists(b).await?
        {
            return Err(Error::NotFound);
        }
        let applied = self.0.store.set_pick(hub, bean, now(), by).await?;
        if applied {
            self.emit(Event::PickChanged(hub.to_owned()));
        }
        Ok(applied)
    }

    // --- Beans -----------------------------------------------------------

    pub async fn beans(&self, archived: Option<bool>) -> Result<Vec<Bean>> {
        Ok(self.0.store.beans(archived).await?)
    }

    pub async fn bean(&self, id: &str) -> Result<Bean> {
        Ok(self.0.store.bean(id).await?)
    }

    pub async fn roasters(&self) -> Result<Vec<Roaster>> {
        Ok(self.0.store.roasters().await?)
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

    pub async fn delete_bean(&self, id: &str, device: Option<&str>) -> Result<()> {
        let shas = self.0.store.delete_bean(id, device).await?;
        for sha in shas {
            self.remove_file_if_unused(&sha).await;
        }
        self.emit(Event::BeanChanged(id.to_owned()));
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
        Ok(img)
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
        if let Ok(false) = self.0.store.sha_in_use(sha).await {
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

    pub async fn shot(&self, id: &str) -> Result<Brew> {
        Ok(self.0.store.brew(id).await?)
    }

    pub async fn edit_shot(&self, id: &str, e: &BrewEdit, device: Option<&str>) -> Result<Brew> {
        let b = self.0.store.edit_brew(id, e, device).await?;
        self.emit(Event::ShotChanged(id.to_owned()));
        Ok(b)
    }

    pub async fn delete_shot(&self, id: &str, undo: bool, device: Option<&str>) -> Result<()> {
        self.0.store.delete_brew(id, undo, device).await?;
        self.emit(Event::ShotChanged(id.to_owned()));
        Ok(())
    }

    pub async fn match_shots(&self, duration_ds: i64, started_at: Option<i64>, ended_after: Option<i64>, window_s: i64) -> Result<Vec<Brew>> {
        Ok(self.0.store.match_shots(duration_ds, started_at, ended_after, window_s).await?)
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

    pub async fn rename_device(&self, id: &str, name: &str) -> Result<()> {
        Ok(self.0.store.rename_device(id, name).await?)
    }

    pub async fn rotate_token(&self, id: &str) -> Result<String> {
        Ok(self.0.store.rotate_token(id).await?)
    }
}
