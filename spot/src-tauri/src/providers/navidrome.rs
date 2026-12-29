//! Navidrome adapter (Subsonic API). Filled by S3/Task 7.

use super::http::{client, provider_error};
use super::model::{ProviderTrack, ResolvedConfig};
use crate::error::AppError;
use crate::error::ErrorCode;
use reqwest::Url;
use serde_json::Value;

/// Module-private helper: parse a Subsonic search3 JSON response value into ProviderTrack items.
/// Expected JSON shape:
/// ```json
/// {
///   "subsonic-response": {
///     "status": "ok",
///     "searchResult3": {
///       "song": [
///         {
///           "id": "...",
///           "title": "...",
///           "artist": "...",
///           "album": "...",
///           "duration": 210.0
///         }
///       ]
///     }
///   }
/// }
/// ```
/// Songs with empty or missing `id` or `title` are silently skipped.
/// If the top-level status is not "ok", returns `ProviderError`.
pub fn parse_search(value: &Value) -> Result<Vec<ProviderTrack>, AppError> {
    // Check the Subsonic response status
    let status = value
        .get("subsonic-response")
        .and_then(|v| v.get("status"))
        .and_then(|v| v.as_str())
        .unwrap_or("");

    if status != "ok" {
        return Err(provider_error("Navidrome returned an unexpected response"));
    }

    // Navigate to the song list
    let song_list = value
        .get("subsonic-response")
        .and_then(|v| v.get("searchResult3"))
        .and_then(|v| v.get("song"));

    let songs = match song_list {
        Some(serde_json::Value::Array(arr)) => arr,
        _ => return Err(provider_error("Navidrome returned an unexpected response")),
    };

    let mut tracks = Vec::new();
    for song in songs.iter() {
        let id = song
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let title = song
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        // Skip songs with missing or empty id or title
        if id.is_empty() || title.is_empty() {
            continue;
        }

        let artist = song
            .get("artist")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let album = song
            .get("album")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        let duration_secs = song.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let duration_ms = (duration_secs * 1000.0) as u64;

        tracks.push(ProviderTrack {
            id,
            title,
            artist,
            album,
            duration_ms: Some(duration_ms),
            thumbnail_url: None,
        });
    }

    Ok(tracks)
}

pub fn search(
    cfg: &ResolvedConfig,
    query: &str,
    limit: usize,
) -> Result<Vec<ProviderTrack>, AppError> {
    if cfg.secret.is_none() {
        return Err(AppError::new(
            ErrorCode::ProviderNotConfigured,
            "Navidrome needs an API key",
        ));
    }

    let mut url =
        Url::parse(&cfg.base_url).map_err(|_| provider_error("Navidrome invalid base URL"))?;
    url.set_path("/rest/search3");

    url.query_pairs_mut()
        .append_pair("query", query)
        .append_pair("songCount", &limit.to_string())
        .append_pair("artistCount", "0")
        .append_pair("albumCount", "0")
        .append_pair("f", "json")
        .append_pair("v", "1.16.1")
        .append_pair("c", "Muse");

    if let Some(ref secret) = cfg.secret {
        url.query_pairs_mut().append_pair("apiKey", secret);
    }
    if let Some(ref username) = cfg.username {
        url.query_pairs_mut().append_pair("u", username);
    }

    let response = client()
        .get(url)
        .send()
        .map_err(|_| provider_error("Navidrome request failed"))?;

    let body = response
        .text()
        .map_err(|_| provider_error("Failed to read response"))?;

    let value: Value = serde_json::from_str(&body)
        .map_err(|_| provider_error("Navidrome returned non-JSON response"))?;

    parse_search(&value)
}

pub fn stream_url(cfg: &ResolvedConfig, track_id: &str) -> Result<String, AppError> {
    if track_id.trim().is_empty() {
        return Err(AppError::new(
            ErrorCode::InvalidProvider,
            "Track ID is empty",
        ));
    }

    let mut url =
        Url::parse(&cfg.base_url).map_err(|_| provider_error("Navidrome invalid base URL"))?;
    url.set_path("/rest/stream");

    url.query_pairs_mut()
        .append_pair("id", track_id)
        .append_pair("format", "raw");

    if let Some(ref secret) = cfg.secret {
        url.query_pairs_mut().append_pair("apiKey", secret);
    }
    if let Some(ref username) = cfg.username {
        url.query_pairs_mut().append_pair("u", username);
    }

    Ok(url.as_str().to_string())
}

