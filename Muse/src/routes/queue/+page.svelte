<script lang="ts">
  import EmptyState from "$lib/components/library/EmptyState.svelte";
  import PageHeader from "$lib/components/library/PageHeader.svelte";
  import Icon from "$lib/components/ui/Icon.svelte";
  import TrackArtwork from "$lib/components/ui/TrackArtwork.svelte";
  import { formatDuration } from "$lib/format";
  import {
    clearQueue,
    jumpToQueue,
    moveQueueItem,
    pausePlayback,
    removeQueueItem,
    resumePlayback,
  } from "$lib/services/tauri/playback";
  import { library } from "$lib/stores/library.svelte";
  import { playback, runPlaybackCommand } from "$lib/stores/playback.svelte";
  import type { Track } from "$lib/types/library";

  const current = $derived(playback.state);
  const queue = $derived(current.queue);
  const activeIndex = $derived(current.queueIndex);
  const isPlaying = $derived(current.status === "playing");
  const isActive = $derived(current.status === "playing" || current.status === "paused");
  const activeItem = $derived(activeIndex !== null ? (queue[activeIndex] ?? null) : null);

  const trackById = $derived.by(() => {
    const map = new Map<number, Track>();
    for (const track of library.tracks) map.set(track.id, track);
    return map;
  });

  const activeTrack = $derived(activeItem ? (trackById.get(activeItem.id) ?? null) : null);
  const queueRows = $derived(
    queue.map((item, index) => ({
      item,
      index,
      meta: trackById.get(item.id) ?? null,
      isCurrent: index === activeIndex,
    })),
  );
  const totalMs = $derived(queue.reduce((sum, item) => sum + (item.durationMs ?? 0), 0));

  const subtitle = $derived.by(() => {
    if (queue.length === 0) return "Nothing queued yet";
    const count = `${queue.length} ${queue.length === 1 ? "track" : "tracks"}`;
    const duration = totalMs > 0 ? formatDuration(totalMs) : "";
    return duration ? `${count} · ${duration}` : count;
  });

  let dragIndex = $state<number | null>(null);
  let dropIndex = $state<number | null>(null);

  function togglePlay(): void {
    void runPlaybackCommand(() => (isPlaying ? pausePlayback() : resumePlayback()));
  }

  function handleMove(from: number, to: number): void {
    if (from === to || to < 0 || to >= queue.length) return;
    void runPlaybackCommand(() => moveQueueItem(from, to));
  }

  function handleDragStart(index: number, event: DragEvent): void {
    dragIndex = index;
    if (event.dataTransfer) {
      event.dataTransfer.effectAllowed = "move";
      event.dataTransfer.setData("text/plain", String(index));
    }
  }

  function handleDragOver(index: number, event: DragEvent): void {
    if (dragIndex === null || dragIndex === index) return;
    event.preventDefault();
    dropIndex = index;
  }

  function handleDrop(index: number, event: DragEvent): void {
    event.preventDefault();
    const from = dragIndex;
    dragIndex = null;
    dropIndex = null;
    if (from !== null && from !== index) handleMove(from, index);
  }

  function clearDrag(): void {
    dragIndex = null;
    dropIndex = null;
  }
</script>

