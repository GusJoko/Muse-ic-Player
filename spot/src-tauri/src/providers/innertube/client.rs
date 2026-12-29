//! InnerTube client with `sw.js_data` session bootstrap, authentic `WEB_REMIX`
//! headers (Metrolist / ArchiveTune pattern), and fallback chain for playback.

use super::models::*;
use super::session;
use crate::error::{AppError, ErrorCode};
use reqwest::blocking::Client;
use serde_json::{Value, json};
use std::time::Duration;

const BASE_URL: &str = "https://music.youtube.com/youtubei/v1";

pub struct InnerTubeClient {
    http: Client,
    client_type: ClientType,
    cookies: Option<String>, // Format: "cookie1=value1; cookie2=value2"
}

impl InnerTubeClient {
    pub fn new(client_type: ClientType) -> Result<Self, AppError> {
        let http = Client::builder()
            .timeout(Duration::from_secs(10))
            .user_agent(client_type.user_agent())
            .build()
            .map_err(|e| {
                AppError::new(
                    ErrorCode::AudioDevice,
                    format!("Failed to create HTTP client: {e}"),
                )
            })?;

        Ok(Self {
            http,
            client_type,
            cookies: None,
        })
    }

    pub fn with_cookies(mut self, cookies: String) -> Self {
        self.cookies = Some(cookies);
        self
    }

    /// Builds an authentic InnerTube `context` payload matching live `sw.js_data`
    /// (`clientVersion`, `visitorData`, `user.lockedSafetyMode`) and returns
    /// `(context, client_version, visitor_data)` for matching HTTP headers.
    fn build_context(&self) -> (Value, String, Option<String>) {
        if self.client_type == ClientType::WebRemix {
            let sess = session::web_remix_session();
            let mut client_obj = json!({
                "clientName": self.client_type.client_name(),
                "clientVersion": sess.client_version,
                "hl": "en",
                "gl": "ID",
            });
            if let Some(ref vd) = sess.visitor_data {
                client_obj["visitorData"] = Value::String(vd.clone());
            }
            let ctx = json!({
                "client": client_obj,
                "user": { "lockedSafetyMode": false },
            });
            (ctx, sess.client_version, sess.visitor_data)
        } else {
            let ver = self.client_type.client_version().to_string();
            let ctx = json!({
                "client": {
                    "clientName": self.client_type.client_name(),
                    "clientVersion": ver,
                    "hl": "en",
                    "gl": "ID",
                }
            });
            (ctx, ver, None)
        }
    }

