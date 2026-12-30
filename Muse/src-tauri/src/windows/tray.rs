//! System tray icon, menu, and WebView2 suspend/resume on hide-to-tray (M9).
//! Never fails startup — problems are logged.

use tauri::menu::{Menu, MenuItem};
use tauri::{Manager, WebviewWindow};

use crate::audio::{AudioCommand, AudioEngine};
use crate::error::AppError;
use crate::state::PlaybackStatus;

/// Suspends the WebView2 renderer (`ICoreWebView2_3::TrySuspend`) when hidden to the
/// system tray so RAM & CPU drop to near-zero while native audio, SMTC, Global Hotkeys,
/// Discord RPC, and Win32 Dynamic Island keep running uninterrupted.
#[cfg(windows)]
pub fn suspend_webview(window: &WebviewWindow) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3;
    use webview2_com::TrySuspendCompletedHandler;
    use windows::core::Interface;

    let _ = window.with_webview(|webview| unsafe {
        let controller = webview.controller();
        let _ = controller.SetIsVisible(false);
        if let Ok(core) = controller.CoreWebView2()
            && let Ok(core3) = core.cast::<ICoreWebView2_3>()
        {
            let handler = TrySuspendCompletedHandler::create(Box::new(|_hr, _ok| Ok(())));
            let _ = core3.TrySuspend(&handler);
        }
    });
}

#[cfg(not(windows))]
pub fn suspend_webview(_window: &WebviewWindow) {}

/// Resumes a suspended WebView2 renderer before showing the main window again.
#[cfg(windows)]
pub fn resume_webview(window: &WebviewWindow) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3;
    use windows::core::Interface;

    let _ = window.with_webview(|webview| unsafe {
        let controller = webview.controller();
        if let Ok(core) = controller.CoreWebView2()
            && let Ok(core3) = core.cast::<ICoreWebView2_3>()
        {
            let _ = core3.Resume();
        }
        let _ = controller.SetIsVisible(true);
    });
}

#[cfg(not(windows))]
pub fn resume_webview(_window: &WebviewWindow) {}

/// Hides the main window to the system tray and suspends its WebView2 renderer.
pub fn hide_to_tray(window: &WebviewWindow) {
    let _ = window.hide();
    suspend_webview(window);
}

/// Resumes WebView2 and restores/focuses the main window from the system tray.
pub fn restore_from_tray(window: &WebviewWindow) {
    resume_webview(window);
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}

/// Builds the tray icon and playback menu for Muse.
pub fn build(app: &tauri::App, engine: &AudioEngine) -> Result<(), AppError> {
    let toggle_window =
        MenuItem::with_id(app, "toggle-window", "Show / Hide Muse", true, None::<&str>);
    let toggle_playback =
        MenuItem::with_id(app, "toggle-playback", "Play / Pause", true, None::<&str>);
    let previous = MenuItem::with_id(app, "previous", "Previous", true, None::<&str>);
    let next = MenuItem::with_id(app, "next", "Next", true, None::<&str>);
    let quit = MenuItem::with_id(app, "quit", "Quit Muse", true, None::<&str>);

    let (Ok(toggle_window), Ok(toggle_playback), Ok(previous), Ok(next), Ok(quit)) =
        (toggle_window, toggle_playback, previous, next, quit)
    else {
        eprintln!("failed to create tray menu items");
        return Ok(());
    };

    let Ok(menu) = Menu::with_items(
        app,
        &[&toggle_window, &toggle_playback, &previous, &next, &quit],
    ) else {
        eprintln!("failed to create tray menu");
        return Ok(());
    };

    let app_click = app.handle().clone();
    let app_menu = app.handle().clone();
    let engine_menu = engine.clone();

    let mut builder = tauri::tray::TrayIconBuilder::new()
        .tooltip("Muse")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(move |_tray, event| {
            if let tauri::tray::TrayIconEvent::Click {
                button: tauri::tray::MouseButton::Left,
                ..
            } = event
                && let Some(window) = app_click.get_webview_window("main")
            {
                restore_from_tray(&window);
            }
        })
        .on_menu_event(move |_app, menu_event| match menu_event.id.as_ref() {
            "toggle-window" => {
                if let Some(window) = app_menu.get_webview_window("main") {
                    if window.is_visible().unwrap_or(false) {
                        hide_to_tray(&window);
                    } else {
                        restore_from_tray(&window);
                    }
                }
            }
            "toggle-playback" => {
                if engine_menu.state().status == PlaybackStatus::Playing {
                    let _ = engine_menu.send(AudioCommand::Pause);
                } else {
                    let _ = engine_menu.send(AudioCommand::Resume);
                }
            }
            "previous" => {
                let _ = engine_menu.send(AudioCommand::PreviousTrack);
            }
            "next" => {
                let _ = engine_menu.send(AudioCommand::NextTrack);
            }
            "quit" => app_menu.exit(0),
            _ => {}
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    if let Err(err) = builder.build(app) {
        eprintln!("failed to build tray icon: {err}");
    }

    Ok(())
}
