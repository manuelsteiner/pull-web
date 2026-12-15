//! Web Push (RFC 8030/8291/8292): notifications for the browser and the
//! Home Screen web app, on Android and on iPhone (iOS 16.4+, added to the
//! Home Screen). Result-only (docs/api.md, Q10): one notification when a
//! shot is saved. The VAPID key is made on first use and kept in settings.

use base64::Engine;
use pull_store::PushSubscription;
use web_push::{ContentEncoding, PartialVapidSignatureBuilder, SubscriptionInfo, Urgency, VapidSignatureBuilder, WebPushMessageBuilder};

use crate::{Error, Pull, Result, fetch};

fn b64u(b: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

/// What a notification shows.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Notice {
    pub title: String,
    pub body: String,
    /// Opened on tap (a path on this server).
    pub url: String,
    /// Same tag: a newer notice replaces the older one.
    pub tag: String,
}

impl Pull {
    async fn vapid(&self) -> Result<PartialVapidSignatureBuilder> {
        let key = match self.store().setting("vapid_private").await? {
            Some(k) => k,
            None => {
                let group = openssl::ec::EcGroup::from_curve_name(openssl::nid::Nid::X9_62_PRIME256V1).map_err(|e| Error::Internal(e.to_string()))?;
                let ec = openssl::ec::EcKey::generate(&group).map_err(|e| Error::Internal(e.to_string()))?;
                let raw = ec.private_key().to_vec_padded(32).map_err(|e| Error::Internal(e.to_string()))?;
                let k = b64u(&raw);
                self.store().set_setting("vapid_private", &k).await?;
                k
            }
        };
        VapidSignatureBuilder::from_base64_no_sub(&key).map_err(|e| Error::Internal(format!("vapid: {e}")))
    }

    /// The key browsers subscribe with (`applicationServerKey`).
    pub async fn push_public_key(&self) -> Result<String> {
        Ok(b64u(&self.vapid().await?.get_public_key()))
    }

