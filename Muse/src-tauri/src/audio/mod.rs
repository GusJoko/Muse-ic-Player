//! Audio engine: owns decoding, output and the queue on a dedicated thread, independent of the UI.
//!
//! One writer (the audio thread) mutates [`PlaybackState`] and mirrors a snapshot for
//! `get_playback_state`. Commands arrive over a FIFO channel, so ordering and seeking are
//! race-free by construction. The frontend only receives throttled events and never PCM.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use cpal::traits::{DeviceTrait as _, HostTrait as _};
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};
use serde::Serialize;

mod mpv;
use crate::database::PlaybackSnapshot;
use crate::error::{AppError, ErrorCode};
use crate::persistence::{PersistRequest, PersistSender};
use crate::state::{PlaybackPosition, PlaybackState, PlaybackStatus, QueueItem, RepeatMode};
use mpv::{Mpv, MpvEvent};

/// UI cadence for `playback-position`; never audio-frame frequency.
const POSITION_INTERVAL: Duration = Duration::from_millis(250);
/// How often the audio thread wakes up without commands to check end-of-track and emit position.
const POLL_TIMEOUT: Duration = Duration::from_millis(50);
/// Pressing "previous" restarts the track instead of jumping back past this position.
const PREVIOUS_RESTART_MS: u64 = 3_000;

/// Extension allowlist for scan discovery and playback validation.
pub const SUPPORTED_EXTENSIONS: &[&str] =
    &["mp3", "flac", "wav", "m4a", "mp4", "aac", "ogg", "oga"];

#[derive(Debug, Clone)]
pub enum AudioCommand {
    /// Play a single track as a one-entry queue (built by the command layer from the DB).
    PlayTrack(QueueItem),
    /// Replace the queue and start at `start_index` (command layer validates bounds).
    SetQueue(Vec<QueueItem>, usize),
    /// Jump directly to an existing queue index without re-fetching the queue.
    JumpToQueue(usize),
    /// Insert one track into the queue without restarting playback.
    /// When `play_next` is true, inserts right after the currently playing track (`queue_index + 1`).
    /// Otherwise inserts at `index` (or appends to the end when `None`).
    InsertQueueItem {
        item: QueueItem,
        index: Option<usize>,
        play_next: bool,
    },
    /// Move a queue entry from `from` to `to`, keeping playback on the same track.
    MoveQueueItem {
        from: usize,
        to: usize,
    },
    /// Remove a queue entry at `index`; removing the current track advances or resets to idle.
    RemoveQueueItem(usize),
    /// Stop playback and empty the queue.
    ClearQueue,
    NextTrack,
    PreviousTrack,
    /// Appends tracks resolved asynchronously by the similar-tracks / collection worker.
    /// When `seed_track_id` is `Some`, stale results from an earlier track are dropped.
    AppendSimilar {
        seed_track_id: Option<i64>,
        items: Vec<QueueItem>,
    },
    /// Interleaves playlist-taste Smart Shuffle recommendations into the live queue.
    InjectSmartTracks {
        generation: u64,
        items: Vec<QueueItem>,
    },
    /// Delivers a lazily resolved stream URL (plus optional audio spec metadata)
    /// back to the audio thread; stale generations are ignored so rapid skips/stops stay race-safe.
    StreamResolved {
        generation: u64,
        index: usize,
        track_id: i64,
        resume_ms: Option<u64>,
        result: Result<ResolvedAudioStream, AppError>,
    },
    SetShuffle(bool),
    /// Toggles Spotify-style Smart Shuffle (enables shuffle + weaves playlist-taste recommendations;
    /// turning it off removes unplayed recommended tracks from the queue).
    SetSmartShuffle(bool),
    SetRepeat(RepeatMode),
    /// Toggles ReplayGain / loudness normalization live for both local and streaming tracks.
    SetNormalization(bool),
    /// Routes playback to a specific audio output device (`None` or `"auto"` = system default).
    SetOutputDevice(Option<String>),
    Pause,
    Resume,
    Stop,
    Seek(u64),
    SetVolume(f32),
    /// Startup restore: load `items[index]`, seek to `position_ms`, stay Paused (never auto-plays).
    RestoreQueue {
        items: Vec<QueueItem>,
        index: usize,
        position_ms: u64,
        volume: f32,
        shuffle: bool,
        repeat_mode: RepeatMode,
    },
}

#[derive(Debug, Clone)]
pub enum AudioEvent {
    State(PlaybackState),
    Position(PlaybackPosition),
    Error(AppError),
}

/// Resolves "similar tracks" asynchronously: the resolver spawns a worker that
/// delivers the results through `tx` as `AudioCommand::AppendSimilar`, so the
/// audio thread never blocks on network I/O (provider failure never breaks playback).
pub type SimilarResolver = Arc<dyn Fn(&QueueItem, Sender<AudioCommand>) + Send + Sync>;

/// Resolves playlist-taste Smart Shuffle recommendations asynchronously from the
/// active playlist's tracks (`Vec<QueueItem>`, `active_index`, `generation`).
pub type SmartShuffleResolver =
    Arc<dyn Fn(Vec<QueueItem>, usize, u64, Sender<AudioCommand>) + Send + Sync>;

/// Transient resolved stream URL plus optional audio spec hints from provider metadata.
#[derive(Debug, Clone)]
pub struct ResolvedAudioStream {
    pub url: String,
    pub bitrate: Option<u64>,
    pub sample_rate: Option<u32>,
    pub codec: Option<String>,
}

/// Resolves a `(provider, external_track_id)` pair to a transient playable URL
/// on demand right when a streaming queue item is about to play.
pub type StreamResolver =
    Arc<dyn Fn(&str, &str) -> Result<ResolvedAudioStream, AppError> + Send + Sync>;

#[derive(Clone)]
pub struct AudioEngine {
    tx: Sender<AudioCommand>,
    snapshot: Arc<Mutex<PlaybackState>>,
}

impl AudioEngine {
    /// Starts the audio thread. `emit` is called from that thread for every UI-relevant change.
    /// `persist` (when present) receives snapshots for the `spot-persist` worker.
    pub fn spawn(
        emit: impl Fn(AudioEvent) + Send + 'static,
        persist: Option<PersistSender>,
        similar: Option<SimilarResolver>,
        smart_shuffle: Option<SmartShuffleResolver>,
        stream_resolver: Option<StreamResolver>,
    ) -> Result<Self, AppError> {
        let (tx, rx) = mpsc::channel();
        let worker_tx = tx.clone();
        let snapshot = Arc::new(Mutex::new(PlaybackState::default()));
        let thread_snapshot = Arc::clone(&snapshot);

        thread::Builder::new()
            .name("spot-audio".into())
            .spawn(move || {
                audio_thread(
                    rx,
                    worker_tx,
                    thread_snapshot,
                    emit,
                    persist,
                    similar,
                    smart_shuffle,
                    stream_resolver,
                )
            })
            .map_err(|e| AppError::new(ErrorCode::AudioThreadUnavailable, e.to_string()))?;

        Ok(Self { tx, snapshot })
    }

    pub fn send(&self, command: AudioCommand) -> Result<(), AppError> {
        self.tx.send(command).map_err(|_| {
            AppError::new(
                ErrorCode::AudioThreadUnavailable,
                "Audio engine is not running",
            )
        })
    }

    pub fn state(&self) -> PlaybackState {
        lock(&self.snapshot).clone()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    // The audio thread never panics while holding the lock, but stay recoverable if it ever does.
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Volume is finite and clamped to `0.0..=1.0`.
pub fn validate_volume(volume: f32) -> Result<f32, AppError> {
    if !volume.is_finite() {
        return Err(AppError::new(
            ErrorCode::InvalidVolume,
            "Volume must be a finite number",
        ));
    }
    Ok(volume.clamp(0.0, 1.0))
}

/// Seek target clamped to the known duration.
pub fn clamp_seek(position_ms: u64, duration_ms: u64) -> u64 {
    if duration_ms == 0 {
        position_ms
    } else {
        position_ms.min(duration_ms)
    }
}

/// One selectable system audio output device (speakers, headset, USB DAC, etc.).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioOutputDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

fn device_friendly_name(dev: &cpal::Device) -> Option<String> {
    dev.description()
        .ok()
        .map(|d| d.name().trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Lists available OS audio output devices (starting with `"auto"` = System Default).
pub fn list_audio_output_devices() -> Vec<AudioOutputDevice> {
    let mut result = vec![AudioOutputDevice {
        id: "auto".to_string(),
        name: "System Default".to_string(),
        is_default: true,
    }];
    let host = cpal::default_host();
    let default_name = host
        .default_output_device()
        .and_then(|d| device_friendly_name(&d));

    let mut seen = std::collections::HashSet::new();
    let mut names: Vec<String> = host
        .output_devices()
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|dev| device_friendly_name(&dev))
        .filter(|s| seen.insert(s.to_ascii_lowercase()))
        .collect();
    names.sort_by_key(|s| s.to_ascii_lowercase());

    for name in names {
        let is_default = default_name
            .as_deref()
            .is_some_and(|def| def.eq_ignore_ascii_case(&name));
        result.push(AudioOutputDevice {
            id: name.clone(),
            name,
            is_default,
        });
    }
    result
}

/// Real-time loudness normalizer wrapper for local `rodio` sources.
/// - When `enabled` is false, passes samples through untouched (zero coloration).
/// - When `enabled` is true and a ReplayGain / R128 tag is present, applies the exact
///   tagged gain shifted to a modern -14 LUFS reference with soft peak protection.
/// - When untagged, smoothly levels RMS loudness toward -14.9 dBFS so quiet/loud local
///   files match YouTube Music streams without clipping or abrupt pumping.
struct NormalizedSource<S> {
    inner: S,
    enabled: Arc<AtomicBool>,
    tagged_gain: Option<f32>,
    env_sq: f32,
    current_gain: f32,
    env_alpha: f32,
    gain_alpha: f32,
}

impl<S: Source<Item = f32>> NormalizedSource<S> {
    fn new(inner: S, enabled: Arc<AtomicBool>, replaygain_db: Option<f32>) -> Self {
        let rate = inner.sample_rate().get().max(8_000) as f32;
        let channels = inner.channels().get().max(1) as f32;
        let samples_per_sec = rate * channels;
        // Shift classic -18 LUFS ReplayGain target by +4 dB to match YouTube Music (-14 LUFS).
        let tagged_gain = replaygain_db.map(|db| {
            let shifted = (db + 4.0).clamp(-12.0, 9.0);
            10.0f32.powf(shifted / 20.0)
        });
        Self {
            inner,
            enabled,
            tagged_gain,
            env_sq: 0.175 * 0.175,
            current_gain: tagged_gain.unwrap_or(1.0),
            env_alpha: (1.0 / (samples_per_sec * 0.65)).clamp(1e-6, 0.01),
            gain_alpha: (1.0 / (samples_per_sec * 0.45)).clamp(1e-6, 0.01),
        }
    }
}

impl<S: Source<Item = f32>> Iterator for NormalizedSource<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let sample = self.inner.next()?;
        if !self.enabled.load(Ordering::Relaxed) {
            return Some(sample);
        }
        let target_gain = if let Some(fixed) = self.tagged_gain {
            fixed
        } else {
            let sq = sample * sample;
            self.env_sq += (sq - self.env_sq) * self.env_alpha;
            let rms = self.env_sq.sqrt().max(0.015);
            // Target ~ -15 dBFS RMS; avoid boosting near-silence floor.
            if rms < 0.025 {
                self.current_gain
            } else {
                (0.175 / rms).clamp(0.28, 2.6)
            }
        };
        self.current_gain += (target_gain - self.current_gain) * self.gain_alpha;
        let out = sample * self.current_gain;
        // Soft peak limiter above 0.92 to prevent harsh digital clipping.
        let limited = if out.abs() > 0.92 {
            out.signum() * (0.92 + 0.075 * ((out.abs() - 0.92) / 0.075).tanh())
        } else {
            out
        };
        Some(limited.clamp(-0.995, 0.995))
    }
}

impl<S: Source<Item = f32>> Source for NormalizedSource<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }
    fn channels(&self) -> rodio::ChannelCount {
        self.inner.channels()
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        self.inner.try_seek(pos)
    }
}

