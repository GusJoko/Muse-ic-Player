//! Tauri commands: validate input, delegate to audio/library services, return serializable DTOs.

use std::path::Path;
use std::sync::Arc;
#[cfg(not(windows))]
use std::sync::atomic::{AtomicU64, Ordering};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
#[cfg(not(windows))]
use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow};

use crate::audio::{AudioCommand, AudioEngine, validate_volume};
use crate::database::{
    AlbumDetail, AlbumSummary, ArtistDetail, ArtistSummary, Database, LibraryTracksPage,
    MusicFolder, Playlist, PlaylistDetail, SearchResults, StoredArtwork, Track, TrackSort,
};
use crate::error::{AppError, ErrorCode};
use crate::library::LibraryScanner;
use crate::providers::model::{ProviderConfigView, ProviderInfo, ProviderTrack};
use crate::providers::{self, secrets};
use crate::state::{PlaybackState, QueueItem, RepeatMode};

/// Rebuilds the persisted queue against currently playable track ids and remaps the saved index.
/// Tracks that vanished (or became unavailable) are dropped; the index falls back to the last
/// surviving track before the saved one, else the first.
pub fn remap_restored_queue(
    ids: &[i64],
    saved_index: Option<usize>,
    playable: &std::collections::HashSet<i64>,
) -> (Vec<i64>, Option<usize>) {
    let saved = saved_index.unwrap_or(0);
    let mut kept = Vec::new();
    let mut index = None;
    for (position, id) in ids.iter().enumerate() {
        if playable.contains(id) {
            if position <= saved {
                index = Some(kept.len());
            }
            kept.push(*id);
        }
    }
    if kept.is_empty() {
        return (Vec::new(), None);
    }
    (kept, Some(index.unwrap_or(0)))
}

/// Startup restore: rebuilds the saved queue/position/volume/shuffle/repeat and asks the engine
/// to load the track paused at the saved position. Never auto-plays; nothing saved → no-op.
pub fn restore_playback(db: &Database, engine: &AudioEngine) {
    let snapshot = match db.load_playback_state() {
        Ok(Some(snapshot)) => snapshot,
        Ok(None) => return,
        Err(error) => {
            eprintln!("could not load playback state: {}", error.message);
            return;
        }
    };
    let restore_settings = || {
        let _ = engine.send(AudioCommand::SetVolume(snapshot.volume));
        let _ = engine.send(AudioCommand::SetShuffle(snapshot.shuffle));
        let _ = engine.send(AudioCommand::SetRepeat(snapshot.repeat_mode));
    };
    restore_settings();
    if snapshot.queue_track_ids.is_empty() {
        return;
    }
    let tracks = match db.tracks_by_ids(&snapshot.queue_track_ids) {
        Ok(tracks) => tracks,
        Err(error) => {
            eprintln!("could not resolve saved queue: {}", error.message);
            return;
        }
    };
    let playable: std::collections::HashSet<i64> = tracks
        .iter()
        .filter(|track| track.available)
        .map(|track| track.id)
        .collect();
    let (ids, index) =
        remap_restored_queue(&snapshot.queue_track_ids, snapshot.queue_index, &playable);
    let Some(index) = index else {
        return;
    };
    let mut by_id: std::collections::HashMap<i64, Track> =
        tracks.into_iter().map(|track| (track.id, track)).collect();
    let items: Vec<QueueItem> = ids
        .iter()
        .filter_map(|id| by_id.remove(id))
        .map(queue_item)
        .collect();
    if items.is_empty() {
        return;
    }
    let index = index.min(items.len() - 1);
    let _ = engine.send(AudioCommand::RestoreQueue {
        items,
        index,
        position_ms: snapshot.position_ms,
        volume: snapshot.volume,
        shuffle: snapshot.shuffle,
        repeat_mode: snapshot.repeat_mode,
    });
}

#[tauri::command]
pub fn get_playback_state(engine: State<'_, AudioEngine>) -> PlaybackState {
    engine.state()
}

/// Builds a backend-only queue entry from a local database row.
fn queue_item(track: Track) -> QueueItem {
    QueueItem {
        id: track.id,
        title: track.title,
        artist: track.artist,
        duration_ms: track.duration_ms,
        stream_url: None,
        provider_ref: None,
        album: track.album,
        path: track.path,
        thumbnail_url: None,
        recommended: false,
    }
}

/// Builds a lazily resolved `QueueItem` for a saved streaming track: `stream_url`
/// stays `None` until the audio engine actually plays this track, so queueing a
/// 100-song playlist never bursts the upstream provider.
fn lazy_saved_stream(saved: crate::database::SavedStreamTrack) -> QueueItem {
    let artwork = saved
        .thumbnail_url
        .as_deref()
        .and_then(providers::validate_artwork_url);
    QueueItem {
        id: saved.id,
        title: saved.title,
        artist: saved.artist,
        duration_ms: saved.duration_ms,
        stream_url: None,
        provider_ref: Some((saved.provider, saved.external_id)),
        album: saved.album,
        path: String::new(),
        thumbnail_url: artwork,
        recommended: false,
    }
}

/// Builds a lazily resolved `QueueItem` from a provider search/radio/collection track.
pub fn lazy_provider_item(provider: &str, track: &providers::model::ProviderTrack) -> QueueItem {
    QueueItem {
        id: stream_id(provider, &track.id),
        title: track.title.clone(),
        artist: track.artist.clone(),
        duration_ms: track.duration_ms,
        stream_url: None,
        provider_ref: Some((provider.to_string(), track.id.clone())),
        album: track.album.clone(),
        path: String::new(),
        thumbnail_url: track
            .thumbnail_url
            .as_deref()
            .and_then(providers::validate_artwork_url),
        recommended: false,
    }
}

/// Builds a `SavedStreamTrack` from the live playback queue or existing DB row.
/// Metadata always comes from authoritative backend state, never frontend input.
fn resolve_stream_metadata(
    track_id: i64,
    db: &Database,
    engine: &AudioEngine,
) -> Result<crate::database::SavedStreamTrack, AppError> {
    if let Some(item) = engine
        .state()
        .queue
        .into_iter()
        .find(|item| item.id == track_id)
        && let Some((provider, external_id)) = item.provider_ref
    {
        return Ok(crate::database::SavedStreamTrack {
            id: track_id,
            provider,
            external_id,
            title: item.title,
            artist: item.artist,
            album: item.album,
            duration_ms: item.duration_ms,
            thumbnail_url: item.thumbnail_url,
        });
    }
    db.saved_stream_track(track_id)?
        .ok_or_else(|| AppError::new(ErrorCode::TrackNotFound, "Track not found"))
}

/// Plays one local or saved streaming track as a one-entry queue.
#[tauri::command]
pub async fn play_track(
    track_id: i64,
    db: State<'_, Arc<Database>>,
    engine: State<'_, AudioEngine>,
) -> Result<(), AppError> {
    if track_id < 0 {
        let saved = db
            .saved_stream_track(track_id)?
            .ok_or_else(|| AppError::new(ErrorCode::TrackNotFound, "Track not found"))?;
        return engine.send(AudioCommand::PlayTrack(lazy_saved_stream(saved)));
    }
    let track = db
        .track_by_id(track_id)?
        .filter(|track| track.available)
        .ok_or_else(|| AppError::new(ErrorCode::TrackNotFound, "Track not found"))?;
    engine.send(AudioCommand::PlayTrack(queue_item(track)))
}

/// Replaces the queue with the given track ids (local and/or saved streaming)
/// and starts at `start_index`. Streaming tracks resolve their stream URL lazily
/// on demand right when played, so large playlists start instantly without rate-limiting.
#[tauri::command]
pub async fn set_queue(
    track_ids: Vec<i64>,
    start_index: Option<usize>,
    db: State<'_, Arc<Database>>,
    engine: State<'_, AudioEngine>,
) -> Result<(), AppError> {
    if track_ids.is_empty() {
        return Err(AppError::new(ErrorCode::InvalidPath, "Queue is empty"));
    }
    let has_stream = track_ids.iter().any(|id| *id < 0);
    let start = start_index.unwrap_or(0);
    if !has_stream {
        let tracks: Vec<Track> = db
            .tracks_by_ids(&track_ids)?
            .into_iter()
            .filter(|track| track.available)
            .collect();
        if tracks.is_empty() {
            return Err(AppError::new(
                ErrorCode::TrackNotFound,
                "No queue track exists in the library",
            ));
        }
        if start >= tracks.len() {
            return Err(AppError::new(
                ErrorCode::InvalidPath,
                "Start index is outside the queue",
            ));
        }
        return engine.send(AudioCommand::SetQueue(
            tracks.into_iter().map(queue_item).collect(),
            start,
        ));
    }

    let mut items = Vec::with_capacity(track_ids.len());
    let mut mapped_start: Option<usize> = None;
    for (idx, id) in track_ids.into_iter().enumerate() {
        let resolved = if id < 0 {
            db.saved_stream_track(id)?.map(lazy_saved_stream)
        } else {
            db.track_by_id(id)?.filter(|t| t.available).map(queue_item)
        };
        if let Some(item) = resolved {
            if idx == start {
                mapped_start = Some(items.len());
            }
            items.push(item);
        }
    }
    if items.is_empty() {
        return Err(AppError::new(
            ErrorCode::TrackNotFound,
            "No playable tracks in this selection",
        ));
    }

    engine.send(AudioCommand::SetQueue(items, mapped_start.unwrap_or(0)))
}

