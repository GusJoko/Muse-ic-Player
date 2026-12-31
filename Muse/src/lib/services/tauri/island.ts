// Typed wrappers for the floating macOS-style Dynamic Island window.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type IslandMode = "hidden" | "pill" | "expanded";
export type IslandFullscreenBehavior = "sliver" | "hide" | "show";

/** `animate` lets Rust tween the window size instead of snapping to it. */
export function setIslandMode(mode: IslandMode, animate = false): Promise<void> {
  return invoke<void>("set_island_mode", { mode, animate });
}

export function setIslandAlwaysOnTop(enabled: boolean): Promise<void> {
  return invoke<void>("set_island_always_on_top", { enabled });
}

export function setIslandVisible(visible: boolean): Promise<void> {
  return invoke<void>("set_island_visible", { visible });
}

export function setIslandLyricsVisible(visible: boolean): Promise<void> {
  return invoke<void>("set_island_lyrics_visible", { visible });
}

export function setIslandLyricsOffset(offsetMs: number): Promise<void> {
  return invoke<void>("set_island_lyrics_offset", { offsetMs });
}

export function setIslandFullscreenBehavior(behavior: IslandFullscreenBehavior): Promise<void> {
  return invoke<void>("set_island_fullscreen_behavior", { behavior });
}

export function openMainRoute(path: string): Promise<void> {
  return invoke<void>("open_main_route", { path });
}

export function onNavigateTo(handler: (path: string) => void): Promise<UnlistenFn> {
  return listen<string>("navigate-to", (event) => handler(event.payload));
}

export function onIslandLyricsOffset(
  handler: (payload: { trackId: number; offsetMs: number }) => void,
): Promise<UnlistenFn> {
  return listen<{ trackId: number; offsetMs: number }>("island-lyrics-offset", (event) =>
    handler(event.payload),
  );
}
