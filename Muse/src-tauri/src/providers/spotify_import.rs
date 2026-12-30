//! Public Spotify playlist metadata importer (metadata-only, no audio downloaded).
//!
//! Fetches Spotify's public embed page (`https://open.spotify.com/embed/playlist/{id}`)
//! with a polite identifying User-Agent, parses the embedded `__NEXT_DATA__` JSON for
//! playlist name and track metadata (title, artist, duration), and never bypasses
//! authentication or downloads copyrighted audio (see AGENTS.md).

use std::time::Duration;

use reqwest::blocking::Client;
use serde_json::Value;

use crate::error::{AppError, ErrorCode};

const USER_AGENT: &str = "Muse/0.1.0 (desktop music player; public metadata import)";
const MAX_PLAYLIST_TRACKS: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpotifyTrackMeta {
    pub title: String,
    pub artist: String,
    pub duration_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpotifyPlaylistMeta {
    pub id: String,
    pub name: String,
    pub tracks: Vec<SpotifyTrackMeta>,
}

/// Strictly validates a Spotify playlist URL or URI and returns its 22-char base62 ID.
/// Accepted formats:
/// - `https://open.spotify.com/playlist/{id}[?...]`
/// - `https://open.spotify.com/embed/playlist/{id}[?...]`
/// - `https://open.spotify.com/intl-xx/playlist/{id}[?...]`
/// - `spotify:playlist:{id}`
pub fn parse_spotify_playlist_id(input: &str) -> Result<String, AppError> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.len() > 512 {
        return Err(AppError::new(
            ErrorCode::InvalidProvider,
            "Enter a valid public Spotify playlist URL",
        ));
    }

    let candidate: String = if let Some(rest) = trimmed.strip_prefix("spotify:playlist:") {
        rest.split(['?', '#', '&', ':'])
            .next()
            .unwrap_or("")
            .to_string()
    } else {
        let url = reqwest::Url::parse(trimmed).map_err(|_| {
            AppError::new(
                ErrorCode::InvalidProvider,
                "Enter a valid public Spotify playlist URL (https://open.spotify.com/playlist/...)",
            )
        })?;
        if url.scheme() != "https" && url.scheme() != "http" {
            return Err(AppError::new(
                ErrorCode::InvalidProvider,
                "Spotify playlist URL must use https",
            ));
        }
        let host = url.host_str().unwrap_or("").to_ascii_lowercase();
        if host != "open.spotify.com" && host != "play.spotify.com" {
            return Err(AppError::new(
                ErrorCode::InvalidProvider,
                "Only open.spotify.com playlist links are supported",
            ));
        }
        let segments: Vec<&str> = url
            .path_segments()
            .map(|s| s.filter(|seg| !seg.is_empty()).collect())
            .unwrap_or_default();
        let playlist_pos = segments.iter().position(|seg| *seg == "playlist");
        match playlist_pos.and_then(|pos| segments.get(pos + 1)) {
            Some(id) => (*id).to_string(),
            None => {
                return Err(AppError::new(
                    ErrorCode::InvalidProvider,
                    "URL does not point to a Spotify playlist",
                ));
            }
        }
    };

    if candidate.len() == 22 && candidate.bytes().all(|b| b.is_ascii_alphanumeric()) {
        Ok(candidate)
    } else {
        Err(AppError::new(
            ErrorCode::InvalidProvider,
            "Invalid Spotify playlist ID",
        ))
    }
}

/// Fetches public playlist metadata from Spotify's public embed page.
pub fn fetch_public_playlist(playlist_id: &str) -> Result<SpotifyPlaylistMeta, AppError> {
    if playlist_id.len() != 22 || !playlist_id.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(AppError::new(
            ErrorCode::InvalidProvider,
            "Invalid Spotify playlist ID",
        ));
    }

    let client = Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent(USER_AGENT)
        .build()
        .map_err(|e| {
            AppError::new(
                ErrorCode::ProviderError,
                format!("Failed to create HTTP client: {e}"),
            )
        })?;

    let url = format!("https://open.spotify.com/embed/playlist/{playlist_id}");
    let response = client
        .get(&url)
        .header("Accept", "text/html,application/xhtml+xml")
        .header("Accept-Language", "en-US,en;q=0.9")
        .send()
        .map_err(|e| {
            AppError::new(
                ErrorCode::ProviderError,
                format!("Could not reach Spotify: {e}"),
            )
        })?;

    let status = response.status();
    if status.as_u16() == 404 {
        return Err(AppError::new(
            ErrorCode::ProviderError,
            "Spotify playlist not found or is private",
        ));
    }
    if !status.is_success() {
        return Err(AppError::new(
            ErrorCode::ProviderError,
            format!("Spotify returned HTTP {}", status.as_u16()),
        ));
    }

    let html = response.text().map_err(|e| {
        AppError::new(
            ErrorCode::ProviderError,
            format!("Failed to read Spotify page: {e}"),
        )
    })?;

    parse_embed_html(playlist_id, &html)
}

