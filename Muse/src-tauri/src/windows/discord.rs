//! Native Discord Rich Presence over local IPC named pipes (`\\.\pipe\discord-ipc-0..9`).
//!
//! Runs on its own lightweight background thread (`spot-discord`) with zero external
//! RPC crates, zero impact on audio/UI when Discord is closed, and live ON/OFF toggling.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::{Value, json};

use crate::state::{PlaybackState, PlaybackStatus};

/// Public Discord Application ID for Muse Rich Presence (non-secret identifier).
const DEFAULT_CLIENT_ID: &str = "1587692627770347584";
/// Art asset key uploaded under Rich Presence -> Art Assets in the Discord Developer Portal.
const DEFAULT_LOGO_ASSET: &str = "muse-logo";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscordRpcStatus {
    pub enabled: bool,
    pub connected: bool,
    pub client_id: String,
    pub message: String,
}

enum DiscordMsg {
    State(PlaybackState),
    Configure {
        enabled: bool,
        client_id: Option<String>,
    },
    Shutdown,
}

#[derive(Clone)]
pub struct DiscordRpcHandle {
    tx: mpsc::Sender<DiscordMsg>,
    enabled: Arc<AtomicBool>,
    status: Arc<Mutex<DiscordRpcStatus>>,
}

impl DiscordRpcHandle {
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::channel::<DiscordMsg>();
        let enabled = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new(DiscordRpcStatus {
            enabled: false,
            connected: false,
            client_id: String::new(),
            message: "Disabled".to_string(),
        }));

        let t_enabled = Arc::clone(&enabled);
        let t_status = Arc::clone(&status);

        let _ = thread::Builder::new()
            .name("spot-discord".into())
            .spawn(move || worker_loop(rx, t_enabled, t_status));

        Self {
            tx,
            enabled,
            status,
        }
    }

    pub fn on_playback_state(&self, state: PlaybackState) {
        if !self.enabled.load(Ordering::Relaxed) {
            return;
        }
        let _ = self.tx.send(DiscordMsg::State(state));
    }

    pub fn configure(&self, enable: bool, client_id: Option<String>) {
        self.enabled.store(enable, Ordering::Relaxed);
        let _ = self.tx.send(DiscordMsg::Configure {
            enabled: enable,
            client_id,
        });
    }

    pub fn status(&self) -> DiscordRpcStatus {
        self.status
            .lock()
            .map(|s| s.clone())
            .unwrap_or_else(|_| DiscordRpcStatus {
                enabled: self.enabled.load(Ordering::Relaxed),
                connected: false,
                client_id: String::new(),
                message: "Unavailable".to_string(),
            })
    }

    pub fn shutdown(&self) {
        let _ = self.tx.send(DiscordMsg::Shutdown);
    }
}

fn update_status(
    slot: &Arc<Mutex<DiscordRpcStatus>>,
    enabled: bool,
    connected: bool,
    client_id: &str,
    message: impl Into<String>,
) {
    if let Ok(mut guard) = slot.lock() {
        guard.enabled = enabled;
        guard.connected = connected;
        guard.client_id = client_id.to_string();
        guard.message = message.into();
    }
}