/// Inserts one local or saved streaming track into the live queue.
/// - `play_next: Some(true)` inserts right after the currently playing track (`queue_index + 1`).
/// - Otherwise inserts at `index`, or appends to the end of the queue when `None`.
#[tauri::command]
pub async fn add_to_queue(
    track_id: i64,
    index: Option<usize>,
    play_next: Option<bool>,
    db: State<'_, Arc<Database>>,
    engine: State<'_, AudioEngine>,
) -> Result<(), AppError> {
    let item = if track_id < 0 {
        let saved = db
            .saved_stream_track(track_id)?
            .ok_or_else(|| AppError::new(ErrorCode::TrackNotFound, "Track not found"))?;
        lazy_saved_stream(saved)
    } else {
        let track = db
            .track_by_id(track_id)?
            .filter(|track| track.available)
            .ok_or_else(|| AppError::new(ErrorCode::TrackNotFound, "Track not found"))?;
        queue_item(track)
    };
    engine.send(AudioCommand::InsertQueueItem {
        item,
        index,
        play_next: play_next.unwrap_or(false),
    })
}

/// Plays a playlist (local and/or saved streaming tracks) in stored order.
/// Streaming tracks resolve lazily when played so 100-song playlists start instantly.
#[tauri::command]
pub async fn play_playlist(
    playlist_id: i64,
    db: State<'_, Arc<Database>>,
    engine: State<'_, AudioEngine>,
) -> Result<(), AppError> {
    let detail = db.get_playlist(playlist_id)?;
    let mut items = Vec::with_capacity(detail.tracks.len());
    for track in detail.tracks {
        if !track.available {
            continue;
        }
        if track.id < 0 {
            if let Some(saved) = db.saved_stream_track(track.id)? {
                items.push(lazy_saved_stream(saved));
            }
        } else {
            items.push(queue_item(track));
        }
    }
    if items.is_empty() {
        return Err(AppError::new(
            ErrorCode::TrackNotFound,
            "No playable tracks in this playlist",
        ));
    }
    engine.send(AudioCommand::SetQueue(items, 0))
}

#[tauri::command]
pub fn jump_to_queue(index: usize, engine: State<'_, AudioEngine>) -> Result<(), AppError> {
    let len = engine.state().queue.len();
    if index >= len {
        return Err(AppError::new(
            ErrorCode::InvalidPath,
            "Queue index is outside the queue",
        ));
    }
    engine.send(AudioCommand::JumpToQueue(index))
}

#[tauri::command]
pub fn move_queue_item(
    from: usize,
    to: usize,
    engine: State<'_, AudioEngine>,
) -> Result<(), AppError> {
    let len = engine.state().queue.len();
    if from >= len || to >= len {
        return Err(AppError::new(
            ErrorCode::InvalidPath,
            "Queue index is outside the queue",
        ));
    }
    engine.send(AudioCommand::MoveQueueItem { from, to })
}

#[tauri::command]
pub fn remove_queue_item(index: usize, engine: State<'_, AudioEngine>) -> Result<(), AppError> {
    let len = engine.state().queue.len();
    if index >= len {
        return Err(AppError::new(
            ErrorCode::InvalidPath,
            "Queue index is outside the queue",
        ));
    }
    engine.send(AudioCommand::RemoveQueueItem(index))
}

#[tauri::command]
pub fn clear_queue(engine: State<'_, AudioEngine>) -> Result<(), AppError> {
    engine.send(AudioCommand::ClearQueue)
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum IslandMode {
    Hidden,
    Pill,
    Expanded,
}

#[cfg(not(windows))]
fn island_logical_size(mode: IslandMode) -> (f64, f64) {
    match mode {
        IslandMode::Hidden => (112.0, 10.0),
        IslandMode::Pill => (352.0, 52.0),
        IslandMode::Expanded => (392.0, 164.0),
    }
}

/// Last applied logical size of the island window, visibility flag, and generation id
/// of the newest animation so a superseded tween exits on its next frame.
#[cfg(not(windows))]
static ISLAND_CURRENT: std::sync::Mutex<Option<(f64, f64)>> = std::sync::Mutex::new(None);
#[cfg(not(windows))]
static ISLAND_ANIM: AtomicU64 = AtomicU64::new(0);
#[cfg(not(windows))]
static ISLAND_VISIBLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(not(windows))]
static ISLAND_ALWAYS_ON_TOP: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(true);

/// Returns the existing `"island"` window or lazily creates it on demand (non-Windows fallback).
#[cfg(not(windows))]
fn ensure_island_window(app: &AppHandle) -> Option<WebviewWindow> {
    if let Some(window) = app.get_webview_window("island") {
        return Some(window);
    }
    let (w, h) = island_logical_size(IslandMode::Pill);
    let builder =
        tauri::WebviewWindowBuilder::new(app, "island", tauri::WebviewUrl::App("island".into()))
            .title("Muse Island")
            .inner_size(w, h)
            .transparent(true)
            .decorations(false)
            .shadow(false)
            .always_on_top(ISLAND_ALWAYS_ON_TOP.load(Ordering::SeqCst))
            .skip_taskbar(true)
            .resizable(false)
            .focused(false)
            .visible(false);
    match builder.build() {
        Ok(window) => Some(window),
        Err(err) => {
            eprintln!("failed to create Dynamic Island window: {err}");
            None
        }
    }
}

#[cfg(not(windows))]
fn apply_island_size(window: &WebviewWindow, logical_w: f64, logical_h: f64) {
    let Some(monitor) = window
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| window.current_monitor().ok().flatten())
    else {
        return;
    };
    let scale = monitor.scale_factor();
    let w = (logical_w * scale).round().max(1.0) as i32;
    let h = (logical_h * scale).round().max(1.0) as i32;
    let m_pos = monitor.position();
    let m_size = monitor.size();
    let x = m_pos.x + (m_size.width as i32 - w) / 2;
    let _ = window.set_size(PhysicalSize::new(w as u32, h as u32));
    let _ = window.set_position(PhysicalPosition::new(x, m_pos.y));
}

