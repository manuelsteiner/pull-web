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

    /// What "Clear older versions" on `channel` deletes: stored releases of
    /// its product older (by build) than the one it serves that no channel
    /// serves. Newer ones not served yet stay (they may be staged); nothing
    /// is cleared when the channel serves nothing. Oldest first.
    pub fn older_than_served(&self, channel: &str) -> Vec<&Release> {
        let Some((_, cur)) = self.serving(channel) else { return Vec::new() };
        let product = pull_domain::firmware::product_of(channel);
        let mut v: Vec<&Release> = self
            .releases
            .iter()
            .filter(|r| r.product == product && r.build < cur.build && self.served_by(&r.id).is_empty())
            .collect();
        v.sort_by_key(|r| r.build);
        v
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
        self.store_firmware(Some(channel), manifest, image).await
    }

    /// Store a signed release; with `channel` also serve it from there
    /// (only a higher build than the one served). The same release again
    /// is not stored twice.
    pub async fn store_firmware(&self, channel: Option<&str>, manifest: &[u8], image: Vec<u8>) -> Result<Release> {
        if let Some(ch) = channel {
            self.channel_exists(ch).await?;
        }
        let m = firmware::parse_manifest(manifest)?;
        let product = channel.map(firmware::product_of).unwrap_or(m.product.as_str()).to_owned();
        if m.product != product {
            let ch = channel.unwrap_or_default();
            return Err(Error::Invalid(format!("This is a {} release; {ch}/ serves the {}.", product_name(&m.product), product_name(&product))));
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
            Some(r) => return Err(Error::Conflict(format!("{} was already uploaded with another image (same build number). Publish it under a new version.", r.version))),
            None => {
                if let Ok(r) = self.0.store.release_by_file(&m.product, &m.file).await {
                    return Err(Error::Conflict(format!("{} is already {}. Each release needs its own file name.", m.file, r.version)));
                }
                if let Some(ch) = channel {
                    self.check_newer(ch, m.build, None).await?;
                }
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
        match channel {
            Some(ch) => {
                self.check_newer(ch, release.build, Some(&release.id)).await?;
                self.0.store.set_channel(ch, &product, Some(&release.id)).await?;
                tracing::info!(channel = ch, version = %release.version, build = release.build, "firmware: serving");
            }
            None => tracing::info!(version = %release.version, build = release.build, "firmware: stored"),
        }
        Ok(release)
    }

    /// Serve the uploaded `product` build from `channel`.
    pub async fn serve_build(&self, channel: &str, build: i64) -> Result<Release> {
        self.channel_exists(channel).await?;
        let r = self.0.store.release_by_build(firmware::product_of(channel), build).await?.ok_or(Error::NotFound)?;
        self.serve_release(channel, &r.id).await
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
                    "{channel}/ already serves {}. Devices only install a newer version, so publish a newer one.",
                    cur.version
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
            return Err(Error::Conflict(format!("{} is still being served. Point that channel at another version first.", r.version)));
        }
        self.0.store.delete_release(id).await?;
        if self.0.store.releases_with_sha(&r.sha256).await? == 0 {
            let _ = std::fs::remove_file(self.firmware_dir().join(&r.sha256));
        }
        Ok(())
    }

    /// Delete every release `older_than_served(channel)` lists (and the
    /// images no release uses any more). Returns what went and what stays.
    pub async fn clear_older(&self, channel: &str) -> Result<(Vec<Release>, Release)> {
        let fw = self.firmware().await?;
        let (_, kept) = fw.serving(channel).ok_or_else(|| Error::Conflict(format!("Nothing is served on /{channel}/, so nothing marks what to keep.")))?;
        let kept = kept.clone();
        let gone: Vec<Release> = fw.older_than_served(channel).into_iter().cloned().collect();
        for r in &gone {
            self.delete_release(&r.id).await?;
        }
        Ok((gone, kept))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(id: &str, product: &str, build: i64) -> Release {
        Release { id: id.into(), product: product.into(), version: format!("0.1.{}", build % 100), build, file: format!("{id}.bin"), size: 1, sha256: "0".repeat(64), manifest: String::new(), notes: None, uploaded_at: 0 }
    }

    fn ch(channel: &str, release: Option<&str>) -> Channel {
        Channel { channel: channel.into(), product: pull_domain::firmware::product_of(channel).into(), release_id: release.map(Into::into), set_at: None, manifest_fetched_at: None, image_fetched_at: None, created_at: 0 }
    }

    #[test]
    fn clearing_keeps_what_any_channel_serves_and_anything_newer() {
        let fw = FirmwareOverview {
            releases: vec![rel("a", "hub", 1050), rel("b", "hub", 1051), rel("c", "hub", 1052), rel("d", "hub", 1053), rel("e", "hub", 1054), rel("s1", "shotstopper", 1), rel("s2", "shotstopper", 2)],
            channels: vec![ch("hub", Some("d")), ch("hub/dev", Some("b")), ch("shotstopper", Some("s2")), ch("hub/empty", None)],
        };
        let ids = |ch: &str| fw.older_than_served(ch).iter().map(|r| r.id.clone()).collect::<Vec<_>>();
        // b is served on hub/dev, e is newer than what hub serves.
        assert_eq!(ids("hub"), ["a", "c"]);
        // Only older than its own: a; c and d are newer (d is served anyway).
        assert_eq!(ids("hub/dev"), ["a"]);
        // Products stay apart.
        assert_eq!(ids("shotstopper"), ["s1"]);
        // Nothing served: nothing to keep, nothing cleared.
        assert!(ids("hub/empty").is_empty());
        assert!(ids("hub/nope").is_empty());
    }
}
