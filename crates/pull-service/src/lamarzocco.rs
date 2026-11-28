//! A small client for the La Marzocco customer-app cloud (as pylamarzocco 2.6
//! talks to it), for the one thing PULL needs: reading and changing the
//! Micra's pre-brewing / pre-infusion. The account password never leaves the
//! server; the hub and the app only talk to pull-web.
//!
//! Sign-in: a per-installation P-256 key is registered once at `/auth/init`
//! (with La Marzocco's own request proof), then `/auth/signin` and
//! `/auth/refreshtoken`. Every call is signed with the installation key.

use std::{sync::Mutex, time::Duration};

use base64::{Engine, engine::general_purpose::STANDARD as B64};
use openssl::{
    ec::{EcGroup, EcKey},
    hash::MessageDigest,
    nid::Nid,
    pkey::{PKey, Private},
    sign::Signer,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const BASE_URL: &str = "https://lion.lamarzocco.io/api/customer-app";

/// Why a call to La Marzocco failed. The codes are what the hub sees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LmError {
    /// Wrong username or password (401 or a 403 other than the policy).
    Signin,
    /// The account must accept La Marzocco's latest privacy policy.
    Policy,
    /// No answer, or an unexpected one.
    Unreachable(String),
    /// La Marzocco has no machine to talk to, or it isn't connected.
    Offline,
    /// The command was refused.
    Rejected(String),
    /// Sent, but the change didn't show within the wait.
    Timeout,
}

impl LmError {
    pub fn code(&self) -> &'static str {
        match self {
            LmError::Signin => "signin",
            LmError::Policy => "policy",
            LmError::Unreachable(_) => "unreachable",
            LmError::Offline => "offline",
            LmError::Rejected(_) => "rejected",
            LmError::Timeout => "timeout",
        }
    }

    /// For the web page.
    pub fn message(&self) -> String {
        match self {
            LmError::Signin => "La Marzocco didn't accept the username and password.".into(),
            LmError::Policy => "La Marzocco asks the account to accept its latest privacy policy.".into(),
            LmError::Unreachable(why) => format!("Couldn't reach La Marzocco ({why})."),
            LmError::Offline => "The machine isn't connected to La Marzocco's cloud.".into(),
            LmError::Rejected(why) => format!("La Marzocco refused the change ({why})."),
            LmError::Timeout => "La Marzocco took the change but the machine didn't confirm it in time.".into(),
        }
    }
}

fn b64(b: &[u8]) -> String {
    B64.encode(b)
}

/// La Marzocco's request proof: a 32-byte work buffer stirred with every
/// byte of `base`, then SHA-256 (pylamarzocco `generate_request_proof`).
pub fn request_proof(base: &str, secret: &[u8; 32]) -> String {
    let mut work = *secret;
    for &byte in base.as_bytes() {
        let idx = (byte % 32) as usize;
        let shift = (work[(idx + 1) % 32] & 7) as u32;
        work[idx] = (byte ^ work[idx]).rotate_left(shift);
    }
    b64(&Sha256::digest(work))
}

/// A random UUID v4, lowercase.
fn uuid4() -> String {
    let mut b: [u8; 16] = rand::random();
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h = hex::encode(b);
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

/// This server's installation: an id and a P-256 key, registered once.
pub struct Installation {
    pub id: String,
    key: PKey<Private>,
}

impl std::fmt::Debug for Installation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Installation").field("id", &self.id).finish_non_exhaustive()
    }
}

impl Installation {
    pub fn generate() -> Installation {
        let group = EcGroup::from_curve_name(Nid::X9_62_PRIME256V1).expect("P-256");
        let key = PKey::from_ec_key(EcKey::generate(&group).expect("key")).expect("pkey");
        Installation { id: uuid4(), key }
    }

    /// From what [`Installation::private_der`] stored.
    pub fn from_der(id: &str, der: &[u8]) -> Option<Installation> {
        Some(Installation { id: id.to_owned(), key: PKey::private_key_from_der(der).ok()? })
    }

    /// PKCS#8 DER of the private key, to store.
    pub fn private_der(&self) -> Vec<u8> {
        self.key.private_key_to_pkcs8().expect("pkcs8")
    }

