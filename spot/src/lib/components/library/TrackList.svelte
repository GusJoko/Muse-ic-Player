<script lang="ts">
  import AddToPlaylistMenu from "$lib/components/library/AddToPlaylistMenu.svelte";
  import Icon from "$lib/components/ui/Icon.svelte";
  import TrackArtwork from "$lib/components/ui/TrackArtwork.svelte";
  import { formatDuration } from "$lib/format";
  import { favorites, toggleFavorite } from "$lib/stores/favorites.svelte";
  import type { Track } from "$lib/types/library";

  let {
    tracks,
    currentTrackId = null,
    onplay,
    onaddToQueue,
    showAlbum = true,
    onremove = null,
    onmove = null,
    onreorder = null,
  }: {
    tracks: Track[];
    currentTrackId?: number | null;
    onplay: (index: number) => void;
    onaddToQueue?: (index: number) => void;
    showAlbum?: boolean;
    onremove?: ((track: Track) => void) | null;
    onmove?: ((index: number, delta: -1 | 1) => void) | null;
    onreorder?: ((from: number, to: number) => void) | null;
  } = $props();

  let dragIndex = $state<number | null>(null);
  let dropIndex = $state<number | null>(null);

  function handleDragStart(index: number, event: DragEvent): void {
    if (!onreorder) return;
    dragIndex = index;
    if (event.dataTransfer) {
      event.dataTransfer.effectAllowed = "move";
      event.dataTransfer.setData("text/plain", String(index));
    }
  }

  function handleDragOver(index: number, event: DragEvent): void {
    if (!onreorder || dragIndex === null || dragIndex === index) return;
    event.preventDefault();
    dropIndex = index;
  }

  function handleDrop(index: number, event: DragEvent): void {
    if (!onreorder) return;
    event.preventDefault();
    const from = dragIndex;
    dragIndex = null;
    dropIndex = null;
    if (from !== null && from !== index) onreorder(from, index);
  }

  function clearDrag(): void {
    dragIndex = null;
    dropIndex = null;
  }

  function subtitle(track: Track): string {
    const parts = [track.artist, showAlbum ? track.album : null].filter(Boolean);
    return parts.length > 0 ? parts.join(" · ") : track.extension.toUpperCase();
  }
</script>

