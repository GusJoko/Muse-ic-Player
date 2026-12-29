//! Windows System Media Transport Controls (SMTC) integration.
//!
//! Connects Muse to Windows 11's native media flyout, lock screen card, and
//! hardware media keys (keyboard / Bluetooth headset Play, Pause, Next, Prev, Stop).
//! Runs on a dedicated STA thread (`spot-media`) so WinRT/COM never blocks playback
//! or UI, and degrades silently if unavailable.

use std::sync::Arc;
use std::sync::mpsc::Receiver;

use crate::audio::AudioEngine;
use crate::database::Database;
use crate::error::AppError;
use crate::state::PlaybackState;

#[cfg(windows)]
pub fn spawn(
    app: &tauri::App,
    engine: AudioEngine,
    db: Arc<Database>,
    rx: Receiver<PlaybackState>,
) -> Result<(), AppError> {
    use tauri::Manager;

    let hwnd_raw = app
        .get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as isize)
        .unwrap_or(0);

    if hwnd_raw == 0 {
        return Ok(());
    }

    let _ = std::thread::Builder::new()
        .name("spot-media".into())
        .spawn(move || {
            if let Err(err) = win_smtc::run(hwnd_raw, engine, db, rx) {
                eprintln!("SMTC unavailable (playback unaffected): {err}");
            }
        });
    Ok(())
}

#[cfg(not(windows))]
pub fn spawn(
    _app: &tauri::App,
    _engine: AudioEngine,
    _db: Arc<Database>,
    _rx: Receiver<PlaybackState>,
) -> Result<(), AppError> {
    Ok(())
}

#[cfg(windows)]
mod win_smtc {
    use std::sync::Arc;
    use std::sync::mpsc::{Receiver, RecvTimeoutError};
    use std::time::Duration;

