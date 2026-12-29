//! Repositories for `music_folders`, `tracks`, and `artwork`.

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;

use super::{Database, db_error, now_ms};
use crate::error::AppError;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MusicFolder {
    pub id: i64,
    pub path: String,
    pub added_at: i64,
    /// Last scan that finished (any status); `None` before the first scan.
    pub last_scanned_at: Option<i64>,
    /// `never` | `completed` | `cancelled` | `failed` | `partial`.
    pub scan_status: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: i64,
    pub folder_id: i64,
    pub path: String,
    pub file_name: String,
    pub extension: String,
    pub file_size: i64,
    pub modified_at: Option<i64>,
    /// Never empty after M3: falls back to `file_name` for untagged/legacy rows.
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub year: Option<u32>,
    pub duration_ms: Option<u64>,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
    pub artwork_id: Option<i64>,
    /// Normalized artist/album ids (M5); text columns above stay the display value.
    pub artist_id: Option<i64>,
    pub album_id: Option<i64>,
    /// `'local'` today; provider tracks carry their provider id (e.g. `'youtube-music'`).
    pub source: String,
    /// `false` when the file disappeared from a completed scan or provider is disabled.
    pub available: bool,
    /// Optional validated HTTPS cover URL for saved streaming tracks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryTracksPage {
    pub tracks: Vec<Track>,
    pub total: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpsertOutcome {
    Inserted,
    Updated,
}

/// Validated metadata for one indexed file. Borrows from extraction output.
#[derive(Debug, Clone, Copy)]
pub struct TrackUpsert<'a> {
    pub folder_id: i64,
    pub path: &'a str,
    pub file_name: &'a str,
    pub extension: &'a str,
    pub file_size: i64,
    pub modified_at: Option<i64>,
    pub title: &'a str,
    pub artist: Option<&'a str>,
    pub album: Option<&'a str>,
    pub album_artist: Option<&'a str>,
    pub genre: Option<&'a str>,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub year: Option<u32>,
    pub duration_ms: Option<u64>,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
    pub artwork_id: Option<i64>,
    /// Resolved normalized ids from the scanner; `None` when the tag is absent.
    pub artist_id: Option<i64>,
    pub album_id: Option<i64>,
}

#[derive(Debug, Clone, Copy)]
pub struct ArtworkUpsert<'a> {
    pub hash: &'a str,
    pub mime: &'a str,
    pub bytes: &'a [u8],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredArtwork {
    pub mime: String,
    pub bytes: Vec<u8>,
}

pub const MAX_TRACK_PAGE: u32 = 500;

pub(crate) const TRACK_COLUMNS: &str = "t.id, t.folder_id, t.path, t.file_name, t.extension, \
     t.file_size, t.modified_at, \
     CASE WHEN t.title = '' THEN t.file_name ELSE t.title END, \
     t.artist, t.album, t.album_artist, t.genre, t.track_number, t.disc_number, t.year, \
     t.duration_ms, t.bitrate_kbps, t.sample_rate, t.channels, t.artwork_id, \
     t.artist_id, t.album_id, t.source, t.available";
pub(crate) const TRACK_ORDER: &str =
    "ORDER BY (CASE WHEN t.title = '' THEN t.file_name ELSE t.title END) COLLATE NOCASE, t.path";
/// One bound pattern (?1) matched against title/artist/album or the raw file name.
const SEARCH_PREDICATE: &str = "(lower(COALESCE(NULLIF(t.title, ''), t.file_name) || ' ' || \
     COALESCE(t.artist, '') || ' ' || COALESCE(t.album, '')) LIKE ?1 ESCAPE '\\' \
     OR lower(t.file_name) LIKE ?1 ESCAPE '\\')";

