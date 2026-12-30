//! Windows integration (M9): tray icon, SMTC media controls, global hotkeys,
//! and native Win32 Dynamic Island.
//! The setup hook never fails startup — problems are logged, local playback is unaffected.

pub mod discord;
pub mod hotkeys;
pub mod island;
pub mod media;
pub mod tray;

use std::sync::Arc;
use std::sync::mpsc::Receiver;

use crate::audio::AudioEngine;
use crate::database::Database;
use crate::error::AppError;
use crate::state::PlaybackState;

/// Attaches the system tray icon and Windows SMTC media controls.
pub fn setup(
    app: &tauri::App,
    engine: AudioEngine,
    db: Arc<Database>,
    media_rx: Receiver<PlaybackState>,
) -> Result<(), AppError> {
    if let Err(err) = tray::build(app, &engine) {
        eprintln!("tray setup skipped: {err}");
    }
    if let Err(err) = media::spawn(app, engine, db, media_rx) {
        eprintln!("SMTC setup skipped: {err}");
    }
    Ok(())
}