#[cfg(not(windows))]
pub fn position_island(app: &AppHandle, mode: IslandMode, animate: bool) -> Result<(), AppError> {
    let Some(window) = app.get_webview_window("island") else {
        return Ok(());
    };
    let (target_w, target_h) = island_logical_size(mode);
    let generation = ISLAND_ANIM.fetch_add(1, Ordering::SeqCst) + 1;
    let from = ISLAND_CURRENT.lock().ok().and_then(|s| *s).or_else(|| {
        window.inner_size().ok().and_then(|s| {
            let scale = window.scale_factor().ok()?;
            Some((s.width as f64 / scale, s.height as f64 / scale))
        })
    });

    if !ISLAND_VISIBLE.load(Ordering::SeqCst) {
        if let Ok(mut cur) = ISLAND_CURRENT.lock() {
            *cur = Some((target_w, target_h));
        }
        apply_island_size(&window, target_w, target_h);
        return Ok(());
    }
    let _ = window.show();

    let start = match (animate, from) {
        (true, Some((w, h)))
            if !matches!(mode, IslandMode::Hidden)
                && (w - target_w).abs() + (h - target_h).abs() > 0.5 =>
        {
            Some((w, h))
        }
        _ => None,
    };
    let Some((start_w, start_h)) = start else {
        if let Ok(mut cur) = ISLAND_CURRENT.lock() {
            *cur = Some((target_w, target_h));
        }
        apply_island_size(&window, target_w, target_h);
        return Ok(());
    };

    std::thread::spawn(move || {
        const DURATION: std::time::Duration = std::time::Duration::from_millis(260);
        let started = std::time::Instant::now();
        let growing = target_h > start_h;
        loop {
            if ISLAND_ANIM.load(Ordering::SeqCst) != generation
                || !ISLAND_VISIBLE.load(Ordering::SeqCst)
            {
                return;
            }
            let elapsed = started.elapsed();
            if elapsed >= DURATION {
                break;
            }
            let t = (elapsed.as_secs_f64() / DURATION.as_secs_f64()).clamp(0.0, 1.0);
            let eased = if growing {
                1.0 - (1.0 - t).powi(3)
            } else {
                1.0 - (1.0 - t).powi(4)
            };
            let w = start_w + (target_w - start_w) * eased;
            let h = start_h + (target_h - start_h) * eased;
            if let Ok(mut cur) = ISLAND_CURRENT.lock() {
                *cur = Some((w, h));
            }
            apply_island_size(&window, w.max(1.0), h.max(1.0));
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
        if ISLAND_ANIM.load(Ordering::SeqCst) == generation && ISLAND_VISIBLE.load(Ordering::SeqCst)
        {
            if let Ok(mut cur) = ISLAND_CURRENT.lock() {
                *cur = Some((target_w, target_h));
            }
            apply_island_size(&window, target_w, target_h);
        }
    });
    Ok(())
}

#[tauri::command]
pub fn set_island_mode(
    #[allow(unused_variables)] app: AppHandle,
    #[allow(unused_variables)] mode: IslandMode,
    #[allow(unused_variables)] animate: Option<bool>,
) -> Result<(), AppError> {
    #[cfg(not(windows))]
    return position_island(&app, mode, animate.unwrap_or(false));
    #[cfg(windows)]
    Ok(())
}

#[tauri::command]
pub fn set_island_always_on_top(
    #[allow(unused_variables)] app: AppHandle,
    enabled: bool,
    island: State<'_, crate::windows::island::IslandHandle>,
) -> Result<(), AppError> {
    #[cfg(windows)]
    {
        island.set_always_on_top(enabled);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = island;
        ISLAND_ALWAYS_ON_TOP.store(enabled, Ordering::SeqCst);
        if let Some(window) = app.get_webview_window("island") {
            let _ = window.set_always_on_top(enabled);
        }
        Ok(())
    }
}

/// Controls visibility of the native Win32 Dynamic Island (zero WebView2 renderer on Windows).
#[tauri::command]
pub fn set_island_visible(
    #[allow(unused_variables)] app: AppHandle,
    visible: bool,
    island: State<'_, crate::windows::island::IslandHandle>,
) -> Result<(), AppError> {
    #[cfg(windows)]
    {
        island.set_visible(visible);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = island;
        ISLAND_VISIBLE.store(visible, Ordering::SeqCst);
        ISLAND_ANIM.fetch_add(1, Ordering::SeqCst);
        if visible {
            if ensure_island_window(&app).is_some() {
                let _ = position_island(&app, IslandMode::Pill, false);
            }
        } else {
            if let Ok(mut cur) = ISLAND_CURRENT.lock() {
                *cur = None;
            }
            if let Some(window) = app.get_webview_window("island") {
                let _ = window.close();
            }
        }
        Ok(())
    }
}

/// Toggles singalong lyrics inside the native Dynamic Island.
#[tauri::command]
pub fn set_island_lyrics_visible(
    visible: bool,
    island: State<'_, crate::windows::island::IslandHandle>,
) -> Result<(), AppError> {
    island.set_show_lyrics(visible);
    Ok(())
}

/// Applies the active track's manual lyric timing offset (ms) to the native Dynamic Island.
#[tauri::command]
pub fn set_island_lyrics_offset(
    offset_ms: i64,
    island: State<'_, crate::windows::island::IslandHandle>,
) -> Result<(), AppError> {
    island.set_lyrics_offset(offset_ms);
    Ok(())
}

/// Configures how the Dynamic Island reacts when another app enters fullscreen
/// (`"sliver"` | `"hide"` | `"show"`).
#[tauri::command]
pub fn set_island_fullscreen_behavior(
    behavior: crate::windows::island::FullscreenBehavior,
    island: State<'_, crate::windows::island::IslandHandle>,
) -> Result<(), AppError> {
    island.set_fullscreen_behavior(behavior);
    Ok(())
}

/// Enables or disables global desktop hotkeys (`Ctrl+Alt+Space`, arrows, `Ctrl+Alt+L`).
#[tauri::command]
pub fn set_global_hotkeys_enabled(
    enabled: bool,
    hotkeys: State<'_, crate::windows::hotkeys::HotkeysHandle>,
) -> Result<(), AppError> {
    hotkeys.set_enabled(enabled);
    Ok(())
}

/// Toggles ReplayGain / loudness normalization for both local and streaming playback.
#[tauri::command]
pub fn set_volume_normalization(
    enabled: bool,
    engine: State<'_, AudioEngine>,
) -> Result<(), AppError> {
    engine.send(AudioCommand::SetNormalization(enabled))
}

/// Lists active system audio output devices (`"auto"` = System Default + WASAPI/CPAL devices).
#[tauri::command]
pub fn list_audio_output_devices() -> Vec<crate::audio::AudioOutputDevice> {
    crate::audio::list_audio_output_devices()
}

/// Routes audio output to a specific device id (`None` or `"auto"` = System Default).
#[tauri::command]
pub fn set_audio_output_device(
    device_id: Option<String>,
    engine: State<'_, AudioEngine>,
) -> Result<(), AppError> {
    engine.send(AudioCommand::SetOutputDevice(device_id))
}

/// Focuses the main SPOT window and asks it to open an allowlisted internal route.
#[tauri::command]
pub fn open_main_route(app: AppHandle, path: String) -> Result<(), AppError> {
    const ALLOWED: &[&str] = &["/", "/queue", "/library", "/playlists", "/__now_playing__"];
    if !ALLOWED.contains(&path.as_str()) {
        return Err(AppError::new(
            ErrorCode::InvalidPath,
            "Unsupported navigation target",
        ));
    }
    if let Some(main) = app.get_webview_window("main") {
        crate::windows::tray::restore_from_tray(&main);
    }
    let _ = app.emit_to("main", "navigate-to", path);
    Ok(())
}

#[tauri::command]
pub fn next_track(engine: State<'_, AudioEngine>) -> Result<(), AppError> {
    engine.send(AudioCommand::NextTrack)
}

#[tauri::command]
pub fn previous_track(engine: State<'_, AudioEngine>) -> Result<(), AppError> {
    engine.send(AudioCommand::PreviousTrack)
}

#[tauri::command]
pub fn set_shuffle(shuffle: bool, engine: State<'_, AudioEngine>) -> Result<(), AppError> {
    engine.send(AudioCommand::SetShuffle(shuffle))
}

#[tauri::command]
pub fn set_smart_shuffle(enabled: bool, engine: State<'_, AudioEngine>) -> Result<(), AppError> {
    engine.send(AudioCommand::SetSmartShuffle(enabled))
}

#[tauri::command]
pub fn set_repeat(mode: RepeatMode, engine: State<'_, AudioEngine>) -> Result<(), AppError> {
    engine.send(AudioCommand::SetRepeat(mode))
}

#[tauri::command]
pub fn pause_playback(engine: State<'_, AudioEngine>) -> Result<(), AppError> {
    engine.send(AudioCommand::Pause)
}

#[tauri::command]
pub fn resume_playback(engine: State<'_, AudioEngine>) -> Result<(), AppError> {
    engine.send(AudioCommand::Resume)
}

#[tauri::command]
pub fn stop_playback(engine: State<'_, AudioEngine>) -> Result<(), AppError> {
    engine.send(AudioCommand::Stop)
}

#[tauri::command]
pub fn seek_playback(position_ms: u64, engine: State<'_, AudioEngine>) -> Result<(), AppError> {
    engine.send(AudioCommand::Seek(position_ms))
}

#[tauri::command]
pub fn set_volume(volume: f32, engine: State<'_, AudioEngine>) -> Result<(), AppError> {
    let volume = validate_volume(volume)?;
    engine.send(AudioCommand::SetVolume(volume))
}

/// Validates a frontend-supplied folder path and registers it (idempotent).
#[tauri::command]
pub fn add_music_folder(
    path: String,
    db: State<'_, Arc<Database>>,
) -> Result<MusicFolder, AppError> {
    let normalized = validate_music_folder(&path)?;
    db.add_folder(&normalized)
}

#[tauri::command]
pub fn list_music_folders(db: State<'_, Arc<Database>>) -> Result<Vec<MusicFolder>, AppError> {
    db.list_folders()
}

/// Starts a background scan of all registered folders; returns the job id for progress/cancel.
#[tauri::command]
pub fn scan_library(
    app: AppHandle,
    scanner: State<'_, LibraryScanner>,
    db: State<'_, Arc<Database>>,
) -> Result<String, AppError> {
    scanner.start(app, Arc::clone(db.inner()))
}

#[tauri::command]
pub fn cancel_library_scan(
    job_id: String,
    scanner: State<'_, LibraryScanner>,
) -> Result<(), AppError> {
    scanner.cancel(&job_id)
}

#[tauri::command]
pub fn get_library_tracks(
    query: Option<String>,
    sort: Option<TrackSort>,
    limit: Option<u32>,
    offset: Option<u32>,
    db: State<'_, Arc<Database>>,
) -> Result<LibraryTracksPage, AppError> {
    db.list_tracks_sorted(
        query.as_deref(),
        sort.unwrap_or_default(),
        limit.unwrap_or(100),
        offset.unwrap_or(0),
    )
}

#[tauri::command]
pub fn remove_music_folder(folder_id: i64, db: State<'_, Arc<Database>>) -> Result<(), AppError> {
    db.remove_folder(folder_id)
}

#[tauri::command]
pub fn list_albums(db: State<'_, Arc<Database>>) -> Result<Vec<AlbumSummary>, AppError> {
    db.list_albums()
}

#[tauri::command]
pub fn get_album(
    album_id: i64,
    db: State<'_, Arc<Database>>,
) -> Result<Option<AlbumDetail>, AppError> {
    db.get_album(album_id)
}

#[tauri::command]
pub fn list_artists(db: State<'_, Arc<Database>>) -> Result<Vec<ArtistSummary>, AppError> {
    db.list_artists()
}

#[tauri::command]
pub fn get_artist(
    artist_id: i64,
    db: State<'_, Arc<Database>>,
) -> Result<Option<ArtistDetail>, AppError> {
    db.get_artist(artist_id)
}

#[tauri::command]
pub fn search_library(
    query: String,
    limit: Option<u32>,
    db: State<'_, Arc<Database>>,
) -> Result<SearchResults, AppError> {
    db.search_library(&query, limit.unwrap_or(10))
}

#[tauri::command]
pub fn list_recently_played(
    limit: Option<u32>,
    db: State<'_, Arc<Database>>,
) -> Result<Vec<Track>, AppError> {
    db.list_recently_played(limit.unwrap_or(12))
}

#[tauri::command]
pub fn clear_recently_played(db: State<'_, Arc<Database>>, app: AppHandle) -> Result<(), AppError> {
    db.clear_recently_played()?;
    let _ = app.emit("recently-played-changed", ());
    Ok(())
}

#[tauri::command]
pub fn list_playlists(db: State<'_, Arc<Database>>) -> Result<Vec<Playlist>, AppError> {
    db.list_playlists()
}

#[tauri::command]
pub fn create_playlist(name: String, db: State<'_, Arc<Database>>) -> Result<Playlist, AppError> {
    db.create_playlist(&name)
}

#[tauri::command]
pub fn rename_playlist(
    playlist_id: i64,
    name: String,
    db: State<'_, Arc<Database>>,
) -> Result<Playlist, AppError> {
    db.rename_playlist(playlist_id, &name)
}

#[tauri::command]
pub fn delete_playlist(playlist_id: i64, db: State<'_, Arc<Database>>) -> Result<(), AppError> {
    db.delete_playlist(playlist_id)
}

#[tauri::command]
pub fn get_playlist(
    playlist_id: i64,
    db: State<'_, Arc<Database>>,
) -> Result<PlaylistDetail, AppError> {
    db.get_playlist(playlist_id)
}

#[tauri::command]
pub fn add_track_to_playlist(
    playlist_id: i64,
    track_id: i64,
    db: State<'_, Arc<Database>>,
    engine: State<'_, AudioEngine>,
) -> Result<(), AppError> {
    if track_id < 0 {
        let saved = resolve_stream_metadata(track_id, &db, &engine)?;
        return db.add_stream_track_to_playlist(playlist_id, &saved);
    }
    db.add_track_to_playlist(playlist_id, track_id)
}

#[tauri::command]
pub fn remove_track_from_playlist(
    playlist_id: i64,
    track_id: i64,
    db: State<'_, Arc<Database>>,
) -> Result<(), AppError> {
    db.remove_track_from_playlist(playlist_id, track_id)
}

#[tauri::command]
pub fn reorder_playlist_tracks(
    playlist_id: i64,
    track_ids: Vec<i64>,
    db: State<'_, Arc<Database>>,
) -> Result<(), AppError> {
    db.reorder_playlist_tracks(playlist_id, &track_ids)
}

#[tauri::command]
pub fn set_favorite(
    track_id: i64,
    favorite: bool,
    db: State<'_, Arc<Database>>,
    engine: State<'_, AudioEngine>,
    island: State<'_, crate::windows::island::IslandHandle>,
) -> Result<bool, AppError> {
    let mut meta_title: Option<String> = None;
    let mut meta_artist: Option<String> = None;
    let applied = if track_id < 0 {
        if let Ok(saved) = resolve_stream_metadata(track_id, &db, &engine) {
            meta_title = Some(saved.title.clone());
            meta_artist = saved.artist.clone();
            if favorite {
                db.set_stream_favorite(&saved, true)?
            } else {
                db.set_favorite(track_id, false)?
            }
        } else {
            db.set_favorite(track_id, false)?
        }
    } else {
        if let Ok(Some(track)) = db.track_by_id(track_id) {
            meta_title = Some(track.title);
            meta_artist = track.artist;
        }
        db.set_favorite(track_id, favorite)?
    };
    crate::ranking::global_affinities().record_like(
        track_id,
        meta_title.as_deref(),
        meta_artist.as_deref(),
        applied,
    );
    if let Ok(ids) = db.list_favorite_ids() {
        island.on_favorites_changed(ids);
    }
    Ok(applied)
}

/// Romanizes (Romaji / Hangul RR) or translates (`id` / `en`) lyrics lines for a track,
/// backed by SQLite caching and offline Kana/Hangul fallback.
#[tauri::command]
pub async fn translate_lyrics(
    track_id: i64,
    mode: String,
    lines: Vec<String>,
    db: State<'_, Arc<Database>>,
) -> Result<Vec<String>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        crate::lyrics::translate::translate_or_romanize(&db, track_id, &mode, &lines)
    })
    .await
    .map_err(|_| AppError::new(ErrorCode::ProviderError, "Lyrics translation worker failed"))?
}

