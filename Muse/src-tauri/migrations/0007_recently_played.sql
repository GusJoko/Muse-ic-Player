-- Recently played history (metadata-only references to `tracks` or `stream_tracks`).
-- Never stores audio files or transient stream URLs.

CREATE TABLE recently_played (
    track_id INTEGER PRIMARY KEY,
    played_at INTEGER NOT NULL
);

CREATE INDEX idx_recently_played_at ON recently_played(played_at DESC);
