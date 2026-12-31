//! Native Win32 + GDI+ Dynamic Island overlay.
//!
//! Renders a solid-black floating notch at the top edge of the primary display
//! with zero WebView2 renderer overhead (~1–2 MB RAM instead of ~85–110 MB).
//!
//! Features:
//! - Solid black theme (no Liquid Glass / blur)
//! - Pill: album cover, title/artist, live 5-bar waveform while playing
//! - Expanded: cover/title (click opens Muse), quick-tuck & collapse buttons,
//!   interactive seekbar, transport (shuffle/prev/play-pause/next/repeat),
//!   hover-reveal volume bar, and ❤️ Like toggle synced with SQLite
//! - Auto-hide when any fullscreen app/video/game is active
//! - Quick tuck to tiny top sliver (unhides via 3s hover or click)

/// How the Dynamic Island reacts when another app enters fullscreen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FullscreenBehavior {
    /// Auto-tuck to the tiny top-edge sliver (hover 3s or click to peek anytime).
    Sliver,
    /// Hide the Dynamic Island completely until fullscreen exits.
    Hide,
    /// Keep the Dynamic Island visible even in fullscreen.
    Show,
}

#[cfg(not(windows))]
use crate::audio::AudioEngine;
#[cfg(not(windows))]
use crate::database::Database;
#[cfg(not(windows))]
use crate::lyrics::model::LyricsDoc;
#[cfg(not(windows))]
use crate::state::{PlaybackPosition, PlaybackState};
#[cfg(not(windows))]
use std::sync::Arc;
#[cfg(not(windows))]
use tauri::AppHandle;

#[cfg(windows)]
mod win32_impl {
    use super::FullscreenBehavior;
    use std::collections::HashSet;
    use std::ffi::c_void;
    use std::mem::{size_of, zeroed};
    use std::ptr::{null, null_mut};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use tauri::{AppHandle, Emitter, Manager};
    use windows_sys::Win32::Foundation::{
        COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
    };
    use windows_sys::Win32::Graphics::Gdi::{
        AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
        CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC,
        GetDeviceCaps, LOGPIXELSX, ReleaseDC, SelectObject,
    };
    use windows_sys::Win32::Graphics::GdiPlus::{
        CombineModeReplace, FillModeAlternate, FontStyleBold, FontStyleRegular, GdipAddPathArc,
        GdipCloneStringFormat, GdipClosePathFigure, GdipCreateBitmapFromStream, GdipCreateFont,
        GdipCreateFontFamilyFromName, GdipCreateFromHDC, GdipCreatePath, GdipCreatePen1,
        GdipCreateSolidFill, GdipCreateStringFormat, GdipDeleteBrush, GdipDeleteFont,
        GdipDeleteFontFamily, GdipDeleteGraphics, GdipDeletePath, GdipDeletePen,
        GdipDeleteStringFormat, GdipDisposeImage, GdipDrawEllipse, GdipDrawImageRectI,
        GdipDrawLine, GdipDrawPath, GdipDrawString, GdipFillEllipse, GdipFillPath, GdipFillPolygon,
        GdipFillRectangle, GdipGetStringFormatFlags, GdipMeasureString, GdipResetClip,
        GdipRestoreGraphics, GdipSaveGraphics, GdipSetClipPath, GdipSetClipRect,
        GdipSetInterpolationMode, GdipSetPenEndCap, GdipSetPenStartCap, GdipSetPixelOffsetMode,
        GdipSetSmoothingMode, GdipSetStringFormatAlign, GdipSetStringFormatFlags,
        GdipSetStringFormatLineAlign, GdipSetStringFormatTrimming, GdipSetTextRenderingHint,
        GdipStringFormatGetGenericTypographic, GdiplusShutdown, GdiplusStartup,
        GdiplusStartupInput, GpBitmap, GpFont, GpFontFamily, GpGraphics, GpPath, GpPen,
        GpSolidFill, GpStringFormat, InterpolationModeHighQualityBicubic, LineCapRound,
        PixelOffsetModeHighQuality, PointF, RectF, SmoothingModeAntiAlias, StringAlignmentCenter,
        StringAlignmentFar, StringAlignmentNear, StringFormatFlagsMeasureTrailingSpaces,
        StringFormatFlagsNoWrap, StringTrimmingEllipsisCharacter,
        TextRenderingHintAntiAliasGridFit, UnitPixel,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Memory::{
        GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    };
    use windows_sys::Win32::UI::Shell::{
        QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
        SHQueryUserNotificationState,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
        GWLP_USERDATA, GetDesktopWindow, GetForegroundWindow, GetMessageW, GetShellWindow,
        GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, HWND_NOTOPMOST, HWND_TOPMOST,
        IDC_ARROW, KillTimer, LoadCursorW, MSG, PostMessageW, RegisterClassW, SM_CXSCREEN,
        SM_CYSCREEN, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetTimer,
        SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, ULW_ALPHA,
        UpdateLayeredWindow, WM_APP, WM_DESTROY, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
        WM_MOUSEWHEEL, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    };

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CreateStreamOnHGlobal(
            hglobal: *mut c_void,
            fdeleteonrelease: i32,
            ppstm: *mut *mut c_void,
        ) -> i32;
    }

    const WM_MOUSELEAVE: u32 = 0x02A3;

    use crate::audio::{AudioCommand, AudioEngine};
    use crate::database::{Database, SavedStreamTrack};
    use crate::lyrics::model::{LyricsDoc, LyricsLine, LyricsStatus};
    use crate::state::{PlaybackPosition, PlaybackState, PlaybackStatus, RepeatMode};

    const WM_APP_SYNC: u32 = WM_APP + 1;
    const WM_APP_ARTWORK: u32 = WM_APP + 2;
    const WM_APP_SHUTDOWN: u32 = WM_APP + 3;

    const TIMER_ANIM: usize = 1;
    const TIMER_POLL: usize = 2;

    const GROW_DELAY_MS: u64 = 160;
    const SHRINK_GRACE_MS: u64 = 320;
    const TUCK_AFTER_MS: u64 = 6_000;
    const UNHIDE_HOVER_MS: u64 = 3_000;
    const TWEEN_DURATION_MS: f32 = 270.0;

