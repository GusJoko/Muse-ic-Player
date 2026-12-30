//! Playlists, favorites, and library search.

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;

use super::library::{TRACK_COLUMNS, Track, row_to_track};
use super::{Database, db_error, now_ms};
use crate::error::{AppError, ErrorCode};

pub const MAX_PLAYLIST_NAME: usize = 120;
pub const MAX_SEARCH_LIMIT: u32 = 50;
pub const MAX_RECENTLY_PLAYED: u32 = 50;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub track_count: u64,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistDetail {
    pub playlist: Playlist,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    pub tracks: Vec<Track>,
    pub albums: Vec<super::AlbumSummary>,
    pub artists: Vec<super::ArtistSummary>,
    pub playlists: Vec<Playlist>,
}

/// Metadata-only record for a saved streaming track (no audio, no stream URL).
#[derive(Debug, Clone, PartialEq)]
pub struct SavedStreamTrack {
    pub id: i64,
    pub provider: String,
    pub external_id: String,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
    pub thumbnail_url: Option<String>,
}

const PLAYLIST_SELECT: &str = "SELECT p.id, p.name, p.description, \
     (SELECT count(*) FROM playlist_tracks pt WHERE pt.playlist_id = p.id) + \
     (SELECT count(*) FROM playlist_stream_tracks ps WHERE ps.playlist_id = p.id), \
     p.created_at, p.updated_at FROM playlists p";
const PLAYLIST_ORDER: &str = "ORDER BY p.name COLLATE NOCASE";

/// Trims and validates a playlist name; empty or over-long names are rejected.
fn validate_name(raw: &str) -> Result<String, AppError> {
    let name = raw.trim();
    if name.is_empty() {
        return Err(AppError::new(
            ErrorCode::InvalidPlaylistName,
            "Playlist name is empty",
        ));
    }
    if name.chars().count() > MAX_PLAYLIST_NAME {
        return Err(AppError::new(
            ErrorCode::InvalidPlaylistName,
            format!("Playlist name is longer than {MAX_PLAYLIST_NAME} characters"),
        ));
    }
    Ok(name.to_string())
}

