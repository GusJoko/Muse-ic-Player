<script lang="ts">
  import AddToPlaylistMenu from "$lib/components/library/AddToPlaylistMenu.svelte";
  import Icon from "$lib/components/ui/Icon.svelte";
  import TrackArtwork from "$lib/components/ui/TrackArtwork.svelte";
  import { formatTime } from "$lib/format";
  import {
    nextTrack,
    pausePlayback,
    previousTrack,
    resumePlayback,
    seekPlayback,
    setRepeat,
    setShuffle,
    setSmartShuffle,
    setVolume,
  } from "$lib/services/tauri/playback";
  import { favorites, toggleFavorite } from "$lib/stores/favorites.svelte";
  import { library } from "$lib/stores/library.svelte";
  import { playback, playerUi, runPlaybackCommand } from "$lib/stores/playback.svelte";
  import type { Track } from "$lib/types/library";

  const current = $derived(playback.state);
  const isActive = $derived(current.status === "playing" || current.status === "paused");
  const isFav = $derived(current.trackId !== null && favorites.ids.has(current.trackId));
  const currentQueueItem = $derived(current.queueIndex !== null ? (current.queue[current.queueIndex] ?? null) : null);
  const artworkTrack = $derived<Track | null>(
    current.trackId !== null ? (library.tracks.find((track) => track.id === current.trackId) ?? null) : null,
  );

  let dragPositionMs = $state<number | null>(null);
  let dragVolume = $state<number | null>(null);
  let restoreVolume = 1;

  const volume = $derived(dragVolume ?? current.volume);
  const muted = $derived(volume <= 0.001);
  const trackName = $derived(currentQueueItem?.title ?? null);
  const position = $derived(dragPositionMs ?? current.positionMs);

  const subtitle = $derived.by(() => {
    if (playback.error) return playback.error.message;
    const artist = currentQueueItem?.artist;
    switch (current.status) {
      case "loading":
        return "Opening…";
      case "playing":
      case "paused":
        return artist ?? (current.status === "playing" ? "Now playing" : "Paused");
      case "error":
        return "Playback failed";
      default:
        return trackName ? "Ready" : "Select a track to play";
    }
  });

  const seekPct = $derived.by(() => {
    if (current.durationMs <= 0) return 0;
    return Math.min(100, Math.max(0, (position / current.durationMs) * 100));
  });

  function openNowPlaying(): void {
    playerUi.sidePanel = null;
    playerUi.nowPlayingOpen = true;
  }

  function openSidePanel(panel: "queue" | "lyrics"): void {
    playerUi.nowPlayingOpen = false;
    playerUi.sidePanel = playerUi.sidePanel === panel ? null : panel;
  }

  function togglePlay(event: MouseEvent): void {
    event.stopPropagation();
    void runPlaybackCommand(() => (current.status === "playing" ? pausePlayback() : resumePlayback()));
  }

  function handlePrev(event: MouseEvent): void {
    event.stopPropagation();
    void runPlaybackCommand(previousTrack);
  }

  function handleNext(event: MouseEvent): void {
    event.stopPropagation();
    void runPlaybackCommand(nextTrack);
  }

  function handleShuffle(event: MouseEvent): void {
    event.stopPropagation();
    if (!current.shuffle) {
      void runPlaybackCommand(() => setShuffle(true));
    } else if (!current.smartShuffle) {
      void runPlaybackCommand(() => setSmartShuffle(true));
    } else {
      void runPlaybackCommand(() => setShuffle(false));
    }
  }

  const shuffleLabel = $derived(
    current.smartShuffle
      ? "Smart Shuffle on (adds taste-matched songs) — click to turn off"
      : current.shuffle
        ? "Shuffle on — click for Smart Shuffle"
        : "Shuffle off — click to shuffle",
  );

  function cycleRepeat(event: MouseEvent): void {
    event.stopPropagation();
    const order = { off: "all", all: "one", one: "off" } as const;
    void runPlaybackCommand(() => setRepeat(order[current.repeatMode]));
  }

  function commitSeek(positionMs: number): void {
    dragPositionMs = null;
    if (isActive) void runPlaybackCommand(() => seekPlayback(positionMs));
  }

  function commitVolume(next: number): void {
    dragVolume = null;
    if (next > 0.001) restoreVolume = next;
    void runPlaybackCommand(() => setVolume(next));
  }

  function toggleMute(event: MouseEvent): void {
    event.stopPropagation();
    const target = muted ? restoreVolume : 0;
    dragVolume = null;
    void runPlaybackCommand(() => setVolume(target));
  }

  function onCapsuleKeydown(event: KeyboardEvent): void {
    if (event.target === event.currentTarget && (event.key === "Enter" || event.key === " ")) {
      event.preventDefault();
      openNowPlaying();
    }
  }
