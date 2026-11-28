//! Diagnose the La Marzocco sign-in flow with a throwaway installation and
//! made-up credentials (never a real login): prints each step's status and
//! La Marzocco's answer.
use pull_service::lamarzocco::{BASE_URL, Installation};

#[tokio::main]
async fn main() {
    let http = reqwest::Client::builder().user_agent("pull-web").build().unwrap();
    let inst = Installation::generate();
    let (h, body) = inst.init_request();
    let mut r = http.post(format!("{BASE_URL}/auth/init")).header("Content-Type", "application/json").body(body.to_string());
    for (k, v) in h { r = r.header(k, v); }
    let res = r.send().await.unwrap();
    println!("init: {} {}", res.status(), res.text().await.unwrap().chars().take(300).collect::<String>());
    let body = serde_json::json!({"username": "nobody@example.invalid", "password": "not-a-password"});
    let mut r = http.post(format!("{BASE_URL}/auth/signin")).header("Content-Type", "application/json").body(body.to_string());
    for (k, v) in inst.signed_headers() { r = r.header(k, v); }
    let res = r.send().await.unwrap();
    println!("signin: {} {}", res.status(), res.text().await.unwrap().chars().take(300).collect::<String>());
}
