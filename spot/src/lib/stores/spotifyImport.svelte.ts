// Persistent module-level store for public Spotify playlist imports so live
// progress, single-flight locking, and completion results survive navigation
// away from and back to the Settings page.

import { listen } from "@tauri-apps/api/event";

import {
  importSpotifyPlaylist,
  type SpotifyImportProgress,
  type SpotifyImportResult,
} from "$lib/services/tauri/playlists";
import { refreshPlaylists } from "$lib/stores/playlists.svelte";
import { toAppError } from "$lib/types/errors";

export const spotifyImport = $state<{
  importing: boolean;
  progress: SpotifyImportProgress | null;
  result: SpotifyImportResult | null;
  error: string | null;
}>({
  importing: false,
  progress: null,
  result: null,
  error: null,
});

let listenerReady = false;

async function ensureProgressListener(): Promise<void> {
  if (listenerReady) return;
  listenerReady = true;
  try {
    await listen<SpotifyImportProgress>("spotify-import-progress", (ev) => {
      if (!spotifyImport.importing) return;
      spotifyImport.progress = ev.payload;
    });
  } catch {
    listenerReady = false;
  }
}

export async function startSpotifyImport(url: string, customName?: string): Promise<boolean> {
  const trimmed = url.trim();
  if (!trimmed || spotifyImport.importing) return false;

  spotifyImport.importing = true;
  spotifyImport.progress = null;
  spotifyImport.result = null;
  spotifyImport.error = null;

  await ensureProgressListener();
  try {
    const res = await importSpotifyPlaylist(trimmed, customName);
    spotifyImport.result = res;
    await refreshPlaylists();
    return true;
  } catch (err) {
    spotifyImport.error = toAppError(err).message;
    return false;
  } finally {
    spotifyImport.importing = false;
    spotifyImport.progress = null;
  }
}
