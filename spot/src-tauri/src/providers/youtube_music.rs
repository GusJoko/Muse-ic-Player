//! YouTube Music (InnerTube) — search, home feed, metadata, deep link, and
//! personal-use transient streaming behind the off-by-default provider flag.

use super::http::{client, provider_error};
use super::model::{HomeChip, HomeFeed, HomeShelf, ProviderTrack};
use crate::error::{AppError, ErrorCode};
use reqwest::Url;
use serde_json::{Value, json};

// YouTube video IDs are 11 characters in practice; accept up to 20 as a safe superset.
const MAX_YT_VIDEO_ID_LEN: usize = 20;
const MAX_BROWSE_PARAMS_LEN: usize = 256;
const MAX_SHELF_ITEMS: usize = 16;
/// Primary and fallback playback clients (inspired by Metrolist's client order).
/// Combined with `visitorData` they return full-length unciphered audio streams.
const VISIONOS_CLIENT_VERSION: &str = "1.02.4";
const IOS_CLIENT_VERSION: &str = "20.10.4";
const ANDROID_VR_CLIENT_VERSION: &str = "1.61.48";

/// Returns `true` if the given string looks like a valid YouTube video ID.
pub fn valid_video_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_YT_VIDEO_ID_LEN
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[allow(dead_code)]
pub fn deep_link(track_id: &str) -> String {
    format!("https://music.youtube.com/watch?v={track_id}")
}

/// Validates thumbnail URLs so only HTTPS Google image hosts reach the UI.
fn validate_thumbnail_url(raw: &str) -> Option<String> {
    let url = Url::parse(raw).ok()?;
    if url.scheme() != "https" {
        return None;
    }
    let host = url.host_str()?;
    let allowed = host.ends_with(".googleusercontent.com")
        || host.ends_with(".ggpht.com")
        || host.ends_with(".ytimg.com");
    if allowed {
        Some(super::hd_thumbnail(raw))
    } else {
        None
    }
}

/// Fetches a short `/youtubei/v1/visitor_id` token dedicated to `/player` calls
/// (cached for 30 minutes). Using `sw.js_data`'s web visitor token on mobile/visionOS
/// `/player` clients causes `googlevideo.com` to reject ranges past 1 MiB with HTTP 403.
fn visitor_data() -> Result<String, AppError> {
    crate::providers::innertube::session::player_visitor_data()
        .ok_or_else(|| provider_error("YouTube Music did not return visitor data"))
}

fn invalidate_visitor_cache() {
    crate::providers::innertube::session::invalidate_player_visitor();
}

/// Resolved transient audio stream plus optional codec/bitrate/sample-rate metadata
/// reported directly by InnerTube's `adaptiveFormats`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedStream {
    pub url: String,
    pub bitrate: Option<u64>,
    pub sample_rate: Option<u32>,
    pub codec: Option<String>,
}

/// Resolves a YouTube Music track to a direct, transient audio stream URL.
/// Tries VISIONOS → IOS → ANDROID_VR in order (never stores audio or URLs).
#[cfg(test)]
pub fn stream_url(track_id: &str) -> Result<String, AppError> {
    stream_info(track_id).map(|s| s.url)
}

/// Resolves a YouTube Music track to a transient audio stream URL with audio spec metadata.
pub fn stream_info(track_id: &str) -> Result<ResolvedStream, AppError> {
    if !valid_video_id(track_id) {
        return Err(AppError::new(
            ErrorCode::InvalidProvider,
            "Invalid YouTube Music track id",
        ));
    }

    let visitor = visitor_data()?;
    let clients = [
        json!({
            "clientName": "VISIONOS",
            "clientVersion": VISIONOS_CLIENT_VERSION,
            "deviceMake": "Apple",
            "deviceModel": "RealityDevice14,1",
            "osName": "visionOS",
            "osVersion": "1.3.0.0O91",
            "hl": "en",
            "gl": "US",
            "visitorData": visitor
        }),
        json!({
            "clientName": "IOS",
            "clientVersion": IOS_CLIENT_VERSION,
            "deviceMake": "Apple",
            "deviceModel": "iPhone16,2",
            "osName": "iPhone",
            "osVersion": "18.3.2.22D82",
            "hl": "en",
            "gl": "US",
            "visitorData": visitor
        }),
        json!({
            "clientName": "ANDROID_VR",
            "clientVersion": ANDROID_VR_CLIENT_VERSION,
            "deviceMake": "Oculus",
            "deviceModel": "Quest 3",
            "androidSdkVersion": 32,
            "osName": "Android",
            "osVersion": "12L",
            "hl": "en",
            "gl": "US",
            "visitorData": visitor
        }),
    ];

    let mut last_error = provider_error("YouTube Music returned no playable audio");
    let mut hit_verification = false;
    for client_ctx in clients {
        let client_name = client_ctx
            .get("clientName")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_string();
        match fetch_player_stream_info(track_id, client_ctx)
            .and_then(|info| probe_stream_reachable(&info.url).map(|()| info))
        {
            Ok(info) => return Ok(info),
            Err(err) => {
                eprintln!("YouTube Music {client_name} failed: {}", err.message);
                if is_verification_reason(&err.message) {
                    hit_verification = true;
                }
                last_error = err;
            }
        }
    }
    if hit_verification {
        invalidate_visitor_cache();
        return Err(provider_error(
            "YouTube Music requires sign-in or verification to stream this track right now. Local playback still works.",
        ));
    }
    let lower = last_error.message.to_ascii_lowercase();
    if lower.contains("try again later") || lower.contains("not available") {
        invalidate_visitor_cache();
    }
    Err(friendly_playability_error(&last_error.message))
}

fn is_verification_reason(reason: &str) -> bool {
    let lower = reason.to_ascii_lowercase();
    lower.contains("not a bot")
        || lower.contains("confirm you're not")
        || lower.contains("sign in to confirm")
}

