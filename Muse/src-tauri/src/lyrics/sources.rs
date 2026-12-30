//! One fetch function per live source, over a single blocking HTTP client.
//!
//! Every source reports `Result<Parsed, Miss>`: `Err(Miss::Answered)` is a real
//! miss (HTTP error, empty or malformed body, failed match), `Err(Miss::Unreachable)`
//! is a transport failure or an expired deadline. The chain uses the difference to
//! pick the 3-day or 1-hour retry window.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::model::{LyricsLine, LyricsStatus};
use super::parse::{parse_lrc, parse_lyrics_plus, parse_plain, parse_qrc, parse_ttml};
use super::{catalog, youtube};

/// What the caller knows about the track being looked up.
#[derive(Debug, Clone, Default)]
pub struct Query {
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
}

/// A normalized lyric result: how good it is, plus the lines.
#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    pub status: LyricsStatus,
    pub lines: Vec<LyricsLine>,
}

/// Why a fetch produced no lyrics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Miss {
    /// The host answered: HTTP error, empty or unparseable body, or no hit that
    /// passed the matching rule.
    Answered,
    /// No answer at all: transport error or the lookup deadline passed.
    Unreachable,
}

pub type Fetched = Result<Parsed, Miss>;

/// Shared blocking client. Built once; 4 s per request, no cookies, our UA.
pub fn client() -> &'static reqwest::blocking::Client {
    static CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(4))
            .user_agent("Muse/0.1.0 (desktop music player)")
            .build()
            .expect("HTTP client")
    })
}

/// GET a body as text. `Err(Unreachable)` when the deadline passed or the
/// request failed; `Err(Answered)` on a non-2xx status.
fn get_text(url: &str, deadline: Instant) -> Result<String, Miss> {
    if Instant::now() >= deadline {
        return Err(Miss::Unreachable);
    }
    let response = client().get(url).send().map_err(|_| Miss::Unreachable)?;
    if !response.status().is_success() {
        return Err(Miss::Answered);
    }
    response.text().map_err(|_| Miss::Unreachable)
}

fn get_json(url: &str, deadline: Instant) -> Result<Value, Miss> {
    let body = get_text(url, deadline)?;
    if body.is_empty() {
        return Err(Miss::Answered);
    }
    serde_json::from_str(&body).map_err(|_| Miss::Answered)
}

fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            b' ' => out.push_str("%20"),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// Lowercase, drop bracketed noise and `- suffix` tails, fold accents, collapse.
pub fn normalize_title(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut depth = 0usize;
    for ch in raw.chars() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(fold_accents(ch)),
            _ => {}
        }
    }
    let out = match out.split_once(" - ") {
        Some((head, _)) => head.to_string(),
        None => out,
    };
    out.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn fold_accents(ch: char) -> char {
    match ch {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => 'a',
        'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => 'i',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => 'u',
        'ç' | 'Ç' => 'c',
        'ñ' | 'Ñ' => 'n',
        other => other,
    }
}

/// Both sides normalized and non-empty and equal.
pub fn titles_match(a: &str, b: &str) -> bool {
    let left = normalize_title(a);
    let right = normalize_title(b);
    !left.is_empty() && left == right
}

/// Duration gate: 3 s either way.
pub fn duration_close(a: u64, b: u64) -> bool {
    a.abs_diff(b) <= 3_000
}

fn seconds(duration_ms: Option<u64>) -> Option<u64> {
    duration_ms.map(|ms| ms / 1_000)
}

fn query_string(query: &Query) -> String {
    let mut parts = vec![format!("s={}", encode(&query.title))];
    if let Some(artist) = &query.artist {
        parts.push(format!("a={}", encode(artist)));
    }
    if let Some(album) = &query.album {
        parts.push(format!("al={}", encode(album)));
    }
    if let Some(duration) = seconds(query.duration_ms) {
        parts.push(format!("d={duration}"));
    }
    parts.join("&")
}

/// The nine live sources. Unknown or unavailable ids are a real miss, never a
/// network failure, so they can never trigger the 1-hour retry window.
pub fn fetch(id: &str, query: &Query, deadline: Instant) -> Fetched {
    let source = catalog::by_id(id);
    if !source.is_some_and(|source| source.available) {
        return Err(Miss::Answered);
    }
    match id {
        "lrclib" => fetch_lrclib(query, deadline),
        "betterlyrics" => fetch_betterlyrics(query, deadline),
        "betterlyrics-portato" => fetch_portato(query, deadline),
        "kugou" => fetch_kugou(query, deadline),
        "lrc-red" => fetch_lrc_red(query, deadline),
        "binilyrics" => fetch_binilyrics(query, deadline),
        "lyricsplus" => fetch_lyrics_plus(query, deadline),
        "unison" => fetch_unison(query, deadline),
        "youtube-music" => youtube::fetch(query, deadline),
        _ => Err(Miss::Answered),
    }
}

