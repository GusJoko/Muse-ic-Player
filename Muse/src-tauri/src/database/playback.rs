//! Persisted playback state (queue, position, volume, shuffle, repeat) for restart restore.

use rusqlite::{OptionalExtension, params};
use serde::Serialize;

use super::{Database, db_error, now_ms};
use crate::error::AppError;
use crate::state::RepeatMode;

/// What survives a restart. The audio thread never touches SQLite; a worker thread writes this.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackSnapshot {
    pub queue_track_ids: Vec<i64>,
    pub queue_index: Option<usize>,
    pub position_ms: u64,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat_mode: RepeatMode,
}

fn repeat_to_str(mode: RepeatMode) -> &'static str {
    match mode {
        RepeatMode::Off => "off",
        RepeatMode::All => "all",
        RepeatMode::One => "one",
    }
}

fn repeat_from_str(text: &str) -> RepeatMode {
    match text {
        "all" => RepeatMode::All,
        "one" => RepeatMode::One,
        _ => RepeatMode::Off,
    }
}

fn ids_to_text(ids: &[i64]) -> String {
    ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
}

fn ids_from_text(text: &str) -> Vec<i64> {
    text.split(',')
        .filter_map(|part| part.trim().parse().ok())
        .collect()
}

impl Database {
    /// Single-row upsert of the current playback state.
    pub fn save_playback_state(&self, snapshot: &PlaybackSnapshot) -> Result<(), AppError> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO playback_state
                 (id, queue_track_ids, queue_index, position_ms, volume, shuffle, repeat_mode, updated_at)
             VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET
                 queue_track_ids = excluded.queue_track_ids,
                 queue_index = excluded.queue_index,
                 position_ms = excluded.position_ms,
                 volume = excluded.volume,
                 shuffle = excluded.shuffle,
                 repeat_mode = excluded.repeat_mode,
                 updated_at = excluded.updated_at",
            params![
                ids_to_text(&snapshot.queue_track_ids),
                snapshot.queue_index.map(|index| index as i64),
                snapshot.position_ms as i64,
                snapshot.volume,
                snapshot.shuffle as i64,
                repeat_to_str(snapshot.repeat_mode),
                now_ms(),
            ],
        )
        .map_err(db_error)?;
        Ok(())
    }

    /// Last saved state; `None` before the first save. Unreadable rows are ignored.
    pub fn load_playback_state(&self) -> Result<Option<PlaybackSnapshot>, AppError> {
        let conn = self.conn();
        let row: Option<(String, Option<i64>, i64, f64, i64, String)> = conn
            .query_row(
                "SELECT queue_track_ids, queue_index, position_ms, volume, shuffle, repeat_mode \
                 FROM playback_state WHERE id = 1",
                [],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                    ))
                },
            )
            .optional()
            .map_err(db_error)?;
        Ok(row.map(
            |(ids, index, position, volume, shuffle, repeat)| PlaybackSnapshot {
                queue_track_ids: ids_from_text(&ids),
                queue_index: index.and_then(|value| usize::try_from(value).ok()),
                position_ms: u64::try_from(position).unwrap_or(0),
                volume: (volume as f32).clamp(0.0, 1.0),
                shuffle: shuffle != 0,
                repeat_mode: repeat_from_str(&repeat),
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot() -> PlaybackSnapshot {
        PlaybackSnapshot {
            queue_track_ids: vec![3, 1, 2],
            queue_index: Some(1),
            position_ms: 42_000,
            volume: 0.35,
            shuffle: true,
            repeat_mode: RepeatMode::All,
        }
    }

    #[test]
    fn playback_state_round_trips_in_one_row() {
        let db = Database::in_memory().unwrap();
        assert_eq!(db.load_playback_state().unwrap(), None);

        db.save_playback_state(&snapshot()).unwrap();
        let loaded = db.load_playback_state().unwrap().unwrap();
        assert_eq!(loaded, snapshot());

        let mut changed = snapshot();
        changed.queue_track_ids = vec![9];
        changed.queue_index = None;
        changed.position_ms = 0;
        changed.repeat_mode = RepeatMode::One;
        changed.shuffle = false;
        db.save_playback_state(&changed).unwrap();
        let rows: i64 = db
            .conn()
            .query_row("SELECT count(*) FROM playback_state", [], |row| row.get(0))
            .unwrap();
        assert_eq!(rows, 1, "single-row upsert");
        assert_eq!(db.load_playback_state().unwrap().unwrap(), changed);
    }

    #[test]
    fn corrupt_queue_text_degrades_to_usable_state() {
        let db = Database::in_memory().unwrap();
        db.save_playback_state(&snapshot()).unwrap();
        db.conn()
            .execute(
                "UPDATE playback_state SET queue_track_ids = '4,x, 7', repeat_mode = 'weird', \
                 volume = 5.0, position_ms = -3 WHERE id = 1",
                [],
            )
            .unwrap();
        let loaded = db.load_playback_state().unwrap().unwrap();
        assert_eq!(loaded.queue_track_ids, vec![4, 7]);
        assert_eq!(loaded.repeat_mode, RepeatMode::Off);
        assert_eq!(loaded.volume, 1.0);
        assert_eq!(loaded.position_ms, 0);
    }
}