/// Converts upstream YouTube verification/sign-in errors into a clear, actionable
/// message without bypassing any access control or anti-bot gate.
fn friendly_playability_error(reason: &str) -> AppError {
    if is_verification_reason(reason) {
        provider_error(
            "YouTube Music requires sign-in or verification to stream this track right now. Local playback still works.",
        )
    } else {
        provider_error(reason)
    }
}

/// Verifies the selected CDN URL actually accepts range requests — probing both
/// byte `0` AND byte `1_048_576` (chunk 1) when the file is > 1 MiB — before
/// handing it to mpv, so a client returning a chunk-1-throttled HTTP 403 URL
/// falls through to the next client cleanly.
fn probe_stream_reachable(url: &str) -> Result<(), AppError> {
    let response = client()
        .get(url)
        .header(reqwest::header::RANGE, "bytes=0-0")
        .send()
        .map_err(|_| provider_error("YouTube Music stream could not be reached"))?;
    let status = response.status();
    if status == reqwest::StatusCode::FORBIDDEN {
        return Err(provider_error(
            "YouTube Music rejected this stream (HTTP 403). Local playback still works.",
        ));
    }
    if !status.is_success() {
        return Err(provider_error(format!(
            "YouTube Music stream returned HTTP {}",
            status.as_u16()
        )));
    }

    let total_len = response
        .headers()
        .get(reqwest::header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|cr| cr.rsplit_once('/').map(|(_, total)| total))
        .and_then(|t| t.parse::<u64>().ok())
        .unwrap_or(0);

    if total_len > 1_048_576 {
        let r2 = client()
            .get(url)
            .header(reqwest::header::RANGE, "bytes=1048576-1048576")
            .send()
            .map_err(|_| provider_error("YouTube Music stream could not be reached"))?;
        let s2 = r2.status();
        if s2 == reqwest::StatusCode::FORBIDDEN {
            return Err(provider_error(
                "YouTube Music rejected stream continuation (HTTP 403). Local playback still works.",
            ));
        }
        if !s2.is_success() {
            return Err(provider_error(format!(
                "YouTube Music stream returned HTTP {}",
                s2.as_u16()
            )));
        }
    }

    Ok(())
}

fn fetch_player_stream_info(track_id: &str, client_ctx: Value) -> Result<ResolvedStream, AppError> {
    let body = json!({
        "context": { "client": client_ctx },
        "videoId": track_id,
        "contentCheckOk": true,
        "racyCheckOk": true
    });

    let response = client()
        .post("https://music.youtube.com/youtubei/v1/player?prettyPrint=false")
        .header("Origin", "https://music.youtube.com")
        .header("Referer", "https://music.youtube.com/")
        .json(&body)
        .send()
        .map_err(|_| provider_error("YouTube Music playback request failed"))?;

    if !response.status().is_success() {
        return Err(provider_error("YouTube Music playback request failed"));
    }

    let json: Value = response
        .json()
        .map_err(|_| provider_error("YouTube Music playback response was invalid"))?;
    let status = json
        .pointer("/playabilityStatus/status")
        .and_then(Value::as_str);
    if status != Some("OK") {
        let reason = json
            .pointer("/playabilityStatus/reason")
            .and_then(Value::as_str)
            .unwrap_or("YouTube Music track is unavailable");
        return Err(provider_error(reason));
    }

    select_stream_info(&json)
}

#[cfg(test)]
fn select_stream_url(value: &Value) -> Result<String, AppError> {
    select_stream_info(value).map(|s| s.url)
}

/// Picks the highest-bitrate audio-only format; ties favor Opus over AAC.
/// Also preserves `bitrate` (bps), `audioSampleRate` (Hz), and codec label.
fn select_stream_info(value: &Value) -> Result<ResolvedStream, AppError> {
    let formats = value
        .pointer("/streamingData/adaptiveFormats")
        .and_then(Value::as_array)
        .ok_or_else(|| provider_error("YouTube Music returned no playable audio"))?;

    let mut best: Option<(u64, bool, ResolvedStream)> = None;
    for format in formats {
        let mime_type = format.get("mimeType").and_then(Value::as_str).unwrap_or("");
        if !mime_type.starts_with("audio/") {
            continue;
        }
        // InnerTube may hand out ciphered URLs; skip them instead of failing.
        let Some(url) = format.get("url").and_then(Value::as_str) else {
            continue;
        };
        if validate_stream_url(url).is_err() {
            continue;
        }
        let bitrate = format.get("bitrate").and_then(Value::as_u64).unwrap_or(0);
        let avg_bitrate = format
            .get("averageBitrate")
            .and_then(Value::as_u64)
            .filter(|b| *b > 0)
            .unwrap_or(bitrate);
        let sample_rate = format
            .get("audioSampleRate")
            .and_then(|v| {
                v.as_str()
                    .and_then(|s| s.parse::<u32>().ok())
                    .or_else(|| v.as_u64().and_then(|n| u32::try_from(n).ok()))
            })
            .filter(|sr| *sr > 0);
        let opus = mime_type.starts_with("audio/webm");
        if !opus && !mime_type.starts_with("audio/mp4") {
            continue;
        }
        let codec = if opus {
            Some("OPUS".to_string())
        } else {
            Some("AAC".to_string())
        };
        if best.as_ref().is_none_or(|(best_bitrate, best_opus, _)| {
            bitrate > *best_bitrate || (bitrate == *best_bitrate && opus && !best_opus)
        }) {
            best = Some((
                bitrate,
                opus,
                ResolvedStream {
                    url: url.to_string(),
                    bitrate: (avg_bitrate > 0).then_some(avg_bitrate),
                    sample_rate,
                    codec,
                },
            ));
        }
    }

    best.map(|(_, _, info)| info)
        .ok_or_else(|| provider_error("YouTube Music returned no playable audio"))
}

fn validate_stream_url(raw: &str) -> Result<(), AppError> {
    let url = Url::parse(raw)
        .map_err(|_| provider_error("YouTube Music returned an invalid stream address"))?;
    let host = url.host_str().unwrap_or("");
    if url.scheme() != "https" || (!host.ends_with(".googlevideo.com") && host != "googlevideo.com")
    {
        return Err(provider_error(
            "YouTube Music returned an unexpected stream address",
        ));
    }
    Ok(())
}

