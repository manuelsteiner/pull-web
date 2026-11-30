//! pull-web as the devices' update host.

use axum::{Router, body::Body, http::Request};
use http_body_util::BodyExt;
use pull_service::Pull;
use pull_store::Store;
use sha2::{Digest, Sha256};
use tower::ServiceExt;

/// A real signed manifest (hub 0.1.26-dev.2, build 28). Its image is not in
/// this repo; the full round trip below uses it from pull-hub when present.
const MANIFEST: &[u8] = include_bytes!("fixtures/hub-manifest-28.json");
const PULL_HUB_OTA: &str = "../../../pull-hub/firmware/target/ota/hub";

async fn setup() -> (Router, Pull) {
    let store = Store::memory().await.unwrap();
    let pull = Pull::new(store, pull_media::Files::new(std::env::temp_dir().join(format!("pull-fw-test-{}", pull_domain::new_id()))));
    (pull_http::router(pull.clone()), pull)
}

async fn get(app: &Router, path: &str) -> (u16, Option<String>, Vec<u8>) {
    let res = app.clone().oneshot(Request::get(path).body(Body::empty()).unwrap()).await.unwrap();
    let status = res.status().as_u16();
    let len = res.headers().get("content-length").map(|v| v.to_str().unwrap().to_owned());
    (status, len, res.into_body().collect().await.unwrap().to_bytes().to_vec())
}

#[test]
fn the_release_signature_checks_out() {
    let m = pull_domain::firmware::parse_manifest(MANIFEST).unwrap();
    assert!(pull_service::signature_ok(&m));
    let mut other = m.clone();
    other.build += 1;
    assert!(!pull_service::signature_ok(&other), "the signature covers the build");
    let mut other = m.clone();
    other.product = "shotstopper".into();
    assert!(!pull_service::signature_ok(&other), "the ShotStopper key can't vouch for a hub image");
}

#[test]
fn the_keys_are_the_devices_keys() {
    let ours = std::fs::read_to_string("../../keys/hub-ota.pub.pem").unwrap();
    if let Ok(theirs) = std::fs::read_to_string("../../../pull-hub/keys/hub-ota.pub.pem") {
        assert_eq!(ours.trim(), theirs.trim(), "keys/hub-ota.pub.pem differs from pull-hub's");
    }
    let ours = std::fs::read_to_string("../../keys/shotstopper-ota.pub.pem").unwrap();
    if let Ok(h) = std::fs::read_to_string("../../../AcaiaArduinoBLE/examples/shotStopper/ota.h") {
        let body: String = ours.lines().filter(|l| !l.starts_with("-----")).collect();
        let block = h.split("UPDATE_PUBKEY[]").nth(1).and_then(|b| b.split("END PUBLIC KEY").next()).unwrap_or_default();
        let theirs: String = block.lines().filter(|l| l.starts_with('"') && !l.contains("-----")).map(|l| l.trim_matches(|c| c == '"' || c == ';').trim_end_matches("\\n")).collect();
        assert_eq!(body, theirs, "keys/shotstopper-ota.pub.pem differs from ota.h");
    }
}

#[tokio::test]
async fn an_unsigned_or_mismatched_upload_is_refused() {
    let (app, pull) = setup().await;
    let image = b"not a real image".to_vec();
    let fake = serde_json::json!({"product": "hub", "version": "9.9.9", "build": 99, "file": "hub-9.9.9.bin",
        "size": image.len(), "sha256": hex::encode(Sha256::digest(&image)), "sig": "3045022100aa"});
    let e = pull.upload_firmware("hub", fake.to_string().as_bytes(), image.clone()).await.unwrap_err();
    assert!(e.to_string().contains("signature"), "{e}");
    // The real manifest with the wrong image.
    let e = pull.upload_firmware("hub/dev", MANIFEST, image).await.unwrap_err();
    assert!(e.to_string().contains("bytes"), "{e}");
    assert!(pull.upload_firmware("hub/stable", MANIFEST, vec![]).await.is_err());
    assert_eq!(get(&app, "/hub/manifest.json").await.0, 404);
    assert_eq!(get(&app, "/shotstopper/manifest.json").await.0, 404);
    assert!(pull.firmware().await.unwrap().releases.is_empty());
}

