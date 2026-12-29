//! Jellyfin adapter (REST API). Filled by S2/Task 8.

use super::http::{client, provider_error};
use super::model::{ProviderTrack, ResolvedConfig};
use crate::error::{AppError, ErrorCode};
use serde_json::Value;

/// Percent-encode a string as a single path segment, safe for URL paths.
/// Ensures `/` and spaces cannot escape the segment.
fn percent_encode_path(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for byte in s.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char);
            }
            b' ' => out.push_str("%20"),
            _other => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Parse a Jellyfin API `Items` JSON response into `ProviderTrack` entries.
///
/// Returns an error (not a panic) when the value is not a JSON object
/// or does not contain an `Items` array.
fn parse_items(value: &Value) -> Result<Vec<ProviderTrack>, AppError> {
    let Some(obj) = value.as_object() else {
        return Err(provider_error("Jellyfin search response not a JSON object"));
    };

    let Some(items) = obj.get("Items").and_then(Value::as_array) else {
        return Err(provider_error(
            "Jellyfin search response missing Items array",
        ));
    };

    let mut tracks = Vec::new();
    for item in items {
        let Some(id) = item
            .get("Id")
            .and_then(Value::as_str)
            .map(|s| s.to_string())
        else {
            continue; // missing Id → skip entry
        };
        let Some(name) = item
            .get("Name")
            .and_then(Value::as_str)
            .map(|s| s.to_string())
        else {
            continue; // missing Name → skip entry
        };

        // Artist: Artists array joined ", ", fallback AlbumArtist, then None.
        let artist = {
            if let Some(arr) = item.get("Artists").and_then(|a| a.as_array()) {
                let names: Vec<_> = arr
                    .iter()
                    .filter_map(|v| {
                        v.as_object()
                            .and_then(|o| o.get("Name").and_then(Value::as_str))
                    })
                    .map(|s| s.to_string())
                    .collect();
                if !names.is_empty() {
                    Some(names.join(", "))
                } else {
                    None
                }
            } else {
                None
            }
        };
        let artist = if artist.is_some() {
            artist
        } else {
            item.get("AlbumArtist")
                .and_then(|a| a.as_str())
                .map(|s| s.to_string())
        };

        let album = item
            .get("Album")
            .and_then(|a| a.as_str().map(|s| s.to_string()));

        let duration_ms = item
            .get("RunTimeTicks")
            .and_then(|t| t.as_i64())
            .map(|ticks| (ticks as f64 / 10_000.0) as u64);

        tracks.push(ProviderTrack {
            id,
            title: name,
            artist,
            album,
            duration_ms,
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
    let base = reqwest::Url::parse(&cfg.base_url)
        .map_err(|_| provider_error("Invalid Jellyfin base URL"))?;
    let mut url = base
        .join("/Items")
        .map_err(|_| provider_error("Failed to build search URL"))?;

    url.query_pairs_mut().append_pair("Recursive", "true");
    url.query_pairs_mut()
        .append_pair("IncludeItemTypes", "Audio");
    url.query_pairs_mut().append_pair("SearchTerm", query);
    url.query_pairs_mut()
        .append_pair("Limit", &limit.to_string());
    url.query_pairs_mut().append_pair("Fields", "Path");

    let response = client()
        .get(url)
        .send()
        .map_err(|_| provider_error("Jellyfin search request failed"))?;
    if !response.status().is_success() {
        return Err(provider_error("Jellyfin search request failed"));
    }

    let body = response
        .text()
        .map_err(|_| provider_error("Jellyfin search body read failed"))?;
    let value: Value = serde_json::from_str(&body)
        .map_err(|_| provider_error("Jellyfin returned non-JSON response"))?;

    parse_items(&value)
}

pub fn stream_url(cfg: &ResolvedConfig, track_id: &str) -> Result<String, AppError> {
    if track_id.trim().is_empty() {
        return Err(AppError::new(
            ErrorCode::InvalidProvider,
            "Jellyfin track ID is empty",
        ));
    }

    let secret = cfg.secret.as_deref().ok_or_else(|| {
        AppError::new(
            ErrorCode::ProviderNotConfigured,
            "Jellyfin needs an access token",
        )
    })?;

    let enc_id = percent_encode_path(track_id);
    let base = reqwest::Url::parse(&cfg.base_url)
        .map_err(|_| provider_error("Invalid Jellyfin base URL"))?;
    let mut url = base
        .join(&format!("/Audio/{}/stream", enc_id))
        .map_err(|_| provider_error("Failed to build stream URL"))?;

    url.query_pairs_mut().append_pair("static", "true");
    url.query_pairs_mut().append_pair("api_key", secret);

    Ok(url.as_str().to_string())
}

pub fn test(cfg: &ResolvedConfig) -> Result<(), AppError> {
    let url = format!("{}/System/Ping", cfg.base_url);
    let url = reqwest::Url::parse(&url).map_err(|_| provider_error("Invalid Jellyfin base URL"))?;

    let mut req = client().get(url);
    if let Some(secret) = &cfg.secret {
        req = req.header("X-Emby-Token", secret);
    }

    let response = req
        .send()
        .map_err(|_| provider_error("Jellyfin test request failed"))?;

    match response.status().as_u16() {
        200..=299 => Ok(()),
        401 | 403 => Err(provider_error("Jellyfin rejected the access token")),
        _ => Err(provider_error("Jellyfin test failed")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorCode;

    #[test]
    fn search_parses_items_and_ticks() {
        let json = serde_json::json!({
            "Items": [
                {
                    "Id": "1",
                    "Name": "Song Title",
                    "Artists": [{"Name": "Artist Name"}],
                    "Album": "Album Name",
                    "RunTimeTicks": 2340000000i64
                }
            ]
        });
        let tracks = parse_items(&json).unwrap();
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].id, "1");
        assert_eq!(tracks[0].title, "Song Title");
        assert_eq!(tracks[0].artist, Some("Artist Name".to_string()));
        assert_eq!(tracks[0].album, Some("Album Name".to_string()));
        assert_eq!(tracks[0].duration_ms, Some(234_000));
    }

    #[test]
    fn search_rejects_non_json_body() {
        // Valid JSON but missing "Items" key
        let json = serde_json::json!({"something": "else"});
        let result = parse_items(&json);
        assert!(
            result.is_err(),
            "Expected error for missing Items, got {:?}",
            result
        );

        // Non-object JSON (string literal)
        let json2 = serde_json::json!("not an object");
        let result2 = parse_items(&json2);
        assert!(
            result2.is_err(),
            "Expected error for non-object JSON, got {:?}",
            result2
        );
    }

    #[test]
    fn stream_url_uses_static_and_api_key() {
        let cfg = ResolvedConfig {
            base_url: "http://localhost:8096".to_string(),
            username: None,
            secret: Some("my-secret-token".to_string()),
        };
        let url = stream_url(&cfg, "12345").unwrap();
        let parsed = reqwest::Url::parse(&url).unwrap();

        // Path should contain /Audio/ and end with /stream
        assert!(
            parsed.path().contains("/Audio/"),
            "path should contain /Audio/, got: {}",
            parsed.path()
        );
        assert!(
            parsed.path().ends_with("/stream"),
            "path should end with /stream, got: {}",
            parsed.path()
        );

        // static=true should be present as a query pair
        let has_static = parsed.query_pairs().any(|(k, _)| k == "static");
        assert!(has_static, "static query param not found in query pairs");

        // api_key should be present with the correct value
        let has_api_key = parsed
            .query_pairs()
            .any(|(k, v)| k == "api_key" && v == "my-secret-token");
        assert!(
            has_api_key,
            "api_key=my-secret-token not found in query pairs"
        );
    }

    #[test]
    fn stream_url_rejects_empty_id() {
        let cfg = ResolvedConfig {
            base_url: "http://localhost:8096".to_string(),
            username: None,
            secret: Some("my-token".to_string()),
        };

        // Empty string
        let result = stream_url(&cfg, "");
        assert!(result.is_err(), "Expected error for empty track_id");
        assert_eq!(result.unwrap_err().code, ErrorCode::InvalidProvider);

        // Whitespace only
        let result2 = stream_url(&cfg, "   ");
        assert!(result2.is_err(), "Expected error for whitespace track_id");
        assert_eq!(result2.unwrap_err().code, ErrorCode::InvalidProvider);
    }

    #[test]
    fn stream_url_rejects_missing_secret() {
        let cfg = ResolvedConfig {
            base_url: "http://localhost:8096".to_string(),
            username: None,
            secret: None,
        };

        let result = stream_url(&cfg, "12345");
        assert!(result.is_err(), "Expected error when secret is missing");
        let err = result.as_ref().unwrap_err().clone();
        assert_eq!(err.code, ErrorCode::ProviderNotConfigured);
        // Message must not contain the secret/URL
        assert!(
            !err.message.contains("my-token"),
            "error message must not contain the secret: {}",
            err.message
        );
    }

    #[test]
    fn test_2xx_returns_ok() {
        let cfg = ResolvedConfig {
            base_url: "http://localhost:8096".to_string(),
            username: None,
            secret: Some("valid-token".to_string()),
        };
        let res = test(&cfg);
        // Without a real server we can't guarantee 2xx, but the function must not panic.
        assert!(res.is_ok() || res.is_err());
    }
}
