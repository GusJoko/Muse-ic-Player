// Typed wrappers for playback Tauri commands and events. All IPC lives here.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type { AppError } from "$lib/types/errors";
import type { PlaybackLevelEvent, PlaybackPositionEvent, PlaybackState, RepeatMode } from "$lib/types/playback";

export function getPlaybackState(): Promise<PlaybackState> {
  return invoke<PlaybackState>("get_playback_state");
}

/** Plays one library track as a one-entry queue; results arrive via playback events. */
export function playTrack(trackId: number): Promise<void> {
  return invoke<void>("play_track", { trackId });
}

/** Replaces the queue with library track ids and starts at `startIndex` (default 0). */
export function setQueue(trackIds: number[], startIndex?: number): Promise<void> {
  return invoke<void>("set_queue", { trackIds, startIndex: startIndex ?? null });
}

export function addToQueue(trackId: number, index?: number, playNext = false): Promise<void> {
  return invoke<void>("add_to_queue", { trackId, index: index ?? null, playNext });
}

/** Jumps directly to an existing queue entry without replacing the queue. */
export function jumpToQueue(index: number): Promise<void> {
  return invoke<void>("jump_to_queue", { index });
}

/** Moves a queue entry from `from` to `to`, keeping playback on the current track. */
export function moveQueueItem(from: number, to: number): Promise<void> {
  return invoke<void>("move_queue_item", { from, to });
}

/** Removes one entry from the queue; removing the current track advances or resets to idle. */
export function removeQueueItem(index: number): Promise<void> {
  return invoke<void>("remove_queue_item", { index });
}

/** Stops playback and clears the queue. */
export function clearQueue(): Promise<void> {
  return invoke<void>("clear_queue");
}

export function nextTrack(): Promise<void> {
  return invoke<void>("next_track");
}

export function previousTrack(): Promise<void> {
  return invoke<void>("previous_track");
}

export function setShuffle(shuffle: boolean): Promise<void> {
  return invoke<void>("set_shuffle", { shuffle });
}

export function setSmartShuffle(enabled: boolean): Promise<void> {
  return invoke<void>("set_smart_shuffle", { enabled });
}

export function setRepeat(mode: RepeatMode): Promise<void> {
  return invoke<void>("set_repeat", { mode });
}

export function pausePlayback(): Promise<void> {
  return invoke<void>("pause_playback");
}

export function resumePlayback(): Promise<void> {
  return invoke<void>("resume_playback");
}

export function stopPlayback(): Promise<void> {
  return invoke<void>("stop_playback");
}

export function seekPlayback(positionMs: number): Promise<void> {
  return invoke<void>("seek_playback", { positionMs: Math.round(positionMs) });
}

export function setVolume(volume: number): Promise<void> {
  return invoke<void>("set_volume", { volume });
}

export interface AudioOutputDevice {
  id: string;
  name: string;
  isDefault: boolean;
}

export function listAudioOutputDevices(): Promise<AudioOutputDevice[]> {
  return invoke<AudioOutputDevice[]>("list_audio_output_devices");
}

export function setAudioOutputDevice(deviceId: string | null): Promise<void> {
  return invoke<void>("set_audio_output_device", { deviceId });
}

export function setVolumeNormalization(enabled: boolean): Promise<void> {
  return invoke<void>("set_volume_normalization", { enabled });
}

export function setGlobalHotkeysEnabled(enabled: boolean): Promise<void> {
  return invoke<void>("set_global_hotkeys_enabled", { enabled });
}

export function onPlaybackStateChanged(handler: (state: PlaybackState) => void): Promise<UnlistenFn> {
  return listen<PlaybackState>("playback-state-changed", (event) => handler(event.payload));
}

export function onPlaybackPosition(handler: (position: PlaybackPositionEvent) => void): Promise<UnlistenFn> {
  return listen<PlaybackPositionEvent>("playback-position", (event) => handler(event.payload));
}

export function onPlaybackLevel(handler: (level: PlaybackLevelEvent) => void): Promise<UnlistenFn> {
  return listen<PlaybackLevelEvent>("playback-level", (event) => handler(event.payload));
}

export function onPlaybackError(handler: (error: AppError) => void): Promise<UnlistenFn> {
  return listen<AppError>("playback-error", (event) => handler(event.payload));
}
