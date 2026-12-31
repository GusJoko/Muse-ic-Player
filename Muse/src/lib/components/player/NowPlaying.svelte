<script lang="ts">
  import { onMount, tick } from "svelte";
  import { cubicOut } from "svelte/easing";
  import { fade, fly } from "svelte/transition";
  import { goto } from "$app/navigation";
  import { getCurrentWindow } from "@tauri-apps/api/window";

  import LyricsView from "$lib/components/lyrics/LyricsView.svelte";
  import TrackContextMenu from "$lib/components/player/TrackContextMenu.svelte";
  import Icon from "$lib/components/ui/Icon.svelte";
  import TrackArtwork from "$lib/components/ui/TrackArtwork.svelte";
  import {
    artworkFallback,
    formatBitrate,
    formatDuration,
    formatSampleRate,
    formatTime,
    sizedThumbUrl,
  } from "$lib/format";
  import { search } from "$lib/services/tauri/innertube";
  import {
    clearQueue,
    jumpToQueue,
    moveQueueItem,
    nextTrack,
    pausePlayback,
    previousTrack,
    removeQueueItem,
    resumePlayback,
    seekPlayback,
    setRepeat,
    setShuffle,
    setSmartShuffle,
    setVolume,
  } from "$lib/services/tauri/playback";
  import { artworkUrl } from "$lib/stores/artwork.svelte";
  import { favorites, toggleFavorite } from "$lib/stores/favorites.svelte";
  import { library } from "$lib/stores/library.svelte";
  import {
    adjustLyricsOffset,
    lyrics,
    lyricsOffsetMs,
    lyricsSettings,
    resetLyricsOffset,
    setLyricsAssistMode,
  } from "$lib/stores/lyrics.svelte";
  import type { LyricsAssistMode } from "$lib/services/tauri/lyrics";
  import { playback, runPlaybackCommand } from "$lib/stores/playback.svelte";
  import { loadProviders, providersStore } from "$lib/stores/providers.svelte";
  import type { Track } from "$lib/types/library";

  let { open, onclose }: { open: boolean; onclose: () => void } = $props();

  const ASSIST_OPTIONS: { id: LyricsAssistMode; label: string }[] = [
    { id: "off", label: "Original" },
    { id: "romaji", label: "Romaji" },
    { id: "id", label: "ID" },
    { id: "en", label: "EN" },
  ];

  type NowPlayingMode = "artwork" | "lyrics" | "queue";
  let mode = $state<NowPlayingMode>("artwork");
  let timingOpen = $state(false);
  let translateOpen = $state(false);
  let isFullscreen = $state(false);
  let dragIndex = $state<number | null>(null);
  let dropIndex = $state<number | null>(null);

  let sectionEl = $state<HTMLElement | null>(null);
  let playerCardEl = $state<HTMLDivElement | null>(null);
  let rightDockEl = $state<HTMLDivElement | null>(null);
  let navigatingArtist = $state(false);
  let morphing = $state(false);
  let morphTimer: ReturnType<typeof setTimeout> | null = null;
  let flipTimer: ReturnType<typeof setTimeout> | null = null;
  let flipRaf = 0;

  /** Measure mini-bar thumbnail + hero cover once; feed results to CSS vars. */
  function measure(): void {
    const sec = sectionEl;
    if (!sec) return;
    const thumb = document.querySelector<HTMLElement>(".capsule .artwork");
    const hero = sec.querySelector<HTMLElement>(".artwork-hero");
    if (!thumb || !hero) return;
    const s = sec.getBoundingClientRect();
    const t = thumb.getBoundingClientRect();
    const h = hero.getBoundingClientRect();
    if (t.width === 0 || h.width === 0) return;
    const st = sec.style;
    st.setProperty("--np-clip-top", `${t.top - s.top}px`);
    st.setProperty("--np-clip-right", `${s.right - t.right}px`);
    st.setProperty("--np-clip-bottom", `${s.bottom - t.bottom}px`);
    st.setProperty("--np-clip-left", `${t.left - s.left}px`);
    st.setProperty("--cover-dx", `${t.left - h.left}px`);
    st.setProperty("--cover-dy", `${t.top - h.top}px`);
    st.setProperty("--cover-scale", `${t.width / h.width}`);
  }

  /** Flag the morphing window so expensive blur can be dropped mid-flight. */
  function startMorph(): void {
    measure();
    morphing = true;
    if (morphTimer) clearTimeout(morphTimer);
    morphTimer = setTimeout(() => {
      morphing = false;
      morphTimer = null;
    }, 520);
  }

  $effect(() => {
    void open;
    startMorph();
    if (!open) {
      timingOpen = false;
      translateOpen = false;
    }
  });

  $effect(() => {
    if (!timingOpen && !translateOpen) return;
    const onPointerDown = (e: PointerEvent) => {
      if (rightDockEl && !rightDockEl.contains(e.target as Node)) {
        timingOpen = false;
        translateOpen = false;
      }
    };
    window.addEventListener("pointerdown", onPointerDown);
    return () => window.removeEventListener("pointerdown", onPointerDown);
  });

  let reduced = $state(false);
  let reduceBlur = $state(false);
  onMount(() => {
    const mq = window.matchMedia("(prefers-reduced-motion: reduce)");
    reduced = mq.matches;
    const onMotion = (e: MediaQueryListEvent) => (reduced = e.matches);
    mq.addEventListener("change", onMotion);

    const onResize = () => measure();
    window.addEventListener("resize", onResize);

    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (timingOpen || translateOpen) {
          timingOpen = false;
          translateOpen = false;
        } else {
          onclose();
        }
      }
    };
    window.addEventListener("keydown", onKey);

    return () => {
      if (morphTimer) clearTimeout(morphTimer);
      if (flipTimer) clearTimeout(flipTimer);
      if (flipRaf) cancelAnimationFrame(flipRaf);
      mq.removeEventListener("change", onMotion);
      window.removeEventListener("resize", onResize);
      window.removeEventListener("keydown", onKey);
    };
  });

  $effect(() => {
    reduceBlur = document.documentElement.getAttribute("data-reduce-blur") === "true";
  });

  const d = (ms: number) => (reduced ? 0 : ms);

  const current = $derived(playback.state);
  const item = $derived(current.queueIndex !== null ? (current.queue[current.queueIndex] ?? null) : null);
  const track = $derived<Track | null>(
    current.trackId !== null ? (library.tracks.find((row) => row.id === current.trackId) ?? null) : null,
  );
  const url = $derived(item?.thumbnailUrl ?? artworkUrl(track?.artworkId ?? null));
  const ambientThumbUrl = $derived(
    sizedThumbUrl(item?.thumbnailUrl ?? null, 160) ?? artworkUrl(track?.artworkId ?? null),
  );
  let heroSrc = $state<string | null>(null);
  let heroArtFailed = $state(false);
  const heroIsYtLetterboxed = $derived(
    Boolean(heroSrc && /i\.ytimg\.com\/vi\/[^/]+\/(sd|hq)default\.jpg/i.test(heroSrc)),
  );
  $effect(() => {
    heroSrc = url;
    heroArtFailed = false;
  });
  const isActive = $derived(current.status === "playing" || current.status === "paused");
  const isPlaying = $derived(current.status === "playing");

  let dragPositionMs = $state<number | null>(null);
  const position = $derived(dragPositionMs ?? current.positionMs);
  const seekPct = $derived(
    current.durationMs > 0 ? Math.min(100, Math.max(0, (position / current.durationMs) * 100)) : 0,
  );

  const title = $derived(item?.title ?? track?.title ?? "Nothing playing");
  const artistName = $derived(item?.artist ?? track?.artist ?? null);
  const albumName = $derived(item?.album ?? track?.album ?? null);
  const artistAlbum = $derived(
    [artistName, albumName].filter(Boolean).join(" • ") || "Unknown artist",
  );
  const audioSpec = $derived(
    [
      current.codec ? current.codec.toUpperCase() : track?.extension?.toUpperCase() ?? null,
      formatSampleRate(current.sampleRate ?? track?.sampleRate) || null,
      formatBitrate(current.bitrate) || (track?.bitrateKbps ? `${track.bitrateKbps} kbps` : null),
    ]
      .filter(Boolean)
      .join(" · "),
  );

  const isFav = $derived(current.trackId !== null && favorites.ids.has(current.trackId));
  const offsetMs = $derived(lyricsOffsetMs(lyrics.doc?.trackId ?? current.trackId));
  const isSplit = $derived(current.trackId !== null && (mode === "lyrics" || mode === "queue"));

  const trackById = $derived.by(() => {
    const map = new Map<number, Track>();
    for (const row of library.tracks) map.set(row.id, row);
    return map;
  });

  const queueRows = $derived(
    current.queue.map((qItem, index) => ({
      qItem,
      index,
      meta: trackById.get(qItem.id) ?? null,
      isCurrent: index === current.queueIndex,
    })),
  );
  const totalQueueMs = $derived(current.queue.reduce((sum, q) => sum + (q.durationMs ?? 0), 0));

  let dragVolume = $state<number | null>(null);
  let restoreVolume = 0.72;
  const volume = $derived(dragVolume ?? current.volume);
  const muted = $derived(volume <= 0.001);

  function resetCardFlip(): void {
    if (flipTimer) {
      clearTimeout(flipTimer);
      flipTimer = null;
    }
    if (flipRaf) {
      cancelAnimationFrame(flipRaf);
      flipRaf = 0;
    }
    if (playerCardEl) {
      playerCardEl.style.transition = "";
      playerCardEl.style.transform = "";
      playerCardEl.style.transformOrigin = "";
      playerCardEl.style.willChange = "";
    }
  }

  /** Silky FLIP glide for `.player-card` when transitioning Artwork Focus ↔ Lyrics ↔ Queue. */
  async function toggleMode(nextMode: "lyrics" | "queue"): Promise<void> {
    const targetMode: NowPlayingMode = mode === nextMode ? "artwork" : nextMode;
    const card = playerCardEl;
    if (!card || !open || reduced) {
      mode = targetMode;
      return;
    }

    resetCardFlip();
    const before = card.getBoundingClientRect();
    mode = targetMode;
    await tick();

    const after = card.getBoundingClientRect();
    const dx = before.left - after.left;
    const dy = before.top - after.top;
    const sx = after.width > 0 ? before.width / after.width : 1;
    const sy = after.height > 0 ? before.height / after.height : 1;
    const moved =
      Math.abs(dx) > 0.5 ||
      Math.abs(dy) > 0.5 ||
      Math.abs(sx - 1) > 0.005 ||
      Math.abs(sy - 1) > 0.005;

    if (!moved) {
      measure();
      return;
    }

    card.style.willChange = "transform";
    card.style.transformOrigin = "top left";
    card.style.transition = "none";
    card.style.transform = `translate3d(${dx}px, ${dy}px, 0) scale(${sx}, ${sy})`;
    // Commit inverted start frame before enabling transition.
    void card.offsetWidth;

    flipRaf = requestAnimationFrame(() => {
      flipRaf = 0;
      if (!playerCardEl) return;
      playerCardEl.style.transition = "transform 420ms var(--ease-liquid)";
      playerCardEl.style.transform = "translate3d(0, 0, 0) scale(1, 1)";
    });

    flipTimer = setTimeout(() => {
      resetCardFlip();
      measure();
    }, 440);
  }

  function formatOffset(ms: number): string {
    if (ms === 0) return "0 ms";
    return `${ms > 0 ? "+" : "−"}${Math.abs(ms)} ms`;
  }

  function toggleFullscreen(): void {
    void getCurrentWindow()
      .isFullscreen()
      .then((full) => getCurrentWindow().setFullscreen(!full))
      .then(() => getCurrentWindow().isFullscreen())
      .then((full) => (isFullscreen = full))
      .catch(() => {});
  }

  function togglePlay(): void {
    void runPlaybackCommand(() => (isPlaying ? pausePlayback() : resumePlayback()));
  }

  function cycleRepeat(): void {
    const order = { off: "all", all: "one", one: "off" } as const;
    void runPlaybackCommand(() => setRepeat(order[current.repeatMode]));
  }

  function commitSeek(ms: number): void {
    dragPositionMs = null;
    if (isActive) void runPlaybackCommand(() => seekPlayback(ms));
  }

  function commitVolume(next: number): void {
    dragVolume = null;
    if (next > 0.001) restoreVolume = next;
    void runPlaybackCommand(() => setVolume(next));
  }

  function toggleMute(): void {
    void runPlaybackCommand(() => setVolume(muted ? restoreVolume : 0));
  }

  function toggleFav(): void {
    if (current.trackId !== null) void toggleFavorite(current.trackId);
  }

  function handleQueueMove(from: number, to: number): void {
    if (from === to || to < 0 || to >= current.queue.length) return;
    void runPlaybackCommand(() => moveQueueItem(from, to));
  }

  async function handleOpenArtist(): Promise<void> {
    const name = artistName?.trim();
    if (!name || navigatingArtist) return;
    navigatingArtist = true;
    try {
      const normalized = name.toLowerCase();
      const localArtist = library.artists.find((a) => a.name.trim().toLowerCase() === normalized);
      if (localArtist) {
        onclose();
        void goto(`/artists/${localArtist.id}`);
        return;
      }

      if (providersStore.catalog.length === 0) {
        try {
          await loadProviders();
        } catch {
          // Provider check failed; fall through to search route
        }
      }

      if (providersStore.configs["youtube-music"]?.enabled) {
        try {
          const res = await search(name);
          const id = res.artists[0]?.id;
          if (id) {
            onclose();
            void goto(`/streaming/artist/${encodeURIComponent(id)}`);
            return;
          }
        } catch {
          // InnerTube search failed; fall through to search route
        }
      }

      onclose();
      void goto(`/search?q=${encodeURIComponent(name)}`);
    } finally {
      navigatingArtist = false;
    }
  }

  /**
   * Paints a crisp 1:1 48×48 ambient canvas once per track change (~9 KB VRAM).
   * Combined with `object-fit: cover` and a soft blur, the artwork silhouette stays
   * naturally proportioned (never stretched wide) without over-saturating into flat color.
   */
  function paintAmbient(src: string | null) {
    return (canvas: HTMLCanvasElement) => {
      let disposed = false;
      const ctx = canvas.getContext("2d");
      if (!ctx) return;
      ctx.clearRect(0, 0, canvas.width, canvas.height);
      if (!src) return;
      const img = new Image();
      img.referrerPolicy = "no-referrer";
      img.decoding = "async";
      img.onload = () => {
        if (disposed || img.naturalWidth === 0 || img.naturalHeight === 0) return;
        const side = Math.min(img.naturalWidth, img.naturalHeight);
        const sx = (img.naturalWidth - side) / 2;
        const sy = (img.naturalHeight - side) / 2;
        ctx.imageSmoothingEnabled = true;
        ctx.imageSmoothingQuality = "medium";
        ctx.clearRect(0, 0, canvas.width, canvas.height);
        ctx.drawImage(img, sx, sy, side, side, 0, 0, canvas.width, canvas.height);
      };
      img.src = src;
      return () => {
        disposed = true;
      };
    };
  }
