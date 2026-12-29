//! SQLite persistence: connection owner, versioned migrations, repositories.
//! Keep SQL parameterized; never build queries from frontend strings.

mod catalog;
mod library;
mod lyrics;
mod playback;
mod playlists;
mod providers;
mod stats;

use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;

use crate::error::{AppError, ErrorCode};

pub use catalog::{
    AlbumDetail, AlbumSummary, ArtistDetail, ArtistSummary, upsert_album, upsert_artist,
};
pub use library::{
    ArtworkUpsert, LibraryTracksPage, MusicFolder, StoredArtwork, Track, TrackSort, TrackUpsert,
    UpsertOutcome, upsert_artwork, upsert_track,
};
pub use lyrics::StoredLyrics;
pub use playback::PlaybackSnapshot;
pub use playlists::{Playlist, PlaylistDetail, SavedStreamTrack, SearchResults};
pub use stats::{ListeningEventInput, ListeningSummary};

/// Ordered migrations; each runs once inside a transaction and bumps `PRAGMA user_version`.
const MIGRATIONS: &[(u32, &str)] = &[
    (1, include_str!("../../migrations/0001_init.sql")),
    (2, include_str!("../../migrations/0002_metadata.sql")),
    (3, include_str!("../../migrations/0003_library.sql")),
    (4, include_str!("../../migrations/0004_lyrics.sql")),
    (5, include_str!("../../migrations/0005_providers.sql")),
    (
        6,
        include_str!("../../migrations/0006_stream_saved_tracks.sql"),
    ),
    (7, include_str!("../../migrations/0007_recently_played.sql")),
    (8, include_str!("../../migrations/0008_listening_stats.sql")),
];

pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self, AppError> {
        let conn = Connection::open(path).map_err(db_error)?;
        Self::from_connection(conn)
    }

    #[cfg(test)]
    pub fn in_memory() -> Result<Self, AppError> {
        let conn = Connection::open_in_memory().map_err(db_error)?;
        Self::from_connection(conn)
    }

    fn from_connection(conn: Connection) -> Result<Self, AppError> {
        conn.pragma_update(None, "foreign_keys", "ON")
            .map_err(db_error)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))
            .map_err(db_error)?;

        // Memory optimizations: cap SQLite page cache to ~1 MiB and avoid mmap working-set bloat.
        conn.pragma_update(None, "cache_size", "-1000")
            .map_err(db_error)?;
        conn.pragma_update(None, "mmap_size", "0")
            .map_err(db_error)?;

        migrate(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub(crate) fn conn(&self) -> MutexGuard<'_, Connection> {
        // No code panics while holding the lock; stay recoverable if that ever changes.
        self.conn
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

fn migrate(conn: &Connection) -> Result<(), AppError> {
    let mut current: u32 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(db_error)?;
    for (version, sql) in MIGRATIONS {
        if *version <= current {
            continue;
        }
        let tx = conn.unchecked_transaction().map_err(db_error)?;
        tx.execute_batch(sql).map_err(db_error)?;
        tx.execute_batch(&format!("PRAGMA user_version = {version}"))
            .map_err(db_error)?;
        tx.commit().map_err(db_error)?;
        current = *version;
    }
    Ok(())
}

pub fn db_error(error: rusqlite::Error) -> AppError {
    AppError::new(ErrorCode::DatabaseError, format!("Database error: {error}"))
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_run_once_and_create_schema() {
        let dir = std::env::temp_dir().join(format!("spot-db-test-{}", now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("spot.db");

        {
            let db = Database::open(&path).unwrap();
            let conn = db.conn();
            let version: u32 = conn
                .query_row("PRAGMA user_version", [], |r| r.get(0))
                .unwrap();
            assert_eq!(version, 8);
            let tables: i64 = conn
                .query_row(
                    "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name IN \
                     ('music_folders', 'tracks', 'artwork', 'artists', 'albums', 'playlists', \
                      'playlist_tracks', 'favorites', 'playback_state', 'lyrics', \
                      'provider_configs', 'stream_tracks', 'stream_favorites', \
                      'playlist_stream_tracks', 'recently_played', \
                      'track_stats', 'listening_events', 'lyrics_translations')",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(tables, 18);
        }
        // Re-open: migrations must not re-run (no "table already exists").
        drop(Database::open(&path).unwrap());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn migration_0003_backfills_artists_and_albums() {
        let conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        conn.execute_batch(MIGRATIONS[0].1).unwrap();
        conn.execute_batch(MIGRATIONS[1].1).unwrap();
        conn.execute_batch("PRAGMA user_version = 2").unwrap();
        conn.execute_batch(
            "INSERT INTO music_folders (id, path, added_at) VALUES (1, 'C:\\Music', 1);
             INSERT INTO artwork (id, hash, mime, byte_size, bytes, created_at)
                 VALUES (1, 'h', 'image/png', 1, x'01', 1);
             INSERT INTO tracks (id, folder_id, path, file_name, extension, file_size, added_at,
                 updated_at, title, artist, album, album_artist, artwork_id)
             VALUES
                 (1, 1, 'C:\\Music\\a.mp3', 'a.mp3', 'mp3', 1, 1, 1, 'A', 'Alpha', 'Comp', 'Various', 1),
                 (2, 1, 'C:\\Music\\b.mp3', 'b.mp3', 'mp3', 1, 1, 1, 'B', 'Bravo', 'Comp', 'Various', NULL),
                 (3, 1, 'C:\\Music\\c.mp3', 'c.mp3', 'mp3', 1, 1, 1, 'C', 'Alpha', 'Solo', NULL, NULL),
                 (4, 1, 'C:\\Music\\d.mp3', 'd.mp3', 'mp3', 1, 1, 1, 'D', NULL, NULL, NULL, NULL);",
        )
        .unwrap();

        migrate(&conn).unwrap();

        let names: Vec<String> = conn
            .prepare("SELECT name FROM artists ORDER BY name")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(names, vec!["Alpha", "Bravo", "Various"]);

        // Compilation: one album owned by the album artist, artwork from the first track that had it.
        let albums: Vec<(String, Option<String>, Option<i64>)> = conn
            .prepare(
                "SELECT al.title, ar.name, al.artwork_id FROM albums al
                 LEFT JOIN artists ar ON ar.id = al.artist_id ORDER BY al.title",
            )
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            albums,
            vec![
                ("Comp".into(), Some("Various".into()), Some(1)),
                ("Solo".into(), Some("Alpha".into()), None),
            ]
        );

        let ids: (Option<i64>, Option<i64>) = conn
            .query_row(
                "SELECT artist_id, album_id FROM tracks WHERE id = 3",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        let alpha: i64 = conn
            .query_row("SELECT id FROM artists WHERE name = 'Alpha'", [], |row| {
                row.get(0)
            })
            .unwrap();
        let solo: i64 = conn
            .query_row("SELECT id FROM albums WHERE title = 'Solo'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(ids, (Some(alpha), Some(solo)));

        let untagged: (Option<i64>, Option<i64>, i64, String) = conn
            .query_row(
                "SELECT artist_id, album_id, available, source FROM tracks WHERE id = 4",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert_eq!(untagged, (None, None, 1, "local".into()));
    }
}