    // Logical dimensions (scaled by primary monitor DPI).
    const SLIVER_W: f32 = 96.0;
    const SLIVER_H: f32 = 10.0;
    const PILL_W: f32 = 336.0;
    const PILL_H: f32 = 48.0;
    const PILL_LYRICS_W: f32 = 376.0;
    const PILL_LYRICS_H: f32 = 52.0;
    const EXPANDED_W: f32 = 392.0;
    const EXPANDED_H: f32 = 160.0;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Stage {
        Sliver,
        Pill,
        Expanded,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Pane {
        Song,
        Lyrics,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum HitZone {
        None,
        Sliver,
        OpenMain,
        QuickTuck,
        Collapse,
        SeekTrack,
        Shuffle,
        Prev,
        PlayPause,
        Next,
        Repeat,
        VolumeBtn,
        VolumeSlider,
        Like,
        DotSong,
        DotLyrics,
        LyricPrev,
        LyricNext,
        OffsetMinus,
        OffsetReset,
        OffsetPlus,
    }

    #[derive(Debug, Clone, Copy)]
    struct FRect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    }

    impl FRect {
        fn contains(self, px: f32, py: f32) -> bool {
            px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
        }
    }

    struct SharedState {
        playback: PlaybackState,
        lyrics: Option<LyricsDoc>,
        favorites: HashSet<i64>,
        visible: bool,
        always_on_top: bool,
        show_lyrics: bool,
        lyrics_offset_ms: i64,
        fullscreen_behavior: FullscreenBehavior,
        pending_art: Option<(Option<i64>, Option<Vec<u8>>)>,
    }

    #[derive(Clone)]
    pub struct IslandHandle {
        hwnd_bits: Arc<Mutex<isize>>,
        shared: Arc<Mutex<SharedState>>,
    }

    impl IslandHandle {
        pub fn spawn(app: AppHandle, engine: AudioEngine, db: Arc<Database>) -> Self {
            let favs: HashSet<i64> = db
                .list_favorite_ids()
                .unwrap_or_default()
                .into_iter()
                .collect();
            let playback = engine.state();
            let shared = Arc::new(Mutex::new(SharedState {
                playback,
                lyrics: None,
                favorites: favs,
                visible: false,
                always_on_top: true,
                show_lyrics: true,
                lyrics_offset_ms: 0,
                fullscreen_behavior: FullscreenBehavior::Sliver,
                pending_art: None,
            }));
            let hwnd_bits = Arc::new(Mutex::new(0isize));
            let handle = Self {
                hwnd_bits: Arc::clone(&hwnd_bits),
                shared: Arc::clone(&shared),
            };

            let shared_thread = Arc::clone(&shared);
            let hwnd_thread = Arc::clone(&hwnd_bits);
            let _ = std::thread::Builder::new()
                .name("spot-island-win32".into())
                .spawn(move || {
                    run_window_thread(app, engine, db, shared_thread, hwnd_thread);
                });

            handle
        }

        fn post(&self, msg: u32) {
            if let Ok(bits) = self.hwnd_bits.lock()
                && *bits != 0
            {
                unsafe {
                    PostMessageW(*bits as HWND, msg, 0, 0);
                }
            }
        }

        pub fn on_playback_state(&self, state: PlaybackState) {
            if let Ok(mut guard) = self.shared.lock() {
                guard.playback = state;
            }
            self.post(WM_APP_SYNC);
        }

        pub fn on_playback_position(&self, pos: PlaybackPosition) {
            let changed = if let Ok(mut guard) = self.shared.lock() {
                if guard.playback.track_id == pos.track_id {
                    guard.playback.position_ms = pos.position_ms;
                    guard.playback.duration_ms = pos.duration_ms;
                    true
                } else {
                    false
                }
            } else {
                false
            };
            if changed {
                self.post(WM_APP_SYNC);
            }
        }

        pub fn on_favorites_changed(&self, ids: Vec<i64>) {
            if let Ok(mut guard) = self.shared.lock() {
                guard.favorites = ids.into_iter().collect();
            }
            self.post(WM_APP_SYNC);
        }

        pub fn on_lyrics(&self, doc: LyricsDoc) {
            if let Ok(mut guard) = self.shared.lock() {
                guard.lyrics = Some(doc);
            }
            self.post(WM_APP_SYNC);
        }

        pub fn set_show_lyrics(&self, show: bool) {
            if let Ok(mut guard) = self.shared.lock() {
                guard.show_lyrics = show;
            }
            self.post(WM_APP_SYNC);
        }

        pub fn set_lyrics_offset(&self, offset_ms: i64) {
            if let Ok(mut guard) = self.shared.lock() {
                guard.lyrics_offset_ms = offset_ms.clamp(-30_000, 30_000);
            }
            self.post(WM_APP_SYNC);
        }

        pub fn set_visible(&self, visible: bool) {
            if let Ok(mut guard) = self.shared.lock() {
                guard.visible = visible;
            }
            self.post(WM_APP_SYNC);
        }

        pub fn set_always_on_top(&self, on_top: bool) {
            if let Ok(mut guard) = self.shared.lock() {
                guard.always_on_top = on_top;
            }
            self.post(WM_APP_SYNC);
        }

        pub fn set_fullscreen_behavior(&self, behavior: FullscreenBehavior) {
            if let Ok(mut guard) = self.shared.lock() {
                guard.fullscreen_behavior = behavior;
            }
            self.post(WM_APP_SYNC);
        }

        pub fn shutdown(&self) {
            self.post(WM_APP_SHUTDOWN);
        }
    }

    struct WindowState {
        hwnd: HWND,
        app: AppHandle,
        engine: AudioEngine,
        db: Arc<Database>,
        shared: Arc<Mutex<SharedState>>,
        dpi_scale: f32,

        // User settings mirrored from SharedState
        visible: bool,
        always_on_top: bool,
        show_lyrics: bool,
        lyrics_offset_ms: i64,
        fullscreen_behavior: FullscreenBehavior,
        in_fullscreen: bool,
        fullscreen_tucked: bool,
        fullscreen_hidden: bool,
        actually_shown: bool,

        // Playback snapshot mirrored locally on the GUI thread
        playback: PlaybackState,
        lyrics: Option<LyricsDoc>,
        favorites: HashSet<i64>,
        last_track_id: Option<i64>,
        last_status: PlaybackStatus,
        pos_anchor_ms: u64,
        pos_anchor_at: Instant,

        // Stage, pane & resize tween
        stage: Stage,
        pane: Pane,
        last_wheel_at: Instant,
        manual_sliver: bool,
        cur_w: f32,
        cur_h: f32,
        tween_from: (f32, f32),
        tween_to: (f32, f32),
        tween_started: Option<Instant>,

        // Interaction state
        hovering: bool,
        tracking_leave: bool,
        hover_zone: HitZone,
        vol_hover: bool,
        grow_at: Option<Instant>,
        shrink_at: Option<Instant>,
        tuck_at: Option<Instant>,
        sliver_hover_started: Option<Instant>,
        dragging_seek: bool,
        drag_seek_ms: u64,
        dragging_volume: bool,
        drag_volume: f32,
        restore_volume: f32,

        // Animation clock & timer state (0 = stopped, 16 = 60fps tween, 40 = 25fps waveform/lyrics)
        anim_interval_ms: u32,
        anim_phase: f32,

        // Cached single-slot artwork GDI+ bitmap (freed on track change & destroy)
        art_track_id: Option<i64>,
        art_bmp: *mut GpBitmap,
        art_fetching_for: Option<i64>,
    }

    impl WindowState {
        fn destroy_art(&mut self) {
            if !self.art_bmp.is_null() {
                unsafe {
                    GdipDisposeImage(self.art_bmp.cast());
                }
                self.art_bmp = null_mut();
            }
            self.art_track_id = None;
        }

        fn synced_lyrics(&self) -> Option<&[LyricsLine]> {
            let doc = self.lyrics.as_ref()?;
            if doc.status != LyricsStatus::Synced
                || Some(doc.track_id) != self.playback.track_id
                || doc.lines.is_empty()
            {
                return None;
            }
            Some(&doc.lines)
        }

        fn effective_pos_ms(&self) -> u64 {
            if self.dragging_seek {
                return self.drag_seek_ms;
            }
            if self.playback.status == PlaybackStatus::Playing {
                let live = self
                    .pos_anchor_ms
                    .saturating_add(self.pos_anchor_at.elapsed().as_millis() as u64);
                if self.playback.duration_ms > 0 {
                    live.min(self.playback.duration_ms)
                } else {
                    live
                }
            } else {
                self.playback.position_ms
            }
        }

        fn effective_lyrics_pos_ms(&self) -> u64 {
            (self.effective_pos_ms() as i64 + self.lyrics_offset_ms).max(0) as u64
        }

        fn stage_logical_size(&self, stage: Stage) -> (f32, f32) {
            match stage {
                Stage::Sliver => (SLIVER_W, SLIVER_H),
                Stage::Pill => {
                    if self.show_lyrics && self.synced_lyrics().is_some() {
                        (PILL_LYRICS_W, PILL_LYRICS_H)
                    } else {
                        (PILL_W, PILL_H)
                    }
                }
                Stage::Expanded => (EXPANDED_W, EXPANDED_H),
            }
        }

        fn set_stage(&mut self, next: Stage, animate: bool) {
            let target = self.stage_logical_size(next);
            if self.stage == next
                && self.tween_started.is_none()
                && (self.cur_w - target.0).abs() + (self.cur_h - target.1).abs() <= 0.5
            {
                return;
            }
            self.stage = next;
            if next != Stage::Expanded {
                self.vol_hover = false;
                self.dragging_seek = false;
                self.dragging_volume = false;
            }
            if next != Stage::Sliver {
                self.sliver_hover_started = None;
            }
            if animate
                && next != Stage::Sliver
                && (self.cur_w - target.0).abs() + (self.cur_h - target.1).abs() > 1.0
            {
                self.tween_from = (self.cur_w, self.cur_h);
                self.tween_to = target;
                self.tween_started = Some(Instant::now());
            } else {
                self.cur_w = target.0;
                self.cur_h = target.1;
                self.tween_started = None;
            }
            self.update_anim_timer();
            self.paint();
        }

        fn desired_anim_interval_ms(&self) -> u32 {
            if !self.actually_shown {
                return 0;
            }
            if self.tween_started.is_some() {
                return 16; // ~60fps smooth expand/collapse morph
            }
            if self.grow_at.is_some() || self.shrink_at.is_some() {
                return 32;
            }
            if self.stage == Stage::Sliver && self.sliver_hover_started.is_some() {
                return 32;
            }
            if self.stage == Stage::Pill && self.playback.status == PlaybackStatus::Playing {
                return 33; // ~30fps crisp waveform & word-synced running lyrics
            }
            if self.stage == Stage::Expanded
                && self.pane == Pane::Lyrics
                && self.playback.status == PlaybackStatus::Playing
                && self.synced_lyrics().is_some()
            {
                return 33; // ~30fps smooth karaoke running text
            }
            0
        }

        fn update_anim_timer(&mut self) {
            let desired = self.desired_anim_interval_ms();
            if desired == self.anim_interval_ms {
                return;
            }
            if desired == 0 {
                unsafe {
                    KillTimer(self.hwnd, TIMER_ANIM);
                }
            } else {
                unsafe {
                    SetTimer(self.hwnd, TIMER_ANIM, desired, None);
                }
            }
            self.anim_interval_ms = desired;
        }

        fn apply_visibility(&mut self) {
            let should_show = self.visible && !self.fullscreen_hidden;
            if should_show && !self.actually_shown {
                self.actually_shown = true;
                self.apply_z_order();
                self.paint();
                unsafe {
                    ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                    SetTimer(self.hwnd, TIMER_POLL, 1000, None);
                }
            } else if !should_show && self.actually_shown {
                self.actually_shown = false;
                self.hovering = false;
                self.vol_hover = false;
                self.grow_at = None;
                self.shrink_at = None;
                self.sliver_hover_started = None;
                unsafe {
                    ShowWindow(self.hwnd, SW_HIDE);
                }
                if !self.visible {
                    unsafe {
                        KillTimer(self.hwnd, TIMER_POLL);
                    }
                }
            } else if self.visible && self.fullscreen_hidden {
                // Keep 1s poll timer alive while hidden due to fullscreen so we restore on exit.
                unsafe {
                    SetTimer(self.hwnd, TIMER_POLL, 1000, None);
                }
            }
            self.update_anim_timer();
        }

        fn apply_z_order(&self) {
            let insert_after = if self.always_on_top {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            };
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    insert_after,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }

        fn sync_from_shared(&mut self) {
            let (
                playback,
                lyrics,
                favorites,
                visible,
                always_on_top,
                show_lyrics,
                lyrics_offset_ms,
                fullscreen_behavior,
            ) = {
                let Ok(guard) = self.shared.lock() else {
                    return;
                };
                (
                    guard.playback.clone(),
                    guard.lyrics.clone(),
                    guard.favorites.clone(),
                    guard.visible,
                    guard.always_on_top,
                    guard.show_lyrics,
                    guard.lyrics_offset_ms,
                    guard.fullscreen_behavior,
                )
            };

            let z_changed = self.always_on_top != always_on_top;
            let vis_changed = self.visible != visible;
            let fs_behavior_changed = self.fullscreen_behavior != fullscreen_behavior;
            self.visible = visible;
            self.always_on_top = always_on_top;
            self.show_lyrics = show_lyrics;
            self.lyrics_offset_ms = lyrics_offset_ms;
            self.fullscreen_behavior = fullscreen_behavior;
            self.lyrics = lyrics;
            self.favorites = favorites;

            if fs_behavior_changed {
                self.apply_fullscreen_state(self.in_fullscreen, true);
            }

            let track_changed = self.last_track_id != playback.track_id;
            let started_playing = self.last_status != PlaybackStatus::Playing
                && playback.status == PlaybackStatus::Playing;
            self.last_track_id = playback.track_id;
            self.last_status = playback.status;
            self.pos_anchor_ms = playback.position_ms;
            self.pos_anchor_at = Instant::now();
            self.playback = playback;

            if track_changed {
                self.manual_sliver = false;
                self.request_artwork();
            }

            if self.playback.status == PlaybackStatus::Playing {
                self.tuck_at = None;
                if self.stage == Stage::Sliver
                    && (track_changed || (started_playing && !self.manual_sliver))
                {
                    self.set_stage(Stage::Pill, true);
                }
            } else if self.stage == Stage::Pill && !self.hovering && self.tuck_at.is_none() {
                self.tuck_at = Some(Instant::now() + Duration::from_millis(TUCK_AFTER_MS));
            }

            if self.stage == Stage::Pill {
                let desired = self.stage_logical_size(Stage::Pill);
                let cur_target = if self.tween_started.is_some() {
                    self.tween_to
                } else {
                    (self.cur_w, self.cur_h)
                };
                if (cur_target.0 - desired.0).abs() + (cur_target.1 - desired.1).abs() > 1.0 {
                    self.set_stage(Stage::Pill, self.actually_shown);
                }
            }

            if z_changed && self.actually_shown {
                self.apply_z_order();
            }
            if vis_changed {
                if visible {
                    self.fullscreen_hidden = is_other_app_fullscreen(self.hwnd);
                }
                self.apply_visibility();
            } else if self.actually_shown {
                self.update_anim_timer();
                self.paint();
            }
        }

        fn request_artwork(&mut self) {
            let track_id = self.playback.track_id;
            if self.art_track_id == track_id && !self.art_bmp.is_null() {
                return;
            }
            if self.art_fetching_for == track_id && track_id.is_some() {
                return;
            }
            self.destroy_art();
            self.art_fetching_for = track_id;
            let Some(tid) = track_id else {
                return;
            };

            let thumb_url = self
                .playback
                .queue_index
                .and_then(|idx| self.playback.queue.get(idx))
                .and_then(|q| q.thumbnail_url.clone());

            let db = Arc::clone(&self.db);
            let shared = Arc::clone(&self.shared);
            let hwnd_bits = self.hwnd as isize;

            std::thread::spawn(move || {
                let bytes = fetch_artwork_bytes(&db, tid, thumb_url.as_deref());
                if let Ok(mut guard) = shared.lock() {
                    guard.pending_art = Some((Some(tid), bytes));
                }
                unsafe {
                    PostMessageW(hwnd_bits as HWND, WM_APP_ARTWORK, 0, 0);
                }
            });
        }

        fn apply_pending_artwork(&mut self) {
            let pending = self
                .shared
                .lock()
                .ok()
                .and_then(|mut g| g.pending_art.take());
            let Some((tid, bytes)) = pending else {
                return;
            };
            if tid != self.playback.track_id {
                return;
            }
            self.destroy_art();
            self.art_track_id = tid;
            if let Some(data) = bytes {
                self.art_bmp = decode_bitmap_gdiplus(&data);
            }
            if self.actually_shown {
                self.paint();
            }
        }

        fn current_item_info(&self) -> (String, String) {
            if let Some(item) = self
                .playback
                .queue_index
                .and_then(|idx| self.playback.queue.get(idx))
            {
                let artist = item
                    .artist
                    .clone()
                    .unwrap_or_else(|| "Unknown artist".to_string());
                (item.title.clone(), artist)
            } else {
                let sub = match self.playback.status {
                    PlaybackStatus::Loading => "Opening...",
                    _ => "Ready to play",
                };
                ("Muse".to_string(), sub.to_string())
            }
        }

        fn is_liked(&self) -> bool {
            self.playback
                .track_id
                .is_some_and(|id| self.favorites.contains(&id))
        }

        fn toggle_like(&mut self) {
            let Some(tid) = self.playback.track_id else {
                return;
            };
            let next = !self.favorites.contains(&tid);
            let res = if tid < 0 {
                if next {
                    let saved = self
                        .playback
                        .queue_index
                        .and_then(|idx| self.playback.queue.get(idx))
                        .and_then(|item| {
                            item.provider_ref
                                .as_ref()
                                .map(|(provider, ext_id)| SavedStreamTrack {
                                    id: tid,
                                    provider: provider.clone(),
                                    external_id: ext_id.clone(),
                                    title: item.title.clone(),
                                    artist: item.artist.clone(),
                                    album: item.album.clone(),
                                    duration_ms: item.duration_ms,
                                    thumbnail_url: item.thumbnail_url.clone(),
                                })
                        });
                    if let Some(track) = saved {
                        self.db.set_stream_favorite(&track, true)
                    } else {
                        self.db.set_favorite(tid, true)
                    }
                } else {
                    self.db.set_favorite(tid, false)
                }
            } else {
                self.db.set_favorite(tid, next)
            };

            if let Ok(applied) = res {
                if applied {
                    self.favorites.insert(tid);
                } else {
                    self.favorites.remove(&tid);
                }
                if let Ok(mut guard) = self.shared.lock() {
                    guard.favorites = self.favorites.clone();
                }
                let _ = self.app.emit("favorites-changed", ());
                self.paint();
            }
        }

        fn open_main_window(&self) {
            if let Some(main) = self.app.get_webview_window("main") {
                crate::windows::tray::restore_from_tray(&main);
            }
        }

        fn hit_test(&self, lx: f32, ly: f32) -> HitZone {
            match self.stage {
                Stage::Sliver => HitZone::Sliver,
                Stage::Pill => {
                    // Cover + title/artist area opens Muse main window on click.
                    let open_rect = FRect {
                        x: 8.0,
                        y: 4.0,
                        w: self.cur_w - 64.0,
                        h: self.cur_h - 8.0,
                    };
                    if open_rect.contains(lx, ly) {
                        HitZone::OpenMain
                    } else {
                        HitZone::None
                    }
                }
                Stage::Expanded => {
                    let layout = ExpandedLayout::new(self.cur_w);
                    if layout.tuck_btn.contains(lx, ly) {
                        HitZone::QuickTuck
                    } else if layout.collapse_btn.contains(lx, ly) {
                        HitZone::Collapse
                    } else if self.pane == Pane::Lyrics
                        && self.synced_lyrics().is_some()
                        && layout.offset_minus.contains(lx, ly)
                    {
                        HitZone::OffsetMinus
                    } else if self.pane == Pane::Lyrics
                        && self.synced_lyrics().is_some()
                        && layout.offset_reset.contains(lx, ly)
                    {
                        HitZone::OffsetReset
                    } else if self.pane == Pane::Lyrics
                        && self.synced_lyrics().is_some()
                        && layout.offset_plus.contains(lx, ly)
                    {
                        HitZone::OffsetPlus
                    } else if layout.open_main.contains(lx, ly) {
                        HitZone::OpenMain
                    } else if layout.dot_song_hit.contains(lx, ly) {
                        HitZone::DotSong
                    } else if layout.dot_lyrics_hit.contains(lx, ly) {
                        HitZone::DotLyrics
                    } else if self.pane == Pane::Lyrics {
                        if layout.lyric_prev_hit.contains(lx, ly) {
                            HitZone::LyricPrev
                        } else if layout.lyric_next_hit.contains(lx, ly) {
                            HitZone::LyricNext
                        } else {
                            HitZone::None
                        }
                    } else if layout.seek_hit.contains(lx, ly) {
                        HitZone::SeekTrack
                    } else if layout.shuffle.contains(lx, ly) {
                        HitZone::Shuffle
                    } else if layout.prev.contains(lx, ly) {
                        HitZone::Prev
                    } else if layout.play_pause.contains(lx, ly) {
                        HitZone::PlayPause
                    } else if layout.next.contains(lx, ly) {
                        HitZone::Next
                    } else if layout.repeat.contains(lx, ly) {
                        HitZone::Repeat
                    } else if layout.like_btn.contains(lx, ly) {
                        HitZone::Like
                    } else if layout.vol_btn.contains(lx, ly) {
                        HitZone::VolumeBtn
                    } else if self.vol_hover && layout.vol_slider_hit.contains(lx, ly) {
                        HitZone::VolumeSlider
                    } else {
                        HitZone::None
                    }
                }
            }
        }

        fn seek_ms_for_x(&self, lx: f32) -> u64 {
            let layout = ExpandedLayout::new(self.cur_w);
            let frac = ((lx - layout.seek_track.x) / layout.seek_track.w).clamp(0.0, 1.0);
            ((self.playback.duration_ms as f64) * (frac as f64)).round() as u64
        }

        fn volume_for_x(&self, lx: f32) -> f32 {
            let layout = ExpandedLayout::new(self.cur_w);
            ((lx - layout.vol_bar.x) / layout.vol_bar.w).clamp(0.0, 1.0)
        }

        fn on_mouse_move(&mut self, px: i32, py: i32) {
            if !self.tracking_leave {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: self.hwnd,
                    dwHoverTime: 0,
                };
                unsafe {
                    TrackMouseEvent(&mut tme);
                }
                self.tracking_leave = true;
            }

            let lx = px as f32 / self.dpi_scale;
            let ly = py as f32 / self.dpi_scale;

            if self.dragging_seek {
                self.drag_seek_ms = self.seek_ms_for_x(lx);
                self.paint();
                return;
            }
            if self.dragging_volume {
                let vol = self.volume_for_x(lx);
                self.drag_volume = vol;
                if vol > 0.01 {
                    self.restore_volume = vol;
                }
                let _ = self.engine.send(AudioCommand::SetVolume(vol));
                self.paint();
                return;
            }

            let was_hovering = self.hovering;
            self.hovering = true;
            self.shrink_at = None;
            self.tuck_at = None;

            if !was_hovering {
                match self.stage {
                    Stage::Sliver => {
                        self.sliver_hover_started = Some(Instant::now());
                        self.update_anim_timer();
                    }
                    Stage::Pill => {
                        self.grow_at = Some(Instant::now() + Duration::from_millis(GROW_DELAY_MS));
                        self.update_anim_timer();
                    }
                    Stage::Expanded => {}
                }
            }

            let zone = self.hit_test(lx, ly);
            let next_vol_hover = if self.stage == Stage::Expanded && self.pane == Pane::Song {
                let layout = ExpandedLayout::new(self.cur_w);
                if self.vol_hover {
                    layout.vol_area_open.contains(lx, ly)
                } else {
                    layout.vol_btn.contains(lx, ly)
                }
            } else {
                false
            };

            if zone != self.hover_zone || next_vol_hover != self.vol_hover {
                self.hover_zone = zone;
                self.vol_hover = next_vol_hover;
                self.paint();
            }
        }

        fn on_mouse_leave(&mut self) {
            self.tracking_leave = false;
            if self.dragging_seek || self.dragging_volume {
                return;
            }
            self.hovering = false;
            self.hover_zone = HitZone::None;
            self.vol_hover = false;
            self.grow_at = None;
            self.sliver_hover_started = None;

            match self.stage {
                Stage::Expanded => {
                    self.shrink_at = Some(Instant::now() + Duration::from_millis(SHRINK_GRACE_MS));
                }
                Stage::Pill => {
                    if self.playback.status != PlaybackStatus::Playing {
                        self.tuck_at = Some(Instant::now() + Duration::from_millis(TUCK_AFTER_MS));
                    }
                }
                Stage::Sliver => {}
            }
            self.update_anim_timer();
            self.paint();
        }

        fn on_left_down(&mut self, px: i32, py: i32) {
            let lx = px as f32 / self.dpi_scale;
            let ly = py as f32 / self.dpi_scale;
            let zone = self.hit_test(lx, ly);
            match zone {
                HitZone::Sliver => {
                    self.manual_sliver = false;
                    self.sliver_hover_started = None;
                    self.set_stage(Stage::Pill, true);
                }
                HitZone::OpenMain => {
                    self.open_main_window();
                }
                HitZone::QuickTuck => {
                    self.manual_sliver = true;
                    self.hovering = false;
                    self.grow_at = None;
                    self.shrink_at = None;
                    self.set_stage(Stage::Sliver, false);
                }
                HitZone::Collapse => {
                    self.grow_at = None;
                    self.shrink_at = None;
                    self.set_stage(Stage::Pill, true);
                }
                HitZone::SeekTrack => {
                    if self.playback.duration_ms > 0 {
                        self.dragging_seek = true;
                        self.drag_seek_ms = self.seek_ms_for_x(lx);
                        unsafe {
                            SetCapture(self.hwnd);
                        }
                        self.paint();
                    }
                }
                HitZone::VolumeSlider => {
                    self.dragging_volume = true;
                    let vol = self.volume_for_x(lx);
                    self.drag_volume = vol;
                    if vol > 0.01 {
                        self.restore_volume = vol;
                    }
                    unsafe {
                        SetCapture(self.hwnd);
                    }
                    let _ = self.engine.send(AudioCommand::SetVolume(vol));
                    self.paint();
                }
                HitZone::VolumeBtn => {
                    let cur = self.playback.volume;
                    let next = if cur <= 0.01 {
                        self.restore_volume.max(0.4)
                    } else {
                        self.restore_volume = cur;
                        0.0
                    };
                    let _ = self.engine.send(AudioCommand::SetVolume(next));
                }
                HitZone::Shuffle => {
                    let _ = self
                        .engine
                        .send(AudioCommand::SetShuffle(!self.playback.shuffle));
                }
                HitZone::Prev => {
                    let _ = self.engine.send(AudioCommand::PreviousTrack);
                }
                HitZone::PlayPause => {
                    let cmd = if self.playback.status == PlaybackStatus::Playing {
                        AudioCommand::Pause
                    } else {
                        AudioCommand::Resume
                    };
                    let _ = self.engine.send(cmd);
                }
                HitZone::Next => {
                    let _ = self.engine.send(AudioCommand::NextTrack);
                }
                HitZone::Repeat => {
                    let next = match self.playback.repeat_mode {
                        RepeatMode::Off => RepeatMode::All,
                        RepeatMode::All => RepeatMode::One,
                        RepeatMode::One => RepeatMode::Off,
                    };
                    let _ = self.engine.send(AudioCommand::SetRepeat(next));
                }
                HitZone::Like => {
                    self.toggle_like();
                }
                HitZone::DotSong => {
                    self.switch_pane(Pane::Song);
                }
                HitZone::DotLyrics => {
                    self.switch_pane(Pane::Lyrics);
                }
                HitZone::LyricPrev => {
                    if let Some(lines) = self.synced_lyrics()
                        && let Some(idx) = active_lyric_index(lines, self.effective_lyrics_pos_ms())
                        && idx > 0
                    {
                        let target =
                            (lines[idx - 1].t as i64 - self.lyrics_offset_ms).max(0) as u64;
                        let _ = self.engine.send(AudioCommand::Seek(target));
                    }
                }
                HitZone::LyricNext => {
                    if let Some(lines) = self.synced_lyrics() {
                        let next_idx =
                            match active_lyric_index(lines, self.effective_lyrics_pos_ms()) {
                                Some(idx) => idx + 1,
                                None => 0,
                            };
                        if let Some(line) = lines.get(next_idx) {
                            let target = (line.t as i64 - self.lyrics_offset_ms).max(0) as u64;
                            let _ = self.engine.send(AudioCommand::Seek(target));
                        }
                    }
                }
                HitZone::OffsetMinus => {
                    self.adjust_lyrics_offset(Some(-500));
                }
                HitZone::OffsetReset => {
                    self.adjust_lyrics_offset(None);
                }
                HitZone::OffsetPlus => {
                    self.adjust_lyrics_offset(Some(500));
                }
                HitZone::None => {
                    if self.stage == Stage::Pill {
                        self.set_stage(Stage::Expanded, true);
                    }
                }
            }
        }

        fn adjust_lyrics_offset(&mut self, delta_ms: Option<i64>) {
            let next = match delta_ms {
                Some(delta) => (self.lyrics_offset_ms + delta).clamp(-30_000, 30_000),
                None => 0,
            };
            self.lyrics_offset_ms = next;
            if let Ok(mut guard) = self.shared.lock() {
                guard.lyrics_offset_ms = next;
            }
            if let Some(track_id) = self.playback.track_id {
                let _ = self.app.emit(
                    "island-lyrics-offset",
                    serde_json::json!({ "trackId": track_id, "offsetMs": next }),
                );
            }
            self.paint();
        }

        fn switch_pane(&mut self, next: Pane) {
            if self.pane == next {
                return;
            }
            self.pane = next;
            self.vol_hover = false;
            self.dragging_seek = false;
            self.dragging_volume = false;
            self.update_anim_timer();
            self.paint();
        }

        fn on_mouse_wheel(&mut self, delta: i16) {
            if self.stage != Stage::Expanded {
                return;
            }
            if self.last_wheel_at.elapsed() < Duration::from_millis(200) {
                return;
            }
            self.last_wheel_at = Instant::now();
            if delta < 0 {
                // Scroll down -> Lyrics singalong pane
                self.switch_pane(Pane::Lyrics);
            } else if delta > 0 {
                // Scroll up -> Song controls pane
                self.switch_pane(Pane::Song);
            }
        }

        fn on_left_up(&mut self, px: i32, _py: i32) {
            let lx = px as f32 / self.dpi_scale;
            if self.dragging_seek {
                self.dragging_seek = false;
                unsafe {
                    ReleaseCapture();
                }
                let target_ms = self.seek_ms_for_x(lx);
                let _ = self.engine.send(AudioCommand::Seek(target_ms));
                self.paint();
            } else if self.dragging_volume {
                self.dragging_volume = false;
                unsafe {
                    ReleaseCapture();
                }
                let vol = self.volume_for_x(lx);
                if vol > 0.01 {
                    self.restore_volume = vol;
                }
                let _ = self.engine.send(AudioCommand::SetVolume(vol));
                self.paint();
            }
        }

        fn on_right_up(&mut self) {
            // Right-click anywhere quickly tucks straight into the top sliver.
            if self.stage != Stage::Sliver {
                self.manual_sliver = true;
                self.hovering = false;
                self.grow_at = None;
                self.shrink_at = None;
                self.set_stage(Stage::Sliver, false);
            } else {
                self.manual_sliver = false;
                self.set_stage(Stage::Pill, true);
            }
        }

        fn on_anim_tick(&mut self) {
            let now = Instant::now();
            let mut need_paint = false;

            if let Some(at) = self.grow_at
                && now >= at
            {
                self.grow_at = None;
                if self.hovering && self.stage == Stage::Pill {
                    self.set_stage(Stage::Expanded, true);
                    return;
                }
            }

            if let Some(at) = self.shrink_at
                && now >= at
            {
                self.shrink_at = None;
                if !self.hovering
                    && !self.dragging_seek
                    && !self.dragging_volume
                    && self.stage == Stage::Expanded
                {
                    self.set_stage(Stage::Pill, true);
                    if self.playback.status != PlaybackStatus::Playing {
                        self.tuck_at = Some(now + Duration::from_millis(TUCK_AFTER_MS));
                    }
                    return;
                }
            }

            if self.stage == Stage::Sliver
                && let Some(started) = self.sliver_hover_started
            {
                if now.duration_since(started).as_millis() >= UNHIDE_HOVER_MS as u128 {
                    self.sliver_hover_started = None;
                    self.manual_sliver = false;
                    self.set_stage(Stage::Pill, true);
                    return;
                }
                need_paint = true;
            }

            if let Some(started) = self.tween_started {
                let elapsed = now.duration_since(started).as_secs_f32() * 1000.0;
                let t = (elapsed / TWEEN_DURATION_MS).clamp(0.0, 1.0);
                // Silky ease-out: smooth cubic-quartic deceleration with zero overshoot.
                let growing = self.tween_to.1 >= self.tween_from.1;
                let ease = if growing {
                    1.0 - (1.0 - t).powi(3)
                } else {
                    1.0 - (1.0 - t).powi(4)
                };
                self.cur_w = self.tween_from.0 + (self.tween_to.0 - self.tween_from.0) * ease;
                self.cur_h = self.tween_from.1 + (self.tween_to.1 - self.tween_from.1) * ease;
                if t >= 1.0 {
                    self.cur_w = self.tween_to.0;
                    self.cur_h = self.tween_to.1;
                    self.tween_started = None;
                }
                need_paint = true;
            }

            if self.stage == Stage::Pill && self.playback.status == PlaybackStatus::Playing {
                self.anim_phase += if self.anim_interval_ms <= 20 {
                    0.11
                } else {
                    0.22
                };
                if self.anim_phase > 10_000.0 {
                    self.anim_phase = 0.0;
                }
                need_paint = true;
            } else if self.stage == Stage::Expanded
                && self.pane == Pane::Lyrics
                && self.playback.status == PlaybackStatus::Playing
                && self.synced_lyrics().is_some()
            {
                need_paint = true;
            }

            self.update_anim_timer();
            if need_paint && self.actually_shown {
                self.paint();
            }
        }

        fn apply_fullscreen_state(&mut self, full: bool, behavior_changed: bool) {
            let transitioned = full != self.in_fullscreen;
            self.in_fullscreen = full;

            match self.fullscreen_behavior {
                FullscreenBehavior::Hide => {
                    self.fullscreen_tucked = false;
                    if self.fullscreen_hidden != full {
                        self.fullscreen_hidden = full;
                        self.apply_visibility();
                    }
                }
                FullscreenBehavior::Sliver => {
                    if self.fullscreen_hidden {
                        self.fullscreen_hidden = false;
                        self.apply_visibility();
                    }
                    if full && (transitioned || behavior_changed) {
                        if !self.hovering && self.stage != Stage::Sliver {
                            self.fullscreen_tucked = true;
                            self.set_stage(Stage::Sliver, false);
                        }
                    } else if !full && transitioned {
                        if self.fullscreen_tucked
                            && !self.manual_sliver
                            && self.stage == Stage::Sliver
                            && self.playback.status == PlaybackStatus::Playing
                        {
                            self.set_stage(Stage::Pill, true);
                        }
                        self.fullscreen_tucked = false;
                    }
                }
                FullscreenBehavior::Show => {
                    if self.fullscreen_hidden {
                        self.fullscreen_hidden = false;
                        self.apply_visibility();
                    }
                    if self.fullscreen_tucked && !self.manual_sliver && self.stage == Stage::Sliver
                    {
                        self.set_stage(Stage::Pill, true);
                    }
                    self.fullscreen_tucked = false;
                }
            }
        }

        fn on_poll_tick(&mut self) {
            if !self.visible {
                return;
            }

            // 1) Apply chosen fullscreen behavior (tuck to sliver / hide completely / keep visible).
            let full = is_other_app_fullscreen(self.hwnd);
            self.apply_fullscreen_state(full, false);

            // 2) Auto-tuck to sliver after 6s idle/paused when not hovered.
            if self.actually_shown
                && self.stage == Stage::Pill
                && !self.hovering
                && self.playback.status != PlaybackStatus::Playing
                && let Some(at) = self.tuck_at
                && Instant::now() >= at
            {
                self.tuck_at = None;
                self.set_stage(Stage::Sliver, false);
            }
        }

        fn paint(&self) {
            if !self.actually_shown {
                return;
            }
            let s = self.dpi_scale;
            let phys_w = (self.cur_w * s).round().max(8.0) as i32;
            let phys_h = (self.cur_h * s).round().max(6.0) as i32;
            let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
            let x = (screen_w - phys_w) / 2;
            let y = 0;

            unsafe {
                let screen_dc = GetDC(null_mut());
                let mem_dc = CreateCompatibleDC(screen_dc);
                let mut bmi: BITMAPINFO = zeroed();
                bmi.bmiHeader = BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: phys_w,
                    biHeight: -phys_h, // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                };
                let mut bits: *mut c_void = null_mut();
                let hbmp = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
                if hbmp.is_null() {
                    DeleteDC(mem_dc);
                    ReleaseDC(null_mut(), screen_dc);
                    return;
                }
                let old_bmp = SelectObject(mem_dc, hbmp.cast());
                if !bits.is_null() {
                    std::ptr::write_bytes(bits, 0, (phys_w * phys_h * 4) as usize);
                }

                let mut gfx: *mut GpGraphics = null_mut();
                if GdipCreateFromHDC(mem_dc, &mut gfx) == 0 && !gfx.is_null() {
                    GdipSetSmoothingMode(gfx, SmoothingModeAntiAlias);
                    GdipSetPixelOffsetMode(gfx, PixelOffsetModeHighQuality);
                    GdipSetTextRenderingHint(gfx, TextRenderingHintAntiAliasGridFit);
                    GdipSetInterpolationMode(gfx, InterpolationModeHighQualityBicubic);
                    self.draw_scene(gfx, self.cur_w, self.cur_h, s);
                    GdipDeleteGraphics(gfx);
                }

                let pt_dst = POINT { x, y };
                let pt_src = POINT { x: 0, y: 0 };
                let size = SIZE {
                    cx: phys_w,
                    cy: phys_h,
                };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                UpdateLayeredWindow(
                    self.hwnd,
                    screen_dc,
                    &pt_dst,
                    &size,
                    mem_dc,
                    &pt_src,
                    0 as COLORREF,
                    &blend,
                    ULW_ALPHA,
                );

                SelectObject(mem_dc, old_bmp);
                DeleteObject(hbmp.cast());
                DeleteDC(mem_dc);
                ReleaseDC(null_mut(), screen_dc);
            }
        }

        unsafe fn draw_scene(&self, gfx: *mut GpGraphics, lw: f32, lh: f32, s: f32) {
            unsafe {
                if self.stage == Stage::Sliver {
                    let bar_w = 72.0 * s;
                    let bar_h = 4.5 * s;
                    let bx = (lw * s - bar_w) * 0.5;
                    let by = 2.5 * s;
                    fill_pill(gfx, bx, by, bar_w, bar_h, 0xEC06080C);
                    stroke_pill(gfx, bx, by, bar_w, bar_h, 1.0 * s, 0x48FFFFFF);
                    if let Some(started) = self.sliver_hover_started {
                        let frac = (started.elapsed().as_secs_f32() * 1000.0
                            / UNHIDE_HOVER_MS as f32)
                            .clamp(0.08, 1.0);
                        fill_pill(gfx, bx, by, (bar_w * frac).max(bar_h), bar_h, 0xFF38BDF8);
                    }
                    return;
                }

                // Continuous morph factor: 0.0 = Pill, 1.0 = Expanded (no hard pop!)
                let expand_t = ((lh - PILL_H) / (EXPANDED_H - PILL_H)).clamp(0.0, 1.0);

                // Solid black notch anchored flush to the top edge (rounded bottom corners only).
                let radius = (20.0 + 4.0 * expand_t) * s;
                let w = lw * s;
                let h = lh * s;
                let notch_path = create_notch_path(0.5 * s, 0.0, w - 1.0 * s, h - 0.5 * s, radius);
                if !notch_path.is_null() {
                    let mut bg_brush: *mut GpSolidFill = null_mut();
                    GdipCreateSolidFill(0xFA05070A, &mut bg_brush);
                    GdipFillPath(gfx, bg_brush.cast(), notch_path);
                    GdipDeleteBrush(bg_brush.cast());

                    // Clip all inner content cleanly to the growing/shrinking notch silhouette.
                    GdipSetClipPath(gfx, notch_path, CombineModeReplace);
                }

                let (title, artist) = self.current_item_info();
                let is_playing = self.playback.status == PlaybackStatus::Playing;
                let live_pos = self.effective_pos_ms();
                let lyrics_pos = self.effective_lyrics_pos_ms();
                let lyrics_lines = self.synced_lyrics();
                let active_idx =
                    lyrics_lines.and_then(|lines| active_lyric_index(lines, lyrics_pos));

                let pill_alpha = (1.0 - expand_t * 2.4).clamp(0.0, 1.0);
                let exp_alpha = ((expand_t - 0.28) / 0.72).clamp(0.0, 1.0);

                if expand_t < 0.15 {
                    // Pure Pill layout: Cover (32px) | Title + Live Singalong Lyric (or Artist) | 5-bar waveform
                    let art_size = 32.0 * s;
                    let art_x = 12.0 * s;
                    let art_y = (h - art_size) * 0.5;
                    draw_cover(gfx, self.art_bmp, art_x, art_y, art_size, 8.0 * s, s);

                    let text_x = art_x + art_size + 10.0 * s;
                    let text_w = (w - text_x - 54.0 * s).max(40.0 * s);

                    if self.show_lyrics
                        && let Some(lines) = lyrics_lines
                        && let Some(idx) = active_idx
                        && let Some(line) = lines.get(idx)
                        && !line.s.trim().is_empty()
                    {
                        let next_t = lines.get(idx + 1).map(|l| l.t);
                        draw_text(
                            gfx,
                            &title,
                            text_x,
                            7.5 * s,
                            text_w,
                            14.5 * s,
                            10.2 * s,
                            false,
                            0xFF8C9AAD,
                            StringAlignmentNear,
                        );
                        draw_singalong_line(
                            gfx,
                            line,
                            next_t,
                            lyrics_pos,
                            text_x,
                            22.0 * s,
                            text_w,
                            20.0 * s,
                            12.8 * s,
                            false,
                            1.0,
                        );
                    } else {
                        draw_text(
                            gfx,
                            &title,
                            text_x,
                            9.0 * s,
                            text_w,
                            17.0 * s,
                            12.5 * s,
                            true,
                            0xFFF5F8FC,
                            StringAlignmentNear,
                        );
                        draw_text(
                            gfx,
                            &artist,
                            text_x,
                            25.5 * s,
                            text_w,
                            15.0 * s,
                            10.8 * s,
                            false,
                            0xFF9AA7B8,
                            StringAlignmentNear,
                        );
                    }

                    // Right side: 5-bar sky-blue waveform while playing, mini progress bar while paused.
                    if pill_alpha > 0.02 {
                        if is_playing {
                            let weights = [0.55f32, 0.92, 1.0, 0.82, 0.5];
                            let bar_w = 2.8 * s;
                            let gap = 2.8 * s;
                            let total_w = 5.0 * bar_w + 4.0 * gap;
                            let start_x = w - 16.0 * s - total_w;
                            let cy = h * 0.5;
                            let col = mul_alpha(0xFF38BDF8, pill_alpha);
                            for (i, weight) in weights.iter().enumerate() {
                                let wave = 0.52
                                    + 0.48
                                        * (self.anim_phase * (1.0 + i as f32 * 0.19)
                                            + i as f32 * 1.4)
                                            .sin()
                                            .abs();
                                let bh = (18.0 * s * weight * wave).max(4.0 * s);
                                let bx = start_x + i as f32 * (bar_w + gap);
                                fill_pill(gfx, bx, cy - bh * 0.5, bar_w, bh, col);
                            }
                        } else if self.playback.duration_ms > 0 {
                            let pct = (self.playback.position_ms as f32
                                / self.playback.duration_ms as f32)
                                .clamp(0.0, 1.0);
                            let pw = 32.0 * s;
                            let ph = 3.2 * s;
                            let px = w - 16.0 * s - pw;
                            let py = (h - ph) * 0.5;
                            fill_pill(gfx, px, py, pw, ph, mul_alpha(0x36FFFFFF, pill_alpha));
                            if pct > 0.01 {
                                fill_pill(
                                    gfx,
                                    px,
                                    py,
                                    (pw * pct).max(ph),
                                    ph,
                                    mul_alpha(0xFF8ED0FF, pill_alpha),
                                );
                            }
                        }
                    }

                    GdipResetClip(gfx);
                    if !notch_path.is_null() {
                        let mut border_pen: *mut GpPen = null_mut();
                        GdipCreatePen1(0x2EFFFFFF, 1.0 * s, UnitPixel, &mut border_pen);
                        GdipDrawPath(gfx, border_pen, notch_path);
                        GdipDeletePen(border_pen);
                        GdipDeletePath(notch_path);
                    }
                    return;
                }

                // Morphing / Expanded layout: smoothly interpolate cover & fade in body with zero snap.
                let layout = ExpandedLayout::new(lw);
                let art_size = (32.0 + 4.0 * expand_t) * s;
                let art_x = (12.0 + (layout.cover.x - 12.0) * expand_t) * s;
                let art_y = (8.0 + (layout.cover.y - 8.0) * expand_t) * s;
                draw_cover(
                    gfx,
                    self.art_bmp,
                    art_x,
                    art_y,
                    art_size,
                    (8.0 + expand_t) * s,
                    s,
                );
                let show_offset_ctrl = self.pane == Pane::Lyrics && lyrics_lines.is_some();
                let tx = art_x + art_size + 10.0 * s;
                let right_edge_x = if show_offset_ctrl {
                    layout.offset_pill.x
                } else {
                    layout.tuck_btn.x
                };
                let tw = (right_edge_x * s - tx - 8.0 * s).max(60.0 * s);
                draw_text(
                    gfx,
                    &title,
                    tx,
                    (9.0 + 2.0 * expand_t) * s,
                    tw,
                    18.0 * s,
                    (12.5 + 0.7 * expand_t) * s,
                    true,
                    if self.hover_zone == HitZone::OpenMain {
                        0xFF8ED0FF
                    } else {
                        0xFFF5F8FC
                    },
                    StringAlignmentNear,
                );
                draw_text(
                    gfx,
                    &artist,
                    tx,
                    (25.5 + 3.5 * expand_t) * s,
                    tw,
                    16.0 * s,
                    11.0 * s,
                    false,
                    0xFF9AA7B8,
                    StringAlignmentNear,
                );

                // Fade out pill waveform smoothly during the first 35% of morph.
                if pill_alpha > 0.02 && is_playing {
                    let weights = [0.55f32, 0.92, 1.0, 0.82, 0.5];
                    let bar_w = 2.8 * s;
                    let gap = 2.8 * s;
                    let total_w = 5.0 * bar_w + 4.0 * gap;
                    let start_x = w - 16.0 * s - total_w;
                    let cy = 26.0 * s;
                    let col = mul_alpha(0xFF38BDF8, pill_alpha);
                    for (i, weight) in weights.iter().enumerate() {
                        let bh = (14.0 * s * weight).max(4.0 * s);
                        let bx = start_x + i as f32 * (bar_w + gap);
                        fill_pill(gfx, bx, cy - bh * 0.5, bar_w, bh, col);
                    }
                }

                // Only draw Expanded controls & body once fade-in begins (clipped cleanly inside notch).
                if exp_alpha > 0.02 {
                    // Compact Lyric Timing pill (− | 0.0s | +) on the Lyrics pane header
                    if show_offset_ctrl {
                        let p = layout.offset_pill;
                        fill_pill(
                            gfx,
                            p.x * s,
                            p.y * s,
                            p.w * s,
                            p.h * s,
                            mul_alpha(0x18FFFFFF, exp_alpha),
                        );
                        if self.hover_zone == HitZone::OffsetMinus {
                            let r = layout.offset_minus;
                            fill_pill(
                                gfx,
                                (r.x + 1.5) * s,
                                (r.y + 1.5) * s,
                                (r.w - 3.0) * s,
                                (r.h - 3.0) * s,
                                mul_alpha(0x28FFFFFF, exp_alpha),
                            );
                        } else if self.hover_zone == HitZone::OffsetReset {
                            let r = layout.offset_reset;
                            fill_pill(
                                gfx,
                                r.x * s,
                                (r.y + 1.5) * s,
                                r.w * s,
                                (r.h - 3.0) * s,
                                mul_alpha(0x24FFFFFF, exp_alpha),
                            );
                        } else if self.hover_zone == HitZone::OffsetPlus {
                            let r = layout.offset_plus;
                            fill_pill(
                                gfx,
                                (r.x + 1.5) * s,
                                (r.y + 1.5) * s,
                                (r.w - 3.0) * s,
                                (r.h - 3.0) * s,
                                mul_alpha(0x28FFFFFF, exp_alpha),
                            );
                        }
                        let off_sec = self.lyrics_offset_ms as f32 / 1000.0;
                        let off_label = if self.lyrics_offset_ms == 0 {
                            "0.0s".to_string()
                        } else if self.lyrics_offset_ms > 0 {
                            format!("+{off_sec:.1}s")
                        } else {
                            format!("{off_sec:.1}s")
                        };
                        let m = layout.offset_minus;
                        draw_text(
                            gfx,
                            "−",
                            m.x * s,
                            (m.y + 2.0) * s,
                            m.w * s,
                            (m.h - 4.0) * s,
                            12.0 * s,
                            true,
                            mul_alpha(
                                if self.hover_zone == HitZone::OffsetMinus {
                                    0xFFFFFFFF
                                } else {
                                    0xFFD0DCEB
                                },
                                exp_alpha,
                            ),
                            StringAlignmentCenter,
                        );
                        let c = layout.offset_reset;
                        draw_text(
                            gfx,
                            &off_label,
                            c.x * s,
                            (c.y + 3.5) * s,
                            c.w * s,
                            (c.h - 6.0) * s,
                            10.0 * s,
                            self.lyrics_offset_ms != 0,
                            mul_alpha(
                                if self.lyrics_offset_ms != 0 {
                                    0xFF38BDF8
                                } else {
                                    0xFFB0C0D4
                                },
                                exp_alpha,
                            ),
                            StringAlignmentCenter,
                        );
                        let pl = layout.offset_plus;
                        draw_text(
                            gfx,
                            "+",
                            pl.x * s,
                            (pl.y + 2.0) * s,
                            pl.w * s,
                            (pl.h - 4.0) * s,
                            12.0 * s,
                            true,
                            mul_alpha(
                                if self.hover_zone == HitZone::OffsetPlus {
                                    0xFFFFFFFF
                                } else {
                                    0xFFD0DCEB
                                },
                                exp_alpha,
                            ),
                            StringAlignmentCenter,
                        );
                    }

                    // Top-right Quick Tuck (−) and Collapse (^) buttons
                    draw_circle_btn_alpha(
                        gfx,
                        layout.tuck_btn,
                        s,
                        self.hover_zone == HitZone::QuickTuck,
                        exp_alpha,
                    );
                    draw_minus_icon(gfx, layout.tuck_btn, s, mul_alpha(0xFFD0DCEB, exp_alpha));

                    draw_circle_btn_alpha(
                        gfx,
                        layout.collapse_btn,
                        s,
                        self.hover_zone == HitZone::Collapse,
                        exp_alpha,
                    );
                    draw_chevron_up_icon(
                        gfx,
                        layout.collapse_btn,
                        s,
                        mul_alpha(0xFFD0DCEB, exp_alpha),
                    );

                    // Right-edge 2 vertical pager dots (Song ↔ Lyrics scroll pane indicator)
                    let dot_x = (lw - 9.5) * s;
                    let (d1_h, d1_col) = if self.pane == Pane::Song {
                        (11.0 * s, mul_alpha(0xFF38BDF8, exp_alpha))
                    } else {
                        (5.0 * s, mul_alpha(0x4CFFFFFF, exp_alpha))
                    };
                    let (d2_h, d2_col) = if self.pane == Pane::Lyrics {
                        (11.0 * s, mul_alpha(0xFF38BDF8, exp_alpha))
                    } else {
                        (5.0 * s, mul_alpha(0x4CFFFFFF, exp_alpha))
                    };
                    fill_pill(gfx, dot_x, 82.0 * s, 4.5 * s, d1_h, d1_col);
                    fill_pill(
                        gfx,
                        dot_x,
                        (82.0 + d1_h / s + 5.0) * s,
                        4.5 * s,
                        d2_h,
                        d2_col,
                    );

                    if self.pane == Pane::Lyrics {
                        let pad_x = 18.0 * s;
                        let lw_inner = (lw - 38.0) * s;
                        if let Some(lines) = lyrics_lines {
                            if let Some(idx) = active_idx {
                                if idx > 0
                                    && let Some(prev_l) = lines.get(idx - 1)
                                {
                                    draw_text(
                                        gfx,
                                        &prev_l.s,
                                        pad_x,
                                        56.0 * s,
                                        lw_inner,
                                        18.0 * s,
                                        11.4 * s,
                                        false,
                                        mul_alpha(
                                            if self.hover_zone == HitZone::LyricPrev {
                                                0xFFB8C7D9
                                            } else {
                                                0xFF6B7B90
                                            },
                                            exp_alpha,
                                        ),
                                        StringAlignmentCenter,
                                    );
                                }
                                if let Some(cur_l) = lines.get(idx) {
                                    draw_singalong_line(
                                        gfx,
                                        cur_l,
                                        lines.get(idx + 1).map(|l| l.t),
                                        lyrics_pos,
                                        pad_x,
                                        78.0 * s,
                                        lw_inner,
                                        26.0 * s,
                                        15.2 * s,
                                        true,
                                        exp_alpha,
                                    );
                                }
                                if let Some(next_l) = lines.get(idx + 1) {
                                    draw_text(
                                        gfx,
                                        &next_l.s,
                                        pad_x,
                                        108.0 * s,
                                        lw_inner,
                                        18.0 * s,
                                        11.6 * s,
                                        false,
                                        mul_alpha(
                                            if self.hover_zone == HitZone::LyricNext {
                                                0xFFCDE0F5
                                            } else {
                                                0xFF8394AA
                                            },
                                            exp_alpha,
                                        ),
                                        StringAlignmentCenter,
                                    );
                                }
                            } else {
                                draw_text(
                                    gfx,
                                    "• • •",
                                    pad_x,
                                    78.0 * s,
                                    lw_inner,
                                    26.0 * s,
                                    15.0 * s,
                                    true,
                                    mul_alpha(0xFF8ED0FF, exp_alpha),
                                    StringAlignmentCenter,
                                );
                                if let Some(first) = lines.first() {
                                    draw_text(
                                        gfx,
                                        &first.s,
                                        pad_x,
                                        108.0 * s,
                                        lw_inner,
                                        18.0 * s,
                                        11.6 * s,
                                        false,
                                        mul_alpha(0xFF8394AA, exp_alpha),
                                        StringAlignmentCenter,
                                    );
                                }
                            }
                        } else if let Some(doc) = self.lyrics.as_ref()
                            && doc.status == LyricsStatus::Plain
                            && Some(doc.track_id) == self.playback.track_id
                            && let Some(first) = doc.lines.first()
                        {
                            draw_text(
                                gfx,
                                &first.s,
                                pad_x,
                                78.0 * s,
                                lw_inner,
                                24.0 * s,
                                13.5 * s,
                                true,
                                mul_alpha(0xFFE2ECF8, exp_alpha),
                                StringAlignmentCenter,
                            );
                            draw_text(
                                gfx,
                                "Unsynced lyrics",
                                pad_x,
                                106.0 * s,
                                lw_inner,
                                16.0 * s,
                                10.8 * s,
                                false,
                                mul_alpha(0xFF7B8BA0, exp_alpha),
                                StringAlignmentCenter,
                            );
                        } else {
                            draw_text(
                                gfx,
                                "No synced lyrics for this song",
                                pad_x,
                                84.0 * s,
                                lw_inner,
                                22.0 * s,
                                12.2 * s,
                                false,
                                mul_alpha(0xFF7B8BA0, exp_alpha),
                                StringAlignmentCenter,
                            );
                        }

                        // Thin bottom progress bar in Lyrics pane
                        let dur_ms = self.playback.duration_ms;
                        let pct = if dur_ms > 0 {
                            (live_pos as f32 / dur_ms as f32).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        let pb_x = 18.0 * s;
                        let pb_y = 142.0 * s;
                        let pb_w = (lw - 38.0) * s;
                        let pb_h = 3.2 * s;
                        fill_pill(
                            gfx,
                            pb_x,
                            pb_y,
                            pb_w,
                            pb_h,
                            mul_alpha(0x26FFFFFF, exp_alpha),
                        );
                        if pct > 0.005 {
                            fill_pill(
                                gfx,
                                pb_x,
                                pb_y,
                                (pb_w * pct).max(pb_h),
                                pb_h,
                                mul_alpha(0xFF38BDF8, exp_alpha),
                            );
                        }
                    } else {
                        // 2) Seekbar + elapsed / remaining times (Song pane)
                        let pos_ms = if self.dragging_seek {
                            self.drag_seek_ms
                        } else {
                            self.playback.position_ms
                        };
                        let dur_ms = self.playback.duration_ms;
                        let pct = if dur_ms > 0 {
                            (pos_ms as f32 / dur_ms as f32).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        let st = layout.seek_track;
                        fill_pill(
                            gfx,
                            st.x * s,
                            st.y * s,
                            st.w * s,
                            st.h * s,
                            mul_alpha(0x33FFFFFF, exp_alpha),
                        );
                        if pct > 0.005 {
                            fill_pill(
                                gfx,
                                st.x * s,
                                st.y * s,
                                (st.w * pct * s).max(st.h * s),
                                st.h * s,
                                mul_alpha(0xFFF2F8FF, exp_alpha),
                            );
                        }
                        if self.hover_zone == HitZone::SeekTrack || self.dragging_seek {
                            let knob_r = 5.0 * s;
                            let kx = (st.x + st.w * pct) * s - knob_r;
                            let ky = (st.y + st.h * 0.5) * s - knob_r;
                            fill_circle(
                                gfx,
                                kx,
                                ky,
                                knob_r * 2.0,
                                mul_alpha(0xFFFFFFFF, exp_alpha),
                            );
                        }

                        let elapsed_str = format_mmss(pos_ms);
                        let rem_str = format!("-{}", format_mmss(dur_ms.saturating_sub(pos_ms)));
                        draw_text(
                            gfx,
                            &elapsed_str,
                            st.x * s,
                            68.0 * s,
                            56.0 * s,
                            14.0 * s,
                            10.0 * s,
                            false,
                            mul_alpha(0xFF8C9AAD, exp_alpha),
                            StringAlignmentNear,
                        );
                        draw_text(
                            gfx,
                            &rem_str,
                            (st.x + st.w - 56.0) * s,
                            68.0 * s,
                            56.0 * s,
                            14.0 * s,
                            10.0 * s,
                            false,
                            mul_alpha(0xFF8C9AAD, exp_alpha),
                            StringAlignmentFar,
                        );

                        // 3) Transport row: Shuffle, Prev, Play/Pause, Next, Repeat
                        draw_hover_circle(
                            gfx,
                            layout.shuffle,
                            s,
                            self.hover_zone == HitZone::Shuffle,
                        );
                        draw_shuffle_icon(
                            gfx,
                            layout.shuffle,
                            s,
                            mul_alpha(
                                if self.playback.shuffle {
                                    0xFF38BDF8
                                } else {
                                    0xFFAAB8C9
                                },
                                exp_alpha,
                            ),
                        );

                        draw_hover_circle(gfx, layout.prev, s, self.hover_zone == HitZone::Prev);
                        draw_prev_icon(gfx, layout.prev, s, mul_alpha(0xFFF2F8FF, exp_alpha));

                        let play_bg = if self.hover_zone == HitZone::PlayPause {
                            0xFFFFFFFF
                        } else {
                            0xFFF0F6FC
                        };
                        fill_circle(
                            gfx,
                            layout.play_pause.x * s,
                            layout.play_pause.y * s,
                            layout.play_pause.w * s,
                            mul_alpha(play_bg, exp_alpha),
                        );
                        if is_playing {
                            draw_pause_glyph(
                                gfx,
                                layout.play_pause,
                                s,
                                mul_alpha(0xFF06080C, exp_alpha),
                            );
                        } else {
                            draw_play_glyph(
                                gfx,
                                layout.play_pause,
                                s,
                                mul_alpha(0xFF06080C, exp_alpha),
                            );
                        }

                        draw_hover_circle(gfx, layout.next, s, self.hover_zone == HitZone::Next);
                        draw_next_icon(gfx, layout.next, s, mul_alpha(0xFFF2F8FF, exp_alpha));

                        draw_hover_circle(
                            gfx,
                            layout.repeat,
                            s,
                            self.hover_zone == HitZone::Repeat,
                        );
                        let rep_active = self.playback.repeat_mode != RepeatMode::Off;
                        draw_repeat_icon(
                            gfx,
                            layout.repeat,
                            s,
                            mul_alpha(if rep_active { 0xFF38BDF8 } else { 0xFFAAB8C9 }, exp_alpha),
                            self.playback.repeat_mode == RepeatMode::One,
                        );

                        // 4) Bottom utility row: Hover Volume (left) + ❤️ Like (right)
                        let vol = if self.dragging_volume {
                            self.drag_volume
                        } else {
                            self.playback.volume
                        };
                        let muted = vol <= 0.01;
                        draw_circle_btn_alpha(
                            gfx,
                            layout.vol_btn,
                            s,
                            self.hover_zone == HitZone::VolumeBtn || self.vol_hover,
                            exp_alpha,
                        );
                        draw_volume_icon(
                            gfx,
                            layout.vol_btn,
                            s,
                            muted,
                            mul_alpha(0xFFD8E4F2, exp_alpha),
                        );

                        if self.vol_hover || self.dragging_volume {
                            let vp = layout.vol_pill;
                            fill_pill(
                                gfx,
                                vp.x * s,
                                vp.y * s,
                                vp.w * s,
                                vp.h * s,
                                mul_alpha(0xFF141922, exp_alpha),
                            );
                            stroke_pill(
                                gfx,
                                vp.x * s,
                                vp.y * s,
                                vp.w * s,
                                vp.h * s,
                                1.0 * s,
                                mul_alpha(0x33FFFFFF, exp_alpha),
                            );

                            let vb = layout.vol_bar;
                            fill_pill(
                                gfx,
                                vb.x * s,
                                vb.y * s,
                                vb.w * s,
                                vb.h * s,
                                mul_alpha(0x33FFFFFF, exp_alpha),
                            );
                            if vol > 0.01 {
                                fill_pill(
                                    gfx,
                                    vb.x * s,
                                    vb.y * s,
                                    (vb.w * vol * s).max(vb.h * s),
                                    vb.h * s,
                                    mul_alpha(0xFFF2F8FF, exp_alpha),
                                );
                            }
                            let kr = 4.2 * s;
                            fill_circle(
                                gfx,
                                (vb.x + vb.w * vol) * s - kr,
                                (vb.y + vb.h * 0.5) * s - kr,
                                kr * 2.0,
                                mul_alpha(0xFFFFFFFF, exp_alpha),
                            );
                            let pct_str = format!("{}%", (vol * 100.0).round() as u32);
                            draw_text(
                                gfx,
                                &pct_str,
                                (vb.x + vb.w + 4.0) * s,
                                (vp.y + 5.5) * s,
                                32.0 * s,
                                14.0 * s,
                                9.8 * s,
                                false,
                                mul_alpha(0xFFB8C7D9, exp_alpha),
                                StringAlignmentFar,
                            );
                        }

                        // Right: ❤️ Like toggle button
                        let liked = self.is_liked();
                        draw_circle_btn_alpha(
                            gfx,
                            layout.like_btn,
                            s,
                            self.hover_zone == HitZone::Like,
                            exp_alpha,
                        );
                        draw_heart_icon(
                            gfx,
                            layout.like_btn,
                            s,
                            liked,
                            mul_alpha(if liked { 0xFFFB7185 } else { 0xFFD8E4F2 }, exp_alpha),
                        );
                    }
                }

                // Draw crisp notch border cleanly on top of clipped content.
                GdipResetClip(gfx);
                if !notch_path.is_null() {
                    let mut border_pen: *mut GpPen = null_mut();
                    GdipCreatePen1(0x2EFFFFFF, 1.0 * s, UnitPixel, &mut border_pen);
                    GdipDrawPath(gfx, border_pen, notch_path);
                    GdipDeletePen(border_pen);
                    GdipDeletePath(notch_path);
                }
            }
        }
    }

    struct ExpandedLayout {
        cover: FRect,
        open_main: FRect,
        tuck_btn: FRect,
        collapse_btn: FRect,
        seek_track: FRect,
        seek_hit: FRect,
        shuffle: FRect,
        prev: FRect,
        play_pause: FRect,
        next: FRect,
        repeat: FRect,
        vol_btn: FRect,
        vol_pill: FRect,
        vol_bar: FRect,
        vol_slider_hit: FRect,
        vol_area_open: FRect,
        like_btn: FRect,
        dot_song_hit: FRect,
        dot_lyrics_hit: FRect,
        lyric_prev_hit: FRect,
        lyric_next_hit: FRect,
        offset_pill: FRect,
        offset_minus: FRect,
        offset_reset: FRect,
        offset_plus: FRect,
    }

    impl ExpandedLayout {
        fn new(w: f32) -> Self {
            let pad = 16.0;
            let right_pad = 22.0;
            let cover = FRect {
                x: pad,
                y: 10.0,
                w: 36.0,
                h: 36.0,
            };
            let collapse_btn = FRect {
                x: w - right_pad - 24.0,
                y: 14.0,
                w: 24.0,
                h: 24.0,
            };
            let tuck_btn = FRect {
                x: collapse_btn.x - 30.0,
                y: 14.0,
                w: 24.0,
                h: 24.0,
            };
            let offset_pill = FRect {
                x: tuck_btn.x - 86.0,
                y: 14.0,
                w: 80.0,
                h: 24.0,
            };
            let offset_minus = FRect {
                x: offset_pill.x,
                y: offset_pill.y,
                w: 22.0,
                h: offset_pill.h,
            };
            let offset_reset = FRect {
                x: offset_pill.x + 22.0,
                y: offset_pill.y,
                w: 36.0,
                h: offset_pill.h,
            };
            let offset_plus = FRect {
                x: offset_pill.x + 58.0,
                y: offset_pill.y,
                w: 22.0,
                h: offset_pill.h,
            };
            let open_main = FRect {
                x: pad - 2.0,
                y: 6.0,
                w: (tuck_btn.x - pad - 6.0).max(80.0),
                h: 44.0,
            };

            let seek_track = FRect {
                x: pad,
                y: 59.0,
                w: w - pad - right_pad,
                h: 4.0,
            };
            let seek_hit = FRect {
                x: pad - 4.0,
                y: 51.0,
                w: seek_track.w + 8.0,
                h: 20.0,
            };

            let cx = (w - 6.0) * 0.5;
            let ty = 84.0;
            let play_pause = FRect {
                x: cx - 17.0,
                y: ty,
                w: 34.0,
                h: 34.0,
            };
            let prev = FRect {
                x: cx - 58.0,
                y: ty + 3.0,
                w: 28.0,
                h: 28.0,
            };
            let next = FRect {
                x: cx + 30.0,
                y: ty + 3.0,
                w: 28.0,
                h: 28.0,
            };
            let shuffle = FRect {
                x: cx - 96.0,
                y: ty + 3.0,
                w: 28.0,
                h: 28.0,
            };
            let repeat = FRect {
                x: cx + 68.0,
                y: ty + 3.0,
                w: 28.0,
                h: 28.0,
            };

            let by = 124.0;
            let vol_btn = FRect {
                x: pad,
                y: by,
                w: 26.0,
                h: 26.0,
            };
            let vol_pill = FRect {
                x: vol_btn.x + vol_btn.w + 6.0,
                y: by + 1.0,
                w: 146.0,
                h: 24.0,
            };
            let vol_bar = FRect {
                x: vol_pill.x + 10.0,
                y: vol_pill.y + 10.0,
                w: 94.0,
                h: 4.0,
            };
            let vol_slider_hit = FRect {
                x: vol_pill.x + 4.0,
                y: vol_pill.y - 2.0,
                w: vol_pill.w - 4.0,
                h: vol_pill.h + 4.0,
            };
            let vol_area_open = FRect {
                x: vol_btn.x - 4.0,
                y: by - 4.0,
                w: vol_btn.w + 6.0 + vol_pill.w + 8.0,
                h: 34.0,
            };
            let like_btn = FRect {
                x: w - right_pad - 26.0,
                y: by,
                w: 26.0,
                h: 26.0,
            };
            let dot_song_hit = FRect {
                x: w - 18.0,
                y: 74.0,
                w: 18.0,
                h: 20.0,
            };
            let dot_lyrics_hit = FRect {
                x: w - 18.0,
                y: 94.0,
                w: 18.0,
                h: 22.0,
            };
            let lyric_prev_hit = FRect {
                x: pad,
                y: 54.0,
                w: w - pad - right_pad,
                h: 22.0,
            };
            let lyric_next_hit = FRect {
                x: pad,
                y: 106.0,
                w: w - pad - right_pad,
                h: 22.0,
            };

            Self {
                cover,
                open_main,
                tuck_btn,
                collapse_btn,
                seek_track,
                seek_hit,
                shuffle,
                prev,
                play_pause,
                next,
                repeat,
                vol_btn,
                vol_pill,
                vol_bar,
                vol_slider_hit,
                vol_area_open,
                like_btn,
                dot_song_hit,
                dot_lyrics_hit,
                lyric_prev_hit,
                lyric_next_hit,
                offset_pill,
                offset_minus,
                offset_reset,
                offset_plus,
            }
        }
    }

    fn active_lyric_index(lines: &[LyricsLine], pos_ms: u64) -> Option<usize> {
        let idx = lines.partition_point(|l| l.t <= pos_ms);
        idx.checked_sub(1)
    }

    fn mul_alpha(argb: u32, alpha: f32) -> u32 {
        let orig_a = ((argb >> 24) & 0xFF) as f32;
        let next_a = (orig_a * alpha.clamp(0.0, 1.0)).round().clamp(0.0, 255.0) as u32;
        (argb & 0x00FF_FFFF) | (next_a << 24)
    }

    /// Renders a live singalong lyric line with word-level sky-blue karaoke highlight.
    /// When a line is wider than the available slot, smoothly scrolls like running text
    /// following the currently sung word (or line duration for line-only LRC).
    #[allow(clippy::too_many_arguments)]
    unsafe fn draw_singalong_line(
        gfx: *mut GpGraphics,
        line: &LyricsLine,
        next_line_t: Option<u64>,
        pos_ms: u64,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        font_px: f32,
        centered: bool,
        alpha: f32,
    ) {
        unsafe {
            let align = if centered {
                StringAlignmentCenter
            } else {
                StringAlignmentNear
            };

            let family_name: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
            let mut family: *mut GpFontFamily = null_mut();
            if GdipCreateFontFamilyFromName(family_name.as_ptr(), null_mut(), &mut family) != 0
                || family.is_null()
            {
                draw_text(
                    gfx,
                    &line.s,
                    x,
                    y,
                    w,
                    h,
                    font_px,
                    true,
                    mul_alpha(0xFFFFFFFF, alpha),
                    align,
                );
                return;
            }
            let mut font: *mut GpFont = null_mut();
            if GdipCreateFont(family, font_px, FontStyleBold, UnitPixel, &mut font) != 0
                || font.is_null()
            {
                GdipDeleteFontFamily(family);
                draw_text(
                    gfx,
                    &line.s,
                    x,
                    y,
                    w,
                    h,
                    font_px,
                    true,
                    mul_alpha(0xFFFFFFFF, alpha),
                    align,
                );
                return;
            }

            let mut generic_typo: *mut GpStringFormat = null_mut();
            let mut fmt: *mut GpStringFormat = null_mut();
            if GdipStringFormatGetGenericTypographic(&mut generic_typo) == 0
                && !generic_typo.is_null()
                && GdipCloneStringFormat(generic_typo, &mut fmt) == 0
                && !fmt.is_null()
            {
                let mut flags: i32 = 0;
                GdipGetStringFormatFlags(fmt, &mut flags);
                GdipSetStringFormatFlags(
                    fmt,
                    flags | StringFormatFlagsNoWrap | StringFormatFlagsMeasureTrailingSpaces,
                );
            } else {
                GdipCreateStringFormat(
                    StringFormatFlagsNoWrap | StringFormatFlagsMeasureTrailingSpaces,
                    0,
                    &mut fmt,
                );
            }
            GdipSetStringFormatAlign(fmt, StringAlignmentNear);
            GdipSetStringFormatLineAlign(fmt, StringAlignmentCenter);

            let layout_box = RectF {
                X: 0.0,
                Y: 0.0,
                Width: 8000.0,
                Height: h,
            };

            // Case 1: Word/syllable-timed karaoke line -> draw the FULL line as one
            // string (preserving 100% native Segoe UI kerning and spaces) and clip
            // cleanly into sung (white), active (sky blue), and upcoming (gray) bands.
            if let Some(words) = line.words.as_ref().filter(|ws| !ws.is_empty()) {
                let mut full_wide: Vec<u16> = Vec::new();
                let mut sung_u16: usize = 0;
                let mut active_end_u16: usize = 0;
                let mut active_frac: f32 = 0.0;

                for (idx, word) in words.iter().enumerate() {
                    let start_u16 = full_wide.len();
                    full_wide.extend(word.s.encode_utf16());
                    let end_u16 = full_wide.len();

                    let end_t = word
                        .d
                        .map(|d| word.t.saturating_add(d.max(80)))
                        .or_else(|| words.get(idx + 1).map(|nw| nw.t))
                        .or(next_line_t)
                        .unwrap_or_else(|| word.t.saturating_add(500));

                    if pos_ms >= end_t {
                        sung_u16 = end_u16;
                        if active_end_u16 < end_u16 {
                            active_end_u16 = end_u16;
                            active_frac = 1.0;
                        }
                    } else if pos_ms >= word.t {
                        if sung_u16 < start_u16 {
                            sung_u16 = start_u16;
                        }
                        active_end_u16 = end_u16;
                        let span_ms = end_t.saturating_sub(word.t).max(1) as f32;
                        active_frac =
                            ((pos_ms.saturating_sub(word.t)) as f32 / span_ms).clamp(0.0, 1.0);
                    }
                }
                if active_end_u16 < sung_u16 {
                    active_end_u16 = sung_u16;
                }

                let measure_prefix = |len: usize| -> f32 {
                    if len == 0 {
                        return 0.0;
                    }
                    let mut b = RectF {
                        X: 0.0,
                        Y: 0.0,
                        Width: 0.0,
                        Height: 0.0,
                    };
                    GdipMeasureString(
                        gfx,
                        full_wide.as_ptr(),
                        len as i32,
                        font,
                        &layout_box,
                        fmt,
                        &mut b,
                        null_mut(),
                        null_mut(),
                    );
                    b.Width
                };

                let total_w = measure_prefix(full_wide.len());
                let sung_x = measure_prefix(sung_u16);
                let active_x = if active_end_u16 == sung_u16 {
                    sung_x
                } else {
                    measure_prefix(active_end_u16)
                };
                let focus_x = sung_x + (active_x - sung_x) * active_frac;

                let scroll_x = if total_w > w {
                    let max_scroll = (total_w - w + font_px * 0.35).max(0.0);
                    (focus_x - w * 0.38).clamp(0.0, max_scroll)
                } else {
                    0.0
                };

                let origin_x = if total_w <= w && centered {
                    x + (w - total_w) * 0.5
                } else {
                    x - scroll_x
                };

                let draw_rect = RectF {
                    X: origin_x,
                    Y: y,
                    Width: total_w + font_px,
                    Height: h,
                };

                let draw_clipped_band = |clip_l: f32, clip_r: f32, argb: u32| {
                    let l = clip_l.max(x);
                    let r = clip_r.min(x + w);
                    if r <= l {
                        return;
                    }
                    let mut clip_state: u32 = 0;
                    GdipSaveGraphics(gfx, &mut clip_state);
                    GdipSetClipRect(gfx, l, y, r - l, h, CombineModeReplace);
                    let mut brush: *mut GpSolidFill = null_mut();
                    GdipCreateSolidFill(mul_alpha(argb, alpha), &mut brush);
                    GdipDrawString(
                        gfx,
                        full_wide.as_ptr(),
                        full_wide.len() as i32,
                        font,
                        &draw_rect,
                        fmt,
                        brush.cast(),
                    );
                    GdipDeleteBrush(brush.cast());
                    GdipRestoreGraphics(gfx, clip_state);
                };

                // Upcoming (gray), active syllable/word (sky blue), sung (white).
                draw_clipped_band(origin_x + active_x, x + w, 0xFF7D8DA1);
                if active_x > sung_x {
                    draw_clipped_band(origin_x + sung_x, origin_x + active_x, 0xFF38BDF8);
                }
                if sung_x > 0.0 {
                    draw_clipped_band(x, origin_x + sung_x, 0xFFFFFFFF);
                }

                GdipDeleteStringFormat(fmt);
                GdipDeleteFont(font);
                GdipDeleteFontFamily(family);
                return;
            }

            // Case 2: Line-only synced LRC -> smooth running text paced to the line's duration.
            let wide: Vec<u16> = line.s.encode_utf16().collect();
            let mut bounds = RectF {
                X: 0.0,
                Y: 0.0,
                Width: 0.0,
                Height: 0.0,
            };
            GdipMeasureString(
                gfx,
                wide.as_ptr(),
                wide.len() as i32,
                font,
                &layout_box,
                fmt,
                &mut bounds,
                null_mut(),
                null_mut(),
            );
            let total_w = bounds.Width;

            let origin_x = if total_w > w {
                let max_scroll = (total_w - w + font_px * 0.25).max(0.0);
                let line_dur_ms = next_line_t
                    .map(|nt| nt.saturating_sub(line.t))
                    .filter(|&d| d > 400)
                    .unwrap_or(4_500)
                    .clamp(1_200, 12_000) as f32;
                let raw_t = (pos_ms.saturating_sub(line.t) as f32 / line_dur_ms).clamp(0.0, 1.0);
                let scroll_t = ((raw_t - 0.10) / 0.78).clamp(0.0, 1.0);
                x - max_scroll * scroll_t
            } else if centered {
                x + (w - total_w) * 0.5
            } else {
                x
            };

            let mut clip_state: u32 = 0;
            GdipSaveGraphics(gfx, &mut clip_state);
            GdipSetClipRect(gfx, x, y, w, h, CombineModeReplace);
            let mut brush: *mut GpSolidFill = null_mut();
            GdipCreateSolidFill(mul_alpha(0xFFFFFFFF, alpha), &mut brush);
            let rect = RectF {
                X: origin_x,
                Y: y,
                Width: total_w + font_px,
                Height: h,
            };
            GdipDrawString(
                gfx,
                wide.as_ptr(),
                wide.len() as i32,
                font,
                &rect,
                fmt,
                brush.cast(),
            );
            GdipDeleteBrush(brush.cast());
            GdipRestoreGraphics(gfx, clip_state);

            GdipDeleteStringFormat(fmt);
            GdipDeleteFont(font);
            GdipDeleteFontFamily(family);
        }
    }

    fn format_mmss(ms: u64) -> String {
        let secs = ms / 1000;
        format!("{}:{:02}", secs / 60, secs % 60)
    }

    fn downsize_google_url(url: &str) -> String {
        if (url.contains("googleusercontent.com") || url.contains("ggpht.com"))
            && let Some(pos) = url.find("=w")
        {
            let tail = &url[pos + 2..];
            if let Some(h_pos) = tail.find("-h") {
                let after_h = &tail[h_pos + 2..];
                let digits_len = after_h.bytes().take_while(|b| b.is_ascii_digit()).count();
                if digits_len > 0 {
                    let rest = &after_h[digits_len..];
                    return format!("{}=w160-h160{}", &url[..pos], rest);
                }
            }
        }
        url.to_string()
    }

    fn fetch_artwork_bytes(
        db: &Database,
        track_id: i64,
        thumb_url: Option<&str>,
    ) -> Option<Vec<u8>> {
        if track_id > 0
            && let Ok(Some(art)) = db.artwork_for_track(track_id)
        {
            return Some(art.bytes);
        }
        let url = thumb_url?;
        if !url.starts_with("https://") {
            return None;
        }
        let sized = downsize_google_url(url);
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(6))
            .user_agent("Muse/0.1.0")
            .build()
            .ok()?;
        let resp = client
            .get(&sized)
            .header("Accept", "image/jpeg, image/png;q=0.9, */*;q=0.5")
            .send()
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let bytes = resp.bytes().ok()?;
        if bytes.is_empty() || bytes.len() > 2 * 1024 * 1024 {
            return None;
        }
        Some(bytes.to_vec())
    }

    fn decode_bitmap_gdiplus(bytes: &[u8]) -> *mut GpBitmap {
        if bytes.is_empty() {
            return null_mut();
        }
        unsafe {
            let hglobal = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
            if hglobal.is_null() {
                return null_mut();
            }
            let ptr = GlobalLock(hglobal);
            if ptr.is_null() {
                return null_mut();
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast::<u8>(), bytes.len());
            GlobalUnlock(hglobal);

            let mut stream: *mut c_void = null_mut();
            // fDeleteOnRelease = 1: releasing the IStream frees hglobal automatically.
            if CreateStreamOnHGlobal(hglobal, 1, &mut stream) != 0 || stream.is_null() {
                return null_mut();
            }
            let mut bmp: *mut GpBitmap = null_mut();
            let status = GdipCreateBitmapFromStream(stream, &mut bmp);

            // Standard COM IUnknown::Release is vtable slot 2.
            let vtbl = *(stream as *const *const usize);
            let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                std::mem::transmute(*vtbl.add(2));
            release(stream);

            if status == 0 { bmp } else { null_mut() }
        }
    }

    fn is_other_app_fullscreen(island_hwnd: HWND) -> bool {
        unsafe {
            let mut state: i32 = 0;
            if SHQueryUserNotificationState(&mut state) == 0
                && matches!(
                    state,
                    QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE
                )
            {
                return true;
            }
            let fg = GetForegroundWindow();
            if fg.is_null()
                || fg == island_hwnd
                || fg == GetDesktopWindow()
                || fg == GetShellWindow()
            {
                return false;
            }
            let mut rc: RECT = zeroed();
            if GetWindowRect(fg, &mut rc) == 0 {
                return false;
            }
            let sw = GetSystemMetrics(SM_CXSCREEN);
            let sh = GetSystemMetrics(SM_CYSCREEN);
            rc.left <= 0 && rc.top <= 0 && rc.right >= sw && rc.bottom >= sh
        }
    }

    // ---- GDI+ drawing helpers (all resources deleted before return) ----

    unsafe fn create_notch_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> *mut GpPath {
        unsafe {
            let mut path: *mut GpPath = null_mut();
            if GdipCreatePath(FillModeAlternate, &mut path) != 0 || path.is_null() {
                return null_mut();
            }
            let r = r.min(h * 0.5).min(w * 0.5);
            let d = r * 2.0;
            // Flat top edge flush with top of monitor, rounded bottom-right & bottom-left corners.
            GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
            GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
            // Close back up to top-left & top-right cleanly via zero-radius top arcs.
            GdipAddPathArc(path, x, y, 0.5, 0.5, 180.0, 90.0);
            GdipAddPathArc(path, x + w - 0.5, y, 0.5, 0.5, 270.0, 90.0);
            GdipClosePathFigure(path);
            path
        }
    }

    unsafe fn create_round_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> *mut GpPath {
        unsafe {
            let mut path: *mut GpPath = null_mut();
            if GdipCreatePath(FillModeAlternate, &mut path) != 0 || path.is_null() {
                return null_mut();
            }
            let r = r.min(w * 0.5).min(h * 0.5).max(0.5);
            let d = r * 2.0;
            GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
            GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
            GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
            GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
            GdipClosePathFigure(path);
            path
        }
    }

    unsafe fn fill_pill(gfx: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, argb: u32) {
        unsafe {
            let path = create_round_rect(x, y, w, h, h * 0.5);
            if path.is_null() {
                return;
            }
            let mut brush: *mut GpSolidFill = null_mut();
            GdipCreateSolidFill(argb, &mut brush);
            GdipFillPath(gfx, brush.cast(), path);
            GdipDeleteBrush(brush.cast());
            GdipDeletePath(path);
        }
    }

    unsafe fn stroke_pill(
        gfx: *mut GpGraphics,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        width: f32,
        argb: u32,
    ) {
        unsafe {
            let path = create_round_rect(x, y, w, h, h * 0.5);
            if path.is_null() {
                return;
            }
            let mut pen: *mut GpPen = null_mut();
            GdipCreatePen1(argb, width, UnitPixel, &mut pen);
            GdipDrawPath(gfx, pen, path);
            GdipDeletePen(pen);
            GdipDeletePath(path);
        }
    }

    unsafe fn fill_circle(gfx: *mut GpGraphics, x: f32, y: f32, d: f32, argb: u32) {
        unsafe {
            let mut brush: *mut GpSolidFill = null_mut();
            GdipCreateSolidFill(argb, &mut brush);
            GdipFillEllipse(gfx, brush.cast(), x, y, d, d);
            GdipDeleteBrush(brush.cast());
        }
    }

    unsafe fn draw_circle_btn_alpha(
        gfx: *mut GpGraphics,
        rect: FRect,
        s: f32,
        hovered: bool,
        alpha: f32,
    ) {
        unsafe {
            let bg = mul_alpha(if hovered { 0x33FFFFFF } else { 0x18FFFFFF }, alpha);
            fill_circle(gfx, rect.x * s, rect.y * s, rect.w * s, bg);
            let mut pen: *mut GpPen = null_mut();
            GdipCreatePen1(
                mul_alpha(if hovered { 0x48FFFFFF } else { 0x24FFFFFF }, alpha),
                1.0 * s,
                UnitPixel,
                &mut pen,
            );
            GdipDrawEllipse(gfx, pen, rect.x * s, rect.y * s, rect.w * s, rect.h * s);
            GdipDeletePen(pen);
        }
    }

    unsafe fn draw_hover_circle(gfx: *mut GpGraphics, rect: FRect, s: f32, hovered: bool) {
        if !hovered {
            return;
        }
        unsafe {
            fill_circle(gfx, rect.x * s, rect.y * s, rect.w * s, 0x26FFFFFF);
        }
    }

    unsafe fn draw_cover(
        gfx: *mut GpGraphics,
        bmp: *mut GpBitmap,
        x: f32,
        y: f32,
        size: f32,
        radius: f32,
        s: f32,
    ) {
        unsafe {
            let clip = create_round_rect(x, y, size, size, radius);
            if !clip.is_null() {
                GdipSetClipPath(gfx, clip, CombineModeReplace);
            }
            if !bmp.is_null() {
                GdipDrawImageRectI(
                    gfx,
                    bmp.cast(),
                    x.round() as i32,
                    y.round() as i32,
                    size.round() as i32,
                    size.round() as i32,
                );
            } else {
                let mut bg: *mut GpSolidFill = null_mut();
                GdipCreateSolidFill(0xFF151C26, &mut bg);
                GdipFillRectangle(gfx, bg.cast(), x, y, size, size);
                GdipDeleteBrush(bg.cast());

                // Simple crisp music note placeholder
                let mut pen: *mut GpPen = null_mut();
                GdipCreatePen1(0xFF8ED0FF, 1.6 * s, UnitPixel, &mut pen);
                GdipDrawLine(
                    gfx,
                    pen,
                    x + size * 0.42,
                    y + size * 0.65,
                    x + size * 0.42,
                    y + size * 0.30,
                );
                GdipDrawLine(
                    gfx,
                    pen,
                    x + size * 0.42,
                    y + size * 0.30,
                    x + size * 0.68,
                    y + size * 0.25,
                );
                GdipDrawLine(
                    gfx,
                    pen,
                    x + size * 0.68,
                    y + size * 0.25,
                    x + size * 0.68,
                    y + size * 0.58,
                );
                GdipDeletePen(pen);
                fill_circle(
                    gfx,
                    x + size * 0.28,
                    y + size * 0.58,
                    size * 0.16,
                    0xFF8ED0FF,
                );
                fill_circle(
                    gfx,
                    x + size * 0.54,
                    y + size * 0.52,
                    size * 0.16,
                    0xFF8ED0FF,
                );
            }
            GdipResetClip(gfx);
            if !clip.is_null() {
                let mut pen: *mut GpPen = null_mut();
                GdipCreatePen1(0x28FFFFFF, 1.0 * s, UnitPixel, &mut pen);
                GdipDrawPath(gfx, pen, clip);
                GdipDeletePen(pen);
                GdipDeletePath(clip);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn draw_text(
        gfx: *mut GpGraphics,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        font_px: f32,
        bold: bool,
        argb: u32,
        align: i32,
    ) {
        unsafe {
            let family_name: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
            let mut family: *mut GpFontFamily = null_mut();
            if GdipCreateFontFamilyFromName(family_name.as_ptr(), null_mut(), &mut family) != 0
                || family.is_null()
            {
                return;
            }
            let mut font: *mut GpFont = null_mut();
            let style = if bold {
                FontStyleBold
            } else {
                FontStyleRegular
            };
            if GdipCreateFont(family, font_px, style, UnitPixel, &mut font) == 0 && !font.is_null()
            {
                let mut fmt: *mut GpStringFormat = null_mut();
                GdipCreateStringFormat(StringFormatFlagsNoWrap, 0, &mut fmt);
                GdipSetStringFormatAlign(fmt, align);
                GdipSetStringFormatLineAlign(fmt, StringAlignmentCenter);
                GdipSetStringFormatTrimming(fmt, StringTrimmingEllipsisCharacter);

                let mut brush: *mut GpSolidFill = null_mut();
                GdipCreateSolidFill(argb, &mut brush);

                let wide: Vec<u16> = text.encode_utf16().collect();
                let rect = RectF {
                    X: x,
                    Y: y,
                    Width: w,
                    Height: h,
                };
                GdipDrawString(
                    gfx,
                    wide.as_ptr(),
                    wide.len() as i32,
                    font,
                    &rect,
                    fmt,
                    brush.cast(),
                );

                GdipDeleteBrush(brush.cast());
                GdipDeleteStringFormat(fmt);
                GdipDeleteFont(font);
            }
            GdipDeleteFontFamily(family);
        }
    }

    unsafe fn make_round_pen(argb: u32, width: f32) -> *mut GpPen {
        unsafe {
            let mut pen: *mut GpPen = null_mut();
            GdipCreatePen1(argb, width, UnitPixel, &mut pen);
            GdipSetPenStartCap(pen, LineCapRound);
            GdipSetPenEndCap(pen, LineCapRound);
            pen
        }
    }

    unsafe fn draw_minus_icon(gfx: *mut GpGraphics, r: FRect, s: f32, argb: u32) {
        unsafe {
            let pen = make_round_pen(argb, 1.6 * s);
            let cy = (r.y + r.h * 0.5) * s;
            GdipDrawLine(gfx, pen, (r.x + 7.5) * s, cy, (r.x + r.w - 7.5) * s, cy);
            GdipDeletePen(pen);
        }
    }

    unsafe fn draw_chevron_up_icon(gfx: *mut GpGraphics, r: FRect, s: f32, argb: u32) {
        unsafe {
            let pen = make_round_pen(argb, 1.6 * s);
            let cx = (r.x + r.w * 0.5) * s;
            let cy = (r.y + r.h * 0.5) * s;
            GdipDrawLine(gfx, pen, cx - 4.0 * s, cy + 1.8 * s, cx, cy - 2.2 * s);
            GdipDrawLine(gfx, pen, cx, cy - 2.2 * s, cx + 4.0 * s, cy + 1.8 * s);
            GdipDeletePen(pen);
        }
    }

    unsafe fn draw_play_glyph(gfx: *mut GpGraphics, r: FRect, s: f32, argb: u32) {
        unsafe {
            let cx = (r.x + r.w * 0.5 + 1.2) * s;
            let cy = (r.y + r.h * 0.5) * s;
            let pts = [
                PointF {
                    X: cx - 4.8 * s,
                    Y: cy - 6.2 * s,
                },
                PointF {
                    X: cx + 6.0 * s,
                    Y: cy,
                },
                PointF {
                    X: cx - 4.8 * s,
                    Y: cy + 6.2 * s,
                },
            ];
            let mut brush: *mut GpSolidFill = null_mut();
            GdipCreateSolidFill(argb, &mut brush);
            GdipFillPolygon(gfx, brush.cast(), pts.as_ptr(), 3, FillModeAlternate);
            GdipDeleteBrush(brush.cast());
        }
    }

    unsafe fn draw_pause_glyph(gfx: *mut GpGraphics, r: FRect, s: f32, argb: u32) {
        unsafe {
            let cx = (r.x + r.w * 0.5) * s;
            let cy = (r.y + r.h * 0.5) * s;
            let bw = 3.2 * s;
            let bh = 11.5 * s;
            fill_pill(gfx, cx - 4.5 * s, cy - bh * 0.5, bw, bh, argb);
            fill_pill(gfx, cx + 1.3 * s, cy - bh * 0.5, bw, bh, argb);
        }
    }

    unsafe fn draw_prev_icon(gfx: *mut GpGraphics, r: FRect, s: f32, argb: u32) {
        unsafe {
            let cx = (r.x + r.w * 0.5) * s;
            let cy = (r.y + r.h * 0.5) * s;
            let mut brush: *mut GpSolidFill = null_mut();
            GdipCreateSolidFill(argb, &mut brush);
            GdipFillRectangle(
                gfx,
                brush.cast(),
                cx - 6.2 * s,
                cy - 5.2 * s,
                2.0 * s,
                10.4 * s,
            );
            let pts = [
                PointF {
                    X: cx - 3.6 * s,
                    Y: cy,
                },
                PointF {
                    X: cx + 5.8 * s,
                    Y: cy - 5.4 * s,
                },
                PointF {
                    X: cx + 5.8 * s,
                    Y: cy + 5.4 * s,
                },
            ];
            GdipFillPolygon(gfx, brush.cast(), pts.as_ptr(), 3, FillModeAlternate);
            GdipDeleteBrush(brush.cast());
        }
    }

    unsafe fn draw_next_icon(gfx: *mut GpGraphics, r: FRect, s: f32, argb: u32) {
        unsafe {
            let cx = (r.x + r.w * 0.5) * s;
            let cy = (r.y + r.h * 0.5) * s;
            let mut brush: *mut GpSolidFill = null_mut();
            GdipCreateSolidFill(argb, &mut brush);
            GdipFillRectangle(
                gfx,
                brush.cast(),
                cx + 4.2 * s,
                cy - 5.2 * s,
                2.0 * s,
                10.4 * s,
            );
            let pts = [
                PointF {
                    X: cx + 3.6 * s,
                    Y: cy,
                },
                PointF {
                    X: cx - 5.8 * s,
                    Y: cy - 5.4 * s,
                },
                PointF {
                    X: cx - 5.8 * s,
                    Y: cy + 5.4 * s,
                },
            ];
            GdipFillPolygon(gfx, brush.cast(), pts.as_ptr(), 3, FillModeAlternate);
            GdipDeleteBrush(brush.cast());
        }
    }

    unsafe fn draw_shuffle_icon(gfx: *mut GpGraphics, r: FRect, s: f32, argb: u32) {
        unsafe {
            let cx = (r.x + r.w * 0.5) * s;
            let cy = (r.y + r.h * 0.5) * s;
            let pen = make_round_pen(argb, 1.5 * s);
            GdipDrawLine(
                gfx,
                pen,
                cx - 6.0 * s,
                cy - 3.5 * s,
                cx - 2.0 * s,
                cy - 3.5 * s,
            );
            GdipDrawLine(
                gfx,
                pen,
                cx - 2.0 * s,
                cy - 3.5 * s,
                cx + 2.5 * s,
                cy + 3.5 * s,
            );
            GdipDrawLine(
                gfx,
                pen,
                cx + 2.5 * s,
                cy + 3.5 * s,
                cx + 6.0 * s,
                cy + 3.5 * s,
            );
            GdipDrawLine(
                gfx,
                pen,
                cx - 6.0 * s,
                cy + 3.5 * s,
                cx - 2.0 * s,
                cy + 3.5 * s,
            );
            GdipDrawLine(
                gfx,
                pen,
                cx - 2.0 * s,
                cy + 3.5 * s,
                cx + 2.5 * s,
                cy - 3.5 * s,
            );
            GdipDrawLine(
                gfx,
                pen,
                cx + 2.5 * s,
                cy - 3.5 * s,
                cx + 6.0 * s,
                cy - 3.5 * s,
            );
            // Tiny arrowheads
            GdipDrawLine(
                gfx,
                pen,
                cx + 4.0 * s,
                cy - 5.5 * s,
                cx + 6.0 * s,
                cy - 3.5 * s,
            );
            GdipDrawLine(
                gfx,
                pen,
                cx + 4.0 * s,
                cy - 1.5 * s,
                cx + 6.0 * s,
                cy - 3.5 * s,
            );
            GdipDrawLine(
                gfx,
                pen,
                cx + 4.0 * s,
                cy + 1.5 * s,
                cx + 6.0 * s,
                cy + 3.5 * s,
            );
            GdipDrawLine(
                gfx,
                pen,
                cx + 4.0 * s,
                cy + 5.5 * s,
                cx + 6.0 * s,
                cy + 3.5 * s,
            );
            GdipDeletePen(pen);
        }
    }

    unsafe fn draw_repeat_icon(gfx: *mut GpGraphics, r: FRect, s: f32, argb: u32, is_one: bool) {
        unsafe {
            let cx = (r.x + r.w * 0.5) * s;
            let cy = (r.y + r.h * 0.5) * s;
            let pen = make_round_pen(argb, 1.5 * s);
            GdipDrawLine(
                gfx,
                pen,
                cx - 5.5 * s,
                cy - 3.5 * s,
                cx + 5.5 * s,
                cy - 3.5 * s,
            );
            GdipDrawLine(
                gfx,
                pen,
                cx + 3.5 * s,
                cy - 5.5 * s,
                cx + 5.5 * s,
                cy - 3.5 * s,
            );
            GdipDrawLine(
                gfx,
                pen,
                cx + 3.5 * s,
                cy - 1.5 * s,
                cx + 5.5 * s,
                cy - 3.5 * s,
            );
            GdipDrawLine(
                gfx,
                pen,
                cx + 5.5 * s,
                cy + 3.5 * s,
                cx - 5.5 * s,
                cy + 3.5 * s,
            );
            GdipDrawLine(
                gfx,
                pen,
                cx - 3.5 * s,
                cy + 1.5 * s,
                cx - 5.5 * s,
                cy + 3.5 * s,
            );
            GdipDrawLine(
                gfx,
                pen,
                cx - 3.5 * s,
                cy + 5.5 * s,
                cx - 5.5 * s,
                cy + 3.5 * s,
            );
            GdipDeletePen(pen);
            if is_one {
                fill_circle(gfx, cx - 1.8 * s, cy - 1.8 * s, 3.6 * s, argb);
            }
        }
    }

    unsafe fn draw_volume_icon(gfx: *mut GpGraphics, r: FRect, s: f32, muted: bool, argb: u32) {
        unsafe {
            let cx = (r.x + r.w * 0.5) * s;
            let cy = (r.y + r.h * 0.5) * s;
            let pen = make_round_pen(argb, 1.45 * s);
            let pts = [
                PointF {
                    X: cx - 5.2 * s,
                    Y: cy - 2.0 * s,
                },
                PointF {
                    X: cx - 2.4 * s,
                    Y: cy - 2.0 * s,
                },
                PointF {
                    X: cx + 1.0 * s,
                    Y: cy - 5.0 * s,
                },
                PointF {
                    X: cx + 1.0 * s,
                    Y: cy + 5.0 * s,
                },
                PointF {
                    X: cx - 2.4 * s,
                    Y: cy + 2.0 * s,
                },
                PointF {
                    X: cx - 5.2 * s,
                    Y: cy + 2.0 * s,
                },
            ];
            let mut brush: *mut GpSolidFill = null_mut();
            GdipCreateSolidFill(argb, &mut brush);
            GdipFillPolygon(gfx, brush.cast(), pts.as_ptr(), 6, FillModeAlternate);
            GdipDeleteBrush(brush.cast());
            if muted {
                GdipDrawLine(
                    gfx,
                    pen,
                    cx + 3.0 * s,
                    cy - 2.4 * s,
                    cx + 6.4 * s,
                    cy + 2.4 * s,
                );
                GdipDrawLine(
                    gfx,
                    pen,
                    cx + 6.4 * s,
                    cy - 2.4 * s,
                    cx + 3.0 * s,
                    cy + 2.4 * s,
                );
            } else {
                GdipDrawLine(gfx, pen, cx + 3.4 * s, cy - 2.4 * s, cx + 4.4 * s, cy);
                GdipDrawLine(gfx, pen, cx + 4.4 * s, cy, cx + 3.4 * s, cy + 2.4 * s);
            }
            GdipDeletePen(pen);
        }
    }

    unsafe fn draw_heart_icon(gfx: *mut GpGraphics, r: FRect, s: f32, filled: bool, argb: u32) {
        unsafe {
            let cx = (r.x + r.w * 0.5) * s;
            let cy = (r.y + r.h * 0.5 + 0.6) * s;
            let mut path: *mut GpPath = null_mut();
            if GdipCreatePath(FillModeAlternate, &mut path) != 0 || path.is_null() {
                return;
            }
            let r_lobe = 3.1 * s;
            GdipAddPathArc(
                path,
                cx - 2.0 * r_lobe,
                cy - 4.4 * s,
                2.0 * r_lobe,
                2.0 * r_lobe,
                145.0,
                215.0,
            );
            GdipAddPathArc(
                path,
                cx,
                cy - 4.4 * s,
                2.0 * r_lobe,
                2.0 * r_lobe,
                180.0,
                215.0,
            );
            // Tip at bottom center via small closed bottom corner
            GdipAddPathArc(
                path,
                cx - 0.3 * s,
                cy + 4.8 * s,
                0.6 * s,
                0.6 * s,
                0.0,
                180.0,
            );
            GdipClosePathFigure(path);

            if filled {
                let mut brush: *mut GpSolidFill = null_mut();
                GdipCreateSolidFill(argb, &mut brush);
                GdipFillPath(gfx, brush.cast(), path);
                GdipDeleteBrush(brush.cast());
            } else {
                let pen = make_round_pen(argb, 1.5 * s);
                GdipDrawPath(gfx, pen, path);
                GdipDeletePen(pen);
            }
            GdipDeletePath(path);
        }
    }

    fn run_window_thread(
        app: AppHandle,
        engine: AudioEngine,
        db: Arc<Database>,
        shared: Arc<Mutex<SharedState>>,
        hwnd_bits: Arc<Mutex<isize>>,
    ) {
        unsafe {
            let mut gdip_token: usize = 0;
            let startup = GdiplusStartupInput {
                GdiplusVersion: 1,
                DebugEventCallback: 0,
                SuppressBackgroundThread: 0,
                SuppressExternalCodecs: 0,
            };
            if GdiplusStartup(&mut gdip_token, &startup, null_mut()) != 0 {
                eprintln!("native Dynamic Island skipped: GDI+ init failed");
                return;
            }

            let hinstance = GetModuleHandleW(null());
            let class_name: Vec<u16> = "MuseNativeDynamicIsland\0".encode_utf16().collect();
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: null_mut(),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: class_name.as_ptr(),
            };
            RegisterClassW(&wc);

            let screen_dc = GetDC(null_mut());
            let dpi_x = GetDeviceCaps(screen_dc, LOGPIXELSX as i32);
            ReleaseDC(null_mut(), screen_dc);
            let dpi_scale = if dpi_x > 0 { dpi_x as f32 / 96.0 } else { 1.0 };

            let ex_style = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
            let hwnd = CreateWindowExW(
                ex_style,
                class_name.as_ptr(),
                class_name.as_ptr(),
                WS_POPUP,
                0,
                0,
                (PILL_W * dpi_scale).round() as i32,
                (PILL_H * dpi_scale).round() as i32,
                null_mut(),
                null_mut(),
                hinstance,
                null_mut(),
            );
            if hwnd.is_null() {
                GdiplusShutdown(gdip_token);
                return;
            }

            let (init_playback, init_lyrics, init_favorites, init_vis, init_top, init_show_lyrics) = {
                let g = shared.lock().unwrap();
                (
                    g.playback.clone(),
                    g.lyrics.clone(),
                    g.favorites.clone(),
                    g.visible,
                    g.always_on_top,
                    g.show_lyrics,
                )
            };

            let state = Box::new(WindowState {
                hwnd,
                app,
                engine,
                db,
                shared,
                dpi_scale,
                visible: init_vis,
                always_on_top: init_top,
                show_lyrics: init_show_lyrics,
                lyrics_offset_ms: 0,
                fullscreen_behavior: FullscreenBehavior::Sliver,
                in_fullscreen: false,
                fullscreen_tucked: false,
                fullscreen_hidden: false,
                actually_shown: false,
                last_track_id: init_playback.track_id,
                last_status: init_playback.status,
                pos_anchor_ms: init_playback.position_ms,
                pos_anchor_at: Instant::now(),
                playback: init_playback,
                lyrics: init_lyrics,
                favorites: init_favorites,
                stage: Stage::Pill,
                pane: Pane::Song,
                last_wheel_at: Instant::now(),
                manual_sliver: false,
                cur_w: PILL_W,
                cur_h: PILL_H,
                tween_from: (PILL_W, PILL_H),
                tween_to: (PILL_W, PILL_H),
                tween_started: None,
                hovering: false,
                tracking_leave: false,
                hover_zone: HitZone::None,
                vol_hover: false,
                grow_at: None,
                shrink_at: None,
                tuck_at: None,
                sliver_hover_started: None,
                dragging_seek: false,
                drag_seek_ms: 0,
                dragging_volume: false,
                drag_volume: 1.0,
                restore_volume: 0.72,
                anim_interval_ms: 0,
                anim_phase: 0.0,
                art_track_id: None,
                art_bmp: null_mut(),
                art_fetching_for: None,
            });
            let state_ptr = Box::into_raw(state);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);

            if let Ok(mut bits) = hwnd_bits.lock() {
                *bits = hwnd as isize;
            }

            // Trigger initial sync & artwork load.
            PostMessageW(hwnd, WM_APP_SYNC, 0, 0);

            let mut msg: MSG = zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            if let Ok(mut bits) = hwnd_bits.lock() {
                *bits = 0;
            }
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowState;
            if !ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let mut boxed = Box::from_raw(ptr);
                boxed.destroy_art();
            }
            GdiplusShutdown(gdip_token);
        }
    }

    fn loword_i32(lparam: LPARAM) -> i32 {
        (lparam as u32 & 0xFFFF) as i16 as i32
    }

    fn hiword_i32(lparam: LPARAM) -> i32 {
        ((lparam as u32 >> 16) & 0xFFFF) as i16 as i32
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        unsafe {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowState;
            if ptr.is_null() {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            let state = &mut *ptr;

            match msg {
                WM_APP_SYNC => {
                    state.sync_from_shared();
                    0
                }
                WM_APP_ARTWORK => {
                    state.apply_pending_artwork();
                    0
                }
                WM_APP_SHUTDOWN => {
                    DestroyWindow(hwnd);
                    0
                }
                WM_TIMER => {
                    if wparam == TIMER_ANIM {
                        state.on_anim_tick();
                    } else if wparam == TIMER_POLL {
                        state.on_poll_tick();
                    }
                    0
                }
                WM_MOUSEMOVE => {
                    state.on_mouse_move(loword_i32(lparam), hiword_i32(lparam));
                    0
                }
                WM_MOUSELEAVE => {
                    state.on_mouse_leave();
                    0
                }
                WM_LBUTTONDOWN => {
                    state.on_left_down(loword_i32(lparam), hiword_i32(lparam));
                    0
                }
                WM_LBUTTONUP => {
                    state.on_left_up(loword_i32(lparam), hiword_i32(lparam));
                    0
                }
                WM_RBUTTONUP => {
                    state.on_right_up();
                    0
                }
                WM_MOUSEWHEEL => {
                    let delta = ((wparam >> 16) & 0xFFFF) as u16 as i16;
                    state.on_mouse_wheel(delta);
                    0
                }
                WM_DESTROY => {
                    KillTimer(hwnd, TIMER_ANIM);
                    KillTimer(hwnd, TIMER_POLL);
                    state.destroy_art();
                    windows_sys::Win32::UI::WindowsAndMessaging::PostQuitMessage(0);
                    0
                }
                _ => DefWindowProcW(hwnd, msg, wparam, lparam),
            }
        }
    }
}

#[cfg(not(windows))]
mod stub_impl {
    use super::*;

    #[derive(Clone)]
    pub struct IslandHandle;

    impl IslandHandle {
        pub fn spawn(_app: AppHandle, _engine: AudioEngine, _db: Arc<Database>) -> Self {
            Self
        }
        pub fn on_playback_state(&self, _state: PlaybackState) {}
        pub fn on_playback_position(&self, _pos: PlaybackPosition) {}
        pub fn on_favorites_changed(&self, _ids: Vec<i64>) {}
        pub fn on_lyrics(&self, _doc: LyricsDoc) {}
        pub fn set_show_lyrics(&self, _show: bool) {}
        pub fn set_lyrics_offset(&self, _offset_ms: i64) {}
        pub fn set_visible(&self, _visible: bool) {}
        pub fn set_always_on_top(&self, _on_top: bool) {}
        pub fn set_fullscreen_behavior(&self, _behavior: FullscreenBehavior) {}
        pub fn shutdown(&self) {}
    }
}

#[cfg(not(windows))]
pub use stub_impl::IslandHandle;
#[cfg(windows)]
pub use win32_impl::IslandHandle;