    fn public_der(&self) -> Vec<u8> {
        self.key.public_key_to_der().expect("spki")
    }

    /// sha256("<id>.<b64 public key DER>.<b64 sha256(id)>").
    pub fn secret(&self) -> [u8; 32] {
        let triple = format!("{}.{}.{}", self.id, b64(&self.public_der()), b64(&Sha256::digest(self.id.as_bytes())));
        Sha256::digest(triple.as_bytes()).into()
    }

    /// "<id>.<b64 sha256(public key DER)>", proven at registration.
    pub fn base_string(&self) -> String {
        format!("{}.{}", self.id, b64(&Sha256::digest(self.public_der())))
    }

    /// Headers for registration at `/auth/init`, and its body.
    pub fn init_request(&self) -> (Vec<(&'static str, String)>, Value) {
        (vec![("X-App-Installation-Id", self.id.clone()), ("X-Request-Proof", request_proof(&self.base_string(), &self.secret()))], json!({ "pk": b64(&self.public_der()) }))
    }

    /// The headers every later call carries.
    pub fn signed_headers(&self) -> Vec<(&'static str, String)> {
        let nonce = uuid4();
        let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0).to_string();
        let input = format!("{}.{nonce}.{ts}", self.id);
        let proof = request_proof(&input, &self.secret());
        let data = format!("{input}.{proof}");
        let mut signer = Signer::new(MessageDigest::sha256(), &self.key).expect("signer");
        signer.update(data.as_bytes()).expect("sign");
        let sig = signer.sign_to_vec().expect("sign");
        vec![("X-App-Installation-Id", self.id.clone()), ("X-Timestamp", ts), ("X-Nonce", nonce), ("X-Request-Signature", b64(&sig))]
    }
}

/// Pre-brewing as La Marzocco reports it, kept whole (with the pre-infusion
/// `In` the hub never sees) so a change can send it back unchanged.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct PreBrew {
    pub connected: bool,
    pub serial: String,
    pub mode: String,
    pub modes: Vec<String>,
    /// PreBrewing (In = water on, Out = pause), PreInfusion (Out only).
    pub prebrew: Times,
    pub preinfusion: Times,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Times {
    pub seconds_in: f64,
    pub seconds_out: f64,
    pub min_in: f64,
    pub max_in: f64,
    pub min_out: f64,
    pub max_out: f64,
    pub step: f64,
}

fn num(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}

fn times(entry: Option<&Value>) -> Times {
    let Some(e) = entry else { return Times::default() };
    let pair = |k: &str| e.get(k).cloned().unwrap_or(Value::Null);
    let (s, lo, hi, st) = (pair("seconds"), pair("secondsMin"), pair("secondsMax"), pair("secondsStep"));
    Times {
        seconds_in: num(&s, "In"),
        seconds_out: num(&s, "Out"),
        min_in: num(&lo, "In"),
        max_in: num(&hi, "In"),
        min_out: num(&lo, "Out"),
        max_out: num(&hi, "Out"),
        step: Some(num(&st, "Out")).filter(|v| *v > 0.0).unwrap_or(0.1),
    }
}

/// The `CMPreBrewing` widget of a `/things/{serial}/dashboard` answer.
pub fn parse_dashboard(serial: &str, v: &Value) -> Option<PreBrew> {
    let w = v.get("widgets")?.as_array()?.iter().find(|w| w.get("code").and_then(Value::as_str) == Some("CMPreBrewing"))?;
    let out = w.get("output")?;
    let t = out.get("times");
    let first = |k: &str| t.and_then(|t| t.get(k)).and_then(Value::as_array).and_then(|a| a.first());
    Some(PreBrew {
        connected: v.get("connected").and_then(Value::as_bool).unwrap_or(true),
        serial: v.get("serialNumber").and_then(Value::as_str).unwrap_or(serial).to_owned(),
        mode: out.get("mode").and_then(Value::as_str).unwrap_or("Disabled").to_owned(),
        modes: out.get("availableModes").and_then(Value::as_array).map(|a| a.iter().filter_map(|m| m.as_str().map(str::to_owned)).collect()).unwrap_or_default(),
        prebrew: times(first("PreBrewing")),
        preinfusion: times(first("PreInfusion")),
    })
}

