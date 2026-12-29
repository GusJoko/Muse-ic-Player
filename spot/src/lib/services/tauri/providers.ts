// Provider IPC wrappers. All Tauri commands live on the Rust backend
// (`spot/src-tauri/src/commands.rs`); these functions are the typed
// frontend layer that UI code calls.

import { invoke } from "@tauri-apps/api/core";

import type { ProviderInfo, ProviderTrack, ProviderConfigView } from "$lib/types/providers";

/** List of all registered providers (catalog). */
export async function getProviders(): Promise<ProviderInfo[]> {
  return invoke<ProviderInfo[]>("get_providers");
}

/** Saved configuration for one provider, or `null` when not configured. */
export async function getProviderConfig(provider: string): Promise<ProviderConfigView | null> {
  const result = await invoke<ProviderConfigView>("get_provider_config", { provider });
  return result ?? null;
}

/** Saves one provider's connection settings. Secrets are stored in the OS
 *  credential manager; they never reach the frontend or localStorage. */
export async function saveProviderConfig(
  provider: string,
  baseUrl: string | null,
  username: string | null,
  secret: string | null,
): Promise<ProviderConfigView> {
  return invoke<ProviderConfigView>("save_provider_config", {
    provider,
    baseUrl,
    username,
    secret,
  });
}

/** Removes a provider's stored configuration and its OS credential. */
export async function deleteProviderConfig(provider: string): Promise<void> {
  return invoke<void>("delete_provider_config", { provider });
}

/** Checks connectivity to a configured provider. */
export async function testProvider(provider: string): Promise<void> {
  return invoke<void>("test_provider", { provider });
}

/** Fetches home recommendations from an enabled streaming provider. */
export async function providerHome(provider: string, limit?: number): Promise<ProviderTrack[]> {
  return invoke<ProviderTrack[]>("provider_home", { provider, limit });
}

/** Search a provider's catalogue. */
export async function providerSearch(provider: string, query: string, limit?: number): Promise<ProviderTrack[]> {
  return invoke<ProviderTrack[]>("provider_search", { provider, query, limit });
}

/** Starts streaming a provider track through SPOT's audio engine. The stream URL
 *  stays backend-only; the UI only receives playback events. */
export async function providerPlay(provider: string, track: ProviderTrack): Promise<void> {
  return invoke<void>("provider_play", {
    provider,
    trackId: track.id,
    title: track.title,
    artist: track.artist,
    album: track.album,
    durationMs: track.durationMs,
    thumbnailUrl: track.thumbnailUrl,
  });
}

/** Inserts a provider track into the live queue (next up or at the end). */
export async function providerQueueAdd(
  provider: string,
  track: ProviderTrack,
  playNext: boolean,
): Promise<void> {
  return invoke<void>("provider_queue_add", {
    provider,
    trackId: track.id,
    title: track.title,
    artist: track.artist,
    album: track.album,
    durationMs: track.durationMs,
    thumbnailUrl: track.thumbnailUrl,
    playNext,
  });
}

/** Starts radio playback seeded from one streaming track. */
export async function providerStartRadio(provider: string, track: ProviderTrack): Promise<void> {
  return invoke<void>("provider_start_radio", {
    provider,
    trackId: track.id,
    title: track.title,
    artist: track.artist,
    album: track.album,
    durationMs: track.durationMs,
    thumbnailUrl: track.thumbnailUrl,
  });
}

/** Plays an online playlist or album starting at `startIndex` (streaming queue). */
export async function providerPlayCollection(
  provider: string,
  tracks: ProviderTrack[],
  startIndex = 0,
  shuffle?: boolean,
): Promise<void> {
  return invoke<void>("provider_play_collection", {
    provider,
    tracks,
    startIndex,
    shuffle: shuffle ?? null,
  });
}

/** Saves a streaming track's metadata into a local playlist (no audio downloaded). */
export async function providerAddToPlaylist(
  playlistId: number,
  provider: string,
  track: ProviderTrack,
): Promise<void> {
  return invoke<void>("provider_add_to_playlist", {
    playlistId,
    provider,
    trackId: track.id,
    title: track.title,
    artist: track.artist,
    album: track.album,
    durationMs: track.durationMs,
    thumbnailUrl: track.thumbnailUrl,
  });
}

/** Opens a link in the system browser. Only YouTube Music watch URLs are accepted
 *  (the validation happens on the backend, so no arbitrary URL can escape SPOT). */
export async function openExternalUrl(url: string): Promise<void> {
  return invoke<void>("open_external_url", { url });
}
