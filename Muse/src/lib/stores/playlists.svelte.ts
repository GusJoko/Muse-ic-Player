// Frontend mirror of user playlists: list, detail, and mutations. Backend is authoritative.

import {
  addTrackToPlaylist,
  createPlaylist,
  deletePlaylist,
  getPlaylist,
  listPlaylists,
  playPlaylist,
  removeTrackFromPlaylist,
  renamePlaylist,
  reorderPlaylistTracks,
} from "$lib/services/tauri/playlists";
import { providerAddToPlaylist } from "$lib/services/tauri/providers";
import { toAppError, type AppError } from "$lib/types/errors";
import type { Playlist, PlaylistDetail } from "$lib/types/library";
import type { ProviderTrack } from "$lib/types/providers";

export const playlists = $state<{
  items: Playlist[];
  detail: PlaylistDetail | null;
  loading: boolean;
  error: AppError | null;
}>({
  items: [],
  detail: null,
  loading: false,
  error: null,
});

let started = false;

/** Loads the playlist list once; pages call this on mount. */
export async function initPlaylists(): Promise<void> {
  if (started) return;
  started = true;
  await refreshPlaylists();
}

export async function refreshPlaylists(): Promise<void> {
  playlists.loading = true;
  try {
    playlists.items = await listPlaylists();
    playlists.error = null;
  } catch (error) {
    playlists.error = toAppError(error);
  } finally {
    playlists.loading = false;
  }
}

/** Loads one playlist's detail; `null` detail means "not loaded yet". */
export async function openPlaylist(playlistId: number): Promise<void> {
  if (playlists.detail?.playlist.id !== playlistId) {
    playlists.detail = null;
  }
  playlists.loading = true;
  try {
    playlists.detail = await getPlaylist(playlistId);
    playlists.error = null;
  } catch (error) {
    playlists.detail = null;
    playlists.error = toAppError(error);
  } finally {
    playlists.loading = false;
  }
}

export async function createPlaylistStore(name: string): Promise<Playlist | null> {
  playlists.error = null;
  try {
    const playlist = await createPlaylist(name);
    playlists.items = [...playlists.items, playlist].sort((a, b) => a.name.localeCompare(b.name));
    return playlist;
  } catch (error) {
    playlists.error = toAppError(error);
    return null;
  }
}

export async function renamePlaylistStore(playlistId: number, name: string): Promise<void> {
  playlists.error = null;
  try {
    const playlist = await renamePlaylist(playlistId, name);
    playlists.items = playlists.items.map((item) => (item.id === playlist.id ? playlist : item));
    if (playlists.detail?.playlist.id === playlist.id) {
      playlists.detail = { ...playlists.detail, playlist };
    }
  } catch (error) {
    playlists.error = toAppError(error);
  }
}

export async function deletePlaylistStore(playlistId: number): Promise<boolean> {
  playlists.error = null;
  try {
    await deletePlaylist(playlistId);
    playlists.items = playlists.items.filter((item) => item.id !== playlistId);
    if (playlists.detail?.playlist.id === playlistId) playlists.detail = null;
    return true;
  } catch (error) {
    playlists.error = toAppError(error);
    return false;
  }
}

export async function addTrackToPlaylistStore(playlistId: number, trackId: number): Promise<void> {
  playlists.error = null;
  try {
    await addTrackToPlaylist(playlistId, trackId);
    if (playlists.detail?.playlist.id === playlistId) await openPlaylist(playlistId);
    await refreshPlaylists();
  } catch (error) {
    playlists.error = toAppError(error);
  }
}

export async function addProviderTrackToPlaylistStore(
  playlistId: number,
  provider: string,
  track: ProviderTrack,
): Promise<boolean> {
  playlists.error = null;
  try {
    await providerAddToPlaylist(playlistId, provider, track);
    if (playlists.detail?.playlist.id === playlistId) await openPlaylist(playlistId);
    await refreshPlaylists();
    return true;
  } catch (error) {
    playlists.error = toAppError(error);
    return false;
  }
}

export async function removeTrackFromPlaylistStore(playlistId: number, trackId: number): Promise<void> {
  playlists.error = null;
  try {
    await removeTrackFromPlaylist(playlistId, trackId);
    if (playlists.detail?.playlist.id === playlistId) {
      playlists.detail = {
        ...playlists.detail,
        tracks: playlists.detail.tracks.filter((track) => track.id !== trackId),
        playlist: { ...playlists.detail.playlist, trackCount: Math.max(0, playlists.detail.playlist.trackCount - 1) },
      };
    }
    await refreshPlaylists();
  } catch (error) {
    playlists.error = toAppError(error);
  }
}

export async function reorderTracks(playlistId: number, trackIds: number[]): Promise<void> {
  playlists.error = null;
  try {
    await reorderPlaylistTracks(playlistId, trackIds);
    if (playlists.detail?.playlist.id === playlistId) {
      const byId = new Map(playlists.detail.tracks.map((track) => [track.id, track]));
      const reordered = trackIds
        .map((id) => byId.get(id))
        .filter((track): track is NonNullable<typeof track> => track !== undefined);
      playlists.detail = { ...playlists.detail, tracks: reordered };
    }
  } catch (error) {
    playlists.error = toAppError(error);
  }
}

/** Starts playback of a playlist; failures surface in `playlists.error`. */
export async function playPlaylistStore(playlistId: number): Promise<void> {
  playlists.error = null;
  try {
    await playPlaylist(playlistId);
  } catch (error) {
    playlists.error = toAppError(error);
  }
}
