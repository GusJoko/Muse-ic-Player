//! Minimal safe wrapper over libmpv's C client API.
//!
//! The `libmpv` crate on crates.io is pinned to client API 1.108, while the
//! bundled `libmpv-2.dll` implements API 2.7, so the crate refuses to
//! initialize it (`VersionMismatch`). This module talks to the stable subset
//! of the C API through the same `libmpv-sys` bindings and checks the version
//! the same way the C API documents it.

use std::ffi::{CStr, CString};
use std::os::raw::c_int;
use std::path::{Path, PathBuf};

use libmpv_sys as sys;

use crate::error::{AppError, ErrorCode};

/// True when the streaming runtime sits next to the binary.
fn dll_present(dir: &Path) -> bool {
    dir.join("libmpv-2.dll").is_file()
}

/// The libmpv client API this wrapper is written against (mpv 0.40,
/// `MPV_CLIENT_API_VERSION MPV_MAKE_VERSION(2, 7)`).
const EXPECTED_CLIENT_API_VERSION: u32 = (2 << 16) | 7;

/// Errors reported by libmpv calls.
#[derive(Debug, thiserror::Error)]
pub enum MpvError {
    #[error("mpv call failed: {0}")]
    Call(&'static str),
    #[error("invalid argument: {0}")]
    Invalid(&'static str),
    #[error("mpv returned invalid UTF-8")]
    Utf8,
}

/// Owns one `mpv_handle`. Dropping it destroys the handle.
pub struct Mpv {
    handle: *mut sys::mpv_handle,
}

// The C API is thread-safe: commands and property access may be issued from
// any thread while the handle is alive.
unsafe impl Send for Mpv {}
unsafe impl Sync for Mpv {}

impl Mpv {
    /// Creates a handle after verifying the loaded library speaks the API this
    /// build was compiled against.
    pub fn new() -> Result<Self, AppError> {
        // With static linking a missing DLL stops the process before any Rust
        // code runs; this guard covers delay-load and gives an actionable error.
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));
        if !dll_present(&exe_dir) {
            return Err(AppError::new(
                ErrorCode::AudioDevice,
                "libmpv-2.dll not found next to the executable; streaming playback \
                 requires it (see LIBMPV_SETUP.md)",
            ));
        }
        // SAFETY: pure query, no handle required.
        let loaded = unsafe { sys::mpv_client_api_version() } as u32;
        if loaded != EXPECTED_CLIENT_API_VERSION {
            return Err(AppError::new(
                ErrorCode::AudioDevice,
                format!(
                    "libmpv version mismatch: built for API {}.{}, loaded library is {}.{}",
                    EXPECTED_CLIENT_API_VERSION >> 16,
                    EXPECTED_CLIENT_API_VERSION & 0xFFFF,
                    loaded >> 16,
                    loaded & 0xFFFF
                ),
            ));
        }
        // SAFETY: returns either a valid handle or null (only on OOM).
        let handle = unsafe { sys::mpv_create() };
        if handle.is_null() {
            return Err(AppError::new(
                ErrorCode::AudioDevice,
                "mpv_create failed (out of memory)",
            ));
        }
        for (name, value) in [
            ("audio-display", "no"),
            ("video", "no"),
            ("vo", "null"),
            ("idle", "yes"),
            ("pause", "yes"),
            // RAM optimization: libmpv defaults to 150 MiB forward + 50 MiB back demuxer cache
            // (meant for 4K video). Cap to 8+4 MiB for audio-only streaming (~8-12 min of Opus)
            // and disable unused scripts/OSC/ytdl subsystems.
            ("demuxer-max-bytes", "8MiB"),
            ("demuxer-max-back-bytes", "4MiB"),
            ("cache-secs", "60"),
            ("load-scripts", "no"),
            ("ytdl", "no"),
            ("osc", "no"),
            ("osd-level", "0"),
            ("config", "no"),
            ("terminal", "no"),
        ] {
            let name = CString::new(name).expect("static option name");
            let value = CString::new(value).expect("static option value");
            // SAFETY: handle is valid; both strings live through the call.
            let status =
                unsafe { sys::mpv_set_option_string(handle, name.as_ptr(), value.as_ptr()) };
            if status < 0 {
                // SAFETY: handle has not been initialized; destroying it is valid.
                unsafe { sys::mpv_terminate_destroy(handle) };
                return Err(AppError::new(
                    ErrorCode::AudioDevice,
                    format!("Could not configure libmpv: {}", error_text(status)),
                ));
            }
        }
        let mpv = Self { handle };
        // SAFETY: handle is valid and owned by `mpv`.
        let status = unsafe { sys::mpv_initialize(mpv.handle) };
        if status < 0 {
            return Err(AppError::new(
                ErrorCode::AudioDevice,
                format!("mpv_initialize failed: {}", error_text(status)),
            ));
        }
        for event in [
            sys::mpv_event_id_MPV_EVENT_FILE_LOADED,
            sys::mpv_event_id_MPV_EVENT_END_FILE,
        ] {
            // SAFETY: initialized handle; event id is from libmpv's public API.
            let status = unsafe { sys::mpv_request_event(mpv.handle, event, 1) };
            if status < 0 {
                return Err(AppError::new(
                    ErrorCode::AudioDevice,
                    format!("Could not enable libmpv events: {}", error_text(status)),
                ));
            }
        }
        Ok(mpv)
    }