fn find_cpal_device(device_name: Option<&str>) -> Option<cpal::Device> {
    let target = device_name?.trim();
    if target.is_empty() || target.eq_ignore_ascii_case("auto") {
        return None;
    }
    let host = cpal::default_host();
    let lower = target.to_ascii_lowercase();
    let devices: Vec<cpal::Device> = host.output_devices().ok()?.collect();
    // Prefer exact match, then case-insensitive substring match.
    devices
        .iter()
        .find(|d| device_friendly_name(d).is_some_and(|n| n.eq_ignore_ascii_case(target)))
        .or_else(|| {
            devices.iter().find(|d| {
                device_friendly_name(d).is_some_and(|n| n.to_ascii_lowercase().contains(&lower))
            })
        })
        .cloned()
}

/// Resolves a friendly device name (from `cpal`) to libmpv's `audio-device` identifier
/// (e.g. `"wasapi/{guid}"`), falling back to `"auto"` when unplugged or default.
fn resolve_mpv_audio_device(mpv: &Mpv, device_name: Option<&str>) -> String {
    let Some(target) = device_name
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"))
    else {
        return "auto".to_string();
    };
    let Ok(raw_json) = mpv.get_property("audio-device-list") else {
        return "auto".to_string();
    };
    let Ok(list) = serde_json::from_str::<Vec<serde_json::Value>>(&raw_json) else {
        return "auto".to_string();
    };
    let lower = target.to_ascii_lowercase();
    // Prefer WASAPI devices matching the friendly Windows description.
    for prefer_wasapi in [true, false] {
        for entry in &list {
            let Some(name) = entry.get("name").and_then(|v| v.as_str()) else {
                continue;
            };
            if prefer_wasapi && !name.starts_with("wasapi/") {
                continue;
            }
            let desc = entry
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if desc == lower || desc.contains(&lower) || lower.contains(&desc) && !desc.is_empty() {
                return name.to_string();
            }
        }
    }
    "auto".to_string()
}

const MPV_NORM_FILTER: &str = "lavfi=[dynaudnorm=f=150:g=15:p=0.90:m=5:s=12]";

/// Local files stay on Rodio; streamed URLs use libmpv's codecs and range-based input.
enum Output {
    Rodio(Box<RodioOutput>),
    Mpv(Mpv),
}

struct RodioOutput {
    _sink: MixerDeviceSink,
    player: Player,
}

impl Output {
    fn open(volume: f32, device_name: Option<&str>) -> Result<Self, AppError> {
        let sink = if let Some(dev) = find_cpal_device(device_name) {
            DeviceSinkBuilder::from_device(dev)
                .and_then(|b| b.open_sink_or_fallback())
                .or_else(|_| DeviceSinkBuilder::open_default_sink())
        } else {
            DeviceSinkBuilder::open_default_sink()
        }
        .map_err(|e| {
            AppError::new(
                ErrorCode::AudioDevice,
                format!("No audio output device: {e}"),
            )
        })?;
        let player = Player::connect_new(sink.mixer());
        player.set_volume(volume);
        Ok(Self::Rodio(Box::new(RodioOutput {
            _sink: sink,
            player,
        })))
    }

    fn open_mpv(
        url: &str,
        volume: f32,
        normalize: bool,
        device_name: Option<&str>,
    ) -> Result<Self, AppError> {
        let mpv = Mpv::new()?;
        let mpv_dev = resolve_mpv_audio_device(&mpv, device_name);
        let _ = mpv.set_property("audio-device", mpv_dev);
        if normalize {
            let _ = mpv.set_property("replaygain", "track");
            let _ = mpv.set_property("replaygain-clip", "no");
            let _ = mpv.set_property("af", MPV_NORM_FILTER);
        }
        mpv.set_property("volume", volume * 100.0)
            .map_err(mpv_error)?;
        mpv.command("loadfile", &[url, "replace"])
            .map_err(mpv_error)?;
        mpv.set_property("pause", "no").map_err(mpv_error)?;
        Ok(Self::Mpv(mpv))
    }

    fn set_normalization(&self, enabled: bool) {
        if let Self::Mpv(mpv) = self {
            if enabled {
                let _ = mpv.set_property("replaygain", "track");
                let _ = mpv.set_property("replaygain-clip", "no");
                let _ = mpv.set_property("af", MPV_NORM_FILTER);
            } else {
                let _ = mpv.set_property("af", "");
                let _ = mpv.set_property("replaygain", "no");
            }
        }
    }

    fn set_mpv_device(&self, device_name: Option<&str>) {
        if let Self::Mpv(mpv) = self {
            let mpv_dev = resolve_mpv_audio_device(mpv, device_name);
            let _ = mpv.set_property("audio-device", mpv_dev);
        }
    }

    fn stop(&self) {
        match self {
            Self::Rodio(output) => output.player.stop(),
            Self::Mpv(mpv) => {
                let _ = mpv.command("stop", &[]);
            }
        }
    }

    fn pause(&self, paused: bool) {
        match self {
            Self::Rodio(output) => {
                if paused {
                    output.player.pause();
                } else {
                    output.player.play();
                }
            }
            Self::Mpv(mpv) => {
                let _ = mpv.set_property("pause", if paused { "yes" } else { "no" });
            }
        }
    }

    fn seek(&self, position_ms: u64) -> Result<(), AppError> {
        match self {
            Self::Rodio(output) => output
                .player
                .try_seek(Duration::from_millis(position_ms))
                .map_err(|e| {
                    AppError::new(
                        ErrorCode::InvalidSeek,
                        format!("This track cannot seek: {e}"),
                    )
                }),
            Self::Mpv(mpv) => {
                let seconds = (position_ms as f64 / 1000.0).to_string();
                mpv.command("seek", &[&seconds, "absolute+exact"])
                    .map_err(mpv_error)
            }
        }
    }

    fn set_volume(&self, volume: f32) {
        match self {
            Self::Rodio(output) => output.player.set_volume(volume),
            Self::Mpv(mpv) => {
                let _ = mpv.set_property("volume", volume * 100.0);
            }
        }
    }

    fn position_ms(&self) -> Option<u64> {
        match self {
            Self::Rodio(output) => Some(output.player.get_pos().as_millis() as u64),
            Self::Mpv(mpv) => mpv
                .get_parsed::<f64>("time-pos")
                .ok()
                .map(|seconds| (seconds.max(0.0) * 1000.0) as u64),
        }
    }

    fn duration_ms(&self) -> Option<u64> {
        match self {
            Self::Rodio(_) => None,
            Self::Mpv(mpv) => mpv
                .get_parsed::<f64>("duration")
                .ok()
                .map(|seconds| (seconds.max(0.0) * 1000.0) as u64),
        }
    }

    /// Bitrate in bits per second; only mpv streams report it (`audio-bitrate` preferred,
    /// falling back to `container-bitrate`).
    fn bitrate(&self) -> Option<u64> {
        match self {
            Self::Rodio(_) => None,
            Self::Mpv(mpv) => mpv
                .get_parsed::<f64>("audio-bitrate")
                .ok()
                .filter(|bps| *bps > 0.0)
                .or_else(|| {
                    mpv.get_parsed::<f64>("container-bitrate")
                        .ok()
                        .filter(|bps| *bps > 0.0)
                })
                .map(|bps| bps as u64),
        }
    }

    /// Sample rate in Hz (e.g. 48000); only mpv streams report it dynamically.
    fn sample_rate(&self) -> Option<u32> {
        match self {
            Self::Rodio(_) => None,
            Self::Mpv(mpv) => mpv
                .get_parsed::<f64>("audio-params/samplerate")
                .ok()
                .filter(|hz| *hz > 0.0)
                .map(|hz| hz.round() as u32),
        }
    }

    /// Audio codec name; only mpv streams report it.
    fn codec(&self) -> Option<String> {
        match self {
            Self::Rodio(_) => None,
            Self::Mpv(mpv) => mpv
                .get_parsed::<String>("current-tracks/audio/codec")
                .ok()
                .filter(|s| !s.is_empty()),
        }
    }

    fn poll_event(&self) -> Option<MpvEvent> {
        match self {
            Self::Mpv(mpv) => mpv.poll_event(),
            Self::Rodio(_) => None,
        }
    }

    fn ended(&self) -> bool {
        match self {
            Self::Rodio(output) => output.player.empty(),
            Self::Mpv(_) => false,
        }
    }
}

fn mpv_error(error: mpv::MpvError) -> AppError {
    AppError::new(
        ErrorCode::ProviderError,
        format!("Stream playback failed: {error}"),
    )
}

/// Index of the next track for a manual skip; manual skips always wrap.
fn next_manual_index(
    state: &PlaybackState,
    recent_ids: &VecDeque<i64>,
    rng_seed: u64,
) -> Option<usize> {
    if state.queue.is_empty() {
        return None;
    }
    if state.shuffle && state.queue.len() > 1 {
        return pick_similar_shuffle_index(state, recent_ids, rng_seed);
    }
    Some(match state.queue_index {
        Some(index) => (index + 1) % state.queue.len(),
        None => 0,
    })
}

/// Index of the next track when the current one ends naturally.
/// `RepeatMode::Off` stops at the end of the queue; `All` wraps; `One` is handled by the caller.
fn next_auto_index(
    state: &PlaybackState,
    recent_ids: &VecDeque<i64>,
    rng_seed: u64,
) -> Option<usize> {
    if state.queue.is_empty() {
        return None;
    }
    let index = state.queue_index.unwrap_or(0);
    match state.repeat_mode {
        RepeatMode::All => {
            if state.shuffle && state.queue.len() > 1 {
                pick_similar_shuffle_index(state, recent_ids, rng_seed)
            } else {
                Some((index + 1) % state.queue.len())
            }
        }
        RepeatMode::Off => {
            if state.shuffle && state.queue.len() > 1 {
                pick_similar_shuffle_index(state, recent_ids, rng_seed)
            } else if index + 1 < state.queue.len() {
                Some(index + 1)
            } else {
                None
            }
        }
        RepeatMode::One => Some(index),
    }
}

