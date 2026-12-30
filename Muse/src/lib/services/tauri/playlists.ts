// Typed wrappers for playlist Tauri commands. All IPC lives here.

import { invoke } from "@tauri-apps/api/core";

import type { Playlist, PlaylistDetail } from "$lib/types/library";

export function listPlaylists(): Promise<Playlist[]> {
  return invoke<Playlist[]>("list_playlists");
}

export function createPlaylist(name: string): Promise<Playlist> {
  return invoke<Playlist>("create_playlist", { name });
}

export function renamePlaylist(playlistId: number, name: string): Promise<Playlist> {
  return invoke<Playlist>("rename_playlist", { playlistId, name });
}

export function deletePlaylist(playlistId: number): Promise<void> {
  return invoke<void>("delete_playlist", { playlistId });
}

export function getPlaylist(playlistId: number): Promise<PlaylistDetail> {
  return invoke<PlaylistDetail>("get_playlist", { playlistId });
}

export function addTrackToPlaylist(playlistId: number, trackId: number): Promise<void> {
  return invoke<void>("add_track_to_playlist", { playlistId, trackId });
}

export function removeTrackFromPlaylist(playlistId: number, trackId: number): Promise<void> {
  return invoke<void>("remove_track_from_playlist", { playlistId, trackId });
}

export function reorderPlaylistTracks(playlistId: number, trackIds: number[]): Promise<void> {
  return invoke<void>("reorder_playlist_tracks", { playlistId, trackIds });
}

export function playPlaylist(playlistId: number): Promise<void> {
  return invoke<void>("play_playlist", { playlistId });
}

export interface SpotifyImportProgress {
  playlistName: string;
  processed: number;
  total: number;
  matchedLocal: number;
  matchedStreaming: number;
  skipped: number;
}

export interface SpotifyImportResult {
  playlistId: number;
  playlistName: string;
  totalFound: number;
  matchedLocal: number;
  matchedStreaming: number;
  skipped: number;
  rateLimited?: boolean;
}

export function importSpotifyPlaylist(
  url: string,
  customName?: string | null,
): Promise<SpotifyImportResult> {
  return invoke<SpotifyImportResult>("import_spotify_playlist", {
    url,
    customName: customName?.trim() || null,
  });
}
