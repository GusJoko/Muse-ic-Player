//! Metadata extraction: tags, technical properties, and embedded front-cover artwork.
//!
//! Covers MP3 (ID3v2), FLAC/OGG (Vorbis comments), MP4/M4A (iTunes), and WAV (RIFF INFO).
//! Malformed or tagless files return `Err`; callers still index the file with a filename
//! fallback title so one bad file never drops out of the library.

use std::path::Path;

use lofty::file::{AudioFile, TaggedFileExt};
use lofty::picture::PictureType;
use lofty::tag::{Accessor, ItemKey};

/// Embedded artwork larger than this is skipped to keep the SQLite cache bounded.
pub const MAX_ARTWORK_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedArtwork {
    /// Content-addressed cache key (FNV-1a 64-bit hex).
    pub hash: String,
    pub mime: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtractedMetadata {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub year: Option<u32>,
    pub duration_ms: u64,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
    pub artwork: Option<ExtractedArtwork>,
}

/// Reads tags, technical properties, and embedded front cover. See module docs for errors.
pub fn extract_metadata(path: &Path) -> Result<ExtractedMetadata, String> {
    let tagged =
        lofty::read_from_path(path).map_err(|error| format!("Cannot read metadata: {error}"))?;
    let properties = tagged.properties();
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag());

    let mut metadata = ExtractedMetadata {
        duration_ms: u64::try_from(properties.duration().as_millis()).unwrap_or(u64::MAX),
        bitrate_kbps: properties
            .audio_bitrate()
            .or_else(|| properties.overall_bitrate()),
        sample_rate: properties.sample_rate(),
        channels: properties.channels().map(u32::from),
        ..ExtractedMetadata::default()
    };

    if let Some(tag) = tag {
        metadata.title = tag.title().as_deref().and_then(normalize_text);
        metadata.artist = tag.artist().as_deref().and_then(normalize_text);
        metadata.album = tag.album().as_deref().and_then(normalize_text);
        metadata.genre = tag.genre().as_deref().and_then(normalize_text);
        metadata.album_artist = tag
            .get_string(ItemKey::AlbumArtist)
            .and_then(normalize_text);
        metadata.track_number = tag.track().filter(|number| *number > 0);
        metadata.disc_number = tag.disk().filter(|number| *number > 0);
        metadata.year = tag
            .date()
            .map(|date| u32::from(date.year))
            .filter(|year| *year > 0);
        metadata.artwork = extract_artwork(tag);
    }

    Ok(metadata)
}

fn extract_artwork(tag: &lofty::tag::Tag) -> Option<ExtractedArtwork> {
    let picture = tag
        .get_picture_type(PictureType::CoverFront)
        .or_else(|| tag.pictures().first())?;
    let bytes = picture.data();
    if bytes.is_empty() || bytes.len() > MAX_ARTWORK_BYTES {
        return None;
    }
    let mime = picture
        .mime_type()
        .map(|mime| mime.as_str().to_string())
        .filter(|mime| {
            !mime.is_empty()
                && mime != "application/octet-stream"
                && !mime.eq_ignore_ascii_case("unknown")
        })
        .unwrap_or_else(|| sniff_mime(bytes).to_string());
    Some(ExtractedArtwork {
        hash: hash_bytes(bytes),
        mime,
        bytes: bytes.to_vec(),
    })
}