<ol class="track-list">
  {#each tracks as track, index (track.id)}
    <li
      class={{
        row: true,
        current: currentTrackId === track.id,
        missing: !track.available,
        reorderable: onreorder !== null,
        dragging: dragIndex === index,
        "drop-before": dropIndex === index && dragIndex !== null && dragIndex > index,
        "drop-after": dropIndex === index && dragIndex !== null && dragIndex < index,
      }}
      draggable={onreorder !== null}
      ondragstart={(event) => handleDragStart(index, event)}
      ondragover={(event) => handleDragOver(index, event)}
      ondrop={(event) => handleDrop(index, event)}
      ondragend={clearDrag}
    >
      {#if onreorder}
        <span class="grip" aria-hidden="true" title="Drag to reorder">
          <Icon name="grip" size={14} />
        </span>
      {/if}

      <button
        type="button"
        class="play-area"
        disabled={!track.available}
        aria-label={track.available
          ? `Play ${track.title}`
          : `${track.title} (${track.source === "local" ? "missing file" : "provider off"})`}
        onclick={() => onplay(index)}
      >
        <span class="artwork" aria-hidden="true">
          <TrackArtwork {track} thumbnailUrl={track.thumbnailUrl ?? null} />
        </span>

        <span class="number" aria-hidden="true">
          {#if currentTrackId === track.id}
            <Icon name="music" size={14} />
          {:else}
            {index + 1}
          {/if}
        </span>

        <span class="title-wrapper">
          <span class="name">{track.title}</span>
          <span class="sub">{subtitle(track)}</span>
        </span>
      </button>

      {#if !track.available}
        <span class="badge">{track.source === "local" ? "Missing file" : "Provider off"}</span>
      {/if}

      <span class="duration">{formatDuration(track.durationMs)}</span>

      <div class="tools">
        <button
          type="button"
          class={{ icon: true, liked: favorites.ids.has(track.id) }}
          aria-label={favorites.ids.has(track.id) ? "Remove from Liked Songs" : "Add to Liked Songs"}
          aria-pressed={favorites.ids.has(track.id)}
          title={favorites.ids.has(track.id) ? "Remove from Liked Songs" : "Add to Liked Songs"}
          onclick={() => void toggleFavorite(track.id)}
        >
          <Icon name={favorites.ids.has(track.id) ? "heart-filled" : "heart"} size={16} />
        </button>

        {#if !onremove && track.available}
          <AddToPlaylistMenu trackId={track.id} trackTitle={track.title} direction="down" align="right" size={15} />
        {/if}

        {#if onmove}
          <button
            type="button"
            class="icon"
            aria-label="Move up"
            title="Move up"
            disabled={index === 0}
            onclick={() => onmove?.(index, -1)}
          >
            <Icon name="arrow-up" size={15} />
          </button>
          <button
            type="button"
            class="icon"
            aria-label="Move down"
            title="Move down"
            disabled={index === tracks.length - 1}
            onclick={() => onmove?.(index, 1)}
          >
            <Icon name="arrow-down" size={15} />
          </button>
        {/if}

        {#if onaddToQueue}
          <button
            type="button"
            class="icon"
            aria-label="Add to queue"
            title="Add to queue"
            onclick={() => onaddToQueue(index)}
          >
            <Icon name="plus" size={15} />
          </button>
        {/if}

        {#if onremove}
          <button
            type="button"
            class="icon"
            aria-label="Remove from playlist"
            title="Remove from playlist"
            onclick={() => onremove?.(track)}
          >
            <Icon name="x" size={15} />
          </button>
        {/if}
      </div>
    </li>
  {/each}
</ol>

<style>
  .track-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .row {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 4px var(--space-2);
    border-radius: var(--radius-sm);
    transition: background-color var(--duration-fast) ease;
    min-width: 0;
    content-visibility: auto;
    contain-intrinsic-size: auto 52px;
  }

  .row:focus-within,
  .row:has(:global([aria-expanded="true"])) {
    z-index: 40;
  }

  .row:hover {
    background: rgba(190, 222, 255, 0.08);
  }

  .row.current {
    background: rgba(142, 208, 255, 0.14);
  }

  .row.missing {
    opacity: 0.65;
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
    width: 18px;
    flex-shrink: 0;
    color: var(--color-text-muted);
    cursor: grab;
    opacity: 0.55;
  }

  .row:hover .grip {
    opacity: 1;
  }

  .play-area {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 2px 0;
    border: none;
    background: transparent;
    color: inherit;
    text-align: left;
    cursor: pointer;
  }

  .play-area:disabled {
    cursor: default;
  }

  .artwork {
    width: 40px;
    height: 40px;
    flex-shrink: 0;
    border-radius: 6px;
    overflow: hidden;
    background: rgba(190, 222, 255, 0.1);
    color: var(--color-text-secondary);
    display: grid;
    place-items: center;
  }

  .number {
    width: 24px;
    flex-shrink: 0;
    text-align: center;
    color: var(--color-text-muted);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }

  .row.current .number {
    color: var(--color-sky);
  }

  .title-wrapper {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 13.5px;
    font-weight: 600;
    color: var(--color-text-primary);
    line-height: 1.3;
  }

  .row.current .name {
    color: var(--color-sky);
  }

  .sub {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--color-text-secondary);
    font-size: 11.5px;
    font-weight: 500;
  }

  .duration {
    width: 48px;
    flex-shrink: 0;
    text-align: right;
    color: var(--color-text-muted);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .tools {
    display: flex;
    gap: 2px;
    align-items: center;
    flex-shrink: 0;
  }

  .tools .icon {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    flex-shrink: 0;
    padding: 0;
    border: none;
    border-radius: 50%;
    background: transparent;
    color: var(--color-text-secondary);
    list-style: none;
    cursor: pointer;
    transition:
      background-color var(--duration-fast) ease,
      color var(--duration-fast) ease;
  }

  .tools .icon::-webkit-details-marker {
    display: none;
  }

  .tools .icon:hover:not(:disabled) {
    background: rgba(210, 235, 255, 0.16);
    color: var(--color-text-primary);
  }

  .tools .icon:disabled {
    opacity: 0.3;
    cursor: default;
  }

  .tools .icon.liked {
    opacity: 1;
    color: var(--color-sky-strong);
  }

  .badge {
    padding: 2px 8px;
    border-radius: 999px;
    border: 1px solid rgba(220, 240, 255, 0.22);
    background: rgba(190, 222, 255, 0.1);
    color: var(--color-text-secondary);
    font-size: 11px;
    font-weight: 600;
    white-space: nowrap;
    flex-shrink: 0;
  }
</style>