/// Configures Discord Rich Presence live (ON/OFF + optional custom Discord Application ID).
#[tauri::command]
pub fn set_discord_rpc(
    enabled: bool,
    client_id: Option<String>,
    discord: State<'_, crate::windows::discord::DiscordRpcHandle>,
    engine: State<'_, AudioEngine>,
) -> crate::windows::discord::DiscordRpcStatus {
    discord.configure(enabled, client_id);
    if enabled {
        discord.on_playback_state(engine.state());
    }
    discord.status()
}

/// Returns current Discord Rich Presence connection status.
#[tauri::command]
pub fn get_discord_rpc_status(
    discord: State<'_, crate::windows::discord::DiscordRpcHandle>,
) -> crate::windows::discord::DiscordRpcStatus {
    discord.status()
}

/// Returns Mini-Wrapped listening stats for `"month"` (this month) or `"all"`.
#[tauri::command]
pub fn get_listening_stats(
    period: Option<String>,
    db: State<'_, Arc<Database>>,
) -> Result<crate::database::ListeningSummary, AppError> {
    db.listening_summary(period.as_deref().unwrap_or("month"))
}

/// Clears all recorded listening statistics and refreshes recommendation affinities.
#[tauri::command]
pub fn clear_listening_stats(db: State<'_, Arc<Database>>, app: AppHandle) -> Result<(), AppError> {
    db.clear_listening_stats()?;
    if let Ok((by_id, by_key)) = db.load_affinities() {
        crate::ranking::global_affinities().replace_all(by_id, by_key);
    }
    let _ = app.emit("listening-stats-changed", ());
    Ok(())
}

/// Builds a personalized "For you" shelf from the user's top/liked/recently played tracks
/// using multi-seed & decay YouTube Music radio, affinity feedback, semantic deduplication,
/// and artist/album diversity rules.
#[tauri::command]
pub async fn get_for_you_recommendations(
    db: State<'_, Arc<Database>>,
) -> Result<Vec<crate::providers::model::ProviderTrack>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        let seeds = db.recommendation_seeds(3)?;
        if seeds.is_empty() {
            return Ok(Vec::new());
        }

        let weights = [1.0f32, 0.65f32, 0.40f32];
        let mut exclude_keys = std::collections::HashSet::new();
        for (_, _, title, artist) in &seeds {
            let k = crate::ranking::normalize_semantic_key(title, artist.as_deref());
            if !k.is_empty() {
                exclude_keys.insert(k);
            }
        }

        let mut pools = Vec::new();
        for (idx, (provider, ext_id, title, artist)) in seeds.iter().enumerate() {
            let weight = *weights.get(idx).unwrap_or(&0.35);
            let candidates =
                providers::similar_tracks(&db, provider, ext_id, artist.as_deref(), title, 8)
                    .unwrap_or_default();
            if !candidates.is_empty() {
                let pool: Vec<_> = candidates
                    .into_iter()
                    .map(|t| {
                        let sid = stream_id(provider, &t.id);
                        let title = t.title.clone();
                        let artist = t.artist.clone();
                        let album = t.album.clone();
                        (t, sid, title, artist, album)
                    })
                    .collect();
                pools.push((weight, pool));
            }
        }

        let blended =
            crate::ranking::blend_and_diversify_recommendations(pools, &exclude_keys, None, 12);
        Ok(blended)
    })
    .await
    .map_err(|_| AppError::new(ErrorCode::ProviderError, "For You worker failed"))?
}

