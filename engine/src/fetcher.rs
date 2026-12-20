use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;

use reqwest::blocking::Client;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::redirect;

use crate::error::{EngineError, EngineResult};

pub const MAX_FEED_BYTES: u64 = 5 * 1024 * 1024;
pub const MAX_PAGE_BYTES: u64 = 2 * 1024 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
// Identifies the bot honestly while matching the "compatible" form that
// sites behind bot filters usually accept (a bare "Specula" agent was often
// refused when reading og:image from article pages).
const USER_AGENT: &str = concat!(
    "Mozilla/5.0 (compatible; Specula/",
    env!("CARGO_PKG_VERSION"),
    "; +https://github.com/zFusions/specula)"
);
// Discord's edge (Cloudflare) rejects the feed-reader UA above with
// 403 / code 40333; the API expects an honest bot agent instead.
const DISCORD_USER_AGENT: &str = concat!(
    "DiscordBot (https://github.com/zFusions/specula, ",
    env!("CARGO_PKG_VERSION"),
    ")"
);

#[derive(Debug)]
pub enum FetchResult {
    NotModified,
    Body(FetchedBody),
}

#[derive(Debug)]
pub struct FetchedBody {
    pub bytes: Vec<u8>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    /// Charset declared by Content-Type, if any (e.g. "utf-8", "windows-1252").
    pub charset: Option<String>,
}

/// SSRF guard: resolves the hostname at connection time (every connection and
/// every redirect passes through this resolver) and refuses non-public IPs.
/// This closes the DNS-rebinding window: the IPs returned here are the IPs
/// actually dialed.
struct SafeResolve {
    allow_private: bool,
}

impl Resolve for SafeResolve {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_string();
        let allow_private = self.allow_private;
        Box::pin(async move {
            // System DNS resolution. Performed inline: lookups are typically
            // sub-millisecond cached and feed volume is low.
            let addrs: Vec<SocketAddr> = (host.as_str(), 0)
                .to_socket_addrs()
                .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)?
                .collect();
            let public: Vec<SocketAddr> = addrs
                .into_iter()
                .filter(|a| allow_private || is_public_ip(a.ip()))
                .collect();
            if public.is_empty() {
                return Err(Box::new(EngineError::BlockedUrl {
                    url: host.clone(),
                    reason: "host resolves only to non-public addresses".to_string(),
                })
                    as Box<dyn std::error::Error + Send + Sync>);
            }
            Ok(Box::new(public.into_iter()) as Addrs)
        })
    }
}

/// Conservative public-IP check. Anything not provably public is refused.
pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_ipv4(v4),
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_public_ipv4(mapped);
            }
            let seg = v6.segments();
            // Transition mechanisms embed an IPv4 address — evaluate the
            // embedded address instead of trusting the v6 wrapper.
            // NAT64 64:ff9b::/32: only the well-known /96 layout is decodable;
            // local-use prefixes (/48-/64) are refused outright.
            if seg[0] == 0x0064 && seg[1] == 0xff9b {
                if seg[2..6] == [0; 4] {
                    let embedded = Ipv4Addr::new(
                        (seg[6] >> 8) as u8,
                        seg[6] as u8,
                        (seg[7] >> 8) as u8,
                        seg[7] as u8,
                    );
                    return is_public_ipv4(embedded);
                }
                return false;
            }
            // 6to4 2002::/16: IPv4 in bits 16..48.
            if seg[0] == 0x2002 {
                let embedded = Ipv4Addr::new(
                    (seg[1] >> 8) as u8,
                    seg[1] as u8,
                    (seg[2] >> 8) as u8,
                    seg[2] as u8,
                );
                return is_public_ipv4(embedded);
            }
            // Deprecated IPv4-compatible ::a.b.c.d (e.g. ::7f00:1): decode.
            if seg[0..6] == [0; 6] && !(seg[6] == 0 && seg[7] <= 1) {
                let embedded = Ipv4Addr::new(
                    (seg[6] >> 8) as u8,
                    seg[6] as u8,
                    (seg[7] >> 8) as u8,
                    seg[7] as u8,
                );
                return is_public_ipv4(embedded);
            }
            // 2001:2::/48 benchmarking.
            if seg[0] == 0x2001 && seg[1] == 0x0002 && seg[2] == 0 {
                return false;
            }
            // Teredo 2001::/32 tunnels to a client IPv4 (obfuscated) — refuse
            // outright rather than trying to decode it.
            if seg[0] == 0x2001 && seg[1] == 0x0000 {
                return false;
            }
            !(v6.is_loopback()
                || v6.is_unspecified()
                || (v6.segments()[0] & 0xfe00) == 0xfc00 // fc00::/7 unique local
                || (v6.segments()[0] & 0xffc0) == 0xfe80 // fe80::/10 link-local
                || (v6.segments()[0] & 0xffc0) == 0xfec0 // fec0::/10 site-local (deprecated)
                || (v6.segments()[0] & 0xff00) == 0xff00 // ff00::/8 multicast
                || v6.segments()[0] == 0x2001 && v6.segments()[1] == 0x0db8) // doc range
        }
    }
}

