//! Cached lyrics rows: one document per track, keyed by the source list that made it.

use rusqlite::{OptionalExtension, params};

use super::Database;
use crate::error::{AppError, ErrorCode};
use crate::lyrics::model::{LyricsLine, LyricsStatus, Reason};

#[derive(Debug, Clone, PartialEq)]
pub struct StoredLyrics {
    pub status: LyricsStatus,
    pub provider: Option<String>,
    pub sources_key: String,
    pub lines: Vec<LyricsLine>,
    pub reason: Reason,
    pub fetched_at: i64,
    pub retry_after: i64,
}

impl Database {
    /// Cached lyrics for one track, or `None` when absent or unreadable.
    /// A corrupt row is treated as a cache miss so lyrics can always be refetched.
    pub fn cached_lyrics(&self, track_id: i64) -> Result<Option<StoredLyrics>, AppError> {
        let conn = self.conn();
        let row = conn
            .query_row(
                "SELECT status, provider, sources_key, lines, reason, fetched_at, retry_after
                 FROM lyrics WHERE track_id = ?1",
                params![track_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, i64>(5)?,
                        row.get::<_, i64>(6)?,
                    ))
                },
            )
            .optional()
            .map_err(super::db_error)?;
        let Some((status, provider, sources_key, lines, reason, fetched_at, retry_after)) = row
        else {
            return Ok(None);
        };
        let Some(status) = LyricsStatus::from_str(&status) else {
            return Ok(None);
        };
        let reason = Reason::from_str(&reason).unwrap_or(Reason::None);
        let lines = match lines {
            Some(raw) if !raw.is_empty() => match serde_json::from_str::<Vec<LyricsLine>>(&raw) {
                Ok(parsed) => parsed,
                Err(error) => {
                    eprintln!("ignoring corrupt lyrics row for track {track_id}: {error}");
                    return Ok(None);
                }
            },
            _ => Vec::new(),
        };
        Ok(Some(StoredLyrics {
            status,
            provider,
            sources_key,
            lines,
            reason,
            fetched_at,
            retry_after,
        }))
    }

    /// Upsert one track's lyrics document.
    pub fn store_lyrics(&self, track_id: i64, row: &StoredLyrics) -> Result<(), AppError> {
        let lines = if row.lines.is_empty() {
            None
        } else {
            Some(serde_json::to_string(&row.lines).map_err(|error| {
                AppError::new(
                    ErrorCode::DatabaseError,
                    format!("Could not serialize lyrics: {error}"),
                )
            })?)
        };
        let conn = self.conn();
        conn.execute(
            "INSERT INTO lyrics
                 (track_id, status, provider, sources_key, lines, reason, fetched_at, retry_after)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(track_id) DO UPDATE SET
                 status = excluded.status,
                 provider = excluded.provider,
                 sources_key = excluded.sources_key,
                 lines = excluded.lines,
                 reason = excluded.reason,
                 fetched_at = excluded.fetched_at,
                 retry_after = excluded.retry_after",
            params![
                track_id,
                row.status.as_str(),
                row.provider,
                row.sources_key,
                lines,
                row.reason.as_str(),
                row.fetched_at,
                row.retry_after
            ],
        )
        .map_err(super::db_error)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(status: LyricsStatus) -> StoredLyrics {
        StoredLyrics {
            status,
            provider: Some("lrclib".into()),
            sources_key: "lrclib|kugou".into(),
            lines: vec![LyricsLine {
                t: 1_000,
                s: "Synthetic line".into(),
                words: None,
                agent: None,
            }],
            reason: Reason::None,
            fetched_at: 1_000,
            retry_after: 2_000,
        }
    }

    fn seed_track(db: &Database) -> i64 {
        let conn = db.conn();
        conn.execute(
            "INSERT INTO music_folders (id, path, added_at) VALUES (1, 'C:\\Music', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tracks (folder_id, path, file_name, extension, file_size, added_at,
                                 updated_at, title)
             VALUES (1, 'C:\\Music\\a.mp3', 'a.mp3', 'mp3', 10, 1, 1, 'A')",
            [],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    #[test]
    fn round_trips_lines_and_sources_key() {
        let db = Database::in_memory().unwrap();
        let id = seed_track(&db);
        assert!(db.cached_lyrics(id).unwrap().is_none());

        db.store_lyrics(id, &doc(LyricsStatus::Synced)).unwrap();
        let stored = db.cached_lyrics(id).unwrap().unwrap();
        assert_eq!(stored.status, LyricsStatus::Synced);
        assert_eq!(stored.sources_key, "lrclib|kugou");
        assert_eq!(
            stored.lines,
            vec![LyricsLine {
                t: 1_000,
                s: "Synthetic line".into(),
                words: None,
                agent: None,
            }]
        );

        db.store_lyrics(id, &doc(LyricsStatus::Missing)).unwrap();
        assert_eq!(
            db.cached_lyrics(id).unwrap().unwrap().status,
            LyricsStatus::Missing
        );
    }

    #[test]
    fn deleting_a_track_drops_its_lyrics() {
        let db = Database::in_memory().unwrap();
        let id = seed_track(&db);
        db.store_lyrics(id, &doc(LyricsStatus::Synced)).unwrap();
        db.conn()
            .execute("DELETE FROM tracks WHERE id = ?1", params![id])
            .unwrap();
        assert!(db.cached_lyrics(id).unwrap().is_none());
    }

    #[test]
    fn corrupt_lines_read_as_a_cache_miss() {
        let db = Database::in_memory().unwrap();
        let id = seed_track(&db);
        db.store_lyrics(id, &doc(LyricsStatus::Synced)).unwrap();
        db.conn()
            .execute(
                "UPDATE lyrics SET lines = 'not json' WHERE track_id = ?1",
                params![id],
            )
            .unwrap();
        assert!(db.cached_lyrics(id).unwrap().is_none());
    }
}
