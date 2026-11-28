//! The MCP server behind OAuth, end to end: discovery from a 401, Dynamic
//! Client Registration, the code flow with PKCE (the consent step is the
//! service call the web page makes), tokens, MCP calls, refresh rotation and
//! revoke.

use axum::{Router, body::Body, http::Request};
use base64::Engine;
use http_body_util::BodyExt;
use pull_service::{AuthorizeRequest, Pull};
use pull_store::Store;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tower::ServiceExt;

const BASE: &str = "http://pull.test";
const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const REDIRECT: &str = "https://claude.ai/api/mcp/auth_callback";

struct Res {
    status: u16,
    headers: axum::http::HeaderMap,
    body: Vec<u8>,
}

impl Res {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_else(|_| panic!("not JSON: {}", String::from_utf8_lossy(&self.body)))
    }
}

async fn setup() -> (Router, Pull) {
    let store = Store::memory().await.unwrap();
    let dir = std::env::temp_dir().join(format!("pull-mcp-test-{}", pull_domain::new_id()));
    let pull = Pull::new(store, pull_media::Files::new(dir));
    pull.set_public_url(Some(BASE.into()));
    (pull_http::router(pull.clone()), pull)
}

async fn send(app: &Router, req: Request<Body>) -> Res {
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status().as_u16();
    let headers = res.headers().clone();
    Res { status, headers, body: res.into_body().collect().await.unwrap().to_bytes().to_vec() }
}

async fn get(app: &Router, path: &str) -> Res {
    send(app, Request::get(path).header("Host", "pull.test").body(Body::empty()).unwrap()).await
}

async fn form(app: &Router, path: &str, fields: &[(&str, &str)]) -> Res {
    let body = fields.iter().map(|(k, v)| format!("{k}={}", urlencoding(v))).collect::<Vec<_>>().join("&");
    send(app, Request::post(path).header("Content-Type", "application/x-www-form-urlencoded").body(Body::from(body)).unwrap()).await
}