    /// Runs a command such as `loadfile`, `seek` or `stop`.
    pub fn command(&self, name: &str, args: &[&str]) -> Result<(), MpvError> {
        let name = CString::new(name).map_err(|_| MpvError::Invalid("command name"))?;
        let args: Vec<CString> = args
            .iter()
            .map(|arg| CString::new(*arg).map_err(|_| MpvError::Invalid("command argument")))
            .collect::<Result<_, _>>()?;
        let mut pointers: Vec<*const std::os::raw::c_char> = Vec::with_capacity(args.len() + 1);
        pointers.push(name.as_ptr());
        pointers.extend(args.iter().map(|arg| arg.as_ptr()));
        pointers.push(std::ptr::null());
        // SAFETY: `pointers` is a NULL-terminated array of valid C strings that
        // outlive the call; the handle is alive for `&self`.
        let status = unsafe { sys::mpv_command(self.handle, pointers.as_mut_ptr()) };
        if status < 0 {
            return Err(MpvError::Call(error_name(status)));
        }
        Ok(())
    }

    /// Sets a property from any value mpv can convert from a string.
    pub fn set_property(&self, name: &str, value: impl std::fmt::Display) -> Result<(), MpvError> {
        let name = CString::new(name).map_err(|_| MpvError::Invalid("property name"))?;
        let value =
            CString::new(value.to_string()).map_err(|_| MpvError::Invalid("property value"))?;
        // SAFETY: both strings are valid and NUL-terminated; handle is alive.
        let status =
            unsafe { sys::mpv_set_property_string(self.handle, name.as_ptr(), value.as_ptr()) };
        if status < 0 {
            return Err(MpvError::Call(error_name(status)));
        }
        Ok(())
    }

    /// Reads a property as a string.
    pub fn get_property(&self, name: &str) -> Result<String, MpvError> {
        let name = CString::new(name).map_err(|_| MpvError::Invalid("property name"))?;
        // SAFETY: mpv allocates the string; it is freed with mpv_free below.
        let raw = unsafe { sys::mpv_get_property_string(self.handle, name.as_ptr()) };
        if raw.is_null() {
            return Err(MpvError::Call("property unavailable"));
        }
        // SAFETY: raw is a valid NUL-terminated string owned by mpv.
        let text = unsafe { CStr::from_ptr(raw) }
            .to_str()
            .map(str::to_owned)
            .map_err(|_| MpvError::Utf8);
        // SAFETY: raw came from mpv_get_property_string.
        unsafe { sys::mpv_free(raw.cast()) };
        text
    }

    /// Reads a property parsed by the caller.
    pub fn get_parsed<T: std::str::FromStr>(&self, name: &str) -> Result<T, MpvError> {
        self.get_property(name)?
            .parse()
            .map_err(|_| MpvError::Invalid("property value"))
    }