struct Token {
    access: String,
    refresh: String,
    expires_at: i64,
}

/// One account's session. Tokens live in memory only.
pub struct Client {
    base: String,
    username: String,
    password: String,
    install: Installation,
    token: tokio::sync::Mutex<Option<Token>>,
    http: reqwest::Client,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client").field("base", &self.base).field("username", &self.username).finish_non_exhaustive()
    }
}

/// Access tokens last an hour; refresh ten minutes before.
const TOKEN_TTL: i64 = 3600;
const REFRESH_BEFORE: i64 = 600;

impl Client {
    pub fn new(base: &str, username: &str, password: &str, install: Installation) -> Client {
        let http = reqwest::Client::builder().connect_timeout(Duration::from_secs(5)).timeout(Duration::from_secs(15)).user_agent("pull-web").build().expect("http client");
        Client { base: base.trim_end_matches('/').to_owned(), username: username.to_owned(), password: password.to_owned(), install, token: Default::default(), http }
    }

    async fn send(&self, method: reqwest::Method, path: &str, headers: Vec<(&'static str, String)>, body: Option<&Value>) -> Result<Value, LmError> {
        let mut r = self.http.request(method, format!("{}{path}", self.base));
        for (k, v) in headers {
            r = r.header(k, v);
        }
        if let Some(b) = body {
            r = r.header("Content-Type", "application/json").body(serde_json::to_vec(b).unwrap_or_default());
        }
        let res = r.send().await.map_err(|e| {
            let why = crate::fetch::describe(&e);
            tracing::warn!(path, %why, "la marzocco: no answer");
            LmError::Unreachable(why)
        })?;
        let status = res.status().as_u16();
        let bytes = res.bytes().await.map_err(|e| {
            let why = crate::fetch::describe(&e);
            tracing::warn!(path, %why, "la marzocco: answer cut off");
            LmError::Unreachable(why)
        })?;
        let v: Value = if bytes.iter().all(u8::is_ascii_whitespace) { Value::Null } else { serde_json::from_slice(&bytes).unwrap_or(Value::Null) };
        match status {
            200..=299 => Ok(v),
            s => {
                // La Marzocco's code and message only (never a request body,
                // which may hold the password, nor a token).
                let code = v.get("code").and_then(Value::as_str).unwrap_or("");
                let message: String = v.get("message").and_then(Value::as_str).unwrap_or("").chars().take(200).collect();
                tracing::warn!(status = s, code, %message, path, "la marzocco: request failed");
                match s {
                    401 => Err(LmError::Signin),
                    403 if code == "USER_MUST_ACCEPT_POLICY" => Err(LmError::Policy),
                    403 => Err(LmError::Signin),
                    _ => Err(LmError::Unreachable(if message.is_empty() { format!("HTTP {s}") } else { format!("HTTP {s}: {message}") })),
                }
            }
        }
    }

    /// Register this installation's key (once per installation; harmless
    /// to repeat).
    pub async fn register(&self) -> Result<(), LmError> {
        let (h, body) = self.install.init_request();
        self.send(reqwest::Method::POST, "/auth/init", h, Some(&body)).await.map(|_| ())
    }

    fn read_token(v: &Value) -> Result<Token, LmError> {
        let Some(access) = v.get("accessToken").and_then(Value::as_str) else {
            let keys: Vec<&str> = v.as_object().map(|o| o.keys().map(String::as_str).collect()).unwrap_or_default();
            tracing::warn!(?keys, "la marzocco: sign-in answer without accessToken");
            return Err(LmError::Unreachable("sign-in answered without a token".into()));
        };
        let refresh = v.get("refreshToken").and_then(Value::as_str).unwrap_or_default();
        Ok(Token { access: access.to_owned(), refresh: refresh.to_owned(), expires_at: crate::now() + TOKEN_TTL })
    }

    async fn access_token(&self) -> Result<String, LmError> {
        let mut t = self.token.lock().await;
        let now = crate::now();
        let fresh = match t.as_ref() {
            Some(tok) if tok.expires_at > now + REFRESH_BEFORE => return Ok(tok.access.clone()),
            Some(tok) if tok.expires_at > now && !tok.refresh.is_empty() => {
                let body = json!({ "username": self.username, "refreshToken": tok.refresh });
                match self.send(reqwest::Method::POST, "/auth/refreshtoken", self.install.signed_headers(), Some(&body)).await {
                    Ok(v) => Some(Self::read_token(&v)?),
                    Err(_) => None,
                }
            }
            _ => None,
        };
        let tok = match fresh {
            Some(tok) => tok,
            None => {
                let body = json!({ "username": self.username, "password": self.password });
                Self::read_token(&self.send(reqwest::Method::POST, "/auth/signin", self.install.signed_headers(), Some(&body)).await?)?
            }
        };
        let access = tok.access.clone();
        *t = Some(tok);
        Ok(access)
    }

    async fn call(&self, method: reqwest::Method, path: &str, body: Option<&Value>) -> Result<Value, LmError> {
        let token = self.access_token().await?;
        let mut h = self.install.signed_headers();
        h.push(("Authorization", format!("Bearer {token}")));
        match self.send(method.clone(), path, h, body).await {
            // A token La Marzocco forgot: sign in again once.
            Err(LmError::Signin) => {
                *self.token.lock().await = None;
                let token = self.access_token().await?;
                let mut h = self.install.signed_headers();
                h.push(("Authorization", format!("Bearer {token}")));
                self.send(method, path, h, body).await
            }
            other => other,
        }
    }

    /// Accept La Marzocco's latest privacy policy (without the optional
    /// profiling and marketing consents).
    pub async fn accept_policy(&self) -> Result<(), LmError> {
        self.call(reqwest::Method::PUT, "/users/policy", Some(&json!({ "profilePolicy": false, "commercialPolicy": false }))).await.map(|_| ())
    }

    /// The serial of the account's (first) coffee machine.
    pub async fn first_machine(&self) -> Result<String, LmError> {
        let v = self.call(reqwest::Method::GET, "/things", None).await?;
        let found = v
            .as_array()
            .and_then(|a| a.iter().find(|t| t.get("type").and_then(Value::as_str).is_none_or(|ty| ty == "CoffeeMachine")))
            .and_then(|t| t.get("serialNumber").and_then(Value::as_str))
            .map(str::to_owned);
        if found.is_none() {
            let things: Vec<(String, String)> = v.as_array().map(|a| a.iter().map(|t| (t["type"].as_str().unwrap_or("?").to_owned(), t["modelCode"].as_str().unwrap_or("?").to_owned())).collect()).unwrap_or_default();
            tracing::warn!(?things, "la marzocco: no coffee machine on the account");
        }
        found.ok_or(LmError::Offline)
    }

    /// A GET under `/things/{serial}/…`.
    pub async fn thing(&self, serial: &str, path: &str) -> Result<Value, LmError> {
        self.call(reqwest::Method::GET, &format!("/things/{serial}/{path}"), None).await
    }

    pub async fn dashboard(&self, serial: &str) -> Result<Value, LmError> {
        self.thing(serial, "dashboard").await
    }

    pub async fn prebrew(&self, serial: &str) -> Result<PreBrew, LmError> {
        let v = self.dashboard(serial).await?;
        prebrew_from(serial, &v)
    }
}

/// Pre-brewing from a dashboard answer, or why there is none.
pub fn prebrew_from(serial: &str, v: &Value) -> Result<PreBrew, LmError> {
    {
        if let Some(p) = parse_dashboard(serial, v) {
            return Ok(p);
        }
        // A machine away from La Marzocco's cloud (switched off, no Wi-Fi)
        // reports only its status widget.
        if v.get("connected").and_then(Value::as_bool) == Some(false) {
            return Err(LmError::Offline);
        }
        let codes: Vec<&str> = v.get("widgets").and_then(Value::as_array).map(|a| a.iter().filter_map(|w| w.get("code").and_then(Value::as_str)).collect()).unwrap_or_default();
        tracing::warn!(?codes, "la marzocco: dashboard without CMPreBrewing");
        Err(LmError::Unreachable(format!("the machine's dashboard has no pre-brewing (widgets: {})", codes.join(", "))))
    }
}

impl Client {

