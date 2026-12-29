//! Feature-flagged provider catalogue. All providers are off by default.

use super::model::ProviderInfo;

pub static PROVIDERS: &[ProviderInfo] = &[
    ProviderInfo {
        id: "navidrome",
        name: "Navidrome",
        description: "Your own Navidrome server.",
        available: true,
        default_enabled: false,
        note: Some("Streams original files; set transcoding to raw for full quality."),
    },
    ProviderInfo {
        id: "jellyfin",
        name: "Jellyfin",
        description: "Your own Jellyfin server.",
        available: true,
        default_enabled: false,
        note: Some("Streams original files; set transcoding to raw for full quality."),
    },
    ProviderInfo {
        id: "youtube-music",
        name: "YouTube Music",
        description: "Search and stream YouTube Music through Muse.",
        available: true,
        default_enabled: false,
        note: Some("Unofficial personal playback; no audio is stored or downloaded."),
    },
];

pub fn catalog() -> Vec<ProviderInfo> {
    PROVIDERS.to_vec()
}

pub fn info(id: &str) -> Option<&'static ProviderInfo> {
    PROVIDERS.iter().find(|p| p.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_ids_are_unique_and_findable() {
        assert_eq!(PROVIDERS.len(), 3);
        let mut ids: Vec<&str> = PROVIDERS.iter().map(|p| p.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 3);
        assert!(info("navidrome").is_some());
        assert!(info("jellyfin").is_some());
        assert!(info("youtube-music").is_some());
        assert!(info("nope").is_none());
        assert!(PROVIDERS.iter().all(|p| p.available && !p.default_enabled));
    }
}
