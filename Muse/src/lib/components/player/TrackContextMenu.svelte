<script lang="ts">
  import { tick } from "svelte";
  import { goto } from "$app/navigation";

  import { portal } from "$lib/actions/portal";
  import Icon from "$lib/components/ui/Icon.svelte";
  import { formatDuration } from "$lib/format";
  import { search } from "$lib/services/tauri/innertube";
  import {
    providerAddToPlaylist,
    providerQueueAdd,
    providerStartRadio,
  } from "$lib/services/tauri/providers";
  import { library } from "$lib/stores/library.svelte";
  import { addToQueueTrack, playerUi } from "$lib/stores/playback.svelte";
  import { addTrackToPlaylistStore, playlists } from "$lib/stores/playlists.svelte";
  import { loadProviders, providersStore } from "$lib/stores/providers.svelte";
  import { toAppError } from "$lib/types/errors";
  import type { ProviderTrack } from "$lib/types/providers";

  export interface ContextTrack {
    /** Positive for local SQLite tracks, or string videoId for YouTube Music streams. */
    localTrackId?: number | null;
    provider?: string | null;
    providerTrack?: ProviderTrack | null;
    title: string;
    artist?: string | null;
    album?: string | null;
    albumId?: string | null;
    artistId?: string | null;
    durationMs?: number | null;
    formatLabel?: string | null;
  }

  let {
    track,
    align = "right",
    size = 16,
    onnavigate,
  }: {
    track: ContextTrack;
    align?: "left" | "right";
    size?: number;
    onnavigate?: () => void;
  } = $props();

  const EDGE_MARGIN = 12;
  const TRIGGER_GAP = 8;
  const DEFAULT_MENU_W = 244;
  const DEFAULT_MENU_H = 340;

  let open = $state(false);
  let showPlaylists = $state(false);
  let showInfo = $state(false);
  let feedback = $state<string | null>(null);
  let busy = $state(false);
  let rootEl = $state<HTMLDivElement | null>(null);
  let triggerEl = $state<HTMLButtonElement | null>(null);
  let menuEl = $state<HTMLDivElement | null>(null);
  let menuStyle = $state("");
  let flippedUp = $state(false);

  function close(): void {
    open = false;
    showPlaylists = false;
    showInfo = false;
  }

  function flash(msg: string): void {
    feedback = msg;
    setTimeout(() => {
      if (feedback === msg) feedback = null;
    }, 1800);
  }

  function updateMenuPosition(menuW = DEFAULT_MENU_W, menuH = DEFAULT_MENU_H): void {
    if (!triggerEl) return;
    const rect = triggerEl.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;

    const effectiveW = Math.min(menuW, Math.max(160, vw - EDGE_MARGIN * 2));
    const clampedH = Math.min(menuH, Math.max(120, vh - EDGE_MARGIN * 2));

    let left = align === "left" ? rect.left : rect.right - effectiveW;
    left = Math.max(EDGE_MARGIN, Math.min(left, vw - effectiveW - EDGE_MARGIN));

    const overflowsBottom = rect.bottom + clampedH + EDGE_MARGIN > vh;
    const fitsAbove = rect.top - TRIGGER_GAP - clampedH >= EDGE_MARGIN;

    if (overflowsBottom && (fitsAbove || rect.top > vh - rect.bottom)) {
      flippedUp = true;
      const rawBottom = vh - rect.top + TRIGGER_GAP;
      if (vh - rawBottom - clampedH < EDGE_MARGIN) {
        menuStyle = `left: ${Math.round(left)}px; top: ${EDGE_MARGIN}px;`;
      } else {
        menuStyle = `left: ${Math.round(left)}px; bottom: ${Math.round(rawBottom)}px;`;
      }
    } else {
      flippedUp = false;
      const top = Math.max(EDGE_MARGIN, Math.min(rect.bottom + TRIGGER_GAP, vh - clampedH - EDGE_MARGIN));
      menuStyle = `left: ${Math.round(left)}px; top: ${Math.round(top)}px;`;
    }
  }

  $effect(() => {
    if (!open) return;
    void showPlaylists;
    void showInfo;
    void feedback;
    updateMenuPosition();
    void tick().then(() => {
      if (!open || !menuEl) return;
      const measured = menuEl.getBoundingClientRect();
      updateMenuPosition(measured.width || DEFAULT_MENU_W, measured.height || DEFAULT_MENU_H);
    });
  });

  $effect(() => {
    if (!open) return;
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node;
      if (rootEl?.contains(target) || menuEl?.contains(target)) return;
      close();
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") close();
    };
    const onScroll = (e: Event) => {
      if (menuEl && e.target instanceof Node && menuEl.contains(e.target)) return;
      close();
    };
    const onResize = () => close();
    window.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("keydown", onKey);
    window.addEventListener("scroll", onScroll, true);
    window.addEventListener("resize", onResize);
    return () => {
      window.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("resize", onResize);
    };
  });

  async function handleShare(): Promise<void> {
    const text = track.providerTrack?.id
      ? `https://music.youtube.com/watch?v=${track.providerTrack.id}`
      : [track.title, track.artist].filter(Boolean).join(" — ");
    try {
      await navigator.clipboard.writeText(text);
      flash("Copied link");
    } catch {
      flash("Copy unavailable");
    }
    setTimeout(close, 500);
  }

  async function handleStartRadio(): Promise<void> {
    if (!track.provider || !track.providerTrack || busy) return;
    busy = true;
    try {
      await providerStartRadio(track.provider, track.providerTrack);
      close();
    } catch (err) {
      flash(toAppError(err).message);
    } finally {
      busy = false;
    }
  }

  async function handleQueue(playNext: boolean): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      if (track.provider && track.providerTrack) {
        await providerQueueAdd(track.provider, track.providerTrack, playNext);
      } else if (track.localTrackId !== undefined && track.localTrackId !== null) {
        await addToQueueTrack(track.localTrackId, playNext);
      }
      flash(playNext ? "Playing next" : "Added to queue");
      setTimeout(close, 450);
    } catch (err) {
      flash(toAppError(err).message);
    } finally {
      busy = false;
    }
  }

  async function handleAddToPlaylist(playlistId: number, name: string): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      if (track.provider && track.providerTrack) {
        await providerAddToPlaylist(playlistId, track.provider, track.providerTrack);
      } else if (track.localTrackId !== undefined && track.localTrackId !== null) {
        await addTrackToPlaylistStore(playlistId, track.localTrackId);
      }
      flash(`Added to ${name}`);
      setTimeout(close, 450);
    } catch (err) {
      flash(toAppError(err).message);
    } finally {
      busy = false;
    }
  }

  async function handleOpenAlbum(): Promise<void> {
    const albumId = track.albumId;
    const albumName = track.album?.trim() ?? "";
    close();
    playerUi.nowPlayingOpen = false;
    onnavigate?.();

    if (albumId) {
      void goto(`/streaming/collection/${encodeURIComponent(albumId)}`);
      return;
    }
    if (!albumName) return;

    const normalized = albumName.toLowerCase();
    const localAlbum = library.albums.find((a) => a.title.trim().toLowerCase() === normalized);
    if (localAlbum) {
      void goto(`/albums/${localAlbum.id}`);
      return;
    }

    if (providersStore.catalog.length === 0) {
      try {
        await loadProviders();
      } catch {
        // Provider unavailable; fall back to search route
      }
    }
    if (providersStore.configs["youtube-music"]?.enabled) {
      try {
        const res = await search(albumName);
        const id = res.albums[0]?.id;
        if (id) {
          void goto(`/streaming/collection/${encodeURIComponent(id)}`);
          return;
        }
      } catch {
        // InnerTube lookup failed; fall back to search route
      }
    }
    void goto(`/search?q=${encodeURIComponent(albumName)}`);
  }

  async function handleOpenArtist(): Promise<void> {
    const artistId = track.artistId;
    const artistName = track.artist?.trim() ?? "";
    close();
    playerUi.nowPlayingOpen = false;
    onnavigate?.();

    if (artistId) {
      void goto(`/streaming/artist/${encodeURIComponent(artistId)}`);
      return;
    }
    if (!artistName) return;

    const normalized = artistName.toLowerCase();
    const localArtist = library.artists.find((a) => a.name.trim().toLowerCase() === normalized);
    if (localArtist) {
      void goto(`/artists/${localArtist.id}`);
      return;
    }

    if (providersStore.catalog.length === 0) {
      try {
        await loadProviders();
      } catch {
        // Provider unavailable; fall back to search route
      }
    }
    if (providersStore.configs["youtube-music"]?.enabled) {
      try {
        const res = await search(artistName);
        const id = res.artists[0]?.id;
        if (id) {
          void goto(`/streaming/artist/${encodeURIComponent(id)}`);
          return;
        }
      } catch {
        // InnerTube lookup failed; fall back to search route
      }
    }
    void goto(`/search?q=${encodeURIComponent(artistName)}`);
  }