fn is_public_ipv4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    !(ip.is_loopback()                       // 127/8
        || ip.is_private()                   // 10/8, 172.16/12, 192.168/16
        || ip.is_link_local()                // 169.254/16
        || ip.is_multicast()                 // 224/4
        || ip.is_broadcast()                 // 255.255.255.255
        || ip.is_unspecified()               // 0.0.0.0
        || o[0] == 0                         // 0/8
        || o[0] == 100 && (o[1] & 0xc0) == 64 // 100.64/10 CGNAT
        || o[0] == 192 && o[1] == 0 && o[2] == 0 // 192.0.0/24
        || o[0] == 192 && o[1] == 0 && o[2] == 2 // TEST-NET-1
        || o[0] == 192 && o[1] == 88 && o[2] == 99 // 6to4 relay anycast
        || o[0] == 198 && (o[1] & 0xfe) == 18 // 198.18/15 benchmark
        || o[0] == 198 && o[1] == 51 && o[2] == 100 // TEST-NET-2
        || o[0] == 203 && o[1] == 0 && o[2] == 113 // TEST-NET-3
        || o[0] >= 240) // 240/4 reserved
}

/// Shared HTTP client with the SSRF guard. `allow_private` must only be true
/// for local development/tests — never enabled by the application UI.
pub struct HttpClient {
    inner: Client,
    allow_private: bool,
}

impl HttpClient {
    pub fn new(allow_private: bool) -> EngineResult<Self> {
        let allow_private_redirects = allow_private;
        let inner = Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .redirect(redirect::Policy::custom(move |attempt| {
                // Never follow a redirect that downgrades to a scheme the
                // initial check_url would have rejected.
                let scheme_ok = attempt.url().scheme() == "https"
                    || (allow_private_redirects && attempt.url().scheme() == "http");
                // An IP-literal host never goes through the DNS resolver
                // guard, so a redirect to https://192.168.1.1/ must be
                // checked here.
                let host_ok = allow_private_redirects
                    || match attempt.url().host() {
                        Some(url::Host::Ipv4(ip)) => is_public_ip(IpAddr::V4(ip)),
                        Some(url::Host::Ipv6(ip)) => is_public_ip(IpAddr::V6(ip)),
                        Some(url::Host::Domain(d)) => {
                            let d = d.trim_end_matches('.').to_ascii_lowercase();
                            d != "localhost" && !d.ends_with(".localhost")
                        }
                        None => false,
                    };
                if scheme_ok && host_ok && attempt.previous().len() < 5 {
                    attempt.follow()
                } else {
                    attempt.stop()
                }
            }))
            .dns_resolver(Arc::new(SafeResolve { allow_private }))
            // A system/env proxy would resolve the target itself and bypass
            // the resolver guard above.
            .no_proxy()
            .build()?;
        Ok(Self {
            inner,
            allow_private,
        })
    }

    /// Fetch a feed with conditional headers. 304 → `FetchResult::NotModified`.
    pub fn fetch_feed(
        &self,
        url: &str,
        etag: Option<&str>,
        last_modified: Option<&str>,
    ) -> EngineResult<FetchResult> {
        self.check_url(url)?;
        let mut req = self.inner.get(url);
        if let Some(e) = etag {
            req = req.header(reqwest::header::IF_NONE_MATCH, e);
        }
        if let Some(lm) = last_modified {
            req = req.header(reqwest::header::IF_MODIFIED_SINCE, lm);
        }
        let resp = req.send()?;
        let status = resp.status();
        if status == reqwest::StatusCode::NOT_MODIFIED {
            return Ok(FetchResult::NotModified);
        }
        if !status.is_success() {
            return Err(EngineError::FetchStatus {
                status: status.as_u16(),
                url: url.to_string(),
            });
        }
        let body = self.read_bounded(resp, MAX_FEED_BYTES)?;
        Ok(FetchResult::Body(body))
    }