fn valid_browse_params(params: &str) -> bool {
    !params.is_empty()
        && params.len() <= MAX_BROWSE_PARAMS_LEN
        && params
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '=' | '%'))
}

fn browse_json(browse_id: &str, params: Option<&str>) -> Result<Value, AppError> {
    let sess = crate::providers::innertube::session::web_remix_session();
    let mut client_obj = json!({
        "clientName": "WEB_REMIX",
        "clientVersion": sess.client_version,
        "hl": "en",
        "gl": "ID"
    });
    if let Some(ref vd) = sess.visitor_data {
        client_obj["visitorData"] = Value::String(vd.clone());
    }
    let mut body = json!({
        "context": {
            "client": client_obj,
            "user": { "lockedSafetyMode": false }
        },
        "browseId": browse_id
    });
    if let Some(p) = params {
        body["params"] = Value::String(p.to_string());
    }

    let mut req = client()
        .post("https://music.youtube.com/youtubei/v1/browse?prettyPrint=false")
        .header(
            "User-Agent",
            crate::providers::innertube::session::CHROME_UA,
        )
        .header("Origin", "https://music.youtube.com")
        .header("X-Origin", "https://music.youtube.com")
        .header("Referer", "https://music.youtube.com/")
        .header("Accept-Language", "en-US,en;q=0.9")
        .header("X-YouTube-Client-Name", "67")
        .header("X-YouTube-Client-Version", &sess.client_version);
    if let Some(ref vd) = sess.visitor_data {
        req = req.header("X-Goog-Visitor-Id", vd);
    }

    let response = req
        .json(&body)
        .send()
        .map_err(|_| provider_error("YouTube Music home request failed"))?;

    if !response.status().is_success() {
        return Err(provider_error("YouTube Music home request failed"));
    }

    response
        .json()
        .map_err(|_| provider_error("YouTube Music home response was invalid"))
}

/// Fetches structured streaming Home sections: mood filter chips + named playable
/// shelves from `FEmusic_home` and (on the default view) `FEmusic_explore`.
pub fn home_feed_sections(params: Option<&str>) -> Result<HomeFeed, AppError> {
    let clean_params = match params.map(str::trim).filter(|s| !s.is_empty()) {
        Some(p) if valid_browse_params(p) => Some(p),
        Some(_) => {
            return Err(AppError::new(
                ErrorCode::InvalidProvider,
                "Invalid mood filter parameter",
            ));
        }
        None => None,
    };

    let home_json = browse_json("FEmusic_home", clean_params)?;
    let mut feed = parse_home_feed(&home_json);

    // Enrich the default Home view with Trending & New Music Videos from Explore
    // (best-effort: Explore failure never hides Home shelves).
    if clean_params.is_none()
        && let Ok(explore_json) = browse_json("FEmusic_explore", None)
    {
        let explore_feed = parse_home_feed(&explore_json);
        for shelf in explore_feed.shelves {
            if !feed
                .shelves
                .iter()
                .any(|existing| existing.title.eq_ignore_ascii_case(&shelf.title))
            {
                feed.shelves.push(shelf);
            }
        }
    }

    Ok(feed)
}

/// Fetches anonymous home recommendations (`FEmusic_home`) as a flat track list.
pub fn home_feed(limit: usize) -> Result<Vec<ProviderTrack>, AppError> {
    let json = browse_json("FEmusic_home", None)?;
    let mut tracks = parse_home(&json);
    tracks.truncate(limit);
    Ok(tracks)
}

