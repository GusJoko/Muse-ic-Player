//! Library scanning: background, cancellable folder walk + batched indexing.
//!
//! Scans run on a dedicated thread, never on the UI thread. Per-file/per-folder errors are
//! collected and the walk continues; progress and completion are emitted as Tauri events.

mod metadata;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::audio::SUPPORTED_EXTENSIONS;
use crate::database::{
    ArtworkUpsert, Database, MusicFolder, TrackUpsert, UpsertOutcome, upsert_album, upsert_artist,
    upsert_artwork, upsert_track,
};
use crate::error::{AppError, ErrorCode};

use self::metadata::{ExtractedMetadata, extract_metadata, fallback_title};

const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);
const BATCH_SIZE: usize = 100;
const MAX_REPORTED_ERRORS: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ScanPhase {
    Discovering,
    Indexing,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    pub job_id: String,
    pub phase: ScanPhase,
    pub processed: u64,
    pub total: u64,
    pub current_file: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ScanStatus {
    Completed,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanFileError {
    pub path: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanCompleted {
    pub job_id: String,
    pub status: ScanStatus,
    pub discovered: u64,
    pub added: u64,
    pub updated: u64,
    pub failed: u64,
    pub errors: Vec<ScanFileError>,
}

#[derive(Debug, Clone)]
pub enum ScanEvent {
    Progress(ScanProgress),
    Completed(ScanCompleted),
}

struct ActiveScan {
    job_id: String,
    cancel: Arc<AtomicBool>,
}

struct ScannerState {
    current: Mutex<Option<ActiveScan>>,
    next_id: AtomicU64,
}

/// Managed Tauri state: starts one cancellable scan at a time.
#[derive(Clone)]
pub struct LibraryScanner {
    state: Arc<ScannerState>,
}

impl LibraryScanner {
    pub fn new() -> Self {
        Self {
            state: Arc::new(ScannerState {
                current: Mutex::new(None),
                next_id: AtomicU64::new(0),
            }),
        }
    }

    pub fn start(&self, app: AppHandle, db: Arc<Database>) -> Result<String, AppError> {
        let cancel = Arc::new(AtomicBool::new(false));
        let job_id = {
            let mut current = lock(&self.state.current);
            if current.is_some() {
                return Err(AppError::new(
                    ErrorCode::ScanAlreadyRunning,
                    "A library scan is already running",
                ));
            }
            let id = self.state.next_id.fetch_add(1, Ordering::Relaxed) + 1;
            let job_id = format!("scan-{id}");
            *current = Some(ActiveScan {
                job_id: job_id.clone(),
                cancel: Arc::clone(&cancel),
            });
            job_id
        };

        let scanner = self.clone();
        let worker_job = job_id.clone();
        let spawned = thread::Builder::new()
            .name("spot-scan".into())
            .spawn(move || {
                run_scan(&app, &db, &worker_job, &cancel);
                scanner.finish(&worker_job);
            });
        if let Err(error) = spawned {
            self.finish(&job_id);
            return Err(AppError::new(ErrorCode::ScanUnavailable, error.to_string()));
        }
        Ok(job_id)
    }

    pub fn cancel(&self, job_id: &str) -> Result<(), AppError> {
        let current = lock(&self.state.current);
        match current.as_ref() {
            Some(active) if active.job_id == job_id => {
                active.cancel.store(true, Ordering::Relaxed);
                Ok(())
            }
            _ => Err(AppError::new(
                ErrorCode::ScanNotFound,
                "No matching scan is running",
            )),
        }
    }

    fn finish(&self, job_id: &str) {
        let mut current = lock(&self.state.current);
        if current
            .as_ref()
            .is_some_and(|active| active.job_id == job_id)
        {
            *current = None;
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn run_scan(app: &AppHandle, db: &Database, job_id: &str, cancel: &AtomicBool) {
    let emit = |event: ScanEvent| {
        let result = match &event {
            ScanEvent::Progress(progress) => app.emit("library-scan-progress", progress),
            ScanEvent::Completed(completed) => app.emit("library-scan-completed", completed),
        };
        if let Err(error) = result {
            eprintln!("failed to emit library scan event: {error}");
        }
    };

    match db.list_folders() {
        Ok(folders) => {
            scan_folders(db, &folders, job_id, cancel, &emit);
        }
        Err(error) => {
            emit(ScanEvent::Completed(ScanCompleted {
                job_id: job_id.to_string(),
                status: ScanStatus::Failed,
                discovered: 0,
                added: 0,
                updated: 0,
                failed: 0,
                errors: vec![ScanFileError {
                    path: String::new(),
                    message: error.message,
                }],
            }));
        }
    }
}

struct Throttle {
    last: Option<Instant>,
}

impl Throttle {
    fn new() -> Self {
        Self { last: None }
    }

    fn due(&mut self) -> bool {
        if self
            .last
            .is_none_or(|last| last.elapsed() >= PROGRESS_INTERVAL)
        {
            self.last = Some(Instant::now());
            true
        } else {
            false
        }
    }
}

#[derive(Default)]
struct IndexSummary {
    processed: u64,
    added: u64,
    updated: u64,
    failed: u64,
    cancelled: bool,
    db_failed: bool,
}

fn push_error(errors: &mut Vec<ScanFileError>, path: impl Into<String>, message: String) {
    if errors.len() < MAX_REPORTED_ERRORS {
        errors.push(ScanFileError {
            path: path.into(),
            message,
        });
    }
}

struct FolderWalk {
    folder_id: i64,
    /// Audio paths discovered under this folder, exactly as stored in `tracks.path`.
    paths: Vec<String>,
    /// False when the folder root or any directory/entry could not be read.
    clean: bool,
}

fn scan_folders(
    db: &Database,
    folders: &[MusicFolder],
    job_id: &str,
    cancel: &AtomicBool,
    emit: &dyn Fn(ScanEvent),
) -> ScanCompleted {
    let mut errors = Vec::new();
    let mut files: Vec<(i64, PathBuf)> = Vec::new();
    let mut walks: Vec<FolderWalk> = Vec::new();
    let mut throttle = Throttle::new();
    let mut cancelled = false;

    for folder in folders {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        let root = Path::new(&folder.path);
        if !root.is_dir() {
            push_error(
                &mut errors,
                &folder.path,
                "Folder does not exist or is not accessible".into(),
            );
            walks.push(FolderWalk {
                folder_id: folder.id,
                paths: Vec::new(),
                clean: false,
            });
            continue;
        }
        let mut walk = FolderWalk {
            folder_id: folder.id,
            paths: Vec::new(),
            clean: true,
        };
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            if cancel.load(Ordering::Relaxed) {
                cancelled = true;
                break;
            }
            let entries = match std::fs::read_dir(&dir) {
                Ok(entries) => entries,
                Err(error) => {
                    walk.clean = false;
                    push_error(
                        &mut errors,
                        dir.to_string_lossy(),
                        format!("Cannot read folder: {error}"),
                    );
                    continue;
                }
            };
            for entry in entries {
                if cancel.load(Ordering::Relaxed) {
                    cancelled = true;
                    break;
                }
                let entry = match entry {
                    Ok(entry) => entry,
                    Err(error) => {
                        walk.clean = false;
                        push_error(
                            &mut errors,
                            dir.to_string_lossy(),
                            format!("Cannot read entry: {error}"),
                        );
                        continue;
                    }
                };
                let file_type = match entry.file_type() {
                    Ok(file_type) => file_type,
                    Err(error) => {
                        walk.clean = false;
                        push_error(
                            &mut errors,
                            entry.path().to_string_lossy(),
                            format!("Cannot inspect entry: {error}"),
                        );
                        continue;
                    }
                };
                if file_type.is_symlink() {
                    continue; // avoids cycles and escaping the registered folder
                }
                if file_type.is_dir() {
                    stack.push(entry.path());
                } else if file_type.is_file() {
                    let path = entry.path();
                    if is_audio_path(&path) {
                        walk.paths.push(path.to_string_lossy().into_owned());
                        files.push((folder.id, path));
                        if throttle.due() {
                            emit(ScanEvent::Progress(ScanProgress {
                                job_id: job_id.to_string(),
                                phase: ScanPhase::Discovering,
                                processed: files.len() as u64,
                                total: 0,
                                current_file: None,
                            }));
                        }
                    }
                }
            }
            if cancelled {
                break;
            }
        }
        walks.push(walk);
    }

    let discovered = files.len() as u64;
    if cancelled {
        record_folder_statuses(db, &walks, "cancelled");
        return finish(
            job_id,
            ScanStatus::Cancelled,
            discovered,
            &errors,
            IndexSummary::default(),
            emit,
        );
    }

    emit(ScanEvent::Progress(ScanProgress {
        job_id: job_id.to_string(),
        phase: ScanPhase::Discovering,
        processed: discovered,
        total: discovered,
        current_file: None,
    }));

    let mut summary = index_files(db, &files, job_id, cancel, &mut errors, emit);
    let status = if summary.cancelled {
        ScanStatus::Cancelled
    } else if summary.db_failed {
        ScanStatus::Failed
    } else {
        ScanStatus::Completed
    };
    match status {
        ScanStatus::Cancelled => record_folder_statuses(db, &walks, "cancelled"),
        ScanStatus::Failed => record_folder_statuses(db, &walks, "failed"),
        ScanStatus::Completed => {
            // Sweep only folders whose walk finished cleanly: a canceled scan, an unreadable
            // directory, or an unplugged drive must never mass-hide existing tracks.
            for walk in &walks {
                if walk.clean {
                    match db.mark_missing_unavailable(walk.folder_id, &walk.paths) {
                        Ok(changed) => summary.updated += changed,
                        Err(error) => {
                            eprintln!(
                                "library sweep failed for folder {}: {}",
                                walk.folder_id, error.message
                            );
                            walk_clean_status(db, walk.folder_id, "partial");
                            continue;
                        }
                    }
                }
                let folder_status = if walk.clean { "completed" } else { "partial" };
                if let Err(error) = db.set_folder_scan_status(walk.folder_id, folder_status) {
                    eprintln!("library folder status failed: {}", error.message);
                }
            }
        }
    }
    finish(job_id, status, discovered, &errors, summary, emit)
}

fn record_folder_statuses(db: &Database, walks: &[FolderWalk], status: &str) {
    for walk in walks {
        if let Err(error) = db.set_folder_scan_status(walk.folder_id, status) {
            eprintln!("library folder status failed: {}", error.message);
        }
    }
}

fn walk_clean_status(db: &Database, folder_id: i64, status: &str) {
    if let Err(error) = db.set_folder_scan_status(folder_id, status) {
        eprintln!("library folder status failed: {}", error.message);
    }
}

fn finish(
    job_id: &str,
    status: ScanStatus,
    discovered: u64,
    errors: &[ScanFileError],
    summary: IndexSummary,
    emit: &dyn Fn(ScanEvent),
) -> ScanCompleted {
    let completed = ScanCompleted {
        job_id: job_id.to_string(),
        status,
        discovered,
        added: summary.added,
        updated: summary.updated,
        failed: summary.failed,
        errors: errors.to_vec(),
    };
    emit(ScanEvent::Completed(completed.clone()));
    completed
}

fn index_files(
    db: &Database,
    files: &[(i64, PathBuf)],
    job_id: &str,
    cancel: &AtomicBool,
    errors: &mut Vec<ScanFileError>,
    emit: &dyn Fn(ScanEvent),
) -> IndexSummary {
    let total = files.len() as u64;
    let mut summary = IndexSummary::default();
    let mut throttle = Throttle::new();

    for chunk in files.chunks(BATCH_SIZE) {
        if cancel.load(Ordering::Relaxed) {
            summary.cancelled = true;
            break;
        }
        let conn = db.conn();
        let tx = match conn.unchecked_transaction() {
            Ok(tx) => tx,
            Err(error) => {
                eprintln!("library scan could not start a transaction: {error}");
                summary.db_failed = true;
                break;
            }
        };

        // Batch-local counts: a rolled-back batch must not be reported as indexed.
        let mut added = 0u64;
        let mut updated = 0u64;
        let mut cancelled = false;
        for (folder_id, path) in chunk {
            if cancel.load(Ordering::Relaxed) {
                cancelled = true;
                break;
            }
            summary.processed += 1;
            match index_file(&tx, *folder_id, path) {
                Ok((outcome, warning)) => {
                    match outcome {
                        UpsertOutcome::Inserted => added += 1,
                        UpsertOutcome::Updated => updated += 1,
                    }
                    if let Some(message) = warning {
                        push_error(errors, path.to_string_lossy(), message);
                    }
                }
                Err(message) => {
                    push_error(errors, path.to_string_lossy(), message.clone());
                    eprintln!("library scan skipped {}: {message}", path.display());
                }
            }
            if summary.processed == 1 || summary.processed == total || throttle.due() {
                emit(ScanEvent::Progress(ScanProgress {
                    job_id: job_id.to_string(),
                    phase: ScanPhase::Indexing,
                    processed: summary.processed,
                    total,
                    current_file: Some(path.to_string_lossy().into_owned()),
                }));
            }
        }

        // Commit even a cancelled partial batch so finished files are not lost.
        if let Err(error) = tx.commit() {
            eprintln!("library scan could not commit batch: {error}");
            summary.db_failed = true;
            break;
        }
        summary.added += added;
        summary.updated += updated;
        if cancelled {
            summary.cancelled = true;
            break;
        }
    }

    // Files that were actually attempted but neither inserted nor updated count as failed
    // (file errors or rolled-back batch). Unattempted files in a cancelled scan are not failures.
    summary.failed = summary
        .processed
        .saturating_sub(summary.added + summary.updated);

    emit(ScanEvent::Progress(ScanProgress {
        job_id: job_id.to_string(),
        phase: ScanPhase::Indexing,
        processed: summary.processed,
        total,
        current_file: None,
    }));
    summary
}

/// Indexes one file: extracts tags/artwork, caches artwork, upserts the row.
/// Returns `(outcome, warning)`: a malformed file still gets indexed with fallback metadata.
fn index_file(
    conn: &rusqlite::Connection,
    folder_id: i64,
    path: &Path,
) -> Result<(UpsertOutcome, Option<String>), String> {
    let meta = std::fs::metadata(path).map_err(|error| format!("Cannot read file: {error}"))?;
    if !meta.is_file() {
        return Err("Not a regular file".into());
    }
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "File name is not valid UTF-8".to_string())?
        .to_string();
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let modified_at = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64);

    let (extracted, warning) = match extract_metadata(path) {
        Ok(metadata) => (metadata, None),
        Err(message) => (ExtractedMetadata::default(), Some(message)),
    };
    let title = extracted
        .title
        .clone()
        .unwrap_or_else(|| fallback_title(&file_name));

    let artwork_id = match &extracted.artwork {
        Some(artwork) => Some(
            upsert_artwork(
                conn,
                &ArtworkUpsert {
                    hash: &artwork.hash,
                    mime: &artwork.mime,
                    bytes: &artwork.bytes,
                },
            )
            .map_err(|error| error.message)?,
        ),
        None => None,
    };

    let input = TrackUpsert {
        folder_id,
        path: &path.to_string_lossy(),
        file_name: &file_name,
        extension: &extension,
        file_size: meta.len() as i64,
        modified_at,
        title: &title,
        artist: extracted.artist.as_deref(),
        album: extracted.album.as_deref(),
        album_artist: extracted.album_artist.as_deref(),
        genre: extracted.genre.as_deref(),
        track_number: extracted.track_number,
        disc_number: extracted.disc_number,
        year: extracted.year,
        duration_ms: (extracted.duration_ms > 0).then_some(extracted.duration_ms),
        bitrate_kbps: extracted.bitrate_kbps,
        sample_rate: extracted.sample_rate,
        channels: extracted.channels,
        artwork_id,
        artist_id: None,
        album_id: None,
    };
    // Normalize tags inside the same batch transaction. Album identity is title + album artist
    // (`COALESCE(album_artist, artist)`), so compilations stay one album.
    let artist_id = match extracted.artist.as_deref() {
        Some(name) => upsert_artist(conn, name).map_err(|error| error.message)?,
        None => None,
    };
    let album_artist_id = match extracted.album_artist.as_deref() {
        Some(name) => upsert_artist(conn, name)
            .map_err(|error| error.message)?
            .or(artist_id),
        None => artist_id,
    };
    let album_id = match extracted.album.as_deref() {
        Some(title) => upsert_album(conn, title, album_artist_id, artwork_id, extracted.year)
            .map_err(|error| error.message)?,
        None => None,
    };
    let input = TrackUpsert {
        artist_id,
        album_id,
        ..input
    };
    let outcome = upsert_track(conn, &input).map_err(|error| error.message)?;
    Ok((outcome, warning))
}

fn is_audio_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| SUPPORTED_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempTree(PathBuf);

    impl TempTree {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "spot-scan-{name}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn write(&self, rel: &str) -> PathBuf {
            let path = self.0.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, b"not real audio bytes, scan only stats files").unwrap();
            path
        }

        fn copy_fixture(&self, rel: &str, fixture_name: &str) -> PathBuf {
            let path = self.0.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::copy(fixture(fixture_name), &path).unwrap();
            path
        }
    }

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join(name)
    }

    impl Drop for TempTree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn run(
        db: &Database,
        folders: &[MusicFolder],
        cancel: &AtomicBool,
    ) -> (ScanCompleted, Vec<ScanEvent>) {
        let events = Mutex::new(Vec::new());
        let completed = scan_folders(db, folders, "test-job", cancel, &|event| {
            lock(&events).push(event);
        });
        (completed, events.into_inner().unwrap())
    }

    #[test]
    fn scan_indexes_nested_audio_and_rescan_updates_without_duplicates() {
        let tree = TempTree::new("nested");
        tree.write("a.mp3");
        tree.write("sub/b.FLAC");
        tree.write("sub/notes.txt");
        tree.write("cover.jpg");
        let db = Database::in_memory().unwrap();
        let folder = db.add_folder(tree.0.to_str().unwrap()).unwrap();
        let cancel = AtomicBool::new(false);

        let (first, _) = run(&db, std::slice::from_ref(&folder), &cancel);
        assert_eq!(first.status, ScanStatus::Completed);
        assert_eq!(
            (first.discovered, first.added, first.updated, first.failed),
            (2, 2, 0, 0)
        );
        // Fake bytes: metadata extraction warns but the files are still indexed with fallback titles.
        assert_eq!(first.errors.len(), 2, "errors: {:?}", first.errors);
        assert!(
            first
                .errors
                .iter()
                .all(|error| error.message.contains("Cannot read metadata"))
        );
        let page = db.list_tracks(None, 50, 0).unwrap();
        assert_eq!(page.total, 2);
        let mut titles: Vec<_> = page
            .tracks
            .iter()
            .map(|track| track.title.as_str())
            .collect();
        titles.sort_unstable();
        assert_eq!(titles, ["a", "b"]);

        let (second, events) = run(&db, std::slice::from_ref(&folder), &cancel);
        assert_eq!(second.status, ScanStatus::Completed);
        assert_eq!((second.added, second.updated, second.failed), (0, 2, 0));
        assert_eq!(db.list_tracks(None, 50, 0).unwrap().total, 2);
        assert!(
            events
                .iter()
                .any(|event| matches!(event, ScanEvent::Completed(_)))
        );
    }

    #[test]
    fn missing_folder_is_reported_but_scan_continues_to_other_folders() {
        let tree = TempTree::new("mixed");
        tree.write("song.wav");
        let db = Database::in_memory().unwrap();
        let missing = db
            .add_folder("C:\\definitely-not-a-real-folder-spot")
            .unwrap();
        let good = db.add_folder(tree.0.to_str().unwrap()).unwrap();
        let cancel = AtomicBool::new(false);

        let (completed, _) = run(&db, &[missing, good], &cancel);
        assert_eq!(completed.status, ScanStatus::Completed);
        assert_eq!(completed.added, 1);
        // One folder error plus the fake WAV's metadata warning.
        assert_eq!(completed.errors.len(), 2, "errors: {:?}", completed.errors);
        assert!(completed.errors[0].message.contains("does not exist"));
        assert_eq!(db.list_tracks(None, 50, 0).unwrap().total, 1);
    }

    #[test]
    fn scan_extracts_metadata_artwork_and_rescans_without_duplicates() {
        let tree = TempTree::new("fixtures");
        for name in [
            "sample.mp3",
            "sample.flac",
            "sample.m4a",
            "sample.wav",
            "sample.ogg",
        ] {
            tree.copy_fixture(name, name);
        }
        tree.copy_fixture("copy-of-sample.mp3", "sample.mp3");
        tree.copy_fixture("malformed.mp3", "malformed.mp3");
        let db = Database::in_memory().unwrap();
        let folder = db.add_folder(tree.0.to_str().unwrap()).unwrap();
        let cancel = AtomicBool::new(false);

        let (first, _) = run(&db, std::slice::from_ref(&folder), &cancel);
        assert_eq!(first.status, ScanStatus::Completed);
        assert_eq!(
            (first.discovered, first.added, first.updated, first.failed),
            (7, 7, 0, 0)
        );
        assert_eq!(first.errors.len(), 1, "errors: {:?}", first.errors);
        assert!(first.errors[0].path.ends_with("malformed.mp3"));
        assert!(first.errors[0].message.contains("Cannot read metadata"));

        let page = db.list_tracks(None, 50, 0).unwrap();
        assert_eq!(page.total, 7);
        let by_name = |name: &str| {
            page.tracks
                .iter()
                .find(|track| track.file_name == name)
                .unwrap_or_else(|| panic!("missing track {name}"))
        };

        let mp3 = by_name("sample.mp3");
        assert_eq!(mp3.title, "Sample Tone");
        assert_eq!(mp3.artist.as_deref(), Some("SPOT Tester"));
        assert_eq!(mp3.album.as_deref(), Some("Fixture Album"));
        assert_eq!(mp3.album_artist.as_deref(), Some("Fixture Artist"));
        assert_eq!(mp3.genre.as_deref(), Some("Electronic"));
        assert_eq!(mp3.track_number, Some(3));
        assert_eq!(mp3.year, Some(2021));
        assert!(mp3.duration_ms.is_some_and(|ms| (380..=480).contains(&ms)));
        assert!(mp3.bitrate_kbps.is_some_and(|rate| rate > 0));
        assert_eq!(mp3.sample_rate, Some(44_100));
        assert_eq!(mp3.channels, Some(1));
        let art_id = mp3.artwork_id.expect("mp3 artwork id");
        assert_eq!(
            by_name("copy-of-sample.mp3").artwork_id,
            Some(art_id),
            "same cover bytes must reuse one artwork row"
        );

        let art = db
            .artwork_for_track(mp3.id)
            .unwrap()
            .expect("stored artwork");
        assert_eq!(art.mime, "image/jpeg");
        assert_eq!(&art.bytes[..2], &[0xFF, 0xD8]);

        // Scanner writes normalized ids beside the display text (M5).
        let mp3_artist_id = mp3.artist_id.expect("artist id");
        let mp3_album_id = mp3.album_id.expect("album id");
        let album = db.get_album(mp3_album_id).unwrap().expect("album row");
        assert_eq!(album.album.title, "Fixture Album");
        assert_eq!(album.album.artist.as_deref(), Some("Fixture Artist"));
        assert_eq!(album.album.artwork_id, Some(art_id));
        // sample.wav has no album-artist tag, so it keys on its track artist: a second album.
        assert_eq!(album.tracks.len(), 5);
        assert!(
            album
                .tracks
                .iter()
                .all(|t| t.artist_id == Some(mp3_artist_id))
        );
        let albums = db.list_albums().unwrap();
        assert_eq!(albums.len(), 2);
        let wav_album = albums
            .iter()
            .find(|a| a.artist.as_deref() == Some("SPOT Tester"))
            .expect("wav album keyed by track artist");
        assert_eq!(wav_album.track_count, 1);

        let bad = by_name("malformed.mp3");
        assert_eq!(bad.title, "malformed");
        assert_eq!(bad.artist, None);
        assert_eq!(bad.duration_ms, None);
        assert_eq!(bad.artwork_id, None);

        // Search hits tag metadata, not just file names.
        assert_eq!(db.list_tracks(Some("spot tester"), 50, 0).unwrap().total, 6);
        assert_eq!(
            db.list_tracks(Some("fixture album"), 50, 0).unwrap().total,
            6
        );

        let artwork_rows = || -> i64 {
            let conn = db.conn();
            conn.query_row("SELECT count(*) FROM artwork", [], |row| row.get(0))
                .unwrap()
        };
        let before = artwork_rows();
        assert!(before >= 1, "covers should be cached");

        let (second, _) = run(&db, &[folder], &cancel);
        assert_eq!(second.status, ScanStatus::Completed);
        assert_eq!((second.added, second.updated, second.failed), (0, 7, 0));
        assert_eq!(second.errors.len(), 1);
        assert_eq!(db.list_tracks(None, 50, 0).unwrap().total, 7);
        assert_eq!(
            artwork_rows(),
            before,
            "rescan must reuse cached artwork rows"
        );
    }

    #[test]
    fn rescan_marks_missing_files_unavailable_and_restores_them() {
        let tree = TempTree::new("missing");
        let gone = tree.write("gone.mp3");
        tree.write("kept.mp3");
        let db = Database::in_memory().unwrap();
        let folder = db.add_folder(tree.0.to_str().unwrap()).unwrap();
        let cancel = AtomicBool::new(false);

        let (first, _) = run(&db, std::slice::from_ref(&folder), &cancel);
        assert_eq!(first.status, ScanStatus::Completed);
        assert_eq!(db.list_tracks(None, 50, 0).unwrap().total, 2);
        let scanned = db.list_folders().unwrap();
        assert_eq!(scanned[0].scan_status, "completed");
        assert!(scanned[0].last_scanned_at.is_some());

        std::fs::remove_file(&gone).unwrap();
        let (second, _) = run(&db, std::slice::from_ref(&folder), &cancel);
        assert_eq!(second.status, ScanStatus::Completed);
        // One refreshed row + one newly unavailable row.
        assert_eq!((second.added, second.updated, second.failed), (0, 2, 0));
        let page = db.list_tracks(None, 50, 0).unwrap();
        assert_eq!(page.total, 2, "missing rows are kept");
        let gone_row = page
            .tracks
            .iter()
            .find(|t| t.file_name == "gone.mp3")
            .unwrap();
        assert!(!gone_row.available);
        assert!(
            page.tracks
                .iter()
                .find(|t| t.file_name == "kept.mp3")
                .unwrap()
                .available
        );

        std::fs::write(&gone, b"not real audio bytes, scan only stats files").unwrap();
        let (third, _) = run(&db, &[folder], &cancel);
        assert_eq!(third.status, ScanStatus::Completed);
        let page = db.list_tracks(None, 50, 0).unwrap();
        assert!(page.tracks.iter().all(|t| t.available));
    }

    #[test]
    fn cancelled_or_unreachable_folder_scans_never_hide_tracks() {
        let tree = TempTree::new("cancel");
        tree.write("a.mp3");
        let db = Database::in_memory().unwrap();
        let folder = db.add_folder(tree.0.to_str().unwrap()).unwrap();
        let cancel = AtomicBool::new(false);
        let (first, _) = run(&db, std::slice::from_ref(&folder), &cancel);
        assert_eq!(first.added, 1);

        let cancelled = AtomicBool::new(true);
        let (second, _) = run(&db, std::slice::from_ref(&folder), &cancelled);
        assert_eq!(second.status, ScanStatus::Cancelled);
        assert!(db.list_tracks(None, 50, 0).unwrap().tracks[0].available);

        // An unplugged drive: the root is gone, so nothing may be marked unavailable.
        let mut unreachable = folder.clone();
        unreachable.path = tree
            .0
            .join("unplugged-drive")
            .to_string_lossy()
            .into_owned();
        let (third, _) = run(&db, &[unreachable], &cancel);
        assert_eq!(third.status, ScanStatus::Completed);
        assert!(db.list_tracks(None, 50, 0).unwrap().tracks[0].available);
    }

    #[test]
    fn file_level_errors_do_not_abort_indexing() {
        let tree = TempTree::new("file-errors");
        let good = tree.write("good.mp3");
        let db = Database::in_memory().unwrap();
        let folder = db.add_folder(tree.0.to_str().unwrap()).unwrap();
        let missing = tree.0.join("vanished.wav");
        let files = vec![(folder.id, missing), (folder.id, good)];
        let cancel = AtomicBool::new(false);
        let mut errors = Vec::new();

        let summary = index_files(&db, &files, "job", &cancel, &mut errors, &|_| {});
        assert_eq!(
            (summary.processed, summary.added, summary.failed),
            (2, 1, 1)
        );
        assert!(
            errors
                .iter()
                .any(|error| error.path.ends_with("vanished.wav"))
        );
        assert!(errors.iter().any(|error| error.path.ends_with("good.mp3")
            && error.message.contains("Cannot read metadata")));
        assert!(!summary.db_failed);
        assert_eq!(db.list_tracks(None, 50, 0).unwrap().total, 1);
    }

    #[test]
    fn pre_cancelled_scan_finishes_as_cancelled_without_indexing() {
        let tree = TempTree::new("cancelled");
        tree.write("a.mp3");
        let db = Database::in_memory().unwrap();
        let folder = db.add_folder(tree.0.to_str().unwrap()).unwrap();
        let cancel = AtomicBool::new(true);

        let (completed, _) = run(&db, &[folder], &cancel);
        assert_eq!(completed.status, ScanStatus::Cancelled);
        assert_eq!(completed.added, 0);
        assert_eq!(db.list_tracks(None, 50, 0).unwrap().total, 0);
    }

    #[test]
    fn cancel_request_during_indexing_stops_before_end() {
        let tree = TempTree::new("mid-cancel");
        for i in 0..250 {
            tree.write(&format!("track-{i:03}.mp3"));
        }
        let db = Database::in_memory().unwrap();
        let folder = db.add_folder(tree.0.to_str().unwrap()).unwrap();
        let cancel = AtomicBool::new(false);
        let events = Mutex::new(Vec::new());

        let completed = scan_folders(&db, &[folder], "job", &cancel, &|event| {
            if let ScanEvent::Progress(progress) = &event
                && progress.phase == ScanPhase::Indexing
                && progress.processed >= 1
            {
                cancel.store(true, Ordering::Relaxed);
            }
            lock(&events).push(event);
        });

        assert_eq!(completed.status, ScanStatus::Cancelled);
        assert!(
            completed.added >= 1 && completed.added < 250,
            "added was {}",
            completed.added
        );
        assert_eq!(completed.failed, 0);
        assert_eq!(db.list_tracks(None, 500, 0).unwrap().total, completed.added);
    }
}
