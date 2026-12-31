// Lyrics state: the backend owns the lookup; this store mirrors the answer,
// persists source preferences, and derives the active line from playback state.
// ponytail: active-line derivation is a binary search over a few hundred lines
// at 4 Hz; memoizing would only add code.

import {
  enabledSourceIds,
  activeLineIndex,
  clampOffsetMs,
  INTERNET_KEY,
  PILL_KEY,
  readFlag,
  readOffsets,
  readSources,
  writeFlag,
  writeOffsets,
  writeSources,
} from "$lib/lyrics";
import {
  getLyricsSources,
  onLyricsUpdated,
  requestLyrics,
  translateLyrics,
  type LyricsAssistMode,
} from "$lib/services/tauri/lyrics";
import { onIslandLyricsOffset, setIslandLyricsOffset } from "$lib/services/tauri/island";
import { toAppError, type AppError } from "$lib/types/errors";
import type { LyricsDoc, LyricsSource, LyricsSourceSetting } from "$lib/types/lyrics";
import { playback } from "$lib/stores/playback.svelte";

export type LyricsLoadState = "idle" | "loading" | "ready" | "missing";

const ASSIST_MODE_KEY = "spot.lyrics.assistMode";

export const lyricsSettings = $state<{
  internet: boolean;
  pill: boolean;
  assistMode: LyricsAssistMode;
  sources: LyricsSourceSetting[];
  catalog: LyricsSource[];
  revision: number;
}>({
  internet: true,
  pill: true,
  assistMode: "off",
  sources: [],
  catalog: [],
  revision: 0,
});

export const lyrics = $state<{
  doc: LyricsDoc | null;
  status: LyricsLoadState;
  trackId: number | null;
  error: AppError | null;
  offsets: Record<string, number>;
  assistLines: string[];
  assistLoading: boolean;
}>({
  doc: null,
  status: "idle",
  trackId: null,
  error: null,
  offsets: {},
  assistLines: [],
  assistLoading: false,
});

const assistCache = new Map<string, string[]>();
let assistSeq = 0;

export function setLyricsAssistMode(mode: LyricsAssistMode): void {
  lyricsSettings.assistMode = mode;
  try {
    window.localStorage.setItem(ASSIST_MODE_KEY, mode);
  } catch {}
  void loadAssistForCurrent();
}

async function loadAssistForCurrent(): Promise<void> {
  const mode = lyricsSettings.assistMode;
  const doc = lyrics.doc;
  if (mode === "off" || !doc || doc.lines.length === 0) {
    lyrics.assistLines = [];
    lyrics.assistLoading = false;
    return;
  }
  const key = `${doc.trackId}:${mode}:${doc.lines.length}`;
  const cached = assistCache.get(key);
  if (cached) {
    lyrics.assistLines = cached;
    lyrics.assistLoading = false;
    return;
  }
  const seq = ++assistSeq;
  lyrics.assistLoading = true;
  lyrics.assistLines = [];
  try {
    const result = await translateLyrics(
      doc.trackId,
      mode,
      doc.lines.map((l) => l.s),
    );
    if (seq !== assistSeq) return;
    if (result.some((l) => l.trim().length > 0)) {
      assistCache.set(key, result);
    }
    lyrics.assistLines = result;
  } catch {
    if (seq === assistSeq) {
      lyrics.assistLines = [];
    }
  } finally {
    if (seq === assistSeq) {
      lyrics.assistLoading = false;
    }
  }
}

/** Manual lyric sync offset (ms) for `trackId` (`+` shifts lyrics earlier). */
export function lyricsOffsetMs(trackId: number | null = playback.state.trackId): number {
  if (trackId === null) return 0;
  return lyrics.offsets[String(trackId)] ?? 0;
}

/** Adjust the current track's manual sync offset by `deltaMs`, persisted per track. */
export function adjustLyricsOffset(deltaMs: number, trackId: number | null = playback.state.trackId): void {
  if (trackId === null) return;
  const key = String(trackId);
  const next = clampOffsetMs((lyrics.offsets[key] ?? 0) + deltaMs);
  if (next === 0) {
    const rest = { ...lyrics.offsets };
    delete rest[key];
    lyrics.offsets = rest;
  } else {
    lyrics.offsets = { ...lyrics.offsets, [key]: next };
  }
  writeOffsets(lyrics.offsets);
  if (trackId === playback.state.trackId) {
    void setIslandLyricsOffset(next).catch(() => {});
  }
}

