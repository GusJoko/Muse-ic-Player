-- Listening stats, recommendation feedback loop (completed / skip), and cached lyric romanization/translations.

CREATE TABLE IF NOT EXISTS track_stats (
    track_key       TEXT PRIMARY KEY,
    track_id        INTEGER,
    provider        TEXT,
    external_id     TEXT,
    title           TEXT NOT NULL,
    artist          TEXT,
    album           TEXT,
    thumbnail_url   TEXT,
    play_count      INTEGER NOT NULL DEFAULT 0,
    completed_count INTEGER NOT NULL DEFAULT 0,
    skip_count      INTEGER NOT NULL DEFAULT 0,
    total_listen_ms INTEGER NOT NULL DEFAULT 0,
    last_played_at  INTEGER NOT NULL DEFAULT 0,
    last_skipped_at INTEGER
);

CREATE INDEX IF NOT EXISTS idx_track_stats_plays ON track_stats (play_count DESC, total_listen_ms DESC);
CREATE INDEX IF NOT EXISTS idx_track_stats_track_id ON track_stats (track_id);

CREATE TABLE IF NOT EXISTS listening_events (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    track_key       TEXT NOT NULL,
    track_id        INTEGER,
    provider        TEXT,
    external_id     TEXT,
    title           TEXT NOT NULL,
    artist          TEXT,
    album           TEXT,
    thumbnail_url   TEXT,
    listened_ms     INTEGER NOT NULL DEFAULT 0,
    duration_ms     INTEGER,
    event_type      TEXT NOT NULL, -- 'completed' | 'skip' | 'play'
    played_at       INTEGER NOT NULL,
    month_key       TEXT NOT NULL  -- 'YYYY-MM'
);

CREATE INDEX IF NOT EXISTS idx_listening_events_month ON listening_events (month_key, played_at DESC);
CREATE INDEX IF NOT EXISTS idx_listening_events_played_at ON listening_events (played_at DESC);
CREATE INDEX IF NOT EXISTS idx_listening_events_track_key ON listening_events (track_key);

CREATE TABLE IF NOT EXISTS lyrics_translations (
    track_id        INTEGER NOT NULL,
    mode            TEXT NOT NULL, -- 'romaji' | 'id' | 'en'
    lines_json      TEXT NOT NULL,
    updated_at      INTEGER NOT NULL,
    PRIMARY KEY (track_id, mode)
);