pub fn search(query: &str, limit: usize) -> Result<Vec<ProviderTrack>, AppError> {
    if crate::providers::innertube::session::is_search_cooling_down() {
        return Err(provider_error(
            "YouTube Music temporarily blocked search (HTTP 403/429). Home recommendations and local search still work.",
        ));
    }
    let sess = crate::providers::innertube::session::web_remix_session();
    let mut client_obj = json!({
        "clientName": "WEB_REMIX",
        "clientVersion": sess.client_version,
        "hl": "en",
        "gl": "ID"
    });
    if let Some(ref vd) = sess.visitor_data {
        client_obj["visitorData"] = Value::String(vd.clone());
    }

    let body = json!({
        "context": {
            "client": client_obj,
            "user": { "lockedSafetyMode": false }
        },
        "query": query,
        "params": "EgWKAQIIAWoQEAMQBBAJEAoQBRAREBAQFQ=="
    });

    let mut req = client()
        .post("https://music.youtube.com/youtubei/v1/search?prettyPrint=false")
        .header(
            "User-Agent",
            crate::providers::innertube::session::CHROME_UA,
        )
        .header("Origin", "https://music.youtube.com")
        .header("X-Origin", "https://music.youtube.com")
        .header("Referer", "https://music.youtube.com/")
        .header("Accept-Language", "en-US,en;q=0.9")
        .header("X-YouTube-Client-Name", "67")
        .header("X-YouTube-Client-Version", &sess.client_version);
    if let Some(ref vd) = sess.visitor_data {
        req = req.header("X-Goog-Visitor-Id", vd);
    }

    let response = req
        .json(&body)
        .send()
        .map_err(|_| provider_error("YouTube Music search failed"))?;

    let status = response.status();
    if status.as_u16() == 403 || status.as_u16() == 429 {
        crate::providers::innertube::session::note_search_rate_limited();
        return Err(provider_error(
            "YouTube Music temporarily blocked search (HTTP 403/429). Home recommendations and local search still work.",
        ));
    }
    if !status.is_success() {
        return Err(provider_error("YouTube Music search failed"));
    }

    crate::providers::innertube::session::clear_search_cooldown();
    let json: Value = response
        .json()
        .map_err(|_| provider_error("YouTube Music search failed to parse response"))?;

    if json == json!({}) {
        return Ok(vec![]);
    }

    let mut tracks = parse_search(&json);

    // If no songs found with the songs filter, retry with the unfiltered query.
    if tracks.is_empty() {
        let mut fallback_client = json!({
            "clientName": "WEB_REMIX",
            "clientVersion": sess.client_version,
            "hl": "en",
            "gl": "ID"
        });
        if let Some(ref vd) = sess.visitor_data {
            fallback_client["visitorData"] = Value::String(vd.clone());
        }
        let fallback_body = json!({
            "context": {
                "client": fallback_client,
                "user": { "lockedSafetyMode": false }
            },
            "query": query
        });

        let mut fallback_req = client()
            .post("https://music.youtube.com/youtubei/v1/search?prettyPrint=false")
            .header(
                "User-Agent",
                crate::providers::innertube::session::CHROME_UA,
            )
            .header("Origin", "https://music.youtube.com")
            .header("X-Origin", "https://music.youtube.com")
            .header("Referer", "https://music.youtube.com/")
            .header("Accept-Language", "en-US,en;q=0.9")
            .header("X-YouTube-Client-Name", "67")
            .header("X-YouTube-Client-Version", &sess.client_version);
        if let Some(ref vd) = sess.visitor_data {
            fallback_req = fallback_req.header("X-Goog-Visitor-Id", vd);
        }

        let fallback_response = fallback_req
            .json(&fallback_body)
            .send()
            .map_err(|_| provider_error("YouTube Music search failed"))?;

        let fb_status = fallback_response.status();
        if fb_status.as_u16() == 403 || fb_status.as_u16() == 429 {
            crate::providers::innertube::session::note_search_rate_limited();
            return Err(provider_error(
                "YouTube Music temporarily blocked search (HTTP 403/429). Home recommendations and local search still work.",
            ));
        }
        if !fb_status.is_success() {
            return Err(provider_error("YouTube Music search failed"));
        }

        let fallback_json: Value = fallback_response.json().map_err(|_| {
            provider_error("YouTube Music search failed to parse fallback response")
        })?;

        if fallback_json == json!({}) {
            return Ok(vec![]);
        }

        tracks = parse_search(&fallback_json);
    }

    // Re-rank relevance (exact title+artist first, penalize cover/karaoke/nightcore/remix
    // unless explicitly searched) and collapse semantic duplicates.
    let tagged: Vec<_> = tracks
        .into_iter()
        .map(|t| {
            let title = t.title.clone();
            let artist = t.artist.clone();
            let is_official = t.album.is_some();
            (t, title, artist, is_official)
        })
        .collect();
    let mut ranked = crate::ranking::rerank_and_dedupe(query, tagged);
    ranked.truncate(limit);
    Ok(ranked)
}

/// Fetches YouTube Music's Up Next / Radio similar tracks for `video_id` via `/next`
/// (`playlistId = RDAMVM{video_id}`). Returns genuinely related tracks excluding the seed.
pub fn radio_tracks(video_id: &str, limit: usize) -> Result<Vec<ProviderTrack>, AppError> {
    if !valid_video_id(video_id) {
        return Err(AppError::new(
            ErrorCode::InvalidProvider,
            "Invalid YouTube Music track id",
        ));
    }
    let sess = crate::providers::innertube::session::web_remix_session();
    let mut client_obj = json!({
        "clientName": "WEB_REMIX",
        "clientVersion": sess.client_version,
        "hl": "en",
        "gl": "ID"
    });
    if let Some(ref vd) = sess.visitor_data {
        client_obj["visitorData"] = Value::String(vd.clone());
    }
    let body = json!({
        "context": {
            "client": client_obj,
            "user": { "lockedSafetyMode": false }
        },
        "videoId": video_id,
        "playlistId": format!("RDAMVM{video_id}"),
        "isAudioOnly": true,
        "enablePersistentPlaylistPanel": true
    });
    let mut req = client()
        .post("https://music.youtube.com/youtubei/v1/next?prettyPrint=false")
        .header(
            "User-Agent",
            crate::providers::innertube::session::CHROME_UA,
        )
        .header("Origin", "https://music.youtube.com")
        .header("X-Origin", "https://music.youtube.com")
        .header("Referer", "https://music.youtube.com/")
        .header("Accept-Language", "en-US,en;q=0.9")
        .header("X-YouTube-Client-Name", "67")
        .header("X-YouTube-Client-Version", &sess.client_version);
    if let Some(ref vd) = sess.visitor_data {
        req = req.header("X-Goog-Visitor-Id", vd);
    }
    let response = req
        .json(&body)
        .send()
        .map_err(|_| provider_error("YouTube Music radio request failed"))?;
    if !response.status().is_success() {
        return Err(provider_error("YouTube Music radio request failed"));
    }
    let json: Value = response
        .json()
        .map_err(|_| provider_error("YouTube Music radio response was invalid"))?;
    let mut tracks = parse_radio_response(&json, video_id);
    tracks.truncate(limit);
    Ok(tracks)
}

fn parse_radio_response(root: &Value, seed_video_id: &str) -> Vec<ProviderTrack> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut seen_semantic = std::collections::HashSet::new();
    seen.insert(seed_video_id.to_string());
    walk_radio(root, &mut seen, &mut seen_semantic, &mut out);
    out
}

fn walk_radio(
    node: &Value,
    seen: &mut std::collections::HashSet<String>,
    seen_semantic: &mut std::collections::HashSet<String>,
    out: &mut Vec<ProviderTrack>,
) {
    match node {
        Value::Object(map) => {
            if let Some(renderer) = map.get("playlistPanelVideoRenderer")
                && let Some(track) = parse_radio_panel_item(renderer)
                && seen.insert(track.id.clone())
            {
                let sem_key =
                    crate::ranking::normalize_semantic_key(&track.title, track.artist.as_deref());
                if sem_key.is_empty() || seen_semantic.insert(sem_key) {
                    out.push(track);
                }
            }
            for child in map.values() {
                walk_radio(child, seen, seen_semantic, out);
            }
        }
        Value::Array(items) => {
            for item in items {
                walk_radio(item, seen, seen_semantic, out);
            }
        }
        _ => {}
    }
}