</script>

<!-- Pill anchored strictly inside .main-column (container-type: inline-size on .main-column).
     Never overlaps the Sidebar, also in floating windows. -->
<div class={{ "pill-anchor": true, "hidden-pill": playerUi.nowPlayingOpen, "panel-open": playerUi.sidePanel !== null }}>
  <footer class="capsule" aria-label="Playback" role="region">
    <!-- Clickable surface (opens Now Playing) -->
    <button
      type="button"
      class="left-hit"
      aria-label="Open now playing"
      title="Open now playing"
      onclick={openNowPlaying}
      onkeydown={onCapsuleKeydown}
    >
      <span class="artwork">
        {#key current.trackId}
          <span class="art-in">
            {#if artworkTrack || currentQueueItem?.thumbnailUrl}
              <TrackArtwork track={artworkTrack} thumbnailUrl={currentQueueItem?.thumbnailUrl} />
            {:else}
              <span class="art-fallback"><Icon name="music" size={16} /></span>
            {/if}
          </span>
        {/key}
      </span>

      <span class="meta">
        <span class="title" title={trackName ?? undefined}>{trackName ?? "Nothing playing"}</span>
        <span class={{ subtitle: true, error: playback.error !== null }} role={playback.error ? "alert" : undefined}>
          {subtitle}
        </span>
      </span>
    </button>

    <!-- Center: Transport + Thin Progress Bar -->
    <div class="center">
      <div class="transport">
        <button
          type="button"
          class={{ "icon-btn": true, "hide-compact": true, active: current.shuffle, smart: current.smartShuffle }}
          aria-label={shuffleLabel}
          aria-pressed={current.shuffle}
          title={shuffleLabel}
          onclick={handleShuffle}
        >
          <Icon name={current.smartShuffle ? "shuffle-smart" : "shuffle"} size={14} />
        </button>

        <button
          type="button"
          class="icon-btn"
          aria-label="Previous track"
          title="Previous track"
          disabled={!isActive && current.queue.length === 0}
          onclick={handlePrev}
        >
          <Icon name="previous" size={15} />
        </button>

        <button
          type="button"
          class="play-btn"
          aria-label={current.status === "playing" ? "Pause" : "Play"}
          title={current.status === "playing" ? "Pause" : "Play"}
          disabled={!isActive}
          onclick={togglePlay}
        >
          <Icon name={current.status === "playing" ? "pause" : "play"} size={14} />
        </button>

        <button
          type="button"
          class="icon-btn"
          aria-label="Next track"
          title="Next track"
          disabled={!isActive && current.queue.length === 0}
          onclick={handleNext}
        >
          <Icon name="next" size={15} />
        </button>

        <button
          type="button"
          class={{ "icon-btn": true, "hide-compact": true, active: current.repeatMode !== "off" }}
          aria-label={`Repeat: ${current.repeatMode}`}
          aria-pressed={current.repeatMode !== "off"}
          title={`Repeat: ${current.repeatMode}`}
          onclick={cycleRepeat}
        >
          <Icon name={current.repeatMode === "one" ? "repeat-one" : "repeat"} size={14} />
        </button>
      </div>

      <div class="seek-row">
        <span class="time">{formatTime(position)}</span>
        <input
          type="range"
          class="seek"
          min="0"
          max={Math.max(current.durationMs, 1)}
          step="250"
          value={position}
          aria-label="Seek"
          aria-valuetext={`${formatTime(position)} of ${formatTime(current.durationMs)}`}
          disabled={!isActive || current.durationMs === 0}
          style:--fill={`${seekPct}%`}
          onclick={(e) => e.stopPropagation()}
          oninput={(event) => (dragPositionMs = event.currentTarget.valueAsNumber)}
          onchange={(event) => commitSeek(event.currentTarget.valueAsNumber)}
        />
        <span class="time">{formatTime(current.durationMs)}</span>
      </div>
    </div>

    <!-- Right: Love, Add to playlist, Lyrics, Queue, Volume -->
    <div class="right">
      {#if isActive || current.trackId !== null}
        <button
          type="button"
          class={{ "icon-btn": true, liked: isFav }}
          aria-label={isFav ? "Remove from Liked Songs" : "Add to Liked Songs"}
          aria-pressed={isFav}
          title={isFav ? "Remove from Liked Songs" : "Add to Liked Songs"}
          onclick={(e) => {
            e.stopPropagation();
            if (current.trackId !== null) void toggleFavorite(current.trackId);
          }}
        >
          <Icon name={isFav ? "heart-filled" : "heart"} size={15} />
        </button>

        <div class="hide-compact">
          <AddToPlaylistMenu
            trackId={current.trackId}
            trackTitle={trackName ?? "Current track"}
            direction="up"
            align="right"
            size={15}
            onopenchange={(isOpen) => {
            }}
          />
        </div>
      {/if}

      <button
        type="button"
        class={{ "icon-btn": true, active: playerUi.sidePanel === "lyrics" }}
        aria-label="Lyrics"
        aria-expanded={playerUi.sidePanel === "lyrics"}
        title="Lyrics"
        onclick={(e) => {
          e.stopPropagation();
          openSidePanel("lyrics");
        }}
      >
        <Icon name="lyrics" size={15} />
      </button>

      <button
        type="button"
         class={{ "icon-btn": true, active: playerUi.sidePanel === "queue" }}
        aria-label="Queue"
        aria-expanded={playerUi.sidePanel === "queue"}
        title="Queue"
        disabled={current.queue.length === 0}
        onclick={(e) => {
          e.stopPropagation();
          openSidePanel("queue");
        }}
      >
        <Icon name="queue" size={15} />
      </button>

      <div class="volume">
        <button
          type="button"
          class="icon-btn"
          aria-label={muted ? "Unmute" : "Mute"}
          title={muted ? "Unmute" : "Mute"}
          onclick={toggleMute}
        >
          <Icon name={muted ? "volume-muted" : "volume"} size={15} />
        </button>
        <!-- Sound bar: not visible at rest; hovering the sound icon shows it
             as an overlay above the lyrics/queue buttons. -->
        <span class="vol-pop">
          <input
            type="range"
            class="vol-slider"
            min="0"
            max="1"
            step="0.01"
            value={volume}
            aria-label="Volume"
            aria-valuetext={`${Math.round(volume * 100)}%`}
            style:--fill={`${Math.round(volume * 100)}%`}
            onclick={(e) => e.stopPropagation()}
            oninput={(event) => (dragVolume = event.currentTarget.valueAsNumber)}
            onchange={(event) => commitVolume(event.currentTarget.valueAsNumber)}
          />
        </span>
      </div>

      <button
        type="button"
        class="icon-btn expand-btn"
        aria-label="Expand now playing"
        title="Expand now playing"
        onclick={(e) => {
          e.stopPropagation();
          openNowPlaying();
        }}
      >
        <Icon name="chevron-up" size={15} />
      </button>
    </div>

  </footer>
</div>

<style>
  /* Anchored STRICTLY inside .main-column — never overlaps Sidebar in floating or fullscreen. */
  .pill-anchor {
    position: absolute;
    inset-inline: 0;
    bottom: 16px;
    z-index: 20;
    display: flex;
    justify-content: center;
    padding-inline: 16px;
    pointer-events: none;
    transition:
      opacity 220ms var(--ease-liquid) 180ms,
      transform 260ms var(--ease-liquid) 180ms,
      padding-inline 220ms var(--ease-out);
  }

  /* Panel overlays the right side and runs to the window bottom: recenter the
     capsule in the space left of it so neither covers the other. */
  .pill-anchor.panel-open {
    padding-inline: 16px calc(min(360px, 42vw) + 28px);
  }

  /* Narrow space left of the side panel (esp. in floating windows): switch to
     compact capsule layout so artwork, title, transport, and tools never squish. */
  .pill-anchor.panel-open .capsule {
    grid-template-columns: minmax(0, 1fr) auto auto;
    max-width: 540px;
    height: 52px;
    gap: 8px;
  }

  .pill-anchor.panel-open .seek-row,
  .pill-anchor.panel-open .hide-compact {
    display: none;
  }

  .pill-anchor.panel-open .artwork {
    width: 40px;
    height: 40px;
  }

  .pill-anchor.hidden-pill {
    opacity: 0;
    transform: translateY(14px) scale(0.96);
    pointer-events: none;
    /* Fade out fast so the Now Playing cover is the only cover on screen
       during the morph (no double-cover frame); re-appear waits for the
       Now Playing container to shrink back into the bar. */
    transition-delay: 0ms;
    transition-duration: 120ms;
  }

  .capsule {
    pointer-events: auto;
    position: relative;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(240px, 286px) minmax(0, 1fr);
    align-items: center;
    gap: 12px;
    width: 100%;
    max-width: 780px;
    height: var(--capsule-height);
    padding: 0 14px 0 10px;
    border-radius: 9999px;
  }

  /* Glass backdrop lives on ::before (a sibling of children, not their parent)
     so nested popovers like AddToPlaylistMenu and .vol-pop keep working
     backdrop-filter over the page behind the capsule. */
  .capsule::before {
    content: "";
    position: absolute;
    inset: 0;
    z-index: 0;
    border-radius: inherit;
    pointer-events: none;
    background-image: var(--glass-capsule-sheen), var(--glass-capsule);
    border: 1px solid rgba(220, 240, 255, 0.26);
    backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    -webkit-backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    box-shadow:
      0 18px 44px rgba(0, 10, 24, 0.52),
      inset 0 1px 0 rgba(255, 255, 255, 0.3);
  }

  /* Specular top hairline */
  .capsule::after {
    content: "";
    position: absolute;
    top: 0;
    left: 14%;
    right: 14%;
    z-index: 1;
    height: 1px;
    pointer-events: none;
    background: linear-gradient(90deg, transparent, rgba(255, 255, 255, 0.44), transparent);
  }

  .left-hit {
    -webkit-appearance: none;
    appearance: none;
    position: relative;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    padding: 4px;
    border: none;
    border-radius: 9999px;
    background: transparent;
    text-align: left;
  }

  .artwork {
    position: relative;
    width: 44px;
    height: 44px;
    border-radius: 50%;
    flex-shrink: 0;
    overflow: hidden;
    background: rgba(255, 255, 255, 0.08);
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.18);
    transition: transform var(--duration-fast) var(--ease-liquid);
  }

  .left-hit:hover .artwork {
    transform: scale(1.05);
  }

  .art-in {
    position: absolute;
    inset: 0;
    animation: art-in 360ms var(--ease-liquid) both;
  }

  .art-fallback {
    display: grid;
    place-items: center;
    width: 100%;
    height: 100%;
    color: var(--color-text-secondary);
  }

  @keyframes art-in {
    from {
      opacity: 0;
      transform: scale(1.08);
    }
  }

  .meta {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .title,
  .subtitle {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .title {
    font-size: 13px;
    font-weight: 600;
    line-height: 1.3;
    color: var(--color-text-primary);
  }

  .subtitle {
    font-size: 11px;
    line-height: 1.3;
    color: var(--color-text-secondary);
  }

  .subtitle.error {
    color: #ffd2cb;
  }

  /* Center controls + hairline progress */
  .center {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 3px;
    min-width: 0;
  }

  .transport {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .icon-btn {
    -webkit-appearance: none;
    appearance: none;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border: 1px solid transparent;
    border-radius: 50%;
    background: transparent;
    color: var(--color-text-secondary);
    transition:
      background-color var(--duration-fast) ease,
      border-color var(--duration-fast) ease,
      color var(--duration-fast) ease,
      transform var(--duration-fast) var(--ease-liquid);
  }

  .icon-btn:not(:disabled):hover {
    background: rgba(210, 235, 255, 0.16);
    border-color: rgba(142, 208, 255, 0.3);
    color: var(--color-text-primary);
    transform: translateY(-1px);
  }

  .icon-btn:not(:disabled):active {
    transform: scale(0.94);
  }

  .icon-btn:focus-visible {
    outline: 2px solid var(--color-accent);
    outline-offset: 2px;
  }

  .icon-btn:disabled {
    opacity: 0.35;
  }

  .icon-btn.active {
    color: var(--color-sky);
  }

  .icon-btn.smart {
    color: var(--color-sky-strong);
    background: rgba(56, 189, 248, 0.16);
  }

  .icon-btn.liked {
    color: var(--color-sky-strong);
  }

  .icon-btn.liked:hover {
    color: var(--color-sky);
  }

  .play-btn {
    -webkit-appearance: none;
    appearance: none;
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border: none;
    border-radius: 50%;
    background: var(--color-accent);
    color: var(--color-accent-ink);
    box-shadow: 0 4px 14px rgba(0, 8, 20, 0.38);
    transition:
      transform var(--duration-fast) var(--ease-liquid),
      opacity var(--duration-fast) ease;
  }

  .play-btn:not(:disabled):hover {
    transform: scale(1.06);
  }

  .play-btn:not(:disabled):active {
    transform: scale(0.94);
  }

  .play-btn:disabled {
    opacity: 0.5;
  }

  .seek-row {
    display: flex;
    align-items: center;
    gap: 7px;
    width: 100%;
  }

  .time {
    width: 34px;
    flex-shrink: 0;
    font-size: 11.5px;
    font-weight: 500;
    color: var(--color-text-secondary);
    font-variant-numeric: tabular-nums;
    text-align: center;
  }

  /* Right tools */
  .right {
    position: relative;
    z-index: 2;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 4px;
    min-width: 0;
  }

  .volume {
    position: relative;
    display: flex;
    align-items: center;
    gap: 4px;
  }

  /* Sound bar overlay: glass pill floating flush to the left of the volume icon
     with an invisible hover bridge so moving the pointer never drops hover. */
  .vol-pop {
    position: absolute;
    z-index: 5;
    right: calc(100% + 4px);
    top: 50%;
    display: flex;
    align-items: center;
    width: 170px;
    height: 40px;
    padding: 0 12px;
    border-radius: 9999px;
    border: var(--glass-frost-border);
    background: rgba(14, 34, 56, 0.88);
    backdrop-filter: var(--glass-frost-blur);
    -webkit-backdrop-filter: var(--glass-frost-blur);
    box-shadow: var(--glass-frost-shadow);
    opacity: 0;
    pointer-events: none;
    transform: translateY(-40%) scale(0.96);
    transition:
      opacity 150ms var(--ease-out),
      transform 150ms var(--ease-out);
  }

  .vol-pop::after {
    content: "";
    position: absolute;
    left: 100%;
    top: 0;
    bottom: 0;
    width: 12px;
  }

  .volume:hover .vol-pop,
  .volume:focus-within .vol-pop {
    opacity: 1;
    pointer-events: auto;
    transform: translateY(-50%) scale(1);
  }

  .vol-pop .vol-slider {
    flex: 1;
    width: auto;
  }

  input[type="range"] {
    -webkit-appearance: none;
    appearance: none;
    height: 14px;
    margin: 0;
    background: transparent;
    cursor: pointer;
    flex: 1;
    min-width: 0;
  }

  input[type="range"]::-webkit-slider-runnable-track {
    height: 4px;
    border-radius: 9999px;
    background: linear-gradient(
      to right,
      var(--color-accent) var(--fill, 0%),
      rgba(242, 248, 255, 0.22) var(--fill, 0%)
    );
  }

  input[type="range"]::-webkit-slider-thumb {
    -webkit-appearance: none;
    appearance: none;
    width: 11px;
    height: 11px;
    margin-top: -3.5px;
    border: none;
    border-radius: 50%;
    background: var(--color-accent);
    box-shadow: 0 1px 6px rgba(0, 8, 20, 0.45);
    opacity: 0;
    transition: opacity var(--duration-fast) ease;
  }

  input[type="range"]:hover::-webkit-slider-thumb,
  input[type="range"]:focus-visible::-webkit-slider-thumb,
  input[type="range"]:active::-webkit-slider-thumb {
    opacity: 1;
  }

  /* Responsive Compact mode inside narrow floating windows (< 620px main column) */
  @container (max-width: 620px) {
    .capsule {
      grid-template-columns: minmax(0, 1fr) auto auto;
      max-width: 480px;
      height: 52px;
      gap: 8px;
    }

    .seek-row,
    .hide-compact {
      display: none;
    }

    .artwork {
      width: 40px;
      height: 40px;
    }
  }

  @media (max-width: 960px) {
  }

  @media (prefers-reduced-motion: reduce) {
    .pill-anchor,
    .icon-btn,
    .play-btn,
    .artwork,
    .art-in,
    .vol-pop {
      animation: none !important;
      transition-duration: 0.01ms !important;
    }
    .icon-btn:hover,
    .play-btn:hover,
    .left-hit:hover .artwork {
      transform: none !important;
    }
  }
</style>