impl Database {
    pub fn list_playlists(&self) -> Result<Vec<Playlist>, AppError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare(&format!("{PLAYLIST_SELECT} {PLAYLIST_ORDER}"))
            .map_err(db_error)?;
        stmt.query_map([], row_to_playlist)
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)
    }

    pub fn create_playlist(&self, name: &str) -> Result<Playlist, AppError> {
        let name = validate_name(name)?;
        let now = now_ms();
        let conn = self.conn();
        conn.execute(
            "INSERT INTO playlists (name, created_at, updated_at) VALUES (?1, ?2, ?2)",
            params![name, now],
        )
        .map_err(db_error)?;
        let id = conn.last_insert_rowid();
        drop(conn);
        self.playlist(id)
    }

    pub fn rename_playlist(&self, playlist_id: i64, name: &str) -> Result<Playlist, AppError> {
        let name = validate_name(name)?;
        let conn = self.conn();
        let changed = conn
            .execute(
                "UPDATE playlists SET name = ?2, updated_at = ?3 WHERE id = ?1",
                params![playlist_id, name, now_ms()],
            )
            .map_err(db_error)?;
        drop(conn);
        if changed == 0 {
            return Err(playlist_not_found());
        }
        self.playlist(playlist_id)
    }

    pub fn delete_playlist(&self, playlist_id: i64) -> Result<(), AppError> {
        let conn = self.conn();
        let changed = conn
            .execute("DELETE FROM playlists WHERE id = ?1", params![playlist_id])
            .map_err(db_error)?;
        if changed == 0 {
            return Err(playlist_not_found());
        }
        Ok(())
    }

    /// Playlist header only; `PLAYLIST_NOT_FOUND` when missing.
    pub fn playlist(&self, playlist_id: i64) -> Result<Playlist, AppError> {
        let conn = self.conn();
        conn.query_row(
            &format!("{PLAYLIST_SELECT} WHERE p.id = ?1"),
            params![playlist_id],
            row_to_playlist,
        )
        .optional()
        .map_err(db_error)?
        .ok_or_else(playlist_not_found)
    }

    /// Reads one saved streaming track by its negative `stream_id`.
    pub fn saved_stream_track(&self, id: i64) -> Result<Option<SavedStreamTrack>, AppError> {
        let conn = self.conn();
        conn.query_row(
            "SELECT id, provider, external_id, title, artist, album, duration_ms, thumbnail_url \
             FROM stream_tracks WHERE id = ?1",
            params![id],
            |row| {
                Ok(SavedStreamTrack {
                    id: row.get(0)?,
                    provider: row.get(1)?,
                    external_id: row.get(2)?,
                    title: row.get(3)?,
                    artist: row.get(4)?,
                    album: row.get(5)?,
                    duration_ms: row
                        .get::<_, Option<i64>>(6)?
                        .and_then(|v| u64::try_from(v).ok()),
                    thumbnail_url: row.get(7)?,
                })
            },
        )
        .optional()
        .map_err(db_error)
    }

    /// Playlist header plus its local and saved streaming tracks in stored order.
    pub fn get_playlist(&self, playlist_id: i64) -> Result<PlaylistDetail, AppError> {
        let playlist = self.playlist(playlist_id)?;
        let conn = self.conn();
        let mut combined: Vec<(i64, i64, Track)> = Vec::new();
        {
            let mut stmt = conn
                .prepare(&format!(
                    "SELECT {TRACK_COLUMNS}, pt.position, pt.added_at FROM tracks t \
                     JOIN playlist_tracks pt ON pt.track_id = t.id \
                     WHERE pt.playlist_id = ?1"
                ))
                .map_err(db_error)?;
            let rows = stmt
                .query_map(params![playlist_id], |row| {
                    Ok((
                        row.get::<_, i64>(24)?,
                        row.get::<_, i64>(25)?,
                        row_to_track(row)?,
                    ))
                })
                .map_err(db_error)?;
            for item in rows {
                combined.push(item.map_err(db_error)?);
            }
        }
        {
            let mut stmt = conn
                .prepare(
                    "SELECT st.id, st.provider, st.title, st.artist, st.album, st.duration_ms, \
                            st.thumbnail_url, COALESCE(pc.enabled, 0), ps.position, ps.added_at \
                     FROM stream_tracks st \
                     JOIN playlist_stream_tracks ps ON ps.stream_id = st.id \
                     LEFT JOIN provider_configs pc ON pc.provider = st.provider \
                     WHERE ps.playlist_id = ?1",
                )
                .map_err(db_error)?;
            let rows = stmt
                .query_map(params![playlist_id], |row| {
                    let track = stream_row_to_track(row)?;
                    Ok((row.get::<_, i64>(8)?, row.get::<_, i64>(9)?, track))
                })
                .map_err(db_error)?;
            for item in rows {
                combined.push(item.map_err(db_error)?);
            }
        }
        combined.sort_by_key(|(pos, added, _)| (*pos, *added));
        let tracks = combined.into_iter().map(|(_, _, t)| t).collect();
        Ok(PlaylistDetail { playlist, tracks })
    }

    /// Appends a local track; adding the same track twice is a no-op.
    pub fn add_track_to_playlist(&self, playlist_id: i64, track_id: i64) -> Result<(), AppError> {
        let conn = self.conn();
        ensure_playlist(&conn, playlist_id)?;
        if !track_exists(&conn, track_id)? {
            return Err(AppError::new(ErrorCode::TrackNotFound, "Track not found"));
        }
        let next = next_playlist_position(&conn, playlist_id)?;
        conn.execute(
            "INSERT OR IGNORE INTO playlist_tracks (playlist_id, track_id, position, added_at) \
             VALUES (?1, ?2, ?3, ?4)",
            params![playlist_id, track_id, next, now_ms()],
        )
        .map_err(db_error)?;
        touch_playlist(&conn, playlist_id)?;
        Ok(())
    }

    /// Appends a streaming track (metadata only); adding twice is a no-op.
    pub fn add_stream_track_to_playlist(
        &self,
        playlist_id: i64,
        track: &SavedStreamTrack,
    ) -> Result<(), AppError> {
        let conn = self.conn();
        ensure_playlist(&conn, playlist_id)?;
        upsert_stream_track_conn(&conn, track)?;
        let next = next_playlist_position(&conn, playlist_id)?;
        conn.execute(
            "INSERT OR IGNORE INTO playlist_stream_tracks (playlist_id, stream_id, position, added_at) \
             VALUES (?1, ?2, ?3, ?4)",
            params![playlist_id, track.id, next, now_ms()],
        )
        .map_err(db_error)?;
        touch_playlist(&conn, playlist_id)?;
        Ok(())
    }

    /// Removes a local or streaming track and densifies the remaining positions.
    pub fn remove_track_from_playlist(
        &self,
        playlist_id: i64,
        track_id: i64,
    ) -> Result<(), AppError> {
        let conn = self.conn();
        ensure_playlist(&conn, playlist_id)?;
        if track_id < 0 {
            conn.execute(
                "DELETE FROM playlist_stream_tracks WHERE playlist_id = ?1 AND stream_id = ?2",
                params![playlist_id, track_id],
            )
            .map_err(db_error)?;
        } else {
            conn.execute(
                "DELETE FROM playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2",
                params![playlist_id, track_id],
            )
            .map_err(db_error)?;
        }
        let ids = playlist_track_ids(&conn, playlist_id)?;
        write_positions(&conn, playlist_id, &ids)?;
        touch_playlist(&conn, playlist_id)?;
        Ok(())
    }

    /// Rewrites the playlist order; `track_ids` must be a permutation of its current tracks.
    pub fn reorder_playlist_tracks(
        &self,
        playlist_id: i64,
        track_ids: &[i64],
    ) -> Result<(), AppError> {
        let conn = self.conn();
        ensure_playlist(&conn, playlist_id)?;
        let current = playlist_track_ids(&conn, playlist_id)?;
        let mut sorted_current = current.clone();
        sorted_current.sort_unstable();
        let mut sorted_new = track_ids.to_vec();
        sorted_new.sort_unstable();
        if sorted_current != sorted_new {
            return Err(AppError::new(
                ErrorCode::InvalidPlaylistOrder,
                "Track order must contain exactly the playlist tracks",
            ));
        }
        write_positions(&conn, playlist_id, track_ids)?;
        touch_playlist(&conn, playlist_id)?;
        Ok(())
    }

    /// Adds or removes a local favorite (or removes a streaming favorite when `track_id < 0`).
    pub fn set_favorite(&self, track_id: i64, favorite: bool) -> Result<bool, AppError> {
        let conn = self.conn();
        if track_id < 0 {
            if favorite {
                let exists: Option<i64> = conn
                    .query_row(
                        "SELECT id FROM stream_tracks WHERE id = ?1",
                        params![track_id],
                        |row| row.get(0),
                    )
                    .optional()
                    .map_err(db_error)?;
                if exists.is_none() {
                    return Err(AppError::new(ErrorCode::TrackNotFound, "Track not found"));
                }
                conn.execute(
                    "INSERT OR IGNORE INTO stream_favorites (stream_id, created_at) VALUES (?1, ?2)",
                    params![track_id, now_ms()],
                )
                .map_err(db_error)?;
            } else {
                conn.execute(
                    "DELETE FROM stream_favorites WHERE stream_id = ?1",
                    params![track_id],
                )
                .map_err(db_error)?;
            }
            return Ok(favorite);
        }
        if favorite {
            if !track_exists(&conn, track_id)? {
                return Err(AppError::new(ErrorCode::TrackNotFound, "Track not found"));
            }
            conn.execute(
                "INSERT OR IGNORE INTO favorites (track_id, created_at) VALUES (?1, ?2)",
                params![track_id, now_ms()],
            )
            .map_err(db_error)?;
        } else {
            conn.execute(
                "DELETE FROM favorites WHERE track_id = ?1",
                params![track_id],
            )
            .map_err(db_error)?;
        }
        Ok(favorite)
    }

    /// Saves or removes a streaming track from Liked Songs (metadata only).
    pub fn set_stream_favorite(
        &self,
        track: &SavedStreamTrack,
        favorite: bool,
    ) -> Result<bool, AppError> {
        let conn = self.conn();
        if favorite {
            upsert_stream_track_conn(&conn, track)?;
            conn.execute(
                "INSERT OR IGNORE INTO stream_favorites (stream_id, created_at) VALUES (?1, ?2)",
                params![track.id, now_ms()],
            )
            .map_err(db_error)?;
        } else {
            conn.execute(
                "DELETE FROM stream_favorites WHERE stream_id = ?1",
                params![track.id],
            )
            .map_err(db_error)?;
        }
        Ok(favorite)
    }

    pub fn list_favorite_ids(&self) -> Result<Vec<i64>, AppError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare(
                "SELECT id FROM ( \
                     SELECT track_id AS id, created_at FROM favorites \
                     UNION ALL \
                     SELECT stream_id AS id, created_at FROM stream_favorites \
                 ) ORDER BY created_at DESC, id",
            )
            .map_err(db_error)?;
        stmt.query_map([], |row| row.get(0))
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)
    }

    /// Favorite tracks (local + saved streaming), newest favorite first.
    pub fn list_favorites(&self) -> Result<Vec<Track>, AppError> {
        let conn = self.conn();
        let mut combined: Vec<(i64, i64, Track)> = Vec::new();
        {
            let mut stmt = conn
                .prepare(&format!(
                    "SELECT {TRACK_COLUMNS}, f.created_at FROM tracks t \
                     JOIN favorites f ON f.track_id = t.id"
                ))
                .map_err(db_error)?;
            let rows = stmt
                .query_map([], |row| {
                    let track = row_to_track(row)?;
                    Ok((row.get::<_, i64>(24)?, track.id, track))
                })
                .map_err(db_error)?;
            for item in rows {
                combined.push(item.map_err(db_error)?);
            }
        }
        {
            let mut stmt = conn
                .prepare(
                    "SELECT st.id, st.provider, st.title, st.artist, st.album, st.duration_ms, \
                            st.thumbnail_url, COALESCE(pc.enabled, 0), sf.created_at \
                     FROM stream_tracks st \
                     JOIN stream_favorites sf ON sf.stream_id = st.id \
                     LEFT JOIN provider_configs pc ON pc.provider = st.provider",
                )
                .map_err(db_error)?;
            let rows = stmt
                .query_map([], |row| {
                    let track = stream_row_to_track(row)?;
                    Ok((row.get::<_, i64>(8)?, track.id, track))
                })
                .map_err(db_error)?;
            for item in rows {
                combined.push(item.map_err(db_error)?);
            }
        }
        combined.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        Ok(combined.into_iter().map(|(_, _, t)| t).collect())
    }

    /// Records a local track play in `recently_played` and trims older entries.
    pub fn record_recently_played_local(&self, track_id: i64) -> Result<(), AppError> {
        if track_id <= 0 {
            return Ok(());
        }
        let conn = self.conn();
        if !track_exists(&conn, track_id)? {
            return Ok(());
        }
        conn.execute(
            "INSERT INTO recently_played (track_id, played_at) VALUES (?1, ?2) \
             ON CONFLICT(track_id) DO UPDATE SET played_at = excluded.played_at",
            params![track_id, now_ms()],
        )
        .map_err(db_error)?;
        prune_recently_played(&conn)?;
        Ok(())
    }

    /// Records a streaming track play (metadata only) in `recently_played` and trims older entries.
    pub fn record_recently_played_stream(&self, track: &SavedStreamTrack) -> Result<(), AppError> {
        if track.id >= 0 {
            return Ok(());
        }
        let conn = self.conn();
        upsert_stream_track_conn(&conn, track)?;
        conn.execute(
            "INSERT INTO recently_played (track_id, played_at) VALUES (?1, ?2) \
             ON CONFLICT(track_id) DO UPDATE SET played_at = excluded.played_at",
            params![track.id, now_ms()],
        )
        .map_err(db_error)?;
        prune_recently_played(&conn)?;
        Ok(())
    }

    /// Recently played tracks (local + saved streaming), most recently played first.
    pub fn list_recently_played(&self, limit: u32) -> Result<Vec<Track>, AppError> {
        let limit = limit.clamp(1, MAX_RECENTLY_PLAYED) as usize;
        let conn = self.conn();
        let mut combined: Vec<(i64, i64, Track)> = Vec::new();
        {
            let mut stmt = conn
                .prepare(&format!(
                    "SELECT {TRACK_COLUMNS}, rp.played_at FROM tracks t \
                     JOIN recently_played rp ON rp.track_id = t.id \
                     WHERE t.available = 1"
                ))
                .map_err(db_error)?;
            let rows = stmt
                .query_map([], |row| {
                    let track = row_to_track(row)?;
                    Ok((row.get::<_, i64>(24)?, track.id, track))
                })
                .map_err(db_error)?;
            for item in rows {
                combined.push(item.map_err(db_error)?);
            }
        }
        {
            let mut stmt = conn
                .prepare(
                    "SELECT st.id, st.provider, st.title, st.artist, st.album, st.duration_ms, \
                            st.thumbnail_url, COALESCE(pc.enabled, 0), rp.played_at \
                     FROM stream_tracks st \
                     JOIN recently_played rp ON rp.track_id = st.id \
                     LEFT JOIN provider_configs pc ON pc.provider = st.provider",
                )
                .map_err(db_error)?;
            let rows = stmt
                .query_map([], |row| {
                    let track = stream_row_to_track(row)?;
                    Ok((row.get::<_, i64>(8)?, track.id, track))
                })
                .map_err(db_error)?;
            for item in rows {
                combined.push(item.map_err(db_error)?);
            }
        }
        combined.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        combined.truncate(limit);
        Ok(combined.into_iter().map(|(_, _, t)| t).collect())
    }

    /// Clears all entries from `recently_played`.
    pub fn clear_recently_played(&self) -> Result<(), AppError> {
        let conn = self.conn();
        conn.execute("DELETE FROM recently_played", [])
            .map_err(db_error)?;
        Ok(())
    }

    /// Grouped local search: tracks by tags/file name, entities by name/title.
    pub fn search_library(&self, query: &str, limit: u32) -> Result<SearchResults, AppError> {
        let limit = limit.clamp(1, MAX_SEARCH_LIMIT);
        let needle = query.trim();
        if needle.is_empty() {
            return Ok(SearchResults {
                tracks: Vec::new(),
                albums: Vec::new(),
                artists: Vec::new(),
                playlists: Vec::new(),
            });
        }
        let pattern = format!("%{}%", super::library::escape_like(&needle.to_lowercase()));
        let conn = self.conn();

        let mut track_stmt = conn
            .prepare(&format!(
                "SELECT {TRACK_COLUMNS} FROM tracks t \
                 WHERE lower(COALESCE(NULLIF(t.title, ''), t.file_name) || ' ' || \
                     COALESCE(t.artist, '') || ' ' || COALESCE(t.album, '')) LIKE ?1 ESCAPE '\\' \
                    OR lower(t.file_name) LIKE ?1 ESCAPE '\\' \
                 ORDER BY (CASE WHEN t.title = '' THEN t.file_name ELSE t.title END) \
                     COLLATE NOCASE, t.path LIMIT ?2"
            ))
            .map_err(db_error)?;
        let tracks = track_stmt
            .query_map(params![pattern, limit], row_to_track)
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;

        let mut album_stmt = conn
            .prepare(&format!(
                "{} WHERE al.title LIKE ?1 ESCAPE '\\' {PLAYLIST_FREE_ALBUM_ORDER} LIMIT ?2",
                super::catalog::ALBUM_SELECT
            ))
            .map_err(db_error)?;
        let albums = album_stmt
            .query_map(params![pattern, limit], super::catalog::row_to_album)
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;

        let mut artist_stmt = conn
            .prepare(&format!(
                "{} WHERE ar.name LIKE ?1 ESCAPE '\\' ORDER BY ar.name COLLATE NOCASE LIMIT ?2",
                super::catalog::ARTIST_SELECT
            ))
            .map_err(db_error)?;
        let artists = artist_stmt
            .query_map(params![pattern, limit], super::catalog::row_to_artist)
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;

        let mut playlist_stmt = conn
            .prepare(&format!(
                "{PLAYLIST_SELECT} WHERE p.name LIKE ?1 ESCAPE '\\' {PLAYLIST_ORDER} LIMIT ?2"
            ))
            .map_err(db_error)?;
        let playlists = playlist_stmt
            .query_map(params![pattern, limit], row_to_playlist)
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;

        Ok(SearchResults {
            tracks,
            albums,
            artists,
            playlists,
        })
    }

    /// Deletes a folder and everything scanned from it (tracks, playlist rows, favorites).
    pub fn remove_folder(&self, folder_id: i64) -> Result<(), AppError> {
        let conn = self.conn();
        let changed = conn
            .execute(
                "DELETE FROM music_folders WHERE id = ?1",
                params![folder_id],
            )
            .map_err(db_error)?;
        if changed == 0 {
            return Err(AppError::new(ErrorCode::InvalidFolder, "Folder not found"));
        }
        Ok(())
    }
}