#[tauri::command]
pub fn list_favorite_ids(db: State<'_, Arc<Database>>) -> Result<Vec<i64>, AppError> {
    db.list_favorite_ids()
}

#[tauri::command]
pub fn list_favorites(db: State<'_, Arc<Database>>) -> Result<Vec<Track>, AppError> {
    db.list_favorites()
}

/// Embedded front-cover artwork for a track, base64-encoded for a WebView `data:` URL.
/// Returns `None` when the track has no artwork (or does not exist).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackArtwork {
    pub mime: String,
    pub data_base64: String,
}

impl From<StoredArtwork> for TrackArtwork {
    fn from(artwork: StoredArtwork) -> Self {
        Self {
            mime: artwork.mime,
            data_base64: BASE64.encode(artwork.bytes),
        }
    }
}

#[tauri::command]
pub fn get_track_artwork(
    track_id: i64,
    db: State<'_, Arc<Database>>,
) -> Result<Option<TrackArtwork>, AppError> {
    Ok(db.artwork_for_track(track_id)?.map(TrackArtwork::from))
}

/// Embedded cover bytes by artwork id (tracks, albums, and artists all reference `artwork.id`).
#[tauri::command]
pub fn get_artwork(
    artwork_id: i64,
    db: State<'_, Arc<Database>>,
) -> Result<Option<TrackArtwork>, AppError> {
    Ok(db.artwork_by_id(artwork_id)?.map(TrackArtwork::from))
}

fn validate_music_folder(raw: &str) -> Result<String, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::new(
            ErrorCode::InvalidFolder,
            "Folder path is empty",
        ));
    }
    let path = std::fs::canonicalize(trimmed).map_err(|_| {
        AppError::new(
            ErrorCode::InvalidFolder,
            "Folder does not exist or cannot be read",
        )
    })?;
    if !path.is_dir() {
        return Err(AppError::new(
            ErrorCode::InvalidFolder,
            "Path is not a folder",
        ));
    }
    normalize_folder(&path)
}

/// Strips Windows verbatim (`\\?\`) prefixes so stored/displayed paths stay familiar.
fn normalize_folder(path: &Path) -> Result<String, AppError> {
    let text = path
        .to_str()
        .ok_or_else(|| AppError::new(ErrorCode::InvalidFolder, "Folder path is not valid UTF-8"))?;
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        Ok(format!(r"\\{rest}"))
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        Ok(rest.to_string())
    } else {
        Ok(text.to_string())
    }
}

#[tauri::command]
pub fn get_lyrics_sources() -> Vec<crate::lyrics::model::SourceInfo> {
    crate::lyrics::sources_catalog()
}

/// Queue a lyrics lookup for one track. Returns immediately; the result arrives
/// on the `lyrics-updated` event. Validates the track id, not the network.
#[tauri::command]
pub fn request_lyrics(
    track_id: i64,
    sources: Vec<String>,
    allow_network: bool,
    refresh: bool,
    engine: State<'_, AudioEngine>,
    db: State<'_, Arc<Database>>,
    service: State<'_, crate::lyrics::LyricsService>,
) -> Result<(), AppError> {
    // Streaming tracks have no database row: their metadata comes from the queue
    // entry that is actually playing, never from client-supplied strings.
    let meta = match db.track_by_id(track_id)? {
        Some(_) => None,
        None => {
            let state = engine.state();
            let item = state
                .queue
                .iter()
                .find(|item| item.id == track_id)
                .ok_or_else(|| AppError::new(ErrorCode::TrackNotFound, "Track not found"))?;
            Some(crate::lyrics::sources::Query {
                title: item.title.clone(),
                artist: item.artist.clone(),
                album: item.album.clone(),
                duration_ms: item.duration_ms,
            })
        }
    };
    service.request(crate::lyrics::Request {
        track_id,
        sources,
        allow_network,
        refresh,
        meta,
    });
    Ok(())
}

// ---------------------------------------------------------------------------
// External providers (M8): Navidrome, Jellyfin, YouTube Music search/deep-link
// ---------------------------------------------------------------------------

/// The provider catalogue shown in Settings (all providers are off by default).
#[tauri::command]
pub fn get_providers() -> Vec<ProviderInfo> {
    providers::catalog()
}

/// Stored connection settings for one provider, or `None` when not configured.
#[tauri::command]
pub fn get_provider_config(
    provider: String,
    db: State<'_, Arc<Database>>,
) -> Result<Option<ProviderConfigView>, AppError> {
    provider_config_view(&db, &provider)
}

/// Saves one provider's connection settings. `secret: None` keeps the stored
/// credential, `Some("")` removes it, `Some(value)` replaces it. Secrets live in
/// the OS credential store, never in SQLite or on the wire to the frontend.
#[tauri::command]
pub fn save_provider_config(
    provider: String,
    base_url: Option<String>,
    username: Option<String>,
    secret: Option<String>,
    db: State<'_, Arc<Database>>,
) -> Result<ProviderConfigView, AppError> {
    if providers::info(&provider).is_none() {
        return Err(AppError::new(
            ErrorCode::InvalidProvider,
            format!("Unknown provider: {provider}"),
        ));
    }
    if provider == "youtube-music" {
        // Search-only: the row is just the on/off switch; no URL, no credential.
        db.save_provider_config(&provider, None, None, true)?;
        return provider_config_view(&db, &provider)?.ok_or_else(|| {
            AppError::new(
                ErrorCode::ProviderError,
                "Provider configuration is missing",
            )
        });
    }
    let base_url = base_url
        .as_deref()
        .map(providers::http::validate_base_url)
        .transpose()?
        .ok_or_else(|| {
            AppError::new(
                ErrorCode::InvalidProvider,
                "Enter a server URL for this provider",
            )
        })?;
    let username = username
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty());
    match secret.as_deref().map(str::trim) {
        None => {} // keep whatever is stored
        Some("") => secrets::delete_secret(&provider)?,
        Some(value) => secrets::set_secret(&provider, value)?,
    }
    db.save_provider_config(&provider, Some(&base_url), username.as_deref(), true)?;
    provider_config_view(&db, &provider)?.ok_or_else(|| {
        AppError::new(
            ErrorCode::ProviderError,
            "Provider configuration is missing",
        )
    })
}

/// Removes a provider's stored settings and its credential.
#[tauri::command]
pub fn delete_provider_config(
    provider: String,
    db: State<'_, Arc<Database>>,
) -> Result<(), AppError> {
    if providers::info(&provider).is_none() {
        return Err(AppError::new(
            ErrorCode::InvalidProvider,
            format!("Unknown provider: {provider}"),
        ));
    }
    db.delete_provider_config(&provider)?;
    secrets::delete_secret(&provider)
}

/// Checks connectivity to a configured provider. Runs off the main thread.
#[tauri::command]
pub async fn test_provider(provider: String, db: State<'_, Arc<Database>>) -> Result<(), AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || providers::test(&db, &provider))
        .await
        .map_err(|_| AppError::new(ErrorCode::ProviderError, "Provider task failed"))?
}

/// Fetches structured streaming Home shelves + mood chips (YouTube Music).
#[tauri::command]
pub async fn provider_home_feed(
    provider: String,
    params: Option<String>,
    db: State<'_, Arc<Database>>,
) -> Result<providers::model::HomeFeed, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        providers::home_feed_sections(&db, &provider, params.as_deref())
    })
    .await
    .map_err(|_| AppError::new(ErrorCode::ProviderError, "Provider task failed"))?
}

/// Fetches home recommendations from an enabled streaming provider (YouTube Music).
#[tauri::command]
pub async fn provider_home(
    provider: String,
    limit: Option<usize>,
    db: State<'_, Arc<Database>>,
) -> Result<Vec<ProviderTrack>, AppError> {
    let db = Arc::clone(&db);
    let limit = limit.unwrap_or(12);
    tauri::async_runtime::spawn_blocking(move || providers::home_feed(&db, &provider, limit))
        .await
        .map_err(|_| AppError::new(ErrorCode::ProviderError, "Provider task failed"))?
}

/// Provider search. An empty query returns `[]` without touching the network.
#[tauri::command]
pub async fn provider_search(
    provider: String,
    query: String,
    limit: Option<usize>,
    db: State<'_, Arc<Database>>,
) -> Result<Vec<ProviderTrack>, AppError> {
    let db = Arc::clone(&db);
    let limit = limit.unwrap_or(providers::DEFAULT_SEARCH_LIMIT);
    tauri::async_runtime::spawn_blocking(move || providers::search(&db, &provider, &query, limit))
        .await
        .map_err(|_| AppError::new(ErrorCode::ProviderError, "Provider task failed"))?
}

