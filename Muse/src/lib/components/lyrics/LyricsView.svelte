<script lang="ts">
  // Full lyrics view: karaoke window in the Apple Music style — the active line
  // sits at the vertical center, lines glide up as the song advances, upcoming
  // lines blur back, past lines dim out.
  // - Fase B: per-word/syllable feathered sweep fill (60 fps visual interpolation).
  // - Fase C: click-to-seek (line & word), instrumental gap dots, duet agent
  //   alignment (`ttm:agent`), and per-track manual sync offset controls.
  import { onMount } from "svelte";

  import { hasWordTimings, isInstrumentalGap, primaryAgent, wordProgress } from "$lib/lyrics";
  import Icon from "$lib/components/ui/Icon.svelte";
  import { seekPlayback } from "$lib/services/tauri/playback";
  import {
    activeLine,
    adjustLyricsOffset,
    lyrics,
    lyricsOffsetMs,
    lyricsSettings,
    refreshLyrics,
    resetLyricsOffset,
  } from "$lib/stores/lyrics.svelte";
  import { playback, runPlaybackCommand } from "$lib/stores/playback.svelte";
  import type { LyricsLine } from "$lib/types/lyrics";

  let {
    compact = false,
    reduceBlur = false,
    reduced = false,
    stacked = false,
    hideOffset = false,
  }: { compact?: boolean; reduceBlur?: boolean; reduced?: boolean; stacked?: boolean; hideOffset?: boolean } = $props();
  let stackedEl = $state<HTMLElement | null>(null);

  const hasSubLines = $derived(
    lyricsSettings.assistMode !== "off" && lyrics.assistLines.some((s) => s.trim().length > 0),
  );
  /** Slot height per line (px) — expands when romanization/translation sub-lines are shown. */
  const SLOT = $derived(hasSubLines ? 92 : 60);
  /** Lines rendered around the active one: 3 above + active + 4 below. */
  const BEFORE = 3;
  const AFTER = 4;

  function subLineAt(index: number): string {
    if (lyricsSettings.assistMode === "off") return "";
    return lyrics.assistLines[index]?.trim() ?? "";
  }

  onMount(() => {
    reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    return () => {
      if (scrollResumeTimer !== null) clearTimeout(scrollResumeTimer);
    };
  });

  const doc = $derived(lyrics.doc);
  const isPlain = $derived(doc?.status === "plain");
  const isSynced = $derived(doc?.status === "synced" && doc.trackId === playback.state.trackId);
  const isOff = $derived(!lyricsSettings.internet);
  const offsetMs = $derived(lyricsOffsetMs(doc?.trackId ?? playback.state.trackId));
  const current = $derived(activeLine());
  const currentLine = $derived(doc && current >= 0 ? doc.lines[current] : undefined);
  const currentHasWords = $derived(hasWordTimings(currentLine));
  const leadAgent = $derived(doc ? primaryAgent(doc.lines) : null);
  const canSeek = $derived(playback.state.status === "playing" || playback.state.status === "paused");

  // Lightweight visual-only interpolation for 60 fps per-word wipe between
  // backend 250 ms position ticks. Never drives audio playback.
  let smoothPosMs = $state(0);
  let anchorPosMs = 0;
  let anchorWallMs = 0;

  $effect(() => {
    anchorPosMs = playback.state.positionMs;
    anchorWallMs = performance.now();
    smoothPosMs = anchorPosMs;
  });

  $effect(() => {
    if (reduced || !currentHasWords || playback.state.status !== "playing") {
      smoothPosMs = playback.state.positionMs;
      return;
    }
    let raf = 0;
    let lastEmit = 0;
    const tick = (now: number) => {
      if (!document.hidden && now - lastEmit >= 32) {
        lastEmit = now;
        smoothPosMs = anchorPosMs + Math.max(0, performance.now() - anchorWallMs);
      }
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  });

  const effectivePosMs = $derived((reduced ? playback.state.positionMs : smoothPosMs) + offsetMs);

  const showGapDots = $derived(
    Boolean(doc && isSynced && isInstrumentalGap(doc.lines, current, playback.state.positionMs + offsetMs)),
  );

  const currentWordStates = $derived.by(() => {
    const line = currentLine;
    if (!line?.words || line.words.length === 0) return null;
    const words = line.words;
    const nextLineStart = doc && current + 1 < doc.lines.length ? doc.lines[current + 1].t : null;
    return words.map((word, wIdx) => {
      const nextWordStart = wIdx + 1 < words.length ? words[wIdx + 1].t : null;
      const pct = wordProgress(word, nextWordStart, nextLineStart, effectivePosMs);
      return {
        t: word.t,
        s: word.s,
        fill: `${(pct * 100).toFixed(1)}%`,
        sung: pct >= 1,
        singing: pct > 0 && pct < 1,
      };
    });
  });

  function isSecondary(line: LyricsLine | undefined): boolean {
    return Boolean(leadAgent && line?.agent && line.agent !== leadAgent);
  }

  function seekToTimestamp(targetMs: number): void {
    if (!canSeek || !isSynced) return;
    clearManualScroll();
    const clamped = Math.max(0, Math.round(targetMs - offsetMs));
    void runPlaybackCommand(() => seekPlayback(clamped));
  }

  function handleWordKey(event: KeyboardEvent, targetMs: number): void {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      event.stopPropagation();
      seekToTimestamp(targetMs);
    }
  }

  function formatOffset(ms: number): string {
    if (ms === 0) return "0 ms";
    return `${ms > 0 ? "+" : "−"}${Math.abs(ms)} ms`;
  }

  $effect(() => {
    if (!stacked || !stackedEl || current < 0) return;
    const line = stackedEl.querySelectorAll<HTMLElement>(".line")[current];
    if (!line) return;
    const target = line.offsetTop - stackedEl.clientHeight * 0.38 + line.offsetHeight / 2;
    requestAnimationFrame(() => {
      stackedEl?.scrollTo({ top: Math.max(0, target), behavior: reduced ? "auto" : "smooth" });
    });
  });

  // Manual wheel scrolling for expanded karaoke view: pauses auto-follow briefly,
  // then smoothly returns to the playing line (or immediately on click-to-seek).
  let scrollAnchor = $state<number | null>(null);
  let scrollResumeTimer: ReturnType<typeof setTimeout> | null = null;
  const SCROLL_RESUME_MS = 2800;

  function clearManualScroll(): void {
    if (scrollResumeTimer !== null) {
      clearTimeout(scrollResumeTimer);
      scrollResumeTimer = null;
    }
    scrollAnchor = null;
  }

  function handleKaraokeWheel(event: WheelEvent): void {
    if (!doc || isPlain || doc.lines.length <= 1) return;
    event.preventDefault();
    const base = scrollAnchor ?? (current < 0 ? 0 : current);
    const maxIndex = doc.lines.length - 1;
    const delta = event.deltaY / SLOT;
    scrollAnchor = Math.min(maxIndex, Math.max(0, base + delta));
    if (scrollResumeTimer !== null) clearTimeout(scrollResumeTimer);
    scrollResumeTimer = setTimeout(() => {
      scrollAnchor = null;
      scrollResumeTimer = null;
    }, SCROLL_RESUME_MS);
  }

  $effect(() => {
    void doc?.trackId;
    clearManualScroll();
  });

  const isBrowsing = $derived(scrollAnchor !== null);
  const viewAnchor = $derived(scrollAnchor ?? (current < 0 ? -0.6 : current));

  const windowed = $derived.by(() => {
    if (!doc || isPlain || doc.lines.length === 0) return null;
    const center = scrollAnchor !== null ? Math.round(scrollAnchor) : current;
    if (center < 0) {
      return { from: 0, to: Math.min(doc.lines.length, AFTER + 1) };
    }
    const from = Math.max(0, center - BEFORE);
    const to = Math.min(doc.lines.length, center + AFTER + 1);
    return { from, to };
  });

  /** Vertical offset of a rendered line relative to the center slot.
   *  When an instrumental gap is active after the current line, dedicate a full
   *  slot to the `• • •` indicator and smoothly push all upcoming lines down by
   *  one slot to open up clean breathing space. */
  function offset(index: number): number {
    const gapShift =
      showGapDots && current >= 0 && !isBrowsing && index > current ? SLOT : 0;
    return (index - viewAnchor) * SLOT + gapShift;
  }

  /** Subtle GPU scale keeps every line transition jitter-free (no font-size reflow). */
  function lineScale(index: number): number {
    if (reduced || index === current) return 1;
    const anchor = scrollAnchor ?? (current < 0 ? -1 : current);
    const dist = Math.abs(index - anchor);
    return Math.max(0.84, 0.92 - (dist - 1) * 0.03);
  }

  /** Depth-of-field: active line crisp, neighbours fade + soft blur. */
  function lineStyle(index: number): string {
    if (reduced) return "";
    const anchor = scrollAnchor ?? (current < 0 ? -1 : current);
    const dist = Math.abs(index - anchor);
    if (isBrowsing) {
      // While scrolling manually, keep nearby lines legible without heavy blur.
      const opacity = Math.max(0.32, 1 - dist * 0.16);
      const blur = reduceBlur ? 0 : Math.min(1.5, Math.max(0, (dist - 1) * 0.6));
      return `opacity: ${opacity}; filter: ${blur > 0 ? `blur(${blur}px)` : "none"};`;
    }
    if (reduceBlur || dist === 0) return "";
    const opacity = Math.max(0.22, 1 - dist * 0.18);
    const blur = Math.min(4, dist * 1.5);
    return `opacity: ${opacity}; filter: blur(${blur}px);`;
  }