fn next_rng_step(state: &mut u64) -> u64 {
    let mut x = *state;
    if x == 0 {
        x = 0x9e37_79b9_7f4a_7c15;
    }
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

fn primary_artist_key(raw: Option<&str>) -> Option<String> {
    let text = raw?.trim().to_ascii_lowercase();
    if text.is_empty() {
        return None;
    }
    let head = text
        .split([',', '&', '×', ';', '/'])
        .next()
        .unwrap_or(&text)
        .split(" feat.")
        .next()
        .unwrap_or(&text)
        .split(" ft.")
        .next()
        .unwrap_or(&text)
        .trim();
    (!head.is_empty()).then(|| head.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScriptFamily {
    Latin,
    Japanese,
    Korean,
    Cyrillic,
    Arabic,
    Other,
}

fn script_family(text: &str) -> ScriptFamily {
    let mut has_jp = false;
    let mut has_kr = false;
    let mut has_cyr = false;
    let mut has_ar = false;
    let mut has_lat = false;
    for ch in text.chars() {
        match ch as u32 {
            0x3040..=0x30FF | 0x4E00..=0x9FFF => has_jp = true,
            0xAC00..=0xD7AF | 0x1100..=0x11FF => has_kr = true,
            0x0400..=0x04FF => has_cyr = true,
            0x0600..=0x06FF => has_ar = true,
            _ if ch.is_ascii_alphabetic() => has_lat = true,
            _ => {}
        }
    }
    if has_jp {
        ScriptFamily::Japanese
    } else if has_kr {
        ScriptFamily::Korean
    } else if has_cyr {
        ScriptFamily::Cyrillic
    } else if has_ar {
        ScriptFamily::Arabic
    } else if has_lat {
        ScriptFamily::Latin
    } else {
        ScriptFamily::Other
    }
}

/// Computes how similar `candidate` is to the currently playing `current` track.
/// Higher weights mean shuffle is much more likely to pick a cohesive, vibe-matched song.
fn similarity_weight(
    current: &QueueItem,
    candidate: &QueueItem,
    consecutive_same_artist: usize,
) -> u32 {
    let mut score: u32 = 8;

    let cur_artist = primary_artist_key(current.artist.as_deref());
    let cand_artist = primary_artist_key(candidate.artist.as_deref());
    if let (Some(a), Some(b)) = (&cur_artist, &cand_artist) {
        if a == b {
            // Strongly prefer same artist, tapering gently after 2 back-to-back songs
            // so shuffle blends into related artists rather than looping one artist forever.
            score += if consecutive_same_artist < 2 { 45 } else { 14 };
        } else if a.contains(b.as_str()) || b.contains(a.as_str()) {
            score += 28;
        }
    }

    if let (Some(a), Some(b)) = (
        current
            .album
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
        candidate
            .album
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
    ) && a.eq_ignore_ascii_case(b)
    {
        score += 22;
    }

    let cur_src = current.provider_ref.as_ref().map(|(p, _)| p.as_str());
    let cand_src = candidate.provider_ref.as_ref().map(|(p, _)| p.as_str());
    if cur_src == cand_src {
        score += 12;
    }

    let cur_sig = format!(
        "{} {}",
        current.title,
        current.artist.as_deref().unwrap_or("")
    );
    let cand_sig = format!(
        "{} {}",
        candidate.title,
        candidate.artist.as_deref().unwrap_or("")
    );
    let cur_script = script_family(&cur_sig);
    if cur_script != ScriptFamily::Other && cur_script == script_family(&cand_sig) {
        score += 18;
    }

    if let (Some(d1), Some(d2)) = (current.duration_ms, candidate.duration_ms)
        && d1 > 0
        && d2 > 0
    {
        let diff = d1.abs_diff(d2);
        if diff * 4 <= d1.max(d2) {
            score += 10;
        }
    }

    // Feedback loop from SQLite listening affinities: boost Liked & completed tracks,
    // penalize frequently/recently skipped (< 15s) tracks.
    let affinity_delta = crate::ranking::global_affinities().score_delta(
        candidate.id,
        &candidate.title,
        candidate.artist.as_deref(),
    );
    ((score as i32) + affinity_delta).max(1) as u32
}

/// Similarity-weighted shuffle that avoids repeating recent tracks while strongly favoring
/// songs related to the currently playing track (artist, album, script/language, duration).
fn pick_similar_shuffle_index(
    state: &PlaybackState,
    recent_ids: &VecDeque<i64>,
    rng_seed: u64,
) -> Option<usize> {
    let len = state.queue.len();
    if len == 0 {
        return None;
    }
    if len == 1 {
        return Some(0);
    }
    let current_idx = state.queue_index.unwrap_or(0).min(len - 1);
    let current = &state.queue[current_idx];

    // Prefer candidates not in recent history; fall back to all non-current indices if exhausted.
    let mut candidates: Vec<usize> = (0..len)
        .filter(|&i| i != current_idx && !recent_ids.contains(&state.queue[i].id))
        .collect();
    if candidates.is_empty() {
        candidates = (0..len).filter(|&i| i != current_idx).collect();
    }

    let cur_artist = primary_artist_key(current.artist.as_deref());
    let consecutive_same_artist = if let Some(ref ca) = cur_artist {
        recent_ids
            .iter()
            .rev()
            .take_while(|id| {
                state
                    .queue
                    .iter()
                    .find(|q| q.id == **id)
                    .and_then(|q| primary_artist_key(q.artist.as_deref()))
                    .as_deref()
                    == Some(ca.as_str())
            })
            .count()
    } else {
        0
    };

    let weights: Vec<(usize, u32)> = candidates
        .into_iter()
        .map(|i| {
            (
                i,
                similarity_weight(current, &state.queue[i], consecutive_same_artist),
            )
        })
        .collect();
    let total: u64 = weights.iter().map(|(_, w)| u64::from(*w)).sum();
    if total == 0 {
        return Some((current_idx + 1) % len);
    }

    let mut pick = rng_seed % total;
    for (idx, w) in weights {
        let w64 = u64::from(w);
        if pick < w64 {
            return Some(idx);
        }
        pick -= w64;
    }
    Some((current_idx + 1) % len)
}

fn record_recent(recent_ids: &mut VecDeque<i64>, track_id: Option<i64>, queue_len: usize) {
    let Some(id) = track_id else {
        return;
    };
    if recent_ids.back().copied() == Some(id) {
        return;
    }
    let cap = (queue_len / 2).clamp(3, 12);
    recent_ids.push_back(id);
    while recent_ids.len() > cap {
        recent_ids.pop_front();
    }
}

/// Applies asynchronously resolved similar/collection tracks to `state`.
/// Returns `Some(start_index)` if playback was Idle and should immediately start at `start_index`,
/// or `None` if tracks were appended silently to Up Next (or ignored due to a stale seed).
fn apply_similar_items(
    state: &mut PlaybackState,
    seed_track_id: Option<i64>,
    items: Vec<QueueItem>,
) -> (bool, Option<usize>) {
    if items.is_empty() {
        return (false, None);
    }
    if state.status != PlaybackStatus::Idle
        && let Some(seed) = seed_track_id
        && state.track_id != Some(seed)
    {
        return (false, None);
    }
    let existing_ids: std::collections::HashSet<i64> = state.queue.iter().map(|q| q.id).collect();
    let mut existing_semantic: std::collections::HashSet<String> = state
        .queue
        .iter()
        .map(|q| crate::ranking::normalize_semantic_key(&q.title, q.artist.as_deref()))
        .filter(|k| !k.is_empty())
        .collect();
    let mut fresh: Vec<QueueItem> = Vec::with_capacity(items.len());
    for item in items {
        if existing_ids.contains(&item.id) {
            continue;
        }
        let sem = crate::ranking::normalize_semantic_key(&item.title, item.artist.as_deref());
        if !sem.is_empty() && !existing_semantic.insert(sem) {
            continue;
        }
        fresh.push(item);
    }
    if fresh.is_empty() {
        return (false, None);
    }
    // Sort incoming recommendations so liked / completed tracks bubble up and
    // recently skipped (< 15s) tracks sink to the bottom (or get filtered if heavily skipped).
    let affinities = crate::ranking::global_affinities();
    fresh.sort_by(|a, b| {
        let sa = affinities.score_delta(a.id, &a.title, a.artist.as_deref());
        let sb = affinities.score_delta(b.id, &b.title, b.artist.as_deref());
        sb.cmp(&sa)
    });
    let start = state.queue.len();
    state.queue.extend(fresh);
    if state.status == PlaybackStatus::Idle {
        (true, Some(start))
    } else {
        (true, None)
    }
}

/// Weaves Smart Shuffle recommendations every ~3rd slot after the currently playing track,
/// skipping duplicates by track ID or semantic `(title, artist)` key.
fn interleave_smart_tracks(state: &mut PlaybackState, items: Vec<QueueItem>) -> bool {
    if items.is_empty() || state.queue.is_empty() {
        return false;
    }
    let mut existing_ids: std::collections::HashSet<i64> =
        state.queue.iter().map(|q| q.id).collect();
    let mut existing_semantic: std::collections::HashSet<String> = state
        .queue
        .iter()
        .map(|q| crate::ranking::normalize_semantic_key(&q.title, q.artist.as_deref()))
        .filter(|k| !k.is_empty())
        .collect();

    let mut fresh: Vec<QueueItem> = Vec::with_capacity(items.len());
    for mut item in items {
        if !existing_ids.insert(item.id) {
            continue;
        }
        let sem = crate::ranking::normalize_semantic_key(&item.title, item.artist.as_deref());
        if !sem.is_empty() && !existing_semantic.insert(sem) {
            continue;
        }
        item.recommended = true;
        fresh.push(item);
    }
    if fresh.is_empty() {
        return false;
    }

    let anchor = state.queue_index.unwrap_or(0);
    // Insert at anchor + 2, anchor + 5, anchor + 8, ... (clamped to queue.len()).
    let mut offset = 2usize;
    for item in fresh {
        let pos = (anchor + offset).min(state.queue.len());
        state.queue.insert(pos, item);
        offset += 3;
    }
    true
}

/// Removes all unplayed Smart Shuffle (`recommended == true`) entries from the queue
/// while keeping `queue_index` locked onto the currently active track.
fn strip_recommended_tracks(state: &mut PlaybackState) -> bool {
    if !state.queue.iter().any(|q| q.recommended) {
        return false;
    }
    let before_len = state.queue.len();
    let cur = state.queue_index;
    let mut new_index: Option<usize> = None;
    let mut kept: Vec<QueueItem> = Vec::with_capacity(before_len);
    for (idx, item) in state.queue.drain(..).enumerate() {
        if Some(idx) == cur {
            new_index = Some(kept.len());
            kept.push(item);
        } else if !item.recommended {
            kept.push(item);
        }
    }
    let changed = kept.len() != before_len;
    state.queue = kept;
    state.queue_index = new_index;
    changed
}

fn trigger_smart_shuffle(
    state: &PlaybackState,
    resolver: &Option<SmartShuffleResolver>,
    generation: u64,
    worker_tx: &Sender<AudioCommand>,
) {
    let Some(resolve) = resolver.as_ref() else {
        return;
    };
    if state.queue.is_empty() {
        return;
    }
    // Base taste on the user's real playlist items so recommendations stay faithful
    // to the playlist's vibe rather than drifting on previous suggestions.
    let active_id = state
        .queue_index
        .and_then(|i| state.queue.get(i))
        .map(|q| q.id);
    let seeds: Vec<QueueItem> = state
        .queue
        .iter()
        .filter(|q| !q.recommended || Some(q.id) == active_id)
        .cloned()
        .collect();
    if seeds.is_empty() {
        return;
    }
    let active_pos = active_id
        .and_then(|id| seeds.iter().position(|q| q.id == id))
        .unwrap_or(0);
    resolve(seeds, active_pos, generation, worker_tx.clone());
}

/// Moves a queue entry from `from` to `to`, keeping `queue_index` on the same entry.
fn move_queue_entry(state: &mut PlaybackState, from: usize, to: usize) -> bool {
    let len = state.queue.len();
    if from >= len || to >= len || from == to {
        return false;
    }
    let item = state.queue.remove(from);
    state.queue.insert(to, item);
    if let Some(current) = state.queue_index {
        state.queue_index = Some(if current == from {
            to
        } else if from < current && current <= to {
            current - 1
        } else if to <= current && current < from {
            current + 1
        } else {
            current
        });
    }
    true
}

/// Inserts `item` into the queue at `index` (or end when `None`), adjusting `queue_index`
/// so the currently playing track stays unchanged. Returns `true` if the queue was empty.
fn insert_queue_entry(state: &mut PlaybackState, item: QueueItem, index: Option<usize>) -> bool {
    let was_empty = state.queue.is_empty();
    let pos = index
        .map(|i| i.min(state.queue.len()))
        .unwrap_or(state.queue.len());
    state.queue.insert(pos, item);
    if let Some(current) = state.queue_index
        && pos <= current
    {
        state.queue_index = Some(current + 1);
    }
    was_empty
}

/// Removes a queue entry at `index`. Returns `(changed, removed_current)`.
fn remove_queue_entry(state: &mut PlaybackState, index: usize) -> (bool, bool) {
    if index >= state.queue.len() {
        return (false, false);
    }
    state.queue.remove(index);
    match state.queue_index {
        Some(current) if current == index => {
            if state.queue.is_empty() {
                state.queue_index = None;
            } else {
                state.queue_index = Some(index.min(state.queue.len() - 1));
            }
            (true, true)
        }
        Some(current) if index < current => {
            state.queue_index = Some(current - 1);
            (true, false)
        }
        _ => (true, false),
    }
}

/// Debounced-persist snapshot built from live engine state. Streams (`id < 0`) have no
/// database row, so they are never persisted.
fn snapshot_of(state: &PlaybackState) -> PlaybackSnapshot {
    PlaybackSnapshot {
        queue_track_ids: state
            .queue
            .iter()
            .map(|item| item.id)
            .filter(|id| *id >= 0)
            .collect(),
        queue_index: state.queue_index,
        position_ms: state.position_ms,
        volume: state.volume,
        shuffle: state.shuffle,
        repeat_mode: state.repeat_mode,
    }
}

/// Hands a snapshot to the persistence worker without ever blocking the audio thread.
fn persist_state(persist: Option<&PersistSender>, state: &PlaybackState, immediate: bool) {
    if let Some(tx) = persist {
        let _ = tx.try_send(PersistRequest {
            snapshot: snapshot_of(state),
            immediate,
        });
    }
}

struct AudioConfig {
    normalize: Arc<AtomicBool>,
    output_device: Option<String>,
}

#[allow(clippy::too_many_arguments)]
fn audio_thread(
    rx: Receiver<AudioCommand>,
    worker_tx: Sender<AudioCommand>,
    snapshot: Arc<Mutex<PlaybackState>>,
    emit: impl Fn(AudioEvent),
    persist: Option<PersistSender>,
    similar: Option<SimilarResolver>,
    smart_shuffle_resolver: Option<SmartShuffleResolver>,
    stream_resolver: Option<StreamResolver>,
) {
    let mut state = PlaybackState::default();
    let mut output: Option<Output> = None;
    let mut config = AudioConfig {
        normalize: Arc::new(AtomicBool::new(false)),
        output_device: None,
    };
    let mut last_position_emit: Option<Instant> = None;
    let mut pending_seek: Option<(u64, Instant)> = None;
    let mut pending_resume_seek: Option<u64> = None;
    let mut eof_recovery_count: usize = 0;
    let mut play_next_pending: usize = 0;
    let mut recent_ids: VecDeque<i64> = VecDeque::new();
    let mut load_generation: u64 = 0;
    let mut smart_generation: u64 = 0;
    let mut consecutive_stream_failures: usize = 0;
    let mut rng_state: u64 = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x517c_c1b7_2722_0a95);

    let publish = |state: &PlaybackState, emit: &dyn Fn(AudioEvent)| {
        *lock(&snapshot) = state.clone();
        emit(AudioEvent::State(state.clone()));
    };
    let emit_position = |state: &PlaybackState, emit: &dyn Fn(AudioEvent)| {
        emit(AudioEvent::Position(PlaybackPosition {
            track_id: state.track_id,
            position_ms: state.position_ms,
            duration_ms: state.duration_ms,
        }));
    };

    loop {
        let mut immediate = false;
        match rx.recv_timeout(POLL_TIMEOUT) {
            Ok(command) => {
                immediate = matches!(
                    command,
                    AudioCommand::Pause
                        | AudioCommand::Stop
                        | AudioCommand::PlayTrack(_)
                        | AudioCommand::SetQueue(_, _)
                        | AudioCommand::JumpToQueue(_)
                        | AudioCommand::InsertQueueItem { .. }
                        | AudioCommand::MoveQueueItem { .. }
                        | AudioCommand::RemoveQueueItem(_)
                        | AudioCommand::ClearQueue
                        | AudioCommand::NextTrack
                        | AudioCommand::PreviousTrack
                        | AudioCommand::RestoreQueue { .. }
                        | AudioCommand::AppendSimilar { .. }
                );
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    match command {
                        AudioCommand::PlayTrack(item) => {
                            let seed_item = item.clone();
                            state.queue = vec![item];
                            state.queue_index = None;
                            pending_seek = None;
                            pending_resume_seek = None;
                            eof_recovery_count = 0;
                            play_next_pending = 0;
                            recent_ids.clear();
                            consecutive_stream_failures = 0;
                            start_from_any(
                                Some(0),
                                &mut state,
                                &mut output,
                                &config,
                                &emit,
                                &publish,
                                &stream_resolver,
                                &worker_tx,
                                &mut load_generation,
                            );
                            record_recent(&mut recent_ids, state.track_id, state.queue.len());
                            last_position_emit = Some(Instant::now());
                            // Immediately populate similar Up Next tracks in the background so
                            // queue & smart shuffle have related songs ready right away.
                            if let Some(resolve) = similar.as_ref() {
                                resolve(&seed_item, worker_tx.clone());
                            }
                        }
                        AudioCommand::SetQueue(queue, start) => {
                            state.queue = queue;
                            state.queue_index = None;
                            pending_seek = None;
                            pending_resume_seek = None;
                            eof_recovery_count = 0;
                            play_next_pending = 0;
                            recent_ids.clear();
                            consecutive_stream_failures = 0;
                            smart_generation = smart_generation.wrapping_add(1);
                            if !state.queue.is_empty() {
                                start_from_any(
                                    Some(start.min(state.queue.len() - 1)),
                                    &mut state,
                                    &mut output,
                                    &config,
                                    &emit,
                                    &publish,
                                    &stream_resolver,
                                    &worker_tx,
                                    &mut load_generation,
                                );
                                record_recent(&mut recent_ids, state.track_id, state.queue.len());
                                if state.smart_shuffle {
                                    trigger_smart_shuffle(
                                        &state,
                                        &smart_shuffle_resolver,
                                        smart_generation,
                                        &worker_tx,
                                    );
                                }
                            } else {
                                load_generation = load_generation.wrapping_add(1);
                                reset_to_idle_pub(&mut state, &emit, &publish);
                            }
                            last_position_emit = Some(Instant::now());
                        }
                        AudioCommand::JumpToQueue(index) => {
                            if index < state.queue.len() {
                                pending_seek = None;
                                pending_resume_seek = None;
                                eof_recovery_count = 0;
                                play_next_pending = 0;
                                consecutive_stream_failures = 0;
                                start_from_any(
                                    Some(index),
                                    &mut state,
                                    &mut output,
                                    &config,
                                    &emit,
                                    &publish,
                                    &stream_resolver,
                                    &worker_tx,
                                    &mut load_generation,
                                );
                                record_recent(&mut recent_ids, state.track_id, state.queue.len());
                                maybe_refill_similar(&state, &similar, &worker_tx);
                                last_position_emit = Some(Instant::now());
                            }
                        }
                        AudioCommand::InsertQueueItem {
                            item,
                            index,
                            play_next,
                        } => {
                            let target = if play_next {
                                Some(state.queue_index.map(|i| i + 1).unwrap_or(0))
                            } else {
                                index
                            };
                            let was_empty = insert_queue_entry(&mut state, item, target);
                            if was_empty {
                                pending_seek = None;
                                pending_resume_seek = None;
                                eof_recovery_count = 0;
                                play_next_pending = 0;
                                consecutive_stream_failures = 0;
                                start_from_any(
                                    Some(0),
                                    &mut state,
                                    &mut output,
                                    &config,
                                    &emit,
                                    &publish,
                                    &stream_resolver,
                                    &worker_tx,
                                    &mut load_generation,
                                );
                                last_position_emit = Some(Instant::now());
                            } else {
                                if play_next {
                                    play_next_pending = play_next_pending.saturating_add(1);
                                }
                                publish(&state, &emit);
                            }
                        }
                        AudioCommand::MoveQueueItem { from, to } => {
                            if move_queue_entry(&mut state, from, to) {
                                publish(&state, &emit);
                            }
                        }
                        AudioCommand::RemoveQueueItem(index) => {
                            let (changed, removed_current) = remove_queue_entry(&mut state, index);
                            if changed {
                                if removed_current {
                                    pending_seek = None;
                                    pending_resume_seek = None;
                                    eof_recovery_count = 0;
                                    consecutive_stream_failures = 0;
                                    if let Some(next) = state.queue_index {
                                        start_from_any(
                                            Some(next),
                                            &mut state,
                                            &mut output,
                                            &config,
                                            &emit,
                                            &publish,
                                            &stream_resolver,
                                            &worker_tx,
                                            &mut load_generation,
                                        );
                                        last_position_emit = Some(Instant::now());
                                    } else {
                                        load_generation = load_generation.wrapping_add(1);
                                        if let Some(out) = &output {
                                            out.stop();
                                        }
                                        output = None;
                                        reset_to_idle_pub(&mut state, &emit, &publish);
                                    }
                                } else {
                                    publish(&state, &emit);
                                }
                            }
                        }
                        AudioCommand::ClearQueue => {
                            load_generation = load_generation.wrapping_add(1);
                            play_next_pending = 0;
                            if let Some(out) = &output {
                                out.stop();
                            }
                            output = None;
                            pending_seek = None;
                            reset_to_idle_pub(&mut state, &emit, &publish);
                        }
                        AudioCommand::NextTrack => {
                            pending_seek = None;
                            pending_resume_seek = None;
                            eof_recovery_count = 0;
                            consecutive_stream_failures = 0;
                            let seed = next_rng_step(&mut rng_state);
                            let index = if play_next_pending > 0
                                && let Some(cur) = state.queue_index
                                && cur + 1 < state.queue.len()
                            {
                                play_next_pending -= 1;
                                Some(cur + 1)
                            } else {
                                play_next_pending = 0;
                                next_manual_index(&state, &recent_ids, seed)
                            };
                            start_from_any(
                                index,
                                &mut state,
                                &mut output,
                                &config,
                                &emit,
                                &publish,
                                &stream_resolver,
                                &worker_tx,
                                &mut load_generation,
                            );
                            record_recent(&mut recent_ids, state.track_id, state.queue.len());
                            maybe_refill_similar(&state, &similar, &worker_tx);
                            last_position_emit = Some(Instant::now());
                        }
                        AudioCommand::PreviousTrack => {
                            pending_seek = None;
                            pending_resume_seek = None;
                            eof_recovery_count = 0;
                            consecutive_stream_failures = 0;
                            let seed = next_rng_step(&mut rng_state);
                            previous_track(
                                &mut state,
                                &mut output,
                                &config,
                                &emit,
                                &publish,
                                &recent_ids,
                                seed,
                                &stream_resolver,
                                &worker_tx,
                                &mut load_generation,
                            );
                            record_recent(&mut recent_ids, state.track_id, state.queue.len());
                            last_position_emit = Some(Instant::now());
                        }
                        AudioCommand::SetShuffle(shuffle) => {
                            state.shuffle = shuffle;
                            if !shuffle && state.smart_shuffle {
                                state.smart_shuffle = false;
                                smart_generation = smart_generation.wrapping_add(1);
                                strip_recommended_tracks(&mut state);
                            }
                            publish(&state, &emit);
                            if shuffle
                                && state.queue.len() <= 2
                                && let Some(resolve) = similar.as_ref()
                                && let Some(idx) = state.queue_index
                                && let Some(item) = state.queue.get(idx).cloned()
                            {
                                resolve(&item, worker_tx.clone());
                            }
                        }
                        AudioCommand::SetSmartShuffle(enabled) => {
                            smart_generation = smart_generation.wrapping_add(1);
                            if enabled {
                                state.shuffle = true;
                                state.smart_shuffle = true;
                                publish(&state, &emit);
                                trigger_smart_shuffle(
                                    &state,
                                    &smart_shuffle_resolver,
                                    smart_generation,
                                    &worker_tx,
                                );
                            } else {
                                state.smart_shuffle = false;
                                strip_recommended_tracks(&mut state);
                                publish(&state, &emit);
                            }
                        }
                        AudioCommand::SetRepeat(mode) => {
                            state.repeat_mode = mode;
                            publish(&state, &emit);
                        }
                        AudioCommand::SetNormalization(enabled) => {
                            config.normalize.store(enabled, Ordering::Relaxed);
                            if let Some(out) = &output {
                                out.set_normalization(enabled);
                            }
                        }
                        AudioCommand::SetOutputDevice(device_name) => {
                            let normalized = device_name
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"));
                            if config.output_device == normalized {
                                return;
                            }
                            config.output_device = normalized;
                            match output.as_ref() {
                                Some(Output::Mpv(_)) => {
                                    if let Some(out) = &output {
                                        out.set_mpv_device(config.output_device.as_deref());
                                    }
                                }
                                Some(Output::Rodio(_)) => {
                                    // Reopen local Rodio sink on the new output device seamlessly.
                                    let was_playing = state.status == PlaybackStatus::Playing;
                                    let resume_pos = output
                                        .as_ref()
                                        .and_then(position_ms)
                                        .unwrap_or(state.position_ms);
                                    if let Some(out) = &output {
                                        out.stop();
                                    }
                                    output = None;
                                    if let Some(idx) = state.queue_index
                                        && let Some(item) = state.queue.get(idx).cloned()
                                        && item.stream_url.is_none()
                                        && item.provider_ref.is_none()
                                        && let Ok(()) = load_paused(
                                            &item,
                                            resume_pos,
                                            &mut state,
                                            &mut output,
                                            &config,
                                        )
                                    {
                                        if was_playing && let Some(out) = &output {
                                            out.pause(false);
                                            state.status = PlaybackStatus::Playing;
                                        }
                                        publish(&state, &emit);
                                        emit_position(&state, &emit);
                                    }
                                }
                                None => {}
                            }
                        }
                        AudioCommand::Pause => {
                            if state.status == PlaybackStatus::Loading {
                                if let Some(out) = &output {
                                    out.pause(true);
                                }
                                state.status = PlaybackStatus::Paused;
                                publish(&state, &emit);
                            } else if state.status == PlaybackStatus::Playing
                                && let Some(out) = &output
                            {
                                if let Some(pos) = position_ms(out) {
                                    state.position_ms = pos;
                                }
                                out.pause(true);
                                state.status = PlaybackStatus::Paused;
                                publish(&state, &emit);
                                emit_position(&state, &emit);
                            }
                        }
                        AudioCommand::Resume => {
                            if state.status == PlaybackStatus::Paused {
                                if let Some(out) = &output {
                                    out.pause(false);
                                    state.status = PlaybackStatus::Playing;
                                    publish(&state, &emit);
                                } else if let Some(idx) = state.queue_index
                                    && let Some(item) = state.queue.get(idx).cloned()
                                    && let Some((provider, external_id)) = item.provider_ref
                                    && let Some(resolver) = stream_resolver.clone()
                                {
                                    // Recover transparently if a stream paused after disconnect/error.
                                    load_generation = load_generation.wrapping_add(1);
                                    let generation = load_generation;
                                    let tx = worker_tx.clone();
                                    let track_id = item.id;
                                    let resume_pos =
                                        (state.position_ms > 0).then_some(state.position_ms);
                                    eof_recovery_count = 0;
                                    state.status = PlaybackStatus::Loading;
                                    publish(&state, &emit);
                                    thread::spawn(move || {
                                        let result = resolver(&provider, &external_id);
                                        let _ = tx.send(AudioCommand::StreamResolved {
                                            generation,
                                            index: idx,
                                            track_id,
                                            resume_ms: resume_pos,
                                            result,
                                        });
                                    });
                                }
                            }
                        }
                        AudioCommand::Stop => {
                            load_generation = load_generation.wrapping_add(1);
                            if let Some(out) = &output {
                                out.stop();
                            }
                            output = None;
                            pending_seek = None;
                            reset_to_idle_pub(&mut state, &emit, &publish);
                            publish(&state, &emit);
                            emit_position(&state, &emit);
                        }
                        AudioCommand::Seek(target_ms) => {
                            let active = matches!(
                                state.status,
                                PlaybackStatus::Playing | PlaybackStatus::Paused
                            );
                            if let (true, Some(out)) = (active, &output) {
                                // Keep a small margin before EOF so a seek to the
                                // tail never triggers mpv's EndFile/EOF and
                                // advances to the next track ("track switching").
                                let ceiling = state.duration_ms.saturating_sub(500);
                                let target = if state.duration_ms > 0 {
                                    target_ms.min(ceiling)
                                } else {
                                    target_ms
                                };
                                let target = clamp_seek(target, state.duration_ms);
                                let before = position_ms(out);
                                eprintln!(
                                    "audio seek: target_ms={target} raw_ms={target_ms} dur_ms={} before_ms={before:?} status={:?}",
                                    state.duration_ms, state.status
                                );
                                match out.seek(target) {
                                    Ok(()) => {
                                        state.position_ms = target;
                                        pending_seek = Some((target, Instant::now()));
                                        last_position_emit = Some(Instant::now());
                                        publish(&state, &emit);
                                        emit_position(&state, &emit);
                                    }
                                    Err(error) => emit(AudioEvent::Error(error)),
                                }
                            }
                        }
                        AudioCommand::SetVolume(volume) => {
                            state.volume = volume;
                            if let Some(out) = &output {
                                out.set_volume(volume);
                            }
                            publish(&state, &emit);
                        }
                        AudioCommand::RestoreQueue {
                            items,
                            index,
                            position_ms,
                            volume,
                            shuffle,
                            repeat_mode,
                        } => {
                            restore_queue(
                                items,
                                index,
                                position_ms,
                                volume,
                                shuffle,
                                repeat_mode,
                                &mut state,
                                &mut output,
                                &config,
                                &emit,
                                &publish,
                            );
                        }
                        AudioCommand::AppendSimilar {
                            seed_track_id,
                            items,
                        } => {
                            let (changed, start_at) =
                                apply_similar_items(&mut state, seed_track_id, items);
                            if let Some(start) = start_at {
                                pending_seek = None;
                                pending_resume_seek = None;
                                eof_recovery_count = 0;
                                consecutive_stream_failures = 0;
                                start_from_any(
                                    Some(start),
                                    &mut state,
                                    &mut output,
                                    &config,
                                    &emit,
                                    &publish,
                                    &stream_resolver,
                                    &worker_tx,
                                    &mut load_generation,
                                );
                                record_recent(&mut recent_ids, state.track_id, state.queue.len());
                                last_position_emit = Some(Instant::now());
                            } else if changed {
                                publish(&state, &emit);
                            }
                        }
                        AudioCommand::InjectSmartTracks { generation, items } => {
                            if state.smart_shuffle
                                && generation == smart_generation
                                && interleave_smart_tracks(&mut state, items)
                            {
                                publish(&state, &emit);
                            }
                        }
                        AudioCommand::StreamResolved {
                            generation,
                            index,
                            track_id,
                            resume_ms,
                            result,
                        } => {
                            if generation != load_generation {
                                return;
                            }
                            let Some(item) = state.queue.get_mut(index) else {
                                return;
                            };
                            if item.id != track_id {
                                return;
                            }
                            match result {
                                Ok(resolved) => {
                                    consecutive_stream_failures = 0;
                                    let was_paused = state.status == PlaybackStatus::Paused;
                                    item.stream_url = Some(resolved.url);
                                    let item_clone = item.clone();
                                    match load_and_start(
                                        &item_clone,
                                        &mut state,
                                        &mut output,
                                        &config,
                                    ) {
                                        Ok(()) => {
                                            if state.bitrate.is_none() {
                                                state.bitrate = resolved.bitrate;
                                            }
                                            if state.sample_rate.is_none() {
                                                state.sample_rate = resolved.sample_rate;
                                            }
                                            if state.codec.is_none() {
                                                state.codec = resolved.codec;
                                            }
                                            if let Some(pos) = resume_ms {
                                                pending_resume_seek = Some(pos);
                                                state.position_ms = pos;
                                            }
                                            if was_paused && let Some(out) = &output {
                                                out.pause(true);
                                                state.status = PlaybackStatus::Paused;
                                            }
                                            publish(&state, &emit);
                                            emit_position(&state, &emit);
                                            last_position_emit = Some(Instant::now());
                                        }
                                        Err(error) => {
                                            output = None;
                                            emit(AudioEvent::Error(error));
                                            reset_to_idle_pub(&mut state, &emit, &publish);
                                        }
                                    }
                                }
                                Err(error) => {
                                    output = None;
                                    emit(AudioEvent::Error(error));
                                    if resume_ms.is_some() {
                                        // Mid-song recovery failed (e.g. offline): keep track paused here!
                                        state.status = PlaybackStatus::Paused;
                                        publish(&state, &emit);
                                        emit_position(&state, &emit);
                                        return;
                                    }
                                    consecutive_stream_failures += 1;
                                    // Avoid hammering the provider if multiple consecutive tracks fail
                                    // (e.g. offline or upstream temporary block).
                                    if consecutive_stream_failures < 3 && state.queue.len() > 1 {
                                        let next = (index + 1) % state.queue.len();
                                        start_from_any(
                                            Some(next),
                                            &mut state,
                                            &mut output,
                                            &config,
                                            &emit,
                                            &publish,
                                            &stream_resolver,
                                            &worker_tx,
                                            &mut load_generation,
                                        );
                                    } else {
                                        reset_to_idle_pub(&mut state, &emit, &publish);
                                    }
                                }
                            }
                        }
                    }
                }));
                if result.is_err() {
                    eprintln!("audio thread command handler panicked; resetting engine");
                    emit(AudioEvent::Error(AppError::new(
                        ErrorCode::AudioThreadUnavailable,
                        "Audio engine recovered from an internal error",
                    )));
                    if let Some(out) = &output {
                        out.stop();
                    }
                    output = None;
                    pending_seek = None;
                    reset_to_idle_pub(&mut state, &emit, &publish);
                    last_position_emit = None;
                }
                // finish_current needs tx for similar
                // (handled below for end-of-track)
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                persist_state(persist.as_ref(), &state, true);
                break;
            }
        }

        if immediate {
            persist_state(persist.as_ref(), &state, true);
        }

        // Natural end of track: repeat-one replays, otherwise advance or stop.
        let post_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if state.status == PlaybackStatus::Playing && output.as_ref().is_some_and(Output::ended)
            {
                let seed = next_rng_step(&mut rng_state);
                eof_recovery_count = 0;
                pending_resume_seek = None;
                finish_current(
                    &mut state,
                    &mut output,
                    &config,
                    &emit,
                    &publish,
                    &similar,
                    &stream_resolver,
                    &worker_tx,
                    &mut load_generation,
                    &mut consecutive_stream_failures,
                    &mut recent_ids,
                    &mut play_next_pending,
                    seed,
                );
                persist_state(persist.as_ref(), &state, true);
            }

            if let Some(event) = output.as_ref().and_then(Output::poll_event) {
                match event {
                    MpvEvent::FileLoaded => {
                        pending_seek = None;
                        if let Some(out) = &output {
                            state.duration_ms = out.duration_ms().unwrap_or(state.duration_ms);
                            if let Some(bps) = out.bitrate() {
                                state.bitrate = Some(bps);
                            }
                            if let Some(sr) = out.sample_rate() {
                                state.sample_rate = Some(sr);
                            }
                            if let Some(codec) = out.codec() {
                                state.codec = Some(codec);
                            }
                            if let Some(resume_pos) = pending_resume_seek.take() {
                                let clamped = clamp_seek(
                                    resume_pos.min(state.duration_ms.saturating_sub(1_000)),
                                    state.duration_ms,
                                );
                                if out.seek(clamped).is_ok() {
                                    state.position_ms = clamped;
                                    pending_seek = Some((clamped, Instant::now()));
                                }
                            }
                        }
                        if state.status == PlaybackStatus::Loading {
                            state.status = PlaybackStatus::Playing;
                        }
                        publish(&state, &emit);
                        emit_position(&state, &emit);
                        last_position_emit = Some(Instant::now());
                    }
                    MpvEvent::EndFile { reason, error }
                        if reason as u32
                            == libmpv_sys::mpv_end_file_reason_MPV_END_FILE_REASON_ERROR =>
                    {
                        emit(AudioEvent::Error(AppError::new(
                            ErrorCode::ProviderError,
                            format!(
                                "Stream playback failed or was rejected by the provider (mpv error {error}). Local playback still works."
                            ),
                        )));
                        output = None;
                        pending_seek = None;
                        pending_resume_seek = None;
                        crate::providers::innertube::session::invalidate_player_visitor();
                        if let Some(idx) = state.queue_index
                            && let Some(q) = state.queue.get_mut(idx)
                        {
                            q.stream_url = None;
                        }
                        consecutive_stream_failures += 1;
                        if consecutive_stream_failures < 2
                            && state.queue.len() > 1
                            && let Some(idx) = state.queue_index
                        {
                            let next = (idx + 1) % state.queue.len();
                            start_from_any(
                                Some(next),
                                &mut state,
                                &mut output,
                                &config,
                                &emit,
                                &publish,
                                &stream_resolver,
                                &worker_tx,
                                &mut load_generation,
                            );
                        } else {
                            // Preserve the user's queue instead of wiping it to "Nothing playing".
                            state.status = PlaybackStatus::Paused;
                            state.position_ms = 0;
                            publish(&state, &emit);
                            emit_position(&state, &emit);
                        }
                    }
                    MpvEvent::EndFile { reason, .. }
                        if reason as u32
                            == libmpv_sys::mpv_end_file_reason_MPV_END_FILE_REASON_EOF =>
                    {
                        let live_pos = output
                            .as_ref()
                            .and_then(position_ms)
                            .unwrap_or(state.position_ms);
                        state.position_ms = live_pos;
                        eprintln!(
                            "audio mpv EOF: pos_ms={} dur_ms={} since_seek_ms={:?} recoveries={eof_recovery_count}",
                            state.position_ms,
                            state.duration_ms,
                            pending_seek.map(|(_, t)| t.elapsed().as_millis())
                        );
                        pending_seek = None;

                        // Premature mid-song EOF guard: if a streaming track ended with > 8s left
                        // (e.g. YouTube dropped a chunk or the signed URL expired mid-song),
                        // NEVER skip to the next track — transparently re-resolve & resume!
                        let is_premature_stream_eof = state.duration_ms >= 15_000
                            && state.position_ms.saturating_add(8_000) < state.duration_ms
                            && state
                                .queue_index
                                .and_then(|idx| state.queue.get(idx))
                                .is_some_and(|item| item.provider_ref.is_some());

                        if is_premature_stream_eof
                            && let Some(idx) = state.queue_index
                            && let Some(item) = state.queue.get_mut(idx)
                            && let Some((provider, external_id)) = item.provider_ref.clone()
                        {
                            output = None;
                            item.stream_url = None;
                            if eof_recovery_count < 2
                                && let Some(resolver) = stream_resolver.clone()
                            {
                                eof_recovery_count += 1;
                                crate::providers::innertube::session::invalidate_player_visitor();
                                load_generation = load_generation.wrapping_add(1);
                                let generation = load_generation;
                                let tx = worker_tx.clone();
                                let track_id = item.id;
                                let resume_pos = state.position_ms;
                                state.status = PlaybackStatus::Loading;
                                publish(&state, &emit);
                                thread::spawn(move || {
                                    let result = resolver(&provider, &external_id);
                                    let _ = tx.send(AudioCommand::StreamResolved {
                                        generation,
                                        index: idx,
                                        track_id,
                                        resume_ms: Some(resume_pos),
                                        result,
                                    });
                                });
                            } else {
                                // Exhausted retries (e.g. offline): pause in place instead of skipping!
                                state.status = PlaybackStatus::Paused;
                                emit(AudioEvent::Error(AppError::new(
                                    ErrorCode::ProviderError,
                                    "Stream interrupted mid-track. Press Play to resume when back online.",
                                )));
                                publish(&state, &emit);
                                emit_position(&state, &emit);
                            }
                            return;
                        }

                        eof_recovery_count = 0;
                        pending_resume_seek = None;
                        let seed = next_rng_step(&mut rng_state);
                        finish_current(
                            &mut state,
                            &mut output,
                            &config,
                            &emit,
                            &publish,
                            &similar,
                            &stream_resolver,
                            &worker_tx,
                            &mut load_generation,
                            &mut consecutive_stream_failures,
                            &mut recent_ids,
                            &mut play_next_pending,
                            seed,
                        );
                        persist_state(persist.as_ref(), &state, true);
                    }
                    MpvEvent::EndFile { .. } => {}
                }
            }

            // Throttled position updates while playing.
            if state.status == PlaybackStatus::Playing {
                let due = last_position_emit.is_none_or(|at| at.elapsed() >= POSITION_INTERVAL);
                if due && let Some(out) = &output {
                    if let Some((target_ms, started_at)) = pending_seek {
                        // Hold the seek target until mpv actually converges (remote
                        // streams can report the stale pre-seek time-pos for >1 s),
                        // falling back after 4 s so the clock can never stall.
                        if let Some(actual_ms) = position_ms(out)
                            && actual_ms.abs_diff(target_ms) <= 1_500
                        {
                            pending_seek = None;
                            state.position_ms = actual_ms;
                        } else if started_at.elapsed() >= Duration::from_secs(4) {
                            pending_seek = None;
                            if let Some(actual_ms) = position_ms(out) {
                                state.position_ms = actual_ms;
                            }
                        } else {
                            state.position_ms = target_ms;
                        }
                    } else if let Some(pos) = position_ms(out) {
                        state.position_ms = pos;
                    }
                    if state.duration_ms == 0 {
                        state.duration_ms = out.duration_ms().unwrap_or(0);
                    }
                    // mpv often populates `audio-bitrate` and `audio-params/samplerate`
                    // shortly after FILE_LOADED once audio frames begin decoding.
                    let mut spec_updated = false;
                    if state.bitrate.is_none()
                        && let Some(bps) = out.bitrate()
                    {
                        state.bitrate = Some(bps);
                        spec_updated = true;
                    }
                    if state.sample_rate.is_none()
                        && let Some(sr) = out.sample_rate()
                    {
                        state.sample_rate = Some(sr);
                        spec_updated = true;
                    }
                    if state.codec.is_none()
                        && let Some(codec) = out.codec()
                    {
                        state.codec = Some(codec);
                        spec_updated = true;
                    }
                    if spec_updated {
                        publish(&state, &emit);
                    } else {
                        *lock(&snapshot) = state.clone();
                    }
                    emit_position(&state, &emit);
                    last_position_emit = Some(Instant::now());
                    persist_state(persist.as_ref(), &state, false);
                }
            }
        }));
        if post_result.is_err() {
            eprintln!("audio thread post-command panicked; resetting engine");
            emit(AudioEvent::Error(AppError::new(
                ErrorCode::AudioThreadUnavailable,
                "Audio engine recovered from an internal error",
            )));
            if let Some(out) = &output {
                out.stop();
            }
            output = None;
            pending_seek = None;
            reset_to_idle_pub(&mut state, &emit, &publish);
            last_position_emit = None;
        }
    }
}