    /// Get home feed with mood chips + shelves (including public playlists from
    /// Home continuations and Explore/Charts when the initial page only has track shelves).
    pub fn get_home(&self) -> Result<HomeResponse, AppError> {
        let (context, ver, vd) = self.build_context();
        let body = json!({
            "context": context,
            "browseId": "FEmusic_home"
        });

        let url = format!("{BASE_URL}/browse?prettyPrint=false");
        let response = self.post_json(&url, body, &ver, vd.as_deref())?;
        let mut home = super::parser::parse_home(response)?;

        let mut seen_titles: std::collections::HashSet<String> = home
            .shelves
            .iter()
            .map(|s| s.title.trim().to_ascii_lowercase())
            .collect();

        let count_playlist_shelves = |shelves: &[Shelf]| -> usize {
            shelves
                .iter()
                .filter(|s| {
                    s.items
                        .iter()
                        .any(|i| i.item_type == ShelfItemType::Playlist)
                })
                .count()
        };

        // 1) Follow up to 2 Home section-list continuations to pull featured public playlists.
        let mut next_token = home.continuation_token.clone();
        for _ in 0..2 {
            if count_playlist_shelves(&home.shelves) >= 2 {
                break;
            }
            let Some(token) = next_token.take() else {
                break;
            };
            let (ctx, v, vdata) = self.build_context();
            let cont_url = format!(
                "{BASE_URL}/browse?ctoken={token}&continuation={token}&type=next&prettyPrint=false"
            );
            let cont_body = json!({
                "context": ctx,
                "continuation": token,
            });
            if let Ok(cont_resp) = self.post_json(&cont_url, cont_body, &v, vdata.as_deref()) {
                let (more_shelves, following) = super::parser::parse_home_continuation(cont_resp);
                for shelf in more_shelves {
                    let key = shelf.title.trim().to_ascii_lowercase();
                    if !shelf.items.is_empty() && seen_titles.insert(key) {
                        home.shelves.push(shelf);
                    }
                }
                next_token = following;
                home.continuation_token = next_token.clone();
            } else {
                break;
            }
        }

        // 2) Fallback/enrich from `FEmusic_charts` & `FEmusic_explore` if still < 2 public playlist shelves.
        for browse_id in ["FEmusic_charts", "FEmusic_explore"] {
            if count_playlist_shelves(&home.shelves) >= 2 {
                break;
            }
            let (ctx, v, vdata) = self.build_context();
            let extra_body = json!({
                "context": ctx,
                "browseId": browse_id,
            });
            if let Ok(extra_resp) = self.post_json(&url, extra_body, &v, vdata.as_deref())
                && let Ok(parsed) = super::parser::parse_home(extra_resp)
            {
                for shelf in parsed.shelves {
                    let has_playlists = shelf
                        .items
                        .iter()
                        .any(|i| i.item_type == ShelfItemType::Playlist);
                    if !has_playlists {
                        continue;
                    }
                    let key = shelf.title.trim().to_ascii_lowercase();
                    if seen_titles.insert(key) {
                        home.shelves.push(shelf);
                    }
                }
            }
        }

        // Keep Home scannable while preserving all primary shelves + public playlists.
        home.shelves.truncate(8);
        Ok(home)
    }

    /// Browse by mood chip params
    pub fn browse_by_mood(&self, params: &str) -> Result<HomeResponse, AppError> {
        let (context, ver, vd) = self.build_context();
        let body = json!({
            "context": context,
            "browseId": "FEmusic_home",
            "params": params
        });

        let url = format!("{BASE_URL}/browse?prettyPrint=false");
        let response = self.post_json(&url, body, &ver, vd.as_deref())?;

        super::parser::parse_home(response)
    }

    /// Load more items for a shelf (continuation)
    pub fn load_continuation(&self, token: &str) -> Result<Vec<ShelfItem>, AppError> {
        let (context, ver, vd) = self.build_context();
        let body = json!({
            "context": context,
            "continuation": token
        });

        let url = format!("{BASE_URL}/browse?prettyPrint=false");
        let response = self.post_json(&url, body, &ver, vd.as_deref())?;

        super::parser::parse_continuation(response)
    }

    /// Search YouTube Music (respects shared `/search` 403 cooldown circuit breaker).
    pub fn search(&self, query: &str) -> Result<SearchResponse, AppError> {
        if session::is_search_cooling_down() {
            return Err(AppError::new(
                ErrorCode::ProviderError,
                "YouTube Music search is cooling down after HTTP 403/429.",
            ));
        }
        let (context, ver, vd) = self.build_context();
        let body = json!({
            "context": context,
            "query": query
        });

        let url = format!("{BASE_URL}/search?prettyPrint=false");
        match self.post_json(&url, body, &ver, vd.as_deref()) {
            Ok(response) => {
                session::clear_search_cooldown();
                let mut parsed = super::parser::parse_search(response)?;
                // Re-rank studio originals above covers/karaoke/nightcore/sped-up/remix
                // and collapse semantic duplicates (e.g. Single vs Official MV).
                let tagged: Vec<_> = parsed
                    .tracks
                    .into_iter()
                    .map(|t| {
                        let title = t.title.clone();
                        let artist = t.artist.clone();
                        let is_official = t.album.is_some() || t.album_id.is_some();
                        (t, title, artist, is_official)
                    })
                    .collect();
                parsed.tracks = crate::ranking::rerank_and_dedupe(query, tagged);
                Ok(parsed)
            }
            Err(err) => {
                if err.message.contains("403") || err.message.contains("429") {
                    session::note_search_rate_limited();
                }
                Err(err)
            }
        }
    }

