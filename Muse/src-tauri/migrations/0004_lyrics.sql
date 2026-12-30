-- M7: one cached lyrics document per track, keyed by the source list that produced it.
CREATE TABLE lyrics (
    track_id    INTEGER PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE,
    status      TEXT NOT NULL,
    provider    TEXT,
    sources_key TEXT NOT NULL,
    lines       TEXT,
    reason      TEXT NOT NULL DEFAULT 'none',
    fetched_at  INTEGER NOT NULL,
    retry_after INTEGER NOT NULL
);