fn ttml_result(body: &str) -> Fetched {
    let lines = parse_ttml(body);
    if lines.is_empty() {
        return Err(Miss::Answered);
    }
    Ok(Parsed {
        status: LyricsStatus::Synced,
        lines,
    })
}

fn fetch_lrclib(query: &Query, deadline: Instant) -> Fetched {
    let artist = query.artist.as_deref().unwrap_or("");
    let mut url = format!(
        "https://lrclib.net/api/get?track_name={}&artist_name={}",
        encode(&query.title),
        encode(artist)
    );
    if let Some(album) = &query.album {
        url.push_str(&format!("&album_name={}", encode(album)));
    }
    if let Some(duration) = seconds(query.duration_ms) {
        url.push_str(&format!("&duration={duration}"));
    }
    match get_json(&url, deadline) {
        Ok(value) => {
            if let Some(parsed) = lrclib_entry(&value) {
                return Ok(parsed);
            }
        }
        Err(Miss::Answered) => {}
        Err(Miss::Unreachable) => return Err(Miss::Unreachable),
    }

    // Exact lookup missed: search by title + artist, then apply the matching rule.
    let search = format!(
        "https://lrclib.net/api/search?track_name={}&artist_name={}",
        encode(&query.title),
        encode(artist)
    );
    let value = get_json(&search, deadline)?;
    let items = value.as_array().ok_or(Miss::Answered)?;
    let mut best: Option<(u64, Parsed)> = None;
    for item in items {
        let Some(track_name) = item.get("trackName").and_then(Value::as_str) else {
            continue;
        };
        if !titles_match(&query.title, track_name) {
            continue;
        }
        let item_duration = item
            .get("duration")
            .and_then(Value::as_f64)
            .map(|s| (s * 1_000.0) as u64);
        let distance = match (query.duration_ms, item_duration) {
            (Some(want), Some(got)) if duration_close(want, got) => want.abs_diff(got),
            (Some(_), Some(_)) => continue,
            _ => 0,
        };
        let Some(parsed) = lrclib_entry(item) else {
            continue;
        };
        if best
            .as_ref()
            .is_none_or(|(best_distance, _)| distance < *best_distance)
        {
            best = Some((distance, parsed));
        }
    }
    best.map(|(_, parsed)| parsed).ok_or(Miss::Answered)
}

fn lrclib_entry(value: &Value) -> Option<Parsed> {
    if let Some(synced) = value.get("syncedLyrics").and_then(Value::as_str) {
        let lines = parse_lrc(synced);
        if !lines.is_empty() {
            return Some(Parsed {
                status: LyricsStatus::Synced,
                lines,
            });
        }
    }
    let plain = value.get("plainLyrics").and_then(Value::as_str)?;
    let lines = parse_plain(plain);
    (!lines.is_empty()).then_some(Parsed {
        status: LyricsStatus::Plain,
        lines,
    })
}

/// GET JSON from the BetterLyrics host; retry its byte-identical mirror only
/// when the first host did not answer at all (never on a 401/404).
fn betterlyrics_json(path: &str, query: &Query, deadline: Instant) -> Result<Value, Miss> {
    let qs = query_string(query);
    let primary = format!("https://api.betterlyrics.org/{path}?{qs}");
    match get_json(&primary, deadline) {
        Err(Miss::Unreachable) => {
            let mirror = format!("https://lyrics-api.boidu.dev/{path}?{qs}");
            get_json(&mirror, deadline)
        }
        other => other,
    }
}

fn fetch_betterlyrics(query: &Query, deadline: Instant) -> Fetched {
    let value = betterlyrics_json("getLyrics", query, deadline)?;
    let body = value
        .get("ttml")
        .and_then(Value::as_str)
        .ok_or(Miss::Answered)?;
    ttml_result(body)
}

