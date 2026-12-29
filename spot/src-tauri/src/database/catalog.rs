//! Normalized artists and albums: scanner upserts plus browse queries.

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;

use super::library::{TRACK_COLUMNS, Track, row_to_track};
use super::{Database, db_error, now_ms};
use crate::error::AppError;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumSummary {
    pub id: i64,
    pub title: String,
    pub artist_id: Option<i64>,
    /// Album artist display name (joined); `None` for albums without one.
    pub artist: Option<String>,
    pub artwork_id: Option<i64>,
    pub year: Option<u32>,
    pub track_count: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumDetail {
    pub album: AlbumSummary,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistSummary {
    pub id: i64,
    pub name: String,
    pub artwork_id: Option<i64>,
    pub track_count: u64,
    pub album_count: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistDetail {
    pub artist: ArtistSummary,
    pub albums: Vec<AlbumSummary>,
    pub tracks: Vec<Track>,
}

pub(crate) const ALBUM_SELECT: &str = "SELECT al.id, al.title, al.artist_id, ar.name, al.artwork_id, \
     al.release_year, (SELECT count(*) FROM tracks t WHERE t.album_id = al.id) \
     FROM albums al LEFT JOIN artists ar ON ar.id = al.artist_id";
const ALBUM_ORDER: &str = "ORDER BY al.title COLLATE NOCASE, ar.name COLLATE NOCASE";
/// Album tracks play in disc/track order; untagged rows sort first by title.
const ALBUM_TRACK_ORDER: &str =
    "ORDER BY IFNULL(t.disc_number, 1), IFNULL(t.track_number, 0), t.title COLLATE NOCASE, t.path";
/// Tracks credited to an artist directly, plus every track of an album the artist owns.
const ARTIST_TRACKS: &str =
    "t.artist_id = ?1 OR t.album_id IN (SELECT id FROM albums WHERE artist_id = ?1)";

pub(crate) const ARTIST_SELECT: &str = "SELECT ar.id, ar.name, ar.artwork_id, \
     (SELECT count(*) FROM tracks t WHERE t.artist_id = ar.id OR t.album_id IN \
        (SELECT id FROM albums WHERE artist_id = ar.id)), \
     (SELECT count(*) FROM albums al WHERE al.artist_id = ar.id) \
     FROM artists ar";
const ARTIST_ORDER: &str = "ORDER BY ar.name COLLATE NOCASE";

/// Resolves (or creates) an artist by trimmed name; blank names are `None`.
pub fn upsert_artist(conn: &Connection, name: &str) -> Result<Option<i64>, AppError> {
    let name = name.trim();
    if name.is_empty() {
        return Ok(None);
    }
    conn.execute(
        "INSERT OR IGNORE INTO artists (name, created_at) VALUES (?1, ?2)",
        params![name, now_ms()],
    )
    .map_err(db_error)?;
    conn.query_row(
        "SELECT id FROM artists WHERE name = ?1",
        params![name],
        |row| row.get(0),
    )
    .map(Some)
    .map_err(db_error)
}

/// Resolves (or creates) an album keyed by title + album artist, filling missing
/// artwork/year on an existing row. Blank titles are `None`.
pub fn upsert_album(
    conn: &Connection,
    title: &str,
    artist_id: Option<i64>,
    artwork_id: Option<i64>,
    year: Option<u32>,
) -> Result<Option<i64>, AppError> {
    let title = title.trim();
    if title.is_empty() {
        return Ok(None);
    }
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM albums WHERE title = ?1 COLLATE NOCASE AND IFNULL(artist_id, -1) = IFNULL(?2, -1)",
            params![title, artist_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(db_error)?;
    if let Some(id) = existing {
        conn.execute(
            "UPDATE albums SET artwork_id = COALESCE(artwork_id, ?2), \
             release_year = COALESCE(release_year, ?3) WHERE id = ?1",
            params![id, artwork_id, year],
        )
        .map_err(db_error)?;
        return Ok(Some(id));
    }
    conn.execute(
        "INSERT INTO albums (title, artist_id, artwork_id, release_year, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![title, artist_id, artwork_id, year, now_ms()],
    )
    .map_err(db_error)?;
    Ok(Some(conn.last_insert_rowid()))
}

impl Database {
    pub fn list_albums(&self) -> Result<Vec<AlbumSummary>, AppError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare(&format!("{ALBUM_SELECT} {ALBUM_ORDER}"))
            .map_err(db_error)?;
        stmt.query_map([], row_to_album)
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)
    }

    pub fn get_album(&self, album_id: i64) -> Result<Option<AlbumDetail>, AppError> {
        let conn = self.conn();
        let album = conn
            .query_row(
                &format!("{ALBUM_SELECT} WHERE al.id = ?1"),
                params![album_id],
                row_to_album,
            )
            .optional()
            .map_err(db_error)?;
        let Some(album) = album else {
            return Ok(None);
        };
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {TRACK_COLUMNS} FROM tracks t WHERE t.album_id = ?1 {ALBUM_TRACK_ORDER}"
            ))
            .map_err(db_error)?;
        let tracks = stmt
            .query_map(params![album_id], row_to_track)
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;
        Ok(Some(AlbumDetail { album, tracks }))
    }

    pub fn list_artists(&self) -> Result<Vec<ArtistSummary>, AppError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare(&format!("{ARTIST_SELECT} {ARTIST_ORDER}"))
            .map_err(db_error)?;
        stmt.query_map([], row_to_artist)
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)
    }

    pub fn get_artist(&self, artist_id: i64) -> Result<Option<ArtistDetail>, AppError> {
        let conn = self.conn();
        let artist = conn
            .query_row(
                &format!("{ARTIST_SELECT} WHERE ar.id = ?1"),
                params![artist_id],
                row_to_artist,
            )
            .optional()
            .map_err(db_error)?;
        let Some(artist) = artist else {
            return Ok(None);
        };
        let mut album_stmt = conn
            .prepare(&format!(
                "{ALBUM_SELECT} WHERE al.artist_id = ?1 {ALBUM_ORDER}"
            ))
            .map_err(db_error)?;
        let albums = album_stmt
            .query_map(params![artist_id], row_to_album)
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;
        let mut track_stmt = conn
            .prepare(&format!(
                "SELECT {TRACK_COLUMNS} FROM tracks t WHERE {ARTIST_TRACKS} \
                 ORDER BY t.album COLLATE NOCASE, IFNULL(t.disc_number, 1), \
                 IFNULL(t.track_number, 0), t.title COLLATE NOCASE, t.path"
            ))
            .map_err(db_error)?;
        let tracks = track_stmt
            .query_map(params![artist_id], row_to_track)
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;
        Ok(Some(ArtistDetail {
            artist,
            albums,
            tracks,
        }))
    }
}

