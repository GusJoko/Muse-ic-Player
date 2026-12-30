// Typed wrappers for library Tauri commands and events. All IPC lives here.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type {
  AlbumDetail,
  AlbumSummary,
  ArtistDetail,
  ArtistSummary,
  LibraryTracksPage,
  MusicFolder,
  ScanCompleted,
  ScanProgress,
  SearchResults,
  Track,
  TrackArtwork,
  TrackSort,
} from "$lib/types/library";

export function addMusicFolder(path: string): Promise<MusicFolder> {
  return invoke<MusicFolder>("add_music_folder", { path });
}

export function listMusicFolders(): Promise<MusicFolder[]> {
  return invoke<MusicFolder[]>("list_music_folders");
}

export function removeMusicFolder(folderId: number): Promise<void> {
  return invoke<void>("remove_music_folder", { folderId });
}

/** Starts a background scan and returns its job id (used for cancel + matching events). */
export function scanLibrary(): Promise<string> {
  return invoke<string>("scan_library");
}

export function cancelLibraryScan(jobId: string): Promise<void> {
  return invoke<void>("cancel_library_scan", { jobId });
}

export function getLibraryTracks(
  query: string | null,
  sort: TrackSort | null,
  limit: number,
  offset: number,
): Promise<LibraryTracksPage> {
  return invoke<LibraryTracksPage>("get_library_tracks", { query, sort, limit, offset });
}

export function listAlbums(): Promise<AlbumSummary[]> {
  return invoke<AlbumSummary[]>("list_albums");
}

export function getAlbum(albumId: number): Promise<AlbumDetail | null> {
  return invoke<AlbumDetail | null>("get_album", { albumId });
}

export function listArtists(): Promise<ArtistSummary[]> {
  return invoke<ArtistSummary[]>("list_artists");
}

export function getArtist(artistId: number): Promise<ArtistDetail | null> {
  return invoke<ArtistDetail | null>("get_artist", { artistId });
}

export function searchLibrary(query: string, limit?: number): Promise<SearchResults> {
  return invoke<SearchResults>("search_library", { query, limit: limit ?? null });
}

export function listRecentlyPlayed(limit?: number): Promise<Track[]> {
  return invoke<Track[]>("list_recently_played", { limit: limit ?? null });
}

export function clearRecentlyPlayed(): Promise<void> {
  return invoke<void>("clear_recently_played");
}

export function onRecentlyPlayedChanged(handler: () => void): Promise<UnlistenFn> {
  return listen("recently-played-changed", () => handler());
}

/** Embedded cover as base64 by artwork id, or null when the entity has no artwork. */
export function getArtwork(artworkId: number): Promise<TrackArtwork | null> {
  return invoke<TrackArtwork | null>("get_artwork", { artworkId });
}

/** Embedded cover as base64, or null when the track has no artwork. */
export function getTrackArtwork(trackId: number): Promise<TrackArtwork | null> {
  return invoke<TrackArtwork | null>("get_track_artwork", { trackId });
}

export function onScanProgress(handler: (progress: ScanProgress) => void): Promise<UnlistenFn> {
  return listen<ScanProgress>("library-scan-progress", (event) => handler(event.payload));
}

export function onScanCompleted(handler: (completed: ScanCompleted) => void): Promise<UnlistenFn> {
  return listen<ScanCompleted>("library-scan-completed", (event) => handler(event.payload));
}