<section class="queue-page">
  <PageHeader title="Queue" {subtitle}>
    <button
      type="button"
      class="ghost"
      disabled={queue.length === 0}
      onclick={() => void runPlaybackCommand(clearQueue)}
    >
      <Icon name="trash" size={14} /> Clear queue
    </button>
  </PageHeader>

  {#if playback.error}
    <p class="error" role="alert">{playback.error.message}</p>
  {/if}

  {#if queue.length === 0}
    <EmptyState
      icon="queue"
      title="Your queue is empty"
      body="Play a track, album, or playlist to build your up-next list."
    >
      <div class="empty-actions">
        <a class="button" href="/library">Browse Library</a>
        <a class="button ghost" href="/playlists">Open Playlists</a>
      </div>
    </EmptyState>
  {:else}
    {#if activeItem}
      <section class="now-card" aria-label="Now playing">
        <span class="now-cover" aria-hidden="true">
          {#if activeTrack || activeItem.thumbnailUrl}
            <TrackArtwork track={activeTrack} thumbnailUrl={activeItem.thumbnailUrl} />
          {:else}
            <Icon name="music" size={22} />
          {/if}
        </span>
        <div class="now-meta">
          <span class="now-status">
            {isPlaying ? "Now playing" : current.status === "paused" ? "Paused" : "Loaded"}
          </span>
          <h2 title={activeItem.title}>{activeItem.title}</h2>
          <p>{[activeItem.artist, activeTrack?.album].filter(Boolean).join(" · ") || "Unknown artist"}</p>
        </div>
        {#if activeTrack}
          <span class="format-badge">{activeTrack.extension.toUpperCase()}</span>
        {/if}
        <button
          type="button"
          class="play-btn"
          aria-label={isPlaying ? "Pause" : "Play"}
          title={isPlaying ? "Pause" : "Play"}
          disabled={!isActive}
          onclick={togglePlay}
        >
          <Icon name={isPlaying ? "pause" : "play"} size={18} />
        </button>
      </section>
    {/if}

    <section class="list-section" aria-label="Queue tracks">
      <div class="section-head">
        <h2>Up next &amp; queue</h2>
        <span class="hint">Drag rows or use arrows to reorder</span>
      </div>

      <ol class="queue-list">
        {#each queueRows as { item, index, meta, isCurrent } (`${item.id}-${index}`)}
          <li
            class={{
              row: true,
              current: isCurrent,
              dragging: dragIndex === index,
              "drop-before": dropIndex === index && dragIndex !== null && dragIndex > index,
              "drop-after": dropIndex === index && dragIndex !== null && dragIndex < index,
            }}
            draggable="true"
            ondragstart={(event) => handleDragStart(index, event)}
            ondragover={(event) => handleDragOver(index, event)}
            ondrop={(event) => handleDrop(index, event)}
            ondragend={clearDrag}
          >
            <span class="grip" aria-hidden="true" title="Drag to reorder">
              <Icon name="grip" size={14} />
            </span>

            <button
              type="button"
              class="jump"
              aria-current={isCurrent ? "true" : undefined}
              title={`Play ${item.title}`}
              onclick={() => void runPlaybackCommand(() => jumpToQueue(index))}
            >
              <span class="index" aria-hidden="true">
                {#if isCurrent}
                  <Icon name="music" size={14} />
                {:else}
                  {index + 1}
                {/if}
              </span>
              <span class="cover" aria-hidden="true">
                {#if meta || item.thumbnailUrl}
                  <TrackArtwork track={meta} thumbnailUrl={item.thumbnailUrl} />
                {:else}
                  <Icon name="music" size={15} />
                {/if}
              </span>
              <span class="text">
                <span class="name-line">
                  <span class="name">{item.title}</span>
                  {#if item.recommended}
                    <span class="smart-tag" title="Added by Smart Shuffle">
                      <Icon name="sparkles" size={10} />
                      <span>Smart</span>
                    </span>
                  {/if}
                </span>
                <span class="sub">{item.artist ?? "Unknown artist"}</span>
              </span>
              <span class="duration">{formatDuration(item.durationMs)}</span>
            </button>

            <div class="tools">
              <button
                type="button"
                class="icon"
                aria-label="Move up"
                title="Move up"
                disabled={index === 0}
                onclick={() => handleMove(index, index - 1)}
              >
                <Icon name="arrow-up" size={15} />
              </button>
              <button
                type="button"
                class="icon"
                aria-label="Move down"
                title="Move down"
                disabled={index === queue.length - 1}
                onclick={() => handleMove(index, index + 1)}
              >
                <Icon name="arrow-down" size={15} />
              </button>
              <button
                type="button"
                class="icon"
                aria-label="Remove from queue"
                title="Remove from queue"
                onclick={() => void runPlaybackCommand(() => removeQueueItem(index))}
              >
                <Icon name="x" size={15} />
              </button>
            </div>
          </li>
        {/each}
      </ol>
    </section>
  {/if}
</section>

<style>
  .queue-page {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
    padding-right: var(--space-2);
  }

  .error {
    padding: var(--space-3) var(--space-4);
    border-radius: var(--radius-sm);
    border: 1px solid rgba(255, 120, 120, 0.35);
    background: rgba(255, 90, 90, 0.12);
    color: #ffd9d9;
    font-size: 13px;
  }

  .empty-actions {
    display: flex;
    gap: var(--space-2);
    flex-wrap: wrap;
    justify-content: center;
  }

  .name-line {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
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

  .button,
  .ghost {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 36px;
    padding: 0 var(--space-4);
    border-radius: 999px;
    border: none;
    background: var(--color-accent);
    color: var(--color-accent-ink);
    font-size: 13px;
    font-weight: 600;
    box-shadow: 0 8px 20px rgba(0, 8, 20, 0.32);
    transition:
      background-color var(--duration-fast) ease,
      border-color var(--duration-fast) ease,
      filter var(--duration-fast) ease;
  }

  .button:hover:not(.ghost) {
    filter: brightness(1.06);
  }

  .ghost {
    border: 1px solid rgba(220, 240, 255, 0.24);
    background: rgba(190, 222, 255, 0.1);
    color: var(--color-text-primary);
    box-shadow: none;
  }

  .ghost:hover:not(:disabled) {
    background: rgba(210, 235, 255, 0.18);
    border-color: rgba(220, 240, 255, 0.34);
  }

  .ghost:disabled {
    opacity: 0.45;
  }

  .now-card {
    display: flex;
    align-items: center;
    gap: var(--space-4);
    padding: var(--space-4);
    border-radius: var(--radius-md);
    border: 1px solid rgba(220, 240, 255, 0.2);
    background: linear-gradient(145deg, rgba(190, 222, 255, 0.13), rgba(190, 222, 255, 0.06));
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.16);
  }

  .now-cover {
    position: relative;
    overflow: hidden;
    display: grid;
    place-items: center;
    width: 64px;
    height: 64px;
    flex-shrink: 0;
    border-radius: var(--radius-sm);
    border: 1px solid rgba(220, 240, 255, 0.16);
    background: rgba(190, 222, 255, 0.12);
    color: var(--color-text-secondary);
  }

  .now-meta {
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex: 1;
    min-width: 0;
  }

  .now-status {
    color: var(--color-sky);
    font-size: 12px;
    font-weight: 600;
  }

  .now-meta h2 {
    font-size: 18px;
    font-weight: 600;
    line-height: 1.25;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .now-meta p {
    color: var(--color-text-secondary);
    font-size: 13px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .format-badge {
    padding: 3px 9px;
    border-radius: 999px;
    border: 1px solid rgba(220, 240, 255, 0.22);
    background: rgba(190, 222, 255, 0.1);
    color: var(--color-text-secondary);
    font-size: 11px;
    font-weight: 600;
    flex-shrink: 0;
  }

  .play-btn {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    flex-shrink: 0;
    border: none;
    border-radius: 50%;
    background: var(--color-accent);
    color: var(--color-accent-ink);
    box-shadow: 0 8px 20px rgba(0, 8, 20, 0.36);
    transition: transform var(--duration-fast) ease;
  }

  .play-btn:hover:not(:disabled) {
    transform: scale(1.06);
  }

  .play-btn:active:not(:disabled) {
    transform: scale(0.95);
  }

  .play-btn:disabled {
    opacity: 0.5;
  }

  .list-section {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .section-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--space-3);
    padding: 0 var(--space-2);
  }

  .section-head h2 {
    font-size: 15px;
    font-weight: 600;
  }

  .hint {
    color: var(--color-text-muted);
    font-size: 12px;
  }

  .queue-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .row {
    position: relative;
    display: grid;
    grid-template-columns: 20px minmax(0, 1fr) auto;
    align-items: center;
    gap: var(--space-1);
    content-visibility: auto;
    contain-intrinsic-size: auto 54px;
    padding-left: var(--space-2);
    border-radius: var(--radius-sm);
    transition: background-color var(--duration-fast) ease;
  }

  .row:hover {
    background: rgba(190, 222, 255, 0.08);
  }

  .row.current {
    background: rgba(142, 208, 255, 0.14);
  }

  .row.dragging {
    opacity: 0.45;
  }

  .row.drop-before::before,
  .row.drop-after::after {
    content: "";
    position: absolute;
    left: var(--space-2);
    right: var(--space-2);
    height: 2px;
    border-radius: 1px;
    background: var(--color-sky);
  }

  .row.drop-before::before {
    top: -1px;
  }

  .row.drop-after::after {
    bottom: -1px;
  }

  .grip {
    display: grid;
    place-items: center;
    color: var(--color-text-muted);
    cursor: grab;
    opacity: 0.55;
  }

  .row:hover .grip {
    opacity: 1;
  }

  .jump {
    display: grid;
    grid-template-columns: 24px 36px minmax(0, 1fr) auto;
    align-items: center;
    gap: var(--space-3);
    width: 100%;
    padding: var(--space-2) var(--space-2);
    border: none;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--color-text-primary);
    text-align: left;
    font-size: 13.5px;
    font-weight: 500;
  }

  .index {
    display: grid;
    place-items: center;
    color: var(--color-text-muted);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }

  .row.current .index,
  .row.current .name {
    color: var(--color-sky);
  }

  .cover {
    position: relative;
    overflow: hidden;
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: 9px;
    background: rgba(190, 222, 255, 0.1);
    color: var(--color-text-secondary);
  }

  .text {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }

  .name,
  .sub {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sub {
    color: var(--color-text-secondary);
    font-size: 12px;
  }

  .duration {
    color: var(--color-text-muted);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }

  .tools {
    display: flex;
    align-items: center;
    gap: 2px;
    padding-right: var(--space-2);
    opacity: 0;
    transition: opacity var(--duration-fast) ease;
  }

  .row:hover .tools,
  .row:focus-within .tools {
    opacity: 1;
  }

  .icon {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border: none;
    border-radius: 50%;
    background: transparent;
    color: var(--color-text-secondary);
    transition: background-color var(--duration-fast) ease;
  }

  .icon:hover:not(:disabled) {
    background: rgba(210, 235, 255, 0.16);
    color: var(--color-text-primary);
  }

  .icon:disabled {
    opacity: 0.35;
  }

  @media (max-width: 720px) {
    .format-badge,
    .hint {
      display: none;
    }
  }
</style>
