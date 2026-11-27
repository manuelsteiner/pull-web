//! pull-web as the devices' update host: signed releases uploaded from the
//! web, served at `/<channel>/manifest.json` and `/<channel>/<file>`.
//!
//! The signing keys never come here. The server checks each upload against
//! the public key the device has compiled in, so a wrong file is refused on
//! upload; the device checks again before it installs anything.

use std::path::PathBuf;

use openssl::{hash::MessageDigest, pkey::PKey, sign::Verifier};
use pull_domain::firmware::{self, Manifest};
use pull_store::{Channel, Release};

use crate::{Error, Pull, Result};

const HUB_KEY: &[u8] = include_bytes!("../../../keys/hub-ota.pub.pem");
const SHOTSTOPPER_KEY: &[u8] = include_bytes!("../../../keys/shotstopper-ota.pub.pem");

/// Does the manifest carry a valid signature by this product's release key?
pub fn signature_ok(m: &Manifest) -> bool {
    let pem = match m.product.as_str() {
        "hub" => HUB_KEY,
        "shotstopper" => SHOTSTOPPER_KEY,
        _ => return false,
    };
    let Ok(key) = PKey::public_key_from_pem(pem) else { return false };
    let Ok(mut v) = Verifier::new(MessageDigest::sha256(), &key) else { return false };
    v.update(m.signed_message().as_bytes()).is_ok() && v.verify(&m.sig_bytes()).unwrap_or(false)
}

/// What the Firmware page shows.
#[derive(Debug, Clone)]
pub struct FirmwareOverview {
    pub releases: Vec<Release>,
    pub channels: Vec<Channel>,
}

impl FirmwareOverview {
    pub fn serving(&self, channel: &str) -> Option<(&Channel, &Release)> {
        let c = self.channels.iter().find(|c| c.channel == channel)?;
        let id = c.release_id.as_deref()?;
        Some((c, self.releases.iter().find(|r| r.id == id)?))
    }

    /// Folders serving this release.
    pub fn served_by(&self, release_id: &str) -> Vec<&str> {
        self.channels.iter().filter(|c| c.release_id.as_deref() == Some(release_id)).map(|c| c.channel.as_str()).collect()
    }

    /// The named hub channels (`hub/<name>`), by name.
    pub fn named(&self) -> Vec<&Channel> {
        self.channels.iter().filter(|c| c.channel.contains('/')).collect()
    }
}

fn product_name(p: &str) -> &'static str {
    if p == "hub" { "hub" } else { "ShotStopper" }
}

impl Pull {
    fn firmware_dir(&self) -> PathBuf {
        self.0.files.root().join("firmware")
    }

    pub async fn firmware(&self) -> Result<FirmwareOverview> {
        Ok(FirmwareOverview { releases: self.0.store.releases().await?, channels: self.0.store.channels().await? })
    }

    /// Store a release and serve it from `channel`. Uploading the same
    /// release again only serves it.
    pub async fn upload_firmware(&self, channel: &str, manifest: &[u8], image: Vec<u8>) -> Result<Release> {
        if !firmware::is_channel(channel) {
            return Err(Error::Invalid(format!("Unknown folder \"{channel}\".")));
        }
        self.channel_exists(channel).await?;
        let m = firmware::parse_manifest(manifest)?;
        let product = firmware::product_of(channel);
        if m.product != product {
            return Err(Error::Invalid(format!("This is a {} release; {channel}/ serves the {}.", product_name(&m.product), product_name(product))));
        }
        firmware::check_image(&m, &image)?;
        if !signature_ok(&m) {
            return Err(Error::Invalid(format!(
                "The signature doesn't match the {} release key, so no {} would install it. Sign it with tools/ota-release.sh and upload the manifest it wrote.",
                product_name(&m.product),
                product_name(&m.product)
            )));
        }
        let manifest_text = String::from_utf8(manifest.to_vec()).map_err(|_| Error::Invalid("manifest.json is not UTF-8.".into()))?;
        let release = match self.0.store.release_by_build(&m.product, m.build).await? {
            Some(r) if r.sha256 == m.sha256 && r.file == m.file && r.version == m.version => r,
            Some(r) => return Err(Error::Conflict(format!("Build {} was already uploaded as {} with another image. Raise the build.", m.build, r.version))),
            None => {
                if let Ok(r) = self.0.store.release_by_file(&m.product, &m.file).await {
                    return Err(Error::Conflict(format!("{} is already build {}. Each release needs its own file name.", m.file, r.build)));
                }
                self.check_newer(channel, m.build, None).await?;
                let path = self.firmware_dir().join(&m.sha256);
                tokio::task::spawn_blocking(move || -> std::io::Result<()> {
                    if !path.exists() {
                        std::fs::create_dir_all(path.parent().expect("has parent"))?;
                        let tmp = path.with_extension("tmp");
                        std::fs::write(&tmp, &image)?;
                        std::fs::rename(&tmp, &path)?;
                    }
                    Ok(())
                })
                .await
                .map_err(|e| Error::Internal(e.to_string()))?
                .map_err(|e| Error::Internal(e.to_string()))?;
                self.0.store.add_release(&m, &manifest_text).await?
            }
        };
        self.check_newer(channel, release.build, Some(&release.id)).await?;
        self.0.store.set_channel(channel, product, Some(&release.id)).await?;
        tracing::info!(channel, version = %release.version, build = release.build, "firmware: serving");
        Ok(release)
    }