    pub async fn push_subscribe(&self, endpoint: &str, p256dh: &str, auth: &str, name: &str) -> Result<PushSubscription> {
        let ok = url::Url::parse(endpoint).is_ok_and(|u| u.scheme() == "https" && u.host_str().is_some());
        if !ok && !self.0.push_any_endpoint.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(Error::Invalid("A push endpoint is an https URL.".into()));
        }
        if p256dh.len() > 200 || auth.len() > 100 || endpoint.len() > 2000 {
            return Err(Error::Invalid("That subscription is malformed.".into()));
        }
        let name: String = name.chars().take(60).collect();
        Ok(self.store().upsert_push(endpoint, p256dh, auth, &name).await?)
    }

    pub async fn push_subscriptions(&self) -> Result<Vec<PushSubscription>> {
        Ok(self.store().push_subscriptions().await?)
    }

    pub async fn push_unsubscribe(&self, id: &str) -> Result<()> {
        Ok(self.store().delete_push(id).await?)
    }

    pub async fn push_unsubscribe_endpoint(&self, endpoint: &str) -> Result<()> {
        Ok(self.store().delete_push_endpoint(endpoint).await?)
    }

    /// Tests only: send to any endpoint (a mock push service on localhost).
    pub fn push_allow_any_endpoint(&self) {
        self.0.push_any_endpoint.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// Send a notice to every subscription; returns how many took it.
    /// Gone subscriptions (404/410) are removed.
    pub async fn push_all(&self, n: &Notice) -> Result<usize> {
        let subs = self.store().push_subscriptions().await?;
        if subs.is_empty() {
            return Ok(0);
        }
        let vapid = self.vapid().await?;
        let payload = serde_json::to_vec(n).map_err(|e| Error::Internal(e.to_string()))?;
        let subject = match self.0.public_url.read().ok().and_then(|p| p.clone()) {
            Some(u) if u.starts_with("https://") => u,
            _ => "mailto:pull@example.invalid".to_owned(),
        };
        let mut sent = 0;
        for s in subs {
            let info = SubscriptionInfo::new(s.endpoint.as_str(), s.p256dh.as_str(), s.auth.as_str());
            let mut sig = vapid.clone().add_sub_info(&info);
            sig.add_claim("sub", subject.as_str());
            let built = sig.build().and_then(|sig| {
                let mut m = WebPushMessageBuilder::new(&info);
                m.set_payload(ContentEncoding::Aes128Gcm, &payload);
                m.set_vapid_signature(sig);
                m.set_ttl(4 * 3600);
                m.set_urgency(Urgency::Normal);
                m.build()
            });
            let msg = match built {
                Ok(m) => m,
                Err(e) => {
                    tracing::warn!("push {}: {e}", s.id);
                    self.store().push_sent(&s.id, false).await?;
                    continue;
                }
            };
            let req = web_push::request_builder::build_request::<Vec<u8>>(msg);
            let client = if self.0.push_any_endpoint.load(std::sync::atomic::Ordering::Relaxed) { fetch::trusted() } else { fetch::public() };
            let mut rb = client.post(req.uri().to_string());
            for (k, v) in req.headers() {
                rb = rb.header(k.as_str(), v.as_bytes());
            }
            match rb.body(req.into_body()).send().await {
                Ok(res) if res.status().is_success() => {
                    sent += 1;
                    self.store().push_sent(&s.id, true).await?;
                }
                Ok(res) if matches!(res.status().as_u16(), 404 | 410) => {
                    tracing::info!("push {}: gone, removed", s.id);
                    self.store().delete_push(&s.id).await?;
                }
                Ok(res) => {
                    tracing::warn!("push {}: HTTP {}", s.id, res.status());
                    self.store().push_sent(&s.id, false).await?;
                }
                Err(e) => {
                    tracing::warn!("push {}: {}", s.id, fetch::describe(&e));
                    self.store().push_sent(&s.id, false).await?;
                }
            }
        }
        Ok(sent)
    }

    /// The notice for a saved shot: "36.2 g · Hartume", "28.4 s · 1:2.0 · Kitchen".
    pub async fn shot_notice(&self, id: &str) -> Result<Notice> {
        let s = self.shot(id).await?;
        let weight = s.yield_dg.map(|y| format!("{}.{} g", y / 10, y % 10));
        let title = match (weight, s.bean_name.as_deref()) {
            (Some(w), Some(b)) => format!("{w} · {b}"),
            (Some(w), None) => w,
            (None, Some(b)) => format!("Shot · {b}"),
            (None, None) => "Shot saved".into(),
        };
        let mut body = vec![format!("{}.{} s", s.duration_ds / 10, s.duration_ds % 10)];
        if let (Some(y), Some(d)) = (s.yield_dg, s.dose_dg)
            && d > 0
        {
            body.push(format!("1:{:.1}", y as f64 / d as f64));
        }
        if let Some(n) = s.device_name.as_deref() {
            body.push(n.to_owned());
        }
        Ok(Notice { title, body: body.join(" · "), url: format!("/brews/{id}"), tag: "shot".into() })
    }

    /// Run forever: one notification per shot a hub saves. Shots the phone
    /// started aren't pushed (the phone was there).
    pub async fn push_shots(self) {
        let mut rx = self.subscribe();
        loop {
            match rx.recv().await {
                Ok(crate::Event::ShotCreated(id)) => {
                    let Ok(s) = self.shot(&id).await else { continue };
                    if s.source.as_deref() == Some("phone") {
                        continue;
                    }
                    match self.shot_notice(&id).await {
                        Ok(n) => {
                            if let Err(e) = self.push_all(&n).await {
                                tracing::warn!("push: {e}");
                            }
                        }
                        Err(e) => tracing::warn!("push: {e}"),
                    }
                }
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(_) => break,
            }
        }
    }
}
