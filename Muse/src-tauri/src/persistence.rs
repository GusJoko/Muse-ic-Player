//! Playback persistence worker: debounces snapshots from the audio thread into SQLite.
//!
//! The audio thread never touches the database; it only `try_send`s snapshots and drops
//! them if the bounded channel is full, so playback can never block on disk I/O.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::thread;
use std::time::{Duration, Instant};

use crate::database::{Database, PlaybackSnapshot};
use crate::error::{AppError, ErrorCode};

const DEBOUNCE: Duration = Duration::from_millis(1_000);
/// Bounded so a slow disk drops snapshots instead of stalling the audio thread.
const CHANNEL_CAPACITY: usize = 64;

/// One snapshot to persist. `immediate` skips the debounce (pause, stop, idle).
#[derive(Debug, Clone, PartialEq)]
pub struct PersistRequest {
    pub snapshot: PlaybackSnapshot,
    pub immediate: bool,
}

pub type PersistSender = SyncSender<PersistRequest>;

/// Starts the worker thread; the returned sender is owned by the audio thread.
pub fn spawn(db: Arc<Database>) -> Result<PersistSender, AppError> {
    spawn_with_debounce(db, DEBOUNCE)
}

fn spawn_with_debounce(db: Arc<Database>, debounce: Duration) -> Result<PersistSender, AppError> {
    let (tx, rx) = mpsc::sync_channel(CHANNEL_CAPACITY);
    thread::Builder::new()
        .name("spot-persist".into())
        .spawn(move || worker(rx, &db, debounce))
        .map_err(|error| AppError::new(ErrorCode::DatabaseError, error.to_string()))?;
    Ok(tx)
}

fn worker(rx: Receiver<PersistRequest>, db: &Database, debounce: Duration) {
    let mut pending: Option<PlaybackSnapshot> = None;
    let mut last_written: Option<PlaybackSnapshot> = None;
    let mut deadline: Option<Instant> = None;

    loop {
        let timeout = deadline
            .map(|at| at.saturating_duration_since(Instant::now()))
            .unwrap_or(debounce);
        match rx.recv_timeout(timeout) {
            Ok(request) => {
                pending = Some(request.snapshot);
                let at = if request.immediate {
                    Instant::now()
                } else {
                    *deadline.get_or_insert_with(|| Instant::now() + debounce)
                };
                deadline = Some(at);
            }
            Err(RecvTimeoutError::Timeout) => {
                flush(db, &mut pending, &mut last_written);
                deadline = None;
            }
            Err(RecvTimeoutError::Disconnected) => {
                flush(db, &mut pending, &mut last_written);
                return;
            }
        }
        if deadline.is_some_and(|at| at <= Instant::now()) {
            flush(db, &mut pending, &mut last_written);
            deadline = None;
        }
    }
}

/// Writes the pending snapshot once; unchanged snapshots are skipped.
fn flush(
    db: &Database,
    pending: &mut Option<PlaybackSnapshot>,
    last_written: &mut Option<PlaybackSnapshot>,
) {
    let Some(snapshot) = pending.take() else {
        return;
    };
    if last_written.as_ref() == Some(&snapshot) {
        return;
    }
    match db.save_playback_state(&snapshot) {
        Ok(()) => *last_written = Some(snapshot),
        Err(error) => eprintln!("could not persist playback state: {}", error.message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::RepeatMode;

    fn snapshot(position_ms: u64) -> PlaybackSnapshot {
        PlaybackSnapshot {
            queue_track_ids: vec![1, 2],
            queue_index: Some(0),
            position_ms,
            volume: 0.8,
            shuffle: false,
            repeat_mode: RepeatMode::Off,
        }
    }

    fn wait_for(db: &Database, expected: u64) -> Option<PlaybackSnapshot> {
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if let Ok(Some(loaded)) = db.load_playback_state()
                && loaded.position_ms == expected
            {
                return Some(loaded);
            }
            thread::sleep(Duration::from_millis(10));
        }
        db.load_playback_state().ok().flatten()
    }

    #[test]
    fn debounces_rapid_snapshots_and_writes_immediate_ones() {
        let db = Arc::new(Database::in_memory().unwrap());
        let tx = spawn_with_debounce(Arc::clone(&db), Duration::from_millis(60)).unwrap();

        for position in [1_000, 2_000, 3_000] {
            tx.send(PersistRequest {
                snapshot: snapshot(position),
                immediate: false,
            })
            .unwrap();
        }
        assert_eq!(wait_for(&db, 3_000).map(|s| s.position_ms), Some(3_000));

        tx.send(PersistRequest {
            snapshot: snapshot(9_000),
            immediate: true,
        })
        .unwrap();
        assert_eq!(wait_for(&db, 9_000).map(|s| s.position_ms), Some(9_000));

        // Unchanged snapshots are skipped, and the last pending write lands on disconnect.
        tx.send(PersistRequest {
            snapshot: snapshot(9_000),
            immediate: false,
        })
        .unwrap();
        drop(tx);
        thread::sleep(Duration::from_millis(100));
        assert_eq!(
            db.load_playback_state().unwrap().unwrap().position_ms,
            9_000
        );
    }
}