</script>

<div class="ctx-root" bind:this={rootEl}>
  <button
    type="button"
    bind:this={triggerEl}
    class={{ trigger: true, active: open }}
    aria-label={`More options for ${track.title}`}
    aria-haspopup="menu"
    aria-expanded={open}
    title="More options"
    onclick={(e) => {
      e.stopPropagation();
      if (!open) {
        updateMenuPosition();
        open = true;
      } else {
        close();
      }
    }}
  >
    <Icon name="more" {size} />
  </button>

  {#if open}
    <div
      {@attach portal}
      bind:this={menuEl}
      class={{ menu: true, "flip-up": flippedUp }}
      style={menuStyle}
      role="menu"
      tabindex="-1"
      onclick={(e) => e.stopPropagation()}
      onkeydown={(e) => e.stopPropagation()}
    >
      {#if showInfo}
        <div class="sub-head">
          <button type="button" class="back-btn" onclick={() => (showInfo = false)}>
            <Icon name="chevron-left" size={14} /> Song info
          </button>
        </div>
        <dl class="info-list">
          <div><dt>Title</dt><dd>{track.title}</dd></div>
          {#if track.artist}<div><dt>Artist</dt><dd>{track.artist}</dd></div>{/if}
          {#if track.album}<div><dt>Album</dt><dd>{track.album}</dd></div>{/if}
          {#if track.durationMs}<div><dt>Duration</dt><dd>{formatDuration(track.durationMs)}</dd></div>{/if}
          <div>
            <dt>Source</dt>
            <dd>{track.formatLabel ?? (track.provider === "youtube-music" ? "YouTube Music · Stream" : "Local Library")}</dd>
          </div>
        </dl>
      {:else if showPlaylists}
        <div class="sub-head">
          <button type="button" class="back-btn" onclick={() => (showPlaylists = false)}>
            <Icon name="chevron-left" size={14} /> Add to playlist
          </button>
        </div>
        {#if playlists.items.length === 0}
          <p class="empty">No playlists yet. Create one from the sidebar.</p>
        {:else}
          <div class="pl-list">
            {#each playlists.items as pl (pl.id)}
              <button
                type="button"
                class="item"
                disabled={busy}
                onclick={() => void handleAddToPlaylist(pl.id, pl.name)}
              >
                <Icon name="library" size={15} />
                <span class="label">{pl.name}</span>
              </button>
            {/each}
          </div>
        {/if}
      {:else}
        <button type="button" class="share-bar" role="menuitem" onclick={() => void handleShare()}>
          <Icon name="share" size={15} />
          <span>Share</span>
        </button>

        {#if track.provider && track.providerTrack}
          <button type="button" class="item" role="menuitem" disabled={busy} onclick={() => void handleStartRadio()}>
            <Icon name="radio" size={15} />
            <span class="label">Start radio</span>
          </button>
        {/if}

        <button type="button" class="item" role="menuitem" disabled={busy} onclick={() => void handleQueue(true)}>
          <Icon name="play-next" size={15} />
          <span class="label">Play next</span>
        </button>

        <button type="button" class="item" role="menuitem" disabled={busy} onclick={() => void handleQueue(false)}>
          <Icon name="queue" size={15} />
          <span class="label">Add to queue</span>
        </button>

        <button type="button" class="item" role="menuitem" onclick={() => (showPlaylists = true)}>
          <Icon name="plus" size={15} />
          <span class="label">Add to playlist</span>
        </button>

        <div class="divider" role="separator"></div>

        {#if track.album || track.albumId}
          <button type="button" class="item two-line" role="menuitem" onclick={() => void handleOpenAlbum()}>
            <Icon name="disc" size={15} />
            <span class="copy">
              <span class="label">Open album</span>
              <span class="sub">{track.album ?? "View album"}</span>
            </span>
          </button>
        {/if}

        {#if track.artist || track.artistId}
          <button type="button" class="item two-line" role="menuitem" onclick={() => void handleOpenArtist()}>
            <Icon name="user" size={15} />
            <span class="copy">
              <span class="label">Open artist</span>
              <span class="sub">{track.artist ?? "View artist"}</span>
            </span>
          </button>
        {/if}

        <button type="button" class="item" role="menuitem" onclick={() => (showInfo = true)}>
          <Icon name="info" size={15} />
          <span class="label">Song info</span>
        </button>
      {/if}

      {#if feedback}
        <p class="feedback" role="status">{feedback}</p>
      {/if}
    </div>
  {/if}
</div>

<style>
  .ctx-root {
    position: relative;
    display: inline-flex;
    align-items: center;
  }

  .trigger {
    -webkit-appearance: none;
    appearance: none;
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border: 1px solid transparent;
    border-radius: 50%;
    background: transparent;
    color: var(--color-text-secondary);
    transition:
      background-color var(--duration-fast) ease,
      border-color var(--duration-fast) ease,
      color var(--duration-fast) ease;
  }

  .trigger:hover,
  .trigger.active {
    background: rgba(210, 235, 255, 0.16);
    border-color: rgba(142, 208, 255, 0.35);
    color: var(--color-text-primary);
  }

  .menu {
    position: fixed;
    z-index: 250;
    width: 244px;
    max-height: calc(100vh - 24px);
    overflow-y: auto;
    scrollbar-width: thin;
    scrollbar-color: rgba(210, 235, 255, 0.24) transparent;
    padding: 10px;
    border-radius: 20px;
    background: rgba(14, 34, 56, 0.9);
    backdrop-filter: blur(28px) saturate(175%);
    -webkit-backdrop-filter: blur(28px) saturate(175%);
    border: 1px solid rgba(220, 240, 255, 0.26);
    box-shadow:
      0 18px 44px rgba(0, 8, 20, 0.58),
      inset 0 1px 0 rgba(255, 255, 255, 0.24);
    display: flex;
    flex-direction: column;
    gap: 2px;
    animation: menu-pop 150ms var(--ease-out) both;
  }

  .menu.flip-up {
    animation-name: menu-pop-up;
  }

  @keyframes menu-pop {
    from {
      opacity: 0;
      transform: translateY(-4px) scale(0.97);
    }
  }

  @keyframes menu-pop-up {
    from {
      opacity: 0;
      transform: translateY(4px) scale(0.97);
    }
  }

  .share-bar {
    -webkit-appearance: none;
    appearance: none;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    width: 100%;
    padding: 9px 12px;
    margin-bottom: 4px;
    border: 1px solid rgba(220, 240, 255, 0.18);
    border-radius: 13px;
    background: rgba(190, 222, 255, 0.12);
    color: var(--color-text-primary);
    font-size: 12px;
    font-weight: 600;
    transition:
      background-color var(--duration-fast) ease,
      border-color var(--duration-fast) ease;
  }

  .share-bar:hover {
    background: rgba(210, 235, 255, 0.22);
    border-color: rgba(142, 208, 255, 0.34);
  }

  .item {
    -webkit-appearance: none;
    appearance: none;
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 8px 10px;
    border: none;
    border-radius: 10px;
    background: transparent;
    color: var(--color-text-primary);
    font-size: 13px;
    font-weight: 500;
    text-align: left;
    transition: background-color var(--duration-fast) ease;
  }

  .item:hover:not(:disabled) {
    background: rgba(210, 235, 255, 0.14);
  }

  .item:disabled {
    opacity: 0.5;
  }

  .item.two-line {
    padding: 7px 10px;
  }

  .copy {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
  }

  .label,
  .sub {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sub {
    font-size: 11px;
    color: var(--color-sky);
  }

  .divider {
    height: 1px;
    margin: 5px 6px;
    background: rgba(220, 240, 255, 0.14);
  }

  .sub-head {
    padding-bottom: 6px;
    margin-bottom: 4px;
    border-bottom: 1px solid rgba(220, 240, 255, 0.14);
  }

  .back-btn {
    -webkit-appearance: none;
    appearance: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border: none;
    border-radius: 8px;
    background: transparent;
    color: var(--color-text-primary);
    font-size: 12.5px;
    font-weight: 600;
    padding: 4px 6px;
    transition: background-color var(--duration-fast) ease;
  }

  .back-btn:hover {
    background: rgba(210, 235, 255, 0.14);
  }

  .pl-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 200px;
    overflow-y: auto;
    scrollbar-width: none;
    -ms-overflow-style: none;
  }

  .pl-list::-webkit-scrollbar {
    display: none;
  }

  .info-list {
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 4px 6px;
    font-size: 12px;
  }

  .info-list dt {
    color: var(--color-text-muted);
    font-size: 10.5px;
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }

  .info-list dd {
    margin: 1px 0 0;
    color: var(--color-text-primary);
    word-break: break-word;
  }

  .empty,
  .feedback {
    margin: 4px 6px 2px;
    font-size: 11.5px;
    color: var(--color-sky);
  }
</style>
