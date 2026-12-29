// Wire types for lyrics. Keep in sync with src-tauri/src/lyrics/model.rs.

export type LyricsStatus = "synced" | "plain" | "missing";
export type LyricsReason = "none" | "network" | "noSources" | "off";

export interface LyricsWord {
  t: number;
  d?: number;
  s: string;
}

export interface LyricsLine {
  t: number;
  s: string;
  words?: LyricsWord[];
  agent?: string;
}

export interface LyricsDoc {
  trackId: number;
  status: LyricsStatus;
  provider: string | null;
  providerName: string | null;
  lines: LyricsLine[];
  reason: LyricsReason;
}

/** One row of the Settings catalogue, from `get_lyrics_sources`. */
export interface LyricsSource {
  id: string;
  name: string;
  description: string;
  available: boolean;
  defaultEnabled: boolean;
  note: string | null;
}

/** Persisted per-source preference: enabled flag only; array order is the chain order. */
export interface LyricsSourceSetting {
  id: string;
  enabled: boolean;
}