/// Stable negative id for a streaming track. All streams share `-1` today, which
/// would collide in lyrics matching and queue keys; FNV-1a over `provider:track`
/// gives each one its own id without adding a table.
fn stream_id(provider: &str, track_id: &str) -> i64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in provider
        .bytes()
        .chain(b":".iter().copied())
        .chain(track_id.bytes())
    {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    -((hash & 0x7fff_ffff) as i64) - 1
}

/// Starts streaming a provider track through SPOT's audio engine. The stream URL
/// is resolved here and stays backend-only (never sent to the frontend).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn provider_play(
    provider: String,
    track_id: String,
    title: String,
    artist: Option<String>,
    album: Option<String>,
    duration_ms: Option<u64>,
    thumbnail_url: Option<String>,
    db: State<'_, Arc<Database>>,
    engine: State<'_, AudioEngine>,
) -> Result<(), AppError> {
    if providers::info(&provider).is_none() {
        return Err(AppError::new(
            ErrorCode::InvalidProvider,
            format!("Unknown provider: {provider}"),
        ));
    }
    if !providers::playback_supported(&provider) {
        return Err(AppError::new(
            ErrorCode::ProviderUnsupported,
            "This provider cannot play audio in Muse",
        ));
    }
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err(AppError::new(
            ErrorCode::InvalidProvider,
            "Track title is required",
        ));
    }
    // Validate that the provider is enabled in Settings before queuing so
    // users get immediate, clear feedback instead of a silent background failure.
    providers::ensure_enabled(&db, &provider)?;
    let artwork = thumbnail_url
        .as_deref()
        .and_then(providers::validate_artwork_url);
    engine.send(AudioCommand::PlayTrack(QueueItem {
        id: stream_id(&provider, &track_id),
        title,
        artist,
        duration_ms,
        stream_url: None,
        provider_ref: Some((provider, track_id)),
        album,
        path: String::new(),
        thumbnail_url: artwork,
        recommended: false,
    }))
}

/// Adds a streaming track to the live queue (either right after the active track or at the end).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn provider_queue_add(
    provider: String,
    track_id: String,
    title: String,
    artist: Option<String>,
    album: Option<String>,
    duration_ms: Option<u64>,
    thumbnail_url: Option<String>,
    play_next: bool,
    db: State<'_, Arc<Database>>,
    engine: State<'_, AudioEngine>,
) -> Result<(), AppError> {
    if providers::info(&provider).is_none() {
        return Err(AppError::new(
            ErrorCode::InvalidProvider,
            format!("Unknown provider: {provider}"),
        ));
    }
    if !providers::playback_supported(&provider) {
        return Err(AppError::new(
            ErrorCode::ProviderUnsupported,
            "This provider cannot play audio in Muse",
        ));
    }
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err(AppError::new(
            ErrorCode::InvalidProvider,
            "Track title is required",
        ));
    }
    providers::ensure_enabled(&db, &provider)?;
    let artwork = thumbnail_url
        .as_deref()
        .and_then(providers::validate_artwork_url);
    engine.send(AudioCommand::InsertQueueItem {
        item: QueueItem {
            id: stream_id(&provider, &track_id),
            title,
            artist,
            duration_ms,
            stream_url: None,
            provider_ref: Some((provider, track_id)),
            album,
            path: String::new(),
            thumbnail_url: artwork,
            recommended: false,
        },
        index: None,
        play_next,
    })
}

/// Starts a radio session from a streaming track: plays the seed immediately;
/// `AudioCommand::PlayTrack` automatically triggers the background similar-tracks
/// radio worker (YouTube Music `/next` `RDAMVM`), so we never double-spawn.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn provider_start_radio(
    provider: String,
    track_id: String,
    title: String,
    artist: Option<String>,
    album: Option<String>,
    duration_ms: Option<u64>,
    thumbnail_url: Option<String>,
    db: State<'_, Arc<Database>>,
    engine: State<'_, AudioEngine>,
) -> Result<(), AppError> {
    provider_play(
        provider,
        track_id,
        title,
        artist,
        album,
        duration_ms,
        thumbnail_url,
        db,
        engine,
    )
    .await
}

/// Plays an online playlist or album immediately: queues all tracks lazily
/// (`stream_url: None`) so the audio engine resolves only the active track on demand.
#[tauri::command]
pub async fn provider_play_collection(
    provider: String,
    tracks: Vec<ProviderTrack>,
    start_index: Option<usize>,
    shuffle: Option<bool>,
    db: State<'_, Arc<Database>>,
    engine: State<'_, AudioEngine>,
) -> Result<(), AppError> {
    if tracks.is_empty() {
        return Err(AppError::new(
            ErrorCode::InvalidProvider,
            "Collection has no tracks",
        ));
    }
    if providers::info(&provider).is_none() {
        return Err(AppError::new(
            ErrorCode::InvalidProvider,
            format!("Unknown provider: {provider}"),
        ));
    }
    if !providers::playback_supported(&provider) {
        return Err(AppError::new(
            ErrorCode::ProviderUnsupported,
            "This provider cannot play audio in Muse",
        ));
    }
    providers::ensure_enabled(&db, &provider)?;
    let idx = start_index.unwrap_or(0).min(tracks.len() - 1);
    if let Some(shuf) = shuffle {
        let _ = engine.send(AudioCommand::SetShuffle(shuf));
    }
    let items: Vec<QueueItem> = tracks
        .iter()
        .map(|t| lazy_provider_item(&provider, t))
        .collect();
    engine.send(AudioCommand::SetQueue(items, idx))
}

