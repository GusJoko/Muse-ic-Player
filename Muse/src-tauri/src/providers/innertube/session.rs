//! Shared InnerTube session bootstrap (`sw.js_data`), search circuit breaker,
//! and bounded in-memory TTL cache — modeled after Metrolist & ArchiveTune so
//! `WEB_REMIX` always carries a fresh browser-minted `visitorData`, live
//! `clientVersion`, authentic desktop headers, and avoids hammering `/search`
//! during temporary upstream cooldowns.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use reqwest::blocking::Client;
use serde_json::{Value, json};

pub const CHROME_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36";
pub const FALLBACK_WEB_REMIX_VERSION: &str = "1.20261213.16.00";
const SESSION_TTL: Duration = Duration::from_secs(30 * 60);
const SEARCH_COOLDOWN: Duration = Duration::from_secs(90);

#[derive(Debug, Clone)]
pub struct WebRemixSession {
    pub visitor_data: Option<String>,
    pub client_version: String,
    fetched_at: Instant,
}

static SESSION_CACHE: OnceLock<Mutex<Option<WebRemixSession>>> = OnceLock::new();
static PLAYER_VISITOR_CACHE: OnceLock<Mutex<Option<(String, Instant)>>> = OnceLock::new();
static SEARCH_COOLDOWN_UNTIL: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
static BOOTSTRAP_HTTP: OnceLock<Client> = OnceLock::new();

fn bootstrap_client() -> &'static Client {
    BOOTSTRAP_HTTP.get_or_init(|| {
        Client::builder()
            .timeout(Duration::from_secs(8))
            .user_agent(CHROME_UA)
            .build()
            .expect("bootstrap HTTP client")
    })
}

/// Returns a cached `(visitorData, live clientVersion)` bootstrapped from
/// `https://music.youtube.com/sw.js_data` (fallback: `/youtubei/v1/visitor_id`).
pub fn web_remix_session() -> WebRemixSession {
    let slot = SESSION_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = slot.lock()
        && let Some(ref cached) = *guard
        && cached.fetched_at.elapsed() < SESSION_TTL
    {
        return cached.clone();
    }

    let fresh = fetch_sw_js_session().unwrap_or_else(|| {
        let visitor = fetch_visitor_id_fallback();
        WebRemixSession {
            visitor_data: visitor,
            client_version: FALLBACK_WEB_REMIX_VERSION.to_string(),
            fetched_at: Instant::now(),
        }
    });

    if let Ok(mut guard) = slot.lock() {
        *guard = Some(fresh.clone());
    }
    fresh
}

/// Returns a short, non-PO-token-bound `visitorData` minted via `/youtubei/v1/visitor_id`
/// specifically for `/player` (`VISIONOS` / `IOS` / `ANDROID_VR`).
/// (`sw.js_data`'s 450-byte web visitor token triggers a `googlevideo.com` HTTP 403
/// on chunk 1 at byte `1_048_576` when passed to non-web player clients!)
pub fn player_visitor_data() -> Option<String> {
    let slot = PLAYER_VISITOR_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = slot.lock()
        && let Some((ref val, fetched_at)) = *guard
        && fetched_at.elapsed() < SESSION_TTL
    {
        return Some(val.clone());
    }
    let live_ver = web_remix_session().client_version;
    let fresh = fetch_visitor_id_with_version(&live_ver)?;
    if let Ok(mut guard) = slot.lock() {
        *guard = Some((fresh.clone(), Instant::now()));
    }
    Some(fresh)
}

/// Clears only the `/player` visitor token on stream failure.
pub fn invalidate_player_visitor() {
    if let Some(slot) = PLAYER_VISITOR_CACHE.get()
        && let Ok(mut guard) = slot.lock()
    {
        *guard = None;
    }
}

/// Clears cached `visitorData` so the next call mints a fresh session.
pub fn invalidate_session() {
    if let Some(slot) = SESSION_CACHE.get()
        && let Ok(mut guard) = slot.lock()
    {
        *guard = None;
    }
}

/// Records an upstream `/search` HTTP 403/429 and starts a short cooldown so we
/// stop extending the IP rate limit and immediately route searches to fallback endpoints.
pub fn note_search_rate_limited() {
    invalidate_session();
    let slot = SEARCH_COOLDOWN_UNTIL.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = slot.lock() {
        *guard = Some(Instant::now() + SEARCH_COOLDOWN);
    }
}

/// Clears the `/search` cooldown after a successful response.
pub fn clear_search_cooldown() {
    if let Some(slot) = SEARCH_COOLDOWN_UNTIL.get()
        && let Ok(mut guard) = slot.lock()
    {
        *guard = None;
    }
}

/// Returns `true` while `/search` is in its post-403 cooldown window.
pub fn is_search_cooling_down() -> bool {
    let Some(slot) = SEARCH_COOLDOWN_UNTIL.get() else {
        return false;
    };
    if let Ok(mut guard) = slot.lock()
        && let Some(until) = *guard
    {
        if Instant::now() < until {
            return true;
        }
        *guard = None;
    }
    false
}

