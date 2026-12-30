// Lyrics helpers that hold no state: active-line math and localStorage settings.

import type { LyricsLine, LyricsSource, LyricsSourceSetting, LyricsWord } from "$lib/types/lyrics";

export const INTERNET_KEY = "spot.lyrics.internet";
export const PILL_KEY = "spot.lyrics.pill";
export const SOURCES_KEY = "spot.lyrics.sources";
export const OFFSETS_KEY = "spot.lyrics.offsets";
const MAX_OFFSET_MS = 30_000;

/** Index of the last line whose timestamp has passed; -1 before the first line. */
export function activeLineIndex(lines: LyricsLine[], positionMs: number): number {
  let low = 0;
  let high = lines.length - 1;
  let found = -1;
  while (low <= high) {
    const mid = (low + high) >> 1;
    if (lines[mid].t <= positionMs) {
      found = mid;
      low = mid + 1;
    } else {
      high = mid - 1;
    }
  }
  return found;
}

export function readFlag(key: string, fallback: boolean): boolean {
  try {
    const raw = window.localStorage.getItem(key);
    return raw === null ? fallback : raw !== "0";
  } catch {
    return fallback;
  }
}

export function writeFlag(key: string, value: boolean): void {
  try {
    window.localStorage.setItem(key, value ? "1" : "0");
  } catch {
    // Storage is best-effort; the in-memory value still applies.
  }
}

/**
 * Stored order/enabled flags merged with the catalogue: unknown ids dropped,
 * missing ids appended in catalogue order with their defaults.
 */
export function readSources(catalog: LyricsSource[]): LyricsSourceSetting[] {
  const defaults = catalog.map((source) => ({
    id: source.id,
    enabled: source.available && source.defaultEnabled,
  }));
  let stored: unknown = null;
  try {
    const raw = window.localStorage.getItem(SOURCES_KEY);
    stored = raw === null ? null : JSON.parse(raw);
  } catch {
    stored = null;
  }
  if (!Array.isArray(stored)) return defaults;

  const known = new Map(catalog.map((source) => [source.id, source]));
  const merged: LyricsSourceSetting[] = [];
  for (const entry of stored) {
    if (typeof entry !== "object" || entry === null) continue;
    const { id, enabled } = entry as { id?: unknown; enabled?: unknown };
    if (typeof id !== "string") continue;
    const source = known.get(id);
    if (!source || merged.some((row) => row.id === id)) continue;
    merged.push({ id, enabled: source.available && enabled === true });
  }
  for (const source of defaults) {
    if (!merged.some((row) => row.id === source.id)) merged.push(source);
  }
  return merged;
}

export function writeSources(sources: LyricsSourceSetting[]): void {
  try {
    window.localStorage.setItem(SOURCES_KEY, JSON.stringify(sources));
  } catch {
    // Best-effort; the order still applies for this session.
  }
}

/** True when a line carries at least one timed word/syllable for karaoke wipe. */
export function hasWordTimings(line: LyricsLine | undefined): boolean {
  return Boolean(line?.words && line.words.length > 0);
}

/**
 * Fill progress (`0..=1`) for one word at `positionMs`.
 * Uses explicit duration `word.d` when present, else falls back to the gap to
 * the next word, the next line start, or 400 ms so sweeps always stay smooth.
 */
export function wordProgress(
  word: LyricsWord,
  nextWordStart: number | null,
  lineEndMs: number | null,
  positionMs: number,
): number {
  if (positionMs <= word.t) return 0;
  const duration =
    word.d && word.d > 0
      ? word.d
      : nextWordStart !== null && nextWordStart > word.t
        ? nextWordStart - word.t
        : lineEndMs !== null && lineEndMs > word.t
          ? lineEndMs - word.t
          : 400;
  return Math.min(1, Math.max(0, (positionMs - word.t) / duration));
}

/**
 * Returns the primary vocal agent when a song has 2+ distinct agents (duet),
 * or `null` for single-vocalist songs so they stay cleanly left-aligned.
 */
export function primaryAgent(lines: LyricsLine[]): string | null {
  let first: string | null = null;
  for (const line of lines) {
    if (!line.agent) continue;
    if (first === null) first = line.agent;
    else if (line.agent !== first) return first;
  }
  return null;
}

/** True when playback sits inside an intro (>= 2.5 s) or long interlude (>= 5 s). */
export function isInstrumentalGap(
  lines: LyricsLine[],
  currentIndex: number,
  effectivePosMs: number,
): boolean {
  if (lines.length === 0) return false;
  if (currentIndex < 0) {
    return lines[0].t >= 2_500 && effectivePosMs < lines[0].t;
  }
  if (currentIndex + 1 >= lines.length) return false;
  const line = lines[currentIndex];
  const next = lines[currentIndex + 1];
  const words = line.words;
  const lastWord = words && words.length > 0 ? words[words.length - 1] : null;
  const lineEnd = lastWord ? lastWord.t + (lastWord.d ?? 500) : line.t + 3_500;
  return next.t - lineEnd >= 5_000 && effectivePosMs >= lineEnd && effectivePosMs < next.t;
}

/** Clamp a manual lyric sync offset (ms) to `[-10_000, +10_000]`. */
export function clampOffsetMs(value: number): number {
  return Math.max(-MAX_OFFSET_MS, Math.min(MAX_OFFSET_MS, Math.round(value)));
}

/** Load persisted per-track lyric offsets from `localStorage`. */
export function readOffsets(): Record<string, number> {
  try {
    const raw = window.localStorage.getItem(OFFSETS_KEY);
    if (!raw) return {};
    const parsed: unknown = JSON.parse(raw);
    if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) return {};
    const clean: Record<string, number> = {};
    for (const [k, v] of Object.entries(parsed)) {
      if (typeof v === "number" && Number.isFinite(v) && v !== 0) {
        clean[k] = clampOffsetMs(v);
      }
    }
    return clean;
  } catch {
    return {};
  }
}

export function writeOffsets(offsets: Record<string, number>): void {
  try {
    window.localStorage.setItem(OFFSETS_KEY, JSON.stringify(offsets));
  } catch {
    // Best-effort; in-memory offsets still apply for this session.
  }
}

/** Enabled ids in order, ready to send to `request_lyrics`. */
export function enabledSourceIds(sources: LyricsSourceSetting[]): string[] {
  return sources.filter((source) => source.enabled).map((source) => source.id);
}
