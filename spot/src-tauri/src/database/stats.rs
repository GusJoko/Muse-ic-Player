//! Listening stats (Mini Wrapped), Like/Skip feedback storage, and cached lyric
//! romanization / translations in SQLite.

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{OptionalExtension, params};
use serde::Serialize;

use crate::database::{Database, db_error, now_ms};
use crate::error::AppError;
use crate::ranking::{TrackAffinity, normalize_semantic_key};

#[derive(Debug, Clone)]
pub struct ListeningEventInput {
    pub track_id: i64,
    pub provider: Option<String>,
    pub external_id: Option<String>,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub thumbnail_url: Option<String>,
    #[allow(dead_code)]
    pub listened_ms: u64,
    pub duration_ms: Option<u64>,
    /// `"completed"` | `"skip"` | `"play"`
    #[allow(dead_code)]
    pub event_type: &'static str,
}

pub type AffinityMaps = (HashMap<i64, TrackAffinity>, HashMap<String, TrackAffinity>);
pub type SeedTrackRow = (String, String, String, Option<String>);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopTrackStat {
    pub track_key: String,
    pub track_id: Option<i64>,
    pub provider: Option<String>,
    pub external_id: Option<String>,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub thumbnail_url: Option<String>,
    pub play_count: i64,
    pub completed_count: i64,
    pub total_listen_ms: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopArtistStat {
    pub artist: String,
    pub play_count: i64,
    pub total_listen_ms: i64,
    pub thumbnail_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEventStat {
    pub id: i64,
    pub track_id: Option<i64>,
    pub provider: Option<String>,
    pub external_id: Option<String>,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub thumbnail_url: Option<String>,
    pub listened_ms: i64,
    pub duration_ms: Option<i64>,
    pub event_type: String,
    pub played_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListeningSummary {
    pub period: String,
    pub month_key: String,
    pub total_listen_ms: i64,
    pub total_plays: i64,
    pub completed_plays: i64,
    pub skip_count: i64,
    pub unique_tracks: i64,
    pub top_tracks: Vec<TopTrackStat>,
    pub top_artists: Vec<TopArtistStat>,
    pub recent_history: Vec<HistoryEventStat>,
}

/// Computes current UTC `YYYY-MM` without extra date crates (Howard Hinnant's civil-from-days).
pub fn current_month_key() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    month_key_from_unix_secs(secs)
}

fn month_key_from_unix_secs(secs: i64) -> String {
    let z = secs.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}")
}

fn canonical_track_key(title: &str, artist: Option<&str>, track_id: i64) -> String {
    let k = normalize_semantic_key(title, artist);
    if k.is_empty() {
        format!("id:{track_id}")
    } else {
        k
    }
}

impl Database {
    /// Starts a live listening session immediately when a track begins playing.
    /// Returns `(event_id, track_key)` so the session can be updated live as the song plays
    /// or finalized as `"completed"` / `"skip"` when it ends or switches.
    pub fn start_listening_event(
        &self,
        input: &ListeningEventInput,
    ) -> Result<(i64, String), AppError> {
        let now = now_ms();
        let month_key = current_month_key();
        let track_key = canonical_track_key(&input.title, input.artist.as_deref(), input.track_id);
        let duration = input.duration_ms.map(|d| d as i64);

        let conn = self.conn();
        let tx = conn.unchecked_transaction().map_err(db_error)?;
        tx.execute(
            "INSERT INTO listening_events
                (track_key, track_id, provider, external_id, title, artist, album, thumbnail_url,
                 listened_ms, duration_ms, event_type, played_at, month_key)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, ?9, 'play', ?10, ?11)",
            params![
                track_key,
                input.track_id,
                input.provider,
                input.external_id,
                input.title,
                input.artist,
                input.album,
                input.thumbnail_url,
                duration,
                now,
                month_key,
            ],
        )
        .map_err(db_error)?;
        let event_id = tx.last_insert_rowid();

        tx.execute(
            "INSERT INTO track_stats
                (track_key, track_id, provider, external_id, title, artist, album, thumbnail_url,
                 play_count, completed_count, skip_count, total_listen_ms, last_played_at, last_skipped_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 1, 0, 0, 0, ?9, NULL)
             ON CONFLICT(track_key) DO UPDATE SET
                track_id = COALESCE(excluded.track_id, track_stats.track_id),
                provider = COALESCE(excluded.provider, track_stats.provider),
                external_id = COALESCE(excluded.external_id, track_stats.external_id),
                title = excluded.title,
                artist = COALESCE(excluded.artist, track_stats.artist),
                album = COALESCE(excluded.album, track_stats.album),
                thumbnail_url = COALESCE(excluded.thumbnail_url, track_stats.thumbnail_url),
                play_count = track_stats.play_count + 1,
                last_played_at = MAX(track_stats.last_played_at, excluded.last_played_at)",
            params![
                track_key,
                input.track_id,
                input.provider,
                input.external_id,
                input.title,
                input.artist,
                input.album,
                input.thumbnail_url,
                now,
            ],
        )
        .map_err(db_error)?;

        tx.execute(
            "DELETE FROM listening_events WHERE id NOT IN (
                SELECT id FROM listening_events ORDER BY played_at DESC, id DESC LIMIT 5000
             )",
            [],
        )
        .map_err(db_error)?;

        tx.commit().map_err(db_error)?;
        Ok((event_id, track_key))
    }

    /// Incrementally updates a live listening session's duration and event type (`play` -> `completed` | `skip`).
    #[allow(clippy::too_many_arguments)]
    pub fn update_listening_event(
        &self,
        event_id: i64,
        track_key: &str,
        delta_ms: u64,
        total_listened_ms: u64,
        duration_ms: Option<u64>,
        prev_type: &str,
        next_type: &str,
    ) -> Result<(), AppError> {
        let now = now_ms();
        let conn = self.conn();
        let tx = conn.unchecked_transaction().map_err(db_error)?;

        tx.execute(
            "UPDATE listening_events
             SET listened_ms = ?1,
                 duration_ms = COALESCE(?2, duration_ms),
                 event_type = ?3
             WHERE id = ?4",
            params![
                total_listened_ms as i64,
                duration_ms.map(|d| d as i64),
                next_type,
                event_id,
            ],
        )
        .map_err(db_error)?;

        let completed_delta: i64 = i64::from(prev_type != "completed" && next_type == "completed");
        let skip_delta: i64 = i64::from(prev_type != "skip" && next_type == "skip");
        let play_delta: i64 = if prev_type != "skip" && next_type == "skip" {
            -1
        } else {
            0
        };
        let skipped_at = if skip_delta > 0 { Some(now) } else { None };

        tx.execute(
            "UPDATE track_stats
             SET total_listen_ms = total_listen_ms + ?1,
                 completed_count = completed_count + ?2,
                 skip_count = skip_count + ?3,
                 play_count = MAX(0, play_count + ?4),
                 last_skipped_at = COALESCE(?5, last_skipped_at)
             WHERE track_key = ?6",
            params![
                delta_ms as i64,
                completed_delta,
                skip_delta,
                play_delta,
                skipped_at,
                track_key,
            ],
        )
        .map_err(db_error)?;

        tx.commit().map_err(db_error)?;
        Ok(())
    }

    /// Records one completed listen, partial listen, or early skip (`< 15s`) into SQLite.
    #[allow(dead_code)]
    pub fn record_listening_event(&self, input: &ListeningEventInput) -> Result<(), AppError> {
        let now = now_ms();
        let month_key = current_month_key();
        let track_key = canonical_track_key(&input.title, input.artist.as_deref(), input.track_id);
        let is_completed = i64::from(input.event_type == "completed");
        let is_skip = i64::from(input.event_type == "skip");
        let is_play = i64::from(input.event_type != "skip");
        let skipped_at = if is_skip > 0 { Some(now) } else { None };
        let listened = input.listened_ms as i64;
        let duration = input.duration_ms.map(|d| d as i64);

        let conn = self.conn();
        let tx = conn.unchecked_transaction().map_err(db_error)?;
        tx.execute(
            "INSERT INTO listening_events
                (track_key, track_id, provider, external_id, title, artist, album, thumbnail_url,
                 listened_ms, duration_ms, event_type, played_at, month_key)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                track_key,
                input.track_id,
                input.provider,
                input.external_id,
                input.title,
                input.artist,
                input.album,
                input.thumbnail_url,
                listened,
                duration,
                input.event_type,
                now,
                month_key,
            ],
        )
        .map_err(db_error)?;

        tx.execute(
            "INSERT INTO track_stats
                (track_key, track_id, provider, external_id, title, artist, album, thumbnail_url,
                 play_count, completed_count, skip_count, total_listen_ms, last_played_at, last_skipped_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
             ON CONFLICT(track_key) DO UPDATE SET
                track_id = COALESCE(excluded.track_id, track_stats.track_id),
                provider = COALESCE(excluded.provider, track_stats.provider),
                external_id = COALESCE(excluded.external_id, track_stats.external_id),
                title = excluded.title,
                artist = COALESCE(excluded.artist, track_stats.artist),
                album = COALESCE(excluded.album, track_stats.album),
                thumbnail_url = COALESCE(excluded.thumbnail_url, track_stats.thumbnail_url),
                play_count = track_stats.play_count + excluded.play_count,
                completed_count = track_stats.completed_count + excluded.completed_count,
                skip_count = track_stats.skip_count + excluded.skip_count,
                total_listen_ms = track_stats.total_listen_ms + excluded.total_listen_ms,
                last_played_at = MAX(track_stats.last_played_at, excluded.last_played_at),
                last_skipped_at = COALESCE(excluded.last_skipped_at, track_stats.last_skipped_at)",
            params![
                track_key,
                input.track_id,
                input.provider,
                input.external_id,
                input.title,
                input.artist,
                input.album,
                input.thumbnail_url,
                is_play,
                is_completed,
                is_skip,
                listened,
                now,
                skipped_at,
            ],
        )
        .map_err(db_error)?;

        // Keep event log bounded (last 5,000 events) so SQLite stays tiny.
        tx.execute(
            "DELETE FROM listening_events WHERE id NOT IN (
                SELECT id FROM listening_events ORDER BY played_at DESC, id DESC LIMIT 5000
             )",
            [],
        )
        .map_err(db_error)?;

        tx.commit().map_err(db_error)?;
        Ok(())
    }

    /// Returns Mini-Wrapped style listening statistics for `"month"` (current month) or `"all"`.
    pub fn listening_summary(&self, period: &str) -> Result<ListeningSummary, AppError> {
        let month_key = current_month_key();
        let filter_month = period != "all";
        let conn = self.conn();

        let (total_listen_ms, total_plays, completed_plays, skip_count, unique_tracks): (
            i64,
            i64,
            i64,
            i64,
            i64,
        ) = if filter_month {
            conn.query_row(
                "SELECT
                    COALESCE(SUM(listened_ms), 0),
                    COALESCE(SUM(CASE WHEN event_type != 'skip' THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN event_type = 'completed' THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN event_type = 'skip' THEN 1 ELSE 0 END), 0),
                    COUNT(DISTINCT CASE WHEN event_type != 'skip' THEN track_key END)
                 FROM listening_events
                 WHERE month_key = ?1",
                params![month_key],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .map_err(db_error)?
        } else {
            conn.query_row(
                "SELECT
                    COALESCE(SUM(listened_ms), 0),
                    COALESCE(SUM(CASE WHEN event_type != 'skip' THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN event_type = 'completed' THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN event_type = 'skip' THEN 1 ELSE 0 END), 0),
                    COUNT(DISTINCT CASE WHEN event_type != 'skip' THEN track_key END)
                 FROM listening_events",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .map_err(db_error)?
        };

        let top_tracks: Vec<TopTrackStat> = {
            let sql = if filter_month {
                "SELECT track_key, MAX(track_id), MAX(provider), MAX(external_id),
                        MAX(title), MAX(artist), MAX(album), MAX(thumbnail_url),
                        SUM(CASE WHEN event_type != 'skip' THEN 1 ELSE 0 END) AS plays,
                        SUM(CASE WHEN event_type = 'completed' THEN 1 ELSE 0 END) AS completed,
                        SUM(listened_ms) AS ms
                 FROM listening_events
                 WHERE month_key = ?1 AND event_type != 'skip'
                 GROUP BY track_key
                 ORDER BY plays DESC, ms DESC
                 LIMIT 12"
            } else {
                "SELECT track_key, MAX(track_id), MAX(provider), MAX(external_id),
                        MAX(title), MAX(artist), MAX(album), MAX(thumbnail_url),
                        SUM(CASE WHEN event_type != 'skip' THEN 1 ELSE 0 END) AS plays,
                        SUM(CASE WHEN event_type = 'completed' THEN 1 ELSE 0 END) AS completed,
                        SUM(listened_ms) AS ms
                 FROM listening_events
                 WHERE event_type != 'skip'
                 GROUP BY track_key
                 ORDER BY plays DESC, ms DESC
                 LIMIT 12"
            };
            let mut stmt = conn.prepare(sql).map_err(db_error)?;
            let map_row = |r: &rusqlite::Row<'_>| {
                Ok(TopTrackStat {
                    track_key: r.get(0)?,
                    track_id: r.get(1)?,
                    provider: r.get(2)?,
                    external_id: r.get(3)?,
                    title: r.get(4)?,
                    artist: r.get(5)?,
                    album: r.get(6)?,
                    thumbnail_url: r.get(7)?,
                    play_count: r.get(8)?,
                    completed_count: r.get(9)?,
                    total_listen_ms: r.get(10)?,
                })
            };
            if filter_month {
                stmt.query_map(params![month_key], map_row)
                    .map_err(db_error)?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(db_error)?
            } else {
                stmt.query_map([], map_row)
                    .map_err(db_error)?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(db_error)?
            }
        };

        let top_artists: Vec<TopArtistStat> = {
            let sql = if filter_month {
                "SELECT artist,
                        SUM(CASE WHEN event_type != 'skip' THEN 1 ELSE 0 END) AS plays,
                        SUM(listened_ms) AS ms,
                        MAX(thumbnail_url)
                 FROM listening_events
                 WHERE month_key = ?1 AND event_type != 'skip'
                   AND artist IS NOT NULL AND TRIM(artist) != ''
                 GROUP BY LOWER(TRIM(artist))
                 ORDER BY plays DESC, ms DESC
                 LIMIT 10"
            } else {
                "SELECT artist,
                        SUM(CASE WHEN event_type != 'skip' THEN 1 ELSE 0 END) AS plays,
                        SUM(listened_ms) AS ms,
                        MAX(thumbnail_url)
                 FROM listening_events
                 WHERE event_type != 'skip'
                   AND artist IS NOT NULL AND TRIM(artist) != ''
                 GROUP BY LOWER(TRIM(artist))
                 ORDER BY plays DESC, ms DESC
                 LIMIT 10"
            };
            let mut stmt = conn.prepare(sql).map_err(db_error)?;
            let map_row = |r: &rusqlite::Row<'_>| {
                Ok(TopArtistStat {
                    artist: r.get(0)?,
                    play_count: r.get(1)?,
                    total_listen_ms: r.get(2)?,
                    thumbnail_url: r.get(3)?,
                })
            };
            if filter_month {
                stmt.query_map(params![month_key], map_row)
                    .map_err(db_error)?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(db_error)?
            } else {
                stmt.query_map([], map_row)
                    .map_err(db_error)?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(db_error)?
            }
        };

        let recent_history: Vec<HistoryEventStat> = {
            let sql = if filter_month {
                "SELECT id, track_id, provider, external_id, title, artist, album, thumbnail_url,
                        listened_ms, duration_ms, event_type, played_at
                 FROM listening_events
                 WHERE month_key = ?1
                 ORDER BY played_at DESC, id DESC
                 LIMIT 30"
            } else {
                "SELECT id, track_id, provider, external_id, title, artist, album, thumbnail_url,
                        listened_ms, duration_ms, event_type, played_at
                 FROM listening_events
                 ORDER BY played_at DESC, id DESC
                 LIMIT 30"
            };
            let mut stmt = conn.prepare(sql).map_err(db_error)?;
            let map_row = |r: &rusqlite::Row<'_>| {
                Ok(HistoryEventStat {
                    id: r.get(0)?,
                    track_id: r.get(1)?,
                    provider: r.get(2)?,
                    external_id: r.get(3)?,
                    title: r.get(4)?,
                    artist: r.get(5)?,
                    album: r.get(6)?,
                    thumbnail_url: r.get(7)?,
                    listened_ms: r.get(8)?,
                    duration_ms: r.get(9)?,
                    event_type: r.get(10)?,
                    played_at: r.get(11)?,
                })
            };
            if filter_month {
                stmt.query_map(params![month_key], map_row)
                    .map_err(db_error)?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(db_error)?
            } else {
                stmt.query_map([], map_row)
                    .map_err(db_error)?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(db_error)?
            }
        };

        Ok(ListeningSummary {
            period: if filter_month {
                "month".to_string()
            } else {
                "all".to_string()
            },
            month_key,
            total_listen_ms,
            total_plays,
            completed_plays,
            skip_count,
            unique_tracks,
            top_tracks,
            top_artists,
            recent_history,
        })
    }

    pub fn clear_listening_stats(&self) -> Result<(), AppError> {
        let conn = self.conn();
        let tx = conn.unchecked_transaction().map_err(db_error)?;
        tx.execute("DELETE FROM listening_events", [])
            .map_err(db_error)?;
        tx.execute("DELETE FROM track_stats", [])
            .map_err(db_error)?;
        tx.commit().map_err(db_error)?;
        Ok(())
    }

    /// Loads aggregated Like / Completed / Skip affinities for `AffinityStore` on startup.
    pub fn load_affinities(&self) -> Result<AffinityMaps, AppError> {
        let conn = self.conn();
        let mut by_id: HashMap<i64, TrackAffinity> = HashMap::new();
        let mut by_key: HashMap<String, TrackAffinity> = HashMap::new();

        {
            let mut stmt = conn
                .prepare(
                    "SELECT track_key, track_id, completed_count, skip_count, last_skipped_at
                     FROM track_stats",
                )
                .map_err(db_error)?;
            let rows = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<i64>>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, i64>(3)?,
                        r.get::<_, Option<i64>>(4)?,
                    ))
                })
                .map_err(db_error)?;
            for row in rows.flatten() {
                let (key, tid, completed, skips, last_skip) = row;
                let entry = by_key.entry(key).or_default();
                entry.completed_count = completed;
                entry.skip_count = skips;
                entry.last_skipped_at = last_skip;
                if let Some(id) = tid {
                    let id_entry = by_id.entry(id).or_default();
                    id_entry.completed_count = completed;
                    id_entry.skip_count = skips;
                    id_entry.last_skipped_at = last_skip;
                }
            }
        }

        // Local liked tracks
        {
            let mut stmt = conn
                .prepare(
                    "SELECT f.track_id, t.title, t.artist
                     FROM favorites f
                     JOIN tracks t ON t.id = f.track_id",
                )
                .map_err(db_error)?;
            let rows = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Option<String>>(2)?,
                    ))
                })
                .map_err(db_error)?;
            for (tid, title, artist) in rows.flatten() {
                by_id.entry(tid).or_default().liked = true;
                let key = normalize_semantic_key(&title, artist.as_deref());
                if !key.is_empty() {
                    by_key.entry(key).or_default().liked = true;
                }
            }
        }

        // Streaming liked tracks
        {
            let mut stmt = conn
                .prepare(
                    "SELECT sf.stream_id, st.title, st.artist
                     FROM stream_favorites sf
                     JOIN stream_tracks st ON st.id = sf.stream_id",
                )
                .map_err(db_error)?;
            let rows = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Option<String>>(2)?,
                    ))
                })
                .map_err(db_error)?;
            for (sid, title, artist) in rows.flatten() {
                by_id.entry(sid).or_default().liked = true;
                let key = normalize_semantic_key(&title, artist.as_deref());
                if !key.is_empty() {
                    by_key.entry(key).or_default().liked = true;
                }
            }
        }

        Ok((by_id, by_key))
    }

    pub fn get_lyrics_translation(
        &self,
        track_id: i64,
        mode: &str,
    ) -> Result<Option<Vec<String>>, AppError> {
        let conn = self.conn();
        let raw: Option<String> = conn
            .query_row(
                "SELECT lines_json FROM lyrics_translations WHERE track_id = ?1 AND mode = ?2",
                params![track_id, mode],
                |r| r.get(0),
            )
            .optional()
            .map_err(db_error)?;
        Ok(raw.and_then(|json| serde_json::from_str::<Vec<String>>(&json).ok()))
    }

    pub fn save_lyrics_translation(
        &self,
        track_id: i64,
        mode: &str,
        lines: &[String],
    ) -> Result<(), AppError> {
        let json = serde_json::to_string(lines).unwrap_or_else(|_| "[]".to_string());
        let conn = self.conn();
        conn.execute(
            "INSERT INTO lyrics_translations (track_id, mode, lines_json, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(track_id, mode) DO UPDATE SET
                lines_json = excluded.lines_json,
                updated_at = excluded.updated_at",
            params![track_id, mode, json, now_ms()],
        )
        .map_err(db_error)?;
        Ok(())
    }

    /// Returns up to `limit` distinct personal seed tracks `(provider, external_id, title, artist)`
    /// ordered by recency, completed plays, and likes (excluding heavily skipped tracks).
    pub fn recommendation_seeds(&self, limit: usize) -> Result<Vec<SeedTrackRow>, AppError> {
        let conn = self.conn();
        let mut out: Vec<SeedTrackRow> = Vec::new();
        let mut seen_keys = std::collections::HashSet::new();
        let mut seen_artists = std::collections::HashSet::new();

        // 1) Top / recently played tracks from track_stats (prefer completed & non-skipped)
        {
            let mut stmt = conn
                .prepare(
                    "SELECT provider, external_id, title, artist
                     FROM track_stats
                     WHERE provider IS NOT NULL AND external_id IS NOT NULL
                       AND play_count > 0 AND skip_count <= completed_count
                     ORDER BY last_played_at DESC, completed_count DESC, play_count DESC
                     LIMIT 20",
                )
                .map_err(db_error)?;
            let rows = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, Option<String>>(3)?,
                    ))
                })
                .map_err(db_error)?;
            for (prov, ext, title, artist) in rows.flatten() {
                let key = normalize_semantic_key(&title, artist.as_deref());
                let akey = crate::ranking::normalize_artist(artist.as_deref());
                if !key.is_empty() && !seen_keys.insert(key) {
                    continue;
                }
                // Prefer distinct artists across seeds so the For You mix has variety.
                if !akey.is_empty() && !seen_artists.insert(akey) && out.len() + 1 < limit {
                    continue;
                }
                out.push((prov, ext, title, artist));
                if out.len() >= limit {
                    return Ok(out);
                }
            }
        }

        // 2) Liked streaming tracks (great signal even if listening stats were reset)
        {
            let mut stmt = conn
                .prepare(
                    "SELECT st.provider, st.external_id, st.title, st.artist
                     FROM stream_favorites sf
                     JOIN stream_tracks st ON st.id = sf.stream_id
                     ORDER BY sf.added_at DESC
                     LIMIT 12",
                )
                .map_err(db_error)?;
            let rows = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, Option<String>>(3)?,
                    ))
                })
                .map_err(db_error)?;
            for (prov, ext, title, artist) in rows.flatten() {
                let key = normalize_semantic_key(&title, artist.as_deref());
                if !key.is_empty() && !seen_keys.insert(key) {
                    continue;
                }
                out.push((prov, ext, title, artist));
                if out.len() >= limit {
                    return Ok(out);
                }
            }
        }

        // 3) Recently played streaming tracks fallback
        {
            let mut stmt = conn
                .prepare(
                    "SELECT st.provider, st.external_id, st.title, st.artist
                     FROM recently_played rp
                     JOIN stream_tracks st ON st.id = rp.track_id
                     ORDER BY rp.played_at DESC
                     LIMIT 12",
                )
                .map_err(db_error)?;
            let rows = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, Option<String>>(3)?,
                    ))
                })
                .map_err(db_error)?;
            for (prov, ext, title, artist) in rows.flatten() {
                let key = normalize_semantic_key(&title, artist.as_deref());
                if !key.is_empty() && !seen_keys.insert(key) {
                    continue;
                }
                out.push((prov, ext, title, artist));
                if out.len() >= limit {
                    break;
                }
            }
        }

        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listening_stats_records_completed_skips_and_aggregates_summary() {
        let db = Database::in_memory().unwrap();
        db.record_listening_event(&ListeningEventInput {
            track_id: -101,
            provider: Some("youtube-music".into()),
            external_id: Some("abc12345678".into()),
            title: "Hitchcock".into(),
            artist: Some("Yorushika".into()),
            album: Some("Makeinu".into()),
            thumbnail_url: None,
            listened_ms: 210_000,
            duration_ms: Some(215_000),
            event_type: "completed",
        })
        .unwrap();
        db.record_listening_event(&ListeningEventInput {
            track_id: -102,
            provider: Some("youtube-music".into()),
            external_id: Some("def12345678".into()),
            title: "Hitchcock (Official Video)".into(),
            artist: Some("Yorushika - Topic".into()),
            album: None,
            thumbnail_url: None,
            listened_ms: 205_000,
            duration_ms: Some(215_000),
            event_type: "completed",
        })
        .unwrap();
        db.record_listening_event(&ListeningEventInput {
            track_id: -103,
            provider: Some("youtube-music".into()),
            external_id: Some("ghi12345678".into()),
            title: "Skipped Track".into(),
            artist: Some("Other".into()),
            album: None,
            thumbnail_url: None,
            listened_ms: 6_000,
            duration_ms: Some(180_000),
            event_type: "skip",
        })
        .unwrap();

        let summary = db.listening_summary("month").unwrap();
        assert_eq!(summary.total_plays, 2);
        assert_eq!(summary.completed_plays, 2);
        assert_eq!(summary.skip_count, 1);
        assert_eq!(summary.top_tracks.len(), 1); // semantically merged!
        assert_eq!(summary.top_tracks[0].play_count, 2);
        assert_eq!(summary.top_artists[0].artist, "Yorushika");

        let (by_id, by_key) = db.load_affinities().unwrap();
        assert_eq!(by_id.get(&-103).unwrap().skip_count, 1);
        assert!(by_key.get("hitchcock::yorushika").unwrap().completed_count >= 2);
    }

    #[test]
    fn lyrics_translation_cache_round_trips() {
        let db = Database::in_memory().unwrap();
        assert!(db.get_lyrics_translation(42, "romaji").unwrap().is_none());
        let lines = vec![
            "ame to cappuccino".to_string(),
            "koko de matteru".to_string(),
        ];
        db.save_lyrics_translation(42, "romaji", &lines).unwrap();
        assert_eq!(
            db.get_lyrics_translation(42, "romaji").unwrap(),
            Some(lines)
        );
    }

    #[test]
    fn month_key_formats_known_unix_timestamps() {
        assert_eq!(month_key_from_unix_secs(0), "1970-01");
        assert_eq!(month_key_from_unix_secs(1_735_689_600), "2025-01");
    }
}