/// Parses `visitorData` and live `WEB_REMIX` `clientVersion` from `sw.js_data` text.
pub fn parse_sw_js_data(raw: &str) -> (Option<String>, Option<String>) {
    let trimmed = raw.trim_start();
    let json_text = trimmed.strip_prefix(")]}'").unwrap_or(trimmed).trim_start();

    let visitor = serde_json::from_str::<Value>(json_text).ok().and_then(|v| {
        v.get(0)?
            .get(2)?
            .get(0)?
            .get(0)?
            .get(13)?
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    });

    let version = extract_web_remix_version(json_text);
    (visitor, version)
}

/// Finds a `1.202YYYYY.MM.DD` WEB_REMIX client version string without pulling in regex.
fn extract_web_remix_version(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let needle = b"1.202";
    let mut pos = 0usize;
    while pos + 16 <= bytes.len() {
        let Some(rel) = text[pos..].find("1.202") else {
            break;
        };
        let i = pos + rel;
        if i + 16 <= bytes.len() {
            let cand = &bytes[i..i + 16];
            // Format: 1.202XXXXX.XX.XX (16 ASCII bytes: 1 . 8-digits . 2-digits . 2-digits)
            let ok = cand[0] == b'1'
                && cand[1] == b'.'
                && cand[2..10].iter().all(u8::is_ascii_digit)
                && cand[10] == b'.'
                && cand[11..13].iter().all(u8::is_ascii_digit)
                && cand[13] == b'.'
                && cand[14..16].iter().all(u8::is_ascii_digit);
            if ok && let Ok(s) = std::str::from_utf8(cand) {
                return Some(s.to_string());
            }
        }
        pos = i + needle.len();
    }
    None
}

fn fetch_sw_js_session() -> Option<WebRemixSession> {
    let resp = bootstrap_client()
        .get("https://music.youtube.com/sw.js_data")
        .header("Accept", "*/*")
        .header("Accept-Language", "en-US,en;q=0.9")
        .header("Referer", "https://music.youtube.com/")
        .send()
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body = resp.text().ok()?;
    let (visitor, version) = parse_sw_js_data(&body);
    if visitor.is_none() && version.is_none() {
        return None;
    }
    Some(WebRemixSession {
        visitor_data: visitor,
        client_version: version.unwrap_or_else(|| FALLBACK_WEB_REMIX_VERSION.to_string()),
        fetched_at: Instant::now(),
    })
}

fn fetch_visitor_id_fallback() -> Option<String> {
    fetch_visitor_id_with_version(FALLBACK_WEB_REMIX_VERSION)
}

fn fetch_visitor_id_with_version(client_version: &str) -> Option<String> {
    let body = json!({
        "context": {
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": client_version,
                "hl": "en",
                "gl": "ID"
            }
        }
    });
    let resp = bootstrap_client()
        .post("https://music.youtube.com/youtubei/v1/visitor_id?prettyPrint=false")
        .header("Origin", "https://music.youtube.com")
        .header("X-Origin", "https://music.youtube.com")
        .header("Referer", "https://music.youtube.com/")
        .json(&body)
        .send()
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: Value = resp.json().ok()?;
    json.pointer("/responseContext/visitorData")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

/// Simple bounded in-memory TTL cache to avoid duplicate InnerTube calls when
/// navigating back/forth or re-typing queries (keeps RAM minimal).
pub struct TtlCache<V> {
    entries: Mutex<HashMap<String, (Instant, V)>>,
    ttl: Duration,
    max_entries: usize,
}

impl<V: Clone> TtlCache<V> {
    pub fn new(ttl: Duration, max_entries: usize) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            ttl,
            max_entries: max_entries.max(1),
        }
    }

    pub fn get(&self, key: &str) -> Option<V> {
        let mut guard = self.entries.lock().ok()?;
        let (stored_at, val) = guard.get(key)?;
        if stored_at.elapsed() >= self.ttl {
            guard.remove(key);
            return None;
        }
        Some(val.clone())
    }

    pub fn insert(&self, key: String, val: V) {
        let Ok(mut guard) = self.entries.lock() else {
            return;
        };
        let ttl = self.ttl;
        guard.retain(|_, (t, _)| t.elapsed() < ttl);
        if guard.len() >= self.max_entries
            && let Some(oldest_key) = guard
                .iter()
                .min_by_key(|(_, (t, _))| *t)
                .map(|(k, _)| k.clone())
        {
            guard.remove(&oldest_key);
        }
        guard.insert(key, (Instant::now(), val));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sw_js_data_visitor_and_live_version() {
        let raw = r#")]}'
[[null,null,[[[null,null,null,null,null,null,null,null,null,null,null,null,null,"CgtTestVisitor123%3D",null,null,null,"1.20261213.16.00"]]]]]"#;
        let (vis, ver) = parse_sw_js_data(raw);
        assert_eq!(vis.as_deref(), Some("CgtTestVisitor123%3D"));
        assert_eq!(ver.as_deref(), Some("1.20261213.16.00"));
    }

    #[test]
    fn ttl_cache_respects_max_entries() {
        let cache = TtlCache::new(Duration::from_secs(60), 2);
        cache.insert("a".into(), 1);
        cache.insert("b".into(), 2);
        cache.insert("c".into(), 3);
        assert_eq!(cache.get("c"), Some(3));
        assert!(cache.entries.lock().unwrap().len() <= 2);
    }
}