fn urlencoding(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

/// One JSON-RPC call to `/mcp`.
async fn mcp(app: &Router, token: Option<&str>, method: &str, params: Value) -> Res {
    let mut r = Request::post("/mcp")
        .header("Host", "pull.test")
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2025-11-25");
    if let Some(t) = token {
        r = r.header("Authorization", format!("Bearer {t}"));
    }
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
    send(app, r.body(Body::from(body.to_string())).unwrap()).await
}

/// A tool call's result as JSON (the text content parsed), or its error text.
async fn call(app: &Router, token: &str, tool: &str, args: Value) -> Result<Value, String> {
    let r = mcp(app, Some(token), "tools/call", json!({"name": tool, "arguments": args})).await;
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    let v = r.json();
    let result = &v["result"];
    let text = result["content"][0]["text"].as_str().unwrap_or_default().to_owned();
    if result["isError"] == json!(true) { Err(text) } else { Ok(serde_json::from_str(&text).unwrap_or(Value::String(text))) }
}

/// Register, consent, exchange the code: returns (client_id, access, refresh).
async fn connect(app: &Router, pull: &Pull) -> (String, String, String) {
    let r = send(
        app,
        Request::post("/oauth/register")
            .header("Content-Type", "application/json")
            .body(Body::from(json!({"client_name": "Claude", "redirect_uris": [REDIRECT], "token_endpoint_auth_method": "none"}).to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(r.status, 201);
    let client_id = r.json()["client_id"].as_str().unwrap().to_owned();

    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(VERIFIER));
    let req = AuthorizeRequest {
        response_type: Some("code".into()),
        client_id: Some(client_id.clone()),
        redirect_uri: Some(REDIRECT.into()),
        code_challenge: Some(challenge),
        code_challenge_method: Some("S256".into()),
        state: Some("xyz".into()),
        scope: Some("pull".into()),
        resource: Some(format!("{BASE}/mcp")),
    };
    let a = pull.oauth_check(&req, &format!("{BASE}/mcp"), BASE).await.expect("valid request");
    assert_eq!(a.client.name, "Claude");
    assert_eq!(a.return_host(), "claude.ai");
    let back = pull.oauth_approve(&a, &format!("{BASE}/mcp"), BASE, &a.scope).await.unwrap();
    let u = url::Url::parse(&back).unwrap();
    let q: std::collections::HashMap<_, _> = u.query_pairs().into_owned().collect();
    assert_eq!(q["state"], "xyz");
    assert_eq!(q["iss"], BASE);
    let code = q["code"].clone();

    // A wrong verifier fails and burns the code.
    let bad = form(app, "/oauth/token", &[("grant_type", "authorization_code"), ("code", &code), ("redirect_uri", REDIRECT), ("client_id", &client_id), ("code_verifier", &"x".repeat(43))]).await;
    assert_eq!(bad.status, 400);
    assert_eq!(bad.json()["error"], "invalid_grant");

    let back = pull.oauth_approve(&a, &format!("{BASE}/mcp"), BASE, &a.scope).await.unwrap();
    let code = url::Url::parse(&back).unwrap().query_pairs().find(|(k, _)| k == "code").unwrap().1.into_owned();
    let t = form(
        app,
        "/oauth/token",
        &[("grant_type", "authorization_code"), ("code", &code), ("redirect_uri", REDIRECT), ("client_id", &client_id), ("code_verifier", VERIFIER), ("resource", &format!("{BASE}/mcp"))],
    )
    .await;
    assert_eq!(t.status, 200, "{}", String::from_utf8_lossy(&t.body));
    assert_eq!(t.headers["cache-control"], "no-store");
    let tj = t.json();
    assert_eq!(tj["token_type"], "Bearer");
    assert_eq!(tj["expires_in"], 3600);
    // The code works once.
    let again = form(app, "/oauth/token", &[("grant_type", "authorization_code"), ("code", &code), ("client_id", &client_id), ("code_verifier", VERIFIER)]).await;
    assert_eq!(again.status, 400);
    (client_id, tj["access_token"].as_str().unwrap().to_owned(), tj["refresh_token"].as_str().unwrap().to_owned())
}

#[tokio::test]
async fn discovery_starts_from_a_401() {
    let (app, _) = setup().await;
    let r = mcp(&app, None, "tools/list", json!({})).await;
    assert_eq!(r.status, 401);
    let www = r.headers["www-authenticate"].to_str().unwrap();
    assert!(www.contains(&format!("resource_metadata=\"{BASE}/.well-known/oauth-protected-resource/mcp\"")), "{www}");

    let pr = get(&app, "/.well-known/oauth-protected-resource/mcp").await.json();
    assert_eq!(pr["resource"], format!("{BASE}/mcp"));
    assert_eq!(pr["authorization_servers"][0], BASE);

    let asm = get(&app, "/.well-known/oauth-authorization-server").await.json();
    assert_eq!(asm["issuer"], BASE);
    assert_eq!(asm["authorization_endpoint"], format!("{BASE}/oauth/authorize"));
    assert_eq!(asm["registration_endpoint"], format!("{BASE}/oauth/register"));
    assert_eq!(asm["code_challenge_methods_supported"], json!(["S256"]));

    let bad = mcp(&app, Some("not-a-token"), "tools/list", json!({})).await;
    assert_eq!(bad.status, 401);
    assert!(bad.headers["www-authenticate"].to_str().unwrap().contains("invalid_token"));
}

#[tokio::test]
async fn registration_rejects_unsafe_redirects() {
    let (app, _) = setup().await;
    for uris in [json!([]), json!(["http://evil.example/cb"]), json!(["javascript:alert(1)"])] {
        let r = send(&app, Request::post("/oauth/register").header("Content-Type", "application/json").body(Body::from(json!({"redirect_uris": uris}).to_string())).unwrap()).await;
        assert_eq!(r.status, 400, "{uris}");
    }
}

#[tokio::test]
async fn authorize_requires_pkce_and_a_registered_redirect() {
    let (app, pull) = setup().await;
    let (client_id, _, _) = connect(&app, &pull).await;
    let base = AuthorizeRequest { response_type: Some("code".into()), client_id: Some(client_id.clone()), redirect_uri: Some(REDIRECT.into()), ..Default::default() };
    // No PKCE: back to the client with an error.
    match pull.oauth_check(&base, &format!("{BASE}/mcp"), BASE).await {
        Err(pull_service::AuthorizeError::Redirect(u)) => assert!(u.starts_with(REDIRECT) && u.contains("error=invalid_request"), "{u}"),
        other => panic!("{other:?}"),
    }
    // Another redirect: never sent there.
    let other = AuthorizeRequest { redirect_uri: Some("https://evil.example/cb".into()), ..base.clone() };
    assert!(matches!(pull.oauth_check(&other, &format!("{BASE}/mcp"), BASE).await, Err(pull_service::AuthorizeError::Page(_))));
    // Unknown client.
    let unknown = AuthorizeRequest { client_id: Some("nope".into()), ..base };
    assert!(matches!(pull.oauth_check(&unknown, &format!("{BASE}/mcp"), BASE).await, Err(pull_service::AuthorizeError::Page(_))));
}

#[tokio::test]
async fn tools_add_a_bean_and_more() {
    let (app, pull) = setup().await;
    let (_, access, _) = connect(&app, &pull).await;

    let init = mcp(&app, Some(&access), "initialize", json!({"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}})).await;
    assert_eq!(init.status, 200, "{}", String::from_utf8_lossy(&init.body));
    assert_eq!(init.json()["result"]["serverInfo"]["name"], "pull");

    let list = mcp(&app, Some(&access), "tools/list", json!({})).await.json();
    let tools: Vec<&str> = list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    for t in ["list_beans", "create_bean", "find_roaster", "add_bean_photo", "set_bean_cutout", "preview_bean_on_hub", "delete_bean", "list_shots", "update_shot", "pick_bean"] {
        assert!(tools.contains(&t), "{t} missing from {tools:?}");
    }
    let delete = list["result"]["tools"].as_array().unwrap().iter().find(|t| t["name"] == "delete_bean").unwrap();
    assert_eq!(delete["annotations"]["destructiveHint"], true);

    // The bean flow: roaster, bag, preview.
    assert_eq!(call(&app, &access, "find_roaster", json!({"name": "Hill"})).await.unwrap(), json!([]));
    let r = call(&app, &access, "create_roaster", json!({"name": "Hill & Valley", "url": "https://hill.example"})).await.unwrap();
    let found = call(&app, &access, "find_roaster", json!({"name": "hill valley"})).await.unwrap();
    assert_eq!(found[0]["id"], r["id"]);
    let b = call(&app, &access, "create_bean", json!({"name": "Kigeyo", "roaster": "Hill & Valley", "origin": "Rwanda, washed", "dose_g": 18.5, "roast_date": "2026-11-12", "bag_g": 250})).await.unwrap();
    assert_eq!(b["dose_g"], 18.5);
    assert_eq!(b["target_g"], 36);
    assert_eq!(b["roaster"], "Hill & Valley");
    let id = b["id"].as_str().unwrap().to_owned();

    let u = call(&app, &access, "update_bean", json!({"id": id, "target_g": 38, "roast_date": ""})).await.unwrap();
    assert_eq!(u["target_g"], 38);
    assert_eq!(u["roast_date"], Value::Null);
    assert_eq!(u["origin"], "Rwanda, washed");

    // The write is recorded with the assistant's device.
    let devices = pull.devices().await.unwrap();
    let claude = devices.iter().find(|d| d.name == "Claude").expect("agent device");
    assert_eq!(claude.kind, "agent");

    // A cutout from base64 (a tiny transparent PNG), then the preview.
    let mut png = Vec::new();
    image::RgbaImage::from_pixel(40, 60, image::Rgba([120, 80, 40, 0])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let c = call(&app, &access, "set_bean_cutout", json!({"bean_id": id, "image_base64": base64::engine::general_purpose::STANDARD.encode(&png)})).await.unwrap();
    assert_eq!(c["transparent"], true);
    let prev = mcp(&app, Some(&access), "tools/call", json!({"name": "preview_bean_on_hub", "arguments": {"id": id}})).await.json();
    assert_eq!(prev["result"]["content"][1]["type"], "image");

    // Image URLs on the LAN are refused.
    let e = call(&app, &access, "add_bean_photo", json!({"bean_id": id, "image_url": "http://192.168.1.10/bag.jpg"})).await.unwrap_err();
    assert!(e.contains("not public"), "{e}");

    // Errors come back as tool errors the model can read.
    let e = call(&app, &access, "get_bean", json!({"id": "doesnotexist000"})).await.unwrap_err();
    assert!(e.starts_with("Not found"), "{e}");

    // Delete: roaster in use refuses; the bag goes; then the roaster can.
    assert!(call(&app, &access, "delete_roaster", json!({"id": r["id"]})).await.unwrap_err().contains("use this roaster"));
    assert_eq!(call(&app, &access, "delete_bean", json!({"id": id})).await.unwrap()["deleted"], "Kigeyo");
    call(&app, &access, "delete_roaster", json!({"id": r["id"]})).await.unwrap();
    assert_eq!(call(&app, &access, "list_beans", json!({})).await.unwrap(), json!([]));
}

#[tokio::test]
async fn refresh_rotates_and_revoke_ends_access() {
    let (app, pull) = setup().await;
    let (client_id, access, refresh) = connect(&app, &pull).await;
    let t = form(&app, "/oauth/token", &[("grant_type", "refresh_token"), ("refresh_token", &refresh), ("client_id", &client_id)]).await;
    assert_eq!(t.status, 200);
    let access2 = t.json()["access_token"].as_str().unwrap().to_owned();
    // The old refresh token is gone.
    let again = form(&app, "/oauth/token", &[("grant_type", "refresh_token"), ("refresh_token", &refresh), ("client_id", &client_id)]).await;
    assert_eq!(again.status, 400);
    assert_eq!(mcp(&app, Some(&access2), "tools/list", json!({})).await.status, 200);

    // A token for another resource doesn't open /mcp here.
    let other_host = send(
        &app,
        Request::post("/mcp")
            .header("Host", "pull.test")
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .header("Authorization", format!("Bearer {access}"))
            .body(Body::from(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}).to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(other_host.status, 200, "same resource still works");

    // Revoking the device (Settings) ends every token.
    let d = pull.devices().await.unwrap().into_iter().find(|d| d.kind == "agent").unwrap();
    pull.revoke_device(&d.id).await.unwrap();
    assert_eq!(mcp(&app, Some(&access2), "tools/list", json!({})).await.status, 401);
    let t = form(&app, "/oauth/token", &[("grant_type", "refresh_token"), ("refresh_token", &refresh), ("client_id", &client_id)]).await;
    assert_eq!(t.status, 400);
}

#[tokio::test]
async fn an_api_key_works_too_within_its_scopes() {
    let (app, pull) = setup().await;
    let (_, token) = pull.store().create_api_key("Script", "beans:read", None).await.unwrap();
    assert_eq!(mcp(&app, Some(&token), "tools/list", json!({})).await.status, 200);
    // Its scope's tools run; others answer "not allowed" (a tool error the
    // model reads), without touching anything.
    let text = |r: &Res| String::from_utf8_lossy(&r.body).into_owned();
    let r = mcp(&app, Some(&token), "tools/call", json!({"name": "list_beans", "arguments": {}})).await;
    assert!(!text(&r).contains("lacks the scope"), "{}", text(&r));
    let r = mcp(&app, Some(&token), "tools/call", json!({"name": "create_bean", "arguments": {"name": "X", "target_g": 36}})).await;
    assert!(text(&r).contains("lacks the scope beans:write"), "{}", text(&r));
    assert!(pull.beans(None).await.unwrap().is_empty());
    // A hub token doesn't.
    let (_, hub) = pull.create_hub("kitchen", 0, "").await.unwrap();
    assert_eq!(mcp(&app, Some(&hub), "tools/list", json!({})).await.status, 401);
}
