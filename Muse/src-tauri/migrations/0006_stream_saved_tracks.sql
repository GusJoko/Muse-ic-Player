-- Metadata-only storage for saved streaming tracks in Liked Songs and playlists.
-- Never stores audio files or transient stream URLs; stream URLs are resolved
-- fresh on playback from `(provider, external_id)`.

CREATE TABLE stream_tracks (
    id INTEGER PRIMARY KEY,
    provider TEXT NOT NULL,
    external_id TEXT NOT NULL,
    title TEXT NOT NULL,
    artist TEXT,
    album TEXT,
    duration_ms INTEGER,
    thumbnail_url TEXT,
    created_at INTEGER NOT NULL,
    UNIQUE(provider, external_id)
);

CREATE TABLE stream_favorites (
    stream_id INTEGER PRIMARY KEY REFERENCES stream_tracks(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL
);

CREATE TABLE playlist_stream_tracks (
    playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
    stream_id INTEGER NOT NULL REFERENCES stream_tracks(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    added_at INTEGER NOT NULL,
    PRIMARY KEY (playlist_id, stream_id)
);

CREATE INDEX idx_playlist_stream_tracks_pos ON playlist_stream_tracks(playlist_id, position);