</script>

<section
  bind:this={sectionEl}
  class={{ "now-playing": true, open, morphing }}
  inert={!open}
  aria-label="Now Playing"
>
  <!-- Blue Liquid Glass ambient backdrop: mounted only while open/morphing so closed state
       releases heavy blurred GPU/compositor surfaces from RAM/VRAM. -->
  {#if open || morphing}
    <div class="ambient-wrap" aria-hidden="true">
      {#key current.trackId}
        {#if ambientThumbUrl}
          <canvas
            width="48"
            height="48"
            {@attach paintAmbient(ambientThumbUrl)}
            class={{ "ambient-layer": true, "no-blend": reduceBlur }}
            in:fade={{ duration: d(500), easing: cubicOut }}
            out:fade={{ duration: d(360), easing: cubicOut }}
          ></canvas>
        {/if}
      {/key}
      <div class="vignette"></div>
    </div>
  {/if}

  <div class="shell">
    <!-- Top chrome: collapse (left), grab pill (center), fullscreen (right) -->
    <header class="topbar">
      <button
        type="button"
        class="chrome-pill"
        aria-label="Collapse now playing"
        title="Collapse (Esc)"
        onclick={onclose}
      >
        <Icon name="chevron-down" size={18} />
      </button>

      <span class="grab-pill" aria-hidden="true"></span>

      <button
        type="button"
        class="chrome-pill"
        aria-label={isFullscreen ? "Exit fullscreen" : "Fullscreen"}
        title={isFullscreen ? "Exit fullscreen" : "Fullscreen"}
        onclick={toggleFullscreen}
      >
        <Icon name="fullscreen" size={16} />
      </button>
    </header>

    <!-- Main stage: Artwork Focus (centered) or Split (Lyrics / Queue) -->
    <div class={{ "stage-grid": true, split: isSplit }}>
      <div class="player-card" bind:this={playerCardEl}>
        <div class="artwork-hero">
          {#if heroSrc && !heroArtFailed}
            <img
              src={heroSrc}
              alt={title}
              decoding="async"
              referrerpolicy="no-referrer"
              class={{ "yt-crop": heroIsYtLetterboxed }}
              onerror={(e) => {
                const img = e.currentTarget as HTMLImageElement;
                const fallback = artworkFallback(img.src);
                if (fallback) heroSrc = fallback;
                else heroArtFailed = true;
              }}
            />
          {:else}
            <div class="artwork-placeholder">
              <Icon name="music" size={44} />
              <span>Play something from your library</span>
            </div>
          {/if}
        </div>

        <div class="meta-row">
          <div class="meta">
            <h1 {title}>{title}</h1>
            {#if item || track}
              <div class="artist-line" title={artistAlbum}>
                {#if artistName}
                  <button
                    type="button"
                    class="artist-btn"
                    disabled={navigatingArtist}
                    onclick={() => void handleOpenArtist()}
                  >
                    {artistName}
                  </button>
                {:else}
                  <span class="artist-fallback">Unknown artist</span>
                {/if}
                {#if albumName}
                  <span class="artist-sep" aria-hidden="true">•</span>
                  <span class="album-text">{albumName}</span>
                {/if}
              </div>
            {/if}
            {#if audioSpec}
              <p class="spec">{audioSpec}</p>
            {/if}
          </div>

          {#if current.trackId !== null}
            <div class="meta-actions">
              <button
                type="button"
                class={{ "meta-btn": true, "fav-active": isFav }}
                aria-label={isFav ? "Remove from Liked Songs" : "Add to Liked Songs"}
                aria-pressed={isFav}
                title={isFav ? "Remove from Liked Songs" : "Add to Liked Songs"}
                onclick={toggleFav}
              >
                <Icon name={isFav ? "heart-filled" : "heart"} size={17} />
              </button>
              <TrackContextMenu
                track={{
                  localTrackId: current.trackId > 0 ? current.trackId : null,
                  title,
                  artist: artistName,
                  album: albumName,
                  durationMs: current.durationMs || null,
                  formatLabel: audioSpec || null,
                }}
                onnavigate={onclose}
              />
            </div>
          {/if}
        </div>

        {#if current.trackId !== null}
          <div class="controls">
            <div class="seek-wrap">
              <input
                type="range"
                class="np-range"
                min="0"
                max={Math.max(current.durationMs, 1)}
                step="250"
                value={position}
                aria-label="Seek"
                disabled={!isActive || current.durationMs === 0}
                style:--fill={`${seekPct}%`}
                oninput={(e) => (dragPositionMs = e.currentTarget.valueAsNumber)}
                onchange={(e) => commitSeek(e.currentTarget.valueAsNumber)}
              />
              <div class="time-row">
                <span>{formatTime(position)}</span>
                <span>-{formatTime(Math.max(0, current.durationMs - position))}</span>
              </div>
            </div>

            <!-- Shuffle & Repeat stay right in the playback row -->
            <div class="transport-row">
              <button
                type="button"
                class={{ "ctrl-btn": true, active: current.shuffle, smart: current.smartShuffle }}
                aria-label={current.smartShuffle
                  ? "Smart Shuffle on"
                  : current.shuffle
                    ? "Shuffle on"
                    : "Shuffle off"}
                aria-pressed={current.shuffle}
                title={current.smartShuffle
                  ? "Smart Shuffle on (adds taste-matched songs) — click to turn off"
                  : current.shuffle
                    ? "Shuffle on — click for Smart Shuffle"
                    : "Shuffle off — click to shuffle"}
                onclick={() => {
                  if (!current.shuffle) {
                    void runPlaybackCommand(() => setShuffle(true));
                  } else if (!current.smartShuffle) {
                    void runPlaybackCommand(() => setSmartShuffle(true));
                  } else {
                    void runPlaybackCommand(() => setShuffle(false));
                  }
                }}
              >
                <Icon name={current.smartShuffle ? "shuffle-smart" : "shuffle"} size={17} />
              </button>

              <button
                type="button"
                class="ctrl-btn"
                aria-label="Previous track"
                disabled={!isActive && current.queue.length === 0}
                onclick={() => void runPlaybackCommand(previousTrack)}
              >
                <Icon name="previous" size={21} />
              </button>

              <button
                type="button"
                class="play-hero"
                aria-label={isPlaying ? "Pause" : "Play"}
                disabled={!isActive}
                onclick={togglePlay}
              >
                <Icon name={isPlaying ? "pause" : "play"} size={22} />
              </button>

              <button
                type="button"
                class="ctrl-btn"
                aria-label="Next track"
                disabled={!isActive && current.queue.length === 0}
                onclick={() => void runPlaybackCommand(nextTrack)}
              >
                <Icon name="next" size={21} />
              </button>

              <button
                type="button"
                class={{ "ctrl-btn": true, active: current.repeatMode !== "off" }}
                aria-label={`Repeat: ${current.repeatMode}`}
                aria-pressed={current.repeatMode !== "off"}
                title={`Repeat: ${current.repeatMode}`}
                onclick={cycleRepeat}
              >
                <Icon name={current.repeatMode === "one" ? "repeat-one" : "repeat"} size={17} />
              </button>
            </div>
          </div>
        {/if}
      </div>

      <!-- Right split column: Lyrics OR Queue (unmounted when closed so LyricsView never leaks 60fps rAF) -->
      {#if open && mode === "lyrics" && current.trackId !== null}
        <div
          class="right-col lyrics-col"
          in:fly={{ x: 28, duration: d(360), delay: d(60), easing: cubicOut }}
        >
          <LyricsView {reduceBlur} {reduced} hideOffset />
        </div>
      {:else if open && mode === "queue" && current.trackId !== null}
        <div
          class="right-col queue-card"
          aria-label="Queue"
          in:fly={{ x: 28, duration: d(360), delay: d(60), easing: cubicOut }}
        >
          <header class="q-head">
            <div>
              <h2>Queue</h2>
              <p>
                {current.queue.length} {current.queue.length === 1 ? "song" : "songs"}
                {#if totalQueueMs > 0} · {formatDuration(totalQueueMs)}{/if}
              </p>
            </div>
            <button
              type="button"
              class="q-clear"
              disabled={current.queue.length === 0}
              onclick={() => void runPlaybackCommand(clearQueue)}
            >
              Clear
            </button>
          </header>

          {#if queueRows.length === 0}
            <p class="q-empty">Your queue is empty.</p>
          {:else}
            <ol class="q-list">
              {#each queueRows as row (`${row.qItem.id}-${row.index}`)}
                <li
                  class={{
                    "q-row": true,
                    current: row.isCurrent,
                    dragging: dragIndex === row.index,
                    "drop-before": dropIndex === row.index && dragIndex !== null && dragIndex > row.index,
                    "drop-after": dropIndex === row.index && dragIndex !== null && dragIndex < row.index,
                  }}
                  draggable="true"
                  ondragstart={(e) => {
                    dragIndex = row.index;
                    e.dataTransfer?.setData("text/plain", String(row.index));
                  }}
                  ondragover={(e) => {
                    if (dragIndex === null || dragIndex === row.index) return;
                    e.preventDefault();
                    dropIndex = row.index;
                  }}
                  ondrop={(e) => {
                    e.preventDefault();
                    const from = dragIndex;
                    dragIndex = null;
                    dropIndex = null;
                    if (from !== null && from !== row.index) handleQueueMove(from, row.index);
                  }}
                  ondragend={() => {
                    dragIndex = null;
                    dropIndex = null;
                  }}
                >
                  <span class="q-grip" aria-hidden="true"><Icon name="grip" size={14} /></span>
                  <button
                    type="button"
                    class="q-hit"
                    onclick={() => void runPlaybackCommand(() => jumpToQueue(row.index))}
                  >
                    <span class="q-art">
                      {#if row.meta || row.qItem.thumbnailUrl}
                        <TrackArtwork track={row.meta} thumbnailUrl={row.qItem.thumbnailUrl} />
                      {:else}
                        <Icon name="music" size={14} />
                      {/if}
                    </span>
                    <span class="q-copy">
                      <strong>{row.qItem.title}</strong>
                      <small>{row.qItem.artist ?? "Unknown artist"}</small>
                    </span>
                    <span class="q-dur">{formatTime(row.qItem.durationMs ?? 0)}</span>
                  </button>
                  <button
                    type="button"
                    class="q-rm"
                    aria-label={`Remove ${row.qItem.title}`}
                    onclick={() => void runPlaybackCommand(() => removeQueueItem(row.index))}
                  >
                    <Icon name="x" size={14} />
                  </button>
                </li>
              {/each}
            </ol>
          {/if}
        </div>
      {/if}
    </div>

    <!-- Bottom corner docks: Left = Lyrics & Queue modes; Right = Lyric Timing & Volume -->
    <footer class="bottom-docks">
      <div class="dock mode-dock" role="group" aria-label="View modes">
        <button
          type="button"
          class={{ "dock-btn": true, active: mode === "lyrics" }}
          aria-label="Toggle lyrics mode"
          aria-pressed={mode === "lyrics"}
          title="Lyrics"
          disabled={current.trackId === null}
          onclick={() => void toggleMode("lyrics")}
        >
          <Icon name="lyrics" size={16} />
        </button>
        <button
          type="button"
          class={{ "dock-btn": true, active: mode === "queue" }}
          aria-label="Toggle queue mode"
          aria-pressed={mode === "queue"}
          title="Queue"
          disabled={current.trackId === null}
          onclick={() => void toggleMode("queue")}
        >
          <Icon name="queue" size={16} />
        </button>
      </div>

      <div class="right-dock-wrap" bind:this={rightDockEl}>
        {#if translateOpen}
          <div class="timing-popover assist-popover" role="group" aria-label="Lyrics romanization and translation">
            {#each ASSIST_OPTIONS as opt (opt.id)}
              <button
                type="button"
                class={{ "assist-opt": true, active: lyricsSettings.assistMode === opt.id }}
                onclick={() => {
                  setLyricsAssistMode(opt.id);
                  translateOpen = false;
                }}
              >
                {opt.label}
              </button>
            {/each}
          </div>
        {:else if timingOpen}
          <div class="timing-popover" role="group" aria-label="Lyrics timing offset">
            {#if lyrics.doc?.status === "synced"}
              <button
                type="button"
                class="off-btn"
                title="Delay lyrics by 1s (slower)"
                onclick={() => adjustLyricsOffset(-1000)}
              >−1s</button>
              <button
                type="button"
                class="off-btn"
                title="Delay lyrics by 0.25s"
                onclick={() => adjustLyricsOffset(-250)}
              >−.25s</button>
              <button
                type="button"
                class={{ "off-val": true, adjusted: offsetMs !== 0 }}
                title="Reset lyrics timing offset"
                onclick={() => resetLyricsOffset()}
              >
                {formatOffset(offsetMs)}
              </button>
              <button
                type="button"
                class="off-btn"
                title="Advance lyrics by 0.25s"
                onclick={() => adjustLyricsOffset(250)}
              >+.25s</button>
              <button
                type="button"
                class="off-btn"
                title="Advance lyrics by 1s (faster)"
                onclick={() => adjustLyricsOffset(1000)}
              >+1s</button>
            {:else}
              <span class="off-val">Lyrics not synced</span>
            {/if}
          </div>
        {/if}

        <div class="dock utility-dock" role="group" aria-label="Lyrics options and volume">
          <button
            type="button"
            class={{
              "dock-icon": true,
              active: translateOpen,
              tinted: !translateOpen && lyricsSettings.assistMode !== "off",
            }}
            aria-label="Lyrics romanization and translation"
            aria-expanded={translateOpen}
            title={lyrics.assistLoading ? "Translating lyrics…" : "Lyrics translation / Romaji"}
            onclick={() => {
              timingOpen = false;
              translateOpen = !translateOpen;
            }}
          >
            <Icon name="languages" size={16} />
          </button>

          <span class="dock-sep" aria-hidden="true"></span>

          <button
            type="button"
            class={{
              "dock-icon": true,
              active: timingOpen,
              tinted: !timingOpen && offsetMs !== 0,
            }}
            aria-label={`Lyrics timing (${formatOffset(offsetMs)})`}
            aria-expanded={timingOpen}
            title={`Lyrics timing (${formatOffset(offsetMs)})`}
            onclick={() => {
              translateOpen = false;
              timingOpen = !timingOpen;
            }}
          >
            <Icon name="clock" size={16} />
          </button>

          <span class="dock-sep" aria-hidden="true"></span>

          <div
            class="vol-wrap"
            role="group"
            aria-label="Volume"
            onpointerenter={() => {
              timingOpen = false;
              translateOpen = false;
            }}
            onfocusin={() => {
              timingOpen = false;
              translateOpen = false;
            }}
          >
            <button
              type="button"
              class="dock-icon"
              aria-label={muted ? "Unmute" : "Mute"}
              title={muted ? "Unmute" : "Mute"}
              onclick={toggleMute}
            >
              <Icon name={muted ? "volume-muted" : "volume"} size={16} />
            </button>

            <div class="vol-popover" role="group" aria-label="Volume control">
              <input
                type="range"
                class="np-range"
                min="0"
                max="1"
                step="0.01"
                value={volume}
                aria-label="Volume"
                aria-valuetext={`${Math.round(volume * 100)}%`}
                style:--fill={`${Math.round(volume * 100)}%`}
                oninput={(e) => (dragVolume = e.currentTarget.valueAsNumber)}
                onchange={(e) => commitVolume(e.currentTarget.valueAsNumber)}
              />
              <span class="vol-pct">{Math.round(volume * 100)}%</span>
            </div>
          </div>
        </div>
      </div>
    </footer>
  </div>
</section>

<style>
  .now-playing {
    position: absolute;
    inset: 0;
    z-index: 60;
    overflow: hidden;
    background: transparent;
    color: var(--color-text-primary);
    transition:
      clip-path var(--dur-player-close) var(--ease-out),
      opacity var(--dur-player-close) var(--ease-out),
      background-color var(--dur-player-close) linear;
  }

  .now-playing:not(.open) {
    opacity: 1;
    clip-path: inset(
      var(--np-clip-top, 40%) var(--np-clip-right, 8%) var(--np-clip-bottom, 8%)
        var(--np-clip-left, 8%) round 28px
    );
    pointer-events: none;
  }

  /* Drop idle GPU backdrop/compositor surfaces completely once closed & settled. */
  .now-playing:not(.open):not(.morphing) {
    visibility: hidden;
  }

  .now-playing:not(.open):not(.morphing) .player-card::before,
  .now-playing:not(.open):not(.morphing) .chrome-pill,
  .now-playing:not(.open):not(.morphing) .dock {
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
  }

  .now-playing.open {
    opacity: 1;
    background: #081522;
    clip-path: inset(0 0 0 0 round 0);
    transition-duration: 360ms;
  }

  .artwork-hero {
    transition:
      transform 460ms var(--ease-bounce-soft),
      opacity 220ms var(--ease-out),
      visibility 0s linear var(--dur-player-close);
    transform-origin: top left;
    will-change: transform;
  }

  .now-playing:not(.open) .artwork-hero {
    transform: translate(var(--cover-dx, 0px), var(--cover-dy, 0px)) scale(var(--cover-scale, 0.2));
    opacity: 0;
    visibility: hidden;
    transition:
      transform var(--dur-player-close) var(--ease-out),
      opacity var(--dur-player-close) var(--ease-out),
      visibility 0s linear var(--dur-player-close);
  }

  .now-playing.open .artwork-hero {
    transform: translate(0, 0) scale(1);
    opacity: 1;
    visibility: visible;
    transition-delay: 0s;
  }

  .now-playing.morphing .ambient-layer {
    filter: blur(14px) saturate(1.18) brightness(0.8);
  }

  .now-playing:not(.open) .ambient-wrap {
    opacity: 0;
    transition: opacity 80ms var(--ease-out);
  }

  .now-playing:not(.open) .player-card::before {
    opacity: 0;
    transform: scale(0.92) translateY(18px);
    transition:
      opacity 90ms var(--ease-out),
      transform 140ms var(--ease-out);
  }

  .now-playing:not(.open) .topbar,
  .now-playing:not(.open) .meta-row,
  .now-playing:not(.open) .controls,
  .now-playing:not(.open) .right-col,
  .now-playing:not(.open) .bottom-docks {
    opacity: 0;
    transform: translateY(10px);
    transition:
      opacity 80ms var(--ease-out),
      transform 120ms var(--ease-out);
  }

  .now-playing.open .ambient-wrap {
    opacity: 1;
    transition: opacity 260ms var(--ease-out);
  }

  .now-playing.open .player-card::before {
    opacity: 1;
    transform: scale(1) translateY(0);
    transition:
      opacity 320ms var(--ease-out) 90ms,
      transform 420ms var(--ease-liquid) 70ms;
  }

  .now-playing.open .topbar,
  .now-playing.open .meta-row,
  .now-playing.open .controls,
  .now-playing.open .right-col,
  .now-playing.open .bottom-docks {
    opacity: 1;
    transform: none;
    transition:
      opacity 280ms var(--ease-out) 80ms,
      transform 340ms var(--ease-liquid) 70ms;
  }

  .ambient-wrap {
    position: absolute;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
    background:
      radial-gradient(640px 640px at 14% 12%, rgba(31, 111, 174, 0.56), transparent 68%),
      radial-gradient(580px 580px at 88% 34%, rgba(42, 143, 158, 0.44), transparent 68%),
      radial-gradient(660px 520px at 46% 96%, rgba(59, 91, 181, 0.48), transparent 70%),
      #081522;
  }

  /* Soft frosted artwork silhouette: 48x48 canvas with object-fit: cover keeps 1:1 proportions. */
  .ambient-layer {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    object-position: center;
    opacity: 0.68;
    filter: blur(22px) saturate(1.22) brightness(0.86);
    transform: scale(1.1);
  }

  .ambient-layer.no-blend {
    opacity: 0.45;
    filter: blur(16px) saturate(1.15) brightness(0.82);
  }

  .vignette {
    position: absolute;
    inset: 0;
    background: radial-gradient(circle at 50% 45%, transparent 0%, rgba(4, 12, 22, 0.24) 100%);
  }

  .shell {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    height: 100%;
    padding: clamp(12px, 2vh, 20px) 28px clamp(12px, 2.2vh, 22px);
  }

  .topbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-shrink: 0;
  }

  .grab-pill {
    width: 48px;
    height: 4px;
    border-radius: 2px;
    background: rgba(220, 240, 255, 0.34);
  }

  .chrome-pill {
    -webkit-appearance: none;
    appearance: none;
    display: grid;
    place-items: center;
    width: 38px;
    height: 38px;
    border-radius: 50%;
    border: var(--glass-frost-border);
    background: rgba(190, 222, 255, 0.12);
    backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    -webkit-backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.24);
    color: var(--color-text-primary);
    transition:
      background-color var(--duration-fast) ease,
      transform var(--duration-fast) var(--ease-liquid);
  }

  .chrome-pill:hover {
    background: rgba(210, 235, 255, 0.22);
    transform: translateY(-1px);
  }

  .stage-grid {
    position: relative;
    z-index: 1;
    flex: 1;
    min-height: 0;
    max-height: 100%;
    display: grid;
    grid-template-columns: minmax(0, 384px);
    justify-content: center;
    align-items: center;
    gap: clamp(24px, 4.5vw, 60px);
    max-width: 1180px;
    width: 100%;
    margin: 0 auto;
    padding: clamp(6px, 1.2vh, 12px) 0;
    overflow: visible;
  }

  .stage-grid.split {
    grid-template-columns: minmax(270px, 368px) minmax(0, 1fr);
    justify-content: stretch;
  }

  /* Blue Liquid Glass Player Card */
  .player-card {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: clamp(10px, 1.6vh, 14px);
    padding: clamp(14px, 2vh, 20px);
    border-radius: clamp(22px, 2.8vh, 28px);
    min-width: 0;
    max-height: 100%;
  }

  .player-card::before {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: inherit;
    z-index: 0;
    pointer-events: none;
    background: rgba(190, 222, 255, 0.1);
    backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    -webkit-backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    border: var(--lg-border);
    box-shadow:
      0 22px 54px rgba(0, 8, 20, 0.45),
      inset 0 1px 0 rgba(255, 255, 255, 0.26);
  }

  .player-card > * {
    position: relative;
    z-index: 1;
  }

  .artwork-hero {
    aspect-ratio: 1 / 1;
    width: min(100%, clamp(160px, calc(100vh - 365px), 344px));
    margin-inline: auto;
    border-radius: 20px;
    overflow: hidden;
    background: rgba(190, 222, 255, 0.1);
    box-shadow:
      0 18px 42px rgba(0, 8, 20, 0.45),
      inset 0 0 0 1px rgba(255, 255, 255, 0.2);
  }

  .artwork-hero img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .artwork-hero img.yt-crop {
    transform: scale(1.34);
  }

  .artwork-placeholder {
    display: grid;
    place-items: center;
    align-content: center;
    gap: 10px;
    width: 100%;
    height: 100%;
    color: var(--color-text-muted);
  }

  .meta-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    min-width: 0;
  }

  .meta {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    flex: 1;
  }

  .meta h1 {
    font-size: 22px;
    font-weight: 700;
    letter-spacing: -0.02em;
    line-height: 1.2;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meta .artist-line {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    font-size: 13.5px;
    color: var(--color-text-secondary);
  }

  .meta .artist-btn {
    -webkit-appearance: none;
    appearance: none;
    border: none;
    padding: 0;
    margin: 0;
    background: transparent;
    color: var(--color-text-secondary);
    font-size: inherit;
    font-weight: 500;
    text-align: left;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    flex: 0 1 auto;
    min-width: 0;
    max-width: 55%;
    transition: color var(--duration-fast) ease;
  }

  .meta .artist-btn:hover:not(:disabled),
  .meta .artist-btn:focus-visible {
    color: var(--color-sky);
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .meta .artist-btn:disabled {
    opacity: 0.65;
  }

  .meta .artist-fallback,
  .meta .album-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }

  .meta .artist-sep {
    flex-shrink: 0;
    opacity: 0.6;
  }

  .meta .album-text {
    flex: 1 1 0%;
    color: var(--color-text-muted);
  }

  .meta .spec {
    font-size: 11.5px;
    font-weight: 600;
    color: var(--color-sky);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meta-actions {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .meta-btn {
    -webkit-appearance: none;
    appearance: none;
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border-radius: 50%;
    border: 1px solid rgba(220, 240, 255, 0.22);
    background: rgba(190, 222, 255, 0.12);
    color: var(--color-text-primary);
    transition: background-color var(--duration-fast) ease;
  }

  .meta-btn:hover {
    background: rgba(210, 235, 255, 0.22);
  }

  .meta-btn.fav-active {
    color: var(--color-sky-strong);
    border-color: rgba(56, 189, 248, 0.45);
  }

  .controls {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .seek-wrap {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .time-row {
    display: flex;
    justify-content: space-between;
    font-size: 11.5px;
    font-variant-numeric: tabular-nums;
    color: var(--color-text-muted);
  }

  .transport-row {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 18px;
  }

  .ctrl-btn {
    -webkit-appearance: none;
    appearance: none;
    position: relative;
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border: none;
    border-radius: 50%;
    background: transparent;
    color: var(--color-text-secondary);
    transition:
      background-color var(--duration-fast) ease,
      color var(--duration-fast) ease,
      transform var(--duration-fast) var(--ease-liquid);
  }

  .ctrl-btn:hover:not(:disabled) {
    background: rgba(210, 235, 255, 0.14);
    color: var(--color-text-primary);
  }

  .ctrl-btn.active {
    color: var(--color-sky);
  }

  .ctrl-btn.smart {
    color: var(--color-sky-strong);
    background: rgba(56, 189, 248, 0.16);
  }

  .ctrl-btn.active::after {
    content: "";
    position: absolute;
    bottom: 2px;
    width: 4px;
    height: 4px;
    border-radius: 50%;
    background: var(--color-sky);
  }

  .play-hero {
    -webkit-appearance: none;
    appearance: none;
    display: grid;
    place-items: center;
    width: 50px;
    height: 50px;
    border: none;
    border-radius: 50%;
    background: var(--color-accent);
    color: var(--color-accent-ink);
    box-shadow: 0 10px 26px rgba(0, 8, 20, 0.42);
    transition: transform var(--duration-fast) var(--ease-liquid);
  }

  .play-hero:hover:not(:disabled) {
    transform: scale(1.06);
  }

  .play-hero:active:not(:disabled) {
    transform: scale(0.95);
  }

  /* Right split panels */
  .right-col {
    min-width: 0;
    min-height: 0;
    height: min(588px, 100%);
    display: flex;
    flex-direction: column;
  }

  .queue-card {
    padding: 22px;
    border-radius: 28px;
    background: rgba(190, 222, 255, 0.1);
    backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    -webkit-backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    border: var(--lg-border);
    box-shadow: var(--lg-shadow), var(--lg-inset);
    gap: 14px;
  }

  .q-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .q-head h2 {
    font-size: 20px;
    font-weight: 700;
  }

  .q-head p {
    font-size: 12.5px;
    color: var(--color-text-muted);
  }

  .q-clear {
    -webkit-appearance: none;
    appearance: none;
    height: 32px;
    padding: 0 14px;
    border-radius: 16px;
    border: 1px solid rgba(220, 240, 255, 0.22);
    background: rgba(190, 222, 255, 0.12);
    color: var(--color-text-secondary);
    font-size: 12px;
    font-weight: 600;
  }

  .q-clear:hover:not(:disabled) {
    background: rgba(210, 235, 255, 0.22);
    color: var(--color-text-primary);
  }

  .q-list {
    list-style: none;
    margin: 0;
    padding: 0;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 4px;
    scrollbar-width: thin;
    scrollbar-color: rgba(210, 235, 255, 0.2) transparent;
  }

  .q-row {
    position: relative;
    display: grid;
    grid-template-columns: 18px minmax(0, 1fr) 28px;
    align-items: center;
    gap: 6px;
    padding: 4px 6px;
    border-radius: 13px;
    border: 1px solid transparent;
    content-visibility: auto;
    contain-intrinsic-size: auto 56px;
  }

  .q-row:hover {
    background: rgba(210, 235, 255, 0.08);
  }

  .q-row.current {
    background: rgba(210, 235, 255, 0.16);
    border-color: rgba(220, 240, 255, 0.24);
  }

  .q-row.dragging {
    opacity: 0.45;
  }

  .q-row.drop-before::before,
  .q-row.drop-after::after {
    content: "";
    position: absolute;
    left: 8px;
    right: 8px;
    height: 2px;
    background: var(--color-sky);
  }

  .q-row.drop-before::before {
    top: -1px;
  }

  .q-row.drop-after::after {
    bottom: -1px;
  }

  .q-grip {
    display: grid;
    place-items: center;
    color: var(--color-text-muted);
    cursor: grab;
  }

  .q-hit {
    -webkit-appearance: none;
    appearance: none;
    display: grid;
    grid-template-columns: 40px minmax(0, 1fr) auto;
    align-items: center;
    gap: 10px;
    border: none;
    padding: 4px 2px;
    background: transparent;
    color: inherit;
    text-align: left;
    min-width: 0;
  }

  .q-art {
    position: relative;
    width: 40px;
    height: 40px;
    border-radius: 9px;
    overflow: hidden;
    display: grid;
    place-items: center;
    background: rgba(190, 222, 255, 0.12);
    color: var(--color-text-muted);
  }

  .q-copy {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .q-copy strong,
  .q-copy small {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .q-copy strong {
    font-size: 13.5px;
    font-weight: 600;
  }

  .q-copy small,
  .q-dur {
    font-size: 12px;
    color: var(--color-text-muted);
    font-variant-numeric: tabular-nums;
  }

  .q-rm {
    -webkit-appearance: none;
    appearance: none;
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border: none;
    border-radius: 50%;
    background: transparent;
    color: var(--color-text-muted);
  }

  .q-rm:hover {
    background: rgba(255, 255, 255, 0.12);
    color: var(--color-text-primary);
  }

  .q-empty {
    color: var(--color-text-muted);
    font-size: 13px;
    margin: auto;
  }

  /* Bottom corner docks */
  .bottom-docks {
    position: relative;
    z-index: 2;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    flex-shrink: 0;
    padding-top: 8px;
  }

  .dock {
    display: inline-flex;
    align-items: center;
    height: 44px;
    padding: 4px;
    border-radius: 22px;
    background: rgba(190, 222, 255, 0.12);
    backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    -webkit-backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    border: var(--glass-frost-border);
    box-shadow:
      0 10px 28px rgba(0, 8, 20, 0.35),
      inset 0 1px 0 rgba(255, 255, 255, 0.24);
  }

  .mode-dock {
    gap: 4px;
  }

  .dock-btn {
    -webkit-appearance: none;
    appearance: none;
    display: grid;
    place-items: center;
    width: 42px;
    height: 36px;
    border: none;
    border-radius: 18px;
    background: transparent;
    color: var(--color-text-secondary);
    transition:
      background-color var(--duration-fast) ease,
      color var(--duration-fast) ease;
  }

  .dock-btn:hover:not(:disabled) {
    background: rgba(210, 235, 255, 0.14);
    color: var(--color-text-primary);
  }

  .dock-btn.active {
    background: var(--color-accent);
    color: var(--color-accent-ink);
  }

  .dock-btn:disabled {
    opacity: 0.4;
  }

  .right-dock-wrap {
    position: relative;
    display: inline-flex;
    align-items: center;
  }

  .utility-dock {
    gap: 4px;
    padding: 4px 5px;
  }

  .dock-icon {
    -webkit-appearance: none;
    appearance: none;
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border: 1px solid transparent;
    border-radius: 50%;
    background: transparent;
    color: var(--color-text-secondary);
    transition:
      background-color var(--duration-fast) ease,
      border-color var(--duration-fast) ease,
      color var(--duration-fast) ease;
  }

  .dock-icon:hover {
    background: rgba(210, 235, 255, 0.16);
    color: var(--color-text-primary);
  }

  .dock-icon.active {
    background: rgba(210, 235, 255, 0.18);
    border-color: rgba(142, 208, 255, 0.4);
    color: var(--color-sky);
  }

  .dock-sep {
    width: 1px;
    height: 18px;
    background: rgba(220, 240, 255, 0.2);
  }

  .vol-wrap {
    position: relative;
    display: inline-flex;
    align-items: center;
  }

  .vol-popover {
    position: absolute;
    bottom: calc(100% + 10px);
    right: 0;
    z-index: 20;
    display: inline-flex;
    align-items: center;
    gap: 10px;
    height: 40px;
    padding: 0 14px;
    border-radius: 20px;
    background: rgba(14, 34, 56, 0.86);
    backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    -webkit-backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    border: 1px solid rgba(220, 240, 255, 0.28);
    box-shadow:
      0 12px 32px rgba(0, 8, 20, 0.45),
      inset 0 1px 0 rgba(255, 255, 255, 0.26);
    opacity: 0;
    pointer-events: none;
    transform: translateY(6px) scale(0.96);
    transition:
      opacity 160ms var(--ease-out),
      transform 180ms var(--ease-out);
  }

  .vol-popover::after {
    content: "";
    position: absolute;
    left: 0;
    right: 0;
    top: 100%;
    height: 14px;
  }

  .vol-wrap:hover .vol-popover,
  .vol-wrap:focus-within .vol-popover {
    opacity: 1;
    pointer-events: auto;
    transform: translateY(0) scale(1);
  }

  .vol-pct {
    min-width: 34px;
    text-align: right;
    font-size: 11.5px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    color: var(--color-text-secondary);
  }

  .timing-popover {
    position: absolute;
    right: 0;
    bottom: calc(100% + 10px);
    z-index: 20;
    display: inline-flex;
    align-items: center;
    gap: 2px;
    height: 40px;
    padding: 4px 6px;
    border-radius: 20px;
    background: rgba(14, 34, 56, 0.86);
    backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    -webkit-backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    border: 1px solid rgba(220, 240, 255, 0.28);
    box-shadow:
      0 12px 32px rgba(0, 8, 20, 0.45),
      inset 0 1px 0 rgba(255, 255, 255, 0.26);
    white-space: nowrap;
  }

  .off-btn,
  .off-val {
    -webkit-appearance: none;
    appearance: none;
    border: none;
    border-radius: 14px;
    background: transparent;
    color: var(--color-text-secondary);
    font-size: 11.5px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    padding: 5px 8px;
  }

  .off-btn:hover,
  .off-val:hover {
    background: rgba(210, 235, 255, 0.14);
    color: var(--color-text-primary);
  }

  .off-val {
    min-width: 60px;
    text-align: center;
  }

  .off-val.adjusted {
    background: rgba(142, 208, 255, 0.18);
    color: var(--color-sky);
  }

  .assist-popover {
    gap: 4px;
    padding: 4px;
    height: auto;
    border-radius: 999px;
    background: rgba(18, 36, 56, 0.58);
    background-image: linear-gradient(180deg, rgba(255, 255, 255, 0.2), rgba(255, 255, 255, 0.06));
    backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    -webkit-backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    border: 1px solid rgba(255, 255, 255, 0.34);
    box-shadow:
      0 14px 34px rgba(0, 8, 20, 0.46),
      inset 0 1px 0 rgba(255, 255, 255, 0.36);
  }

  .assist-opt {
    -webkit-appearance: none;
    appearance: none;
    height: 30px;
    border: none;
    border-radius: 999px;
    background: transparent;
    color: rgba(242, 248, 255, 0.84);
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    padding: 0 13px;
    cursor: pointer;
    transition:
      background-color 140ms ease,
      color 140ms ease;
  }

  .assist-opt:hover {
    background: rgba(255, 255, 255, 0.16);
    color: #fff;
  }

  .assist-opt.active {
    background: #f2f8ff;
    color: #081522;
    box-shadow: 0 2px 10px rgba(0, 8, 20, 0.28);
  }

  .dock-icon.tinted {
    color: var(--color-sky);
  }

  /* Range sliders */
  .np-range {
    -webkit-appearance: none;
    appearance: none;
    height: 16px;
    margin: 0;
    background: transparent;
    cursor: pointer;
    width: 100%;
  }

  .vol-popover .np-range {
    width: 128px;
    flex: none;
  }

  .np-range::-webkit-slider-runnable-track {
    height: 4px;
    border-radius: 999px;
    background: linear-gradient(
      to right,
      var(--color-accent) var(--fill, 0%),
      rgba(242, 248, 255, 0.22) var(--fill, 0%)
    );
  }

  .np-range::-webkit-slider-thumb {
    -webkit-appearance: none;
    appearance: none;
    width: 11px;
    height: 11px;
    margin-top: -3.5px;
    border: none;
    border-radius: 50%;
    background: var(--color-accent);
    box-shadow: 0 2px 6px rgba(0, 8, 20, 0.45);
  }

  @media (max-width: 820px) {
    .stage-grid.split {
      grid-template-columns: minmax(0, 420px);
      justify-content: center;
    }
    .right-col {
      display: none;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .now-playing,
    .artwork-hero,
    .player-card::before,
    .topbar,
    .meta-row,
    .controls,
    .right-col,
    .bottom-docks,
    .vol-popover {
      transition: none !important;
    }

    .now-playing:not(.open) .player-card::before,
    .now-playing:not(.open) .topbar,
    .now-playing:not(.open) .meta-row,
    .now-playing:not(.open) .controls,
    .now-playing:not(.open) .right-col,
    .now-playing:not(.open) .bottom-docks,
    .vol-popover {
      transform: none !important;
    }
  }
</style>