fn worker_loop(
    rx: mpsc::Receiver<DiscordMsg>,
    enabled_flag: Arc<AtomicBool>,
    status_slot: Arc<Mutex<DiscordRpcStatus>>,
) {
    let mut is_enabled = false;
    let mut custom_client_id = String::new();
    let mut conn: Option<DiscordPipe> = None;
    let mut last_state: Option<PlaybackState> = None;
    let mut last_sent_sig: Option<String> = None;
    let mut nonce: u64 = 1;

    loop {
        let msg = match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(m) => Some(m),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };

        let mut force_push = false;
        if let Some(m) = msg {
            match m {
                DiscordMsg::Shutdown => {
                    if let Some(ref mut c) = conn {
                        let _ = c.clear_activity(&mut nonce);
                    }
                    break;
                }
                DiscordMsg::Configure { enabled, client_id } => {
                    let next_custom = client_id
                        .map(|s| s.trim().to_string())
                        .filter(|s| s.chars().all(|c| c.is_ascii_digit()) && !s.is_empty())
                        .unwrap_or_default();
                    let id_changed = next_custom != custom_client_id;
                    custom_client_id = next_custom;
                    is_enabled = enabled;
                    enabled_flag.store(enabled, Ordering::Relaxed);

                    if !is_enabled {
                        if let Some(ref mut c) = conn {
                            let _ = c.clear_activity(&mut nonce);
                        }
                        conn = None;
                        last_sent_sig = None;
                        update_status(&status_slot, false, false, &custom_client_id, "Disabled");
                        continue;
                    }
                    if id_changed {
                        if let Some(ref mut c) = conn {
                            let _ = c.clear_activity(&mut nonce);
                        }
                        conn = None;
                    }
                    last_sent_sig = None;
                    force_push = true;
                }
                DiscordMsg::State(state) => {
                    last_state = Some(state);
                }
            }
        }

        if !is_enabled {
            continue;
        }

        let effective_id = if custom_client_id.is_empty() {
            DEFAULT_CLIENT_ID
        } else {
            custom_client_id.as_str()
        };

        if effective_id.is_empty() {
            if let Some(ref mut c) = conn {
                let _ = c.clear_activity(&mut nonce);
            }
            conn = None;
            last_sent_sig = None;
            update_status(
                &status_slot,
                true,
                false,
                &custom_client_id,
                "Enter a Discord Application ID in Settings to connect",
            );
            continue;
        }

        if conn.is_none() {
            match DiscordPipe::connect(effective_id) {
                Ok(pipe) => {
                    conn = Some(pipe);
                    last_sent_sig = None;
                    force_push = true;
                    update_status(
                        &status_slot,
                        true,
                        true,
                        &custom_client_id,
                        "Connected to Discord",
                    );
                }
                Err(reason) => {
                    update_status(&status_slot, true, false, &custom_client_id, reason);
                    continue;
                }
            }
        }

        let Some(ref state) = last_state else {
            continue;
        };

        let sig = activity_signature(state);
        if !force_push && last_sent_sig.as_deref() == Some(sig.as_str()) {
            continue;
        }

        if let Some(ref mut pipe) = conn {
            let res = if state.status == PlaybackStatus::Idle || state.track_id.is_none() {
                pipe.clear_activity(&mut nonce)
            } else {
                let payload = build_activity_payload(state);
                pipe.set_activity(payload, &mut nonce)
            };
            match res {
                Ok(()) => {
                    last_sent_sig = Some(sig);
                    update_status(
                        &status_slot,
                        true,
                        true,
                        &custom_client_id,
                        "Connected to Discord",
                    );
                }
                Err(_) => {
                    conn = None;
                    last_sent_sig = None;
                    update_status(
                        &status_slot,
                        true,
                        false,
                        &custom_client_id,
                        "Discord disconnected",
                    );
                }
            }
        }
    }
}

fn activity_signature(state: &PlaybackState) -> String {
    let bucket_sec = state.position_ms / 5_000;
    let active_title = state
        .queue_index
        .and_then(|idx| state.queue.get(idx))
        .map(|q| q.title.as_str())
        .unwrap_or("");
    format!(
        "{:?}|{:?}|{}|{}",
        state.status,
        state.track_id,
        active_title,
        if state.status == PlaybackStatus::Playing {
            bucket_sec
        } else {
            0
        }
    )
}