/// Saves a streaming track's metadata into a local playlist (metadata only, never audio).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn provider_add_to_playlist(
    playlist_id: i64,
    provider: String,
    track_id: String,
    title: String,
    artist: Option<String>,
    album: Option<String>,
    duration_ms: Option<u64>,
    thumbnail_url: Option<String>,
    db: State<'_, Arc<Database>>,
) -> Result<(), AppError> {
    if providers::info(&provider).is_none() {
        return Err(AppError::new(
            ErrorCode::InvalidProvider,
            format!("Unknown provider: {provider}"),
        ));
    }
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err(AppError::new(
            ErrorCode::InvalidProvider,
            "Track title is required",
        ));
    }
    let artwork = thumbnail_url
        .as_deref()
        .and_then(providers::validate_artwork_url);
    let saved = crate::database::SavedStreamTrack {
        id: stream_id(&provider, &track_id),
        provider,
        external_id: track_id,
        title,
        artist,
        album,
        duration_ms,
        thumbnail_url: artwork,
    };
    db.add_stream_track_to_playlist(playlist_id, &saved)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpotifyImportProgress {
    pub playlist_name: String,
    pub processed: usize,
    pub total: usize,
    pub matched_local: usize,
    pub matched_streaming: usize,
    pub skipped: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpotifyImportResult {
    pub playlist_id: i64,
    pub playlist_name: String,
    pub total_found: usize,
    pub matched_local: usize,
    pub matched_streaming: usize,
    pub skipped: usize,
    pub rate_limited: bool,
}

static SPOTIFY_IMPORT_ACTIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

struct SpotifyImportGuard;
impl Drop for SpotifyImportGuard {
    fn drop(&mut self) {
        SPOTIFY_IMPORT_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Imports a public Spotify playlist as metadata into a local Muse playlist.
/// Single-flight (one import at a time), matches local SQLite tracks first, then
/// resolves remaining tracks gently (2 paced workers with 403/429 backoff so we
/// never trip YouTube Music rate limits), preserving exact Spotify track order.
#[tauri::command]
pub async fn import_spotify_playlist(
    app: AppHandle,
    url: String,
    custom_name: Option<String>,
    db: State<'_, Arc<Database>>,
) -> Result<SpotifyImportResult, AppError> {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    let playlist_id_str = providers::spotify_import::parse_spotify_playlist_id(&url)?;
    if SPOTIFY_IMPORT_ACTIVE
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err(AppError::new(
            ErrorCode::ProviderError,
            "A Spotify playlist import is already running. Please wait for it to finish.",
        ));
    }

    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = SpotifyImportGuard;
        let meta = providers::spotify_import::fetch_public_playlist(&playlist_id_str)?;
        let desired_name = custom_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&meta.name)
            .to_string();

        let yt_enabled = db
            .provider_config("youtube-music")?
            .map(|c| c.enabled)
            .unwrap_or(false);

        let total_found = meta.tracks.len();
        enum ResolvedEntry {
            Local(i64),
            Stream(crate::database::SavedStreamTrack),
            Skipped,
        }

        let mut resolved: Vec<Option<ResolvedEntry>> = (0..total_found).map(|_| None).collect();
        let mut pending_streaming: Vec<(
            usize,
            providers::spotify_import::SpotifyTrackMeta,
            String,
        )> = Vec::new();

        let processed_count = AtomicUsize::new(0);
        let local_count = AtomicUsize::new(0);
        let stream_count = AtomicUsize::new(0);
        let skipped_count = AtomicUsize::new(0);
        let consecutive_rate_limits = AtomicUsize::new(0);
        let rate_limited_flag = AtomicBool::new(false);

        let emit_progress = |name: &str| {
            let _ = app.emit(
                "spotify-import-progress",
                SpotifyImportProgress {
                    playlist_name: name.to_string(),
                    processed: processed_count.load(Ordering::Relaxed),
                    total: total_found,
                    matched_local: local_count.load(Ordering::Relaxed),
                    matched_streaming: stream_count.load(Ordering::Relaxed),
                    skipped: skipped_count.load(Ordering::Relaxed),
                },
            );
        };

        emit_progress(&desired_name);

        // Pass 1: fast local SQLite library matching.
        for (idx, sp_track) in meta.tracks.into_iter().enumerate() {
            let title_lo = sp_track.title.to_ascii_lowercase();
            let primary_artist = sp_track
                .artist
                .split(',')
                .next()
                .map(str::trim)
                .unwrap_or("")
                .to_string();
            let artist_lo = primary_artist.to_ascii_lowercase();

            let local_match = db.search_library(&sp_track.title, 10).ok().and_then(|res| {
                res.tracks.into_iter().find(|t| {
                    if !t.available {
                        return false;
                    }
                    let t_title = t.title.to_ascii_lowercase();
                    let title_ok = t_title == title_lo
                        || t_title.contains(&title_lo)
                        || title_lo.contains(&t_title);
                    if !title_ok {
                        return false;
                    }
                    if artist_lo.is_empty() {
                        return true;
                    }
                    t.artist
                        .as_deref()
                        .map(|a| {
                            let a_lo = a.to_ascii_lowercase();
                            a_lo.contains(&artist_lo) || artist_lo.contains(&a_lo)
                        })
                        .unwrap_or(false)
                })
            });

            if let Some(local) = local_match {
                resolved[idx] = Some(ResolvedEntry::Local(local.id));
                local_count.fetch_add(1, Ordering::Relaxed);
                processed_count.fetch_add(1, Ordering::Relaxed);
            } else if yt_enabled {
                pending_streaming.push((idx, sp_track, primary_artist));
            } else {
                resolved[idx] = Some(ResolvedEntry::Skipped);
                skipped_count.fetch_add(1, Ordering::Relaxed);
                processed_count.fetch_add(1, Ordering::Relaxed);
            }
        }

        emit_progress(&desired_name);

        // Pass 2: gentle 2-worker streaming metadata lookup with polite pacing & 403/429 backoff.
        if !pending_streaming.is_empty() {
            let next_job = AtomicUsize::new(0);
            let stream_results: Mutex<Vec<(usize, ResolvedEntry)>> =
                Mutex::new(Vec::with_capacity(pending_streaming.len()));
            let worker_count = pending_streaming.len().min(2);
            let playlist_name_ref = desired_name.as_str();

            std::thread::scope(|scope| {
                for worker_idx in 0..worker_count {
                    let pending_ref = &pending_streaming;
                    let next_job_ref = &next_job;
                    let stream_results_ref = &stream_results;
                    let processed_ref = &processed_count;
                    let local_ref = &local_count;
                    let stream_ref = &stream_count;
                    let skipped_ref = &skipped_count;
                    let rate_limits_ref = &consecutive_rate_limits;
                    let rate_limited_ref = &rate_limited_flag;
                    let app_ref = &app;

                    scope.spawn(move || {
                        let sugg_client = providers::innertube::client::InnerTubeClient::new(
                            providers::innertube::ClientType::WebRemix,
                        )
                        .ok();
                        if worker_idx > 0 {
                            std::thread::sleep(std::time::Duration::from_millis(120));
                        }
                        loop {
                            if rate_limited_ref.load(Ordering::Relaxed) {
                                break;
                            }
                            let job = next_job_ref.fetch_add(1, Ordering::Relaxed);
                            let Some((orig_idx, sp_track, primary_artist)) = pending_ref.get(job)
                            else {
                                break;
                            };

                            if job >= worker_count {
                                std::thread::sleep(std::time::Duration::from_millis(180));
                            }

                            let query = if primary_artist.is_empty() {
                                sp_track.title.clone()
                            } else {
                                format!("{} {}", sp_track.title, primary_artist)
                            };

                            // Try `/music/get_search_suggestions` first (separate quota from `/search`)
                            // so importing 100-song playlists uses far fewer `/search` requests.
                            let sugg_hit = sugg_client
                                .as_ref()
                                .and_then(|c| c.get_search_suggestions(&query).ok())
                                .and_then(|s| {
                                    s.items.into_iter().find(|it| {
                                        it.item_type == providers::innertube::ShelfItemType::Track
                                            && providers::valid_video_id(&it.id)
                                    })
                                });

                            let entry = if let Some(hit) = sugg_hit {
                                let artwork = hit
                                    .artwork_url
                                    .as_deref()
                                    .and_then(providers::validate_artwork_url);
                                let saved = crate::database::SavedStreamTrack {
                                    id: stream_id("youtube-music", &hit.id),
                                    provider: "youtube-music".to_string(),
                                    external_id: hit.id,
                                    title: hit.title,
                                    artist: (!sp_track.artist.is_empty())
                                        .then_some(sp_track.artist.clone())
                                        .or(hit.subtitle),
                                    album: None,
                                    duration_ms: sp_track.duration_ms,
                                    thumbnail_url: artwork,
                                };
                                stream_ref.fetch_add(1, Ordering::Relaxed);
                                ResolvedEntry::Stream(saved)
                            } else {
                                let mut search_res = providers::youtube_music::search(&query, 3);
                                // On transient 403/429, back off politely and retry once.
                                if let Err(ref err) = search_res
                                    && (err.message.contains("403")
                                        || err.message.contains("429")
                                        || err.message.contains("blocked"))
                                {
                                    std::thread::sleep(std::time::Duration::from_millis(1_600));
                                    search_res = providers::youtube_music::search(&query, 3);
                                }

                                match search_res {
                                    Ok(results) => {
                                        rate_limits_ref.store(0, Ordering::Relaxed);
                                        if let Some(found) = results.into_iter().next() {
                                            let artwork = found
                                                .thumbnail_url
                                                .as_deref()
                                                .and_then(providers::validate_artwork_url);
                                            let saved = crate::database::SavedStreamTrack {
                                                id: stream_id("youtube-music", &found.id),
                                                provider: "youtube-music".to_string(),
                                                external_id: found.id,
                                                title: found.title,
                                                artist: found.artist.or_else(|| {
                                                    (!sp_track.artist.is_empty())
                                                        .then_some(sp_track.artist.clone())
                                                }),
                                                album: found.album,
                                                duration_ms: found
                                                    .duration_ms
                                                    .or(sp_track.duration_ms),
                                                thumbnail_url: artwork,
                                            };
                                            stream_ref.fetch_add(1, Ordering::Relaxed);
                                            ResolvedEntry::Stream(saved)
                                        } else {
                                            skipped_ref.fetch_add(1, Ordering::Relaxed);
                                            ResolvedEntry::Skipped
                                        }
                                    }
                                    Err(err) => {
                                        let is_rate_limit = err.message.contains("403")
                                            || err.message.contains("429")
                                            || err.message.contains("blocked");
                                        if is_rate_limit
                                            && rate_limits_ref.fetch_add(1, Ordering::Relaxed) + 1
                                                >= 3
                                        {
                                            rate_limited_ref.store(true, Ordering::Relaxed);
                                        }
                                        skipped_ref.fetch_add(1, Ordering::Relaxed);
                                        ResolvedEntry::Skipped
                                    }
                                }
                            };

                            let done = processed_ref.fetch_add(1, Ordering::Relaxed) + 1;
                            if let Ok(mut guard) = stream_results_ref.lock() {
                                guard.push((*orig_idx, entry));
                            }
                            let _ = app_ref.emit(
                                "spotify-import-progress",
                                SpotifyImportProgress {
                                    playlist_name: playlist_name_ref.to_string(),
                                    processed: done,
                                    total: total_found,
                                    matched_local: local_ref.load(Ordering::Relaxed),
                                    matched_streaming: stream_ref.load(Ordering::Relaxed),
                                    skipped: skipped_ref.load(Ordering::Relaxed),
                                },
                            );
                        }
                    });
                }
            });

            if let Ok(mut results) = stream_results.into_inner() {
                for (orig_idx, entry) in results.drain(..) {
                    resolved[orig_idx] = Some(entry);
                }
            }
        }

        let hit_rate_limit = rate_limited_flag.load(Ordering::Relaxed);
        let any_matched = resolved.iter().any(|slot| {
            matches!(
                slot,
                Some(ResolvedEntry::Local(_)) | Some(ResolvedEntry::Stream(_))
            )
        });

        // Never leave an empty 0-song playlist behind if nothing matched.
        if !any_matched {
            if hit_rate_limit {
                return Err(AppError::new(
                    ErrorCode::ProviderError,
                    "YouTube Music temporarily rate-limited search (HTTP 403/429). Wait a minute and try importing again.",
                ));
            }
            return Err(AppError::new(
                ErrorCode::ProviderError,
                if yt_enabled {
                    "No tracks from this Spotify playlist could be matched right now."
                } else {
                    "No matching tracks found in your local library. Enable YouTube Music above to match streaming tracks too."
                },
            ));
        }

        // Pass 3: create the playlist and insert tracks in exact original Spotify order.
        let playlist = db.create_playlist(&desired_name)?;
        let mut matched_local = 0usize;
        let mut matched_streaming = 0usize;
        let mut skipped = 0usize;

        for slot in resolved {
            match slot {
                Some(ResolvedEntry::Local(track_id))
                    if db.add_track_to_playlist(playlist.id, track_id).is_ok() =>
                {
                    matched_local += 1;
                }
                Some(ResolvedEntry::Stream(saved))
                    if db.add_stream_track_to_playlist(playlist.id, &saved).is_ok() =>
                {
                    matched_streaming += 1;
                }
                _ => {
                    skipped += 1;
                }
            }
        }

        Ok(SpotifyImportResult {
            playlist_id: playlist.id,
            playlist_name: playlist.name,
            total_found,
            matched_local,
            matched_streaming,
            skipped,
            rate_limited: hit_rate_limit,
        })
    })
    .await
    .map_err(|_| AppError::new(ErrorCode::ProviderError, "Spotify import task failed"))?
}