export function resetLyricsOffset(trackId: number | null = playback.state.trackId): void {
  if (trackId === null) return;
  const key = String(trackId);
  if (!(key in lyrics.offsets)) return;
  const rest = { ...lyrics.offsets };
  delete rest[key];
  lyrics.offsets = rest;
  writeOffsets(lyrics.offsets);
  if (trackId === playback.state.trackId) {
    void setIslandLyricsOffset(0).catch(() => {});
  }
}

/** Index of the active lyric line, derived from playback position + manual offset. */
export function activeLine(): number {
  const doc = lyrics.doc;
  if (!doc || doc.status !== "synced" || doc.trackId !== playback.state.trackId) return -1;
  return activeLineIndex(doc.lines, playback.state.positionMs + lyricsOffsetMs(doc.trackId));
}

let catalogRequest: Promise<void> | null = null;

export function initLyricsSettings(): void {
  lyricsSettings.internet = readFlag(INTERNET_KEY, true);
  lyricsSettings.pill = readFlag(PILL_KEY, true);
  try {
    const saved = window.localStorage.getItem(ASSIST_MODE_KEY);
    if (saved === "romaji" || saved === "id" || saved === "en" || saved === "off") {
      lyricsSettings.assistMode = saved;
    }
  } catch {}
  lyrics.offsets = readOffsets();
  void loadCatalog();
}

function loadCatalog(): Promise<void> {
  if (lyricsSettings.catalog.length > 0) return Promise.resolve();
  if (catalogRequest) return catalogRequest;
  let request: Promise<void> | null = null;
  request = (async () => {
    try {
      const catalog = await getLyricsSources();
      lyricsSettings.catalog = catalog;
      lyricsSettings.sources = readSources(catalog);
    } catch (error) {
      lyrics.error = toAppError(error);
    } finally {
      if (catalogRequest === request) catalogRequest = null;
    }
  })();
  catalogRequest = request;
  return request;
}

function bump(): void {
  lyricsSettings.revision += 1;
}

export function setInternet(value: boolean): void {
  lyricsSettings.internet = value;
  writeFlag(INTERNET_KEY, value);
  bump();
}

export function setPill(value: boolean): void {
  lyricsSettings.pill = value;
  writeFlag(PILL_KEY, value);
}

export function toggleSource(id: string): void {
  const source = lyricsSettings.catalog.find((row) => row.id === id);
  if (!source?.available) return;
  lyricsSettings.sources = lyricsSettings.sources.map((row) =>
    row.id === id ? { ...row, enabled: !row.enabled } : row,
  );
  writeSources(lyricsSettings.sources);
  bump();
}

export function moveSource(id: string, direction: -1 | 1): void {
  const index = lyricsSettings.sources.findIndex((row) => row.id === id);
  const target = index + direction;
  if (index < 0 || target < 0 || target >= lyricsSettings.sources.length) return;
  reorderSource(index, target);
}

/** Move a lyric source row from `from` index to `to` index (for drag-and-drop). */
export function reorderSource(from: number, to: number): void {
  const len = lyricsSettings.sources.length;
  if (from === to || from < 0 || to < 0 || from >= len || to >= len) return;
  const next = [...lyricsSettings.sources];
  const [moved] = next.splice(from, 1);
  next.splice(to, 0, moved);
  lyricsSettings.sources = next;
  writeSources(next);
  bump();
}

let started = false;
let allowNetwork = true;
let lastRequestKey = "";
let debounce: ReturnType<typeof setTimeout> | null = null;
let requestChain: Promise<void> = Promise.resolve();

/**
 * Subscribes to `lyrics-updated` and watches track + settings; the island calls
 * with `allowNetwork: false` so only the main window may reach the network.
 */
