// Frontend mirror of backend playback state. The backend stays authoritative.

import {
  getPlaybackState,
  onPlaybackError,
  onPlaybackPosition,
  onPlaybackStateChanged,
  setQueue,
  addToQueue,
} from "$lib/services/tauri/playback";
import { toAppError, type AppError } from "$lib/types/errors";
import type { PlaybackState } from "$lib/types/playback";
import type { Track } from "$lib/types/library";

const initial: PlaybackState = {
  status: "idle",
  trackId: null,
  positionMs: 0,
  durationMs: 0,
  volume: 1,
  shuffle: false,
  smartShuffle: false,
  repeatMode: "off",
  queue: [],
  queueIndex: null,
};

export const playback = $state<{ state: PlaybackState; error: AppError | null }>({
  state: initial,
  error: null,
});

/** Shared transient UI flag so both the capsule and Dynamic Island can open Now Playing. */
export const playerUi = $state<{
  nowPlayingOpen: boolean;
  sidePanel: "queue" | "lyrics" | null;
  sidePanelExpanded: boolean;
}>({
  nowPlayingOpen: false,
  sidePanel: null,
  sidePanelExpanded: false,
});

let started = false;

/** Subscribes to backend events and fetches the initial snapshot. Idempotent. */
export async function initPlayback(): Promise<void> {
  if (started) return;
  started = true;
  try {
    await Promise.all([
      onPlaybackStateChanged((state) => {
        playback.state = state;
        // Clear stale errors only once a track actually loads and plays/pauses,
        // never when a failed stream immediately resets the engine back to idle.
        if (state.status === "playing" || state.status === "paused") {
          playback.error = null;
        }
      }),
      onPlaybackPosition(({ trackId, positionMs, durationMs }) => {
        // Ignore stale position events from a track that was just replaced.
        if (trackId === playback.state.trackId) {
          playback.state = { ...playback.state, positionMs, durationMs };
        }
      }),
      onPlaybackError((error) => {
        playback.error = error;
      }),
    ]);
    playback.state = await getPlaybackState();
  } catch (error) {
    playback.error = toAppError(error);
  }
}

/** Runs a command and surfaces failures in `playback.error`. */
export async function runPlaybackCommand(command: () => Promise<void>): Promise<void> {
  playback.error = null;
  try {
    await command();
  } catch (error) {
    playback.error = toAppError(error);
  }
}

/**
 * Plays a context list (album, playlist, search hits): the queue is every available
 * track in order, starting at the clicked track. Unavailable rows are skipped.
 */
export async function playList(tracks: Track[], index: number): Promise<void> {
  const target = tracks[index];
  if (!target?.available) return;
  const playable = tracks.filter((track) => track.available);
  const start = playable.findIndex((track) => track.id === target.id);
  if (start < 0) return;
  await runPlaybackCommand(() =>
    setQueue(
      playable.map((track) => track.id),
      start,
    ),
  );
}

/** Adds a single track to the queue (right after current when `playNext` is true, or at the end). */
export async function addToQueueTrack(
  trackId: number,
  playNext = false,
  index?: number,
): Promise<void> {
  await runPlaybackCommand(() => addToQueue(trackId, index, playNext));
}
