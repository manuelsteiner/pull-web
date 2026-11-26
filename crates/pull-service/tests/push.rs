//! Web Push against a mock push service: the payload decrypts with the
//! subscriber's keys, the VAPID header is there, gone subscriptions go.

use std::sync::{Arc, Mutex};

use axum::{Router, body::Bytes, extract::State, http::{HeaderMap, StatusCode}, routing::post};
use base64::Engine;
use pull_service::{Notice, Pull};

type Received = Vec<(HeaderMap, Vec<u8>)>;

#[derive(Clone, Default)]
struct Got(Arc<Mutex<Received>>);

async fn mock() -> (String, Got) {
    let got = Got::default();
    let app = Router::new()
        .route("/push/ok", post(|State(g): State<Got>, h: HeaderMap, b: Bytes| async move {
            g.0.lock().unwrap().push((h, b.to_vec()));
            StatusCode::CREATED
        }))
        .route("/push/gone", post(|| async { StatusCode::GONE }))
        .with_state(got.clone());
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (base, got)
}

#[tokio::test]
async fn push_encrypts_for_the_subscriber() {
    let (base, got) = mock().await;
    let store = pull_store::Store::memory().await.unwrap();
    let pull = Pull::new(store, pull_media::Files::new(std::env::temp_dir().join(format!("pull-push-{}", pull_domain::new_id()))));
    pull.push_allow_any_endpoint();
    let b = |v: &[u8]| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(v);

    let (keys, auth) = ece::generate_keypair_and_auth_secret().unwrap();
    let raw = keys.raw_components().unwrap();
    pull.push_subscribe(&format!("{base}/push/ok"), &b(&keys.pub_as_raw().unwrap()), &b(&auth), "Test").await.unwrap();
    let (other, auth2) = ece::generate_keypair_and_auth_secret().unwrap();
    pull.push_subscribe(&format!("{base}/push/gone"), &b(&other.pub_as_raw().unwrap()), &b(&auth2), "Old").await.unwrap();

    let key = pull.push_public_key().await.unwrap();
    assert_eq!(base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(&key).unwrap().len(), 65, "uncompressed P-256 point");
    assert_eq!(pull.push_public_key().await.unwrap(), key, "the key is kept");

    let n = Notice { title: "36.2 g · Hartume".into(), body: "28.4 s · 1:2.0 · Kitchen".into(), url: "/shots/x".into(), tag: "shot".into() };
    assert_eq!(pull.push_all(&n).await.unwrap(), 1);

    let (headers, body) = got.0.lock().unwrap()[0].clone();
    assert_eq!(headers["content-encoding"], "aes128gcm");
    assert!(headers["authorization"].to_str().unwrap().starts_with("vapid t="), "{:?}", headers["authorization"]);
    assert!(headers["ttl"].to_str().is_ok());
    let plain = ece::decrypt(&raw, &auth, &body).unwrap();
    let v: serde_json::Value = serde_json::from_slice(&plain).unwrap();
    assert_eq!(v["title"], "36.2 g · Hartume");
    assert_eq!(v["url"], "/shots/x");

    // The 410 subscription was removed; the good one stays.
    let subs = pull.push_subscriptions().await.unwrap();
    assert_eq!(subs.len(), 1);
    assert_eq!(subs[0].name, "Test");
    assert!(subs[0].last_sent_at.is_some());
}

#[tokio::test]
async fn endpoints_must_be_https() {
    let store = pull_store::Store::memory().await.unwrap();
    let pull = Pull::new(store, pull_media::Files::new(std::env::temp_dir().join("pull-push-x")));
    assert!(pull.push_subscribe("http://192.168.1.5/push", "x", "y", "").await.is_err());
    assert!(pull.push_subscribe("https://fcm.googleapis.com/fcm/send/abc", "x", "y", "Chrome").await.is_ok());
}