    use windows::Foundation::{TimeSpan, TypedEventHandler, Uri};
    use windows::Media::{
        MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls,
        SystemMediaTransportControlsButton, SystemMediaTransportControlsButtonPressedEventArgs,
        SystemMediaTransportControlsTimelineProperties,
    };
    use windows::Storage::Streams::{
        DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference,
    };
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
    use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
    };
    use windows::core::{HSTRING, factory};

    use crate::audio::{AudioCommand, AudioEngine};
    use crate::database::Database;
    use crate::state::{PlaybackState, PlaybackStatus};

    pub fn run(
        hwnd_raw: isize,
        engine: AudioEngine,
        db: Arc<Database>,
        rx: Receiver<PlaybackState>,
    ) -> windows::core::Result<()> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let result = run_inner(hwnd_raw, engine, db, rx);
        unsafe {
            CoUninitialize();
        }
        result
    }

    fn run_inner(
        hwnd_raw: isize,
        engine: AudioEngine,
        db: Arc<Database>,
        rx: Receiver<PlaybackState>,
    ) -> windows::core::Result<()> {
        let interop: ISystemMediaTransportControlsInterop =
            factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
        let smtc: SystemMediaTransportControls =
            unsafe { interop.GetForWindow(HWND(hwnd_raw as *mut _))? };

        smtc.SetIsEnabled(true)?;
        smtc.SetIsPlayEnabled(true)?;
        smtc.SetIsPauseEnabled(true)?;
        smtc.SetIsStopEnabled(true)?;
        smtc.SetIsNextEnabled(true)?;
        smtc.SetIsPreviousEnabled(true)?;

        let btn_engine = engine.clone();
        let handler = TypedEventHandler::<
            SystemMediaTransportControls,
            SystemMediaTransportControlsButtonPressedEventArgs,
        >::new(move |_sender, args| {
            if let Some(args) = args.as_ref()
                && let Ok(button) = args.Button()
            {
                let cmd = match button {
                    SystemMediaTransportControlsButton::Play => Some(AudioCommand::Resume),
                    SystemMediaTransportControlsButton::Pause => Some(AudioCommand::Pause),
                    SystemMediaTransportControlsButton::Stop => Some(AudioCommand::Stop),
                    SystemMediaTransportControlsButton::Next => Some(AudioCommand::NextTrack),
                    SystemMediaTransportControlsButton::Previous => {
                        Some(AudioCommand::PreviousTrack)
                    }
                    _ => None,
                };
                if let Some(cmd) = cmd {
                    let _ = btn_engine.send(cmd);
                }
            }
            Ok(())
        });
        let token = smtc.ButtonPressed(&handler)?;

        let mut last_track_id: Option<i64> = None;
        let mut last_status: Option<PlaybackStatus> = None;
        let mut last_title = String::new();
        let mut last_duration_ms: u64 = 0;

        // Seed SMTC with initial state.
        let initial = engine.state();
        apply_state(
            &smtc,
            &db,
            &initial,
            &mut last_track_id,
            &mut last_status,
            &mut last_title,
            &mut last_duration_ms,
        );

        loop {
            pump_sta_messages();
            match rx.recv_timeout(Duration::from_millis(40)) {
                Ok(mut latest) => {
                    // Drain queued snapshots so we only push the freshest state.
                    while let Ok(newer) = rx.try_recv() {
                        latest = newer;
                    }
                    apply_state(
                        &smtc,
                        &db,
                        &latest,
                        &mut last_track_id,
                        &mut last_status,
                        &mut last_title,
                        &mut last_duration_ms,
                    );
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }

        let _ = smtc.RemoveButtonPressed(token);
        let _ = smtc.SetIsEnabled(false);
        Ok(())
    }

    fn pump_sta_messages() {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    fn apply_state(
        smtc: &SystemMediaTransportControls,
        db: &Database,
        state: &PlaybackState,
        last_track_id: &mut Option<i64>,
        last_status: &mut Option<PlaybackStatus>,
        last_title: &mut String,
        last_duration_ms: &mut u64,
    ) {
        if *last_status != Some(state.status) {
            let status = match state.status {
                PlaybackStatus::Playing => MediaPlaybackStatus::Playing,
                PlaybackStatus::Paused => MediaPlaybackStatus::Paused,
                PlaybackStatus::Loading => MediaPlaybackStatus::Changing,
                PlaybackStatus::Idle | PlaybackStatus::Error => MediaPlaybackStatus::Stopped,
            };
            let _ = smtc.SetPlaybackStatus(status);
            *last_status = Some(state.status);
        }

        let has_queue = !state.queue.is_empty();
        let _ = smtc.SetIsNextEnabled(has_queue);
        let _ = smtc.SetIsPreviousEnabled(has_queue);

        let active_item = state.queue_index.and_then(|idx| state.queue.get(idx));

        let cur_title = active_item.map(|i| i.title.as_str()).unwrap_or("");
        if *last_track_id != state.track_id || last_title != cur_title {
            *last_track_id = state.track_id;
            *last_title = cur_title.to_string();

            if let Ok(updater) = smtc.DisplayUpdater() {
                if let Some(item) = active_item {
                    let _ = updater.SetType(MediaPlaybackType::Music);
                    if let Ok(music) = updater.MusicProperties() {
                        let _ = music.SetTitle(&HSTRING::from(item.title.as_str()));
                        let _ = music.SetArtist(&HSTRING::from(
                            item.artist.as_deref().unwrap_or("Unknown artist"),
                        ));
                        let _ = music
                            .SetAlbumTitle(&HSTRING::from(item.album.as_deref().unwrap_or("")));
                    }
                    if let Some(thumb) = build_thumbnail(db, item.id, item.thumbnail_url.as_deref())
                    {
                        let _ = updater.SetThumbnail(&thumb);
                    }
                    let _ = updater.Update();
                } else {
                    let _ = updater.ClearAll();
                    let _ = updater.Update();
                }
            }
        }

        // Update Windows 11 media popup timeline when duration is known.
        if state.duration_ms > 0
            && (*last_duration_ms != state.duration_ms || state.position_ms % 2000 < 300)
        {
            *last_duration_ms = state.duration_ms;
            if let Ok(timeline) = SystemMediaTransportControlsTimelineProperties::new() {
                let to_100ns = |ms: u64| TimeSpan {
                    Duration: (ms as i64).saturating_mul(10_000),
                };
                let _ = timeline.SetStartTime(to_100ns(0));
                let _ = timeline.SetMinSeekTime(to_100ns(0));
                let _ = timeline.SetEndTime(to_100ns(state.duration_ms));
                let _ = timeline.SetMaxSeekTime(to_100ns(state.duration_ms));
                let _ = timeline.SetPosition(to_100ns(state.position_ms.min(state.duration_ms)));
                let _ = smtc.UpdateTimelineProperties(&timeline);
            }
        }
    }

    fn build_thumbnail(
        db: &Database,
        track_id: i64,
        thumbnail_url: Option<&str>,
    ) -> Option<RandomAccessStreamReference> {
        // Streaming tracks: pass HTTPS URI directly to Windows SMTC (zero memory copy).
        if let Some(url) = thumbnail_url
            && url.starts_with("https://")
            && let Ok(uri) = Uri::CreateUri(&HSTRING::from(url))
            && let Ok(reference) = RandomAccessStreamReference::CreateFromUri(&uri)
        {
            return Some(reference);
        }
        // Local tracks: feed embedded artwork bytes into an InMemoryRandomAccessStream.
        if track_id > 0
            && let Ok(Some(art)) = db.artwork_for_track(track_id)
            && !art.bytes.is_empty()
        {
            let stream = InMemoryRandomAccessStream::new().ok()?;
            let writer = DataWriter::CreateDataWriter(&stream).ok()?;
            writer.WriteBytes(&art.bytes).ok()?;
            writer.StoreAsync().ok()?.join().ok()?;
            writer.FlushAsync().ok()?.join().ok()?;
            let _ = writer.DetachStream();
            stream.Seek(0).ok()?;
            return RandomAccessStreamReference::CreateFromStream(&stream).ok();
        }
        None
    }
}