    /// Reads one queued event without blocking the audio command thread.
    pub fn poll_event(&self) -> Option<MpvEvent> {
        // SAFETY: handle is alive; timeout 0 makes this non-blocking.
        let event = unsafe { sys::mpv_wait_event(self.handle, 0.0) };
        if event.is_null() {
            return None;
        }
        // SAFETY: mpv owns the event until the next wait_event call.
        let event = unsafe { &*event };
        match event.event_id {
            sys::mpv_event_id_MPV_EVENT_FILE_LOADED => Some(MpvEvent::FileLoaded),
            sys::mpv_event_id_MPV_EVENT_END_FILE if !event.data.is_null() => {
                // SAFETY: END_FILE data points to mpv_event_end_file for this event.
                let end = unsafe { &*event.data.cast::<sys::mpv_event_end_file>() };
                Some(MpvEvent::EndFile {
                    reason: end.reason,
                    error: end.error,
                })
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum MpvEvent {
    FileLoaded,
    EndFile { reason: i32, error: i32 },
}

impl Drop for Mpv {
    fn drop(&mut self) {
        // SAFETY: handle is owned and alive; terminated handles are valid.
        unsafe { sys::mpv_terminate_destroy(self.handle) };
    }
}

/// Best-effort human-readable message for an mpv error code.
fn error_text(status: c_int) -> String {
    // SAFETY: pure lookup for any integer code.
    let raw = unsafe { sys::mpv_error_string(status) };
    if raw.is_null() {
        return format!("error {status}");
    }
    // SAFETY: mpv_error_string returns a static NUL-terminated string.
    unsafe { CStr::from_ptr(raw) }
        .to_string_lossy()
        .into_owned()
}

fn error_name(status: c_int) -> &'static str {
    match status {
        sys::mpv_error_MPV_ERROR_EVENT_QUEUE_FULL => "event queue full",
        sys::mpv_error_MPV_ERROR_NOMEM => "out of memory",
        sys::mpv_error_MPV_ERROR_UNINITIALIZED => "uninitialized",
        sys::mpv_error_MPV_ERROR_INVALID_PARAMETER => "invalid parameter",
        sys::mpv_error_MPV_ERROR_OPTION_NOT_FOUND => "option not found",
        sys::mpv_error_MPV_ERROR_OPTION_FORMAT => "option format",
        sys::mpv_error_MPV_ERROR_OPTION_ERROR => "option error",
        sys::mpv_error_MPV_ERROR_PROPERTY_NOT_FOUND => "property not found",
        sys::mpv_error_MPV_ERROR_PROPERTY_FORMAT => "property format",
        sys::mpv_error_MPV_ERROR_PROPERTY_UNAVAILABLE => "property unavailable",
        sys::mpv_error_MPV_ERROR_PROPERTY_ERROR => "property error",
        sys::mpv_error_MPV_ERROR_COMMAND => "command failed",
        sys::mpv_error_MPV_ERROR_LOADING_FAILED => "loading failed",
        sys::mpv_error_MPV_ERROR_AO_INIT_FAILED => "audio output init failed",
        sys::mpv_error_MPV_ERROR_VO_INIT_FAILED => "video output init failed",
        sys::mpv_error_MPV_ERROR_NOTHING_TO_PLAY => "nothing to play",
        sys::mpv_error_MPV_ERROR_UNKNOWN_FORMAT => "unknown format",
        sys::mpv_error_MPV_ERROR_UNSUPPORTED => "unsupported",
        sys::mpv_error_MPV_ERROR_NOT_IMPLEMENTED => "not implemented",
        _ => "mpv error",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dll_guard_detects_missing_runtime() {
        let dir = std::env::temp_dir().join(format!("spot-mpv-guard-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!dll_present(&dir), "missing DLL must be reported");
        std::fs::write(dir.join("libmpv-2.dll"), b"x").unwrap();
        assert!(dll_present(&dir), "present DLL must be detected");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