/// Extracts `<script id="__NEXT_DATA__" ...>` JSON from Spotify embed HTML and parses tracks.
pub fn parse_embed_html(playlist_id: &str, html: &str) -> Result<SpotifyPlaylistMeta, AppError> {
    let marker = "id=\"__NEXT_DATA__\"";
    let marker_pos = html.find(marker).ok_or_else(|| {
        AppError::new(
            ErrorCode::ProviderError,
            "Could not read playlist metadata from Spotify (playlist may be private or layout changed)",
        )
    })?;
    let after_marker = &html[marker_pos..];
    let tag_end = after_marker.find('>').ok_or_else(|| {
        AppError::new(
            ErrorCode::ProviderError,
            "Malformed Spotify metadata script tag",
        )
    })?;
    let json_start = &after_marker[tag_end + 1..];
    let script_close = json_start.find("</script>").ok_or_else(|| {
        AppError::new(
            ErrorCode::ProviderError,
            "Unterminated Spotify metadata script tag",
        )
    })?;
    let json_str = json_start[..script_close].trim();
    let root: Value = serde_json::from_str(json_str).map_err(|e| {
        AppError::new(
            ErrorCode::ProviderError,
            format!("Failed to parse Spotify playlist JSON: {e}"),
        )
    })?;

    parse_embed_next_data(playlist_id, &root)
}

pub fn parse_embed_next_data(
    playlist_id: &str,
    root: &Value,
) -> Result<SpotifyPlaylistMeta, AppError> {
    let entity = root
        .get("props")
        .and_then(|p| p.get("pageProps"))
        .and_then(|p| p.get("state"))
        .and_then(|s| s.get("data"))
        .and_then(|d| d.get("entity"))
        .ok_or_else(|| {
            AppError::new(
                ErrorCode::ProviderError,
                "Spotify playlist is private or unavailable",
            )
        })?;

    let name = entity
        .get("name")
        .or_else(|| entity.get("title"))
        .and_then(|v| v.as_str())
        .map(normalize_whitespace)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Spotify Playlist".to_string());

    let raw_list = entity
        .get("trackList")
        .and_then(|v| v.as_array())
        .ok_or_else(|| {
            AppError::new(
                ErrorCode::ProviderError,
                "No public tracks found in this Spotify playlist",
            )
        })?;

    let mut tracks = Vec::new();
    for entry in raw_list.iter().take(MAX_PLAYLIST_TRACKS) {
        let Some(title) = entry
            .get("title")
            .and_then(|v| v.as_str())
            .map(normalize_whitespace)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let artist = entry
            .get("subtitle")
            .and_then(|v| v.as_str())
            .map(normalize_whitespace)
            .unwrap_or_default();
        let duration_ms = entry.get("duration").and_then(|v| v.as_u64());
        tracks.push(SpotifyTrackMeta {
            title,
            artist,
            duration_ms,
        });
    }

    if tracks.is_empty() {
        return Err(AppError::new(
            ErrorCode::ProviderError,
            "No importable tracks found in this Spotify playlist",
        ));
    }

    Ok(SpotifyPlaylistMeta {
        id: playlist_id.to_string(),
        name,
        tracks,
    })
}

fn normalize_whitespace(raw: &str) -> String {
    raw.replace('\u{a0}', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_spotify_playlist_urls_and_uris() {
        assert_eq!(
            parse_spotify_playlist_id(
                "https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=abcdef1234"
            )
            .unwrap(),
            "37i9dQZF1DXcBWIGoYBM5M"
        );
        assert_eq!(
            parse_spotify_playlist_id(
                "https://open.spotify.com/embed/playlist/37i9dQZF1DXcBWIGoYBM5M"
            )
            .unwrap(),
            "37i9dQZF1DXcBWIGoYBM5M"
        );
        assert_eq!(
            parse_spotify_playlist_id(
                "https://open.spotify.com/intl-id/playlist/37i9dQZF1DXcBWIGoYBM5M"
            )
            .unwrap(),
            "37i9dQZF1DXcBWIGoYBM5M"
        );
        assert_eq!(
            parse_spotify_playlist_id("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M").unwrap(),
            "37i9dQZF1DXcBWIGoYBM5M"
        );
    }

    #[test]
    fn rejects_invalid_or_non_spotify_urls() {
        assert!(parse_spotify_playlist_id("").is_err());
        assert!(
            parse_spotify_playlist_id("https://example.com/playlist/37i9dQZF1DXcBWIGoYBM5M")
                .is_err()
        );
        assert!(
            parse_spotify_playlist_id("https://open.spotify.com/track/37i9dQZF1DXcBWIGoYBM5M")
                .is_err()
        );
        assert!(parse_spotify_playlist_id("https://open.spotify.com/playlist/too_short").is_err());
    }

    #[test]
    fn parse_embed_html_extracts_playlist_and_tracks() {
        let html = r#"
        <!doctype html>
        <html>
          <body>
            <script id="__NEXT_DATA__" type="application/json">
              {
                "props": {
                  "pageProps": {
                    "state": {
                      "data": {
                        "entity": {
                          "name": "Late Night Vibes",
                          "trackList": [
                            {
                              "title": "Goodbye Molten",
                              "subtitle": "Yorushika",
                              "duration": 295000
                            },
                            {
                              "title": "Blinding Lights",
                              "subtitle": "The\u00a0Weeknd",
                              "duration": 200040
                            }
                          ]
                        }
                      }
                    }
                  }
                }
              }
            </script>
          </body>
        </html>
        "#;

        let parsed = parse_embed_html("37i9dQZF1DXcBWIGoYBM5M", html).unwrap();
        assert_eq!(parsed.name, "Late Night Vibes");
        assert_eq!(parsed.tracks.len(), 2);
        assert_eq!(parsed.tracks[0].title, "Goodbye Molten");
        assert_eq!(parsed.tracks[0].artist, "Yorushika");
        assert_eq!(parsed.tracks[0].duration_ms, Some(295000));
        assert_eq!(parsed.tracks[1].artist, "The Weeknd");
    }
}