impl Database {
    /// Registers a folder path (already validated/normalized by the caller). Idempotent.
    pub fn add_folder(&self, path: &str) -> Result<MusicFolder, AppError> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO music_folders (path, added_at) VALUES (?1, ?2) ON CONFLICT(path) DO NOTHING",
            params![path, now_ms()],
        )
        .map_err(db_error)?;
        conn.query_row(
            "SELECT id, path, added_at, last_scanned_at, scan_status FROM music_folders WHERE path = ?1",
            params![path],
            row_to_folder,
        )
        .map_err(db_error)
    }

    pub fn list_folders(&self) -> Result<Vec<MusicFolder>, AppError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare(
                "SELECT id, path, added_at, last_scanned_at, scan_status FROM music_folders \
                 ORDER BY path COLLATE NOCASE",
            )
            .map_err(db_error)?;
        let folders = stmt
            .query_map([], row_to_folder)
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;
        Ok(folders)
    }

    /// Records the outcome of a scan for one folder.
    pub fn set_folder_scan_status(&self, folder_id: i64, status: &str) -> Result<(), AppError> {
        let conn = self.conn();
        conn.execute(
            "UPDATE music_folders SET last_scanned_at = ?2, scan_status = ?3 WHERE id = ?1",
            params![folder_id, now_ms(), status],
        )
        .map_err(db_error)?;
        Ok(())
    }

    /// Marks rows of one folder whose path was not discovered as unavailable.
    /// Returns how many rows changed. Only call after a completed walk of that folder.
    pub fn mark_missing_unavailable(
        &self,
        folder_id: i64,
        discovered_paths: &[String],
    ) -> Result<u64, AppError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(db_error)?;
        tx.execute_batch(
            "CREATE TEMP TABLE IF NOT EXISTS discovered_paths (path TEXT PRIMARY KEY);
             DELETE FROM discovered_paths;",
        )
        .map_err(db_error)?;
        {
            let mut insert = tx
                .prepare("INSERT OR IGNORE INTO discovered_paths (path) VALUES (?1)")
                .map_err(db_error)?;
            for path in discovered_paths {
                insert.execute(params![path]).map_err(db_error)?;
            }
        }
        let changed = tx
            .execute(
                "UPDATE tracks SET available = 0, updated_at = ?2 \
                 WHERE folder_id = ?1 AND available = 1 \
                   AND path NOT IN (SELECT path FROM discovered_paths)",
                params![folder_id, now_ms()],
            )
            .map_err(db_error)?;
        tx.commit().map_err(db_error)?;
        Ok(changed as u64)
    }

    #[cfg(test)]
    pub fn list_tracks(
        &self,
        query: Option<&str>,
        limit: u32,
        offset: u32,
    ) -> Result<LibraryTracksPage, AppError> {
        self.list_tracks_sorted(query, TrackSort::Title, limit, offset)
    }

    pub fn list_tracks_sorted(
        &self,
        query: Option<&str>,
        sort: TrackSort,
        limit: u32,
        offset: u32,
    ) -> Result<LibraryTracksPage, AppError> {
        let limit = limit.clamp(1, MAX_TRACK_PAGE);
        let conn = self.conn();
        let needle = query.map(str::trim).filter(|q| !q.is_empty());
        let order = match sort {
            TrackSort::Title => TRACK_ORDER,
            TrackSort::Recent => "ORDER BY t.added_at DESC, t.id DESC",
        };

        let (tracks, total) = match needle {
            Some(q) => {
                let pattern = format!("%{}%", escape_like(&q.to_lowercase()));
                let sql = format!(
                    "SELECT {TRACK_COLUMNS} FROM tracks t WHERE {SEARCH_PREDICATE} {order} LIMIT ?2 OFFSET ?3"
                );
                let mut stmt = conn.prepare(&sql).map_err(db_error)?;
                let tracks = stmt
                    .query_map(params![pattern, limit, offset], row_to_track)
                    .map_err(db_error)?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(db_error)?;
                let total: i64 = conn
                    .query_row(
                        &format!("SELECT count(*) FROM tracks t WHERE {SEARCH_PREDICATE}"),
                        params![pattern],
                        |row| row.get(0),
                    )
                    .map_err(db_error)?;
                (tracks, total as u64)
            }
            None => {
                let sql =
                    format!("SELECT {TRACK_COLUMNS} FROM tracks t {order} LIMIT ?1 OFFSET ?2");
                let mut stmt = conn.prepare(&sql).map_err(db_error)?;
                let tracks = stmt
                    .query_map(params![limit, offset], row_to_track)
                    .map_err(db_error)?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(db_error)?;
                let total: i64 = conn
                    .query_row("SELECT count(*) FROM tracks", [], |row| row.get(0))
                    .map_err(db_error)?;
                (tracks, total as u64)
            }
        };

        Ok(LibraryTracksPage { tracks, total })
    }

    /// Embedded artwork for an id-owning table (track/album/artist) by its id.
    pub(crate) fn artwork_for(
        &self,
        sql: &str,
        id: i64,
    ) -> Result<Option<StoredArtwork>, AppError> {
        let conn = self.conn();
        conn.query_row(sql, params![id], |row| {
            Ok(StoredArtwork {
                mime: row.get(0)?,
                bytes: row.get(1)?,
            })
        })
        .optional()
        .map_err(db_error)
    }

    /// Embedded artwork for a track, if it has any.
    pub fn artwork_for_track(&self, track_id: i64) -> Result<Option<StoredArtwork>, AppError> {
        self.artwork_for(
            "SELECT a.mime, a.bytes FROM tracks t JOIN artwork a ON a.id = t.artwork_id WHERE t.id = ?1",
            track_id,
        )
    }

    /// Embedded artwork bytes by artwork id (`get_artwork` command).
    pub fn artwork_by_id(&self, artwork_id: i64) -> Result<Option<StoredArtwork>, AppError> {
        self.artwork_for("SELECT mime, bytes FROM artwork WHERE id = ?1", artwork_id)
    }

    /// Single track by id; `None` when the id does not exist.
    pub fn track_by_id(&self, track_id: i64) -> Result<Option<Track>, AppError> {
        let conn = self.conn();
        conn.query_row(
            &format!("SELECT {TRACK_COLUMNS} FROM tracks t WHERE t.id = ?1"),
            params![track_id],
            row_to_track,
        )
        .optional()
        .map_err(db_error)
    }

    /// Tracks for a list of ids, returned in the order the ids were given.
    /// Missing ids are silently dropped; callers decide whether that is an error.
    pub fn tracks_by_ids(&self, track_ids: &[i64]) -> Result<Vec<Track>, AppError> {
        if track_ids.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.conn();
        let mut tracks = Vec::with_capacity(track_ids.len());
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {TRACK_COLUMNS} FROM tracks t WHERE t.id = ?1"
            ))
            .map_err(db_error)?;
        for &id in track_ids {
            if let Some(track) = stmt
                .query_row(params![id], row_to_track)
                .optional()
                .map_err(db_error)?
            {
                tracks.push(track);
            }
        }
        Ok(tracks)
    }
}