fn parse_radio_panel_item(renderer: &Value) -> Option<ProviderTrack> {
    let id = renderer.get("videoId")?.as_str()?.trim();
    if !valid_video_id(id) {
        return None;
    }
    let title = renderer
        .pointer("/title/runs/0/text")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())?
        .to_string();

    let byline_runs = renderer
        .pointer("/longBylineText/runs")
        .or_else(|| renderer.pointer("/shortBylineText/runs"))
        .and_then(Value::as_array);
    let mut artist: Option<String> = None;
    let mut album: Option<String> = None;
    if let Some(runs) = byline_runs {
        for run in runs {
            let text = run
                .get("text")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            if text.is_empty()
                || text == "•"
                || text == "·"
                || text == "&"
                || text == ","
                || text.parse::<u32>().is_ok()
            {
                continue;
            }
            let browse_id = run
                .pointer("/navigationEndpoint/browseEndpoint/browseId")
                .and_then(Value::as_str)
                .unwrap_or("");
            if browse_id.starts_with("MPRE") || browse_id.starts_with("OLAK") {
                if album.is_none() {
                    album = Some(text.to_string());
                }
            } else if artist.is_none() {
                artist = Some(text.to_string());
            } else if album.is_none() && !browse_id.starts_with("UC") {
                album = Some(text.to_string());
            }
        }
    }

    let duration_ms = renderer
        .pointer("/lengthText/runs/0/text")
        .and_then(Value::as_str)
        .and_then(parse_duration);

    let thumbnail_url = renderer
        .pointer("/thumbnail/thumbnails")
        .and_then(Value::as_array)
        .and_then(|arr| {
            arr.iter()
                .rev()
                .find_map(|t| t.get("url").and_then(Value::as_str))
                .and_then(validate_thumbnail_url)
        });

    Some(ProviderTrack {
        id: id.to_string(),
        title,
        artist,
        album,
        duration_ms,
        thumbnail_url,
    })
}

/// Parse a duration string like "3:07" or "1:02:03" into milliseconds.
pub fn parse_duration(text: &str) -> Option<u64> {
    let trimmed = text.trim();
    let parts: Vec<&str> = trimmed.split(':').collect();
    match parts.len() {
        2 => {
            let minutes: u64 = parts[0].parse().ok()?;
            let seconds: u64 = parts[1].parse().ok()?;
            (seconds < 60).then_some(minutes * 60_000 + seconds * 1_000)
        }
        3 => {
            let hours: u64 = parts[0].parse().ok()?;
            let minutes: u64 = parts[1].parse().ok()?;
            let seconds: u64 = parts[2].parse().ok()?;
            (minutes < 60 && seconds < 60)
                .then_some(hours * 3_600_000 + minutes * 60_000 + seconds * 1_000)
        }
        _ => None,
    }
}

fn flex_runs(renderer: &Value, index: usize) -> Option<&Vec<Value>> {
    renderer
        .get("flexColumns")?
        .as_array()?
        .get(index)?
        .get("musicResponsiveListItemFlexColumnRenderer")?
        .get("text")?
        .get("runs")?
        .as_array()
}

fn extract_music_video_type(renderer: &Value) -> Option<&str> {
    if let Some(mvt) = renderer.get("musicVideoType").and_then(Value::as_str) {
        return Some(mvt);
    }
    if let Some(mvt) = renderer
        .pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text/runs/0/navigationEndpoint/watchEndpoint/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType")
        .and_then(Value::as_str)
    {
        return Some(mvt);
    }
    renderer
        .pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/watchEndpointMusicSupportedConfigs/watchEndpointMusicConfig/musicVideoType")
        .and_then(Value::as_str)
}

fn extract_thumbnail(renderer: &Value) -> Option<String> {
    let thumbs = renderer
        .pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
        .and_then(Value::as_array)?;
    // Prefer the largest thumbnail up to ~544px so cards stay crisp without excessive bandwidth.
    thumbs
        .iter()
        .rev()
        .find_map(|t| t.get("url").and_then(Value::as_str))
        .and_then(validate_thumbnail_url)
}

fn extract_item(renderer: &Value, require_atv: bool) -> Option<ProviderTrack> {
    let mvt = extract_music_video_type(renderer);
    if require_atv {
        if mvt != Some("MUSIC_VIDEO_TYPE_ATV") {
            return None;
        }
    } else if matches!(
        mvt,
        Some("MUSIC_VIDEO_TYPE_ALBUM" | "MUSIC_VIDEO_TYPE_PLAYLIST")
    ) {
        return None;
    }

    let video_id = renderer
        .pointer("/playlistItemData/videoId")
        .and_then(Value::as_str)
        .or_else(|| renderer.pointer("/watchEndpoint/videoId").and_then(Value::as_str))
        .or_else(|| {
            renderer
                .pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text/runs/0/navigationEndpoint/watchEndpoint/videoId")
                .and_then(Value::as_str)
        })
        .filter(|id| valid_video_id(id))?
        .to_string();

    let title = renderer
        .pointer("/title/runs/0/text")
        .and_then(Value::as_str)
        .or_else(|| {
            flex_runs(renderer, 0)
                .and_then(|runs| runs.first())
                .and_then(|r| r.get("text"))
                .and_then(Value::as_str)
        })
        .map(str::trim)
        .filter(|s| !s.is_empty())?
        .to_string();

    // Parse artist, album, and duration from flex column 1 ("Artist • Album • 3:22")
    // while also supporting split-column fixtures.
    let mut artist: Option<String> = None;
    let mut album: Option<String> = None;
    let mut duration_ms: Option<u64> = None;

    if let Some(runs) = flex_runs(renderer, 1) {
        let parts: Vec<&str> = runs
            .iter()
            .filter_map(|r| r.get("text").and_then(Value::as_str))
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "•" && *s != "·")
            .collect();
        for part in parts {
            if let Some(ms) = parse_duration(part) {
                duration_ms = Some(ms);
            } else if part.ends_with("plays")
                || part.ends_with("views")
                || part.eq_ignore_ascii_case("Song")
                || part.eq_ignore_ascii_case("Video")
            {
                continue;
            } else if artist.is_none() {
                artist = Some(part.to_string());
            } else if album.is_none() {
                album = Some(part.to_string());
            }
        }
    }

    if duration_ms.is_none()
        && let Some(cols) = renderer.get("flexColumns").and_then(Value::as_array)
        && let Some(last) = cols.last()
        && let Some(text) = last
            .pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs/0/text")
            .and_then(Value::as_str)
    {
        duration_ms = parse_duration(text);
    }

    if album.is_none()
        && let Some(runs) = flex_runs(renderer, 2)
        && let Some(text) = runs
            .first()
            .and_then(|r| r.get("text"))
            .and_then(Value::as_str)
        && parse_duration(text).is_none()
    {
        album = Some(text.trim().to_string());
    }

    let thumbnail_url = extract_thumbnail(renderer);

    Some(ProviderTrack {
        id: video_id,
        title,
        artist,
        album,
        duration_ms,
        thumbnail_url,
    })
}