#[tokio::test]
async fn named_channels() {
    let (app, pull) = setup().await;
    // dev exists from the start (it predates names).
    assert!(pull.firmware().await.unwrap().named().iter().any(|c| c.channel == "hub/dev"));
    assert_eq!(pull.create_channel(" Beta ").await.unwrap(), "hub/beta");
    assert!(pull.create_channel("beta").await.is_err(), "taken");
    for bad in ["state", "shots", "a.b", "a/b", "", "-x"] {
        assert!(pull.create_channel(bad).await.is_err(), "{bad}");
    }
    // An empty channel: no update, not an error page of the web UI.
    assert_eq!(get(&app, "/hub/beta/manifest.json").await.0, 404);
    // Unknown channels can't be served.
    let e = pull.upload_firmware("hub/nope", MANIFEST, vec![]).await.unwrap_err();
    assert!(matches!(e, pull_service::Error::NotFound), "{e}");
    assert!(pull.delete_channel("hub").await.is_err(), "stable stays");
    pull.delete_channel("hub/beta").await.unwrap();
    assert!(!pull.firmware().await.unwrap().named().iter().any(|c| c.channel == "hub/beta"));
}

#[tokio::test]
async fn serves_a_release_like_a_static_update_host() {
    let Ok(image) = std::fs::read(format!("{PULL_HUB_OTA}/hub-0.1.26-dev.2.bin")) else {
        eprintln!("skipped: pull-hub's hub-0.1.26-dev.2.bin is not next to this repo");
        return;
    };
    let (app, pull) = setup().await;
    // The hub, not the ShotStopper.
    assert!(pull.upload_firmware("shotstopper", MANIFEST, image.clone()).await.is_err());
    let r = pull.upload_firmware("hub/dev", MANIFEST, image.clone()).await.unwrap();
    assert_eq!((r.build, r.version.as_str()), (28, "0.1.26-dev.2"));
    // Again: the same release, nothing new.
    pull.upload_firmware("hub/dev", MANIFEST, image.clone()).await.unwrap();
    assert_eq!(pull.firmware().await.unwrap().releases.len(), 1);

    let (s, _, body) = get(&app, "/hub/dev/manifest.json").await;
    assert_eq!(s, 200);
    assert_eq!(body, MANIFEST, "byte for byte, as signed");
    let (s, len, body) = get(&app, "/hub/dev/hub-0.1.26-dev.2.bin").await;
    assert_eq!((s, len.as_deref()), (200, Some(image.len().to_string().as_str())));
    assert!(body == image);
    assert_eq!(get(&app, "/hub/manifest.json").await.0, 404);
    assert_eq!(get(&app, "/hub/dev/other.bin").await.0, 404);
    // The hub contract is untouched.
    assert_eq!(get(&app, "/hub/state").await.0, 401);

    // Released to every hub: same files, another folder.
    pull.serve_release("hub", &r.id).await.unwrap();
    assert_eq!(get(&app, "/hub/manifest.json").await.2, MANIFEST);
    let fw = pull.firmware().await.unwrap();
    let mut by = fw.served_by(&r.id);
    by.sort();
    assert_eq!(by, vec!["hub", "hub/dev"]);
    assert!(fw.serving("hub/dev").unwrap().0.manifest_fetched_at.is_some());
    // Served releases stay.
    assert!(pull.delete_release(&r.id).await.is_err());
    // The same build can go into a named channel too: only the target
    // folder's build counts.
    pull.create_channel("beta").await.unwrap();
    pull.serve_release("hub/beta", &r.id).await.unwrap();
    assert_eq!(get(&app, "/hub/beta/manifest.json").await.2, MANIFEST);
    assert_eq!(get(&app, "/hub/beta/hub-0.1.26-dev.2.bin").await.0, 200);
    pull.stop_channel("hub").await.unwrap();
    pull.stop_channel("hub/dev").await.unwrap();
    pull.delete_channel("hub/beta").await.unwrap();
    pull.delete_release(&r.id).await.unwrap();
    assert_eq!(get(&app, "/hub/dev/hub-0.1.26-dev.2.bin").await.0, 404);
}

