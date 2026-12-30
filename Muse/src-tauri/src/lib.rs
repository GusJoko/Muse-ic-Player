//! SPOT backend entry point. Modules are added per milestone (see MILESTONES.md).

mod audio;
mod commands;
mod commands_impl;
use commands::innertube::{
    InnerTubeState, innertube_browse_artist, innertube_browse_collection, innertube_browse_mood,
    innertube_get_home, innertube_get_stream_url, innertube_load_continuation, innertube_search,
    innertube_search_suggestions, innertube_set_cookies,
};
mod database;
mod error;
mod library;
mod lyrics;
mod persistence;
mod providers;
mod ranking;
mod state;
mod webview_data;
mod windows;

use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use crate::audio::{AudioEngine, AudioEvent};
use crate::database::Database;
use crate::error::{AppError, ErrorCode};
use crate::library::LibraryScanner;

/// Ask DWM for rounded corners and no border. DWM clips the whole window,
/// including the native Acrylic backdrop, to the rounded shape.
#[cfg(target_os = "windows")]
fn apply_window_corners(window: &WebviewWindow) {
    use core::ffi::c_void;

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: isize,
            attribute: u32,
            value: *const c_void,
            size: u32,
        ) -> i32;
    }

    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWCP_ROUND: i32 = 2;
    const DWMWA_COLOR_NONE: u32 = 0xffff_fffe;

    let hwnd = match window.hwnd() {
        Ok(hwnd) => hwnd.0 as isize,
        Err(error) => {
            eprintln!("window handle unavailable, corners stay square: {error}");
            return;
        }
    };

    // SAFETY: `hwnd` belongs to this process's live Tauri window and each pointer
    // references a stack value matching the attribute's documented 4-byte size.
    unsafe {
        let corner = DWMWCP_ROUND;
        let corner_result = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const corner).cast::<c_void>(),
            std::mem::size_of::<i32>() as u32,
        );
        if corner_result < 0 {
            eprintln!(
                "DWM corner rounding unavailable (0x{corner_result:08X}); corners stay square"
            );
        }

        let border = DWMWA_COLOR_NONE;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&raw const border).cast::<c_void>(),
            std::mem::size_of::<u32>() as u32,
        );
    }
}

#[cfg(not(target_os = "windows"))]
fn apply_window_corners(_window: &WebviewWindow) {}

fn emit_event(app: &AppHandle, event: AudioEvent) {
    let result = match event {
        AudioEvent::State(state) => app.emit("playback-state-changed", state),
        AudioEvent::Position(position) => app.emit("playback-position", position),
        AudioEvent::Error(error) => app.emit("playback-error", error),
    };
    if let Err(error) = result {
        eprintln!("failed to emit playback event: {error}");
    }
}

