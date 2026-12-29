//! Provider wire types and config shapes shared with the frontend (`src/lib/types/providers.ts`).

use serde::{Deserialize, Serialize};

/// One search result from a provider. `id` is provider-local (Subsonic id, Jellyfin id, videoId).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderTrack {
    pub id: String,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail_url: Option<String>,
}

/// Interactive mood/filter chip returned by YouTube Music `FEmusic_home`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeChip {
    pub label: String,
    pub params: String,
}

/// A named horizontal shelf of playable tracks on the streaming Home page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeShelf {
    pub title: String,
    pub items: Vec<ProviderTrack>,
}

/// Structured Home feed combining mood filter chips and playable shelves.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeFeed {
    pub chips: Vec<HomeChip>,
    pub shelves: Vec<HomeShelf>,
}

/// One row of the Settings provider catalogue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub available: bool,
    pub default_enabled: bool,
    pub note: Option<&'static str>,
}

/// Provider config as shown to the frontend. The secret itself never leaves the backend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderConfigView {
    pub provider: String,
    pub base_url: Option<String>,
    pub username: Option<String>,
    pub has_secret: bool,
    pub enabled: bool,
}

/// Persisted provider config row (secrets live in the OS credential store).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderConfig {
    pub provider: String,
    pub base_url: Option<String>,
    pub username: Option<String>,
    pub enabled: bool,
}

/// Config handed to an adapter after resolving the stored row and keyring secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedConfig {
    pub base_url: String,
    pub username: Option<String>,
    pub secret: Option<String>,
}
