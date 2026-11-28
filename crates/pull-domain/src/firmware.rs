//! Signed firmware releases for the hub and the ShotStopper, as
//! `tools/ota-release.sh` makes them (pull-hub `docs/updates.md`,
//! AcaiaArduinoBLE `FORK.md`, "Updates over Wi-Fi").
//!
//! The server only stores and serves them; the devices check the signature
//! with the public key compiled into their firmware. The server checks the
//! same signature on upload, so a wrong file is refused here and not by a
//! device hours later.

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::Invalid;

/// The stable folders: what a device gets with a bare update host.
pub const STABLE: [&str; 2] = ["hub", "shotstopper"];

/// Names the hub API already uses under `/hub/` (a channel named so could
/// never be reached).
const RESERVED: [&str; 5] = ["beans", "events", "pick", "shots", "state"];

/// The firmware images are app images of a few MB (hub ≈ 3 MB, ShotStopper
/// ≈ 1.2 MB); the OTA slots are smaller than this.
pub const MAX_IMAGE: usize = 8 * 1024 * 1024;

/// A folder a device can fetch from: `hub`, `shotstopper`, or a named hub
/// channel `hub/<name>` (one level; the hub's update setting is then
/// `<host>/hub/<name>`).
pub fn is_channel(c: &str) -> bool {
    STABLE.contains(&c) || c.strip_prefix("hub/").is_some_and(|n| check_channel_name(n).is_ok())
}

/// A channel name: 1 to 24 of `a-z 0-9 -`, starting with a letter or digit.
/// No dot, so it never collides with `manifest.json` or an image's name.
pub fn check_channel_name(name: &str) -> Result<(), Invalid> {
    let ok = !name.is_empty()
        && name.len() <= 24
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !name.starts_with('-');
    if !ok {
        return Err(Invalid::new("A channel name is 1 to 24 lowercase letters, digits or dashes, like dev or beta."));
    }
    if RESERVED.contains(&name) {
        return Err(Invalid::new(format!("\"{name}\" is taken by the hub's own API; pick another name.")));
    }
    Ok(())
}

/// The highest build: 999.999.999 computed.
pub const MAX_BUILD: i64 = 999_999_999;

/// The version a computed build stands for (pull-hub fe1b5cb: build =
/// (major·1000 + minor)·1000 + patch, so 0.1.36 → 1036, 3.3.2 → 3003002).
/// The old hand-counted builds (below 1000) don't encode one.
pub fn version_from_build(build: i64) -> Option<String> {
    (build >= 1000).then(|| format!("{}.{}.{}", build / 1_000_000, (build / 1000) % 1000, build % 1000))
}

/// `hub/dev` → `hub`.
pub fn product_of(channel: &str) -> &str {
    channel.split('/').next().unwrap_or(channel)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub product: String,
    pub version: String,
    pub build: i64,
    pub file: String,
    pub size: i64,
    pub sha256: String,
    /// Hex of the DER ECDSA signature.
    pub sig: String,
    pub notes: Option<String>,
}

impl Manifest {
    /// What the signature covers, with the values exactly as in the manifest.
    pub fn signed_message(&self) -> String {
        format!("{}|{}|{}|{}|{}|{}", self.product, self.build, self.version, self.file, self.size, self.sha256)
    }

    pub fn sig_bytes(&self) -> Vec<u8> {
        hex::decode(&self.sig).unwrap_or_default()
    }
}

fn str_field<'a>(m: &'a serde_json::Map<String, Value>, k: &str) -> Result<&'a str, Invalid> {
    m.get(k).and_then(Value::as_str).ok_or_else(|| Invalid::new(format!("The manifest has no \"{k}\".")))
}

fn int_field(m: &serde_json::Map<String, Value>, k: &str) -> Result<i64, Invalid> {
    m.get(k).and_then(Value::as_i64).ok_or_else(|| Invalid::new(format!("The manifest's \"{k}\" is not a whole number.")))
}

