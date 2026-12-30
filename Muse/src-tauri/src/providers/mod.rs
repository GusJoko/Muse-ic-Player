//! External music providers (Navidrome, Jellyfin, YouTube Music search). Off by default.
//!
//! A provider failure must never affect local playback: every entry point here returns
//! a structured `AppError` and the caller decides what to show.

pub mod catalog;
pub mod http;
pub mod innertube;
pub mod jellyfin;
pub mod model;
pub mod navidrome;
pub mod secrets;
pub mod spotify_import;
pub mod stream_proxy;
pub mod youtube_music;

use crate::database::Database;
use crate::error::{AppError, ErrorCode};
use model::{HomeFeed, ProviderConfig, ProviderInfo, ProviderTrack, ResolvedConfig};

/// Default number of search results per provider.
pub const DEFAULT_SEARCH_LIMIT: usize = 20;
const MAX_SEARCH_LIMIT: usize = 50;

pub use catalog::catalog;
pub use youtube_music::valid_video_id;

/// Deep link that opens the track in its native app (YouTube Music only today).
#[allow(dead_code)]
pub fn deep_link(provider: &str, track_id: &str) -> Option<String> {
    if provider != "youtube-music" || !valid_video_id(track_id) {
        return None;
    }
    Some(youtube_music::deep_link(track_id))
}

/// A provider artwork URL that is safe to hand to the WebView: HTTPS, bounded size.
/// Stream URLs never go through this.
/// Upgrade YouTube thumbnail URLs to their highest-resolution variant. Non-YouTube
/// URLs pass through unchanged.
pub fn hd_thumbnail(raw: &str) -> String {
    let prefix = "https://i.ytimg.com/vi/";
    if let Some(rest) = raw.strip_prefix(prefix) {
        let id = rest.split('/').next().unwrap_or_default();
        return if id.is_empty() {
            raw.to_string()
        } else {
            format!("{prefix}{id}/maxresdefault.jpg")
        };
    }
    // Google's image CDN (yt3/lh3.googleusercontent.com) carries the size in a
    // `=w120-h120-l90-rj` suffix; YouTube Music hands out 60-120px versions.
    // Source art tops out at ~500px, so request 544 and keep the rest of the suffix.
    let Some((base, params)) = raw.rsplit_once('=') else {
        return raw.to_string();
    };
    let Some(rest) = params.strip_prefix('w') else {
        return raw.to_string();
    };
    let Some((width, tail)) = rest.split_once("-h") else {
        return raw.to_string();
    };
    let Ok(width) = width.parse::<u32>() else {
        return raw.to_string();
    };
    if width >= 544 {
        return raw.to_string();
    }
    let suffix = &tail[tail
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(tail.len())..];
    format!("{base}=w544-h544{suffix}")
}

pub fn validate_artwork_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.len() > 2048 {
        return None;
    }
    let url = reqwest::Url::parse(trimmed).ok()?;
    if url.scheme() != "https" || url.host_str().is_none() {
        return None;
    }
    Some(url.to_string())
}

/// `true` when this provider can stream audio into SPOT's engine.
pub fn playback_supported(provider: &str) -> bool {
    catalog::info(provider).is_some()
}

/// Resolves a provider's stored config + keyring secret, or reports why it cannot be used.
fn resolve(db: &Database, provider: &str) -> Result<ResolvedConfig, AppError> {
    if catalog::info(provider).is_none() {
        return Err(AppError::new(
            ErrorCode::InvalidProvider,
            format!("Unknown provider: {provider}"),
        ));
    }
    let Some(ProviderConfig {
        base_url,
        username,
        enabled,
        ..
    }) = db.provider_config(provider)?
    else {
        let msg = if provider == "youtube-music" {
            "YouTube Music is turned off. Enable it in Settings → Streaming to play online tracks."
        } else {
            "This provider is not set up yet"
        };
        return Err(AppError::new(ErrorCode::ProviderNotConfigured, msg));
    };
    if !enabled {
        let msg = if provider == "youtube-music" {
            "YouTube Music is turned off. Enable it in Settings → Streaming to play online tracks."
        } else {
            "This provider is turned off"
        };
        return Err(AppError::new(ErrorCode::ProviderNotConfigured, msg));
    }
    if provider == "youtube-music" {
        return Ok(ResolvedConfig {
            base_url: String::new(),
            username,
            secret: None,
        });
    }
    let Some(base_url) = base_url else {
        return Err(AppError::new(
            ErrorCode::ProviderNotConfigured,
            "This provider needs a server URL",
        ));
    };
    let secret = secrets::get_secret(provider)?;
    Ok(ResolvedConfig {
        base_url,
        username,
        secret,
    })
}

