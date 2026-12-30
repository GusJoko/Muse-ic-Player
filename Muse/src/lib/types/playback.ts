// Keep in sync with src-tauri/src/state.rs.

export type PlaybackStatus = "idle" | "loading" | "playing" | "paused" | "error";
export type RepeatMode = "off" | "all" | "one";

/** One queue entry as sent by the backend (paths never leave Rust). */
export interface QueueItem {
  id: number;
  title: string;
  artist: string | null;
  durationMs: number | null;
  /** Optional: the backend omits these when a stream carries no artwork. */
  album?: string | null;
  thumbnailUrl?: string | null;
  /** True when injected into the queue by Smart Shuffle based on playlist taste. */
  recommended?: boolean;
}

export interface PlaybackState {
  status: PlaybackStatus;
  /** Database id of the current queue entry; `null` while idle. */
  trackId: number | null;
  positionMs: number;
  durationMs: number;
  volume: number;
  shuffle: boolean;
  smartShuffle: boolean;
  repeatMode: RepeatMode;
  queue: QueueItem[];
  queueIndex: number | null;
  /** Current audio bitrate in bits per second; omitted by the backend when unknown. */
  bitrate?: number | null;
  /** Audio sample rate in Hz (e.g. 48000); omitted by the backend when unknown. */
  sampleRate?: number | null;
  /** Audio codec label (e.g. "FLAC", "OPUS"); omitted by the backend when unknown. */
  codec?: string | null;
}

/** Payload of the throttled `playback-position` event. */
export interface PlaybackPositionEvent {
  trackId: number | null;
  positionMs: number;
  durationMs: number;
}

/** Payload of the throttled `playback-level` event (scalar loudness, never PCM). */
export interface PlaybackLevelEvent {
  rms: number;
  peak: number;
}