const PLAYLIST_FREE_ALBUM_ORDER: &str = "ORDER BY al.title COLLATE NOCASE, ar.name COLLATE NOCASE";

fn playlist_not_found() -> AppError {
    AppError::new(ErrorCode::PlaylistNotFound, "Playlist not found")
}

fn ensure_playlist(conn: &Connection, playlist_id: i64) -> Result<(), AppError> {
    let exists: Option<i64> = conn
        .query_row(
            "SELECT id FROM playlists WHERE id = ?1",
            params![playlist_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(db_error)?;
    match exists {
        Some(_) => Ok(()),
        None => Err(playlist_not_found()),
    }
}

fn track_exists(conn: &Connection, track_id: i64) -> Result<bool, AppError> {
    let exists: Option<i64> = conn
        .query_row(
            "SELECT id FROM tracks WHERE id = ?1",
            params![track_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(db_error)?;
    Ok(exists.is_some())
}

fn touch_playlist(conn: &Connection, playlist_id: i64) -> Result<(), AppError> {
    conn.execute(
        "UPDATE playlists SET updated_at = ?2 WHERE id = ?1",
        params![playlist_id, now_ms()],
    )
    .map_err(db_error)?;
    Ok(())
}

fn prune_recently_played(conn: &Connection) -> Result<(), AppError> {
    conn.execute(
        "DELETE FROM recently_played WHERE track_id NOT IN \
         (SELECT track_id FROM recently_played ORDER BY played_at DESC LIMIT ?1)",
        params![MAX_RECENTLY_PLAYED],
    )
    .map_err(db_error)?;
    Ok(())
}

fn upsert_stream_track_conn(conn: &Connection, track: &SavedStreamTrack) -> Result<(), AppError> {
    conn.execute(
        "INSERT INTO stream_tracks \
             (id, provider, external_id, title, artist, album, duration_ms, thumbnail_url, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) \
         ON CONFLICT(id) DO UPDATE SET \
             title = excluded.title, \
             artist = COALESCE(excluded.artist, stream_tracks.artist), \
             album = COALESCE(excluded.album, stream_tracks.album), \
             duration_ms = COALESCE(excluded.duration_ms, stream_tracks.duration_ms), \
             thumbnail_url = COALESCE(excluded.thumbnail_url, stream_tracks.thumbnail_url)",
        params![
            track.id,
            track.provider,
            track.external_id,
            track.title,
            track.artist,
            track.album,
            track.duration_ms.and_then(|v| i64::try_from(v).ok()),
            track.thumbnail_url,
            now_ms(),
        ],
    )
    .map_err(db_error)?;
    Ok(())
}

fn stream_row_to_track(row: &Row<'_>) -> rusqlite::Result<Track> {
    let provider: String = row.get(1)?;
    let enabled: i64 = row.get(7)?;
    Ok(Track {
        id: row.get(0)?,
        folder_id: 0,
        path: String::new(),
        file_name: String::new(),
        extension: "stream".into(),
        file_size: 0,
        modified_at: None,
        title: row.get(2)?,
        artist: row.get(3)?,
        album: row.get(4)?,
        album_artist: None,
        genre: None,
        track_number: None,
        disc_number: None,
        year: None,
        duration_ms: row
            .get::<_, Option<i64>>(5)?
            .and_then(|v| u64::try_from(v).ok()),
        bitrate_kbps: None,
        sample_rate: None,
        channels: None,
        artwork_id: None,
        artist_id: None,
        album_id: None,
        source: provider,
        available: enabled != 0,
        thumbnail_url: row.get(6)?,
    })
}

fn next_playlist_position(conn: &Connection, playlist_id: i64) -> Result<i64, AppError> {
    conn.query_row(
        "SELECT COALESCE(MAX(pos) + 1, 0) FROM ( \
             SELECT position AS pos FROM playlist_tracks WHERE playlist_id = ?1 \
             UNION ALL \
             SELECT position AS pos FROM playlist_stream_tracks WHERE playlist_id = ?1 \
         )",
        params![playlist_id],
        |row| row.get(0),
    )
    .map_err(db_error)
}

fn playlist_track_ids(conn: &Connection, playlist_id: i64) -> Result<Vec<i64>, AppError> {
    let mut stmt = conn
        .prepare(
            "SELECT id FROM ( \
                 SELECT track_id AS id, position, added_at FROM playlist_tracks WHERE playlist_id = ?1 \
                 UNION ALL \
                 SELECT stream_id AS id, position, added_at FROM playlist_stream_tracks WHERE playlist_id = ?1 \
             ) ORDER BY position, added_at",
        )
        .map_err(db_error)?;
    stmt.query_map(params![playlist_id], |row| row.get(0))
        .map_err(db_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error)
}

fn write_positions(conn: &Connection, playlist_id: i64, track_ids: &[i64]) -> Result<(), AppError> {
    let mut local_stmt = conn
        .prepare(
            "UPDATE playlist_tracks SET position = ?3 WHERE playlist_id = ?1 AND track_id = ?2",
        )
        .map_err(db_error)?;
    let mut stream_stmt = conn
        .prepare(
            "UPDATE playlist_stream_tracks SET position = ?3 WHERE playlist_id = ?1 AND stream_id = ?2",
        )
        .map_err(db_error)?;
    for (position, track_id) in track_ids.iter().enumerate() {
        if *track_id < 0 {
            stream_stmt
                .execute(params![playlist_id, track_id, position as i64])
                .map_err(db_error)?;
        } else {
            local_stmt
                .execute(params![playlist_id, track_id, position as i64])
                .map_err(db_error)?;
        }
    }
    Ok(())
}

fn row_to_playlist(row: &Row<'_>) -> rusqlite::Result<Playlist> {
    Ok(Playlist {
        id: row.get(0)?,
        name: row.get(1)?,
        description: row.get(2)?,
        track_count: row.get::<_, i64>(3)?.max(0) as u64,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
    })
}

#[cfg(test)]
mod tests {
    use super::super::catalog::{upsert_album, upsert_artist};
    use super::super::library::{TrackUpsert, upsert_track};
    use super::*;

    fn seed(db: &Database) -> (i64, Vec<i64>) {
        let folder = db.add_folder("C:\\Music").unwrap();
        let conn = db.conn();
        let artist = upsert_artist(&conn, "Alpha").unwrap();
        let album = upsert_album(&conn, "Fixture", artist, None, None).unwrap();
        let mut ids = Vec::new();
        for (index, (path, title)) in [
            ("C:\\Music\\a.mp3", "Alpha"),
            ("C:\\Music\\b.mp3", "Bravo"),
            ("C:\\Music\\c.mp3", "Charlie"),
        ]
        .into_iter()
        .enumerate()
        {
            let input = TrackUpsert {
                folder_id: folder.id,
                path,
                file_name: path.rsplit('\\').next().unwrap(),
                extension: "mp3",
                file_size: 1,
                modified_at: None,
                title,
                artist: Some("Alpha"),
                album: Some("Fixture"),
                album_artist: Some("Alpha"),
                genre: None,
                track_number: Some(index as u32 + 1),
                disc_number: None,
                year: None,
                duration_ms: None,
                bitrate_kbps: None,
                sample_rate: None,
                channels: None,
                artwork_id: None,
                artist_id: artist,
                album_id: album,
            };
            upsert_track(&conn, &input).unwrap();
        }
        drop(conn);
        ids.extend(
            db.list_tracks(None, 50, 0)
                .unwrap()
                .tracks
                .iter()
                .map(|t| t.id),
        );
        (folder.id, ids)
    }

    #[test]
    fn playlist_crud_validates_names_and_orders_tracks() {
        let db = Database::in_memory().unwrap();
        let (_folder, ids) = seed(&db);
        assert_eq!(
            db.create_playlist("   ").unwrap_err().code,
            ErrorCode::InvalidPlaylistName
        );
        assert_eq!(
            db.create_playlist(&"x".repeat(121)).unwrap_err().code,
            ErrorCode::InvalidPlaylistName
        );
        let playlist = db.create_playlist("  Road Trip  ").unwrap();
        assert_eq!(playlist.name, "Road Trip");
        assert_eq!(playlist.track_count, 0);
        assert_eq!(db.list_playlists().unwrap().len(), 1);

        let renamed = db.rename_playlist(playlist.id, "Drive").unwrap();
        assert_eq!(renamed.name, "Drive");
        assert_eq!(
            db.rename_playlist(999, "x").unwrap_err().code,
            ErrorCode::PlaylistNotFound
        );

        db.add_track_to_playlist(playlist.id, ids[0]).unwrap();
        db.add_track_to_playlist(playlist.id, ids[1]).unwrap();
        db.add_track_to_playlist(playlist.id, ids[2]).unwrap();
        db.add_track_to_playlist(playlist.id, ids[0]).unwrap(); // duplicate: no-op
        assert_eq!(
            db.add_track_to_playlist(playlist.id, 999).unwrap_err().code,
            ErrorCode::TrackNotFound
        );
        assert_eq!(
            db.add_track_to_playlist(999, ids[0]).unwrap_err().code,
            ErrorCode::PlaylistNotFound
        );
        let detail = db.get_playlist(playlist.id).unwrap();
        assert_eq!(detail.playlist.track_count, 3);
        let order: Vec<_> = detail.tracks.iter().map(|t| t.id).collect();
        assert_eq!(order, ids);

        db.reorder_playlist_tracks(playlist.id, &[ids[2], ids[0], ids[1]])
            .unwrap();
        let order: Vec<_> = db
            .get_playlist(playlist.id)
            .unwrap()
            .tracks
            .iter()
            .map(|t| t.id)
            .collect();
        assert_eq!(order, vec![ids[2], ids[0], ids[1]]);
        assert_eq!(
            db.reorder_playlist_tracks(playlist.id, &[ids[0], ids[1]])
                .unwrap_err()
                .code,
            ErrorCode::InvalidPlaylistOrder
        );
        assert_eq!(
            db.reorder_playlist_tracks(playlist.id, &[ids[0], ids[1], 999])
                .unwrap_err()
                .code,
            ErrorCode::InvalidPlaylistOrder
        );

        db.remove_track_from_playlist(playlist.id, ids[0]).unwrap();
        let detail = db.get_playlist(playlist.id).unwrap();
        let order: Vec<_> = detail.tracks.iter().map(|t| t.id).collect();
        assert_eq!(order, vec![ids[2], ids[1]]);
        let positions: Vec<i64> = db
            .conn()
            .prepare(
                "SELECT position FROM playlist_tracks WHERE playlist_id = ?1 ORDER BY position",
            )
            .unwrap()
            .query_map(params![playlist.id], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(positions, vec![0, 1]);

        db.delete_playlist(playlist.id).unwrap();
        assert!(db.list_playlists().unwrap().is_empty());
        assert_eq!(
            db.get_playlist(playlist.id).unwrap_err().code,
            ErrorCode::PlaylistNotFound
        );
        assert_eq!(
            db.delete_playlist(playlist.id).unwrap_err().code,
            ErrorCode::PlaylistNotFound
        );
    }

    #[test]
    fn favorites_toggle_and_list_newest_first() {
        let db = Database::in_memory().unwrap();
        let (_folder, ids) = seed(&db);
        assert!(db.list_favorites().unwrap().is_empty());
        assert!(db.list_favorite_ids().unwrap().is_empty());

        assert!(db.set_favorite(ids[0], true).unwrap());
        assert!(db.set_favorite(ids[0], true).unwrap()); // idempotent
        assert!(db.set_favorite(ids[1], true).unwrap());
        assert_eq!(db.list_favorite_ids().unwrap().len(), 2);
        assert_eq!(db.list_favorites().unwrap().len(), 2);
        assert_eq!(
            db.set_favorite(999, true).unwrap_err().code,
            ErrorCode::TrackNotFound
        );

        assert!(!db.set_favorite(ids[0], false).unwrap());
        assert!(!db.set_favorite(ids[0], false).unwrap());
        assert_eq!(db.list_favorite_ids().unwrap(), vec![ids[1]]);
        assert_eq!(db.list_favorites().unwrap()[0].id, ids[1]);
    }

    #[test]
    fn search_groups_tracks_albums_artists_playlists() {
        let db = Database::in_memory().unwrap();
        let (_folder, _ids) = seed(&db);
        let created = db.create_playlist("Alpha Mix").unwrap();

        let results = db.search_library("alpha", 20).unwrap();
        assert_eq!(results.tracks.len(), 3);
        assert_eq!(results.albums.len(), 0);
        assert_eq!(results.artists.len(), 1);
        assert_eq!(results.artists[0].name, "Alpha");
        assert_eq!(results.playlists.len(), 1);
        assert_eq!(results.playlists[0].id, created.id);

        let by_album = db.search_library("fixture", 20).unwrap();
        assert_eq!(by_album.tracks.len(), 3);
        assert_eq!(by_album.albums.len(), 1);
        assert_eq!(by_album.playlists.len(), 0);

        let limited = db.search_library("alpha", 1).unwrap();
        assert_eq!(limited.tracks.len(), 1);
        assert_eq!(limited.artists.len(), 1);

        // Empty and wildcard queries stay safe and literal.
        assert!(db.search_library("  ", 20).unwrap().tracks.is_empty());
        assert!(db.search_library("%", 20).unwrap().tracks.is_empty());
    }

    #[test]
    fn removing_a_folder_cascades_tracks_playlist_rows_and_favorites() {
        let db = Database::in_memory().unwrap();
        let (folder_id, ids) = seed(&db);
        let playlist = db.create_playlist("Mix").unwrap();
        db.add_track_to_playlist(playlist.id, ids[0]).unwrap();
        db.set_favorite(ids[0], true).unwrap();

        assert_eq!(
            db.remove_folder(999).unwrap_err().code,
            ErrorCode::InvalidFolder
        );
        db.remove_folder(folder_id).unwrap();
        assert_eq!(db.list_tracks(None, 50, 0).unwrap().total, 0);
        assert!(db.list_favorites().unwrap().is_empty());
        let detail = db.get_playlist(playlist.id).unwrap();
        assert!(detail.tracks.is_empty());
        assert_eq!(detail.playlist.track_count, 0);
        // Empty orphaned albums/artists remain harmless list entries.
        assert!(db.list_folders().unwrap().is_empty());
    }

    #[test]
    fn streaming_tracks_round_trip_in_favorites_and_mixed_playlists() {
        let db = Database::in_memory().unwrap();
        let (_folder, local_ids) = seed(&db);
        let stream = SavedStreamTrack {
            id: -4242,
            provider: "youtube-music".into(),
            external_id: "dQw4w9WgXcQ".into(),
            title: "Stream Song".into(),
            artist: Some("Stream Artist".into()),
            album: Some("Stream Album".into()),
            duration_ms: Some(212_000),
            thumbnail_url: Some("https://lh3.googleusercontent.com/example".into()),
        };

        // Provider is off by default -> saved stream tracks report available = false.
        assert!(db.set_stream_favorite(&stream, true).unwrap());
        assert!(db.set_stream_favorite(&stream, true).unwrap()); // idempotent
        assert_eq!(db.list_favorite_ids().unwrap(), vec![-4242]);
        let favs = db.list_favorites().unwrap();
        assert_eq!(favs.len(), 1);
        assert_eq!(favs[0].id, -4242);
        assert_eq!(favs[0].source, "youtube-music");
        assert!(!favs[0].available);
        assert_eq!(
            favs[0].thumbnail_url.as_deref(),
            Some("https://lh3.googleusercontent.com/example")
        );

        // Enabling the provider marks saved stream tracks available again.
        db.save_provider_config("youtube-music", None, None, true)
            .unwrap();
        assert!(db.list_favorites().unwrap()[0].available);

        // Mixed local + streaming playlist supports count, reorder, and removal.
        let playlist = db.create_playlist("Mixed").unwrap();
        db.add_track_to_playlist(playlist.id, local_ids[0]).unwrap();
        db.add_stream_track_to_playlist(playlist.id, &stream)
            .unwrap();
        db.add_stream_track_to_playlist(playlist.id, &stream)
            .unwrap(); // duplicate no-op
        db.add_track_to_playlist(playlist.id, local_ids[1]).unwrap();

        let detail = db.get_playlist(playlist.id).unwrap();
        assert_eq!(detail.playlist.track_count, 3);
        let order: Vec<i64> = detail.tracks.iter().map(|t| t.id).collect();
        assert_eq!(order, vec![local_ids[0], -4242, local_ids[1]]);
        assert!(detail.tracks[1].available);

        db.reorder_playlist_tracks(playlist.id, &[-4242, local_ids[1], local_ids[0]])
            .unwrap();
        let reordered: Vec<i64> = db
            .get_playlist(playlist.id)
            .unwrap()
            .tracks
            .iter()
            .map(|t| t.id)
            .collect();
        assert_eq!(reordered, vec![-4242, local_ids[1], local_ids[0]]);

        db.remove_track_from_playlist(playlist.id, -4242).unwrap();
        let after_remove = db.get_playlist(playlist.id).unwrap();
        assert_eq!(after_remove.playlist.track_count, 2);
        let remaining: Vec<i64> = after_remove.tracks.iter().map(|t| t.id).collect();
        assert_eq!(remaining, vec![local_ids[1], local_ids[0]]);

        // Unliking removes only the favorite, not the saved metadata record.
        assert!(!db.set_favorite(-4242, false).unwrap());
        assert!(db.list_favorites().unwrap().is_empty());
        assert_eq!(
            db.saved_stream_track(-4242).unwrap().unwrap().external_id,
            "dQw4w9WgXcQ"
        );
    }

    #[test]
    fn recently_played_records_dedupes_orders_and_clears() {
        let db = Database::in_memory().unwrap();
        let (_folder, local_ids) = seed(&db);
        let stream = SavedStreamTrack {
            id: -7777,
            provider: "youtube-music".into(),
            external_id: "abc12345678".into(),
            title: "Recent Stream".into(),
            artist: Some("Yorushika".into()),
            album: Some("Elma".into()),
            duration_ms: Some(200_000),
            thumbnail_url: Some("https://lh3.googleusercontent.com/recent".into()),
        };

        db.save_provider_config("youtube-music", None, None, true)
            .unwrap();
        db.record_recently_played_local(local_ids[0]).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        db.record_recently_played_stream(&stream).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        // Replaying local_ids[0] bumps it back to the top without duplicating.
        db.record_recently_played_local(local_ids[0]).unwrap();

        let recent = db.list_recently_played(12).unwrap();
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].id, local_ids[0]);
        assert_eq!(recent[1].id, -7777);
        assert!(recent[1].available);

        // Respects limit.
        assert_eq!(db.list_recently_played(1).unwrap().len(), 1);

        // Clear empties history.
        db.clear_recently_played().unwrap();
        assert!(db.list_recently_played(12).unwrap().is_empty());
    }
}