/// Library list ordering (`get_library_tracks` `sort` argument).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrackSort {
    #[default]
    Title,
    Recent,
}

/// Caches artwork bytes keyed by content hash; duplicate hashes reuse one row.
pub fn upsert_artwork(conn: &Connection, artwork: &ArtworkUpsert<'_>) -> Result<i64, AppError> {
    conn.execute(
        "INSERT INTO artwork (hash, mime, byte_size, bytes, created_at) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(hash) DO NOTHING",
        params![
            artwork.hash,
            artwork.mime,
            artwork.bytes.len() as i64,
            artwork.bytes,
            now_ms()
        ],
    )
    .map_err(db_error)?;
    conn.query_row(
        "SELECT id FROM artwork WHERE hash = ?1",
        params![artwork.hash],
        |row| row.get(0),
    )
    .map_err(db_error)
}

/// Inserts a file record, or refreshes it when the same path is scanned again (no duplicates).
pub fn upsert_track(conn: &Connection, input: &TrackUpsert<'_>) -> Result<UpsertOutcome, AppError> {
    let now = now_ms();
    let duration_ms = input.duration_ms.and_then(|ms| i64::try_from(ms).ok());
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM tracks WHERE path = ?1",
            params![input.path],
            |row| row.get(0),
        )
        .optional()
        .map_err(db_error)?;

    match existing {
        Some(id) => {
            conn.execute(
                "UPDATE tracks SET folder_id = ?2, file_name = ?3, extension = ?4, file_size = ?5,
                 modified_at = ?6, updated_at = ?7, title = ?8, artist = ?9, album = ?10,
                 album_artist = ?11, genre = ?12, track_number = ?13, disc_number = ?14, year = ?15,
                 duration_ms = ?16, bitrate_kbps = ?17, sample_rate = ?18, channels = ?19,
                 artwork_id = ?20, artist_id = ?21, album_id = ?22, available = 1 WHERE id = ?1",
                params![
                    id,
                    input.folder_id,
                    input.file_name,
                    input.extension,
                    input.file_size,
                    input.modified_at,
                    now,
                    input.title,
                    input.artist,
                    input.album,
                    input.album_artist,
                    input.genre,
                    input.track_number,
                    input.disc_number,
                    input.year,
                    duration_ms,
                    input.bitrate_kbps,
                    input.sample_rate,
                    input.channels,
                    input.artwork_id,
                    input.artist_id,
                    input.album_id,
                ],
            )
            .map_err(db_error)?;
            Ok(UpsertOutcome::Updated)
        }
        None => {
            conn.execute(
                "INSERT INTO tracks (path, folder_id, file_name, extension, file_size, modified_at,
                 added_at, updated_at, title, artist, album, album_artist, genre, track_number,
                 disc_number, year, duration_ms, bitrate_kbps, sample_rate, channels, artwork_id,
                 artist_id, album_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                 ?17, ?18, ?19, ?20, ?21, ?22)",
                params![
                    input.path,
                    input.folder_id,
                    input.file_name,
                    input.extension,
                    input.file_size,
                    input.modified_at,
                    now,
                    input.title,
                    input.artist,
                    input.album,
                    input.album_artist,
                    input.genre,
                    input.track_number,
                    input.disc_number,
                    input.year,
                    duration_ms,
                    input.bitrate_kbps,
                    input.sample_rate,
                    input.channels,
                    input.artwork_id,
                    input.artist_id,
                    input.album_id,
                ],
            )
            .map_err(db_error)?;
            Ok(UpsertOutcome::Inserted)
        }
    }
}