/// Opens an external link in the default browser. Only YouTube Music watch links
/// are accepted, so no arbitrary URL can be opened from the frontend.
#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), AppError> {
    validate_external_url(&url)?;
    open::that_detached(&url).map_err(|e| {
        AppError::new(
            ErrorCode::ProviderError,
            format!("Could not open the link: {e}"),
        )
    })
}

/// Provider config as shown to the frontend; the credential itself never leaves the backend.
fn provider_config_view(
    db: &Database,
    provider: &str,
) -> Result<Option<ProviderConfigView>, AppError> {
    let Some(config) = db.provider_config(provider)? else {
        return Ok(None);
    };
    let has_secret = secrets::get_secret(provider)?.is_some();
    Ok(Some(ProviderConfigView {
        provider: config.provider,
        base_url: config.base_url,
        username: config.username,
        has_secret,
        enabled: config.enabled,
    }))
}

/// Only `https://music.youtube.com/watch?v=<valid id>` links may be opened externally.
fn validate_external_url(url: &str) -> Result<(), AppError> {
    const REASON: &str = "Only YouTube Music links can be opened";
    let parsed = reqwest::Url::parse(url)
        .map_err(|_| AppError::new(ErrorCode::ProviderUnsupported, REASON))?;
    if parsed.scheme() != "https"
        || parsed.host_str() != Some("music.youtube.com")
        || parsed.path() != "/watch"
    {
        return Err(AppError::new(ErrorCode::ProviderUnsupported, REASON));
    }
    let mut params = parsed.query_pairs();
    let Some((key, value)) = params.next() else {
        return Err(AppError::new(ErrorCode::ProviderUnsupported, REASON));
    };
    if key != "v" || !providers::valid_video_id(&value) || params.next().is_some() {
        return Err(AppError::new(ErrorCode::ProviderUnsupported, REASON));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_ids_are_negative_stable_and_distinct() {
        let a = stream_id("youtube-music", "dQw4w9WgXcQ");
        let b = stream_id("youtube-music", "dQw4w9WgXcQ");
        let c = stream_id("youtube-music", "other-id");
        assert!(a < 0 && b < 0 && c < 0);
        assert_eq!(a, b, "same provider:track must map to the same id");
        assert_ne!(a, c, "different tracks must not collide");
    }

    #[test]
    fn artwork_validation_accepts_https_and_rejects_the_rest() {
        assert_eq!(
            providers::validate_artwork_url("https://lh3.googleusercontent.com/a"),
            Some("https://lh3.googleusercontent.com/a".to_string())
        );
        assert_eq!(
            providers::validate_artwork_url("http://lh3.googleusercontent.com/a"),
            None
        );
        assert_eq!(providers::validate_artwork_url("not a url"), None);
        let long = format!("https://x.io/{}", "a".repeat(2048));
        assert_eq!(providers::validate_artwork_url(&long), None);
    }

    #[test]
    fn folder_validation_rejects_empty_missing_and_files() {
        assert_eq!(
            validate_music_folder("   ").unwrap_err().code,
            ErrorCode::InvalidFolder
        );
        assert_eq!(
            validate_music_folder("C:\\definitely-missing-spot-folder")
                .unwrap_err()
                .code,
            ErrorCode::InvalidFolder
        );
        let file =
            std::env::temp_dir().join(format!("spot-folder-check-{}.txt", std::process::id()));
        std::fs::write(&file, b"x").unwrap();
        assert_eq!(
            validate_music_folder(file.to_str().unwrap())
                .unwrap_err()
                .code,
            ErrorCode::InvalidFolder
        );
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn folder_validation_normalizes_existing_directory() {
        let dir = std::env::temp_dir();
        let normalized = validate_music_folder(dir.to_str().unwrap()).unwrap();
        assert!(!normalized.starts_with(r"\\?\"), "got {normalized}");
        assert!(Path::new(&normalized).is_dir());
    }

    #[test]
    fn normalize_folder_strips_verbatim_prefixes() {
        assert_eq!(
            normalize_folder(Path::new(r"\\?\C:\Music")).unwrap(),
            r"C:\Music"
        );
        assert_eq!(
            normalize_folder(Path::new(r"\\?\UNC\server\share")).unwrap(),
            r"\\server\share"
        );
        assert_eq!(
            normalize_folder(Path::new(r"C:\Music")).unwrap(),
            r"C:\Music"
        );
    }

    #[test]
    fn artwork_dto_serializes_with_frontend_contract_keys() {
        let dto = TrackArtwork {
            mime: "image/jpeg".into(),
            data_base64: "AQID".into(),
        };
        let value = serde_json::to_value(dto).unwrap();
        assert_eq!(value["mime"], "image/jpeg");
        assert_eq!(value["dataBase64"], "AQID");
    }

    #[test]
    fn open_external_url_accepts_only_youtube_music_watch_links() {
        // Exactly one `v` param with a valid id, https + music.youtube.com + /watch.
        assert!(validate_external_url("https://music.youtube.com/watch?v=dQw4w9WgXcQ").is_ok());

        for bad in [
            "http://music.youtube.com/watch?v=x",
            "https://evil.com/watch?v=x",
            "https://music.youtube.com/watch?v=x&t=1",
            "https://music.youtube.com/watch?v=bad%20id",
            "https://music.youtube.com/playlist?list=1",
            "https://music.youtube.com/watch",
            "https://music.youtube.com/watch?v=",
            "not a url",
            "",
        ] {
            let err = validate_external_url(bad).unwrap_err();
            assert_eq!(err.code, ErrorCode::ProviderUnsupported, "input: {bad}");
        }
    }

    #[test]
    fn provider_config_view_reports_secret_presence() {
        let db = Database::in_memory().unwrap();
        db.save_provider_config("navidrome", Some("http://n"), Some("me"), true)
            .unwrap();
        let view = provider_config_view(&db, "navidrome").unwrap().unwrap();
        assert_eq!(view.provider, "navidrome");
        assert_eq!(view.base_url.as_deref(), Some("http://n"));
        assert!(view.enabled);
        // No keyring secret was stored by this test, so `has_secret` must be false.
        assert!(!view.has_secret);

        // Unknown provider → no view, no error from the helper itself.
        assert!(provider_config_view(&db, "nope").unwrap().is_none());
    }

    #[test]
    fn restored_queue_drops_missing_ids_and_remaps_index() {
        let playable =
            |ids: &[i64]| -> std::collections::HashSet<i64> { ids.iter().copied().collect() };
        // Saved: [10, 11, 12], index 2 (12). 12 vanished → index moves to the last survivor (11).
        let (ids, index) = remap_restored_queue(&[10, 11, 12], Some(2), &playable(&[10, 11]));
        assert_eq!(ids, vec![10, 11]);
        assert_eq!(index, Some(1));
        // Saved index 1 (11) vanished → index falls back to 10 at position 0.
        let (ids, index) = remap_restored_queue(&[10, 11, 12], Some(1), &playable(&[10, 12]));
        assert_eq!(ids, vec![10, 12]);
        assert_eq!(index, Some(0));
        // Nothing playable → empty queue/idle.
        assert_eq!(
            remap_restored_queue(&[10], Some(0), &playable(&[])),
            (vec![], None)
        );
        // Missing saved index behaves like 0.
        let (ids, index) = remap_restored_queue(&[5, 6], None, &playable(&[5, 6]));
        assert_eq!((ids, index), (vec![5, 6], Some(0)));
    }
}