pub(crate) fn row_to_album(row: &Row<'_>) -> rusqlite::Result<AlbumSummary> {
    Ok(AlbumSummary {
        id: row.get(0)?,
        title: row.get(1)?,
        artist_id: row.get(2)?,
        artist: row.get(3)?,
        artwork_id: row.get(4)?,
        year: row.get(5)?,
        track_count: row.get::<_, i64>(6)?.max(0) as u64,
    })
}

pub(crate) fn row_to_artist(row: &Row<'_>) -> rusqlite::Result<ArtistSummary> {
    Ok(ArtistSummary {
        id: row.get(0)?,
        name: row.get(1)?,
        artwork_id: row.get(2)?,
        track_count: row.get::<_, i64>(3)?.max(0) as u64,
        album_count: row.get::<_, i64>(4)?.max(0) as u64,
    })
}

#[cfg(test)]
mod tests {
    use super::super::library::{TrackSort, TrackUpsert, UpsertOutcome, upsert_track};
    use super::super::{ArtworkUpsert, upsert_artwork};
    use super::*;

    fn track_input<'a>(
        folder_id: i64,
        path: &'a str,
        title: &'a str,
        artist: Option<&'a str>,
        album: Option<&'a str>,
        album_artist: Option<&'a str>,
    ) -> TrackUpsert<'a> {
        TrackUpsert {
            folder_id,
            path,
            file_name: path.rsplit('\\').next().unwrap_or(path),
            extension: "mp3",
            file_size: 1,
            modified_at: None,
            title,
            artist,
            album,
            album_artist,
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
        }
    }

    #[test]
    fn album_upsert_dedupes_by_title_and_album_artist() {
        let db = Database::in_memory().unwrap();
        let conn = db.conn();
        let various = upsert_artist(&conn, "Various").unwrap().unwrap();
        let again = upsert_artist(&conn, "  various  ").unwrap().unwrap();
        assert_eq!(various, again, "case/space-insensitive artist reuse");
        assert_eq!(upsert_artist(&conn, "   ").unwrap(), None);
        assert_eq!(
            upsert_album(&conn, "", Some(various), None, None).unwrap(),
            None
        );

        let first = upsert_album(&conn, "Comp", Some(various), None, Some(1999))
            .unwrap()
            .unwrap();
        let same = upsert_album(&conn, "comp", Some(various), None, None)
            .unwrap()
            .unwrap();
        assert_eq!(first, same);
        // An album with no artist still dedupes (NULLs are distinct in SQLite indexes).
        let orphan = upsert_album(&conn, "Orphan", None, None, None)
            .unwrap()
            .unwrap();
        let orphan_again = upsert_album(&conn, "Orphan", None, None, None)
            .unwrap()
            .unwrap();
        assert_eq!(orphan, orphan_again);
        drop(conn);

        let albums = db.list_albums().unwrap();
        assert_eq!(albums.len(), 2);
        let comp = albums.iter().find(|album| album.title == "Comp").unwrap();
        assert_eq!(comp.artist.as_deref(), Some("Various"));
        assert_eq!(comp.year, Some(1999));
        assert_eq!(comp.track_count, 0);
    }

    #[test]
    fn compilation_tracks_share_one_album_and_artists_list_both_roles() {
        let db = Database::in_memory().unwrap();
        let folder = db.add_folder("C:\\Music").unwrap();
        let conn = db.conn();
        let art = upsert_artwork(
            &conn,
            &ArtworkUpsert {
                hash: "cover",
                mime: "image/png",
                bytes: &[9, 9],
            },
        )
        .unwrap();

        let mut alpha = track_input(
            folder.id,
            "C:\\Music\\a.mp3",
            "A",
            Some("Alpha"),
            Some("Comp"),
            Some("Various"),
        );
        alpha.artwork_id = Some(art);
        alpha.artist_id = upsert_artist(&conn, "Alpha").unwrap();
        let various = upsert_artist(&conn, "Various").unwrap();
        alpha.album_id = upsert_album(&conn, "Comp", various, Some(art), None).unwrap();
        assert_eq!(
            upsert_track(&conn, &alpha).unwrap(),
            UpsertOutcome::Inserted
        );

        let mut bravo = track_input(
            folder.id,
            "C:\\Music\\b.mp3",
            "B",
            Some("Bravo"),
            Some("Comp"),
            Some("Various"),
        );
        bravo.artist_id = upsert_artist(&conn, "Bravo").unwrap();
        bravo.album_id = upsert_album(&conn, "Comp", various, None, None).unwrap();
        upsert_track(&conn, &bravo).unwrap();
        drop(conn);

        let albums = db.list_albums().unwrap();
        assert_eq!(albums.len(), 1, "compilation stays one album");
        assert_eq!(albums[0].track_count, 2);
        assert_eq!(albums[0].artwork_id, Some(art));

        let artists = db.list_artists().unwrap();
        let names: Vec<_> = artists.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "Bravo", "Various"]);
        let various_row = artists.iter().find(|a| a.name == "Various").unwrap();
        assert_eq!(various_row.album_count, 1);
        assert_eq!(
            various_row.track_count, 2,
            "album owner counts every album track"
        );

        let album = db.get_album(albums[0].id).unwrap().expect("album detail");
        assert_eq!(album.tracks.len(), 2);
        assert_eq!(album.album.artist.as_deref(), Some("Various"));

        let detail = db
            .get_artist(various_row.id)
            .unwrap()
            .expect("artist detail");
        assert_eq!(detail.albums.len(), 1);
        assert_eq!(detail.tracks.len(), 2);
        assert!(db.get_album(9999).unwrap().is_none());
        assert!(db.get_artist(9999).unwrap().is_none());
        assert_eq!(db.artwork_by_id(art).unwrap().unwrap().bytes, vec![9, 9]);
        assert!(db.artwork_by_id(9999).unwrap().is_none());
    }

    #[test]
    fn recent_sort_uses_insertion_order_and_ids_round_trip() {
        let db = Database::in_memory().unwrap();
        let folder = db.add_folder("C:\\Music").unwrap();
        let conn = db.conn();
        for (path, title) in [("C:\\Music\\a.mp3", "Zulu"), ("C:\\Music\\b.mp3", "Alpha")] {
            upsert_track(
                &conn,
                &track_input(folder.id, path, title, None, None, None),
            )
            .unwrap();
        }
        drop(conn);

        let by_title = db
            .list_tracks_sorted(None, TrackSort::Title, 50, 0)
            .unwrap();
        let titles: Vec<_> = by_title.tracks.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, ["Alpha", "Zulu"]);
        let recent = db
            .list_tracks_sorted(None, TrackSort::Recent, 50, 0)
            .unwrap();
        let titles: Vec<_> = recent.tracks.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, ["Alpha", "Zulu"]);

        let track = &recent.tracks[0];
        assert_eq!(track.source, "local");
        assert!(track.available);
        assert_eq!(track.artist_id, None);
        assert_eq!(track.album_id, None);
    }
}