/// Uploading from a script with a firmware key: the current signed release
/// in pull-hub (whatever tools/ota-release.sh wrote last), when present.
#[tokio::test]
async fn upload_keys_and_the_script_api() {
    let Ok(manifest) = std::fs::read(format!("{PULL_HUB_OTA}/manifest.json")) else {
        eprintln!("skipped: no signed release in pull-hub");
        return;
    };
    let m = pull_domain::firmware::parse_manifest(&manifest).unwrap();
    let Ok(image) = std::fs::read(format!("{PULL_HUB_OTA}/{}", m.file)) else {
        eprintln!("skipped: {} not next to its manifest", m.file);
        return;
    };
    let (app, pull) = setup().await;
    let (key, token) = pull.store().create_api_key("ota-release.sh", "firmware:upload firmware:serve firmware:read", None).await.unwrap();
    let (_, phone) = pull.create_device(pull_service::DeviceKind::Phone, "Phone").await.unwrap();
    let upload = |token: String, query: &'static str| {
        let (app, manifest, image, file) = (app.clone(), manifest.clone(), image.clone(), m.file.clone());
        async move {
            let b = "pullboundary";
            let mut body = Vec::new();
            body.extend(format!("--{b}\r\nContent-Disposition: form-data; name=\"manifest\"; filename=\"manifest.json\"\r\nContent-Type: application/json\r\n\r\n").as_bytes());
            body.extend(&manifest);
            body.extend(format!("\r\n--{b}\r\nContent-Disposition: form-data; name=\"image\"; filename=\"{file}\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes());
            body.extend(&image);
            body.extend(format!("\r\n--{b}--\r\n").as_bytes());
            let req = Request::post(format!("/api/v1/firmware{query}"))
                .header("Authorization", format!("Bearer {token}"))
                .header("Content-Type", format!("multipart/form-data; boundary={b}"))
                .body(Body::from(body))
                .unwrap();
            let res = app.oneshot(req).await.unwrap();
            let s = res.status().as_u16();
            (s, serde_json::from_slice::<serde_json::Value>(&res.into_body().collect().await.unwrap().to_bytes()).unwrap_or_default())
        }
    };
    // Only a firmware key.
    assert_eq!(upload(phone.clone(), "").await.0, 401);
    assert_eq!(upload("nope".into(), "").await.0, 401);

    // Stored only: nothing served yet.
    let (s, v) = upload(token.clone(), "").await;
    assert_eq!(s, 201, "{v}");
    assert_eq!((v["build"].as_i64(), v["channel"].clone()), (Some(m.build), serde_json::Value::Null));
    assert_eq!(get(&app, "/hub/manifest.json").await.0, 404);

    // Again, now served from the dev channel.
    let (s, v) = upload(token.clone(), "?channel=hub/dev").await;
    assert_eq!((s, v["channel"].as_str()), (201, Some("hub/dev")), "{v}");
    assert_eq!(get(&app, "/hub/dev/manifest.json").await.2, manifest);
    assert_eq!(pull.firmware().await.unwrap().releases.len(), 1, "the same release once");

    // Released to every hub by build number, no second upload.
    let req = Request::post("/api/v1/firmware/serve")
        .header("Authorization", format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .body(Body::from(serde_json::json!({"channel": "hub", "build": m.build}).to_string()))
        .unwrap();
    assert_eq!(app.clone().oneshot(req).await.unwrap().status(), 200);
    assert_eq!(get(&app, "/hub/manifest.json").await.2, manifest);

    // The list, and a revoked key is refused.
    let req = Request::get("/api/v1/firmware").header("Authorization", format!("Bearer {token}")).body(Body::empty()).unwrap();
    let v: serde_json::Value = serde_json::from_slice(&app.clone().oneshot(req).await.unwrap().into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(v["releases"][0]["served_by"], serde_json::json!(["hub", "hub/dev"]));

    // Clearing older versions: keep=served is required; a channel serving
    // nothing has nothing to keep; the served build always stays.
    let clear = |q: &str| {
        let (app, token) = (app.clone(), token.clone());
        let q = q.to_owned();
        async move {
            let req = Request::delete(format!("/api/v1/firmware/releases{q}")).header("Authorization", format!("Bearer {token}")).body(Body::empty()).unwrap();
            let res = app.oneshot(req).await.unwrap();
            let s = res.status().as_u16();
            (s, serde_json::from_slice::<serde_json::Value>(&res.into_body().collect().await.unwrap().to_bytes()).unwrap_or_default())
        }
    };
    assert_eq!(clear("?channel=hub").await.0, 400);
    pull.create_channel("empty").await.unwrap();
    assert_eq!(clear("?channel=hub/empty&keep=served").await.0, 409);
    let (s, v) = clear("?channel=hub&keep=served").await;
    assert_eq!((s, v["kept"]["build"].as_i64(), v["deleted"].clone()), (200, Some(m.build), serde_json::json!([])), "{v}");
    assert_eq!(get(&app, "/hub/manifest.json").await.2, manifest);

    pull.store().revoke_api_key(&key.id).await.unwrap();
    assert_eq!(upload(token, "?channel=hub/dev").await.0, 401);
}