    /// Authenticated JSON request (Discord API). `bearer` is sent as
    /// `Authorization: Bot <token>` — the token is never logged.
    pub fn request_json(
        &self,
        method: &str,
        url: &str,
        body: Option<&serde_json::Value>,
        bearer: Option<&str>,
    ) -> EngineResult<reqwest::blocking::Response> {
        self.check_url(url)?;
        let mut req = match method {
            "GET" => self.inner.get(url),
            "POST" => self.inner.post(url),
            "PUT" => self.inner.put(url),
            "PATCH" => self.inner.patch(url),
            "DELETE" => self.inner.delete(url),
            other => return Err(EngineError::Other(format!("unsupported method {other}"))),
        };
        if let Some(token) = bearer {
            // Discord expects `Authorization: Bot <token>` — not Bearer auth.
            req = req.header(reqwest::header::AUTHORIZATION, format!("Bot {token}"));
        }
        if is_discord_url(url) {
            req = req.header(reqwest::header::USER_AGENT, DISCORD_USER_AGENT);
        }
        if let Some(b) = body {
            req = req.json(b);
        }
        Ok(req.send()?)
    }

    /// Same as [`request_json`] but with a per-request timeout override —
    /// LLM calls need far longer than the feed-fetch budget.
    pub fn request_json_timeout(
        &self,
        method: &str,
        url: &str,
        body: Option<&serde_json::Value>,
        bearer: Option<&str>,
        timeout: std::time::Duration,
    ) -> EngineResult<reqwest::blocking::Response> {
        self.check_url(url)?;
        let mut req = match method {
            "GET" => self.inner.get(url),
            "POST" => self.inner.post(url),
            "PUT" => self.inner.put(url),
            "PATCH" => self.inner.patch(url),
            "DELETE" => self.inner.delete(url),
            other => return Err(EngineError::Other(format!("unsupported method {other}"))),
        };
        if let Some(token) = bearer {
            req = req.header(reqwest::header::AUTHORIZATION, format!("Bot {token}"));
        }
        if let Some(b) = body {
            req = req.json(b);
        }
        Ok(req.timeout(timeout).send()?)
    }

    /// POST JSON with `Authorization: Bearer <token>` and a custom timeout
    /// (OpenAI-compatible LLM endpoints such as GitHub Models).
    pub fn post_json_bearer(
        &self,
        url: &str,
        body: &serde_json::Value,
        bearer: Option<&str>,
        timeout: std::time::Duration,
    ) -> EngineResult<reqwest::blocking::Response> {
        self.check_url(url)?;
        let mut req = self
            .inner
            .post(url)
            .header(reqwest::header::ACCEPT, "application/json")
            .json(body);
        if let Some(token) = bearer.filter(|t| !t.is_empty()) {
            req = req.header(reqwest::header::AUTHORIZATION, format!("Bearer {token}"));
        }
        Ok(req.timeout(timeout).send()?)
    }

    /// POST JSON to an arbitrary URL (Discord webhooks). `bearer` unused for
    /// webhooks but kept for symmetry.
    pub fn post_json_raw(
        &self,
        url: &str,
        body: &serde_json::Value,
        bearer: Option<&str>,
    ) -> EngineResult<reqwest::blocking::Response> {
        self.check_url(url)?;
        let mut req = self.inner.post(url).json(body);
        if is_discord_url(url) {
            req = req.header(reqwest::header::USER_AGENT, DISCORD_USER_AGENT);
        }
        if let Some(token) = bearer {
            req = req.header(reqwest::header::AUTHORIZATION, token);
        }
        Ok(req.send()?)
    }

    /// Fetch arbitrary bytes (og:image, catalog files). Scheme-checked like feeds.
    pub fn fetch_bytes(&self, url: &str, max_bytes: u64) -> EngineResult<Vec<u8>> {
        self.check_url(url)?;
        let resp = self.inner.get(url).send()?;
        if !resp.status().is_success() {
            return Err(EngineError::Other(format!(
                "GET {url} returned {}",
                resp.status()
            )));
        }
        Ok(self.read_bounded(resp, max_bytes)?.bytes)
    }

    /// Scheme + SSRF pre-check. The custom resolver re-validates at connect
    /// time (DNS-rebinding safe); this pre-check exists for clear errors.
    fn check_url(&self, url: &str) -> EngineResult<()> {
        let parsed = url::Url::parse(url).map_err(|e| EngineError::BlockedUrl {
            url: url.to_string(),
            reason: format!("invalid URL: {e}"),
        })?;
        match parsed.scheme() {
            "https" => {}
            "http" if self.allow_private => {}
            "http" => {
                return Err(EngineError::BlockedUrl {
                    url: url.to_string(),
                    reason: "plain http only allowed for local testing".to_string(),
                })
            }
            other => {
                return Err(EngineError::BlockedUrl {
                    url: url.to_string(),
                    reason: format!("scheme {other:?} not allowed"),
                })
            }
        }
        if self.allow_private {
            return Ok(());
        }
        let Some(host) = parsed.host_str() else {
            return Ok(());
        };
        // IP literal?
        if let Ok(ip) = host
            .trim_start_matches('[')
            .trim_end_matches(']')
            .parse::<IpAddr>()
        {
            if !is_public_ip(ip) {
                return Err(EngineError::BlockedUrl {
                    url: url.to_string(),
                    reason: format!("{ip} is not a public address"),
                });
            }
            return Ok(());
        }
        // Hostname: pre-resolve for a clear error. The connect-time resolver
        // remains the authoritative guard.
        if let Ok(addrs) = (host, 0).to_socket_addrs() {
            let ips: Vec<IpAddr> = addrs.map(|a| a.ip()).collect();
            if !ips.is_empty() && ips.iter().all(|ip| !is_public_ip(*ip)) {
                return Err(EngineError::BlockedUrl {
                    url: url.to_string(),
                    reason: "host resolves only to non-public addresses".to_string(),
                });
            }
        }
        Ok(())
    }