    /// Fetch live autocomplete query completions and direct entity hits for the search bar.
    pub fn get_search_suggestions(
        &self,
        input: &str,
    ) -> Result<SearchSuggestionsResponse, AppError> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Ok(SearchSuggestionsResponse::default());
        }
        let (context, ver, vd) = self.build_context();
        let body = json!({
            "context": context,
            "input": trimmed
        });

        let url = format!("{BASE_URL}/music/get_search_suggestions?prettyPrint=false");
        let response = self.post_json(&url, body, &ver, vd.as_deref())?;

        super::parser::parse_search_suggestions(response)
    }

    /// Browse a YouTube Music playlist (`VLPL...`, `RDCLAK...`) or album (`MPREb_...`).
    pub fn browse_collection(&self, browse_id: &str) -> Result<BrowseCollection, AppError> {
        let trimmed = browse_id.trim();
        if trimmed.is_empty()
            || trimmed.len() > 128
            || !trimmed
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(AppError::new(
                ErrorCode::InvalidProvider,
                "Invalid playlist or album id",
            ));
        }
        let normalized = if trimmed.starts_with("PL") || trimmed.starts_with("RDCLAK") {
            format!("VL{trimmed}")
        } else {
            trimmed.to_string()
        };
        let (context, ver, vd) = self.build_context();
        let body = json!({
            "context": context,
            "browseId": normalized
        });

        let url = format!("{BASE_URL}/browse?prettyPrint=false");
        let response = self.post_json(&url, body, &ver, vd.as_deref())?;

        super::parser::parse_browse_collection(&normalized, response)
    }

    /// Browse a YouTube Music artist channel (`UC...`).
    pub fn browse_artist(&self, browse_id: &str) -> Result<BrowseArtist, AppError> {
        let trimmed = browse_id.trim();
        if trimmed.is_empty()
            || trimmed.len() > 128
            || !trimmed
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(AppError::new(
                ErrorCode::InvalidProvider,
                "Invalid artist id",
            ));
        }
        let (context, ver, vd) = self.build_context();
        let body = json!({
            "context": context,
            "browseId": trimmed
        });
        let url = format!("{BASE_URL}/browse?prettyPrint=false");
        let response = self.post_json(&url, body, &ver, vd.as_deref())?;
        super::parser::parse_browse_artist(trimmed, response)
    }

    /// Get stream URL for a track
    pub fn get_stream_url(&self, video_id: &str) -> Result<String, AppError> {
        let (context, ver, vd) = self.build_context();
        let body = json!({
            "context": context,
            "videoId": video_id
        });

        let url = format!("{BASE_URL}/player?prettyPrint=false");
        let response = self.post_json(&url, body, &ver, vd.as_deref())?;

        let player: PlayerResponse = serde_json::from_value(response).map_err(|e| {
            AppError::new(
                ErrorCode::DecodeFailed,
                format!("Failed to parse player response: {e}"),
            )
        })?;

        if player.playability_status.status != "OK" {
            return Err(AppError::new(
                ErrorCode::DecodeFailed,
                format!(
                    "Playback not available: {}",
                    player.playability_status.reason.unwrap_or_default()
                ),
            ));
        }

        let streaming_data = player
            .streaming_data
            .ok_or_else(|| AppError::new(ErrorCode::DecodeFailed, "No streaming data available"))?;

        let opus_format = streaming_data
            .adaptive_formats
            .iter()
            .filter(|f| f.mime_type.contains("opus"))
            .max_by_key(|f| f.bitrate)
            .ok_or_else(|| AppError::new(ErrorCode::DecodeFailed, "No Opus format found"))?;

        opus_format.url.clone().ok_or_else(|| {
            AppError::new(
                ErrorCode::DecodeFailed,
                "Stream URL encrypted (need auth cookies)",
            )
        })
    }

    /// POST JSON request with authentic YouTube Music desktop headers & optional cookies
    fn post_json(
        &self,
        url: &str,
        body: serde_json::Value,
        client_version: &str,
        visitor_data: Option<&str>,
    ) -> Result<serde_json::Value, AppError> {
        let mut req = self
            .http
            .post(url)
            .header("Content-Type", "application/json")
            .header("Origin", "https://music.youtube.com")
            .header("X-Origin", "https://music.youtube.com")
            .header("Referer", "https://music.youtube.com/")
            .header("Accept-Language", "en-US,en;q=0.9")
            .json(&body);

        if self.client_type == ClientType::WebRemix {
            req = req
                .header("X-YouTube-Client-Name", "67")
                .header("X-YouTube-Client-Version", client_version);
        }

        if let Some(vd) = visitor_data {
            req = req.header("X-Goog-Visitor-Id", vd);
        }

        if let Some(ref cookies) = self.cookies {
            req = req.header("Cookie", cookies);
        }

        let response = req.send().map_err(|e| {
            AppError::new(
                ErrorCode::AudioDevice,
                format!("InnerTube request failed: {e}"),
            )
        })?;

        let status = response.status();
        if status.as_u16() == 403 || status.as_u16() == 429 {
            session::invalidate_session();
            return Err(AppError::new(
                ErrorCode::ProviderError,
                format!(
                    "YouTube Music temporarily rate-limited this request (HTTP {}). Try again in a moment.",
                    status.as_u16()
                ),
            ));
        }
        if !status.is_success() {
            return Err(AppError::new(
                ErrorCode::AudioDevice,
                format!("InnerTube returned HTTP {}", status.as_u16()),
            ));
        }

        response.json().map_err(|e| {
            AppError::new(
                ErrorCode::DecodeFailed,
                format!("Failed to parse JSON: {e}"),
            )
        })
    }
}

