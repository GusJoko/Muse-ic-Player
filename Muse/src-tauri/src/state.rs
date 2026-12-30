use serde::{Deserialize, Serialize};

/// Mirrors `src/lib/types/playback.ts`. Keep both sides in sync.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlaybackStatus {
    #[default]
    Idle,
    Loading,
    Playing,
    Paused,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

/// One playable entry of the queue. Built by the command layer from the database;
/// `path` stays backend-only (`skip`) so the UI never receives filesystem paths.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueItem {
    pub id: i64,
    pub title: String,
    pub artist: Option<String>,
    pub duration_ms: Option<u64>,
    /// Album name: UI metadata (Now Playing subtitle) and the SMTC title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    /// Validated provider artwork URL. `null` for local tracks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumbnail_url: Option<String>,
    /// True when injected into the queue by Smart Shuffle based on playlist taste.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub recommended: bool,
    /// Provider streaming URL (e.g. Navidrome/Jellyfin stream) — backend only.
    #[serde(skip)]
    pub stream_url: Option<String>,
    /// `(provider, external_id)` for streaming tracks — backend only, used to
    /// save metadata to Liked Songs / playlists without exposing internal ids.
    #[serde(skip)]
    pub provider_ref: Option<(String, String)>,
    // Backend-only; never sent to or read from the frontend.
    #[serde(skip)]
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackState {
    pub status: PlaybackStatus,
    /// Database track id of the current (or last attempted) queue entry.
    pub track_id: Option<i64>,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub volume: f32,
    pub shuffle: bool,
    /// Spotify-style Smart Shuffle: weaves taste-matched recommendations into the active playlist queue.
    #[serde(default)]
    pub smart_shuffle: bool,
    pub repeat_mode: RepeatMode,
    /// Full upcoming playback order as set by `set_queue`/`play_track`.
    pub queue: Vec<QueueItem>,
    /// Position of the current track inside `queue`; `None` while idle.
    pub queue_index: Option<usize>,
    /// Bitrate of the current audio in bits per second, when known (mpv streams
    /// report it on load; local files via metadata). Omitted when unknown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bitrate: Option<u64>,
    /// Audio sample rate in Hz (e.g. 48000, 44100), when known. Omitted when unknown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample_rate: Option<u32>,
    /// Audio codec label (e.g. "FLAC", "MP3", "OPUS"). Omitted when unknown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
}

impl Default for PlaybackState {
    fn default() -> Self {
        Self {
            status: PlaybackStatus::Idle,
            track_id: None,
            position_ms: 0,
            duration_ms: 0,
            volume: 1.0,
            shuffle: false,
            smart_shuffle: false,
            repeat_mode: RepeatMode::Off,
            queue: Vec::new(),
            queue_index: None,
            bitrate: None,
            sample_rate: None,
            codec: None,
        }
    }
}

/// Payload of the throttled `playback-position` event.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackPosition {
    pub track_id: Option<i64>,
    pub position_ms: u64,
    pub duration_ms: u64,
}

/// Payload of the throttled `playback-level` event (scalar energy only, never PCM).
/// Wire contract mirrored by `PlaybackLevelEvent` in the frontend; the emitter is
/// not wired yet, so the type is kept to pin the contract.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackLevel {
    pub rms: f32,
    pub peak: f32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_serializes_with_frontend_contract_keys() {
        let json = serde_json::to_value(PlaybackState::default()).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "status": "idle",
                "trackId": null,
                "positionMs": 0,
                "durationMs": 0,
                "volume": 1.0,
                "shuffle": false,
                "smartShuffle": false,
                "repeatMode": "off",
                "queue": [],
                "queueIndex": null
            })
        );
    }

    #[test]
    fn state_serializes_bitrate_only_when_known() {
        let mut state = PlaybackState::default();
        assert!(
            serde_json::to_value(&state)
                .unwrap()
                .get("bitrate")
                .is_none(),
            "unknown bitrate must be omitted"
        );
        state.bitrate = Some(128_000);
        assert_eq!(
            serde_json::to_value(&state).unwrap()["bitrate"],
            serde_json::json!(128_000)
        );
    }

    #[test]
    fn queue_item_skips_path_and_uses_camel_case() {
        let json = serde_json::to_value(QueueItem {
            id: 7,
            title: "Song".into(),
            artist: Some("Artist".into()),
            duration_ms: Some(1_800),
            path: r"C:\Music\song.mp3".into(),
            stream_url: None,
            provider_ref: None,
            album: None,
            thumbnail_url: None,
            recommended: false,
        })
        .unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "id": 7, "title": "Song", "artist": "Artist", "durationMs": 1_800 })
        );
    }

    /// `stream_url` can hold a provider token and must never leak. Provider metadata
    /// (album, artwork) is UI-safe and travels with the queue item.
    #[test]
    fn queue_item_serializes_metadata_without_stream_fields() {
        let json = serde_json::to_value(QueueItem {
            id: -1,
            title: "Song".into(),
            artist: Some("Artist".into()),
            duration_ms: Some(1_800),
            path: String::new(),
            stream_url: Some("http://secret.example/stream?token=abc".into()),
            provider_ref: Some(("youtube-music".into(), "abc".into())),
            album: Some("Album".into()),
            thumbnail_url: Some("https://i.ytimg.com/vi/abc/hqdefault.jpg".into()),
            recommended: false,
        })
        .unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "id": -1,
                "title": "Song",
                "artist": "Artist",
                "durationMs": 1_800,
                "album": "Album",
                "thumbnailUrl": "https://i.ytimg.com/vi/abc/hqdefault.jpg"
            })
        );
    }
}
