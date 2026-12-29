//! Global desktop hotkeys (work even when Muse is minimized or behind a game/app).
//!
//! Uses Win32 `RegisterHotKey` / `UnregisterHotKey` on a dedicated 0% CPU message
//! thread (`spot-hotkeys`). Toggleable live from Settings.
//!
//! Shortcuts:
//! - `Ctrl + Alt + Space`: Play / Pause
//! - `Ctrl + Alt + Right`: Next track
//! - `Ctrl + Alt + Left`:  Previous track
//! - `Ctrl + Alt + Up`:    Volume +5%
//! - `Ctrl + Alt + Down`:  Volume -5%
//! - `Ctrl + Alt + L`:     Toggle Like / Favorite

#[cfg(not(windows))]
use std::sync::Arc;

#[cfg(not(windows))]
use tauri::AppHandle;

#[cfg(not(windows))]
use crate::audio::AudioEngine;
#[cfg(not(windows))]
use crate::database::Database;
#[cfg(not(windows))]
use crate::windows::island::IslandHandle;

#[cfg(windows)]
mod win32_hotkeys {
    use std::mem::zeroed;
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    use tauri::{AppHandle, Emitter};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_DOWN, VK_L,
        VK_LEFT, VK_RIGHT, VK_SPACE, VK_UP,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA,
        GetMessageW, GetWindowLongPtrW, HWND_MESSAGE, MSG, PostMessageW, PostQuitMessage,
        RegisterClassW, SetWindowLongPtrW, TranslateMessage, WM_APP, WM_DESTROY, WM_HOTKEY,
        WNDCLASSW,
    };

    use crate::audio::{AudioCommand, AudioEngine};
    use crate::database::{Database, SavedStreamTrack};
    use crate::state::PlaybackStatus;
    use crate::windows::island::IslandHandle;

    const WM_APP_TOGGLE: u32 = WM_APP + 10;
    const WM_APP_QUIT: u32 = WM_APP + 11;

    const HK_PLAY_PAUSE: i32 = 1;
    const HK_NEXT: i32 = 2;
    const HK_PREV: i32 = 3;
    const HK_VOL_UP: i32 = 4;
    const HK_VOL_DOWN: i32 = 5;
    const HK_LIKE: i32 = 6;

    const ALL_HOTKEYS: &[(i32, u32, u32)] = &[
        (
            HK_PLAY_PAUSE,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            VK_SPACE as u32,
        ),
        (
            HK_NEXT,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            VK_RIGHT as u32,
        ),
        (
            HK_PREV,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            VK_LEFT as u32,
        ),
        (
            HK_VOL_UP,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            VK_UP as u32,
        ),
        (
            HK_VOL_DOWN,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            VK_DOWN as u32,
        ),
        (HK_LIKE, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_L as u32),
    ];

    #[derive(Clone)]
    pub struct HotkeysHandle {
        hwnd_bits: Arc<Mutex<isize>>,
        enabled: Arc<AtomicBool>,
    }

    impl HotkeysHandle {
        pub fn spawn(
            app: AppHandle,
            engine: AudioEngine,
            db: Arc<Database>,
            island: IslandHandle,
        ) -> Self {
            let hwnd_bits = Arc::new(Mutex::new(0isize));
            let enabled = Arc::new(AtomicBool::new(true));
            let handle = Self {
                hwnd_bits: Arc::clone(&hwnd_bits),
                enabled: Arc::clone(&enabled),
            };

            let hwnd_thread = Arc::clone(&hwnd_bits);
            let enabled_thread = Arc::clone(&enabled);
            let _ = std::thread::Builder::new()
                .name("spot-hotkeys".into())
                .spawn(move || {
                    run_thread(app, engine, db, island, hwnd_thread, enabled_thread);
                });
            handle
        }

        pub fn set_enabled(&self, on: bool) {
            self.enabled.store(on, Ordering::SeqCst);
            if let Ok(bits) = self.hwnd_bits.lock()
                && *bits != 0
            {
                unsafe {
                    PostMessageW(*bits as HWND, WM_APP_TOGGLE, 0, 0);
                }
            }
        }

        pub fn shutdown(&self) {
            if let Ok(bits) = self.hwnd_bits.lock()
                && *bits != 0
            {
                unsafe {
                    PostMessageW(*bits as HWND, WM_APP_QUIT, 0, 0);
                }
            }
        }
    }

    struct HotkeyCtx {
        app: AppHandle,
        engine: AudioEngine,
        db: Arc<Database>,
        island: IslandHandle,
        enabled: Arc<AtomicBool>,
        registered: bool,
    }

    impl HotkeyCtx {
        unsafe fn sync_registration(&mut self, hwnd: HWND) {
            let want = self.enabled.load(Ordering::SeqCst);
            if want && !self.registered {
                for &(id, mods, vk) in ALL_HOTKEYS {
                    unsafe {
                        let _ = RegisterHotKey(hwnd, id, mods, vk);
                    }
                }
                self.registered = true;
            } else if !want && self.registered {
                for &(id, _, _) in ALL_HOTKEYS {
                    unsafe {
                        let _ = UnregisterHotKey(hwnd, id);
                    }
                }
                self.registered = false;
            }
        }

        fn handle_hotkey(&self, id: i32) {
            match id {
                HK_PLAY_PAUSE => {
                    let st = self.engine.state();
                    if st.track_id.is_none() {
                        return;
                    }
                    let cmd = if st.status == PlaybackStatus::Playing {
                        AudioCommand::Pause
                    } else {
                        AudioCommand::Resume
                    };
                    let _ = self.engine.send(cmd);
                }
                HK_NEXT => {
                    let _ = self.engine.send(AudioCommand::NextTrack);
                }
                HK_PREV => {
                    let _ = self.engine.send(AudioCommand::PreviousTrack);
                }
                HK_VOL_UP => {
                    let next = (self.engine.state().volume + 0.05).clamp(0.0, 1.0);
                    let _ = self.engine.send(AudioCommand::SetVolume(next));
                }
                HK_VOL_DOWN => {
                    let next = (self.engine.state().volume - 0.05).clamp(0.0, 1.0);
                    let _ = self.engine.send(AudioCommand::SetVolume(next));
                }
                HK_LIKE => {
                    let st = self.engine.state();
                    let Some(tid) = st.track_id else {
                        return;
                    };
                    let favs = self.db.list_favorite_ids().unwrap_or_default();
                    let next = !favs.contains(&tid);
                    let res = if tid < 0 && next {
                        let saved =
                            st.queue_index
                                .and_then(|idx| st.queue.get(idx))
                                .and_then(|item| {
                                    item.provider_ref.as_ref().map(|(provider, ext_id)| {
                                        SavedStreamTrack {
                                            id: tid,
                                            provider: provider.clone(),
                                            external_id: ext_id.clone(),
                                            title: item.title.clone(),
                                            artist: item.artist.clone(),
                                            album: item.album.clone(),
                                            duration_ms: item.duration_ms,
                                            thumbnail_url: item.thumbnail_url.clone(),
                                        }
                                    })
                                });
                        if let Some(track) = saved {
                            self.db.set_stream_favorite(&track, true)
                        } else {
                            self.db.set_favorite(tid, true)
                        }
                    } else {
                        self.db.set_favorite(tid, next)
                    };
                    if res.is_ok() {
                        if let Ok(ids) = self.db.list_favorite_ids() {
                            self.island.on_favorites_changed(ids);
                        }
                        let _ = self.app.emit("favorites-changed", ());
                    }
                }
                _ => {}
            }
        }
    }

    fn run_thread(
        app: AppHandle,
        engine: AudioEngine,
        db: Arc<Database>,
        island: IslandHandle,
        hwnd_bits: Arc<Mutex<isize>>,
        enabled: Arc<AtomicBool>,
    ) {
        unsafe {
            let hinstance = GetModuleHandleW(null());
            let class_name: Vec<u16> = "MuseGlobalHotkeysMsgWindow\0".encode_utf16().collect();
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: null_mut(),
                hCursor: null_mut(),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: class_name.as_ptr(),
            };
            RegisterClassW(&wc);

            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                class_name.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                hinstance,
                null_mut(),
            );
            if hwnd.is_null() {
                return;
            }

            let mut ctx = Box::new(HotkeyCtx {
                app,
                engine,
                db,
                island,
                enabled,
                registered: false,
            });
            ctx.sync_registration(hwnd);
            let ctx_ptr = Box::into_raw(ctx);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, ctx_ptr as isize);

            if let Ok(mut bits) = hwnd_bits.lock() {
                *bits = hwnd as isize;
            }

            let mut msg: MSG = zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            if let Ok(mut bits) = hwnd_bits.lock() {
                *bits = 0;
            }
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut HotkeyCtx;
            if !ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(ptr));
            }
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        unsafe {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut HotkeyCtx;
            if ptr.is_null() {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            let ctx = &mut *ptr;
            match msg {
                WM_HOTKEY => {
                    ctx.handle_hotkey(wparam as i32);
                    0
                }
                WM_APP_TOGGLE => {
                    ctx.sync_registration(hwnd);
                    0
                }
                WM_APP_QUIT => {
                    DestroyWindow(hwnd);
                    0
                }
                WM_DESTROY => {
                    if ctx.registered {
                        for &(id, _, _) in ALL_HOTKEYS {
                            let _ = UnregisterHotKey(hwnd, id);
                        }
                        ctx.registered = false;
                    }
                    PostQuitMessage(0);
                    0
                }
                _ => DefWindowProcW(hwnd, msg, wparam, lparam),
            }
        }
    }
}

#[cfg(not(windows))]
mod stub_hotkeys {
    use super::*;

    #[derive(Clone)]
    pub struct HotkeysHandle;

    impl HotkeysHandle {
        pub fn spawn(
            _app: AppHandle,
            _engine: AudioEngine,
            _db: Arc<Database>,
            _island: IslandHandle,
        ) -> Self {
            Self
        }
        pub fn set_enabled(&self, _on: bool) {}
        pub fn shutdown(&self) {}
    }
}

#[cfg(not(windows))]
pub use stub_hotkeys::HotkeysHandle;
#[cfg(windows)]
pub use win32_hotkeys::HotkeysHandle;