/// Parses YouTube Music search results into deduplicated `ProviderTrack` items.
fn parse_search(value: &Value) -> Vec<ProviderTrack> {
    let mut tracks = Vec::new();
    let mut seen = std::collections::HashSet::new();

    walk(value, &mut |node| {
        let Some(renderer) = node.get("musicResponsiveListItemRenderer") else {
            return;
        };
        if let Some(track) = extract_item(renderer, true)
            && seen.insert(track.id.clone())
        {
            tracks.push(track);
        }
    });

    // If strict ATV filter matched nothing (e.g. live covers/official music videos),
    // accept playable video items that carry a valid videoId and title.
    if tracks.is_empty() {
        walk(value, &mut |node| {
            let Some(renderer) = node.get("musicResponsiveListItemRenderer") else {
                return;
            };
            if let Some(track) = extract_item(renderer, false)
                && seen.insert(track.id.clone())
            {
                tracks.push(track);
            }
        });
    }

    tracks
}

/// Extracts a playable track from a `musicTwoRowItemRenderer` carousel card.
fn extract_two_row_item(renderer: &Value) -> Option<ProviderTrack> {
    let video_id = renderer
        .pointer("/navigationEndpoint/watchEndpoint/videoId")
        .or_else(|| {
            renderer.pointer(
                "/thumbnailOverlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId",
            )
        })
        .and_then(Value::as_str)
        .filter(|id| valid_video_id(id))?;

    let title = renderer
        .pointer("/title/runs")
        .and_then(Value::as_array)
        .map(|runs| {
            runs.iter()
                .filter_map(|r| r.get("text").and_then(Value::as_str))
                .collect::<String>()
        })
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())?;

    let subtitle_text = renderer
        .pointer("/subtitle/runs")
        .and_then(Value::as_array)
        .map(|runs| {
            runs.iter()
                .filter_map(|r| r.get("text").and_then(Value::as_str))
                .collect::<String>()
        })
        .unwrap_or_default();

    let artist = subtitle_text
        .split('•')
        .map(str::trim)
        .find(|part| {
            !part.is_empty()
                && !part.ends_with("views")
                && !part.ends_with("plays")
                && !part.eq_ignore_ascii_case("Song")
                && !part.eq_ignore_ascii_case("Video")
        })
        .map(str::to_string);

    let thumbnail_url = renderer
        .pointer("/thumbnailRenderer/musicThumbnailRenderer/thumbnail/thumbnails")
        .and_then(Value::as_array)
        .and_then(|thumbs| thumbs.last())
        .and_then(|t| t.get("url"))
        .and_then(Value::as_str)
        .and_then(validate_thumbnail_url);

    Some(ProviderTrack {
        id: video_id.to_string(),
        title,
        artist,
        album: None,
        duration_ms: None,
        thumbnail_url,
    })
}

