//! InnerTube data models

use serde::{Deserialize, Serialize};

/// Home feed response with mood chips + shelves
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeResponse {
    pub mood_chips: Vec<MoodChip>,
    pub shelves: Vec<Shelf>,
    pub continuation_token: Option<String>,
}

/// Mood filter chip (Energize, Relax, Focus, etc.)
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoodChip {
    pub id: String,
    pub title: String,
    /// Browse params for filtering by this mood
    pub params: String,
}

/// Horizontal shelf with multiple items
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shelf {
    pub id: String,
    pub title: String, // "Song mixes", "Favorit selamanya", etc.
    pub items: Vec<ShelfItem>,
    pub continuation_token: Option<String>,
}

/// Item within a shelf
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShelfItem {
    #[serde(rename = "itemType")]
    pub item_type: ShelfItemType,
    pub id: String,
    pub title: String,
    pub subtitle: Option<String>, // Artist or description
    #[serde(rename = "thumbnailUrl")]
    pub artwork_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ShelfItemType {
    Track,
    Album,
    Playlist,
    Artist,
}

/// Search result
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    pub tracks: Vec<Track>,
    pub albums: Vec<Album>,
    pub artists: Vec<Artist>,
    pub playlists: Vec<Playlist>,
}

/// Direct entity hit inside live search autocomplete suggestions (Artist, Song, Album, Playlist).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchSuggestionEntity {
    pub item_type: ShelfItemType,
    pub id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub artwork_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album_id: Option<String>,
}

/// Live search autocomplete suggestions: keyword completions + direct entity hits.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchSuggestionsResponse {
    pub queries: Vec<String>,
    pub items: Vec<SearchSuggestionEntity>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String, // Video ID
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
    pub artwork_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Album {
    pub id: String,
    pub title: String,
    pub artist: Option<String>,
    pub year: Option<u32>,
    pub artwork_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Artist {
    pub id: String,
    pub name: String,
    pub artwork_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub track_count: Option<u32>,
    pub artwork_url: Option<String>,
}

/// Detail view for a browsed YouTube Music playlist or album.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowseCollection {
    pub id: String,
    pub kind: String, // "playlist" | "album"
    pub title: String,
    pub subtitle: Option<String>,
    pub description: Option<String>,
    pub artwork_url: Option<String>,
    pub tracks: Vec<Track>,
}

/// Detail view for a browsed YouTube Music artist (`UC...`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowseArtist {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub banner_url: Option<String>,
    pub latest_release: Option<Album>,
    pub top_songs: Vec<Track>,
    pub albums: Vec<Album>,
}

/// Player response with stream URLs
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerResponse {
    pub playability_status: PlayabilityStatus,
    pub streaming_data: Option<StreamingData>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayabilityStatus {
    pub status: String, // "OK", "UNPLAYABLE", "LOGIN_REQUIRED"
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingData {
    pub adaptive_formats: Vec<AdaptiveFormat>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdaptiveFormat {
    pub mime_type: String,
    pub bitrate: u32,
    /// Direct URL; ciphered formats omit it and are skipped (never deciphered).
    pub url: Option<String>,
}

/// InnerTube client types (fallback chain)
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ClientType {
    WebRemix,  // Primary: desktop YouTube Music
    VisionOS,  // Fallback 1
    Ios,       // Fallback 2
    AndroidVR, // Fallback 3
}

impl ClientType {
    pub fn client_name(&self) -> &'static str {
        match self {
            Self::WebRemix => "WEB_REMIX",
            Self::VisionOS => "VISIONOS",
            Self::Ios => "IOS",
            Self::AndroidVR => "ANDROID_VR",
        }
    }

    pub fn client_version(&self) -> &'static str {
        match self {
            Self::WebRemix => super::session::FALLBACK_WEB_REMIX_VERSION,
            Self::VisionOS => "1.0",
            Self::Ios => "19.49.3",
            Self::AndroidVR => "1.0",
        }
    }

    pub fn user_agent(&self) -> &'static str {
        match self {
            Self::WebRemix => super::session::CHROME_UA,
            Self::VisionOS => "Muse/0.1.0 (visionOS)",
            Self::Ios => "com.google.ios.youtube/19.49.3 (iPhone; U; CPU iOS 15_0 like Mac OS X)",
            Self::AndroidVR => "Muse/0.1.0 (AndroidVR)",
        }
    }
}