/// Startup restore: loads the saved track, seeks to the saved position, and stays Paused.
/// Never auto-plays. A track that fails to load resets to idle (the engine keeps running).
#[allow(clippy::too_many_arguments)]
fn restore_queue(
    items: Vec<QueueItem>,
    index: usize,
    position_ms: u64,
    volume: f32,
    shuffle: bool,
    repeat_mode: RepeatMode,
    state: &mut PlaybackState,
    output: &mut Option<Output>,
    config: &AudioConfig,
    emit: &impl Fn(AudioEvent),
    publish: &impl Fn(&PlaybackState, &dyn Fn(AudioEvent)),
) {
    if let Some(out) = output.as_ref() {
        out.stop();
    }
    *output = None;
    let Some(item) = items.get(index).cloned() else {
        reset_to_idle_pub(state, emit, publish);
        return;
    };
    state.queue = items;
    state.queue_index = Some(index);
    state.volume = volume.clamp(0.0, 1.0);
    state.shuffle = shuffle;
    state.repeat_mode = repeat_mode;
    state.track_id = Some(item.id);
    state.position_ms = 0;
    state.duration_ms = 0;
    state.status = PlaybackStatus::Loading;
    publish(state, emit);

    match load_paused(&item, position_ms, state, output, config) {
        Ok(()) => {
            state.status = PlaybackStatus::Paused;
            publish(state, emit);
            emit(AudioEvent::Position(PlaybackPosition {
                track_id: state.track_id,
                position_ms: state.position_ms,
                duration_ms: state.duration_ms,
            }));
        }
        Err(error) => {
            *output = None;
            emit(AudioEvent::Error(error));
            reset_to_idle_pub(state, emit, publish);
        }
    }
}