pub fn test(cfg: &ResolvedConfig) -> Result<(), AppError> {
    if cfg.secret.is_none() {
        return Err(AppError::new(
            ErrorCode::ProviderNotConfigured,
            "Navidrome needs an API key",
        ));
    }

    let mut url =
        Url::parse(&cfg.base_url).map_err(|_| provider_error("Navidrome invalid base URL"))?;
    url.set_path("/rest/ping");

    url.query_pairs_mut()
        .append_pair("f", "json")
        .append_pair("v", "1.16.1")
        .append_pair("c", "Muse");

    if let Some(ref secret) = cfg.secret {
        url.query_pairs_mut().append_pair("apiKey", secret);
    }
    if let Some(ref username) = cfg.username {
        url.query_pairs_mut().append_pair("u", username);
    }

    let response = client()
        .get(url)
        .send()
        .map_err(|_| provider_error("Navidrome request failed"))?;

    let body = response
        .text()
        .map_err(|_| provider_error("Failed to read response"))?;

    let value: Value = serde_json::from_str(&body)
        .map_err(|_| provider_error("Navidrome returned non-JSON response"))?;

    let status = value
        .get("subsonic-response")
        .and_then(|v| v.get("status"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| provider_error("Navidrome returned unexpected response format"))?;

    if status != "ok" {
        return Err(provider_error("Navidrome returned an unexpected response"));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::borrow::Cow;

    #[test]
    fn search_parses_songs_with_encoding() {
        let value = json!({
            "subsonic-response": {
                "status": "ok",
                "searchResult3": {
                    "song": [
                        {
                            "id": "1",
                            "title": "Song Title",
                            "artist": "Artist Name",
                            "album": "Album Name",
                            "duration": 210
                        }
                    ]
                }
            }
        });

        let tracks = parse_search(&value).unwrap();
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].id, "1");
        assert_eq!(tracks[0].title, "Song Title");
        assert_eq!(tracks[0].artist, Some("Artist Name".to_string()));
        assert_eq!(tracks[0].album, Some("Album Name".to_string()));
        assert_eq!(tracks[0].duration_ms, Some(210_000));
    }

    #[test]
    fn search_rejects_error_envelope() {
        let value = json!({
            "subsonic-response": {
                "status": "failed",
                "error": {
                    "code": "errAuthorization",
                    "message": "Invalid API key"
                }
            }
        });

        let result = parse_search(&value);
        assert!(result.is_err());
        let err_msg = result.unwrap_err().message;
        assert!(
            !err_msg.contains("apiKey"),
            "message leaked apiKey: {}",
            err_msg
        );
        assert!(
            !err_msg.contains("secret"),
            "message leaked secret: {}",
            err_msg
        );
        assert!(!err_msg.contains("http"), "message leaked url: {}", err_msg);
    }

    #[test]
    fn search_rejects_non_json_shape() {
        let value = json!({
            "hello": "world"
        });

        let result = parse_search(&value);
        assert!(result.is_err());
    }

    #[test]
    fn stream_url_encodes_id_and_uses_raw_format() {
        let cfg = ResolvedConfig {
            base_url: "http://localhost:4533".to_string(),
            username: None,
            secret: Some("nds_test_secret".to_string()),
        };

        let url = stream_url(&cfg, "a&b").unwrap();
        let parsed = Url::parse(&url).unwrap();

        // The raw query string must contain format=raw
        assert!(
            parsed.query().unwrap_or("").contains("format=raw"),
            "URL missing format=raw: {}",
            url
        );

        // The decoded id parameter must be "a&b"
        let id_param = parsed
            .query_pairs()
            .find(|(k, _)| k == "id")
            .map(|(_, v)| v)
            .unwrap_or(Cow::Borrowed(""));
        assert_eq!(
            id_param, "a&b",
            "id parameter should be 'a&b', got: {}",
            id_param
        );
    }

    #[test]
    fn stream_url_rejects_empty_id() {
        let cfg = ResolvedConfig {
            base_url: "http://localhost:4533".to_string(),
            username: None,
            secret: Some("nds_test_secret".to_string()),
        };

        // Whitespace-only track_id
        let result = stream_url(&cfg, "   ");
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().code, ErrorCode::InvalidProvider);

        // Empty track_id
        let result = stream_url(&cfg, "");
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().code, ErrorCode::InvalidProvider);
    }
}