fn open_database(app: &AppHandle) -> Result<Database, AppError> {
    let dir = app.path().app_data_dir().map_err(|error| {
        AppError::new(
            ErrorCode::DatabaseError,
            format!("Cannot resolve app data folder: {error}"),
        )
    })?;
    std::fs::create_dir_all(&dir).map_err(|error| {
        AppError::new(
            ErrorCode::DatabaseError,
            format!("Cannot create app data folder: {error}"),
        )
    })?;
    Database::open(&dir.join("spot.db"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // The WebView2 browser process runs at Low integrity level and cannot
    // create its data directory in Medium-integrity locations, so prepare the
    // directory (with a matching label) before any window is created.
    // Also strip unused Edge background features to trim WebView2 RAM footprint.
    #[cfg(target_os = "windows")]
    {
        let dir = std::env::var_os("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .map(|base| base.join("com.spot.player").join("EBWebView"));
        if let Some(dir) = dir {
            webview_data::prepare_webview_data_dir(&dir);
        }
        let extra_flags = "--disable-features=msSmartScreenProtection,msWebOOUI,msPdfOOUI,Translate --disable-background-networking --disable-component-update --disable-domain-reliability --disable-sync --js-flags=--max-old-space-size=192";
        let merged = match std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS") {
            Ok(existing) if !existing.trim().is_empty() => format!("{existing} {extra_flags}"),
            _ => extra_flags.to_string(),
        };
        // SAFETY: Called once at process startup before spawning background threads or WebView2.
        unsafe {
            std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", merged);
        }
    }

    tauri::Builder::default()
        .manage(InnerTubeState {
            client: std::sync::Arc::new(std::sync::Mutex::new(None)),
        })
        .manage(LibraryScanner::new())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let database = Arc::new(open_database(&handle)?);
            // Manage DB immediately so commands invoked while the window boots
            // don't race against persistence/audio startup.
            app.manage(Arc::clone(&database));
            let similar_db = Arc::clone(&database);
            let smart_db = Arc::clone(&database);
            let stream_db = Arc::clone(&database);
            // Hydrate in-memory Like/Completed/Skip affinities from SQLite on boot.
            if let Ok((by_id, by_key)) = database.load_affinities() {
                ranking::global_affinities().replace_all(by_id, by_key);
            }

            // Recent completed seeds (last 3 tracks) for multi-seed & decay radio recommendations.
            let recent_seeds: Arc<std::sync::Mutex<std::collections::VecDeque<crate::state::QueueItem>>> =
                Arc::new(std::sync::Mutex::new(std::collections::VecDeque::with_capacity(4)));
            let seeds_for_history = Arc::clone(&recent_seeds);
            let seeds_for_similar = Arc::clone(&recent_seeds);

            enum HistoryMsg {
                State(crate::state::PlaybackState),
                Position(crate::state::PlaybackPosition),
            }

            let history_db = Arc::clone(&database);
            let history_handle = handle.clone();
            let (history_tx, history_rx) =
                std::sync::mpsc::sync_channel::<HistoryMsg>(64);
            let _ = std::thread::Builder::new()
                .name("spot-history".into())
                .spawn(move || {
                    struct ActiveSession {
                        event_id: i64,
                        track_key: String,
                        item: crate::state::QueueItem,
                        listened_ms: u64,
                        flushed_ms: u64,
                        last_pos_ms: u64,
                        max_pos_ms: u64,
                        duration_ms: u64,
                        event_type: &'static str,
                        completed_recorded: bool,
                    }

                    let mark_completed = |session: &mut ActiveSession,
                                          seeds: &Arc<std::sync::Mutex<std::collections::VecDeque<crate::state::QueueItem>>>| {
                        if session.completed_recorded {
                            return;
                        }
                        session.completed_recorded = true;
                        ranking::global_affinities().record_completed(
                            session.item.id,
                            &session.item.title,
                            session.item.artist.as_deref(),
                        );
                        if let Ok(mut guard) = seeds.lock() {
                            let new_key = ranking::normalize_semantic_key(
                                &session.item.title,
                                session.item.artist.as_deref(),
                            );
                            guard.retain(|q| {
                                ranking::normalize_semantic_key(&q.title, q.artist.as_deref())
                                    != new_key
                            });
                            guard.push_front(session.item.clone());
                            while guard.len() > 3 {
                                guard.pop_back();
                            }
                        }
                    };

                    let flush_session = |session: &mut ActiveSession,
                                         is_final: bool,
                                         db: &Arc<Database>,
                                         app: &AppHandle,
                                         seeds: &Arc<std::sync::Mutex<std::collections::VecDeque<crate::state::QueueItem>>>| {
                        let effective_ms = session
                            .listened_ms
                            .max(session.max_pos_ms.min(session.listened_ms + 2_000));
                        let dur = session.duration_ms.max(session.item.duration_ms.unwrap_or(0));
                        let completed = (dur > 0
                            && (effective_ms * 100 >= dur * 75
                                || (session.max_pos_ms * 100 >= dur * 85 && effective_ms >= 20_000)))
                            || effective_ms >= 90_000;
                        let next_type = if completed {
                            "completed"
                        } else if is_final && effective_ms < 15_000 {
                            "skip"
                        } else {
                            "play"
                        };

                        let delta_ms = effective_ms.saturating_sub(session.flushed_ms);
                        if delta_ms == 0 && next_type == session.event_type {
                            return;
                        }
                        let prev_type = session.event_type;
                        if db
                            .update_listening_event(
                                session.event_id,
                                &session.track_key,
                                delta_ms,
                                effective_ms,
                                (dur > 0).then_some(dur),
                                prev_type,
                                next_type,
                            )
                            .is_ok()
                        {
                            session.flushed_ms = effective_ms;
                            session.event_type = next_type;
                            if next_type == "completed" {
                                mark_completed(session, seeds);
                            } else if is_final && next_type == "skip" && prev_type != "skip" {
                                ranking::global_affinities().record_skip(
                                    session.item.id,
                                    &session.item.title,
                                    session.item.artist.as_deref(),
                                    crate::database::now_ms(),
                                );
                            }
                            let _ = app.emit("listening-stats-changed", ());
                        }
                    };

                    let mut active: Option<ActiveSession> = None;
                    let mut last_recent_id: i64 = 0;

                    while let Ok(msg) = history_rx.recv() {
                        match msg {
                            HistoryMsg::State(state) => {
                                let current_item = state
                                    .queue_index
                                    .and_then(|idx| state.queue.get(idx))
                                    .cloned();
                                let cur_id = state.track_id.unwrap_or(0);

                                // Finalize previous session whenever track changes or playback stops.
                                if let Some(prev) = active.as_ref()
                                    && (state.status == crate::state::PlaybackStatus::Idle
                                        || cur_id == 0
                                        || prev.item.id != cur_id)
                                    && let Some(mut finished) = active.take()
                                {
                                    flush_session(
                                        &mut finished,
                                        true,
                                        &history_db,
                                        &history_handle,
                                        &seeds_for_history,
                                    );
                                }

                                // Also flush live duration immediately when paused.
                                if state.status == crate::state::PlaybackStatus::Paused
                                    && let Some(sess) = active.as_mut()
                                {
                                    flush_session(
                                        sess,
                                        false,
                                        &history_db,
                                        &history_handle,
                                        &seeds_for_history,
                                    );
                                }

                                if state.status == crate::state::PlaybackStatus::Playing
                                    && cur_id != 0
                                    && let Some(item) = current_item
                                {
                                    if active.is_none() {
                                        let (provider, external_id) = match &item.provider_ref {
                                            Some((p, ext)) => (Some(p.clone()), Some(ext.clone())),
                                            None => (None, None),
                                        };
                                        let dur = state
                                            .duration_ms
                                            .max(item.duration_ms.unwrap_or(0));
                                        if let Ok((event_id, track_key)) =
                                            history_db.start_listening_event(
                                                &crate::database::ListeningEventInput {
                                                    track_id: item.id,
                                                    provider,
                                                    external_id,
                                                    title: item.title.clone(),
                                                    artist: item.artist.clone(),
                                                    album: item.album.clone(),
                                                    thumbnail_url: item.thumbnail_url.clone(),
                                                    listened_ms: 0,
                                                    duration_ms: (dur > 0).then_some(dur),
                                                    event_type: "play",
                                                },
                                            )
                                        {
                                            active = Some(ActiveSession {
                                                event_id,
                                                track_key,
                                                item: item.clone(),
                                                listened_ms: 0,
                                                flushed_ms: 0,
                                                last_pos_ms: state.position_ms,
                                                max_pos_ms: state.position_ms,
                                                duration_ms: dur,
                                                event_type: "play",
                                                completed_recorded: false,
                                            });
                                            let _ = history_handle
                                                .emit("listening-stats-changed", ());
                                        }
                                    } else if let Some(sess) = active.as_mut()
                                        && state.duration_ms > 0
                                    {
                                        sess.duration_ms = state.duration_ms;
                                    }

                                    if last_recent_id != cur_id {
                                        last_recent_id = cur_id;
                                        let res = if item.id > 0 {
                                            history_db.record_recently_played_local(item.id)
                                        } else if let Some((provider, external_id)) = item.provider_ref {
                                            history_db.record_recently_played_stream(
                                                &crate::database::SavedStreamTrack {
                                                    id: item.id,
                                                    provider,
                                                    external_id,
                                                    title: item.title,
                                                    artist: item.artist,
                                                    album: item.album,
                                                    duration_ms: item.duration_ms,
                                                    thumbnail_url: item.thumbnail_url,
                                                },
                                            )
                                        } else {
                                            continue;
                                        };
                                        if res.is_ok() {
                                            let _ = history_handle.emit("recently-played-changed", ());
                                        }
                                    }
                                }
                            }
                            HistoryMsg::Position(pos) => {
                                if let Some(sess) = active.as_mut()
                                    && pos.track_id == Some(sess.item.id)
                                {
                                    if pos.duration_ms > 0 {
                                        sess.duration_ms = pos.duration_ms;
                                    }
                                    // Accumulate natural playback deltas (ignore large manual seeks).
                                    if pos.position_ms > sess.last_pos_ms {
                                        let delta = pos.position_ms - sess.last_pos_ms;
                                        if delta <= 2_500 {
                                            sess.listened_ms = sess.listened_ms.saturating_add(delta);
                                        }
                                    }
                                    sess.last_pos_ms = pos.position_ms;
                                    if pos.position_ms > sess.max_pos_ms {
                                        sess.max_pos_ms = pos.position_ms;
                                    }
                                    // Flush live stats every 10 seconds so /stats stays real-time.
                                    if sess.listened_ms.saturating_sub(sess.flushed_ms) >= 10_000 {
                                        flush_session(
                                            sess,
                                            false,
                                            &history_db,
                                            &history_handle,
                                            &seeds_for_history,
                                        );
                                    }
                                }
                            }
                        }
                    }
                });
            let discord_rpc = windows::discord::DiscordRpcHandle::spawn();
            let discord_for_events = discord_rpc.clone();
            let island_slot: Arc<std::sync::OnceLock<windows::island::IslandHandle>> =
                Arc::new(std::sync::OnceLock::new());
            let island_events = Arc::clone(&island_slot);
            let persist = persistence::spawn(Arc::clone(&database)).ok();
            // SMTC/tray consume playback snapshots on their own thread (M9).
            let (media_tx, media_rx) = std::sync::mpsc::channel::<crate::state::PlaybackState>();
            let engine = AudioEngine::spawn(
                {
                    let handle = handle.clone();
                    move |event| {
                        match &event {
                            AudioEvent::State(state) => {
                                let _ = media_tx.send(state.clone());
                                discord_for_events.on_playback_state(state.clone());
                                if let Some(island) = island_events.get() {
                                    island.on_playback_state(state.clone());
                                }
                                let _ = history_tx.try_send(HistoryMsg::State(state.clone()));
                            }
                            AudioEvent::Position(pos) => {
                                if let Some(island) = island_events.get() {
                                    island.on_playback_position(pos.clone());
                                }
                                let _ = history_tx.try_send(HistoryMsg::Position(pos.clone()));
                            }
                            AudioEvent::Error(_) => {}
                        }
                        emit_event(&handle, event)
                    }
                },
                persist,
                // Multi-seed & decay autoplay recommendations:
                // Blends the active track (weight 1.0) with up to 2 recently completed tracks
                // (weights 0.6 & 0.35), applies semantic (title+artist) deduplication,
                // personal Like/Completed/Skip affinities, and artist/album diversity rules.
                Some(Arc::new(move |item: &crate::state::QueueItem, tx: std::sync::mpsc::Sender<crate::audio::AudioCommand>| {
                    let db = Arc::clone(&similar_db);
                    let item = item.clone();
                    let extra_seeds: Vec<crate::state::QueueItem> = seeds_for_similar
                        .lock()
                        .map(|g| {
                            let cur_key = ranking::normalize_semantic_key(
                                &item.title,
                                item.artist.as_deref(),
                            );
                            g.iter()
                                .filter(|s| {
                                    s.id != item.id
                                        && ranking::normalize_semantic_key(&s.title, s.artist.as_deref())
                                            != cur_key
                                })
                                .take(2)
                                .cloned()
                                .collect()
                        })
                        .unwrap_or_default();

                    std::thread::spawn(move || {
                        let seed_id = item.id;
                        let mut exclude_keys = std::collections::HashSet::new();
                        let cur_key =
                            ranking::normalize_semantic_key(&item.title, item.artist.as_deref());
                        if !cur_key.is_empty() {
                            exclude_keys.insert(cur_key);
                        }
                        for s in &extra_seeds {
                            let k = ranking::normalize_semantic_key(&s.title, s.artist.as_deref());
                            if !k.is_empty() {
                                exclude_keys.insert(k);
                            }
                        }

                        let mut pools: Vec<ranking::RecommendationPool<crate::state::QueueItem>> =
                            Vec::new();

                        // 1) Local tracks matching primary seed (if current track is local).
                        if item.provider_ref.is_none()
                            && let Ok(page) = db.list_tracks_sorted(
                                None,
                                crate::database::TrackSort::Title,
                                200,
                                0,
                            )
                        {
                            let seed_artist = ranking::normalize_artist(item.artist.as_deref());
                            let seed_album = item
                                .album
                                .as_deref()
                                .map(ranking::normalize_title)
                                .unwrap_or_default();
                            let mut scored: Vec<(u32, crate::state::QueueItem)> = page
                                .tracks
                                .into_iter()
                                .filter(|t| t.available && t.id != seed_id)
                                .filter_map(|t| {
                                    let mut score = 0u32;
                                    if !seed_artist.is_empty()
                                        && ranking::normalize_artist(t.artist.as_deref())
                                            == seed_artist
                                    {
                                        score += 50;
                                    }
                                    if !seed_album.is_empty()
                                        && t.album
                                            .as_deref()
                                            .map(ranking::normalize_title)
                                            .as_deref()
                                            == Some(seed_album.as_str())
                                    {
                                        score += 25;
                                    }
                                    (score > 0).then_some((
                                        score,
                                        crate::state::QueueItem {
                                            id: t.id,
                                            title: t.title,
                                            artist: t.artist,
                                            duration_ms: t.duration_ms,
                                            path: t.path,
                                            stream_url: None,
                                            provider_ref: None,
                                            album: t.album,
                                            thumbnail_url: t.thumbnail_url,
                                            recommended: false,
                                        },
                                    ))
                                })
                                .collect();
                            scored.sort_by_key(|a| std::cmp::Reverse(a.0));
                            let local_pool: Vec<_> = scored
                                .into_iter()
                                .take(8)
                                .map(|(_, q)| {
                                    let id = q.id;
                                    let title = q.title.clone();
                                    let artist = q.artist.clone();
                                    let album = q.album.clone();
                                    (q, id, title, artist, album)
                                })
                                .collect();
                            if !local_pool.is_empty() {
                                pools.push((1.0, local_pool));
                            }
                        }

                        // 2) Vibe-aware streaming radio:
                        //    Always fetch the active track's radio first (weight 1.0, up to 14).
                        //    Only blend recently completed extra seeds (weights 0.45 & 0.30) when
                        //    they share the active track's script family AND either overlap with
                        //    the active radio's artists (proving same musical neighborhood) or
                        //    when the primary seed returned too few tracks (< 6).
                        let active_script =
                            ranking::track_script_family(&item.title, item.artist.as_deref());
                        let active_artist = ranking::normalize_artist(item.artist.as_deref());

                        let (primary_provider, primary_ref_id) = item
                            .provider_ref
                            .clone()
                            .unwrap_or_else(|| ("youtube-music".to_string(), String::new()));
                        let primary_candidates = crate::providers::similar_tracks(
                            &db,
                            &primary_provider,
                            &primary_ref_id,
                            item.artist.as_deref(),
                            &item.title,
                            14,
                        )
                        .unwrap_or_default();

                        let mut primary_artists: std::collections::HashSet<String> =
                            std::collections::HashSet::new();
                        if !active_artist.is_empty() {
                            primary_artists.insert(active_artist);
                        }
                        if !primary_candidates.is_empty() {
                            let pool: Vec<_> = primary_candidates
                                .iter()
                                .map(|t| {
                                    let q = crate::commands_impl::lazy_provider_item(
                                        &primary_provider,
                                        t,
                                    );
                                    let a = ranking::normalize_artist(q.artist.as_deref());
                                    if !a.is_empty() {
                                        primary_artists.insert(a);
                                    }
                                    let id = q.id;
                                    let title = q.title.clone();
                                    let artist = q.artist.clone();
                                    let album = q.album.clone();
                                    (q, id, title, artist, album)
                                })
                                .collect();
                            pools.push((1.0, pool));
                        }

                        let primary_count = primary_candidates.len();
                        let extra_weights = [(0.45f32, 6usize), (0.30, 4)];
                        for (seed_item, (decay_weight, fetch_limit)) in
                            extra_seeds.iter().zip(extra_weights)
                        {
                            let seed_script = ranking::track_script_family(
                                &seed_item.title,
                                seed_item.artist.as_deref(),
                            );
                            if !ranking::scripts_compatible(active_script, seed_script) {
                                continue;
                            }
                            let seed_artist_norm =
                                ranking::normalize_artist(seed_item.artist.as_deref());
                            let in_neighborhood = !seed_artist_norm.is_empty()
                                && primary_artists.contains(&seed_artist_norm);
                            if primary_count >= 6 && !in_neighborhood {
                                continue;
                            }

                            let (provider, ref_id) = seed_item
                                .provider_ref
                                .clone()
                                .unwrap_or_else(|| ("youtube-music".to_string(), String::new()));
                            let candidates = crate::providers::similar_tracks(
                                &db,
                                &provider,
                                &ref_id,
                                seed_item.artist.as_deref(),
                                &seed_item.title,
                                fetch_limit,
                            )
                            .unwrap_or_default();
                            if !candidates.is_empty() {
                                let pool: Vec<_> = candidates
                                    .iter()
                                    .map(|t| {
                                        let q =
                                            crate::commands_impl::lazy_provider_item(&provider, t);
                                        let id = q.id;
                                        let title = q.title.clone();
                                        let artist = q.artist.clone();
                                        let album = q.album.clone();
                                        (q, id, title, artist, album)
                                    })
                                    .collect();
                                pools.push((decay_weight, pool));
                            }
                        }

                        let blended = ranking::blend_and_diversify_recommendations(
                            pools,
                            &exclude_keys,
                            item.artist.as_deref(),
                            12,
                        );
                        if !blended.is_empty() {
                            let _ = tx.send(crate::audio::AudioCommand::AppendSimilar {
                                seed_track_id: Some(seed_id),
                                items: blended,
                            });
                        }
                    });
                }) as crate::audio::SimilarResolver),
                // Playlist-taste Smart Shuffle resolver (Spotify-style):
                // Samples up to 4 diverse artists/tracks across the active playlist,
                // blends local + streaming radio recommendations with Like/Skip affinities,
                // deduplicates against the full playlist, and interleaves up to 6 fresh picks.
                Some(Arc::new(
                    move |playlist_items: Vec<crate::state::QueueItem>,
                          active_index: usize,
                          generation: u64,
                          tx: std::sync::mpsc::Sender<crate::audio::AudioCommand>| {
                        let db = Arc::clone(&smart_db);
                        std::thread::spawn(move || {
                            if playlist_items.is_empty() {
                                return;
                            }
                            let mut exclude_keys = std::collections::HashSet::new();
                            let mut artist_counts: std::collections::HashMap<String, usize> =
                                std::collections::HashMap::new();
                            for it in &playlist_items {
                                let k = ranking::normalize_semantic_key(
                                    &it.title,
                                    it.artist.as_deref(),
                                );
                                if !k.is_empty() {
                                    exclude_keys.insert(k);
                                }
                                let a = ranking::normalize_artist(it.artist.as_deref());
                                if !a.is_empty() {
                                    *artist_counts.entry(a).or_insert(0) += 1;
                                }
                            }

                            let affinities = ranking::global_affinities();
                            let active = playlist_items
                                .get(active_index.min(playlist_items.len() - 1))
                                .cloned()
                                .unwrap_or_else(|| playlist_items[0].clone());

                            let mut chosen_seeds: Vec<(crate::state::QueueItem, f32)> =
                                vec![(active.clone(), 1.0)];
                            let mut used_artists = std::collections::HashSet::new();
                            let active_artist =
                                ranking::normalize_artist(active.artist.as_deref());
                            if !active_artist.is_empty() {
                                used_artists.insert(active_artist.clone());
                            }

                            // Rank remaining playlist tracks by artist frequency in the playlist + personal affinity.
                            let mut ranked: Vec<(i32, &crate::state::QueueItem)> = playlist_items
                                .iter()
                                .filter(|it| it.id != active.id)
                                .map(|it| {
                                    let a = ranking::normalize_artist(it.artist.as_deref());
                                    let freq = artist_counts.get(&a).copied().unwrap_or(1) as i32;
                                    let aff = affinities.score_delta(
                                        it.id,
                                        &it.title,
                                        it.artist.as_deref(),
                                    );
                                    (freq * 12 + aff, it)
                                })
                                .collect();
                            ranked.sort_by_key(|a| std::cmp::Reverse(a.0));

                            let weights = [0.85f32, 0.70, 0.55];
                            for (_, cand) in &ranked {
                                if chosen_seeds.len() >= 4 {
                                    break;
                                }
                                let a = ranking::normalize_artist(cand.artist.as_deref());
                                if !a.is_empty() && !used_artists.insert(a) {
                                    continue;
                                }
                                let w = weights[chosen_seeds.len() - 1];
                                chosen_seeds.push(((*cand).clone(), w));
                            }
                            if chosen_seeds.len() < 3 {
                                for (_, cand) in &ranked {
                                    if chosen_seeds.len() >= 3 {
                                        break;
                                    }
                                    if chosen_seeds.iter().any(|(s, _)| s.id == cand.id) {
                                        continue;
                                    }
                                    let w = weights[chosen_seeds.len() - 1];
                                    chosen_seeds.push(((*cand).clone(), w));
                                }
                            }

                            let mut pools: Vec<ranking::RecommendationPool<crate::state::QueueItem>> =
                                Vec::new();

                            // 1) Local library taste pool matching top artists from the playlist.
                            if let Ok(page) = db.list_tracks_sorted(
                                None,
                                crate::database::TrackSort::Title,
                                300,
                                0,
                            ) {
                                let mut scored: Vec<(i32, crate::state::QueueItem)> = page
                                    .tracks
                                    .into_iter()
                                    .filter(|t| t.available)
                                    .filter(|t| {
                                        let k = ranking::normalize_semantic_key(
                                            &t.title,
                                            t.artist.as_deref(),
                                        );
                                        !exclude_keys.contains(&k)
                                    })
                                    .filter_map(|t| {
                                        let a = ranking::normalize_artist(t.artist.as_deref());
                                        let freq =
                                            artist_counts.get(&a).copied().unwrap_or(0) as i32;
                                        if freq == 0 {
                                            return None;
                                        }
                                        let aff = affinities.score_delta(
                                            t.id,
                                            &t.title,
                                            t.artist.as_deref(),
                                        );
                                        Some((
                                            freq * 20 + aff,
                                            crate::state::QueueItem {
                                                id: t.id,
                                                title: t.title,
                                                artist: t.artist,
                                                duration_ms: t.duration_ms,
                                                path: t.path,
                                                stream_url: None,
                                                provider_ref: None,
                                                album: t.album,
                                                thumbnail_url: t.thumbnail_url,
                                                recommended: true,
                                            },
                                        ))
                                    })
                                    .collect();
                                scored.sort_by_key(|a| std::cmp::Reverse(a.0));
                                let local_pool: Vec<_> = scored
                                    .into_iter()
                                    .take(8)
                                    .map(|(_, q)| {
                                        let id = q.id;
                                        let title = q.title.clone();
                                        let artist = q.artist.clone();
                                        let album = q.album.clone();
                                        (q, id, title, artist, album)
                                    })
                                    .collect();
                                if !local_pool.is_empty() {
                                    pools.push((0.95, local_pool));
                                }
                            }

                            // 2) Streaming radio pools across diverse playlist seeds (when provider enabled).
                            for (seed_item, weight) in chosen_seeds.into_iter().take(3) {
                                let (provider, ref_id) = seed_item
                                    .provider_ref
                                    .clone()
                                    .unwrap_or_else(|| ("youtube-music".to_string(), String::new()));
                                let candidates = crate::providers::similar_tracks(
                                    &db,
                                    &provider,
                                    &ref_id,
                                    seed_item.artist.as_deref(),
                                    &seed_item.title,
                                    8,
                                )
                                .unwrap_or_default();
                                if !candidates.is_empty() {
                                    let pool: Vec<_> = candidates
                                        .iter()
                                        .map(|t| {
                                            let mut q = crate::commands_impl::lazy_provider_item(
                                                &provider, t,
                                            );
                                            q.recommended = true;
                                            let id = q.id;
                                            let title = q.title.clone();
                                            let artist = q.artist.clone();
                                            let album = q.album.clone();
                                            (q, id, title, artist, album)
                                        })
                                        .collect();
                                    pools.push((weight, pool));
                                }
                            }

                            let blended = ranking::blend_and_diversify_recommendations(
                                pools,
                                &exclude_keys,
                                active.artist.as_deref(),
                                6,
                            );
                            if !blended.is_empty() {
                                let _ = tx.send(crate::audio::AudioCommand::InjectSmartTracks {
                                    generation,
                                    items: blended,
                                });
                            }
                        });
                    },
                ) as crate::audio::SmartShuffleResolver),
                // On-demand lazy stream URL resolver: only fetches a transient audio
                // URL (plus codec/bitrate/sample-rate metadata) for the single active track.
                Some(Arc::new(move |provider: &str, track_id: &str| {
                    let info = crate::providers::stream_info(&stream_db, provider, track_id)?;
                    let url = if provider == "youtube-music" {
                        crate::providers::stream_proxy::playable_url(&info.url)?
                    } else {
                        info.url
                    };
                    Ok(crate::audio::ResolvedAudioStream {
                        url,
                        bitrate: info.bitrate,
                        sample_rate: info.sample_rate,
                        codec: info.codec,
                    })
                }) as crate::audio::StreamResolver),
            )?;
            app.manage(engine.clone());
            let native_island = windows::island::IslandHandle::spawn(
                handle.clone(),
                engine.clone(),
                Arc::clone(&database),
            );
            let _ = island_slot.set(native_island.clone());
            app.manage(native_island.clone());
            let global_hotkeys = windows::hotkeys::HotkeysHandle::spawn(
                handle.clone(),
                engine.clone(),
                Arc::clone(&database),
                native_island.clone(),
            );
            app.manage(global_hotkeys.clone());
            app.manage(discord_rpc.clone());
            app.manage(lyrics::LyricsService::spawn(
                handle.clone(),
                Arc::clone(&database),
                native_island.clone(),
            )?);
            // Restore saved playback state before the window is shown; the engine stays paused.
            commands::restore_playback(&database, app.state::<AudioEngine>().inner());
            native_island.on_playback_state(engine.state());
            windows::setup(app, engine, Arc::clone(&database), media_rx)?;
            if let Some(window) = app.get_webview_window("main") {
                apply_window_corners(&window);
                let app_handle = handle.clone();
                let island_close = native_island.clone();
                let hotkeys_close = global_hotkeys.clone();
                let discord_close = discord_rpc.clone();
                let main_win = window.clone();
                window.on_window_event(move |event| match event {
                    tauri::WindowEvent::CloseRequested { .. } => {
                        island_close.shutdown();
                        hotkeys_close.shutdown();
                        discord_close.shutdown();
                        if let Some(island) = app_handle.get_webview_window("island") {
                            let _ = island.close();
                        }
                    }
                    tauri::WindowEvent::Focused(true) => {
                        windows::tray::resume_webview(&main_win);
                    }
                    tauri::WindowEvent::Resized(size) => {
                        if (size.width == 0 && size.height == 0)
                            || main_win.is_minimized().unwrap_or(false)
                        {
                            windows::tray::suspend_webview(&main_win);
                        } else if main_win.is_visible().unwrap_or(false) {
                            windows::tray::resume_webview(&main_win);
                        }
                    }
                    _ => {}
                });
            }
            // Dynamic Island runs natively on Win32 + GDI+ (~1-2 MB RAM, zero WebView2 renderer).
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            innertube_set_cookies,
            innertube_get_home,
            innertube_browse_mood,
            innertube_load_continuation,
            innertube_search,
            innertube_search_suggestions,
            innertube_get_stream_url,
            innertube_browse_collection,
            innertube_browse_artist,
            commands::get_playback_state,
            commands::play_track,
            commands::set_queue,
            commands::add_to_queue,
            commands::jump_to_queue,
            commands::move_queue_item,
            commands::remove_queue_item,
            commands::clear_queue,
            commands::set_island_mode,
            commands::set_island_always_on_top,
            commands::set_island_visible,
            commands::set_island_lyrics_visible,
            commands::set_island_lyrics_offset,
            commands::set_island_fullscreen_behavior,
            commands::set_global_hotkeys_enabled,
            commands::set_volume_normalization,
            commands::list_audio_output_devices,
            commands::set_audio_output_device,
            commands::open_main_route,
            commands::next_track,
            commands::previous_track,
            commands::set_shuffle,
            commands::set_smart_shuffle,
            commands::set_repeat,
            commands::pause_playback,
            commands::resume_playback,
            commands::stop_playback,
            commands::seek_playback,
            commands::set_volume,
            commands::add_music_folder,
            commands::list_music_folders,
            commands::remove_music_folder,
            commands::scan_library,
            commands::cancel_library_scan,
            commands::get_library_tracks,
            commands::get_track_artwork,
            commands::get_artwork,
            commands::play_playlist,
            commands::list_albums,
            commands::get_album,
            commands::list_artists,
            commands::get_artist,
            commands::search_library,
            commands::list_recently_played,
            commands::clear_recently_played,
            commands::list_playlists,
            commands::create_playlist,
            commands::rename_playlist,
            commands::delete_playlist,
            commands::get_playlist,
            commands::add_track_to_playlist,
            commands::remove_track_from_playlist,
            commands::reorder_playlist_tracks,
            commands::set_favorite,
            commands::list_favorite_ids,
            commands::list_favorites,
            commands::get_lyrics_sources,
            commands::request_lyrics,
            commands::translate_lyrics,
            commands::set_discord_rpc,
            commands::get_discord_rpc_status,
            commands::get_listening_stats,
            commands::clear_listening_stats,
            commands::get_for_you_recommendations,
            commands::get_providers,
            commands::get_provider_config,
            commands::save_provider_config,
            commands::delete_provider_config,
            commands::test_provider,
            commands::provider_home,
            commands::provider_home_feed,
            commands::provider_search,
            commands::provider_play,
            commands::provider_queue_add,
            commands::provider_start_radio,
            commands::provider_play_collection,
            commands::provider_add_to_playlist,
            commands::import_spotify_playlist,
            commands::open_external_url,
            commands::updates::check_app_update,
            commands::updates::open_github_link,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Muse");
}
