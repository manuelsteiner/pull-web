//! OIDC sign-in against a mock provider that signs real RS256 ID tokens:
//! link an identity, sign in with it, refuse unknown subjects, bad nonces
//! and tokens for another client.

use std::sync::{Arc, Mutex};

use axum::{Json, Router, extract::State, routing::{get, post}};
use base64::Engine;
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use pull_service::{OidcOutcome, Pull};
use serde_json::json;

#[derive(Clone, Default)]
struct Provider {
    issuer: String,
    nonce: Arc<Mutex<String>>,
    sub: Arc<Mutex<String>>,
    aud: Arc<Mutex<String>>,
    key_der: Vec<u8>,
    n: String,
    e: String,
}

async fn start_provider() -> Provider {
    let rsa = openssl::rsa::Rsa::generate(2048).unwrap();
    let b = |v: Vec<u8>| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(v);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let issuer = format!("http://{}", listener.local_addr().unwrap());
    let p = Provider {
        issuer: issuer.clone(),
        key_der: rsa.private_key_to_der().unwrap(),
        n: b(rsa.n().to_vec()),
        e: b(rsa.e().to_vec()),
        aud: Arc::new(Mutex::new("pull-web".into())),
        ..Default::default()
    };
    let app = Router::new()
        .route("/.well-known/openid-configuration", get(|State(p): State<Provider>| async move {
            Json(json!({"issuer": p.issuer, "authorization_endpoint": format!("{}/authorize", p.issuer), "token_endpoint": format!("{}/token", p.issuer), "jwks_uri": format!("{}/jwks", p.issuer)}))
        }))
        .route("/jwks", get(|State(p): State<Provider>| async move { Json(json!({"keys": [{"kty": "RSA", "kid": "k1", "alg": "RS256", "use": "sig", "n": p.n, "e": p.e}]})) }))
        .route("/token", post(|State(p): State<Provider>| async move {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
            let claims = json!({"iss": p.issuer, "aud": *p.aud.lock().unwrap(), "sub": *p.sub.lock().unwrap(), "nonce": *p.nonce.lock().unwrap(), "iat": now, "exp": now + 300, "email": "owner@example.org"});
            let mut h = Header::new(Algorithm::RS256);
            h.kid = Some("k1".into());
            let tok = jsonwebtoken::encode(&h, &claims, &EncodingKey::from_rsa_der(&p.key_der)).unwrap();
            Json(json!({"access_token": "x", "token_type": "Bearer", "id_token": tok}))
        }))
        .with_state(p.clone());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    p
}

async fn pull() -> Pull {
    let store = pull_store::Store::memory().await.unwrap();
    Pull::new(store, pull_media::Files::new(std::env::temp_dir().join(format!("pull-oidc-{}", pull_domain::new_id()))))
}

/// Start a flow; the provider will put this flow's nonce in its token.
async fn begin(pull: &Pull, p: &Provider, next: Option<&str>, link: bool) -> String {
    let url = pull.oidc_start("https://pull.test", next.map(str::to_owned), link).await.unwrap();
    let u = url::Url::parse(&url).unwrap();
    assert!(url.starts_with(&format!("{}/authorize?", p.issuer)), "{url}");
    let q: std::collections::HashMap<_, _> = u.query_pairs().into_owned().collect();
    assert_eq!(q["redirect_uri"], "https://pull.test/oidc/callback");
    assert_eq!(q["code_challenge_method"], "S256");
    *p.nonce.lock().unwrap() = q["nonce"].clone();
    q["state"].clone()
}

#[tokio::test]
async fn link_then_sign_in() {
    let p = start_provider().await;
    let pull = pull().await;
    assert!(pull.set_oidc_config("http://127.0.0.1:1", "pull-web", None, "Pocket ID").await.is_err(), "unreachable issuer is refused");
    pull.set_oidc_config(&p.issuer, "pull-web", Some(""), "Pocket ID").await.unwrap();
    *p.sub.lock().unwrap() = "user-1".into();

    // Not linked yet: no sign-in.
    let state = begin(&pull, &p, None, false).await;
    let e = pull.oidc_finish("https://pull.test", "code", &state).await.unwrap_err();
    assert!(e.to_string().contains("isn't linked"), "{e}");

    // Link from Settings.
    let state = begin(&pull, &p, None, true).await;
    assert_eq!(pull.oidc_finish("https://pull.test", "code", &state).await.unwrap(), OidcOutcome::Linked { name: "owner@example.org".into() });
    assert_eq!(pull.oidc_identities().await.unwrap().len(), 1);

    // Now it signs in, and a state works once.
    let state = begin(&pull, &p, Some("/shots"), false).await;
    assert_eq!(pull.oidc_finish("https://pull.test", "code", &state).await.unwrap(), OidcOutcome::SignIn { next: Some("/shots".into()) });
    assert!(pull.oidc_finish("https://pull.test", "code", &state).await.is_err());

    // Another subject: refused.
    *p.sub.lock().unwrap() = "someone-else".into();
    let state = begin(&pull, &p, None, false).await;
    assert!(pull.oidc_finish("https://pull.test", "code", &state).await.is_err());
    *p.sub.lock().unwrap() = "user-1".into();

    // A token with the wrong nonce: refused.
    let state = begin(&pull, &p, None, false).await;
    *p.nonce.lock().unwrap() = "replayed".into();
    let e = pull.oidc_finish("https://pull.test", "code", &state).await.unwrap_err();
    assert!(e.to_string().contains("nonce"), "{e}");

    // A token for another client: refused.
    let state = begin(&pull, &p, None, false).await;
    *p.aud.lock().unwrap() = "another-app".into();
    assert!(pull.oidc_finish("https://pull.test", "code", &state).await.is_err());

    // Removing the provider unlinks everything.
    pull.remove_oidc().await.unwrap();
    assert!(pull.oidc_config().await.unwrap().is_none());
    assert!(pull.oidc_identities().await.unwrap().is_empty());
}
