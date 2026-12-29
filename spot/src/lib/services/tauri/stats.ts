// Typed IPC wrappers for Listening Stats (Mini Wrapped) and Discord Rich Presence.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { ProviderTrack } from "$lib/types/providers";

export interface TopTrackStat {
  trackKey: string;
  trackId: number | null;
  provider: string | null;
  externalId: string | null;
  title: string;
  artist: string | null;
  album: string | null;
  thumbnailUrl: string | null;
  playCount: number;
  completedCount: number;
  totalListenMs: number;
}

export interface TopArtistStat {
  artist: string;
  playCount: number;
  totalListenMs: number;
  thumbnailUrl: string | null;
}

export interface HistoryEventStat {
  id: number;
  trackId: number | null;
  provider: string | null;
  externalId: string | null;
  title: string;
  artist: string | null;
  album: string | null;
  thumbnailUrl: string | null;
  listenedMs: number;
  durationMs: number | null;
  eventType: "completed" | "skip" | "play" | string;
  playedAt: number;
}

export interface ListeningSummary {
  period: "month" | "all" | string;
  monthKey: string;
  totalListenMs: number;
  totalPlays: number;
  completedPlays: number;
  skipCount: number;
  uniqueTracks: number;
  topTracks: TopTrackStat[];
  topArtists: TopArtistStat[];
  recentHistory: HistoryEventStat[];
}

export interface DiscordRpcStatus {
  enabled: boolean;
  connected: boolean;
  clientId: string;
  message: string;
}

export function getListeningStats(period: "month" | "all" = "month"): Promise<ListeningSummary> {
  return invoke<ListeningSummary>("get_listening_stats", { period });
}

export function clearListeningStats(): Promise<void> {
  return invoke<void>("clear_listening_stats");
}

export function onListeningStatsChanged(handler: () => void): Promise<UnlistenFn> {
  return listen<void>("listening-stats-changed", () => handler());
}

export function setDiscordRpc(enabled: boolean, clientId?: string | null): Promise<DiscordRpcStatus> {
  return invoke<DiscordRpcStatus>("set_discord_rpc", {
    enabled,
    clientId: clientId?.trim() ? clientId.trim() : null,
  });
}

export function getDiscordRpcStatus(): Promise<DiscordRpcStatus> {
  return invoke<DiscordRpcStatus>("get_discord_rpc_status");
}

export function getForYouRecommendations(): Promise<ProviderTrack[]> {
  return invoke<ProviderTrack[]>("get_for_you_recommendations");
}
