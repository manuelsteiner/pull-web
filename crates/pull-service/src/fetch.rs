//! Downloads on behalf of a client (shop images, OAuth client metadata):
//! http(s) only, public addresses only (no home LAN, no loopback), few
//! redirects, a size cap enforced while reading.

use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    sync::OnceLock,
    time::Duration,
};

use crate::{Error, Result};

/// Whether an address is on the public internet.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public_v4(v4);
            }
            let s = v6.segments();
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00 // unique local
                || (s[0] & 0xffc0) == 0xfe80 // link local
                || (s[0] == 0x2001 && s[1] == 0x0db8) // documentation
                || (s[0] == 0x0064 && s[1] == 0xff9b)) // NAT64 (could reach v4 private)
        }
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || ip.is_multicast()
        || o[0] == 0
        || (o[0] == 100 && (o[1] & 0xc0) == 64) // shared (CGNAT, Tailscale)
        || (o[0] == 198 && (o[1] & 0xfe) == 18) // benchmarking
        || o[0] >= 240)
}

fn host_allowed(url: &reqwest::Url) -> bool {
    match url.host() {
        Some(url::Host::Ipv4(ip)) => is_public(IpAddr::V4(ip)),
        Some(url::Host::Ipv6(ip)) => is_public(IpAddr::V6(ip)),
        Some(url::Host::Domain(d)) => !d.eq_ignore_ascii_case("localhost") && !d.ends_with(".localhost"),
        None => false,
    }
}

/// DNS that only returns public addresses, so a name can't point us inward.
struct PublicOnly;

impl reqwest::dns::Resolve for PublicOnly {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_owned();
        Box::pin(async move {
            let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), 0)).await?.filter(|a| is_public(a.ip())).collect();
            if addrs.is_empty() {
                return Err("that address is not public".into());
            }
            Ok(Box::new(addrs.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

/// The public-addresses-only client (push services, downloads).
pub fn public() -> &'static reqwest::Client {
    client()
}

fn client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| {
        reqwest::Client::builder()
            .dns_resolver(std::sync::Arc::new(PublicOnly))
            .redirect(reqwest::redirect::Policy::custom(|a| {
                if a.previous().len() >= 3 {
                    a.error("too many redirects")
                } else if !matches!(a.url().scheme(), "http" | "https") || !host_allowed(a.url()) {
                    a.error("redirect to a disallowed address")
                } else {
                    a.follow()
                }
            }))
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(20))
            .user_agent("pull-web")
            .build()
            .expect("http client")
    })
}

/// A client for addresses the owner configured (an OIDC provider on the LAN
/// is fine): http(s) only, few redirects, timeouts.
pub fn trusted() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| {
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::limited(3))
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15))
            .user_agent("pull-web")
            .build()
            .expect("http client")
    })
}

/// Read a response body up to `max` bytes.
pub async fn body(mut res: reqwest::Response, max: usize) -> Result<Vec<u8>> {
    let mut body = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|e| Error::Invalid(format!("Download failed: {}", root_cause(&e))))? {
        body.extend_from_slice(&chunk);
        if body.len() > max {
            return Err(Error::Invalid("The answer was too large.".into()));
        }
    }
    Ok(body)
}

pub(crate) fn describe(e: &reqwest::Error) -> String {
    root_cause(e)
}

/// GET a URL; returns the body and its content type.
pub async fn get(url: &str, max_bytes: usize) -> Result<(Vec<u8>, Option<String>)> {
    let u = reqwest::Url::parse(url).map_err(|_| Error::Invalid("That isn't a valid URL.".into()))?;
    if !matches!(u.scheme(), "http" | "https") {
        return Err(Error::Invalid("Only http and https URLs can be fetched.".into()));
    }
    if !host_allowed(&u) {
        return Err(Error::Invalid("That address is not public.".into()));
    }
    let mut res = client().get(u).send().await.map_err(|e| Error::Invalid(format!("Download failed: {}", root_cause(&e))))?;
    if !res.status().is_success() {
        return Err(Error::Invalid(format!("Download failed: HTTP {}.", res.status().as_u16())));
    }
    if res.content_length().is_some_and(|n| n as usize > max_bytes) {
        return Err(Error::Invalid(format!("That file is larger than {} MB.", max_bytes / 1_000_000)));
    }
    let ct = res.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).map(str::to_owned);
    let mut body = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|e| Error::Invalid(format!("Download failed: {}", root_cause(&e))))? {
        body.extend_from_slice(&chunk);
        if body.len() > max_bytes {
            return Err(Error::Invalid(format!("That file is larger than {} MB.", max_bytes / 1_000_000)));
        }
    }
    Ok((body, ct))
}

fn root_cause(e: &dyn std::error::Error) -> String {
    let mut cur = e;
    while let Some(next) = cur.source() {
        cur = next;
    }
    cur.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_ranges_are_refused() {
        for a in ["127.0.0.1", "10.1.2.3", "192.168.100.11", "172.16.0.1", "169.254.1.1", "100.64.0.1", "0.0.0.0", "::1", "fd00::1", "fe80::1", "::ffff:192.168.1.1"] {
            assert!(!is_public(a.parse().unwrap()), "{a}");
        }
        for a in ["1.1.1.1", "93.184.215.14", "2606:4700::1111"] {
            assert!(is_public(a.parse().unwrap()), "{a}");
        }
    }

    #[tokio::test]
    async fn literal_private_addresses_are_refused_before_connecting() {
        for u in ["http://127.0.0.1:1/x.png", "http://localhost/x", "http://[::1]/", "file:///etc/passwd", "http://192.168.1.1/"] {
            assert!(matches!(get(u, 1000).await, Err(Error::Invalid(_))), "{u}");
        }
    }
}