    /// Everything La Marzocco reports for a machine (dashboard, settings,
    /// schedule, statistics), with secrets removed, to see what this
    /// machine really has. Failures are kept per part.
    pub async fn snapshot(&self, serial: &str) -> Value {
        let mut out = serde_json::Map::new();
        for (k, path) in [("dashboard", "dashboard"), ("settings", "settings"), ("scheduling", "scheduling"), ("stats", "stats"), ("firmware", "update-fw")] {
            let v = match self.call(reqwest::Method::GET, &format!("/things/{serial}/{path}"), None).await {
                Ok(v) => redact(v),
                Err(e) => json!({ "error": e.code(), "message": e.message() }),
            };
            out.insert(k.into(), v);
        }
        Value::Object(out)
    }

    pub async fn command(&self, serial: &str, name: &str, body: Value) -> Result<(), LmError> {
        let v = self.call(reqwest::Method::POST, &format!("/things/{serial}/command/{name}"), Some(&body)).await?;
        let status = v.as_array().and_then(|a| a.first()).and_then(|c| c.get("status")).and_then(Value::as_str).unwrap_or("");
        if status.eq_ignore_ascii_case("error") {
            let why = v[0].get("errorCode").and_then(Value::as_str).unwrap_or("error").to_owned();
            return Err(LmError::Rejected(why));
        }
        Ok(())
    }