/// Validates that `provider` exists and is currently enabled in Settings.
pub fn ensure_enabled(db: &Database, provider: &str) -> Result<(), AppError> {
    resolve(db, provider)?;
    Ok(())
}

/// The provider's catalogue row, or `None` when the id is unknown.
pub fn info(provider: &str) -> Option<&'static ProviderInfo> {
    catalog::info(provider)
}

pub fn home_feed(
    db: &Database,
    provider: &str,
    limit: usize,
) -> Result<Vec<ProviderTrack>, AppError> {
    let limit = limit.clamp(1, MAX_SEARCH_LIMIT);
    if provider != "youtube-music" {
        return Ok(Vec::new());
    }
    resolve(db, provider)?;
    youtube_music::home_feed(limit)
}

pub fn search(
    db: &Database,
    provider: &str,
    query: &str,
    limit: usize,
) -> Result<Vec<ProviderTrack>, AppError> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let limit = limit.clamp(1, MAX_SEARCH_LIMIT);
    if provider == "youtube-music" {
        // Config is only an on/off switch here; `resolve` enforces it.
        resolve(db, provider)?;
        return youtube_music::search(query, limit);
    }
    let cfg = resolve(db, provider)?;
    match provider {
        "navidrome" => navidrome::search(&cfg, query, limit),
        "jellyfin" => jellyfin::search(&cfg, query, limit),
        other => Err(AppError::new(
            ErrorCode::InvalidProvider,
            format!("Unknown provider: {other}"),
        )),
    }
}

/// Fetches tracks similar to a currently playing track. For YouTube Music this calls
/// the real `/next` (`RDAMVM{video_id}`) Up Next radio endpoint first and only falls
/// back to an artist-based search (filtering out same-title covers) if needed.
pub fn similar_tracks(
    db: &Database,
    provider: &str,
    track_id: &str,
    artist: Option<&str>,
    title: &str,
    limit: usize,
) -> Result<Vec<ProviderTrack>, AppError> {
    let limit = limit.clamp(1, MAX_SEARCH_LIMIT);
    let seed_title = title.trim().to_ascii_lowercase();
    let is_same_song = |cand: &ProviderTrack| {
        cand.id == track_id
            || (!seed_title.is_empty() && cand.title.trim().to_ascii_lowercase() == seed_title)
    };

    if provider == "youtube-music" {
        resolve(db, provider)?;
        if youtube_music::valid_video_id(track_id)
            && let Ok(radio) = youtube_music::radio_tracks(track_id, limit + 4)
        {
            let filtered: Vec<ProviderTrack> = radio
                .into_iter()
                .filter(|t| !is_same_song(t))
                .take(limit)
                .collect();
            if !filtered.is_empty() {
                return Ok(filtered);
            }
        }
        // Fallback: search by artist alone (not title+artist) so we get related songs
        // instead of covers/remixes of the exact same track.
        let query = artist
            .map(str::trim)
            .filter(|a| !a.is_empty())
            .unwrap_or_else(|| title.trim());
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let candidates = youtube_music::search(query, limit + 6)?;
        return Ok(candidates
            .into_iter()
            .filter(|t| !is_same_song(t))
            .take(limit)
            .collect());
    }

    let query = artist
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .unwrap_or_else(|| title.trim());
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let candidates = search(db, provider, query, limit + 4)?;
    Ok(candidates
        .into_iter()
        .filter(|t| !is_same_song(t))
        .take(limit)
        .collect())
}

#[cfg(test)]
pub fn stream_url(db: &Database, provider: &str, track_id: &str) -> Result<String, AppError> {
    stream_info(db, provider, track_id).map(|info| info.url)
}

/// Resolves a provider track to a transient stream URL plus optional audio spec metadata.
pub fn stream_info(
    db: &Database,
    provider: &str,
    track_id: &str,
) -> Result<youtube_music::ResolvedStream, AppError> {
    if provider == "youtube-music" {
        resolve(db, provider)?;
        return youtube_music::stream_info(track_id);
    }
    if !playback_supported(provider) {
        return Err(if catalog::info(provider).is_some() {
            AppError::new(
                ErrorCode::ProviderUnsupported,
                "This provider cannot play audio in Muse",
            )
        } else {
            AppError::new(
                ErrorCode::InvalidProvider,
                format!("Unknown provider: {provider}"),
            )
        });
    }
    let cfg = resolve(db, provider)?;
    let url = match provider {
        "navidrome" => navidrome::stream_url(&cfg, track_id)?,
        "jellyfin" => jellyfin::stream_url(&cfg, track_id)?,
        other => {
            return Err(AppError::new(
                ErrorCode::InvalidProvider,
                format!("Unknown provider: {other}"),
            ));
        }
    };
    http::stream_url_matches_base(&cfg.base_url, &url)?;
    Ok(youtube_music::ResolvedStream {
        url,
        bitrate: None,
        sample_rate: None,
        codec: None,
    })
}

