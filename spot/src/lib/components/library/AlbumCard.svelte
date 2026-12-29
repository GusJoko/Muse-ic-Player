<script lang="ts">
  import { onMount } from "svelte";
  import { goto } from "$app/navigation";
  import { scale } from "svelte/transition";

  import Icon from "$lib/components/ui/Icon.svelte";
  import AlbumArtwork from "$lib/components/ui/AlbumArtwork.svelte";
  import { getAlbum } from "$lib/services/tauri/library";
  import { addToQueue } from "$lib/services/tauri/playback";
  import { playList } from "$lib/stores/playback.svelte";
  import type { AlbumSummary } from "$lib/types/library";

  let { album }: { album: AlbumSummary } = $props();

  let menuOpen = $state(false);
  let cardEl = $state<HTMLAnchorElement | null>(null);

  onMount(() => {
    const onPointerDown = (e: PointerEvent) => {
      if (menuOpen && cardEl && !cardEl.contains(e.target as Node)) {
        menuOpen = false;
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (menuOpen && e.key === "Escape") {
        e.stopPropagation();
        menuOpen = false;
      }
    };
    window.addEventListener("pointerdown", onPointerDown, true);
    window.addEventListener("keydown", onKey, true);
    return () => {
      window.removeEventListener("pointerdown", onPointerDown, true);
      window.removeEventListener("keydown", onKey, true);
    };
  });

  // The menu morphs out of the three-dot button (scale from its corner).
  async function playAlbum(): Promise<void> {
    menuOpen = false;
    const detail = await getAlbum(album.id);
    if (detail) void playList(detail.tracks, 0);
  }

  async function queueAlbum(): Promise<void> {
    menuOpen = false;
    const detail = await getAlbum(album.id);
    if (detail) for (const track of detail.tracks) void addToQueue(track.id);
  }
</script>

<a class="album-card" bind:this={cardEl} href={`/albums/${album.id}`}>
  <span class="cover">
    <Icon name="disc" size={34} />
    <AlbumArtwork artworkId={album.artworkId} />
  </span>
  <span class="title" title={album.title}>{album.title}</span>
  <span class="meta">
    {album.artist ?? "Unknown artist"}{#if album.year}
      · {album.year}{/if} · {album.trackCount}
    {album.trackCount === 1 ? "track" : "tracks"}
  </span>

  <button
    type="button"
    class={{ "more-btn": true, on: menuOpen }}
    aria-label={`Options for ${album.title}`}
    aria-expanded={menuOpen}
    onclick={(e) => {
      e.preventDefault();
      e.stopPropagation();
      menuOpen = !menuOpen;
    }}
  >
    <Icon name="more" size={16} />
  </button>

  {#if menuOpen}
    <div
      class="menu glass"
      transition:scale={{ start: 0.8, duration: 180 }}
      role="menu"
      aria-label={`Options for ${album.title}`}
    >
      <button type="button" role="menuitem" onclick={(e) => { e.preventDefault(); void playAlbum(); }}>
        <Icon name="play" size={14} /> Play album
      </button>
      <button type="button" role="menuitem" onclick={(e) => { e.preventDefault(); void queueAlbum(); }}>
        <Icon name="queue" size={14} /> Add to queue
      </button>
      <button
        type="button"
        role="menuitem"
        onclick={(e) => {
          e.preventDefault();
          e.stopPropagation();
          menuOpen = false;
          void goto(`/albums/${album.id}`);
        }}
      >
        <Icon name="arrow-right" size={14} /> Open album
      </button>
    </div>
  {/if}
</a>

<style>
  .album-card {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    min-width: 0;
  }

  .cover {
    position: relative;
    overflow: hidden;
    display: grid;
    place-items: center;
    width: 100%;
    aspect-ratio: 1 / 1;
    margin-bottom: var(--space-2);
    border-radius: var(--radius-md);
    border: 1px solid rgba(220, 240, 255, 0.14);
    background: rgba(190, 222, 255, 0.08);
    color: var(--color-text-secondary);
    transition:
      transform var(--duration-normal) ease,
      box-shadow var(--duration-normal) ease;
  }

  .album-card:hover .cover {
    transform: translateY(-2px);
    box-shadow: 0 14px 30px rgba(0, 8, 20, 0.42);
  }

  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 14px;
    font-weight: 600;
  }

  .meta {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--color-text-secondary);
    font-size: 12.5px;
    font-weight: 500;
  }

  /* Three-dot option button; the menu morphs from it. */
  .more-btn {
    position: absolute;
    top: 8px;
    right: 8px;
    z-index: 2;
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border: 1px solid rgba(220, 240, 255, 0.24);
    border-radius: 50%;
    background: rgba(14, 34, 56, 0.9);
    color: var(--color-text-primary);
    opacity: 0;
    transition:
      opacity var(--duration-fast) ease,
      background-color var(--duration-fast) ease,
      border-color var(--duration-fast) ease,
      transform var(--duration-fast) var(--ease-liquid);
  }

  .album-card:hover .more-btn,
  .more-btn:focus-visible,
  .more-btn.on {
    opacity: 1;
  }

  .more-btn:hover {
    background: rgba(20, 48, 78, 0.92);
    border-color: rgba(220, 240, 255, 0.34);
    transform: scale(1.06);
  }

  .menu {
    position: absolute;
    top: 44px;
    right: 0;
    z-index: 5;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 158px;
    padding: 6px;
    border-radius: 14px;
    background-color: rgba(14, 34, 56, 0.88);
    border: 1px solid rgba(220, 240, 255, 0.24);
    box-shadow:
      0 16px 38px rgba(0, 8, 20, 0.5),
      inset 0 1px 0 rgba(255, 255, 255, 0.2);
    /* Morph anchor: the panel grows out of the dot button. */
    transform-origin: top right;
  }

  .menu button {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 10px;
    border: none;
    border-radius: 8px;
    background: transparent;
    color: var(--color-text-primary);
    font-size: 12.5px;
    font-weight: 500;
    text-align: left;
    transition: background-color var(--duration-fast) ease;
  }

  .menu button:hover {
    background: rgba(210, 235, 255, 0.16);
  }
</style>