    pub async fn set_mode(&self, serial: &str, mode: &str) -> Result<(), LmError> {
        self.command(serial, "CoffeeMachinePreBrewingChangeMode", json!({ "mode": mode })).await
    }

    /// The times of the active mode.
    pub async fn set_times(&self, serial: &str, seconds_in: f64, seconds_out: f64) -> Result<(), LmError> {
        let r1 = |v: f64| (v * 10.0).round() / 10.0;
        self.command(serial, "CoffeeMachinePreBrewingSettingTimes", json!({ "times": { "In": r1(seconds_in), "Out": r1(seconds_out) }, "groupIndex": 1, "doseIndex": "ByGroup" })).await
    }
}

/// Drop every value whose key looks secret (the settings carry the
/// machine's Bluetooth token, for one).
pub fn redact(v: Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(
            m.into_iter()
                .map(|(k, v)| {
                    let l = k.to_ascii_lowercase();
                    if ["token", "password", "secret", "key", "auth"].iter().any(|w| l.contains(w)) { (k, json!("<redacted>")) } else { (k, redact(v)) }
                })
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.into_iter().map(redact).collect()),
        other => other,
    }
}

/// Clients per machine, rebuilt when its login changes.
#[derive(Default)]
pub(crate) struct Clients(pub(crate) Mutex<std::collections::HashMap<String, std::sync::Arc<Client>>>);

#[cfg(test)]
mod tests {
    use super::*;

    /// Vectors from an independent Python transcription of pylamarzocco's
    /// `generate_request_proof`.
    #[test]
    fn request_proof_matches_pylamarzocco() {
        let secret: [u8; 32] = std::array::from_fn(|i| i as u8);
        assert_eq!(request_proof("", &secret), PROOF_EMPTY);
        assert_eq!(request_proof("abc.def.123", &secret), PROOF_ABC);
        assert_eq!(request_proof("0f8e6c1e-1b7a-4d2c-9f3e-5a6b7c8d9e0f.Xk3pQ2v9b8n7m6l5k4j3h2g1f0e9d8c7b6a5Z4Y3X2W1=", &[0xa5; 32]), PROOF_LONG);
    }

    #[test]
    fn signed_headers_verify_with_the_public_key() {
        let inst = Installation::generate();
        let h = inst.signed_headers();
        let get = |k: &str| h.iter().find(|(n, _)| *n == k).unwrap().1.clone();
        let input = format!("{}.{}.{}", inst.id, get("X-Nonce"), get("X-Timestamp"));
        let data = format!("{input}.{}", request_proof(&input, &inst.secret()));
        let pubkey = PKey::public_key_from_der(&inst.public_der()).unwrap();
        let mut v = openssl::sign::Verifier::new(MessageDigest::sha256(), &pubkey).unwrap();
        v.update(data.as_bytes()).unwrap();
        assert!(v.verify(&B64.decode(get("X-Request-Signature")).unwrap()).unwrap());
        // Stored and loaded again, it is the same installation.
        let back = Installation::from_der(&inst.id, &inst.private_der()).unwrap();
        assert_eq!(back.base_string(), inst.base_string());
        assert_eq!(back.secret(), inst.secret());
        assert_eq!(inst.id.len(), 36);
    }

