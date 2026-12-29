// Frontend mirror of favorites: id set for instant heart state, plus the favorite track list.

import { listen } from "@tauri-apps/api/event";
import { listFavoriteIds, listFavorites, setFavorite } from "$lib/services/tauri/favorites";
import { toAppError, type AppError } from "$lib/types/errors";
import type { Track } from "$lib/types/library";

export const favorites = $state<{
  ids: Set<number>;
  tracks: Track[];
  loading: boolean;
  error: AppError | null;
}>({
  ids: new Set<number>(),
  tracks: [],
  loading: false,
  error: null,
});

let started = false;

/** Loads favorite ids and tracks once; pages call this on mount. */
export async function initFavorites(): Promise<void> {
  if (started) return;
  started = true;
  void listen("favorites-changed", () => {
    void refreshFavorites();
  }).catch(() => {});
  await refreshFavorites();
}

export async function refreshFavorites(): Promise<void> {
  favorites.loading = true;
  try {
    const [ids, tracks] = await Promise.all([listFavoriteIds(), listFavorites()]);
    favorites.ids = new Set(ids);
    favorites.tracks = tracks;
    favorites.error = null;
  } catch (error) {
    favorites.error = toAppError(error);
  } finally {
    favorites.loading = false;
  }
}

/** Toggles a track's favorite state; the backend returns the new state. */
export async function toggleFavorite(trackId: number): Promise<void> {
  favorites.error = null;
  const next = !favorites.ids.has(trackId);
  try {
    const favorite = await setFavorite(trackId, next);
    const updated = new Set(favorites.ids);
    if (favorite) {
      updated.add(trackId);
    } else {
      updated.delete(trackId);
    }
    favorites.ids = updated;
    // Keep the favorites page in sync without refetching everything.
    if (favorite) {
      void refreshFavorites();
    } else {
      favorites.tracks = favorites.tracks.filter((track) => track.id !== trackId);
    }
  } catch (error) {
    favorites.error = toAppError(error);
  }
}
