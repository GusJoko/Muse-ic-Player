<script lang="ts">
  import { onMount } from "svelte";
  import { cubicOut } from "svelte/easing";
  import { fly } from "svelte/transition";

  import Icon from "$lib/components/ui/Icon.svelte";
  import TrackArtwork from "$lib/components/ui/TrackArtwork.svelte";
  import { formatTime } from "$lib/format";
  import { hasWordTimings, wordProgress } from "$lib/lyrics";
  import {
    openMainRoute,
    setIslandAlwaysOnTop,
    setIslandMode,
    setIslandVisible,
    type IslandMode,
  } from "$lib/services/tauri/island";
  import {
    nextTrack,
    onPlaybackLevel,
    pausePlayback,
    previousTrack,
    resumePlayback,
    seekPlayback,
    setRepeat,
    setShuffle,
    setVolume,
  } from "$lib/services/tauri/playback";
  import { getTrackArtwork } from "$lib/services/tauri/library";
  import {
    activeLine,
    initLyricsSettings,
    lyrics,
    lyricsOffsetMs,
    lyricsSettings,
  } from "$lib/stores/lyrics.svelte";
  import { playback, runPlaybackCommand } from "$lib/stores/playback.svelte";

  const ON_TOP_KEY = "spot.dynamicIsland.alwaysOnTop";
  const VISIBLE_KEY = "spot.dynamicIsland.visible";

  /** Hover intent: cursor rest before growing, grace before shrinking. */
  const GROW_DELAY = 150;
  const SHRINK_GRACE = 340;
  /** Cursor must remain on the tiny hidden sliver for 3 seconds before unhiding. */
  const UNHIDE_DELAY = 3000;
  /** Ignore spurious mouseleave events while Windows HWND is tweening size. */
  const RESIZE_GUARD_MS = 320;
  /** Idle time in the pill before tucking to a sliver — only while paused/idle. */
  const TUCK_AFTER = 6000;
  /** 5 symmetric waveform bars driven by real scalar RMS/peak energy from mpv. */
  const BAR_WEIGHTS = [0.58, 0.92, 1.0, 0.84, 0.52];

  type Pane = "song" | "lyrics";

  let stage = $state<"sliver" | "pill" | "expanded">("pill");
  let pane = $state<Pane>("song");
  let enabled = $state(true);
  let alwaysOnTop = $state(true);
  let hovering = $state(false);
  let mounted = $state(false);
  let dragPositionMs = $state<number | null>(null);
  let dragVolume = $state<number | null>(null);
  let restoreVolume = 1;
  let resizeUntil = 0;

  // Beat-reactive bar levels (0.18..1.0), smoothed via rAF only when pill is actively playing.
  let barLevels = $state<number[]>([0.24, 0.36, 0.3, 0.34, 0.22]);
  let targetRms = 0;
  let targetPeak = 0;
  let lastLevelAt = 0;
  let smoothRms = 0;
  let smoothPeak = 0;

  let shrinkTimer: ReturnType<typeof setTimeout> | null = null;
  let tuckTimer: ReturnType<typeof setTimeout> | null = null;
  let growTimer: ReturnType<typeof setTimeout> | null = null;
  let unhideTimer: ReturnType<typeof setTimeout> | null = null;
  let wheelTimer: ReturnType<typeof setTimeout> | null = null;
  let wheelLocked = false;
  let scrollAccum = 0;
  let dragStartY: number | null = null;

  const current = $derived(playback.state);
  const isActive = $derived(current.status === "playing" || current.status === "paused");
  const isPlaying = $derived(current.status === "playing");
  const isDraggingSlider = $derived(dragPositionMs !== null || dragVolume !== null);
  const item = $derived(current.queueIndex !== null ? (current.queue[current.queueIndex] ?? null) : null);

  // RAM optimization: fetch only the single active local track's artwork as a Blob URL
  // (revoking the previous one) instead of loading the entire library store in the island window.
  let localArtUrl = $state<string | null>(null);
  $effect(() => {
    const id = current.trackId;
    const remote = item?.thumbnailUrl ?? null;
    if (remote || id === null || id <= 0) {
      if (localArtUrl) {
        URL.revokeObjectURL(localArtUrl);
        localArtUrl = null;
      }
      return;
    }
    let cancelled = false;
    void getTrackArtwork(id)
      .then((art) => {
        if (cancelled) return;
        if (localArtUrl) {
          URL.revokeObjectURL(localArtUrl);
          localArtUrl = null;
        }
        if (!art) return;
        const bin = atob(art.dataBase64);
        const bytes = new Uint8Array(bin.length);
        for (let i = 0; i < bin.length; i += 1) bytes[i] = bin.charCodeAt(i);
        localArtUrl = URL.createObjectURL(new Blob([bytes], { type: art.mime }));
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  });

  const coverUrl = $derived(item?.thumbnailUrl ?? localArtUrl);

  const position = $derived(dragPositionMs ?? current.positionMs);
  const remainingMs = $derived(Math.max(0, current.durationMs - position));
  const seekPct = $derived(
    current.durationMs > 0 ? Math.min(100, Math.max(0, (position / current.durationMs) * 100)) : 0,
  );
  const volume = $derived(dragVolume ?? current.volume);
  const muted = $derived(volume <= 0.001);

  const title = $derived(item?.title ?? (current.status === "loading" ? "Opening…" : "Muse"));
  const activeDoc = $derived(
    lyrics.doc && lyrics.doc.trackId === current.trackId && lyrics.doc.status === "synced" ? lyrics.doc : null,
  );
  const activeIndex = $derived(activeDoc ? activeLine() : -1);
  const activeLineObj = $derived(activeDoc && activeIndex >= 0 ? activeDoc.lines[activeIndex] : undefined);
  const activeText = $derived(activeLineObj?.s ?? "");
  const activeHasWords = $derived(hasWordTimings(activeLineObj));
  const offsetMs = $derived(lyricsOffsetMs(activeDoc?.trackId ?? current.trackId));
  const pillActive = $derived(lyricsSettings.pill && activeDoc !== null && activeIndex >= 0);

  let smoothPosMs = $state(0);
  let anchorPosMs = 0;
  let anchorWallMs = 0;

  $effect(() => {
    anchorPosMs = current.positionMs;
    anchorWallMs = performance.now();
    smoothPosMs = anchorPosMs;
  });

  let activeTextEl = $state<HTMLElement | null>(null);
  let pillTextEl = $state<HTMLElement | null>(null);
  let running = $state(false);
  let pillRunning = $state(false);
  let reduced = $state(false);

  $effect(() => {
    const visible = enabled && stage === "expanded" && pane === "lyrics";
    if (reduced || !visible || !activeHasWords || current.status !== "playing") {
      smoothPosMs = current.positionMs;
      return;
    }
    let raf = 0;
    const tick = () => {
      smoothPosMs = anchorPosMs + Math.max(0, performance.now() - anchorWallMs);
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  });

  // Only run the 60fps waveform animation loop when the pill is visible and actively playing.
  $effect(() => {
    if (!enabled || stage !== "pill" || !isPlaying || reduced) {
      barLevels = [0.24, 0.36, 0.3, 0.34, 0.22];
      return;
    }
    let rafId = 0;
    const animateBars = (now: number) => {
      const hasFreshLevel = now - lastLevelAt < 350;
      if (hasFreshLevel) {
        const attackRms = targetRms > smoothRms ? 0.42 : 0.14;
        const attackPeak = targetPeak > smoothPeak ? 0.5 : 0.12;
        smoothRms += (targetRms - smoothRms) * attackRms;
        smoothPeak += (targetPeak - smoothPeak) * attackPeak;
      } else {
        smoothRms = 0.42 + 0.18 * Math.sin(now * 0.0052);
        smoothPeak = 0.56 + 0.22 * Math.sin(now * 0.0079 + 0.9);
      }
      const t = now * 0.0065;
      barLevels = BAR_WEIGHTS.map((weight, i) => {
        const wave = 0.72 + 0.28 * Math.sin(t * (1 + i * 0.17) + i * 1.35);
        const energy = i === 2 ? smoothPeak : smoothRms * 0.75 + smoothPeak * 0.25;
        return Math.min(1, Math.max(0.18, energy * weight * wave * 1.25));
      });
      rafId = requestAnimationFrame(animateBars);
    };
    rafId = requestAnimationFrame(animateBars);
    return () => cancelAnimationFrame(rafId);
  });

  const islandWordStates = $derived.by(() => {
    const line = activeLineObj;
    if (!activeDoc || !line?.words || line.words.length === 0) return null;
    const words = line.words;
    const nextLineStart = activeIndex + 1 < activeDoc.lines.length ? activeDoc.lines[activeIndex + 1].t : null;
    const pos = (reduced ? current.positionMs : smoothPosMs) + offsetMs;
    return words.map((word, wIdx) => {
      const nextWordStart = wIdx + 1 < words.length ? words[wIdx + 1].t : null;
      const pct = wordProgress(word, nextWordStart, nextLineStart, pos);
      return {
        s: word.s,
        fill: `${(pct * 100).toFixed(1)}%`,
        sung: pct >= 1,
      };
    });
  });

  function seekToLyric(targetMs: number | undefined): void {
    if (!isActive || targetMs === undefined) return;
    void runPlaybackCommand(() => seekPlayback(Math.max(0, Math.round(targetMs - offsetMs))));
  }

  const pillSub = $derived.by(() => {
    if (playback.error) return playback.error.message;
    if (!item) return "Ready";
    if (pillActive) return activeText;
    const artist = item.artist ?? "Unknown artist";
    return current.status === "paused" ? `Paused · ${artist}` : artist;
  });

  function readStoragePrefs(): void {
    try {
      alwaysOnTop = window.localStorage.getItem(ON_TOP_KEY) !== "0";
      enabled = window.localStorage.getItem(VISIBLE_KEY) !== "0";
    } catch {
      // Keep defaults when storage is unavailable.
    }
  }

  onMount(() => {
    const mq = window.matchMedia("(prefers-reduced-motion: reduce)");
    reduced = mq.matches;
    const onMotionChange = () => {
      reduced = mq.matches;
    };
    mq.addEventListener("change", onMotionChange);

    readStoragePrefs();
    mounted = true;
    void setIslandAlwaysOnTop(alwaysOnTop).catch(() => {});
    void setIslandVisible(enabled).catch(() => {});

    // Keep Settings toggles & lyric offset/pill switches in sync across main <-> island windows.
    const onStorage = (e: StorageEvent) => {
      if (!e.key) {
        readStoragePrefs();
        initLyricsSettings();
        return;
      }
      if (e.key === VISIBLE_KEY) {
        enabled = e.newValue !== "0";
        void setIslandVisible(enabled).catch(() => {});
      } else if (e.key === ON_TOP_KEY) {
        alwaysOnTop = e.newValue !== "0";
        void setIslandAlwaysOnTop(alwaysOnTop).catch(() => {});
      } else if (e.key.startsWith("spot.lyrics.")) {
        initLyricsSettings();
      }
    };
    window.addEventListener("storage", onStorage);

    // Subscribe to scalar RMS/peak energy from mpv (zero PCM over IPC).
    let unlistenLevel: (() => void) | undefined;
    void onPlaybackLevel(({ rms, peak }) => {
      targetRms = rms;
      targetPeak = peak;
      lastLevelAt = performance.now();
    })
      .then((fn) => {
        unlistenLevel = fn;
      })
      .catch(() => {});

    return () => {
      mq.removeEventListener("change", onMotionChange);
      window.removeEventListener("storage", onStorage);
      unlistenLevel?.();
      clearTimers();
      if (localArtUrl) {
        URL.revokeObjectURL(localArtUrl);
        localArtUrl = null;
      }
    };
  });

  function measure(what: "pane" | "pill"): void {
    const el = what === "pane" ? activeTextEl : pillTextEl;
    const index = activeIndex;
    if (!el || index < 0) {
      if (what === "pane") running = false;
      else pillRunning = false;
      return;
    }
    requestAnimationFrame(() => {
      if (index !== activeIndex) return;
      const overflow = el.scrollWidth > el.clientWidth + 1;
      const run = overflow && !reduced;
      if (what === "pane") running = run;
      else pillRunning = run;
    });
  }

  $effect(() => {
    const index = activeIndex;
    const paneVisible = stage === "expanded" && pane === "lyrics";
    const pillVisible = stage === "pill" && pillActive;
    void index;
    if (!paneVisible && !pillVisible) {
      running = false;
      pillRunning = false;
      return;
    }
    running = false;
    pillRunning = false;
    measure("pane");
    measure("pill");
  });

  const mode = $derived<IslandMode>(!enabled || stage === "sliver" ? "hidden" : stage);

  let lastMode: IslandMode | null = null;
  $effect(() => {
    if (!mounted) return;
    const next = mode;
    const animate = lastMode !== null && lastMode !== "hidden" && next !== "hidden" && !reduced;
    lastMode = next;
    void setIslandVisible(enabled).catch(() => {});
    if (enabled) {
      if (animate) resizeUntil = performance.now() + RESIZE_GUARD_MS;
      void setIslandMode(next, animate).catch(() => {});
    }
  });

  $effect(() => {
    if (!mounted || !enabled) return;
    if (isPlaying) {
      if (tuckTimer) {
        clearTimeout(tuckTimer);
        tuckTimer = null;
      }
      if (stage === "sliver") stage = "pill";
    } else if (stage === "pill" && !hovering && !isDraggingSlider && tuckTimer === null && !reduced) {
      scheduleTuck();
    }
  });

  function clearTimers(): void {
    if (shrinkTimer) clearTimeout(shrinkTimer);
    if (tuckTimer) clearTimeout(tuckTimer);
    if (growTimer) clearTimeout(growTimer);
    if (unhideTimer) clearTimeout(unhideTimer);
    if (wheelTimer) clearTimeout(wheelTimer);
    shrinkTimer = tuckTimer = growTimer = unhideTimer = wheelTimer = null;
  }

  function cancelUnhide(): void {
    if (unhideTimer) clearTimeout(unhideTimer);
    unhideTimer = null;
  }

  function onSliverEnter(): void {
    hovering = true;
    cancelUnhide();
    unhideTimer = setTimeout(() => {
      unhideTimer = null;
      if (stage === "sliver" && hovering) {
        stage = "pill";
      }
    }, UNHIDE_DELAY);
  }

  function onSliverLeave(): void {
    hovering = false;
    cancelUnhide();
  }

  function onSliverClick(): void {
    cancelUnhide();
    stage = "pill";
  }

  function cancelShrink(): void {
    if (shrinkTimer) clearTimeout(shrinkTimer);
    shrinkTimer = null;
  }

  function scheduleTuck(): void {
    if (tuckTimer) clearTimeout(tuckTimer);
    tuckTimer = setTimeout(() => {
      tuckTimer = null;
      if (stage === "pill" && !isPlaying && !hovering && !isDraggingSlider) stage = "sliver";
    }, TUCK_AFTER);
  }

  function onEnter(): void {
    hovering = true;
    cancelShrink();
    cancelUnhide();
    if (tuckTimer) {
      clearTimeout(tuckTimer);
      tuckTimer = null;
    }
    if (stage === "sliver") {
      onSliverEnter();
      return;
    }
    if (stage === "pill") {
      if (growTimer) clearTimeout(growTimer);
      growTimer = setTimeout(() => {
        growTimer = null;
        if (stage === "pill" && hovering) stage = "expanded";
      }, GROW_DELAY);
    }
  }

  function onLeave(): void {
    if (isDraggingSlider) return;
    // Ignore transient mouseleave caused by the HWND edge moving during resize tween.
    if (performance.now() < resizeUntil) return;
    hovering = false;
    if (stage === "sliver") return;
    if (growTimer) {
      clearTimeout(growTimer);
      growTimer = null;
    }
    cancelShrink();
    shrinkTimer = setTimeout(() => {
      shrinkTimer = null;
      if (hovering || isDraggingSlider) return;
      if (stage === "expanded") stage = "pill";
      if (stage === "pill" && !isPlaying && !reduced) scheduleTuck();
    }, SHRINK_GRACE);
  }

  function onFocusOut(event: FocusEvent): void {
    const root = event.currentTarget as HTMLElement | null;
    const related = event.relatedTarget as Node | null;
    if (hovering || isDraggingSlider) return;
    if (root && related && root.contains(related)) return;
    onLeave();
  }

  function expandNow(): void {
    if (growTimer) {
      clearTimeout(growTimer);
      growTimer = null;
    }
    cancelShrink();
    stage = "expanded";
  }

  function collapseNow(): void {
    if (growTimer) {
      clearTimeout(growTimer);
      growTimer = null;
    }
    cancelShrink();
    stage = "pill";
    if (!isPlaying && !hovering && !reduced) scheduleTuck();
  }

  function togglePlay(): void {
    void runPlaybackCommand(() => (isPlaying ? pausePlayback() : resumePlayback()));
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
    const target = muted ? restoreVolume : 0;
    dragVolume = null;
    void runPlaybackCommand(() => setVolume(target));
  }

  function cycleRepeat(): void {
    const order = { off: "all", all: "one", one: "off" } as const;
    void runPlaybackCommand(() => setRepeat(order[current.repeatMode]));
  }

  function openInMain(path: string): void {
    collapseNow();
    void openMainRoute(path).catch(() => {});
  }

  function flip(direction: number): void {
    if (direction > 0) pane = "lyrics";
    else if (direction < 0) pane = "song";
  }

  function onWheel(event: WheelEvent): void {
    if (stage !== "expanded") return;
    event.preventDefault();
    if (wheelLocked) return;
    scrollAccum += event.deltaY;
    if (Math.abs(scrollAccum) < 48) return;
    flip(scrollAccum);
    scrollAccum = 0;
    wheelLocked = true;
    wheelTimer = setTimeout(() => {
      wheelLocked = false;
      wheelTimer = null;
    }, 320);
  }

  function onPointerDown(event: PointerEvent): void {
    if (stage !== "expanded") return;
    const target = event.target as HTMLElement | null;
    if (target?.closest("button, input, .pager")) return;
    dragStartY = event.clientY;
  }

  function onPointerUp(event: PointerEvent): void {
    if (dragStartY === null) return;
    const delta = event.clientY - dragStartY;
    dragStartY = null;
    if (Math.abs(delta) < 32) return;
    flip(delta);
  }

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape" && stage === "expanded") {
      collapseNow();
      return;
    }
    if (stage !== "expanded") return;
    if (event.key === "ArrowDown") flip(1);
    else if (event.key === "ArrowUp") flip(-1);
  }
</script>

<svelte:window onkeydown={onKeydown} />

{#if stage === "sliver"}
  <button
    type="button"
    class="nub"
    aria-label="Hold cursor here for 3 seconds to show Dynamic Island"
    title="Hover 3s or click to show Dynamic Island"
    onmouseenter={onSliverEnter}
    onmouseleave={onSliverLeave}
    onfocus={onSliverEnter}
    onblur={onSliverLeave}
    onclick={onSliverClick}
  >
    <span class="nub-bar" aria-hidden="true"></span>
  </button>
{:else}
  <div
    class={`notch ${stage}`}
    role="region"
    aria-label="Dynamic Island"
    onmouseenter={onEnter}
    onmouseleave={onLeave}
    onfocusin={onEnter}
    onfocusout={onFocusOut}
    onwheel={onWheel}
    onpointerdown={onPointerDown}
    onpointerup={onPointerUp}
  >
    <!-- Single 52px top row in BOTH pill and expanded modes so cover & title never jump. -->
    <div class="bar">
      <button
        type="button"
        class="bar-main"
        aria-expanded={stage === "expanded"}
        aria-label={stage === "expanded" ? "Open Now Playing in Muse" : "Expand Dynamic Island"}
        title={stage === "expanded" ? "Open in Muse" : "Expand"}
        onclick={() => (stage === "pill" ? expandNow() : openInMain("/__now_playing__"))}
      >
        <span class="cover" aria-hidden="true">
          {#if coverUrl}
            <TrackArtwork thumbnailUrl={coverUrl} />
          {:else}
            <Icon name="music" size={16} />
          {/if}
        </span>
        <span class="titles">
          <span class="t">{title}</span>
          <span class="s-clip" bind:this={pillTextEl}>
            {#if pillActive && stage === "pill"}
              {#key activeIndex}
                <span
                  class={{ s: true, "pill-lyric": true, marquee: true, running: pillRunning }}
                  style:--marquee-duration={`${Math.max(9, activeText.length * 0.28)}s`}
                  in:fly={{ y: 8, duration: reduced ? 0 : 240, easing: cubicOut }}
                >
                  <span>{pillSub}</span>
                  {#if pillRunning}<span aria-hidden="true">{pillSub}</span>{/if}
                </span>
              {/key}
            {:else}
              <span class={{ s: true, error: playback.error !== null }}>{pillSub}</span>
            {/if}
          </span>
        </span>
      </button>

      {#if stage === "pill"}
        <div class="bar-end">
          {#if isPlaying}
            <span class="eq" aria-hidden="true">
              {#each barLevels as level, idx (idx)}
                <span class="eq-bar" style:transform={`scaleY(${level.toFixed(3)})`}></span>
              {/each}
            </span>
          {:else if current.durationMs > 0}
            <span class="mini-progress" aria-hidden="true">
              <span class="mini-fill" style:width={`${seekPct}%`}></span>
            </span>
          {/if}
          {#if current.durationMs > 0}
            <span class="pill-time">{formatTime(position)}</span>
          {/if}
        </div>
      {:else if stage === "expanded"}
        <div class="bar-end">
          <span class="clock">{formatTime(position)} / {formatTime(current.durationMs)}</span>
          <button type="button" class="collapse-btn" aria-label="Collapse" title="Collapse (Esc)" onclick={collapseNow}>
            <Icon name="chevron-up" size={13} />
          </button>
        </div>
      {/if}
    </div>

    {#if stage === "expanded"}
      <div class="body">
        {#if pane === "song"}
          <div class="pane-content" in:fly={{ y: -8, duration: reduced ? 0 : 220, easing: cubicOut }}>
            <div class="seek-block">
              <input
                type="range"
                min="0"
                max={Math.max(current.durationMs, 1)}
                step="250"
                value={position}
                aria-label="Seek"
                aria-valuetext={`${formatTime(position)} of ${formatTime(current.durationMs)}`}
                disabled={!isActive || current.durationMs === 0}
                style:--notch-fill={`${seekPct}%`}
                oninput={(event) => (dragPositionMs = event.currentTarget.valueAsNumber)}
                onchange={(event) => commitSeek(event.currentTarget.valueAsNumber)}
              />
              <div class="seek-times">
                <span>{formatTime(position)}</span>
                <span>-{formatTime(remainingMs)}</span>
              </div>
            </div>

            <div class="transport">
              <button
                type="button"
                class={{ "t-icon": true, active: current.shuffle }}
                aria-label="Shuffle"
                aria-pressed={current.shuffle}
                title={current.shuffle ? "Shuffle on" : "Shuffle off"}
                onclick={() => void runPlaybackCommand(() => setShuffle(!current.shuffle))}
              >
                <Icon name="shuffle" size={15} />
              </button>
              <button
                type="button"
                class="t-icon"
                aria-label="Previous track"
                disabled={!isActive && current.queue.length === 0}
                onclick={() => void runPlaybackCommand(previousTrack)}
              >
                <Icon name="previous" size={17} />
              </button>
              <button
                type="button"
                class="t-play"
                aria-label={isPlaying ? "Pause" : "Play"}
                disabled={!isActive}
                onclick={togglePlay}
              >
                <Icon name={isPlaying ? "pause" : "play"} size={19} />
              </button>
              <button
                type="button"
                class="t-icon"
                aria-label="Next track"
                disabled={!isActive && current.queue.length === 0}
                onclick={() => void runPlaybackCommand(nextTrack)}
              >
                <Icon name="next" size={17} />
              </button>
              <button
                type="button"
                class={{ "t-icon": true, active: current.repeatMode !== "off" }}
                aria-label={`Repeat: ${current.repeatMode}`}
                aria-pressed={current.repeatMode !== "off"}
                title={`Repeat: ${current.repeatMode}`}
                onclick={cycleRepeat}
              >
                <Icon name={current.repeatMode === "one" ? "repeat-one" : "repeat"} size={15} />
              </button>
            </div>

            <div class="bottom-row">
              <div class="vol-wrap">
                <button
                  type="button"
                  class="vol-btn"
                  aria-label={muted ? "Unmute" : "Mute"}
                  title={muted ? "Unmute" : "Mute"}
                  onclick={toggleMute}
                >
                  <Icon name={muted ? "volume-muted" : "volume"} size={14} />
                </button>
                <div class="vol-pop">
                  <input
                    type="range"
                    min="0"
                    max="1"
                    step="0.01"
                    value={volume}
                    aria-label="Volume"
                    aria-valuetext={`${Math.round(volume * 100)}%`}
                    style:--notch-fill={`${Math.round(volume * 100)}%`}
                    oninput={(event) => (dragVolume = event.currentTarget.valueAsNumber)}
                    onchange={(event) => commitVolume(event.currentTarget.valueAsNumber)}
                  />
                  <span class="vol-pct">{Math.round(volume * 100)}%</span>
                </div>
              </div>

              <div class="chip-end">
                <button type="button" class="pill-chip" onclick={() => (pane = "lyrics")}>Lyrics</button>
                <button type="button" class="pill-chip" onclick={() => openInMain("/queue")}>
                  Queue · {current.queue.length}
                </button>
              </div>
            </div>
          </div>
        {:else}
          <div class="lyrics" in:fly={{ y: 10, duration: reduced ? 0 : 240, easing: cubicOut }}>
            {#if activeDoc && activeIndex >= 0}
              <div class="lyric-slot">
                {#key activeIndex}
                  <div
                    class="lyric-stack"
                    in:fly={{ y: 16, duration: reduced ? 0 : 300, easing: cubicOut }}
                    out:fly={{ y: -14, duration: reduced ? 0 : 180, easing: cubicOut }}
                  >
                    {#if activeDoc.lines[activeIndex - 1]}
                      <button
                        type="button"
                        class="lyrics-muted lyrics-seek"
                        onclick={() => seekToLyric(activeDoc.lines[activeIndex - 1]?.t)}
                      >{activeDoc.lines[activeIndex - 1]?.s}</button>
                    {:else}
                      <p class="lyrics-muted"></p>
                    {/if}
                    <p class={{ "lyrics-active": true, "has-words": islandWordStates !== null }} bind:this={activeTextEl}>
                      <span
                        class={{ marquee: true, running }}
                        style:--marquee-duration={`${Math.max(9, activeText.length * 0.28)}s`}
                      >
                        {#if islandWordStates}
                          <span class="island-words">
                            {#each islandWordStates as word, wIdx (wIdx)}
                              <span class={{ "island-word": true, sung: word.sung }} style:--w-fill={word.fill}>{word.s}</span>
                            {/each}
                          </span>
                        {:else}
                          <span>{activeText}</span>
                        {/if}
                        {#if running}<span aria-hidden="true">{activeText}</span>{/if}
                      </span>
                    </p>
                    {#if activeDoc.lines[activeIndex + 1]}
                      <button
                        type="button"
                        class="lyrics-muted lyrics-seek"
                        onclick={() => seekToLyric(activeDoc.lines[activeIndex + 1]?.t)}
                      >{activeDoc.lines[activeIndex + 1]?.s}</button>
                    {:else}
                      <p class="lyrics-muted"></p>
                    {/if}
                  </div>
                {/key}
              </div>
            {:else if lyrics.status === "loading"}
              <p class="lyrics-active">Looking for lyrics…</p>
            {:else if lyrics.doc?.trackId === current.trackId && lyrics.doc.status === "plain"}
              <p class="lyrics-active">{lyrics.doc.lines[0]?.s}</p>
              <p class="lyrics-muted">Lyrics aren't synced · {lyrics.doc.lines.length} lines</p>
            {:else}
              <p class="lyrics-muted">No lyrics found for this song</p>
            {/if}
            <div class="lyrics-bar" aria-hidden="true">
              <span class="lyrics-fill" style:width={`${seekPct}%`}></span>
            </div>
          </div>
        {/if}
      </div>

      <div class="pager" role="tablist" aria-label="Dynamic Island view">
        <button
          type="button"
          class={{ dot: true, active: pane === "song" }}
          aria-label="Song view"
          onclick={() => (pane = "song")}
        ></button>
        <button
          type="button"
          class={{ dot: true, active: pane === "lyrics" }}
          aria-label="Lyrics view"
          onclick={() => (pane = "lyrics")}
        ></button>
      </div>

      <div class="home-handle" aria-hidden="true"><span></span></div>
    {/if}
  </div>
{/if}

<style>
  button {
    appearance: none;
    -webkit-appearance: none;
  }

  .nub {
    position: fixed;
    inset: 0;
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding: 3px 0 0;
    border: none;
    background: transparent;
    cursor: pointer;
  }

  .nub-bar {
    width: 68px;
    height: 4px;
    border-radius: 999px;
    background: rgba(12, 30, 50, 0.9);
    border: 1px solid rgba(142, 208, 255, 0.34);
    box-shadow: 0 2px 8px rgba(0, 8, 20, 0.4);
    transition:
      transform 220ms cubic-bezier(0.16, 1, 0.3, 1),
      background-color 300ms ease;
  }

  .nub:hover .nub-bar,
  .nub:focus-visible .nub-bar {
    transform: scaleX(1.22);
    background: var(--color-sky-strong);
  }

  .notch {
    position: fixed;
    inset: 0;
    display: flex;
    flex-direction: column;
    color: var(--color-text-primary);
    background:
      radial-gradient(circle at 20% 0%, rgba(56, 189, 248, 0.2), transparent 55%),
      linear-gradient(180deg, rgba(16, 38, 62, 0.95) 0%, rgba(8, 21, 34, 0.97) 100%);
    border-radius: 0 0 26px 26px;
    border: 1px solid rgba(220, 240, 255, 0.22);
    border-top: none;
    box-shadow:
      0 14px 36px rgba(0, 8, 20, 0.55),
      inset 0 -1px 0 rgba(220, 240, 255, 0.16);
    overflow: hidden;
    animation: notch-settle 220ms cubic-bezier(0.16, 1, 0.3, 1) both;
  }

  @keyframes notch-settle {
    from {
      opacity: 0.85;
      transform: translateY(-3px) scale(0.99);
    }
    to {
      opacity: 1;
      transform: translateY(0) scale(1);
    }
  }

  /* Compact anchored top row in BOTH modes so artwork & title stay crisp. */
  .bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    height: 46px;
    flex-shrink: 0;
    min-width: 0;
  }

  .pill {
    padding: 3px 12px 3px 10px;
  }

  .expanded {
    padding: 5px 18px 9px 14px;
    touch-action: pan-x;
  }

  .expanded .bar {
    height: 40px;
  }

  .expanded .cover {
    width: 30px;
    height: 30px;
    border-radius: 8px;
  }

  .bar-main {
    display: flex;
    align-items: center;
    gap: 10px;
    flex: 1 1 0;
    min-width: 0;
    padding: 0;
    border: none;
    background: transparent;
    color: inherit;
    text-align: left;
    cursor: pointer;
  }

  .bar-end {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .cover {
    position: relative;
    overflow: hidden;
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    flex-shrink: 0;
    border-radius: 9px;
    background: rgba(190, 222, 255, 0.12);
    border: 1px solid rgba(220, 240, 255, 0.16);
    color: var(--color-sky);
  }

  .titles {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
  }

  .t,
  .s-clip {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .s-clip {
    display: block;
    line-height: 1.25;
  }

  .s-clip:has(.marquee.running) {
    text-overflow: clip;
  }

  .t {
    font-size: 13px;
    font-weight: 600;
    line-height: 1.2;
    color: var(--color-text-primary);
  }

  .s {
    color: var(--color-text-secondary);
    font-size: 11px;
    font-weight: 500;
  }

  .s.error {
    color: var(--color-danger);
  }

  .marquee {
    display: inline-flex;
    white-space: nowrap;
    gap: 2.5em;
  }

  .marquee.running {
    animation: island-marquee var(--marquee-duration, 14s) linear infinite;
  }

  @keyframes island-marquee {
    from {
      transform: translateX(0);
    }
    to {
      transform: translateX(calc(-50% - 1.25em));
    }
  }

  .eq {
    display: inline-flex;
    align-items: center;
    gap: 2.5px;
    height: 20px;
    flex-shrink: 0;
  }

  .eq-bar {
    width: 3px;
    height: 18px;
    border-radius: 999px;
    background: var(--color-sky-strong);
    transform-origin: center;
    will-change: transform;
  }

  .mini-progress {
    width: 34px;
    height: 3px;
    flex-shrink: 0;
    overflow: hidden;
    border-radius: 999px;
    background: rgba(210, 235, 255, 0.22);
  }

  .mini-fill {
    display: block;
    height: 100%;
    border-radius: 999px;
    background: var(--color-sky);
  }

  .pill-time {
    color: var(--color-text-muted);
    font-size: 10.5px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .clock {
    color: var(--color-text-secondary);
    font-size: 11px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .collapse-btn {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border: 1px solid rgba(220, 240, 255, 0.2);
    border-radius: 50%;
    background: rgba(190, 222, 255, 0.12);
    color: var(--color-text-primary);
    transition: background-color var(--duration-fast) ease;
  }

  .collapse-btn:hover {
    background: rgba(210, 235, 255, 0.24);
  }

  /* Expanded body */
  .body {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    padding-top: 2px;
  }

  .pane-content {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 4px;
    flex: 1;
    min-height: 0;
  }

  .seek-block {
    display: flex;
    flex-direction: column;
    gap: 1px;
    flex-shrink: 0;
  }

  input[type="range"] {
    width: 100%;
    height: 12px;
    margin: 0;
    -webkit-appearance: none;
    appearance: none;
    background: transparent;
    cursor: pointer;
  }

  input[type="range"]::-webkit-slider-runnable-track {
    height: 4px;
    border-radius: 999px;
    background: linear-gradient(
      to right,
      var(--color-accent) var(--notch-fill, 0%),
      rgba(210, 235, 255, 0.2) var(--notch-fill, 0%)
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
    box-shadow: 0 1px 5px rgba(0, 8, 20, 0.45);
    transition: transform 140ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  input[type="range"]:hover::-webkit-slider-thumb {
    transform: scale(1.18);
  }

  input[type="range"]:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .seek-times {
    display: flex;
    justify-content: space-between;
    color: var(--color-text-muted);
    font-size: 10px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }

  .transport {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 12px;
  }

  .t-icon {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border: none;
    border-radius: 50%;
    background: transparent;
    color: var(--color-text-secondary);
    transition:
      background-color var(--duration-fast) ease,
      color var(--duration-fast) ease,
      transform 180ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .t-icon:hover:not(:disabled) {
    background: rgba(210, 235, 255, 0.14);
    color: var(--color-text-primary);
    transform: scale(1.08);
  }

  .t-icon.active {
    color: var(--color-sky);
  }

  .t-icon:disabled {
    opacity: 0.35;
  }

  .t-play {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border: none;
    border-radius: 50%;
    background: var(--color-accent);
    color: var(--color-accent-ink);
    box-shadow: 0 5px 14px rgba(0, 8, 20, 0.42);
    transition: transform 180ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .t-play:hover:not(:disabled) {
    transform: scale(1.06);
  }

  .t-play:active:not(:disabled) {
    transform: scale(0.95);
  }

  .t-play:disabled {
    opacity: 0.45;
  }

  .bottom-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    min-width: 0;
    padding-bottom: 4px;
  }

  .vol-wrap {
    position: relative;
    display: inline-flex;
    align-items: center;
  }

  .vol-btn {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    flex-shrink: 0;
    padding: 0;
    border: 1px solid rgba(220, 240, 255, 0.16);
    border-radius: 50%;
    background: rgba(190, 222, 255, 0.08);
    color: var(--color-text-secondary);
    transition:
      background-color var(--duration-fast) ease,
      color var(--duration-fast) ease;
  }

  .vol-wrap:hover .vol-btn,
  .vol-wrap:focus-within .vol-btn {
    background: rgba(210, 235, 255, 0.18);
    color: var(--color-text-primary);
  }

  /* Hover-reveal soundbar popover, flush against the volume button so hover never drops. */
  .vol-pop {
    position: absolute;
    left: 100%;
    top: 50%;
    z-index: 6;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    width: 146px;
    height: 28px;
    padding: 0 10px 0 8px;
    margin-left: 4px;
    border-radius: 999px;
    border: 1px solid rgba(220, 240, 255, 0.26);
    background: rgba(14, 34, 56, 0.94);
    box-shadow:
      0 8px 20px rgba(0, 8, 20, 0.45),
      inset 0 1px 0 rgba(255, 255, 255, 0.22);
    opacity: 0;
    pointer-events: none;
    transform: translateY(-50%) translateX(-6px) scale(0.96);
    transition:
      opacity 150ms var(--ease-out),
      transform 150ms var(--ease-out);
  }

  /* Invisible hover bridge covering the 4px gap between button and popover. */
  .vol-pop::before {
    content: "";
    position: absolute;
    right: 100%;
    top: 0;
    bottom: 0;
    width: 8px;
  }

  .vol-wrap:hover .vol-pop,
  .vol-wrap:focus-within .vol-pop {
    opacity: 1;
    pointer-events: auto;
    transform: translateY(-50%) translateX(0) scale(1);
  }

  .vol-pop input[type="range"] {
    flex: 1;
    min-width: 0;
  }

  .vol-pct {
    flex-shrink: 0;
    min-width: 28px;
    text-align: right;
    font-size: 10px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    color: var(--color-text-secondary);
  }

  .chip-end {
    display: flex;
    align-items: center;
    gap: 5px;
    flex-shrink: 0;
  }

  .pill-chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 23px;
    padding: 0 10px;
    border-radius: 999px;
    border: 1px solid rgba(220, 240, 255, 0.2);
    background: rgba(190, 222, 255, 0.1);
    color: var(--color-text-primary);
    font-size: 10px;
    font-weight: 600;
    white-space: nowrap;
    transition: background-color var(--duration-fast) ease;
  }

  .pill-chip:hover {
    background: rgba(210, 235, 255, 0.2);
  }

  /* Lyrics pane */
  .lyrics {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 4px;
    flex: 1;
    min-height: 0;
    padding: 2px 0 8px;
    overflow: hidden;
  }

  .lyric-slot {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }

  .lyric-stack {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 4px;
  }

  .lyrics-active {
    margin: 0;
    font-size: 16.5px;
    font-weight: 700;
    letter-spacing: -0.02em;
    line-height: 1.22;
    color: var(--color-text-primary);
    overflow: hidden;
    white-space: nowrap;
  }

  .lyrics-muted {
    margin: 0;
    font-size: 11.5px;
    font-weight: 500;
    color: rgba(207, 230, 250, 0.45);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .lyrics-seek {
    display: block;
    width: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    text-align: left;
    font: inherit;
    cursor: pointer;
  }

  .lyrics-seek:hover {
    color: var(--color-text-secondary);
  }

  .island-words {
    display: inline;
    white-space: pre;
  }

  .island-word {
    color: rgba(207, 230, 250, 0.42);
    background-image: linear-gradient(
      to right,
      #f2f8ff calc(var(--w-fill, 0%) - 6%),
      rgba(207, 230, 250, 0.42) calc(var(--w-fill, 0%) + 6%)
    );
    -webkit-background-clip: text;
    background-clip: text;
    -webkit-text-fill-color: transparent;
  }

  .island-word.sung {
    -webkit-text-fill-color: #f2f8ff;
    color: #f2f8ff;
    background-image: none;
  }

  .lyrics-bar {
    height: 3px;
    border-radius: 999px;
    overflow: hidden;
    background: rgba(210, 235, 255, 0.16);
  }

  .lyrics-fill {
    display: block;
    height: 100%;
    border-radius: 999px;
    background: var(--color-sky-strong);
  }

  /* Right-edge clickable pane dots */
  .pager {
    position: absolute;
    right: 7px;
    top: 50%;
    transform: translateY(-50%);
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .dot {
    width: 5px;
    height: 5px;
    padding: 0;
    border: none;
    border-radius: 999px;
    background: rgba(210, 235, 255, 0.28);
    transition:
      transform 220ms cubic-bezier(0.16, 1, 0.3, 1),
      background-color var(--duration-normal) ease;
  }

  .dot.active {
    transform: scaleY(2.1);
    background: var(--color-sky);
  }

  .home-handle {
    position: absolute;
    bottom: 5px;
    left: 50%;
    transform: translateX(-50%);
  }

  .home-handle span {
    display: block;
    width: 36px;
    height: 3px;
    border-radius: 2px;
    background: rgba(210, 235, 255, 0.3);
  }

  @media (prefers-reduced-motion: reduce) {
    .notch {
      animation: none;
    }

    .marquee.running {
      animation: none;
    }

    .nub-bar,
    .t-icon,
    .t-play,
    .dot {
      transition: none;
    }
  }
</style>
