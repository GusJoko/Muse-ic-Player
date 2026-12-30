<script lang="ts">
  import { onMount } from "svelte";
  import { cubicOut } from "svelte/easing";
  import { fade } from "svelte/transition";

  import Icon from "$lib/components/ui/Icon.svelte";
  import LyricsView from "$lib/components/lyrics/LyricsView.svelte";
  import TrackArtwork from "$lib/components/ui/TrackArtwork.svelte";
  import { formatTime, sizedThumbUrl } from "$lib/format";
  import { jumpToQueue, removeQueueItem } from "$lib/services/tauri/playback";
  import { artworkUrl } from "$lib/stores/artwork.svelte";
  import { library } from "$lib/stores/library.svelte";
  import { lyricsSettings, setLyricsAssistMode } from "$lib/stores/lyrics.svelte";
  import type { LyricsAssistMode } from "$lib/services/tauri/lyrics";
  import { playback, playerUi, runPlaybackCommand } from "$lib/stores/playback.svelte";
  import type { Track } from "$lib/types/library";

  let { panel, open = false }: { panel: "queue" | "lyrics"; open?: boolean } = $props();
  const current = $derived(playback.state);
  const activeIndex = $derived(current.queueIndex);
  const trackById = $derived.by(() => {
    const map = new Map<number, Track>();
    for (const track of library.tracks) map.set(track.id, track);
    return map;
  });
  const activeItem = $derived(activeIndex !== null ? (current.queue[activeIndex] ?? null) : null);
  const activeTrack = $derived(current.trackId !== null ? (trackById.get(current.trackId) ?? null) : null);
  const ambientUrl = $derived(
    sizedThumbUrl(activeItem?.thumbnailUrl ?? null, 160) ?? artworkUrl(activeTrack?.artworkId ?? null),
  );
  const queueRows = $derived(current.queue.map((item, index) => ({
    item,
    index,
    meta: trackById.get(item.id) ?? null,
  })));

  const ASSIST_OPTIONS: { id: LyricsAssistMode; label: string }[] = [
    { id: "off", label: "Original" },
    { id: "romaji", label: "Romaji" },
    { id: "id", label: "ID" },
    { id: "en", label: "EN" },
  ];

  let translateOpen = $state(false);
  let translateWrapEl = $state<HTMLDivElement | null>(null);
  let reduced = $state(false);

  $effect(() => {
    if (!open || panel !== "lyrics") translateOpen = false;
  });

  $effect(() => {
    if (!translateOpen) return;
    const onPointerDown = (e: PointerEvent) => {
      if (translateWrapEl && !translateWrapEl.contains(e.target as Node)) {
        translateOpen = false;
      }
    };
    window.addEventListener("pointerdown", onPointerDown);
    return () => window.removeEventListener("pointerdown", onPointerDown);
  });
  onMount(() => {
    const mq = window.matchMedia("(prefers-reduced-motion: reduce)");
    reduced = mq.matches;
    const onChange = (e: MediaQueryListEvent) => (reduced = e.matches);
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  });

  function closePanel(): void {
    playerUi.sidePanel = null;
  }
</script>

