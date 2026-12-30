// Typed wrappers for lyrics Tauri commands and events. All lyrics IPC lives here.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type { LyricsDoc, LyricsSource } from "$lib/types/lyrics";

/** The 11-row source catalogue with labels, descriptions, and availability. */
export function getLyricsSources(): Promise<LyricsSource[]> {
  return invoke<LyricsSource[]>("get_lyrics_sources");
}

/**
 * Queues a lookup for one track. Returns immediately; the answer arrives on
 * `lyrics-updated`. `sources` is the enabled source ids in the user's order.
 */
export function requestLyrics(
  trackId: number,
  sources: string[],
  allowNetwork: boolean,
  refresh: boolean,
): Promise<void> {
  return invoke<void>("request_lyrics", { trackId, sources, allowNetwork, refresh });
}

/** Fires once per completed lookup, including cache hits and misses. */
export function onLyricsUpdated(handler: (doc: LyricsDoc) => void): Promise<UnlistenFn> {
  return listen<LyricsDoc>("lyrics-updated", (event) => handler(event.payload));
}

export type LyricsAssistMode = "off" | "romaji" | "id" | "en";

/** Romanizes (Romaji / Hangul RR) or translates (`id` / `en`) lyric lines, backed by SQLite cache. */
export function translateLyrics(
  trackId: number,
  mode: Exclude<LyricsAssistMode, "off">,
  lines: string[],
): Promise<string[]> {
  return invoke<string[]>("translate_lyrics", { trackId, mode, lines });
}
