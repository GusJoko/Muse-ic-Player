// Typed wrappers for favorites Tauri commands. All IPC lives here.

import { invoke } from "@tauri-apps/api/core";

import type { Track } from "$lib/types/library";

export function listFavoriteIds(): Promise<number[]> {
  return invoke<number[]>("list_favorite_ids");
}

export function setFavorite(trackId: number, favorite: boolean): Promise<boolean> {
  return invoke<boolean>("set_favorite", { trackId, favorite });
}

export function listFavorites(): Promise<Track[]> {
  return invoke<Track[]>("list_favorites");
}