pub(crate) fn escape_like(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

fn row_to_folder(row: &Row<'_>) -> rusqlite::Result<MusicFolder> {
    Ok(MusicFolder {
        id: row.get(0)?,
        path: row.get(1)?,
        added_at: row.get(2)?,
        last_scanned_at: row.get(3)?,
        scan_status: row.get(4)?,
    })
}

pub(crate) fn row_to_track(row: &Row<'_>) -> rusqlite::Result<Track> {
    Ok(Track {
        id: row.get(0)?,
        folder_id: row.get(1)?,
        path: row.get(2)?,
        file_name: row.get(3)?,
        extension: row.get(4)?,
        file_size: row.get(5)?,
        modified_at: row.get(6)?,
        title: row.get(7)?,
        artist: row.get(8)?,
        album: row.get(9)?,
        album_artist: row.get(10)?,
        genre: row.get(11)?,
        track_number: row.get(12)?,
        disc_number: row.get(13)?,
        year: row.get(14)?,
        duration_ms: row
            .get::<_, Option<i64>>(15)?
            .and_then(|value| u64::try_from(value).ok()),
        bitrate_kbps: row.get(16)?,
        sample_rate: row.get(17)?,
        channels: row.get(18)?,
        artwork_id: row.get(19)?,
        artist_id: row.get(20)?,
        album_id: row.get(21)?,
        source: row.get(22)?,
        available: row.get(23)?,
        thumbnail_url: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_are_idempotent_and_tracks_upsert_without_duplicates() {
        let db = Database::in_memory().unwrap();
        let first = db.add_folder("C:\\Music").unwrap();
        let again = db.add_folder("C:\\Music").unwrap();
        assert_eq!(first, again);
        assert_eq!(db.list_folders().unwrap().len(), 1);

        let conn = db.conn();
        let path = "C:\\Music\\a.mp3";
        let mut input = TrackUpsert {
            folder_id: first.id,
            path,
            file_name: "a.mp3",
            extension: "mp3",
            file_size: 100,
            modified_at: Some(1),
            title: "A",
            artist: None,
            album: None,
            album_artist: None,
            genre: None,
            track_number: None,
            disc_number: None,
            year: None,
            duration_ms: None,
            bitrate_kbps: None,
            sample_rate: None,
            channels: None,
            artwork_id: None,
            artist_id: None,
            album_id: None,
        };
        assert_eq!(
            upsert_track(&conn, &input).unwrap(),
            UpsertOutcome::Inserted
        );
        input.file_size = 200;
        assert_eq!(upsert_track(&conn, &input).unwrap(), UpsertOutcome::Updated);
        drop(conn);

        let page = db.list_tracks(None, 50, 0).unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.tracks[0].file_size, 200);
    }

    #[test]
    fn track_search_is_parameterized_and_treats_wildcards_literally() {
        let db = Database::in_memory().unwrap();
        let folder = db.add_folder("C:\\Music").unwrap();
        let conn = db.conn();
        for (path, name, title) in [
            ("C:\\Music\\Blue Song.flac", "Blue Song.flac", "Blue Song"),
            ("C:\\Music\\100% Pure.wav", "100% Pure.wav", "100% Pure"),
            ("C:\\Music\\other.mp3", "other.mp3", "other"),
        ] {
            let input = TrackUpsert {
                folder_id: folder.id,
                path,
                file_name: name,
                extension: "mp3",
                file_size: 1,
                modified_at: None,
                title,
                artist: None,
                album: None,
                album_artist: None,
                genre: None,
                track_number: None,
                disc_number: None,
                year: None,
                duration_ms: None,
                bitrate_kbps: None,
                sample_rate: None,
                channels: None,
                artwork_id: None,
                artist_id: None,
                album_id: None,
            };
            upsert_track(&conn, &input).unwrap();
        }
        drop(conn);

        assert_eq!(db.list_tracks(Some("blue"), 50, 0).unwrap().total, 1);
        assert_eq!(db.list_tracks(Some("100%"), 50, 0).unwrap().total, 1);
        assert_eq!(db.list_tracks(Some("%"), 50, 0).unwrap().total, 1);
        assert_eq!(db.list_tracks(Some("' OR 1=1 --"), 50, 0).unwrap().total, 0);
        assert_eq!(db.list_tracks(None, 50, 0).unwrap().total, 3);
        assert_eq!(db.list_tracks(None, 2, 2).unwrap().tracks.len(), 1);
    }

    #[test]
    fn m3_metadata_fields_artwork_cache_and_search() {
        let db = Database::in_memory().unwrap();
        let folder = db.add_folder("C:\\Music").unwrap();
        let conn = db.conn();
        let art_id = upsert_artwork(
            &conn,
            &ArtworkUpsert {
                hash: "abc123",
                mime: "image/jpeg",
                bytes: &[1, 2, 3, 4],
            },
        )
        .unwrap();
        // Same hash is cached once.
        let same = upsert_artwork(
            &conn,
            &ArtworkUpsert {
                hash: "abc123",
                mime: "image/jpeg",
                bytes: &[1, 2, 3, 4],
            },
        )
        .unwrap();
        assert_eq!(art_id, same);

        let input = TrackUpsert {
            folder_id: folder.id,
            path: "C:\\Music\\a.mp3",
            file_name: "a.mp3",
            extension: "mp3",
            file_size: 100,
            modified_at: Some(1),
            title: "Sample Tone",
            artist: Some("SPOT Tester"),
            album: Some("Fixture Album"),
            album_artist: Some("Fixture Artist"),
            genre: Some("Electronic"),
            track_number: Some(3),
            disc_number: Some(1),
            year: Some(2021),
            duration_ms: Some(400),
            bitrate_kbps: Some(128),
            sample_rate: Some(44100),
            channels: Some(2),
            artwork_id: Some(art_id),
            artist_id: None,
            album_id: None,
        };
        assert_eq!(
            upsert_track(&conn, &input).unwrap(),
            UpsertOutcome::Inserted
        );
        drop(conn);

        let page = db.list_tracks(Some("tester"), 50, 0).unwrap();
        assert_eq!(page.total, 1);
        let track = &page.tracks[0];
        assert_eq!(track.title, "Sample Tone");
        assert_eq!(track.artist.as_deref(), Some("SPOT Tester"));
        assert_eq!(track.album.as_deref(), Some("Fixture Album"));
        assert_eq!(track.album_artist.as_deref(), Some("Fixture Artist"));
        assert_eq!(track.genre.as_deref(), Some("Electronic"));
        assert_eq!(track.track_number, Some(3));
        assert_eq!(track.disc_number, Some(1));
        assert_eq!(track.year, Some(2021));
        assert_eq!(track.duration_ms, Some(400));
        assert_eq!(track.bitrate_kbps, Some(128));
        assert_eq!(track.sample_rate, Some(44_100));
        assert_eq!(track.channels, Some(2));
        assert_eq!(track.artwork_id, Some(art_id));
        assert_eq!(
            db.list_tracks(Some("fixture album"), 50, 0).unwrap().total,
            1
        );
        assert_eq!(db.list_tracks(Some("sample tone"), 50, 0).unwrap().total, 1);

        let art = db
            .artwork_for_track(track.id)
            .unwrap()
            .expect("artwork row");
        assert_eq!(art.mime, "image/jpeg");
        assert_eq!(art.bytes, vec![1, 2, 3, 4]);
        assert!(db.artwork_for_track(track.id + 999).unwrap().is_none());

        // Rescan updates in place (no duplicate) and can clear artwork.
        let conn = db.conn();
        let updated = TrackUpsert {
            artwork_id: None,
            title: "Renamed Tone",
            ..input
        };
        assert_eq!(
            upsert_track(&conn, &updated).unwrap(),
            UpsertOutcome::Updated
        );
        drop(conn);
        let page = db.list_tracks(None, 50, 0).unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.tracks[0].title, "Renamed Tone");
        assert_eq!(page.tracks[0].artwork_id, None);
        assert!(db.artwork_for_track(page.tracks[0].id).unwrap().is_none());
    }
}