fn fetch_portato(query: &Query, deadline: Instant) -> Fetched {
    let value = betterlyrics_json("qq/getLyrics", query, deadline)?;
    let body = value
        .get("lyrics")
        .and_then(Value::as_str)
        .ok_or(Miss::Answered)?;
    let lines = parse_qrc(body);
    if lines.is_empty() {
        return Err(Miss::Answered);
    }
    Ok(Parsed {
        status: LyricsStatus::Synced,
        lines,
    })
}

fn fetch_kugou(query: &Query, deadline: Instant) -> Fetched {
    let value = betterlyrics_json("kugou/getLyrics", query, deadline)?;
    let body = value
        .get("lyrics")
        .and_then(Value::as_str)
        .ok_or(Miss::Answered)?;
    let lines = parse_lrc(body);
    if lines.is_empty() {
        return Err(Miss::Answered);
    }
    Ok(Parsed {
        status: LyricsStatus::Synced,
        lines,
    })
}

fn fetch_lrc_red(query: &Query, deadline: Instant) -> Fetched {
    let mut term = query.title.clone();
    if let Some(artist) = &query.artist {
        term.push(' ');
        term.push_str(artist);
    }
    let url = format!("https://lrc.red/search.json?q={}", encode(&term));
    let value = get_json(&url, deadline)?;
    let isrc = pick_lrc_red_hit(&value, query).ok_or(Miss::Answered)?;
    let ttml_url = format!("https://lrc.red/s/{isrc}.ttml");
    let body = get_text(&ttml_url, deadline)?;
    ttml_result(&body)
}

/// Nearest-duration hit whose title and duration both pass the matching rule.
fn pick_lrc_red_hit(value: &Value, query: &Query) -> Option<String> {
    let hits = value.get("hits")?.as_array()?;
    let mut best: Option<(u64, String)> = None;
    for hit in hits {
        let Some(title) = hit.get("title").and_then(Value::as_str) else {
            continue;
        };
        if !titles_match(&query.title, title) {
            continue;
        }
        let duration = hit
            .get("duration")
            .and_then(Value::as_f64)
            .map(|s| (s * 1_000.0) as u64);
        let distance = match (query.duration_ms, duration) {
            (Some(want), Some(got)) if duration_close(want, got) => want.abs_diff(got),
            (Some(_), Some(_)) => continue,
            _ => 0,
        };
        let Some(isrc) = hit.get("isrc").and_then(Value::as_str) else {
            continue;
        };
        if best
            .as_ref()
            .is_none_or(|(best_distance, _)| distance < *best_distance)
        {
            best = Some((distance, isrc.to_string()));
        }
    }
    best.map(|(_, isrc)| isrc)
}

fn fetch_binilyrics(query: &Query, deadline: Instant) -> Fetched {
    let mut url = format!(
        "https://lyrics-api.binimum.org/?track={}",
        encode(&query.title)
    );
    if let Some(artist) = &query.artist {
        url.push_str(&format!("&artist={}", encode(artist)));
    }
    if let Some(album) = &query.album {
        url.push_str(&format!("&album={}", encode(album)));
    }
    if let Some(duration) = seconds(query.duration_ms) {
        url.push_str(&format!("&duration={duration}"));
    }
    let value = get_json(&url, deadline)?;
    let lyrics_url = pick_binilyrics_hit(&value, query).ok_or(Miss::Answered)?;
    let body = get_text(&lyrics_url, deadline)?;
    ttml_result(&body)
}

fn pick_binilyrics_hit(value: &Value, query: &Query) -> Option<String> {
    let results = value.get("results")?.as_array()?;
    let mut best: Option<(u64, String)> = None;
    for hit in results {
        let Some(title) = hit.get("track_name").and_then(Value::as_str) else {
            continue;
        };
        if !titles_match(&query.title, title) {
            continue;
        }
        let duration = hit
            .get("duration")
            .and_then(Value::as_f64)
            .map(|s| (s * 1_000.0) as u64);
        let distance = match (query.duration_ms, duration) {
            (Some(want), Some(got)) if duration_close(want, got) => want.abs_diff(got),
            (Some(_), Some(_)) => continue,
            _ => 0,
        };
        let Some(lyrics_url) = hit.get("lyricsUrl").and_then(Value::as_str) else {
            continue;
        };
        if best
            .as_ref()
            .is_none_or(|(best_distance, _)| distance < *best_distance)
        {
            best = Some((distance, lyrics_url.to_string()));
        }
    }
    best.map(|(_, url)| url)
}