/// Decodes `item`, seeks to `position_ms` (clamped to duration), and keeps it paused.
fn load_paused(
    item: &QueueItem,
    position_ms: u64,
    state: &mut PlaybackState,
    output: &mut Option<Output>,
    config: &AudioConfig,
) -> Result<(), AppError> {
    let duration_ms = item.duration_ms.unwrap_or(0);
    let target = clamp_seek(position_ms, duration_ms);
    if let Some(url) = &item.stream_url {
        *output = Some(Output::open_mpv(
            url,
            state.volume,
            config.normalize.load(Ordering::Relaxed),
            config.output_device.as_deref(),
        )?);
        if let Some(out) = output.as_ref() {
            out.pause(true);
        }
        state.duration_ms = duration_ms;
        state.position_ms = 0;
        // mpv reports the real bitrate/sample_rate/codec on FILE_LOADED; clear stale ones now.
        state.bitrate = None;
        state.sample_rate = None;
        state.codec = None;
        return Ok(());
    }
    let file = std::fs::File::open(Path::new(&item.path))
        .map_err(|e| AppError::new(ErrorCode::InvalidPath, format!("Cannot open file: {e}")))?;
    let decoder = Decoder::try_from(file)
        .map_err(|e| AppError::new(ErrorCode::DecodeFailed, format!("Cannot decode audio: {e}")))?;
    if !matches!(output, Some(Output::Rodio(_))) {
        *output = Some(Output::open(state.volume, config.output_device.as_deref())?);
    }
    let Some(Output::Rodio(output)) = output else {
        return Err(AppError::new(
            ErrorCode::AudioDevice,
            "Local output is unavailable",
        ));
    };
    let player = &output.player;
    player.stop();
    let duration_ms = decoder
        .total_duration()
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    state.duration_ms = duration_ms;
    state.bitrate = local_bitrate(&item.path);
    state.sample_rate = local_sample_rate(&item.path);
    state.codec = local_codec(&item.path);
    let rg_db = local_replaygain_db(&item.path);
    player.append(NormalizedSource::new(
        decoder,
        Arc::clone(&config.normalize),
        rg_db,
    ));
    player.set_volume(state.volume);
    player
        .try_seek(Duration::from_millis(clamp_seek(target, duration_ms)))
        .map_err(|e| {
            AppError::new(
                ErrorCode::InvalidSeek,
                format!("Cannot seek saved position: {e}"),
            )
        })?;
    player.pause();
    state.position_ms = target;
    Ok(())
}