/// Read a `manifest.json`. Unknown fields are allowed (the devices ignore
/// them too).
pub fn parse_manifest(bytes: &[u8]) -> Result<Manifest, Invalid> {
    let v: Value = serde_json::from_slice(bytes).map_err(|_| Invalid::new("manifest.json is not valid JSON."))?;
    let m = v.as_object().ok_or_else(|| Invalid::new("manifest.json is not a JSON object."))?;
    let product = str_field(m, "product")?.to_owned();
    if !matches!(product.as_str(), "hub" | "shotstopper") {
        return Err(Invalid::new(format!("Unknown product \"{product}\"; expected hub or shotstopper.")));
    }
    let version = str_field(m, "version")?.to_owned();
    if version.is_empty() || version.len() > 40 || version.chars().any(|c| c.is_control()) {
        return Err(Invalid::new("The manifest's version must be 1 to 40 characters."));
    }
    let build = int_field(m, "build")?;
    // Computed from the version: (major·1000 + minor)·1000 + patch.
    if !(1..=MAX_BUILD).contains(&build) {
        return Err(Invalid::new("The manifest's build must be from 1 to 999999999."));
    }
    let file = str_field(m, "file")?.to_owned();
    if file.is_empty() || file.len() > 80 || !file.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')) || file.starts_with('.') || file == "manifest.json" {
        return Err(Invalid::new("The manifest's file must be a plain file name (letters, digits, . _ -)."));
    }
    let size = int_field(m, "size")?;
    let sha256 = str_field(m, "sha256")?.to_owned();
    if sha256.len() != 64 || !sha256.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')) {
        return Err(Invalid::new("The manifest's sha256 must be 64 lowercase hex digits."));
    }
    let sig = str_field(m, "sig")?.to_owned();
    if sig.is_empty() || sig.len() > 300 || hex::decode(&sig).is_err() {
        return Err(Invalid::new("The manifest's sig is not hex."));
    }
    let notes = m.get("notes").and_then(Value::as_str).map(str::to_owned).filter(|n| !n.is_empty());
    Ok(Manifest { product, version, build, file, size, sha256, sig, notes })
}

/// The image must be the one the manifest describes.
pub fn check_image(m: &Manifest, image: &[u8]) -> Result<(), Invalid> {
    if image.len() > MAX_IMAGE {
        return Err(Invalid::new(format!("{} is larger than 8 MB.", m.file)));
    }
    if image.len() as i64 != m.size {
        return Err(Invalid::new(format!("The image has {} bytes; the manifest says {}. Was it the image from the same release?", image.len(), m.size)));
    }
    if hex::encode(Sha256::digest(image)) != m.sha256 {
        return Err(Invalid::new("The image's SHA-256 doesn't match the manifest. Was it the image from the same release?"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn manifest(image: &[u8]) -> Value {
        json!({"product": "hub", "version": "0.1.26-dev.2", "build": 28, "file": "hub-0.1.26-dev.2.bin",
               "size": image.len(), "sha256": hex::encode(Sha256::digest(image)), "sig": "3045022100aa"})
    }

    #[test]
    fn reads_a_manifest_and_checks_the_image() {
        let img = b"an app image";
        let m = parse_manifest(manifest(img).to_string().as_bytes()).unwrap();
        assert_eq!((m.build, m.file.as_str()), (28, "hub-0.1.26-dev.2.bin"));
        let sha = m.sha256.clone();
        assert_eq!(m.signed_message(), format!("hub|28|0.1.26-dev.2|hub-0.1.26-dev.2.bin|12|{sha}"));
        assert!(check_image(&m, img).is_ok());
        assert!(check_image(&m, b"another image").is_err());
        assert!(check_image(&m, b"an app imagE").is_err());
    }

    #[test]
    fn refuses_bad_manifests() {
        let img = b"x";
        for (k, v) in [("product", json!("toaster")), ("build", json!(0)), ("build", json!("28")), ("file", json!("../hub.bin")), ("file", json!("manifest.json")), ("sha256", json!("ABC")), ("sig", json!("zz")), ("version", json!(""))] {
            let mut m = manifest(img);
            m[k] = v;
            assert!(parse_manifest(m.to_string().as_bytes()).is_err(), "{k}");
        }
        assert!(parse_manifest(b"[]").is_err());
        assert!(parse_manifest(b"not json").is_err());
    }

    #[test]
    fn versions_from_builds() {
        assert_eq!(version_from_build(1036).as_deref(), Some("0.1.36"));
        assert_eq!(version_from_build(3003002).as_deref(), Some("3.3.2"));
        assert_eq!(version_from_build(35), None);
        // The ShotStopper's 3.3.2 is a valid build now.
        let img = b"x";
        let mut m = manifest(img);
        m["build"] = serde_json::json!(3003002);
        assert_eq!(parse_manifest(m.to_string().as_bytes()).unwrap().build, 3003002);
        m["build"] = serde_json::json!(1_000_000_000);
        assert!(parse_manifest(m.to_string().as_bytes()).is_err());
    }

    #[test]
    fn channels() {
        assert_eq!(product_of("hub/dev"), "hub");
        assert_eq!(product_of("shotstopper"), "shotstopper");
        assert!(is_channel("hub/dev") && is_channel("hub/beta-2") && is_channel("hub"));
        for bad in ["shotstopper/dev", "../hub", "hub/", "hub/Dev", "hub/a/b", "hub/a.b", "hub/state", "hub/-x", "toaster"] {
            assert!(!is_channel(bad), "{bad}");
        }
    }
}