/// Parses `FEmusic_home` / `FEmusic_explore` browse JSON into mood chips and
/// playable named horizontal shelves.
fn parse_home_feed(value: &Value) -> HomeFeed {
    let slr = value.pointer(
        "/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer",
    );

    let chips = slr
        .and_then(|s| s.pointer("/header/chipCloudRenderer/chips"))
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|chip| {
                    let r = chip.get("chipCloudChipRenderer")?;
                    let label = r
                        .pointer("/text/runs/0/text")
                        .and_then(Value::as_str)?
                        .trim();
                    let params = r
                        .pointer("/navigationEndpoint/browseEndpoint/params")
                        .and_then(Value::as_str)?
                        .trim();
                    if label.is_empty() || !valid_browse_params(params) {
                        return None;
                    }
                    Some(HomeChip {
                        label: label.to_string(),
                        params: params.to_string(),
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let shelves = slr
        .and_then(|s| s.get("contents"))
        .and_then(Value::as_array)
        .map(|sections| {
            sections
                .iter()
                .filter_map(|section| {
                    let car = section.get("musicCarouselShelfRenderer")?;
                    let title = car
                        .pointer("/header/musicCarouselShelfBasicHeaderRenderer/title/runs")
                        .and_then(Value::as_array)
                        .map(|runs| {
                            runs.iter()
                                .filter_map(|r| r.get("text").and_then(Value::as_str))
                                .collect::<String>()
                        })
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())?;

                    let mut seen = std::collections::HashSet::new();
                    let mut items = Vec::new();
                    if let Some(contents) = car.get("contents").and_then(Value::as_array) {
                        for entry in contents {
                            let maybe_track = entry
                                .get("musicResponsiveListItemRenderer")
                                .and_then(|r| extract_item(r, false))
                                .or_else(|| {
                                    entry
                                        .get("musicTwoRowItemRenderer")
                                        .and_then(extract_two_row_item)
                                });
                            if let Some(track) = maybe_track
                                && seen.insert(track.id.clone())
                            {
                                items.push(track);
                                if items.len() >= MAX_SHELF_ITEMS {
                                    break;
                                }
                            }
                        }
                    }

                    if items.is_empty() {
                        None
                    } else {
                        Some(HomeShelf { title, items })
                    }
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    HomeFeed { chips, shelves }
}

/// Parses anonymous `FEmusic_home` browse output into playable track cards.
fn parse_home(value: &Value) -> Vec<ProviderTrack> {
    let mut tracks = Vec::new();
    let mut seen = std::collections::HashSet::new();
    walk(value, &mut |node| {
        let Some(renderer) = node.get("musicResponsiveListItemRenderer") else {
            return;
        };
        if let Some(track) = extract_item(renderer, false)
            && seen.insert(track.id.clone())
        {
            tracks.push(track);
        }
    });
    tracks
}

/// Walk every object/array node depth-first.
fn walk<'a>(node: &'a Value, visit: &mut impl FnMut(&'a Value)) {
    visit(node);
    match node {
        Value::Object(map) => {
            for child in map.values() {
                walk(child, visit);
            }
        }
        Value::Array(items) => {
            for child in items {
                walk(child, visit);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_extracts_songs_only_and_limits() {
        let value = json!({
          "musicShelfRenderer": {
            "items": [
              {
                "musicResponsiveListItemRenderer": {
                  "musicVideoType": "MUSIC_VIDEO_TYPE_ATV",
                  "playlistItemData": { "videoId": "4NRXx6U8ABQ" },
                  "flexColumns": [
                    {
                      "musicResponsiveListItemFlexColumnRenderer": {
                        "text": { "runs": [{"text": "Blinding Lights"}] }
                      }
                    },
                    {
                      "musicResponsiveListItemFlexColumnRenderer": {
                        "text": { "runs": [{"text": "The Weeknd"}] }
                      }
                    },
                    {
                      "musicResponsiveListItemFlexColumnRenderer": {
                        "text": { "runs": [{"text": "3:35"}] }
                      }
                    }
                  ],
                  "title": { "runs": [{"text": "Blinding Lights"}] }
                }
              },
              {
                "musicResponsiveListItemRenderer": {
                  "musicVideoType": "MUSIC_VIDEO_TYPE_ALBUM",
                  "playlistItemData": { "videoId": "abc123" },
                  "flexColumns": [],
                  "title": { "runs": [{"text": "Greatest Hits"}] }
                }
              },
              {
                "musicResponsiveListItemRenderer": {
                  "musicVideoType": "MUSIC_VIDEO_TYPE_PLAYLIST",
                  "playlistItemData": { "videoId": "def456" },
                  "flexColumns": [],
                  "title": { "runs": [{"text": "Chill Vibes"}] }
                }
              },
              {
                "musicResponsiveListItemRenderer": {
                  "musicVideoType": "MUSIC_VIDEO_TYPE_ATV",
                  "playlistItemData": { "videoId": "oHg5SJYRHA0" },
                  "flexColumns": [
                    {
                      "musicResponsiveListItemFlexColumnRenderer": {
                        "text": { "runs": [{"text": "Someone Like You"}] }
                      }
                    },
                    {
                      "musicResponsiveListItemFlexColumnRenderer": {
                        "text": { "runs": [{"text": "Adele"}] }
                      }
                    },
                    {
                      "musicResponsiveListItemFlexColumnRenderer": {
                        "text": { "runs": [{"text": "5:12"}] }
                      }
                    }
                  ],
                  "title": { "runs": [{"text": "Someone Like You"}] }
                }
              }
            ]
          }
        });

        let result = parse_search(&value);
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].id, "4NRXx6U8ABQ");
        assert_eq!(result[0].title, "Blinding Lights");
        assert_eq!(result[0].artist, Some("The Weeknd".to_string()));
        assert_eq!(result[0].duration_ms, Some(215_000));
        assert_eq!(result[1].id, "oHg5SJYRHA0");
        assert_eq!(result[1].title, "Someone Like You");
        assert_eq!(result[1].artist, Some("Adele".to_string()));
        assert_eq!(result[1].duration_ms, Some(312_000));
    }

    #[test]
    fn search_parses_real_nested_innertube_shape_and_thumbnail() {
        let value = json!({
          "contents": [{
            "musicResponsiveListItemRenderer": {
              "playlistItemData": { "videoId": "J7p4bzqLvCw" },
              "thumbnail": {
                "musicThumbnailRenderer": {
                  "thumbnail": {
                    "thumbnails": [
                      { "url": "https://lh3.googleusercontent.com/small=w60-h60" },
                      { "url": "https://lh3.googleusercontent.com/large=w226-h226" }
                    ]
                  }
                }
              },
              "flexColumns": [
                {
                  "musicResponsiveListItemFlexColumnRenderer": {
                    "text": {
                      "runs": [{
                        "text": "Blinding Lights",
                        "navigationEndpoint": {
                          "watchEndpoint": {
                            "videoId": "J7p4bzqLvCw",
                            "watchEndpointMusicSupportedConfigs": {
                              "watchEndpointMusicConfig": { "musicVideoType": "MUSIC_VIDEO_TYPE_ATV" }
                            }
                          }
                        }
                      }]
                    }
                  }
                },
                {
                  "musicResponsiveListItemFlexColumnRenderer": {
                    "text": {
                      "runs": [
                        { "text": "The Weeknd" },
                        { "text": " • " },
                        { "text": "After Hours" },
                        { "text": " • " },
                        { "text": "3:22" }
                      ]
                    }
                  }
                }
              ]
            }
          }]
        });

        let result = parse_search(&value);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].id, "J7p4bzqLvCw");
        assert_eq!(result[0].title, "Blinding Lights");
        assert_eq!(result[0].artist.as_deref(), Some("The Weeknd"));
        assert_eq!(result[0].album.as_deref(), Some("After Hours"));
        assert_eq!(result[0].duration_ms, Some(202_000));
        assert_eq!(
            result[0].thumbnail_url.as_deref(),
            Some("https://lh3.googleusercontent.com/large=w544-h544")
        );
    }

    #[test]
    fn thumbnail_validation_allows_only_https_google_hosts() {
        assert!(validate_thumbnail_url("https://lh3.googleusercontent.com/abc").is_some());
        assert!(validate_thumbnail_url("https://i.ytimg.com/vi/abc/hqdefault.jpg").is_some());
        assert!(validate_thumbnail_url("http://lh3.googleusercontent.com/abc").is_none());
        assert!(validate_thumbnail_url("https://evil.example/img.png").is_none());
    }

    #[test]
    fn search_returns_empty_for_non_song_payload() {
        let empty: Value = serde_json::from_str("{}").unwrap();
        assert_eq!(parse_search(&empty), Vec::<ProviderTrack>::new());
    }

    #[test]
    fn duration_parser_handles_invalid_text() {
        assert_eq!(parse_duration("live"), None);
        assert_eq!(parse_duration("3:07"), Some(187_000));
        assert_eq!(parse_duration("1:02:03"), Some(3_723_000));
    }

    #[test]
    fn valid_video_id_accepts_valid() {
        assert!(valid_video_id("4NRXx6U8ABQ"));
        assert!(valid_video_id("abc-def_123"));
    }

    #[test]
    fn valid_video_id_rejects_invalid() {
        assert!(!valid_video_id(""));
        assert!(!valid_video_id("too_long_id_with_many_chars"));
    }

    #[test]
    fn stream_url_rejects_invalid_video_id_before_network() {
        assert_eq!(
            stream_url("bad id").unwrap_err().code,
            ErrorCode::InvalidProvider
        );
    }

    #[test]
    fn select_stream_url_uses_highest_bitrate_across_supported_codecs() {
        let value = json!({
            "streamingData": {
                "adaptiveFormats": [
                    {
                        "mimeType": "video/mp4",
                        "url": "https://rr1.googlevideo.com/videoplayback?video=1",
                        "bitrate": 999999
                    },
                    {
                        "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                        "url": "https://rr1.googlevideo.com/videoplayback?audio=1",
                        "bitrate": 130000
                    },
                    {
                        "mimeType": "audio/webm; codecs=\"opus\"",
                        "url": "https://rr2.googlevideo.com/videoplayback?audio=2",
                        "bitrate": 136000
                    }
                ]
            }
        });

        assert_eq!(
            select_stream_url(&value).unwrap(),
            "https://rr2.googlevideo.com/videoplayback?audio=2"
        );
    }

    #[test]
    fn select_stream_url_falls_back_to_opus() {
        let value = json!({
            "streamingData": {
                "adaptiveFormats": [
                    {
                        "mimeType": "audio/webm; codecs=\"opus\"",
                        "url": "https://rr2.googlevideo.com/videoplayback?audio=2",
                        "bitrate": 136000
                    }
                ]
            }
        });

        assert_eq!(
            select_stream_url(&value).unwrap(),
            "https://rr2.googlevideo.com/videoplayback?audio=2"
        );
    }

    #[test]
    fn stream_url_validation_rejects_unexpected_hosts() {
        assert!(validate_stream_url("https://rr1.googlevideo.com/videoplayback").is_ok());
        assert!(validate_stream_url("https://example.com/videoplayback").is_err());
        assert!(validate_stream_url("http://rr1.googlevideo.com/videoplayback").is_err());
    }

    #[test]
    fn bot_check_reason_maps_to_clear_message() {
        let err = friendly_playability_error("Sign in to confirm you're not a bot");
        assert!(err.message.contains("verification"));
        assert!(err.message.contains("Local playback still works"));
        assert!(!err.message.to_ascii_lowercase().contains("not a bot"));

        let other = friendly_playability_error("Video unavailable in your country");
        assert_eq!(other.message, "Video unavailable in your country");
    }

    #[test]
    fn radio_response_parses_similar_tracks_and_skips_seed() {
        let payload = json!({
            "contents": {
                "singleColumnMusicWatchNextResultsRenderer": {
                    "tabbedRenderer": {
                        "watchNextTabbedResultsRenderer": {
                            "tabs": [{
                                "tabRenderer": {
                                    "content": {
                                        "musicQueueRenderer": {
                                            "content": {
                                                "playlistPanelRenderer": {
                                                    "contents": [
                                                        {
                                                            "playlistPanelVideoRenderer": {
                                                                "videoId": "seed1234567",
                                                                "title": { "runs": [{ "text": "Seed Song" }] },
                                                                "longBylineText": { "runs": [{ "text": "Yorushika" }] },
                                                                "lengthText": { "runs": [{ "text": "4:10" }] }
                                                            }
                                                        },
                                                        {
                                                            "playlistPanelVideoRenderer": {
                                                                "videoId": "sim00000001",
                                                                "title": { "runs": [{ "text": "Hitchcock" }] },
                                                                "longBylineText": {
                                                                    "runs": [
                                                                        { "text": "Yorushika", "navigationEndpoint": { "browseEndpoint": { "browseId": "UC_yoru" } } },
                                                                        { "text": " • " },
                                                                        { "text": "Makeinu ni Encore wa Iranai", "navigationEndpoint": { "browseEndpoint": { "browseId": "MPREb_alb" } } },
                                                                        { "text": " • " },
                                                                        { "text": "2018" }
                                                                    ]
                                                                },
                                                                "lengthText": { "runs": [{ "text": "3:42" }] },
                                                                "thumbnail": {
                                                                    "thumbnails": [{ "url": "https://lh3.googleusercontent.com/art=w120-h120-l90-rj" }]
                                                                }
                                                            }
                                                        }
                                                    ]
                                                }
                                            }
                                        }
                                    }
                                }
                            }]
                        }
                    }
                }
            }
        });
        let tracks = parse_radio_response(&payload, "seed1234567");
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].id, "sim00000001");
        assert_eq!(tracks[0].title, "Hitchcock");
        assert_eq!(tracks[0].artist.as_deref(), Some("Yorushika"));
        assert_eq!(
            tracks[0].album.as_deref(),
            Some("Makeinu ni Encore wa Iranai")
        );
        assert_eq!(tracks[0].duration_ms, Some(222_000));
    }
}