fn position_ms(out: &Output) -> Option<u64> {
    out.position_ms()
}

/// Best-effort codec label from the file extension (e.g. "MP3", "FLAC").
fn local_codec(path: &str) -> Option<String> {
    let ext = Path::new(path).extension()?.to_str()?;
    Some(ext.to_ascii_uppercase())
}

/// Reads the container bitrate (bits per second) from a local file's metadata.
/// `lofty` reports bitrate in kbps, so multiply by 1000 to match mpv's bps unit.
fn local_bitrate(path: &str) -> Option<u64> {
    use lofty::file::AudioFile as _;
    lofty::read_from_path(path).ok().and_then(|file| {
        let props = file.properties();
        props
            .audio_bitrate()
            .or_else(|| props.overall_bitrate())
            .filter(|kbps| *kbps > 0)
            .map(|kbps| u64::from(kbps) * 1_000)
    })
}

/// Reads the sample rate (Hz) from a local file's metadata.
fn local_sample_rate(path: &str) -> Option<u32> {
    use lofty::file::AudioFile as _;
    lofty::read_from_path(path)
        .ok()
        .and_then(|file| file.properties().sample_rate())
        .filter(|sr| *sr > 0)
}

/// Parses a ReplayGain / R128 track gain tag in dB from a local audio file when present.
fn local_replaygain_db(path: &str) -> Option<f32> {
    use lofty::file::TaggedFileExt as _;
    use lofty::tag::ItemKey;

    let tagged = lofty::read_from_path(path).ok()?;
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
    for key in [ItemKey::ReplayGainTrackGain, ItemKey::ReplayGainAlbumGain] {
        if let Some(raw) = tag.get_string(key) {
            let num = raw
                .trim()
                .trim_end_matches("dB")
                .trim_end_matches("db")
                .trim_end_matches("DB")
                .trim();
            if let Ok(db) = num.parse::<f32>()
                && db.is_finite()
            {
                return Some(db);
            }
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn finish_current(
    state: &mut PlaybackState,
    output: &mut Option<Output>,
    config: &AudioConfig,
    emit: &impl Fn(AudioEvent),
    publish: &impl Fn(&PlaybackState, &dyn Fn(AudioEvent)),
    similar: &Option<SimilarResolver>,
    stream_resolver: &Option<StreamResolver>,
    worker_tx: &Sender<AudioCommand>,
    load_generation: &mut u64,
    consecutive_stream_failures: &mut usize,
    recent_ids: &mut VecDeque<i64>,
    play_next_pending: &mut usize,
    rng_seed: u64,
) {
    let next = match state.repeat_mode {
        RepeatMode::One => state.queue_index,
        _ => {
            if *play_next_pending > 0
                && let Some(cur) = state.queue_index
                && cur + 1 < state.queue.len()
            {
                *play_next_pending -= 1;
                Some(cur + 1)
            } else {
                *play_next_pending = 0;
                next_auto_index(state, recent_ids, rng_seed)
            }
        }
    };
    // Guard against stale queue_index (e.g. queue shrunk while RepeatMode::One was
    // pending): never index directly.
    if let Some(i) = next
        && i >= state.queue.len()
    {
        *output = None;
        reset_to_idle_pub(state, emit, publish);
        return;
    }
    // Queue exhausted: ask the provider for similar tracks in the background.
    // Doing this synchronously on the audio thread blocked playback controls
    // and could kill the engine on provider failure.
    if next.is_none() {
        if let Some(resolve) = similar.as_ref()
            && let Some(item) = state.queue.get(state.queue_index.unwrap_or(0)).cloned()
        {
            resolve(&item, worker_tx.clone());
        }
        *output = None;
        reset_to_idle_pub(state, emit, publish);
        return;
    }
    let Some(index) = next else {
        *output = None;
        reset_to_idle_pub(state, emit, publish);
        return;
    };
    *consecutive_stream_failures = 0;
    start_from_any(
        Some(index),
        state,
        output,
        config,
        emit,
        publish,
        stream_resolver,
        worker_tx,
        load_generation,
    );
    record_recent(recent_ids, state.track_id, state.queue.len());
    maybe_refill_similar(state, similar, worker_tx);
}

/// Automatically tops up the queue with another batch of similar tracks whenever
/// playback enters the last 2 songs (infinite smart radio without bloating initial queue).
fn maybe_refill_similar(
    state: &PlaybackState,
    similar: &Option<SimilarResolver>,
    worker_tx: &Sender<AudioCommand>,
) {
    if state.repeat_mode != RepeatMode::Off || state.queue.is_empty() {
        return;
    }
    let Some(idx) = state.queue_index else {
        return;
    };
    if idx + 2 >= state.queue.len()
        && let Some(resolve) = similar.as_ref()
        && let Some(item) = state.queue.get(idx).cloned()
    {
        resolve(&item, worker_tx.clone());
    }
}

/// Starts playback at `index`, skipping forward past tracks that fail to load/decode.
/// For streaming queue items whose `stream_url` is not yet resolved, resolves the URL
/// lazily on a background thread so playlists with 100+ streaming tracks start in
/// < 0.5 s without bursting the upstream provider.
#[allow(clippy::too_many_arguments)]
fn start_from_any(
    first: Option<usize>,
    state: &mut PlaybackState,
    output: &mut Option<Output>,
    config: &AudioConfig,
    emit: &impl Fn(AudioEvent),
    publish: &impl Fn(&PlaybackState, &dyn Fn(AudioEvent)),
    stream_resolver: &Option<StreamResolver>,
    worker_tx: &Sender<AudioCommand>,
    load_generation: &mut u64,
) {
    *load_generation = load_generation.wrapping_add(1);
    let generation = *load_generation;

    let Some(start) = first else {
        if let Some(out) = output.as_ref() {
            out.stop();
        }
        *output = None;
        reset_to_idle_pub(state, emit, publish);
        return;
    };

    let len = state.queue.len();
    let mut index = start;
    for _ in 0..len.max(1) {
        let item = state.queue[index].clone();
        state.status = PlaybackStatus::Loading;
        state.track_id = Some(item.id);
        state.position_ms = 0;
        state.duration_ms = item.duration_ms.unwrap_or(0);
        state.queue_index = Some(index);
        state.bitrate = None;
        state.sample_rate = None;
        state.codec = None;
        publish(state, emit);

        // Lazy stream resolution: only resolve the single active track on demand.
        if item.stream_url.is_none()
            && let Some((provider, external_id)) = item.provider_ref.clone()
        {
            if let Some(out) = output.as_ref() {
                out.stop();
            }
            *output = None;
            if let Some(resolver) = stream_resolver.clone() {
                let tx = worker_tx.clone();
                let track_id = item.id;
                thread::spawn(move || {
                    let result = resolver(&provider, &external_id);
                    let _ = tx.send(AudioCommand::StreamResolved {
                        generation,
                        index,
                        track_id,
                        resume_ms: None,
                        result,
                    });
                });
                return;
            }
            emit(AudioEvent::Error(AppError::new(
                ErrorCode::ProviderError,
                "Streaming resolver is unavailable",
            )));
            index = (index + 1) % len.max(1);
            continue;
        }

        match load_and_start(&item, state, output, config) {
            Ok(()) => {
                if state.status != PlaybackStatus::Loading {
                    publish(state, emit);
                    emit(AudioEvent::Position(PlaybackPosition {
                        track_id: state.track_id,
                        position_ms: 0,
                        duration_ms: state.duration_ms,
                    }));
                }
                return;
            }
            Err(error) => {
                *output = None;
                emit(AudioEvent::Error(error));
                index = (index + 1) % len.max(1);
            }
        }
    }

    // The whole queue failed to load; drop output and go idle.
    reset_to_idle_pub(state, emit, publish);
}

fn reset_to_idle_pub(
    state: &mut PlaybackState,
    emit: &impl Fn(AudioEvent),
    publish: &impl Fn(&PlaybackState, &dyn Fn(AudioEvent)),
) {
    *state = PlaybackState {
        status: PlaybackStatus::Idle,
        volume: state.volume,
        shuffle: state.shuffle,
        repeat_mode: state.repeat_mode,
        ..PlaybackState::default()
    };
    publish(state, emit);
    emit(AudioEvent::Position(PlaybackPosition {
        track_id: state.track_id,
        position_ms: 0,
        duration_ms: 0,
    }));
}

/// Opens and decodes `item.path`, reusing the existing output when present.
fn load_and_start(
    item: &QueueItem,
    state: &mut PlaybackState,
    output: &mut Option<Output>,
    config: &AudioConfig,
) -> Result<(), AppError> {
    if let Some(url) = &item.stream_url {
        *output = Some(Output::open_mpv(
            url,
            state.volume,
            config.normalize.load(Ordering::Relaxed),
            config.output_device.as_deref(),
        )?);
        state.duration_ms = item.duration_ms.unwrap_or(0);
        state.position_ms = 0;
        state.status = PlaybackStatus::Loading;
        // mpv reports the real bitrate/sample_rate/codec on FILE_LOADED.
        state.bitrate = None;
        state.sample_rate = None;
        state.codec = None;
        return Ok(());
    }
    let file = std::fs::File::open(Path::new(&item.path))
        .map_err(|e| AppError::new(ErrorCode::InvalidPath, format!("Cannot open file: {e}")))?;
    let decoder = Decoder::try_from(file)
        .map_err(|e| AppError::new(ErrorCode::DecodeFailed, format!("Cannot decode audio: {e}")))?;

    if !matches!(output, Some(Output::Rodio(_))) {
        *output = Some(Output::open(state.volume, config.output_device.as_deref())?);
    }
    let Some(Output::Rodio(output)) = output else {
        return Err(AppError::new(
            ErrorCode::AudioDevice,
            "Local output is unavailable",
        ));
    };
    let player = &output.player;
    player.stop();
    state.duration_ms = decoder
        .total_duration()
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    state.bitrate = local_bitrate(&item.path);
    state.sample_rate = local_sample_rate(&item.path);
    state.codec = local_codec(&item.path);
    let rg_db = local_replaygain_db(&item.path);
    player.append(NormalizedSource::new(
        decoder,
        Arc::clone(&config.normalize),
        rg_db,
    ));
    player.set_volume(state.volume);
    player.play();
    // `try_seek(0)` resets the player position after the previous track or a stop.
    let _ = player.try_seek(Duration::ZERO);
    state.status = PlaybackStatus::Playing;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn previous_track(
    state: &mut PlaybackState,
    output: &mut Option<Output>,
    config: &AudioConfig,
    emit: &impl Fn(AudioEvent),
    publish: &impl Fn(&PlaybackState, &dyn Fn(AudioEvent)),
    recent_ids: &VecDeque<i64>,
    rng_seed: u64,
    stream_resolver: &Option<StreamResolver>,
    worker_tx: &Sender<AudioCommand>,
    load_generation: &mut u64,
) {
    // Past the intro: restart the current track instead of jumping back.
    if matches!(
        state.status,
        PlaybackStatus::Playing | PlaybackStatus::Paused
    ) && state.position_ms > PREVIOUS_RESTART_MS
        && let Some(out) = output.as_ref()
        && out.seek(0).is_ok()
    {
        state.position_ms = 0;
        publish(state, emit);
        emit(AudioEvent::Position(PlaybackPosition {
            track_id: state.track_id,
            position_ms: 0,
            duration_ms: state.duration_ms,
        }));
        return;
    }

    if state.queue.is_empty() {
        return;
    }
    let index = match state.queue_index {
        Some(current) if state.queue.len() > 1 => {
            if state.shuffle {
                pick_similar_shuffle_index(state, recent_ids, rng_seed)
                    .unwrap_or((current + state.queue.len() - 1) % state.queue.len())
            } else {
                (current + state.queue.len() - 1) % state.queue.len()
            }
        }
        Some(_) => 0,
        None => 0,
    };
    start_from_any(
        Some(index),
        state,
        output,
        config,
        emit,
        publish,
        stream_resolver,
        worker_tx,
        load_generation,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue(n: usize) -> Vec<QueueItem> {
        (0..n)
            .map(|i| QueueItem {
                id: i as i64,
                title: format!("Track {i}"),
                artist: None,
                duration_ms: Some(1_000),
                path: format!(r"C:\Music\{i}.mp3"),
                stream_url: None,
                provider_ref: None,
                album: None,
                thumbnail_url: None,
                recommended: false,
            })
            .collect()
    }

    fn state(n: usize, index: Option<usize>, repeat: RepeatMode, shuffle: bool) -> PlaybackState {
        PlaybackState {
            queue: queue(n),
            queue_index: index,
            repeat_mode: repeat,
            shuffle,
            ..PlaybackState::default()
        }
    }

    #[test]
    fn volume_is_clamped_and_rejects_non_finite() {
        assert_eq!(validate_volume(0.5).unwrap(), 0.5);
        assert_eq!(validate_volume(-1.0).unwrap(), 0.0);
        assert_eq!(validate_volume(3.0).unwrap(), 1.0);
        assert_eq!(
            validate_volume(f32::NAN).unwrap_err().code,
            ErrorCode::InvalidVolume
        );
        assert_eq!(
            validate_volume(f32::INFINITY).unwrap_err().code,
            ErrorCode::InvalidVolume
        );
    }

    #[test]
    fn seek_is_clamped_to_duration() {
        assert_eq!(clamp_seek(5_000, 3_000), 3_000);
        assert_eq!(clamp_seek(1_000, 3_000), 1_000);
        assert_eq!(clamp_seek(1_000, 0), 1_000);
    }

    #[test]
    fn manual_next_wraps_and_auto_next_stops_at_end() {
        let empty = VecDeque::new();
        let s = state(3, Some(2), RepeatMode::Off, false);
        assert_eq!(next_manual_index(&s, &empty, 7), Some(0));
        assert_eq!(next_auto_index(&s, &empty, 7), None);

        let s = state(3, Some(1), RepeatMode::All, false);
        assert_eq!(next_auto_index(&s, &empty, 7), Some(2));

        let s = state(3, None, RepeatMode::Off, false);
        assert_eq!(next_manual_index(&s, &empty, 7), Some(0));
        // Auto-advance from an unset index behaves like "after track 0".
        assert_eq!(next_auto_index(&s, &empty, 7), Some(1));

        assert_eq!(
            next_manual_index(&state(0, None, RepeatMode::Off, false), &empty, 7),
            None
        );
    }

    #[test]
    fn repeat_one_auto_replays_current() {
        let empty = VecDeque::new();
        let s = state(3, Some(2), RepeatMode::One, false);
        assert_eq!(next_auto_index(&s, &empty, 7), Some(2));
    }

    #[test]
    fn shuffle_picks_a_different_track_when_possible() {
        let empty = VecDeque::new();
        let s = state(4, Some(1), RepeatMode::All, true);
        let next = next_auto_index(&s, &empty, 13).unwrap();
        assert_ne!(next, 1);
        assert!((0..4).contains(&next));

        // Single-track queue cannot shuffle away from itself.
        let s = state(1, Some(0), RepeatMode::All, true);
        assert_eq!(next_auto_index(&s, &empty, 13), Some(0));
    }

    #[test]
    fn similar_shuffle_prefers_matching_artist_script_and_avoids_recent_repeats() {
        let mk = |id: i64, title: &str, artist: &str, dur: u64| QueueItem {
            id,
            title: title.into(),
            artist: Some(artist.into()),
            duration_ms: Some(dur),
            path: String::new(),
            stream_url: Some("https://example.com".into()),
            provider_ref: Some(("youtube-music".into(), format!("v{id}"))),
            album: None,
            thumbnail_url: None,
            recommended: false,
        };
        let s = PlaybackState {
            queue: vec![
                mk(1, "さよならモルテン", "Yorushika", 295_000),
                mk(2, "春泥棒", "Yorushika", 290_000),
                mk(3, "Random Metal Track", "Totally Different Band", 600_000),
            ],
            queue_index: Some(0),
            shuffle: true,
            repeat_mode: RepeatMode::All,
            ..PlaybackState::default()
        };
        let recent = VecDeque::from(vec![1]);
        let mut hits_similar = 0;
        for seed in 0..100u64 {
            if pick_similar_shuffle_index(&s, &recent, seed) == Some(1) {
                hits_similar += 1;
            }
        }
        assert!(
            hits_similar > 70,
            "expected similar Japanese/same-artist track to dominate weighted shuffle, got {hits_similar}/100"
        );

        // Once track 2 is in recent history, shuffle picks the unplayed track 3 instead of ping-ponging.
        let recent_both = VecDeque::from(vec![1, 2]);
        assert_eq!(pick_similar_shuffle_index(&s, &recent_both, 0), Some(2));
    }

    #[test]
    fn append_similar_adds_up_next_while_playing_and_ignores_stale_seed() {
        let mut s = state(1, Some(0), RepeatMode::Off, false);
        s.status = PlaybackStatus::Playing;
        s.track_id = Some(0);

        // Stale seed is ignored while another track is playing.
        let (changed, start) =
            apply_similar_items(&mut s, Some(999), vec![queue(2).pop().unwrap()]);
        assert!(!changed);
        assert_eq!(start, None);
        assert_eq!(s.queue.len(), 1);

        // Matching seed appends non-duplicates live without restarting playback.
        let mut extras = queue(3);
        let (changed, start) = apply_similar_items(&mut s, Some(0), std::mem::take(&mut extras));
        assert!(changed);
        assert_eq!(start, None);
        assert_eq!(s.queue.len(), 3);
        assert_eq!(s.queue_index, Some(0));
    }

    #[test]
    fn move_queue_entry_preserves_current_track_index() {
        let ids = |s: &PlaybackState| s.queue.iter().map(|i| i.id).collect::<Vec<_>>();

        // Moving the playing item itself updates queue_index to the destination.
        let mut s = state(4, Some(1), RepeatMode::Off, false);
        assert!(move_queue_entry(&mut s, 1, 3));
        assert_eq!(ids(&s), vec![0, 2, 3, 1]);
        assert_eq!(s.queue_index, Some(3));

        // Moving an item from before current to after current shifts current left.
        let mut s = state(4, Some(2), RepeatMode::Off, false);
        assert!(move_queue_entry(&mut s, 0, 3));
        assert_eq!(ids(&s), vec![1, 2, 3, 0]);
        assert_eq!(s.queue_index, Some(1));

        // Moving an item from after current to before current shifts current right.
        let mut s = state(4, Some(1), RepeatMode::Off, false);
        assert!(move_queue_entry(&mut s, 3, 0));
        assert_eq!(ids(&s), vec![3, 0, 1, 2]);
        assert_eq!(s.queue_index, Some(2));

        // Out-of-bounds and no-op moves return false and leave state untouched.
        assert!(!move_queue_entry(&mut s, 2, 2));
        assert!(!move_queue_entry(&mut s, 9, 0));
        assert_eq!(ids(&s), vec![3, 0, 1, 2]);
    }

    #[test]
    fn remove_queue_entry_updates_index_and_detects_current() {
        let ids = |s: &PlaybackState| s.queue.iter().map(|i| i.id).collect::<Vec<_>>();

        // Removing before current shifts current left without interrupting playback.
        let mut s = state(4, Some(2), RepeatMode::Off, false);
        assert_eq!(remove_queue_entry(&mut s, 0), (true, false));
        assert_eq!(ids(&s), vec![1, 2, 3]);
        assert_eq!(s.queue_index, Some(1));

        // Removing after current keeps current index unchanged.
        assert_eq!(remove_queue_entry(&mut s, 2), (true, false));
        assert_eq!(ids(&s), vec![1, 2]);
        assert_eq!(s.queue_index, Some(1));

        // Removing the last playing item clamps index to the new last entry.
        assert_eq!(remove_queue_entry(&mut s, 1), (true, true));
        assert_eq!(ids(&s), vec![1]);
        assert_eq!(s.queue_index, Some(0));

        // Removing the sole remaining item leaves queue empty and index None.
        assert_eq!(remove_queue_entry(&mut s, 0), (true, true));
        assert!(s.queue.is_empty());
        assert_eq!(s.queue_index, None);

        // Out-of-bounds removal is a no-op.
        assert_eq!(remove_queue_entry(&mut s, 0), (false, false));
    }

    #[test]
    fn insert_queue_entry_preserves_current_and_handles_empty_queue() {
        let ids = |s: &PlaybackState| s.queue.iter().map(|i| i.id).collect::<Vec<_>>();
        let make_item = |id: i64| QueueItem {
            id,
            title: format!("Track {id}"),
            artist: None,
            duration_ms: Some(1_000),
            path: format!(r"C:\Music\{id}.mp3"),
            stream_url: None,
            provider_ref: None,
            album: None,
            thumbnail_url: None,
            recommended: false,
        };

        // Empty queue reports was_empty = true and inserts at 0.
        let mut empty = state(0, None, RepeatMode::Off, false);
        assert!(insert_queue_entry(&mut empty, make_item(99), None));
        assert_eq!(ids(&empty), vec![99]);

        // Inserting after current leaves queue_index unchanged.
        let mut s = state(3, Some(1), RepeatMode::Off, false);
        assert!(!insert_queue_entry(&mut s, make_item(42), Some(2)));
        assert_eq!(ids(&s), vec![0, 1, 42, 2]);
        assert_eq!(s.queue_index, Some(1));

        // Inserting at or before current shifts queue_index right.
        assert!(!insert_queue_entry(&mut s, make_item(77), Some(1)));
        assert_eq!(ids(&s), vec![0, 77, 1, 42, 2]);
        assert_eq!(s.queue_index, Some(2));

        // Appending with None places at end without disturbing queue_index.
        assert!(!insert_queue_entry(&mut s, make_item(88), None));
        assert_eq!(ids(&s), vec![0, 77, 1, 42, 2, 88]);
        assert_eq!(s.queue_index, Some(2));
    }

    #[test]
    fn smart_shuffle_interleaves_and_strips_recommended_cleanly() {
        let mut s = state(5, Some(1), RepeatMode::Off, true);
        s.smart_shuffle = true;
        let rec = |id: i64| QueueItem {
            id,
            title: format!("Smart {id}"),
            artist: Some("Rec Artist".into()),
            duration_ms: Some(180_000),
            path: String::new(),
            stream_url: None,
            provider_ref: None,
            album: None,
            thumbnail_url: None,
            recommended: true,
        };
        // Duplicate id 2 should be ignored; fresh 101 & 102 woven at anchor+2 (3) and anchor+5 (6).
        assert!(interleave_smart_tracks(
            &mut s,
            vec![rec(2), rec(101), rec(102)]
        ));
        let ids: Vec<i64> = s.queue.iter().map(|q| q.id).collect();
        assert_eq!(ids, vec![0, 1, 2, 101, 3, 4, 102]);
        assert!(s.queue[3].recommended);
        assert!(s.queue[6].recommended);
        assert_eq!(s.queue_index, Some(1));

        // Stripping removes unplayed recommended tracks while preserving active index.
        assert!(strip_recommended_tracks(&mut s));
        let after_ids: Vec<i64> = s.queue.iter().map(|q| q.id).collect();
        assert_eq!(after_ids, vec![0, 1, 2, 3, 4]);
        assert_eq!(s.queue_index, Some(1));
    }

    /// Validates the Symphonia decoder path without touching an output device:
    /// builds a 0.25 s 440 Hz mono WAV in memory, decodes it, checks duration and seek.
    #[test]
    fn decodes_and_seeks_wav_without_output_device() {
        let wav = sine_wav(44_100, 250);
        let decoder = Decoder::try_from(std::io::Cursor::new(wav)).expect("decode wav");
        let duration = decoder.total_duration().expect("wav has known duration");
        assert!(
            (duration.as_millis() as i64 - 250).abs() <= 2,
            "duration was {duration:?}"
        );

        let mut decoder = decoder;
        decoder
            .try_seek(Duration::from_millis(100))
            .expect("seek wav");
        assert!(decoder.next().is_some(), "audio remains after seek");
    }

    /// Exercises the real engine thread and the default Windows output device.
    /// Ignored by default because it needs audio hardware; run with `cargo test -- --ignored`.
    #[test]
    #[ignore = "requires a working audio output device"]
    fn engine_plays_pauses_seeks_and_finishes_on_default_device() {
        let (events_tx, events_rx) = mpsc::channel();
        let engine = AudioEngine::spawn(
            move |event| {
                let _ = events_tx.send(event);
            },
            None,
            None,
            None,
            None,
        )
        .unwrap();

        let path = std::env::temp_dir().join("spot-engine-probe.wav");
        std::fs::write(&path, sine_wav(44_100, 800)).unwrap();
        engine
            .send(AudioCommand::PlayTrack(QueueItem {
                id: 1,
                title: "Probe".into(),
                artist: None,
                duration_ms: None,
                path: path.to_string_lossy().into_owned(),
                stream_url: None,
                provider_ref: None,
                album: None,
                thumbnail_url: None,
                recommended: false,
            }))
            .unwrap();

        let mut errors = Vec::new();
        let mut statuses = Vec::new();
        let mut positions = Vec::new();
        let mut wait_for =
            |predicate: &dyn Fn(&AudioEvent) -> bool, errors: &mut Vec<AppError>| -> bool {
                let deadline = Instant::now() + Duration::from_secs(4);
                while Instant::now() < deadline {
                    match events_rx.recv_timeout(Duration::from_millis(200)) {
                        Ok(AudioEvent::Error(e)) => errors.push(e),
                        Ok(event) if predicate(&event) => return true,
                        Ok(AudioEvent::Position(p)) => positions.push(p.position_ms),
                        Ok(_) => {}
                        Err(_) => {}
                    }
                }
                false
            };

        let playing = wait_for(
            &|e| matches!(e, AudioEvent::State(s) if s.status == PlaybackStatus::Playing),
            &mut errors,
        );
        assert!(playing, "engine never reached Playing; errors: {errors:?}");

        engine.send(AudioCommand::Pause).unwrap();
        assert!(wait_for(
            &|e| matches!(e, AudioEvent::State(s) if s.status == PlaybackStatus::Paused),
            &mut errors
        ));

        engine.send(AudioCommand::Seek(400)).unwrap();
        assert!(wait_for(
            &|e| matches!(e, AudioEvent::State(s) if s.status == PlaybackStatus::Paused && s.position_ms == 400),
            &mut errors
        ));

        engine.send(AudioCommand::SetVolume(0.5)).unwrap();
        assert!(wait_for(
            &|e| matches!(e, AudioEvent::State(s) if s.volume == 0.5),
            &mut errors
        ));

        engine.send(AudioCommand::Resume).unwrap();
        let finished = wait_for(
            &|e| matches!(e, AudioEvent::State(s) if s.status == PlaybackStatus::Idle),
            &mut errors,
        );
        let _ = std::fs::remove_file(&path);

        assert!(errors.is_empty(), "engine errors: {errors:?}");
        assert!(
            finished,
            "engine never returned to Idle after the track ended"
        );
        assert!(
            positions.iter().any(|&p| p >= 400),
            "no position event after seek: {positions:?}"
        );
        statuses.push(engine.state().status);
        assert_eq!(statuses, vec![PlaybackStatus::Idle]);
    }

    fn sine_wav(sample_rate: u32, duration_ms: u32) -> Vec<u8> {
        let samples = sample_rate * duration_ms / 1000;
        let data_len = samples * 2;
        let mut out = Vec::with_capacity(44 + data_len as usize);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data_len).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes()); // PCM
        out.extend_from_slice(&1u16.to_le_bytes()); // mono
        out.extend_from_slice(&sample_rate.to_le_bytes());
        out.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_len.to_le_bytes());
        for i in 0..samples {
            let t = i as f32 / sample_rate as f32;
            let sample = (t * 440.0 * std::f32::consts::TAU).sin() * 0.2;
            out.extend_from_slice(&((sample * i16::MAX as f32) as i16).to_le_bytes());
        }
        out
    }
}