fn build_activity_payload(state: &PlaybackState) -> Value {
    let active = state.queue_index.and_then(|idx| state.queue.get(idx));
    let raw_title = active
        .map(|q| q.title.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("Unknown Track");
    let raw_artist = active
        .and_then(|q| q.artist.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Unknown Artist");

    let details = clamp_rpc_str(raw_title, 128);
    let state_line = if state.status == PlaybackStatus::Paused {
        clamp_rpc_str(&format!("Paused · {raw_artist}"), 128)
    } else {
        clamp_rpc_str(raw_artist, 128)
    };

    let album_label = active
        .and_then(|q| q.album.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|a| clamp_rpc_str(&format!("{a} · Muse"), 128))
        .unwrap_or_else(|| "Muse Music Player".to_string());

    let mut activity = json!({
        "type": 2, // Listening
        "details": details,
        "state": state_line,
        "instance": false,
    });

    // Attach album cover URL when available (Discord renders HTTPS URLs directly in large_image);
    // fall back to the bundled `muse-logo` art asset for offline/local tracks.
    let thumb = active
        .and_then(|q| q.thumbnail_url.as_deref())
        .filter(|u| u.starts_with("https://"));
    if let Some(url) = thumb {
        activity["assets"] = json!({
            "large_image": url,
            "large_text": album_label,
            "small_image": DEFAULT_LOGO_ASSET,
            "small_text": "Muse",
        });
    } else {
        activity["assets"] = json!({
            "large_image": DEFAULT_LOGO_ASSET,
            "large_text": album_label,
        });
    }

    // Live progress bar in Discord when Playing with known duration.
    if state.status == PlaybackStatus::Playing && state.duration_ms > 0 {
        let now_sec = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let elapsed_sec = (state.position_ms / 1000) as i64;
        let total_sec = (state.duration_ms / 1000) as i64;
        let start = now_sec.saturating_sub(elapsed_sec);
        let end = start.saturating_add(total_sec.max(1));
        activity["timestamps"] = json!({
            "start": start,
            "end": end,
        });
    }

    activity
}

fn clamp_rpc_str(input: &str, max_chars: usize) -> String {
    let mut s: String = input.chars().take(max_chars).collect();
    if s.chars().count() < 2 {
        s.push(' ');
    }
    s
}

/// Low-level Discord local IPC transport (Windows Named Pipes `\\.\pipe\discord-ipc-N`).
struct DiscordPipe {
    #[cfg(windows)]
    file: std::fs::File,
}

impl DiscordPipe {
    #[cfg(windows)]
    fn connect(client_id: &str) -> Result<Self, String> {
        use std::fs::OpenOptions;

        let mut last_err = "Waiting for Discord desktop app".to_string();
        for idx in 0..10 {
            let path = format!(r"\\.\pipe\discord-ipc-{idx}");
            match OpenOptions::new().read(true).write(true).open(&path) {
                Ok(file) => {
                    let mut pipe = Self { file };
                    let handshake = json!({
                        "v": 1,
                        "client_id": client_id,
                    });
                    if let Err(e) = pipe.write_frame(0, &handshake) {
                        last_err = format!("Discord handshake write failed: {e}");
                        continue;
                    }
                    match pipe.read_frame() {
                        Ok((_op, resp)) => {
                            if resp.get("evt").and_then(Value::as_str) == Some("ERROR") {
                                let msg = resp
                                    .pointer("/data/message")
                                    .and_then(Value::as_str)
                                    .unwrap_or("Invalid Discord Client ID");
                                return Err(msg.to_string());
                            }
                            return Ok(pipe);
                        }
                        Err(e) => {
                            last_err = format!("Discord handshake failed: {e}");
                        }
                    }
                }
                Err(_) => continue,
            }
        }
        Err(last_err)
    }

    #[cfg(not(windows))]
    fn connect(_client_id: &str) -> Result<Self, String> {
        Err("Discord IPC is currently enabled on Windows only".to_string())
    }

    #[cfg(windows)]
    fn set_activity(&mut self, activity: Value, nonce: &mut u64) -> Result<(), String> {
        *nonce = nonce.wrapping_add(1);
        let frame = json!({
            "cmd": "SET_ACTIVITY",
            "args": {
                "pid": std::process::id(),
                "activity": activity,
            },
            "nonce": format!("muse-{}", *nonce),
        });
        self.write_frame(1, &frame)?;
        let _ = self.read_frame();
        Ok(())
    }

    #[cfg(not(windows))]
    fn set_activity(&mut self, _activity: Value, _nonce: &mut u64) -> Result<(), String> {
        Ok(())
    }

    #[cfg(windows)]
    fn clear_activity(&mut self, nonce: &mut u64) -> Result<(), String> {
        *nonce = nonce.wrapping_add(1);
        let frame = json!({
            "cmd": "SET_ACTIVITY",
            "args": {
                "pid": std::process::id(),
                "activity": Value::Null,
            },
            "nonce": format!("muse-clear-{}", *nonce),
        });
        self.write_frame(1, &frame)?;
        let _ = self.read_frame();
        Ok(())
    }

    #[cfg(not(windows))]
    fn clear_activity(&mut self, _nonce: &mut u64) -> Result<(), String> {
        Ok(())
    }

    #[cfg(windows)]
    fn write_frame(&mut self, op: u32, payload: &Value) -> Result<(), String> {
        use std::io::Write;
        let bytes = serde_json::to_vec(payload).map_err(|e| e.to_string())?;
        let mut buf = Vec::with_capacity(8 + bytes.len());
        buf.extend_from_slice(&op.to_le_bytes());
        buf.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        buf.extend_from_slice(&bytes);
        self.file.write_all(&buf).map_err(|e| e.to_string())?;
        self.file.flush().map_err(|e| e.to_string())
    }

    #[cfg(windows)]
    fn read_frame(&mut self) -> Result<(u32, Value), String> {
        use std::io::Read;
        let mut header = [0u8; 8];
        self.file
            .read_exact(&mut header)
            .map_err(|e| e.to_string())?;
        let op = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
        let len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
        if len > 1024 * 1024 {
            return Err("Discord IPC frame too large".to_string());
        }
        let mut body = vec![0u8; len];
        self.file.read_exact(&mut body).map_err(|e| e.to_string())?;
        let val = serde_json::from_slice(&body).unwrap_or(Value::Null);
        Ok((op, val))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::QueueItem;

    fn sample_state(thumbnail_url: Option<&str>) -> PlaybackState {
        PlaybackState {
            status: PlaybackStatus::Playing,
            track_id: Some(1),
            duration_ms: 210_000,
            position_ms: 30_000,
            queue_index: Some(0),
            queue: vec![QueueItem {
                id: 1,
                title: "Night Drive".to_string(),
                artist: Some("Overnight".to_string()),
                duration_ms: Some(210_000),
                album: Some("Blue Tape".to_string()),
                thumbnail_url: thumbnail_url.map(ToString::to_string),
                recommended: false,
                stream_url: None,
                provider_ref: None,
                path: String::new(),
            }],
            ..PlaybackState::default()
        }
    }

    #[test]
    fn default_client_id_is_numeric_snowflake() {
        assert!(!DEFAULT_CLIENT_ID.is_empty());
        assert!(DEFAULT_CLIENT_ID.chars().all(|c| c.is_ascii_digit()));
    }

    #[test]
    fn payload_uses_muse_logo_for_local_and_small_badge_for_streaming() {
        let local_payload = build_activity_payload(&sample_state(None));
        assert_eq!(local_payload["assets"]["large_image"], DEFAULT_LOGO_ASSET);
        assert_eq!(local_payload["details"], "Night Drive");

        let stream_payload =
            build_activity_payload(&sample_state(Some("https://example.com/art.jpg")));
        assert_eq!(
            stream_payload["assets"]["large_image"],
            "https://example.com/art.jpg"
        );
        assert_eq!(stream_payload["assets"]["small_image"], DEFAULT_LOGO_ASSET);
    }
}