</script>

<div class="lyrics-view">
  {#if lyrics.status === "loading"}
    <p class="status">Looking for lyrics…</p>
  {:else if isOff && (!doc || doc.status === "missing")}
    <p class="status">Internet lyrics are off</p>
    {#if !compact}
      <p class="hint">Turn them on in Settings to fetch lyrics from your sources.</p>
    {/if}
  {:else if doc?.reason === "network"}
    <p class="status">Couldn't reach the lyrics sources</p>
    <button type="button" class="action" onclick={refreshLyrics}>Try again</button>
  {:else if lyrics.status === "missing" || doc?.status === "missing"}
    <p class="status">No lyrics found for this song</p>
    {#if !compact}
      <p class="hint">Add more sources in Settings, or try again.</p>
    {/if}
    <button type="button" class="action" onclick={refreshLyrics}>Try again</button>
  {:else if doc}
    {#if stacked}
      <div bind:this={stackedEl} class="stacked-lines" role="log" aria-live="off">
        {#if showGapDots && current < 0}
          <div class="gap-dots stacked-dots" aria-label="Instrumental intro">
            <span></span><span></span><span></span>
          </div>
        {/if}
        {#each doc.lines as line, index (index)}
          {#if isSynced && !hideOffset}
            <button
              type="button"
              class={{
                line: true,
                seekable: canSeek,
                active: index === current,
                secondary: isSecondary(line),
                "has-words": index === current && currentWordStates !== null,
              }}
              onclick={() => seekToTimestamp(line.t)}
            >
              {#if index === current && currentWordStates}
                <span class="line-text">
                  {#each currentWordStates as word, wIdx (wIdx)}
                    <span
                      class={{ word: true, sung: word.sung, singing: word.singing }}
                      style:--w-fill={word.fill}
                      role="button"
                      tabindex="0"
                      onclick={(e) => {
                        e.stopPropagation();
                        seekToTimestamp(word.t);
                      }}
                      onkeydown={(e) => handleWordKey(e, word.t)}
                    >{word.s}</span>
                  {/each}
                </span>
              {:else}
                <span class="line-text">{line.s}</span>
              {/if}
              {#if subLineAt(index)}
                <span class="sub-line">{subLineAt(index)}</span>
              {/if}
            </button>
          {:else}
            <p class={{ line: true, secondary: isSecondary(line) }}>
              <span class="line-text">{line.s}</span>
              {#if subLineAt(index)}
                <span class="sub-line">{subLineAt(index)}</span>
              {/if}
            </p>
          {/if}
          {#if showGapDots && index === current}
            <div class="gap-dots stacked-dots" aria-label="Instrumental break">
              <span></span><span></span><span></span>
            </div>
          {/if}
        {/each}
      </div>
    {:else if isPlain}
      <p class="status">Lyrics aren't synced</p>
      <div class="lines" role="log" aria-live="off">
        {#each doc.lines as line, index (index)}
          <p class="line">
            <span class="line-text">{line.s}</span>
            {#if subLineAt(index)}
              <span class="sub-line">{subLineAt(index)}</span>
            {/if}
          </p>
        {/each}
      </div>
    {:else if windowed}
      <div
        class={{ karaoke: true, browsing: isBrowsing }}
        style:--slot={`${SLOT}px`}
        role="log"
        aria-live="off"
        onwheel={handleKaraokeWheel}
      >
        {#if showGapDots && current < 0 && !isBrowsing}
          <div class="gap-dots intro-dots" aria-label="Instrumental intro">
            <span></span><span></span><span></span>
          </div>
        {/if}
        {#each windowed.from < windowed.to ? Array.from({ length: windowed.to - windowed.from }, (_, i) => windowed.from + i) : [] as index (index)}
          <button
            type="button"
            class={{
              line: true,
              seekable: canSeek,
              active: index === current,
              past: current >= 0 && index < current,
              future: current < 0 || index > current,
              secondary: isSecondary(doc.lines[index]),
              "has-words": index === current && currentWordStates !== null,
            }}
            style={`transform: translate3d(0, ${offset(index)}px, 0) scale(${lineScale(index)}); ${reduced ? "transition-duration: 0ms;" : isBrowsing ? "transition-duration: 110ms;" : ""} ${lineStyle(index)}`}
            onclick={() => seekToTimestamp(doc.lines[index].t)}
          >
            {#if index === current && currentWordStates}
              <span class="line-text">
                {#each currentWordStates as word, wIdx (wIdx)}
                  <span
                    class={{ word: true, sung: word.sung, singing: word.singing }}
                    style:--w-fill={word.fill}
                    role="button"
                    tabindex="0"
                    onclick={(e) => {
                      e.stopPropagation();
                      seekToTimestamp(word.t);
                    }}
                    onkeydown={(e) => handleWordKey(e, word.t)}
                  >{word.s}</span>
                {/each}
              </span>
            {:else}
              <span class="line-text">{doc.lines[index].s}</span>
            {/if}
            {#if subLineAt(index)}
              <span class="sub-line">{subLineAt(index)}</span>
            {/if}
          </button>
        {/each}
        {#if showGapDots && current >= 0 && !isBrowsing}
          <div class="gap-dots break-dots" aria-label="Instrumental break">
            <span></span><span></span><span></span>
          </div>
        {/if}
      </div>
    {/if}
    {#if !compact && doc.lines.length > 0}
      <div class="footer-row">
        {#if doc.providerName}
          <p class="credit">via {doc.providerName}</p>
        {:else}
          <span></span>
        {/if}
        {#if isSynced && !hideOffset}
          <div class="offset-wrap">
            <div class="offset-ctrl" aria-label="Lyrics timing offset">
              <button
                type="button"
                class="offset-btn"
                title="Delay lyrics 1s (slower)"
                onclick={() => adjustLyricsOffset(-1000)}
              >−1s</button>
              <button
                type="button"
                class="offset-btn"
                title="Delay lyrics 0.25s"
                onclick={() => adjustLyricsOffset(-250)}
              >−.25s</button>
              <button
                type="button"
                class={{ "offset-readout": true, adjusted: offsetMs !== 0 }}
                title="Reset lyrics offset to 0 ms"
                onclick={() => resetLyricsOffset()}
              >{formatOffset(offsetMs)}</button>
              <button
                type="button"
                class="offset-btn"
                title="Advance lyrics 0.25s"
                onclick={() => adjustLyricsOffset(250)}
              >+.25s</button>
              <button
                type="button"
                class="offset-btn"
                title="Advance lyrics 1s (faster)"
                onclick={() => adjustLyricsOffset(1000)}
              >+1s</button>
            </div>
            <button
              type="button"
              class={{ "offset-trigger": true, adjusted: offsetMs !== 0 }}
              aria-label={`Lyrics timing offset (${formatOffset(offsetMs)})`}
              title={`Lyrics timing (${formatOffset(offsetMs)})`}
            >
              <Icon name="clock" size={14} />
            </button>
          </div>
        {/if}
      </div>
    {/if}
  {/if}
</div>

<style>
  .lyrics-view {
    display: flex;
    flex-direction: column;
    gap: var(--space-2, 8px);
    height: 100%;
    min-height: 0;
    position: relative;
  }

  .status {
    font-size: 14px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.86);
    margin: 0;
  }

  .hint {
    font-size: 13px;
    color: rgba(255, 255, 255, 0.55);
    margin: 0;
  }

  /* Plain fallback: the classic scrolling list. */
  .lines {
    display: flex;
    flex-direction: column;
    gap: var(--space-2, 8px);
    min-height: 0;
    flex: 1;
    overflow-y: auto;
    scrollbar-width: thin;
    padding-right: 4px;
  }

  .stacked-lines {
    display: flex;
    flex-direction: column;
    gap: 18px;
    min-height: 0;
    flex: 1;
    overflow-y: auto;
    overflow-x: hidden;
    padding: 18px 6px 32px;
    scrollbar-width: none;
  }

  .stacked-lines::-webkit-scrollbar {
    display: none;
  }

  .stacked-lines .line {
    flex: 0 0 auto;
    width: 100%;
    margin: 0;
    padding: 0;
    border: 0;
    background: transparent;
    text-align: left;
    font: inherit;
    font-size: clamp(18px, 1.8vw, 24px);
    font-weight: 650;
    line-height: 1.35;
    overflow-wrap: break-word;
    color: rgba(255, 255, 255, 0.5);
    opacity: 0.5;
    transition: color 180ms ease, opacity 180ms ease;
  }

  .stacked-lines .line.secondary {
    text-align: right;
  }

  .stacked-lines .line.active {
    color: #fff;
    opacity: 1;
    text-shadow: 0 0 18px rgba(255, 255, 255, 0.24);
  }

  .seekable {
    cursor: pointer;
  }

  .seekable:focus-visible {
    outline: 2px solid var(--color-accent);
    outline-offset: 4px;
    border-radius: 8px;
  }

  /* Karaoke window: six slots tall, everything positioned by transform from
     the center. No scrolling, no scrollbar; edges fade instead of clipping. */
  .karaoke {
    position: relative;
    flex: none;
    height: calc(var(--slot) * 6);
    overflow: hidden;
    /* Horizontal breathing room so the active line's halo never clips. */
    padding: 0 18px;
    mask-image: linear-gradient(to bottom, transparent 0, #000 18%, #000 82%, transparent 100%);
    -webkit-mask-image: linear-gradient(to bottom, transparent 0, #000 18%, #000 82%, transparent 100%);
  }

  .line {
    margin: 0;
    font-size: clamp(17px, 1.6vw, 21px);
    font-weight: 600;
    letter-spacing: -0.01em;
    color: rgba(255, 255, 255, 0.42);
    transition:
      color 180ms ease,
      transform 180ms ease;
    transform-origin: left center;
  }

  .line.active {
    color: #ffffff;
    transform: scale(1.02);
  }

  /* Karaoke: every line is a centered slot; the active one grows, lines not
     yet sung blur back, sung lines dim out. */
  .karaoke .line {
    position: absolute;
    left: 18px;
    right: 18px;
    top: 50%;
    min-height: var(--slot);
    margin: 0;
    margin-top: calc(var(--slot) / -2);
    padding: 2px 0;
    border: 0;
    background: transparent;
    text-align: left;
    font: inherit;
    display: flex;
    flex-direction: column;
    justify-content: center;
    align-items: flex-start;
    font-size: clamp(22px, 2.2vw, 28px);
    font-weight: 700;
    line-height: 1.18;
    transform-origin: left center;
    will-change: transform, opacity;
    /* Silky BitChord/Apple Music spring glide: GPU transform + opacity, zero reflow. */
    transition:
      transform 520ms cubic-bezier(0.16, 1, 0.3, 1),
      color 360ms cubic-bezier(0.16, 1, 0.3, 1),
      filter 360ms ease,
      opacity 360ms ease;
  }

  .karaoke .line.secondary {
    justify-content: flex-end;
    text-align: right;
    transform-origin: right center;
  }

  .karaoke .line.past {
    opacity: 0.28;
  }

  .karaoke .line.future {
    opacity: 0.52;
    filter: blur(2px);
  }

  .karaoke .line.active {
    opacity: 1;
    filter: none;
    color: #ffffff;
    /* Soft static white halo on the sung line — no pulsing (no flicker). */
    text-shadow:
      0 0 14px rgba(255, 255, 255, 0.45),
      0 0 42px rgba(255, 255, 255, 0.22);
  }

  /* Per-word karaoke fill (Fase B + soft feathered edge Fase C): inline wrapper
     preserves syllable spaces even inside the flex `.karaoke .line` slot. */
  .line-text {
    display: inline;
    white-space: pre-wrap;
    overflow-wrap: break-word;
    max-width: 100%;
  }

  .karaoke .line.active.has-words,
  .stacked-lines .line.active.has-words {
    text-shadow: none;
  }

  .word {
    display: inline-block;
    white-space: pre;
    color: rgba(255, 255, 255, 0.42);
    background-image: linear-gradient(
      to right,
      #ffffff calc(var(--w-fill, 0%) - 6%),
      rgba(255, 255, 255, 0.42) calc(var(--w-fill, 0%) + 6%)
    );
    -webkit-background-clip: text;
    background-clip: text;
    -webkit-text-fill-color: transparent;
    transition: transform 180ms var(--ease-out);
  }

  .word.sung {
    -webkit-text-fill-color: #ffffff;
    color: #ffffff;
    background-image: none;
    text-shadow: 0 0 16px rgba(255, 255, 255, 0.34);
  }

  .word.singing {
    transform: translateY(-1px) scale(1.03);
    filter: drop-shadow(0 0 10px rgba(255, 255, 255, 0.4));
  }

  /* Instrumental intro/break pulsing dots */
  .gap-dots {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 4px 0;
    pointer-events: none;
    animation: gap-dots-in 240ms var(--ease-out) both;
  }

  @keyframes gap-dots-in {
    from {
      opacity: 0;
      transform: translateY(-50%) scale(0.92);
    }
    to {
      opacity: 1;
      transform: translateY(-50%) scale(1);
    }
  }

  .gap-dots span {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: rgba(255, 255, 255, 0.8);
    animation: gap-pulse 1.35s ease-in-out infinite;
  }

  .gap-dots span:nth-child(2) {
    animation-delay: 0.2s;
  }

  .gap-dots span:nth-child(3) {
    animation-delay: 0.4s;
  }

  .intro-dots {
    position: absolute;
    left: 18px;
    top: calc(50% - var(--slot) * 0.55);
    transform: translateY(-50%);
  }

  .break-dots {
    position: absolute;
    left: 18px;
    top: calc(50% + var(--slot));
    transform: translateY(-50%);
  }

  .stacked-dots {
    align-self: flex-start;
    animation: none;
  }

  @keyframes gap-pulse {
    0%,
    100% {
      opacity: 0.3;
      transform: scale(0.84);
    }
    50% {
      opacity: 1;
      transform: scale(1.08);
    }
  }

  .action {
    align-self: flex-start;
    border: 1px solid rgba(220, 240, 255, 0.24);
    border-radius: 999px;
    background: rgba(190, 222, 255, 0.12);
    color: var(--color-text-primary);
    font: inherit;
    font-size: 12.5px;
    font-weight: 600;
    padding: 6px 16px;
    cursor: pointer;
    transition:
      background-color var(--duration-fast) ease,
      border-color var(--duration-fast) ease;
  }

  .action:hover {
    background: rgba(210, 235, 255, 0.2);
    border-color: rgba(220, 240, 255, 0.34);
  }

  .footer-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    padding: 0 18px;
  }

  .credit {
    margin: 0;
    font-size: 11.5px;
    color: var(--color-text-muted);
    opacity: 0.72;
  }

  /* Hover/focus-revealed timing offset popover (flush to icon, same pattern as sound bar). */
  .offset-wrap {
    position: relative;
    display: inline-flex;
    align-items: center;
  }

  .offset-trigger {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--color-text-muted);
    cursor: pointer;
    transition:
      background-color var(--duration-fast) ease,
      color var(--duration-fast) ease;
  }

  .offset-trigger.adjusted {
    color: var(--color-sky);
  }

  .offset-wrap:hover .offset-trigger,
  .offset-wrap:has(:focus-visible) .offset-trigger {
    background: rgba(210, 235, 255, 0.16);
    color: var(--color-text-primary);
  }

  .offset-ctrl {
    position: absolute;
    right: 100%;
    top: 50%;
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 3px;
    border-radius: 999px;
    border: var(--glass-frost-border);
    background-color: rgba(14, 34, 56, 0.86);
    background-image: var(--glass-frost);
    backdrop-filter: var(--glass-frost-blur);
    -webkit-backdrop-filter: var(--glass-frost-blur);
    box-shadow: var(--glass-frost-shadow);
    white-space: nowrap;
    opacity: 0;
    pointer-events: none;
    transform: translateY(-50%) translateX(6px) scale(0.96);
    transition:
      opacity 150ms var(--ease-out),
      transform 150ms var(--ease-out);
  }

  .offset-wrap:hover .offset-ctrl,
  .offset-wrap:has(:focus-visible) .offset-ctrl {
    opacity: 1;
    pointer-events: auto;
    transform: translateY(-50%) translateX(0) scale(1);
  }

  .offset-btn,
  .offset-readout {
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--color-text-secondary);
    font: inherit;
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    padding: 3px 7px;
    cursor: pointer;
    transition:
      background-color var(--duration-fast) ease,
      color var(--duration-fast) ease;
  }

  .offset-btn:hover,
  .offset-readout:hover {
    background: rgba(210, 235, 255, 0.16);
    color: var(--color-text-primary);
  }

  .offset-readout {
    min-width: 52px;
    text-align: center;
    font-weight: 600;
  }

  .offset-readout.adjusted {
    color: var(--color-sky);
  }

  .sub-line {
    display: block;
    max-width: 100%;
    margin-top: 5px;
    font-size: 0.56em;
    font-weight: 500;
    line-height: 1.35;
    letter-spacing: 0;
    color: rgba(186, 230, 255, 0.84);
    text-shadow: none;
    white-space: normal;
    overflow-wrap: break-word;
  }

  .karaoke .sub-line {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .line.active .sub-line {
    color: rgba(186, 230, 255, 0.94);
  }

  .karaoke .line.secondary {
    align-items: flex-end;
  }

  @media (prefers-reduced-motion: reduce) {
    .line,
    .word,
    .gap-dots span,
    .offset-ctrl,
    .karaoke .line,
    .karaoke .line.future,
    .karaoke .line.active {
      transition: none !important;
      animation: none !important;
      filter: none !important;
      transform: none !important;
    }
  }
</style>
