//! The owner's 11-row source catalogue: names, descriptions, availability.
//! Single source of truth — the frontend never duplicates these strings.

use super::model::SourceInfo;

/// Default order is the owner's reference order (top to bottom).
pub static SOURCES: &[SourceInfo] = &[
    SourceInfo {
        id: "lrc-red",
        name: "lrc.red",
        description: "Apple timings by recording, syllable by syllable",
        available: true,
        default_enabled: true,
        note: None,
    },
    SourceInfo {
        id: "binilyrics",
        name: "BiniLyrics",
        description: "The same Apple timings, matched on the recording itself",
        available: true,
        default_enabled: true,
        note: None,
    },
    SourceInfo {
        id: "betterlyrics",
        name: "BetterLyrics",
        description: "Apple Music timings, word by word",
        available: true,
        default_enabled: true,
        note: None,
    },
    SourceInfo {
        id: "betterlyrics-portato",
        name: "BetterLyrics Portato",
        description: "QQ Music karaoke timings through BetterLyrics",
        available: true,
        default_enabled: true,
        note: None,
    },
    SourceInfo {
        id: "lrclib",
        name: "LRCLIB",
        description: "Whole lines only, and always up",
        available: true,
        default_enabled: true,
        note: None,
    },
    SourceInfo {
        id: "lyricsplus",
        name: "LyricsPlus",
        description: "Syllable by syllable, on community mirrors",
        available: true,
        default_enabled: true,
        note: None,
    },
    SourceInfo {
        id: "unison",
        name: "Unison",
        description: "Contributed by listeners, so it has what nobody licensed",
        available: true,
        default_enabled: true,
        note: None,
    },
    SourceInfo {
        id: "youtube-captions",
        name: "YouTube captions",
        description: "Timed captions matched to the exact playing video",
        available: false,
        default_enabled: false,
        note: Some("Needs a video to match; local files have none."),
    },
    SourceInfo {
        id: "youtube-music",
        name: "YouTube Music",
        description: "Lyrics from the YouTube Music lyrics tab",
        available: true,
        default_enabled: false,
        note: Some("Unofficial and plain text only. Off by default."),
    },
    SourceInfo {
        id: "kugou",
        name: "KuGou",
        description: "Whole lines, strong outside the English catalogue",
        available: true,
        default_enabled: true,
        note: None,
    },
    SourceInfo {
        id: "genius",
        name: "Genius",
        description: "Plain text fallback, massive web catalogue",
        available: false,
        default_enabled: false,
        note: Some("Needs page scraping for plain text; nine sources already answer."),
    },
];

pub fn by_id(id: &str) -> Option<&'static SourceInfo> {
    SOURCES.iter().find(|source| source.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_matches_the_owner_list() {
        let ids: Vec<&str> = SOURCES.iter().map(|s| s.id).collect();
        assert_eq!(
            ids,
            vec![
                "lrc-red",
                "binilyrics",
                "betterlyrics",
                "betterlyrics-portato",
                "lrclib",
                "lyricsplus",
                "unison",
                "youtube-captions",
                "youtube-music",
                "kugou",
                "genius",
            ]
        );
        assert_eq!(SOURCES.len(), 11);
    }

    #[test]
    fn deferred_rows_are_unavailable_and_off_by_default() {
        let captions = by_id("youtube-captions").unwrap();
        let genius = by_id("genius").unwrap();
        assert!(!captions.available && !captions.default_enabled && captions.note.is_some());
        assert!(!genius.available && !genius.default_enabled && genius.note.is_some());
        assert!(!by_id("youtube-music").unwrap().default_enabled);
        assert!(by_id("lrclib").unwrap().available && by_id("lrclib").unwrap().default_enabled);
        assert!(by_id("nope").is_none());
    }

    #[test]
    fn every_available_row_has_copy() {
        for source in SOURCES.iter().filter(|s| s.available) {
            assert!(!source.name.is_empty(), "{}", source.id);
            assert!(!source.description.is_empty(), "{}", source.id);
        }
    }
}