/// Fallback client chain: try WEB_REMIX → VISIONOS → IOS → ANDROID_VR
pub struct FallbackClient {
    clients: Vec<InnerTubeClient>,
}

impl FallbackClient {
    pub fn new(cookies: Option<String>) -> Result<Self, AppError> {
        let client_types = vec![
            ClientType::WebRemix,
            ClientType::VisionOS,
            ClientType::Ios,
            ClientType::AndroidVR,
        ];

        let clients: Result<Vec<_>, _> = client_types
            .into_iter()
            .map(|ct| {
                let mut client = InnerTubeClient::new(ct)?;
                if let Some(ref c) = cookies {
                    client = client.with_cookies(c.clone());
                }
                Ok(client)
            })
            .collect();

        Ok(Self { clients: clients? })
    }

    /// Primary `WEB_REMIX` client for browse/search/suggestions (avoids wasting
    /// 3 extra failing requests on player-only clients or HTTP 403/429).
    pub fn primary(&self) -> Result<&InnerTubeClient, AppError> {
        self.clients
            .first()
            .ok_or_else(|| AppError::new(ErrorCode::AudioDevice, "No InnerTube client available"))
    }

    /// Try operation with fallback (used for playback/stream fallback).
    pub fn try_with_fallback<F, T>(&self, mut op: F) -> Result<T, AppError>
    where
        F: FnMut(&InnerTubeClient) -> Result<T, AppError>,
    {
        let mut last: Option<AppError> = None;
        for client in &self.clients {
            match op(client) {
                Ok(result) => return Ok(result),
                Err(e) => {
                    eprintln!("InnerTube {:?} failed: {}", client.client_type, e.message);
                    let stop = e.message.contains("403") || e.message.contains("429");
                    last = Some(e);
                    if stop {
                        break;
                    }
                    continue;
                }
            }
        }

        Err(last.unwrap_or_else(|| {
            AppError::new(ErrorCode::AudioDevice, "All InnerTube clients failed")
        }))
    }
}