/// Fetches structured streaming Home shelves and mood chips (YouTube Music only).
pub fn home_feed_sections(
    db: &Database,
    provider: &str,
    params: Option<&str>,
) -> Result<HomeFeed, AppError> {
    if provider != "youtube-music" {
        return Ok(HomeFeed::default());
    }
    resolve(db, provider)?;
    youtube_music::home_feed_sections(params)
}

pub fn test(db: &Database, provider: &str) -> Result<(), AppError> {
    if provider == "youtube-music" {
        resolve(db, provider)?;
        return Ok(());
    }
    let cfg = resolve(db, provider)?;
    match provider {
        "navidrome" => navidrome::test(&cfg),
        "jellyfin" => jellyfin::test(&cfg),
        other => Err(AppError::new(
            ErrorCode::InvalidProvider,
            format!("Unknown provider: {other}"),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hd_thumbnail_upgrades_ytimg_and_passes_others_through() {
        assert_eq!(
            hd_thumbnail("https://i.ytimg.com/vi/abc123/w120-h120-c-mo.jpg"),
            "https://i.ytimg.com/vi/abc123/maxresdefault.jpg"
        );
        assert_eq!(
            hd_thumbnail("https://lh3.googleusercontent.com/a/s500-k-no"),
            "https://lh3.googleusercontent.com/a/s500-k-no"
        );
    }

    #[test]
    fn google_thumbnail_gets_upgraded_to_544() {
        assert_eq!(
            hd_thumbnail("https://yt3.googleusercontent.com/abc=w60-h60-l90-rj"),
            "https://yt3.googleusercontent.com/abc=w544-h544-l90-rj",
        );
        // Already-large thumbnails are left alone.
        assert_eq!(
            hd_thumbnail("https://yt3.googleusercontent.com/abc=w1080-h1080-l90-rj"),
            "https://yt3.googleusercontent.com/abc=w1080-h1080-l90-rj",
        );
        // Non-size params pass through unchanged.
        assert_eq!(
            hd_thumbnail("https://lh3.googleusercontent.com/a/s500-k-no"),
            "https://lh3.googleusercontent.com/a/s500-k-no",
        );
    }

    #[test]
    fn unknown_provider_is_invalid() {
        let db = Database::in_memory().unwrap();
        assert_eq!(
            search(&db, "nope", "x", 20).unwrap_err().code,
            ErrorCode::InvalidProvider
        );
        assert!(!playback_supported("nope"));
    }

    #[test]
    fn unconfigured_provider_never_calls_network() {
        let db = Database::in_memory().unwrap();
        assert_eq!(
            search(&db, "navidrome", "x", 20).unwrap_err().code,
            ErrorCode::ProviderNotConfigured
        );
        assert_eq!(
            stream_url(&db, "jellyfin", "1").unwrap_err().code,
            ErrorCode::ProviderNotConfigured
        );
        db.save_provider_config("navidrome", Some("http://127.0.0.1:1"), None, false)
            .unwrap();
        assert_eq!(
            search(&db, "navidrome", "x", 20).unwrap_err().code,
            ErrorCode::ProviderNotConfigured
        );
    }

    #[test]
    fn youtube_music_streaming_is_supported() {
        let db = Database::in_memory().unwrap();
        db.save_provider_config("youtube-music", None, None, true)
            .unwrap();
        resolve(&db, "youtube-music").unwrap();
        assert!(playback_supported("youtube-music"));
        assert!(playback_supported("navidrome"));
        assert_eq!(
            deep_link("youtube-music", "dQw4w9WgXcQ").as_deref(),
            Some("https://music.youtube.com/watch?v=dQw4w9WgXcQ")
        );
        assert_eq!(deep_link("youtube-music", "bad id&x=1"), None);
        assert_eq!(deep_link("navidrome", "1"), None);
        assert_eq!(deep_link("nope", "1"), None);
        assert!(!valid_video_id(""));
        assert!(!valid_video_id(&"a".repeat(33)));
        assert!(valid_video_id("abc_123-XYZ"));
    }

    #[test]
    fn empty_query_returns_empty_without_network() {
        let db = Database::in_memory().unwrap();
        db.save_provider_config("navidrome", Some("http://127.0.0.1:1"), None, true)
            .unwrap();
        assert_eq!(search(&db, "navidrome", "   ", 20).unwrap(), vec![]);
    }
}