<aside class={{ "side-panel": true, "lyrics-panel": panel === "lyrics", "has-ambient": open && !!ambientUrl, open }} aria-label={panel === "queue" ? "Queue" : "Lyrics"}>
  {#if open && ambientUrl}
    <div class="ambient-wrap" aria-hidden="true">
      {#key current.trackId}
        <img
          src={ambientUrl}
          alt=""
          decoding="async"
          referrerpolicy="no-referrer"
          class="ambient-layer"
          in:fade={{ duration: reduced ? 0 : 420, easing: cubicOut }}
          out:fade={{ duration: reduced ? 0 : 280, easing: cubicOut }}
        />
      {/key}
      <div class="ambient-scrim"></div>
    </div>
  {/if}
  <header class="panel-header">
    <div class="mode-switch" role="tablist" aria-label="Side panel view">
      <button
        type="button"
        role="tab"
        aria-selected={panel === "lyrics"}
        class={{ "mode-pill": true, active: panel === "lyrics" }}
        onclick={() => (playerUi.sidePanel = "lyrics")}
      >
        Lyrics
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={panel === "queue"}
        class={{ "mode-pill": true, active: panel === "queue" }}
        onclick={() => (playerUi.sidePanel = "queue")}
      >
        Queue
      </button>
    </div>
    <div class="header-actions">
      {#if panel === "lyrics"}
        <div class="sp-translate-wrap" bind:this={translateWrapEl}>
          <button
            type="button"
            class={{
              close: true,
              "tr-active": translateOpen,
              "tr-tinted": !translateOpen && lyricsSettings.assistMode !== "off",
            }}
            aria-label="Lyrics romanization and translation"
            aria-expanded={translateOpen}
            title="Lyrics translation / Romaji"
            onclick={() => (translateOpen = !translateOpen)}
          >
            <Icon name="languages" size={15} />
          </button>
          {#if translateOpen}
            <div class="sp-translate-pop" role="group" aria-label="Lyrics mode">
              {#each ASSIST_OPTIONS as opt (opt.id)}
                <button
                  type="button"
                  class={{ "sp-tr-opt": true, active: lyricsSettings.assistMode === opt.id }}
                  onclick={() => {
                    setLyricsAssistMode(opt.id);
                    translateOpen = false;
                  }}
                >
                  {opt.label}
                </button>
              {/each}
            </div>
          {/if}
        </div>
      {/if}
      <button type="button" class="close" aria-label="Close panel" title="Close (Esc)" onclick={closePanel}>
        <Icon name="close" size={16} />
      </button>
    </div>
  </header>

  <div class="panel-body">
    {#if open && panel === "lyrics"}
      <LyricsView compact stacked />
    {:else if panel === "lyrics"}
      <!-- Unmounted while closed to prevent hidden 60fps rAF work -->
    {:else if current.queue.length === 0}
      <div class="empty">
        <Icon name="queue" size={28} />
        <strong>Queue is empty</strong>
        <span>Play a track to build your up-next list.</span>
      </div>
    {:else}
      <ol class="queue-list">
        {#each queueRows as row (`${row.item.id}-${row.index}`)}
          <li class={{ current: row.index === activeIndex, smart: Boolean(row.item.recommended) }}>
            <button type="button" class="queue-item" onclick={() => void runPlaybackCommand(() => jumpToQueue(row.index))}>
              <span class="index">{row.index === activeIndex ? "•" : row.index + 1}</span>
              <span class="cover">
                {#if row.meta || row.item.thumbnailUrl}
                  <TrackArtwork track={row.meta} thumbnailUrl={row.item.thumbnailUrl} />
                {:else}
                  <Icon name="music" size={14} />
                {/if}
              </span>
              <span class="copy">
                <span class="title-line">
                  <strong>{row.item.title}</strong>
                  {#if row.item.recommended}
                    <span class="smart-tag" title="Added by Smart Shuffle">
                      <Icon name="sparkles" size={10} />
                      <span>Smart</span>
                    </span>
                  {/if}
                </span>
                <small>{row.item.artist ?? "Unknown artist"}</small>
              </span>
              <span class="duration">{formatTime(row.item.durationMs ?? 0)}</span>
            </button>
            <button type="button" class="remove" aria-label={`Remove ${row.item.title}`} title="Remove from queue" onclick={() => void runPlaybackCommand(() => removeQueueItem(row.index))}>
              <Icon name="x" size={14} />
            </button>
          </li>
        {/each}
      </ol>
    {/if}
  </div>
</aside>

<style>
  /* Liquid Glass overlay: transparent frost that picks up the colour behind
     it, never an opaque dark box (see DESIGN.md → Liquid Glass). */
  .side-panel {
    position: relative;
    display: flex;
    flex-direction: column;
    min-width: 0;
    height: 100%;
    overflow: hidden;
    background: var(--glass-frost);
    backdrop-filter: var(--glass-frost-blur);
    -webkit-backdrop-filter: var(--glass-frost-blur);
    border-left: var(--glass-frost-border);
    box-shadow: -18px 0 44px rgba(0, 8, 20, 0.45);
  }
  .side-panel.has-ambient {
    background: #081522;
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
  }
  .ambient-wrap { position: absolute; inset: 0; overflow: hidden; pointer-events: none; z-index: 0; contain: strict; }
  .ambient-layer { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; filter: blur(32px) saturate(1.45) brightness(0.86); transform: scale(1.24); }
  .ambient-scrim { position: absolute; inset: 0; background: linear-gradient(180deg, rgba(8, 21, 34, 0.42), rgba(8, 21, 34, 0.62)); }
  :global([data-reduce-blur="true"]) .ambient-layer { filter: blur(20px) saturate(1.25) brightness(0.8); }
  /* Full-height sheet: the panel now reaches the window top, so the header
     clears the native window controls (z-index above the panel) on the right. */
  .panel-header {
    position: relative;
    z-index: 20;
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 14px 128px 12px 14px;
    border-bottom: 1px solid rgba(220, 240, 255, 0.14);
  }
  .mode-switch {
    -webkit-appearance: none;
    appearance: none;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px;
    border-radius: 999px;
    background: rgba(190, 222, 255, 0.12);
    border: 1px solid rgba(220, 240, 255, 0.22);
    backdrop-filter: blur(18px) saturate(160%);
    -webkit-backdrop-filter: blur(18px) saturate(160%);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.22);
  }
  .mode-pill {
    -webkit-appearance: none;
    appearance: none;
    height: 26px;
    padding: 0 12px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: var(--color-text-secondary);
    font-size: 12px;
    font-weight: 600;
    transition:
      background-color var(--duration-fast) ease,
      color var(--duration-fast) ease;
  }
  .mode-pill:hover {
    background: rgba(210, 235, 255, 0.14);
    color: var(--color-text-primary);
  }
  .mode-pill.active {
    background: #f2f8ff;
    color: #081522;
    box-shadow: 0 2px 8px rgba(0, 8, 20, 0.28);
  }
  .lyrics-panel .panel-body { padding-top: 12px; }
  .close,
  .remove {
    -webkit-appearance: none;
    appearance: none;
    display: grid;
    place-items: center;
    border: 1px solid transparent;
    border-radius: 50%;
    background: transparent;
    color: var(--color-text-secondary);
    transition:
      background-color var(--duration-fast) ease,
      border-color var(--duration-fast) ease,
      color var(--duration-fast) ease;
  }
  .close { width: 34px; height: 34px; }
  .close:hover,
  .remove:hover {
    background: rgba(210, 235, 255, 0.16);
    border-color: rgba(142, 208, 255, 0.32);
    color: var(--color-text-primary);
  }
  .panel-body { position: relative; z-index: 1; min-height: 0; flex: 1; overflow: auto; padding: 12px; scrollbar-width: none; }
  .panel-body::-webkit-scrollbar { display: none; }
  .panel-body :global(.lyrics-view) { display: flex; flex-direction: column; min-height: 100%; height: 100%; overflow: hidden; }
  .queue-list { list-style: none; display: flex; flex-direction: column; gap: 3px; margin: 0; padding: 0; }
  li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 28px;
    align-items: center;
    border-radius: 10px;
    border: 1px solid transparent;
    content-visibility: auto;
    contain-intrinsic-size: auto 58px;
    transition:
      background-color var(--duration-fast) ease,
      border-color var(--duration-fast) ease;
  }
  li:hover { background: rgba(210, 235, 255, 0.08); }
  li.current {
    background: rgba(190, 222, 255, 0.16);
    border-color: rgba(142, 208, 255, 0.28);
  }
  li.smart:not(.current) {
    background: rgba(56, 189, 248, 0.08);
    border-color: rgba(125, 211, 252, 0.16);
  }
  .title-line {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .title-line strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .smart-tag {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    flex-shrink: 0;
    padding: 1px 6px;
    border-radius: 999px;
    background: rgba(56, 189, 248, 0.2);
    color: var(--color-sky);
    font-size: 10px;
    font-weight: 700;
    line-height: 1.4;
  }
  .queue-item {
    -webkit-appearance: none;
    appearance: none;
    display: grid;
    grid-template-columns: 22px 42px minmax(0, 1fr) auto;
    align-items: center;
    gap: 9px;
    min-width: 0;
    padding: 8px 5px;
    border: 0;
    background: transparent;
    color: var(--color-text-primary);
    text-align: left;
  }
  .index { color: var(--color-text-muted); font-size: 12px; text-align: center; }
  li.current .index { color: var(--color-sky); }
  .cover {
    position: relative;
    display: grid;
    place-items: center;
    width: 42px;
    height: 42px;
    overflow: hidden;
    border-radius: 8px;
    background: rgba(190, 222, 255, 0.12);
    border: 1px solid rgba(220, 240, 255, 0.18);
    color: var(--color-text-secondary);
  }
  .cover :global(img) { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  .copy { display: flex; flex-direction: column; min-width: 0; }
  .copy strong, .copy small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .copy strong { font-size: 13px; font-weight: 600; }
  .copy small, .duration { color: var(--color-text-secondary); font-size: 11px; }
  .duration { font-variant-numeric: tabular-nums; }
  .remove { width: 28px; height: 28px; }
  .empty { display: grid; place-items: center; gap: 10px; min-height: 220px; color: var(--color-text-secondary); text-align: center; }
  .empty strong { color: var(--color-text-primary); }
  .empty span { max-width: 22ch; font-size: 13px; }
  .header-actions { display: flex; align-items: center; gap: 6px; }
  .sp-translate-wrap { position: relative; }
  .close.tr-active { color: #fff; background: rgba(255, 255, 255, 0.2); border-color: rgba(255, 255, 255, 0.3); }
  .close.tr-tinted { color: var(--color-sky); }
  .sp-translate-pop {
    position: absolute;
    right: -52px;
    top: calc(100% + 10px);
    z-index: 40;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 4px;
    border-radius: 999px;
    background: rgba(18, 36, 56, 0.62);
    background-image: linear-gradient(180deg, rgba(255, 255, 255, 0.2), rgba(255, 255, 255, 0.06));
    backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    -webkit-backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    border: 1px solid rgba(255, 255, 255, 0.34);
    box-shadow:
      0 14px 34px rgba(0, 8, 20, 0.48),
      inset 0 1px 0 rgba(255, 255, 255, 0.36);
    white-space: nowrap;
  }
  .sp-tr-opt {
    -webkit-appearance: none;
    appearance: none;
    height: 28px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    color: rgba(242, 248, 255, 0.84);
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    padding: 0 12px;
    cursor: pointer;
    transition: background-color 140ms ease, color 140ms ease;
  }
  .sp-tr-opt:hover { background: rgba(255, 255, 255, 0.16); color: #fff; }
  .sp-tr-opt.active {
    background: #f2f8ff;
    color: #081522;
    box-shadow: 0 2px 10px rgba(0, 8, 20, 0.3);
  }
  @media (prefers-reduced-motion: reduce) { .side-panel { transition: none; } }
</style>