fn sniff_mime(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0xFF, 0xD8]) {
        "image/jpeg"
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if bytes.starts_with(b"GIF8") {
        "image/gif"
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else {
        "application/octet-stream"
    }
}

/// FNV-1a 64-bit content key. ponytail: not cryptographic; switch to SHA-256 only if
/// artwork collision resistance matters for untrusted libraries.
fn hash_bytes(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Trims, removes NULs, collapses internal whitespace, and maps blank strings to `None`.
fn normalize_text(raw: &str) -> Option<String> {
    let cleaned = raw
        .chars()
        .filter(|ch| *ch != '\0')
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (!cleaned.is_empty()).then_some(cleaned)
}

/// Title used when a file has no usable title tag: the file stem, else the file name.
pub fn fallback_title(file_name: &str) -> String {
    let stem = Path::new(file_name)
        .file_stem()
        .and_then(|value| value.to_str())
        .and_then(normalize_text);
    stem.or_else(|| normalize_text(file_name))
        .unwrap_or_else(|| "Untitled".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join(name)
    }

    fn assert_common_tags(meta: &ExtractedMetadata, format: &str) {
        assert_eq!(meta.title.as_deref(), Some("Sample Tone"), "{format} title");
        assert_eq!(
            meta.artist.as_deref(),
            Some("SPOT Tester"),
            "{format} artist"
        );
        assert_eq!(
            meta.album.as_deref(),
            Some("Fixture Album"),
            "{format} album"
        );
        assert_eq!(meta.genre.as_deref(), Some("Electronic"), "{format} genre");
        assert_eq!(meta.year, Some(2021), "{format} year");
        assert!(
            (380..=480).contains(&meta.duration_ms),
            "{format} duration was {}",
            meta.duration_ms
        );
        assert_eq!(meta.sample_rate, Some(44_100), "{format} sample rate");
        assert_eq!(meta.channels, Some(1), "{format} channels");
        assert!(
            meta.bitrate_kbps.is_some_and(|rate| rate > 0),
            "{format} bitrate was {:?}",
            meta.bitrate_kbps
        );
    }

    #[test]
    fn extracts_tags_and_properties_from_supported_formats() {
        for (file, format, has_album_artist) in [
            ("sample.mp3", "mp3", true),
            ("sample.flac", "flac", true),
            ("sample.m4a", "m4a", true),
            ("sample.ogg", "ogg", true),
            ("sample.wav", "wav", false),
        ] {
            let meta = extract_metadata(&fixture(file)).unwrap_or_else(|e| panic!("{format}: {e}"));
            assert_common_tags(&meta, format);
            // RIFF INFO (WAV) has no standard track-number field; lofty does not map one.
            let expected_track = if format == "wav" { None } else { Some(3) };
            assert_eq!(meta.track_number, expected_track, "{format} track");
            let expected_album_artist = has_album_artist.then_some("Fixture Artist");
            assert_eq!(
                meta.album_artist.as_deref(),
                expected_album_artist,
                "{format} album artist"
            );
        }
    }

    #[test]
    fn extracts_front_cover_artwork_when_embedded() {
        for file in ["sample.mp3", "sample.flac", "sample.m4a"] {
            let meta = extract_metadata(&fixture(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
            let art = meta
                .artwork
                .unwrap_or_else(|| panic!("{file}: missing artwork"));
            assert_eq!(art.mime, "image/jpeg", "{file} mime");
            assert!(art.bytes.len() > 100, "{file} artwork too small");
            assert_eq!(&art.bytes[..2], &[0xFF, 0xD8], "{file} not a JPEG");
            assert_eq!(art.hash.len(), 16, "{file} hash");
        }
        for file in ["sample.wav", "sample.ogg"] {
            let meta = extract_metadata(&fixture(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
            assert!(meta.artwork.is_none(), "{file} unexpectedly had artwork");
        }
    }

    #[test]
    fn artwork_hash_is_content_addressed() {
        let cover = fixture("sample.mp3");
        let a = extract_metadata(&cover).unwrap().artwork.unwrap();
        let b = extract_metadata(&fixture("sample.m4a"))
            .unwrap()
            .artwork
            .unwrap();
        // Same ffmpeg-generated cover bytes embedded in two containers -> one cache entry.
        assert_eq!(a.bytes, b.bytes);
        assert_eq!(a.hash, b.hash);
        let hash_empty = hash_bytes(b"");
        let hash_other = hash_bytes(b"different bytes");
        assert_ne!(hash_empty, hash_other);
    }

    #[test]
    fn malformed_or_missing_files_return_error_without_panicking() {
        let error = extract_metadata(&fixture("malformed.mp3")).unwrap_err();
        assert!(
            !error.is_empty(),
            "error message should explain the failure"
        );
        let missing = extract_metadata(&fixture("does-not-exist.mp3")).unwrap_err();
        assert!(!missing.is_empty());
    }

    #[test]
    fn text_normalization_trims_collapses_whitespace_and_drops_blanks() {
        assert_eq!(
            normalize_text("  Sample   Tone \t"),
            Some("Sample Tone".into())
        );
        assert_eq!(normalize_text(" \n\0 "), None);
        assert_eq!(normalize_text(""), None);
        assert_eq!(fallback_title("03 - My Song.mp3"), "03 - My Song");
        assert_eq!(fallback_title("no-extension"), "no-extension");
    }
}