    #[test]
    fn redacts_secrets() {
        let v = redact(json!({"bluetoothToken": "abc", "a": [{"accessToken": "x", "name": "Micra"}], "BLEKey": 1}));
        assert_eq!(v, json!({"bluetoothToken": "<redacted>", "a": [{"accessToken": "<redacted>", "name": "Micra"}], "BLEKey": "<redacted>"}));
    }

    #[test]
    fn reads_the_micra_dashboard() {
        // pylamarzocco tests/fixtures/machine/config_micra.json, CMPreBrewing.
        let v = json!({"connected": true, "widgets": [{"code": "CMPreBrewing", "index": 1, "output": {
            "availableModes": ["PreBrewing", "PreInfusion", "Disabled"], "mode": "PreInfusion",
            "times": {
                "PreBrewing": [{"doseIndex": "ByGroup", "seconds": {"In": 5.0, "Out": 5.0}, "secondsMin": {"In": 1, "Out": 1}, "secondsMax": {"In": 9, "Out": 9}, "secondsStep": {"In": 0.1, "Out": 0.1}}],
                "PreInfusion": [{"doseIndex": "ByGroup", "seconds": {"In": 0.0, "Out": 4.0}, "secondsMin": {"In": 1, "Out": 1}, "secondsMax": {"In": 25, "Out": 25}, "secondsStep": {"In": 0.1, "Out": 0.1}}]},
            "doseIndexSupported": false}}]});
        let p = parse_dashboard("MR123", &v).unwrap();
        assert_eq!(p.mode, "PreInfusion");
        assert_eq!((p.prebrew.seconds_in, p.prebrew.seconds_out, p.prebrew.min_in, p.prebrew.max_out), (5.0, 5.0, 1.0, 9.0));
        assert_eq!((p.preinfusion.seconds_out, p.preinfusion.max_out, p.preinfusion.step), (4.0, 25.0, 0.1));
        assert!(p.connected && p.modes.len() == 3);
        assert!(parse_dashboard("x", &json!({"widgets": []})).is_none());
    }

    const PROOF_EMPTY: &str = "Yw3NKWbEM2aRElRIu7JbT/QSpJxzLbLIq8G4WBvXEN0=";
    const PROOF_ABC: &str = "nY4rOrNpUvyB/tfjWMEOtlvFvogat9PimJdzI9iOThk=";
    const PROOF_LONG: &str = "tdrUnslY6wx3q7tD/MGFNUnLZ0cm4i3BF7tO8XsK4Gk=";

    /// A throwaway test key (made for this test, used nowhere else) and
    /// what the Python transcription derives from it.
    #[test]
    fn derives_the_secret_and_base_string_like_pylamarzocco() {
        let der = B64.decode("MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgMMn+tbiXKgsBiwdS3/ynXcyUyIfYDIUlnsmex+gXiMahRANCAATPlh40umtWi3cYUL4zqqadyXwmn6/qbmxPTXDs2bSWDHYOKmm/Ww2wAdbgTsm1y+xk6SKrtV14tS71cZ485WR5").unwrap();
        let inst = Installation::from_der("0f8e6c1e-1b7a-4d2c-9f3e-5a6b7c8d9e0f", &der).unwrap();
        assert_eq!(hex::encode(inst.secret()), "2c12ca5c0a747882800626c50182bc3af29186f65ce4e17c7bd8e6828c068cd6");
        assert_eq!(inst.base_string(), "0f8e6c1e-1b7a-4d2c-9f3e-5a6b7c8d9e0f.zykt5WDZyzJcnRJVrrshttD5IxGAPnEQ0D9I8p6q3mY=");
    }
}
