-- M5: normalized artists/albums, playlists, favorites, playback state, folder scan status.
-- Additive only: M3 tag text columns stay as the display value; ids are added beside them.

CREATE TABLE artists (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL COLLATE NOCASE UNIQUE,
    artwork_id INTEGER REFERENCES artwork(id) ON DELETE SET NULL,
    created_at INTEGER NOT NULL
);

CREATE TABLE albums (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    title TEXT NOT NULL,
    artist_id INTEGER REFERENCES artists(id) ON DELETE SET NULL,
    artwork_id INTEGER REFERENCES artwork(id) ON DELETE SET NULL,
    release_year INTEGER,
    created_at INTEGER NOT NULL
);

-- Album identity is title + album artist; IFNULL keeps artist-less albums deduplicated
-- (SQLite treats NULLs as distinct in unique indexes).
CREATE UNIQUE INDEX idx_albums_identity ON albums(title COLLATE NOCASE, IFNULL(artist_id, -1));
CREATE INDEX idx_albums_artist_id ON albums(artist_id);

CREATE TABLE playlists (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    description TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE playlist_tracks (
    playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
    track_id INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    added_at INTEGER NOT NULL,
    PRIMARY KEY (playlist_id, track_id)
);

CREATE INDEX idx_playlist_tracks_position ON playlist_tracks(playlist_id, position);

CREATE TABLE favorites (
    track_id INTEGER PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL
);

CREATE TABLE playback_state (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    queue_track_ids TEXT NOT NULL,
    queue_index INTEGER,
    position_ms INTEGER NOT NULL,
    volume REAL NOT NULL,
    shuffle INTEGER NOT NULL,
    repeat_mode TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

ALTER TABLE tracks ADD COLUMN artist_id INTEGER REFERENCES artists(id) ON DELETE SET NULL;
ALTER TABLE tracks ADD COLUMN album_id INTEGER REFERENCES albums(id) ON DELETE SET NULL;
ALTER TABLE tracks ADD COLUMN source TEXT NOT NULL DEFAULT 'local';
ALTER TABLE tracks ADD COLUMN available INTEGER NOT NULL DEFAULT 1;

ALTER TABLE music_folders ADD COLUMN last_scanned_at INTEGER;
ALTER TABLE music_folders ADD COLUMN scan_status TEXT NOT NULL DEFAULT 'never';

CREATE INDEX idx_tracks_artist_id ON tracks(artist_id);
CREATE INDEX idx_tracks_album_id ON tracks(album_id);

-- Backfill: track artists, then album artists (compilations keep one album owner).
INSERT OR IGNORE INTO artists (name, created_at)
SELECT DISTINCT trim(artist), strftime('%s', 'now') * 1000
FROM tracks
WHERE artist IS NOT NULL AND trim(artist) <> '';

INSERT OR IGNORE INTO artists (name, created_at)
SELECT DISTINCT trim(COALESCE(album_artist, artist)), strftime('%s', 'now') * 1000
FROM tracks
WHERE COALESCE(album_artist, artist) IS NOT NULL
  AND trim(COALESCE(album_artist, artist)) <> '';

INSERT OR IGNORE INTO albums (title, artist_id, artwork_id, created_at)
SELECT trim(t.album),
       (
           SELECT ar.id FROM artists ar
           WHERE ar.name = trim(COALESCE(t.album_artist, t.artist))
       ),
       MAX(t.artwork_id),
       strftime('%s', 'now') * 1000
FROM tracks t
WHERE t.album IS NOT NULL AND trim(t.album) <> ''
GROUP BY trim(t.album), trim(COALESCE(t.album_artist, t.artist));

UPDATE tracks
SET artist_id = (
    SELECT ar.id FROM artists ar WHERE ar.name = trim(tracks.artist)
)
WHERE artist IS NOT NULL AND trim(artist) <> '';

UPDATE tracks
SET album_id = (
    SELECT al.id FROM albums al
    WHERE al.title = trim(tracks.album) COLLATE NOCASE
      AND IFNULL(al.artist_id, -1) = IFNULL((
          SELECT ar.id FROM artists ar
          WHERE ar.name = trim(COALESCE(tracks.album_artist, tracks.artist))
      ), -1)
    LIMIT 1
)
WHERE album IS NOT NULL AND trim(album) <> '';

UPDATE albums
SET artwork_id = (
    SELECT MAX(t.artwork_id) FROM tracks t
    WHERE t.album_id = albums.id AND t.artwork_id IS NOT NULL
)
WHERE artwork_id IS NULL;

UPDATE artists
SET artwork_id = (
    SELECT MAX(t.artwork_id) FROM tracks t
    WHERE t.artist_id = artists.id AND t.artwork_id IS NOT NULL
)
WHERE artwork_id IS NULL;