fn fetch_lyrics_plus(query: &Query, deadline: Instant) -> Fetched {
    let mut url = format!(
        "https://lyricsplus.binimum.org/v2/lyrics/get?title={}&artist={}",
        encode(&query.title),
        encode(query.artist.as_deref().unwrap_or(""))
    );
    if let Some(duration) = seconds(query.duration_ms) {
        url.push_str(&format!("&duration={duration}"));
    }
    if let Some(album) = &query.album {
        url.push_str(&format!("&album={}", encode(album)));
    }
    let body = get_text(&url, deadline)?;
    let lines = parse_lyrics_plus(&body);
    if lines.is_empty() {
        return Err(Miss::Answered);
    }
    Ok(Parsed {
        status: LyricsStatus::Synced,
        lines,
    })
}

fn fetch_unison(query: &Query, deadline: Instant) -> Fetched {
    let mut qs = format!("song={}", encode(&query.title));
    if let Some(artist) = &query.artist {
        qs.push_str(&format!("&artist={}", encode(artist)));
    }
    if let Some(album) = &query.album {
        qs.push_str(&format!("&album={}", encode(album)));
    }
    if let Some(duration) = seconds(query.duration_ms) {
        qs.push_str(&format!("&duration={duration}"));
    }
    let primary = format!("https://unison.betterlyrics.org/lyrics?{qs}");
    let value = match get_json(&primary, deadline) {
        Err(Miss::Unreachable) => {
            let mirror = format!("https://unison.boidu.dev/lyrics?{qs}");
            get_json(&mirror, deadline)?
        }
        other => other?,
    };
    unison_body(&value).ok_or(Miss::Answered)
}

fn unison_body(value: &Value) -> Option<Parsed> {
    if value.get("success").and_then(Value::as_bool) != Some(true) {
        return None;
    }
    let body = value.get("data")?.get("lyrics")?.as_str()?;
    ttml_result(body).ok().or_else(|| {
        let lines = parse_lrc(body);
        (!lines.is_empty()).then_some(Parsed {
            status: LyricsStatus::Synced,
            lines,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_normalization_strips_version_noise() {
        assert_eq!(normalize_title("Blinding Lights"), "blinding lights");
        assert_eq!(
            normalize_title("Blinding Lights (Remix)"),
            "blinding lights"
        );
        assert_eq!(normalize_title("Song [Live]"), "song");
        assert_eq!(normalize_title("Song - Remastered 2011"), "song");
        assert_eq!(normalize_title("Beyoncé  Song"), "beyonce song");
    }

    #[test]
    fn titles_match_only_on_the_core() {
        assert!(titles_match("Blinding Lights", "Blinding Lights (Remix)"));
        assert!(titles_match("Song", "song"));
        assert!(!titles_match("Blinding Lights", "Save Your Tears"));
        assert!(!titles_match("", "anything"));
    }

    #[test]
    fn duration_gate_allows_three_seconds() {
        assert!(duration_close(200_000, 203_000));
        assert!(duration_close(200_000, 197_000));
        assert!(!duration_close(200_000, 204_000));
    }

    #[test]
    fn unknown_and_unavailable_sources_are_answered_misses() {
        let query = Query {
            title: "X".into(),
            artist: None,
            album: None,
            duration_ms: None,
        };
        let deadline = Instant::now();
        assert_eq!(fetch("nope", &query, deadline), Err(Miss::Answered));
        assert_eq!(fetch("genius", &query, deadline), Err(Miss::Answered));
        assert_eq!(
            fetch("youtube-captions", &query, deadline),
            Err(Miss::Answered)
        );
    }

    #[test]
    fn picks_only_a_matching_hit_and_never_panics_on_a_malformed_one() {
        let query = Query {
            title: "Blinding Lights".into(),
            artist: Some("The Weeknd".into()),
            album: None,
            duration_ms: Some(200_000),
        };
        // First hit has no title: must be skipped, not abort the scan.
        let hits = serde_json::json!({
            "hits": [
                { "duration": 200.0, "isrc": "BAD000000000" },
                { "title": "Save Your Tears", "duration": 215.0, "isrc": "OTHER0000000" },
                { "title": "Blinding Lights", "duration": 204.0, "isrc": "FAR000000000" },
                { "title": "Blinding Lights (Remix)", "duration": 201.0, "isrc": "BEST00000000" }
            ]
        });
        assert_eq!(
            pick_lrc_red_hit(&hits, &query).as_deref(),
            Some("BEST00000000")
        );
    }
}