export function initLyrics(options: { allowNetwork: boolean }): void {
  if (started) return;
  started = true;
  allowNetwork = options.allowNetwork;
  void onLyricsUpdated(handleDoc);
  void onIslandLyricsOffset(({ trackId, offsetMs }) => {
    const key = String(trackId);
    const clamped = clampOffsetMs(offsetMs);
    if (clamped === 0) {
      if (key in lyrics.offsets) {
        const rest = { ...lyrics.offsets };
        delete rest[key];
        lyrics.offsets = rest;
        writeOffsets(lyrics.offsets);
      }
    } else if (lyrics.offsets[key] !== clamped) {
      lyrics.offsets = { ...lyrics.offsets, [key]: clamped };
      writeOffsets(lyrics.offsets);
    }
  });
  $effect.root(() => {
    $effect(() => {
      void playback.state.trackId;
      void playback.state.status;
      void lyricsSettings.revision;
      scheduleRequest();
    });
  });
}

function requestKey(): string {
  const trackId = playback.state.trackId;
  if (trackId === null || playback.state.status === "idle") return "";
  if (!allowNetwork && !lyricsSettings.internet) return "";
  const ids = enabledSourceIds(lyricsSettings.sources);
  return `${trackId}|${allowNetwork && lyricsSettings.internet ? 1 : 0}|${ids.join(",")}`;
}

function scheduleRequest(): void {
  if (lyricsSettings.sources.length === 0) void loadCatalog();
  const trackId = playback.state.trackId;
  // Clear stale lyrics immediately whenever the active track changes or becomes non-local.
  if (trackId !== lyrics.trackId) {
    lyrics.doc = null;
    lyrics.status = "idle";
    lyrics.trackId = trackId;
    lyrics.error = null;
    lyrics.assistLines = [];
    lyrics.assistLoading = false;
    void setIslandLyricsOffset(lyricsOffsetMs(trackId)).catch(() => {});
  }
  const key = requestKey();
  if (key === "") {
    if (debounce !== null) {
      clearTimeout(debounce);
      debounce = null;
    }
    lastRequestKey = "";
    return;
  }
  if (key === lastRequestKey) return;
  if (debounce !== null) clearTimeout(debounce);
  const previous = lastRequestKey;
  const sameTrack = previous.startsWith(`${playback.state.trackId}|`);
  // A settings change debounces so dragging a source sends one request.
  const delay = sameTrack && previous !== "" ? 400 : 0;
  lastRequestKey = key;
  debounce = setTimeout(() => {
    debounce = null;
    // A changed source list/internet switch on the same track re-runs the chain
    // (`refresh: true`); a new track may reuse its cached row.
    void sendRequest(key, sameTrack && previous !== "");
  }, delay);
}

async function sendRequest(key: string, refresh: boolean): Promise<void> {
  const trackId = playback.state.trackId;
  if (trackId === null) return;
  const ids = enabledSourceIds(lyricsSettings.sources);
  const offline = !lyricsSettings.internet;
  lyrics.status = "loading";
  lyrics.trackId = trackId;
  lyrics.error = null;
  const command = requestChain.then(() => requestLyrics(trackId, ids, allowNetwork && !offline, refresh));
  requestChain = command.catch(() => {});
  try {
    await command;
  } catch (error) {
    if (key === lastRequestKey) {
      lyrics.error = toAppError(error);
      lyrics.status = "missing";
    }
  }
}

function handleDoc(doc: LyricsDoc): void {
  // Drop stale events from a track that was just replaced.
  if (doc.trackId !== playback.state.trackId) return;
  if (lyrics.trackId !== null && doc.trackId !== lyrics.trackId) return;
  // The island's cache-read produces `off` misses that reach both windows;
  // with internet lyrics on they are noise, not an answer.
  if (doc.reason === "off" && lyricsSettings.internet) return;
  lyrics.doc = doc;
  lyrics.status = doc.status === "missing" ? "missing" : "ready";
  lyrics.error = null;
  void loadAssistForCurrent();
}

/** Manual retry: bypasses the cache window for the current source order. */
export function refreshLyrics(): void {
  const trackId = playback.state.trackId;
  if (trackId === null) return;
  const ids = enabledSourceIds(lyricsSettings.sources);
  lyrics.status = "loading";
  void requestLyrics(trackId, ids, allowNetwork && lyricsSettings.internet, true).catch((error) => {
    lyrics.error = toAppError(error);
    lyrics.status = "missing";
  });
}