    /// Stable folders always exist; a named one once it was created.
    async fn channel_exists(&self, channel: &str) -> Result<()> {
        if !firmware::is_channel(channel) {
            return Err(Error::Invalid(format!("Unknown folder \"{channel}\".")));
        }
        if !firmware::STABLE.contains(&channel) && self.0.store.channel(channel).await?.is_none() {
            return Err(Error::NotFound);
        }
        Ok(())
    }

    /// A new hub channel `hub/<name>`; point a board at `<host>/hub/<name>`.
    pub async fn create_channel(&self, name: &str) -> Result<String> {
        let name = name.trim().to_ascii_lowercase();
        firmware::check_channel_name(&name)?;
        let channel = format!("hub/{name}");
        self.0.store.create_channel(&channel, "hub").await?;
        Ok(channel)
    }

    /// Remove a named channel; boards pointed at it find no update.
    pub async fn delete_channel(&self, channel: &str) -> Result<()> {
        if firmware::STABLE.contains(&channel) {
            return Err(Error::Invalid("The stable folders stay; stop serving instead.".into()));
        }
        self.0.store.delete_channel(channel).await?;
        Ok(())
    }

    /// Devices only install a higher build than they run, so a folder only
    /// moves forward.
    async fn check_newer(&self, channel: &str, build: i64, same: Option<&str>) -> Result<()> {
        if let Some(id) = self.0.store.channel(channel).await?.and_then(|c| c.release_id) {
            if Some(id.as_str()) == same {
                return Ok(());
            }
            let cur = self.0.store.release(&id).await?;
            if cur.build >= build {
                return Err(Error::Invalid(format!(
                    "{channel}/ already serves build {} ({}). Devices only install a higher build, so publish build {} or later.",
                    cur.build,
                    cur.version,
                    cur.build + 1
                )));
            }
        }
        Ok(())
    }

    /// Serve an uploaded release from another folder (a dev build becomes
    /// the release). The signature covers the file name, not the folder.
    pub async fn serve_release(&self, channel: &str, release_id: &str) -> Result<Release> {
        self.channel_exists(channel).await?;
        let r = self.0.store.release(release_id).await?;
        if r.product != firmware::product_of(channel) {
            return Err(Error::Invalid(format!("This is a {} release.", product_name(&r.product))));
        }
        self.check_newer(channel, r.build, Some(&r.id)).await?;
        self.0.store.set_channel(channel, &r.product, Some(&r.id)).await?;
        tracing::info!(channel, version = %r.version, build = r.build, "firmware: serving");
        Ok(r)
    }

    /// Serve nothing from `channel`: devices find no update there.
    pub async fn stop_channel(&self, channel: &str) -> Result<()> {
        self.channel_exists(channel).await?;
        self.0.store.set_channel(channel, firmware::product_of(channel), None).await?;
        Ok(())
    }

    /// Remove a release no folder serves, and its image.
    pub async fn delete_release(&self, id: &str) -> Result<()> {
        let r = self.0.store.release(id).await?;
        if self.0.store.channels().await?.iter().any(|c| c.release_id.as_deref() == Some(id)) {
            return Err(Error::Conflict(format!("{} is still being served. Serve another build first.", r.version)));
        }
        self.0.store.delete_release(id).await?;
        if self.0.store.releases_with_sha(&r.sha256).await? == 0 {
            let _ = std::fs::remove_file(self.firmware_dir().join(&r.sha256));
        }
        Ok(())
    }

    /// The manifest a device fetches, exactly as uploaded.
    pub async fn firmware_manifest(&self, channel: &str) -> Result<String> {
        let id = self.0.store.channel(channel).await?.and_then(|c| c.release_id).ok_or(Error::NotFound)?;
        let r = self.0.store.release(&id).await?;
        let _ = self.0.store.channel_fetched(channel, false).await;
        Ok(r.manifest)
    }

    /// An image by its file name. Any uploaded release of the folder's
    /// product is served, so a device that read the manifest just before
    /// it changed still gets its file.
    pub async fn firmware_image(&self, channel: &str, file: &str) -> Result<Vec<u8>> {
        self.channel_exists(channel).await.map_err(|_| Error::NotFound)?;
        let r = self.0.store.release_by_file(firmware::product_of(channel), file).await?;
        let path = self.firmware_dir().join(&r.sha256);
        let bytes = tokio::fs::read(&path).await.map_err(|_| Error::NotFound)?;
        let _ = self.0.store.channel_fetched(channel, true).await;
        Ok(bytes)
    }
}