    fn read_bounded(
        &self,
        resp: reqwest::blocking::Response,
        max_bytes: u64,
    ) -> EngineResult<FetchedBody> {
        if let Some(len) = resp.content_length() {
            if len > max_bytes {
                return Err(EngineError::BlockedUrl {
                    url: resp.url().to_string(),
                    reason: format!("response too large ({len} bytes)"),
                });
            }
        }
        let etag = resp
            .headers()
            .get(reqwest::header::ETAG)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let last_modified = resp
            .headers()
            .get(reqwest::header::LAST_MODIFIED)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let charset = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .and_then(charset_from_content_type);
        let final_url = resp.url().to_string();

        let mut limited = resp.take(max_bytes + 1);
        let mut buf = Vec::new();
        limited.read_to_end(&mut buf)?;
        if buf.len() as u64 > max_bytes {
            return Err(EngineError::BlockedUrl {
                url: final_url,
                reason: format!("response exceeded {max_bytes} bytes"),
            });
        }
        Ok(FetchedBody {
            bytes: buf,
            etag,
            last_modified,
            charset,
        })
    }
}

/// Discord hosts (api, webhooks, canary/ptb) get the bot UA — Cloudflare
/// blocks the feed-reader UA there with 40333.
fn is_discord_url(url: &str) -> bool {
    let Ok(u) = url::Url::parse(url) else {
        return false;
    };
    matches!(
        u.host_str(),
        Some("discord.com" | "discordapp.com" | "ptb.discord.com" | "canary.discord.com")
    )
}

/// Decode bytes to a UTF-8 string. Charset precedence: HTTP Content-Type
/// charset → XML declaration `encoding=` → UTF-8.
pub fn decode_text(bytes: &[u8], charset: Option<&str>) -> String {
    let label = charset
        .map(str::to_string)
        .or_else(|| sniff_xml_encoding(bytes))
        .or_else(|| sniff_bom_encoding(bytes));
    let encoding = label
        .as_deref()
        .and_then(|c| encoding_rs::Encoding::for_label(c.as_bytes()))
        .unwrap_or(encoding_rs::UTF_8);
    let (text, _, _) = encoding.decode(bytes);
    text.into_owned()
}

/// `<?xml version="1.0" encoding="ISO-8859-1"?>` sniffing (first 300 bytes).
fn sniff_xml_encoding(bytes: &[u8]) -> Option<String> {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(300)]);
    let lower = head.to_ascii_lowercase();
    let pos = lower.find("encoding")?;
    let rest = &head[pos + "encoding".len()..];
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('=')?.trim_start();
    let quote = rest.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let end = rest[1..].find(quote)?;
    Some(rest[1..1 + end].to_string())
}

fn sniff_bom_encoding(bytes: &[u8]) -> Option<String> {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        Some("utf-16le".into())
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        Some("utf-16be".into())
    } else {
        None
    }
}

fn charset_from_content_type(content_type: &str) -> Option<String> {
    for part in content_type.split(';') {
        let part = part.trim();
        if let Some(value) = part.strip_prefix("charset=") {
            return Some(value.trim().trim_matches('"').to_ascii_lowercase());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_ips_blocked() {
        for ip in [
            "127.0.0.1",
            "10.0.0.1",
            "172.16.5.4",
            "192.168.1.1",
            "169.254.1.1",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fc00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
            // NAT64 embedding 127.0.0.1
            "64:ff9b::7f00:1",
            // 6to4 embedding 127.0.0.1 (2002:7f00:1::)
            "2002:7f00:1::1",
            // Teredo
            "2001:0000:4136:e378:8000:63bf:3fff:fdd2",
        ] {
            assert!(!is_public_ip(ip.parse().unwrap()), "{ip} should be blocked");
        }
    }

    #[test]
    fn public_ips_allowed() {
        for ip in [
            "8.8.8.8",
            "1.1.1.1",
            "93.184.216.34",
            "2606:4700:4700::1111",
        ] {
            assert!(is_public_ip(ip.parse().unwrap()), "{ip} should be allowed");
        }
    }
}
