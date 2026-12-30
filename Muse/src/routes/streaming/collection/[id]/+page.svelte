<script lang="ts">
  import { goto } from "$app/navigation";
  import { page } from "$app/state";

  import EmptyState from "$lib/components/library/EmptyState.svelte";
  import TrackContextMenu from "$lib/components/player/TrackContextMenu.svelte";
  import Icon from "$lib/components/ui/Icon.svelte";
  import { artworkFallback, formatDuration, sizedThumbUrl } from "$lib/format";
  import {
    browseCollection,
    search as searchInnerTube,
    type BrowseCollection,
    type InnerTubeItem,
  } from "$lib/services/tauri/innertube";
  import {
    providerAddToPlaylist,
    providerPlayCollection,
  } from "$lib/services/tauri/providers";
  import { createPlaylistStore, refreshPlaylists } from "$lib/stores/playlists.svelte";
  import { playback } from "$lib/stores/playback.svelte";
  import { toAppError } from "$lib/types/errors";
  import type { ProviderTrack } from "$lib/types/providers";

  const browseId = $derived(page.params.id ?? "");

  let collection = $state<BrowseCollection | null>(null);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let filterQuery = $state("");
  let filterOpen = $state(false);
  let playing = $state(false);

  function handleImgError(event: Event): void {
    const img = event.currentTarget as HTMLImageElement;
    const next = artworkFallback(img.src);
    if (next && next !== img.src) {
      img.src = next;
      return;
    }
    img.style.visibility = "hidden";
  }
  let saving = $state(false);
  let resolvingArtist = $state<string | null>(null);
  let saveFeedback = $state<string | null>(null);

  function extractPrimaryArtist(raw: string): string {
    const parts = raw
      .split(/\s*[•·]\s*/)
      .map((p) => p.trim())
      .filter((p) => p.length > 0 && !/^(song|video|album|single|ep)$/i.test(p));
    return parts[0] ?? raw.trim();
  }

  async function openArtist(artistId?: string | null, artistName?: string | null): Promise<void> {
    if (artistId) {
      await goto(`/streaming/artist/${encodeURIComponent(artistId)}`);
      return;
    }
    const cleanName = artistName?.trim();
    if (!cleanName) return;
    const primaryName = extractPrimaryArtist(cleanName);
    if (resolvingArtist === primaryName) return;
    resolvingArtist = primaryName;
    try {
      const res = await searchInnerTube(primaryName);
      const lower = primaryName.toLowerCase();
      const matched =
        res.artists.find((a) => (a.name ?? a.title ?? "").toLowerCase() === lower) ??
        res.artists.find((a) => (a.name ?? a.title ?? "").toLowerCase().includes(lower)) ??
        res.artists[0];
      if (matched?.id) {
        await goto(`/streaming/artist/${encodeURIComponent(matched.id)}`);
        return;
      }
      await goto(`/search?q=${encodeURIComponent(primaryName)}`);
    } catch {
      await goto(`/search?q=${encodeURIComponent(primaryName)}`);
    } finally {
      if (resolvingArtist === primaryName) resolvingArtist = null;
    }
  }

  $effect(() => {
    const id = browseId;
    if (!id) return;
    loading = true;
    error = null;
    collection = null;
    filterQuery = "";
    saveFeedback = null;
    void browseCollection(id)
      .then((res) => {
        if (browseId === id) collection = res;
      })
      .catch((err) => {
        if (browseId === id) error = toAppError(err).message;
      })
      .finally(() => {
        if (browseId === id) loading = false;
      });
  });

  function toProviderTrack(item: InnerTubeItem, fallbackAlbum: string | null): ProviderTrack {
    return {
      id: item.id,
      title: item.title,
      artist: item.artist ?? null,
      album: item.album ?? fallbackAlbum,
      durationMs: item.durationMs ?? null,
      thumbnailUrl: item.artworkUrl ?? collection?.artworkUrl ?? null,
    };
  }

  const allEntries = $derived.by(() => {
    if (!collection) return [];
    const fallbackAlbum = collection.kind === "album" ? collection.title : null;
    return collection.tracks.map((item, originalIndex) => ({
      item,
      originalIndex,
      providerTrack: toProviderTrack(item, fallbackAlbum),
    }));
  });

  const filteredEntries = $derived.by(() => {
    const q = filterQuery.trim().toLowerCase();
    if (!q) return allEntries;
    return allEntries.filter(
      ({ item }) =>
        item.title.toLowerCase().includes(q) ||
        (item.artist?.toLowerCase().includes(q) ?? false) ||
        (item.album?.toLowerCase().includes(q) ?? false),
    );
  });

  const totalDurationLabel = $derived.by(() => {
    if (!collection) return null;
    const totalMs = collection.tracks.reduce((sum, t) => sum + (t.durationMs ?? 0), 0);
    if (totalMs <= 0) return null;
    const totalMinutes = Math.round(totalMs / 60_000);
    if (totalMinutes < 60) return `${totalMinutes} min`;
    const hours = Math.floor(totalMinutes / 60);
    const mins = totalMinutes % 60;
    return mins > 0 ? `${hours} hr ${mins} min` : `${hours} hr`;
  });

  async function playFrom(startIndex: number, shuffle = false): Promise<void> {
    if (!collection || allEntries.length === 0 || playing) return;
    playing = true;
    error = null;
    try {
      const tracks = allEntries.map((e) => e.providerTrack);
      await providerPlayCollection("youtube-music", tracks, startIndex, shuffle);
    } catch (err) {
      error = toAppError(err).message;
    } finally {
      playing = false;
    }
  }

  async function saveAsLocalPlaylist(): Promise<void> {
    if (!collection || allEntries.length === 0 || saving) return;
    saving = true;
    saveFeedback = null;
    error = null;
    try {
      const created = await createPlaylistStore(collection.title);
      if (!created) {
        error = "Could not create local playlist.";
        return;
      }
      for (const entry of allEntries) {
        await providerAddToPlaylist(created.id, "youtube-music", entry.providerTrack);
      }
      await refreshPlaylists();
      saveFeedback = `Saved to “${created.name}”`;
    } catch (err) {
      error = toAppError(err).message;
    } finally {
      saving = false;
    }
  }
  const displayError = $derived(error ?? playback.error?.message ?? null);
  const needsSettings = $derived(
    Boolean(displayError && /settings|turned off|not configured|youtube music/i.test(displayError)),
  );
</script>

<section class="collection-page">
  {#if displayError}
    <div class="error-banner" role="alert">
      <span>{displayError}</span>
      {#if needsSettings}
        <a class="error-cta" href="/settings">Open Settings</a>
      {/if}
    </div>
  {/if}

  {#if loading}
    <div class="hero skeleton" aria-busy="true">
      <div class="cover-skel"></div>
      <div class="meta-skel">
        <span class="line sm"></span>
        <span class="line lg"></span>
        <span class="line md"></span>
      </div>
    </div>
  {:else if !collection}
    <EmptyState
      icon="disc"
      title="Could not open this collection"
      body="Make sure YouTube Music is enabled in Settings and try again."
    />
  {:else}
    <header class="hero">
      <div class="cover">
        {#if collection.artworkUrl}
          <img
            src={collection.artworkUrl}
            alt=""
            decoding="async"
            referrerpolicy="no-referrer"
            onerror={handleImgError}
          />
        {:else}
          <Icon name={collection.kind === "album" ? "disc" : "library"} size={56} />
        {/if}
      </div>

      <div class="hero-copy">
        <span class="eyebrow">
          {collection.kind === "album" ? "ONLINE ALBUM" : "ONLINE PLAYLIST"}
        </span>
        <h1>{collection.title}</h1>
        <p class="subtitle">
          {[
            collection.subtitle,
            `${collection.tracks.length} ${collection.tracks.length === 1 ? "song" : "songs"}`,
            totalDurationLabel,
          ]
            .filter(Boolean)
            .join(" · ")}
        </p>
        {#if collection.description}
          <p class="description">{collection.description}</p>
        {/if}

        <div class="actions">
          <button
            type="button"
            class="play-btn"
            disabled={playing || collection.tracks.length === 0}
            onclick={() => void playFrom(0, false)}
          >
            <Icon name="play" size={16} />
            <span>{playing ? "Loading…" : "Play"}</span>
          </button>

          <button
            type="button"
            class="glass-btn"
            aria-label="Shuffle play"
            title="Shuffle"
            disabled={playing || collection.tracks.length === 0}
            onclick={() => void playFrom(0, true)}
          >
            <Icon name="shuffle" size={16} />
            <span>Shuffle</span>
          </button>

          <button
            type="button"
            class="glass-btn"
            disabled={saving || collection.tracks.length === 0}
            onclick={() => void saveAsLocalPlaylist()}
          >
            <Icon name="plus" size={15} />
            <span>{saving ? "Saving…" : "Save playlist"}</span>
          </button>

          <div class="actions-end">
            {#if filterOpen}
              <label class="filter-input">
                <Icon name="search" size={14} />
                <input
                  type="search"
                  placeholder="Filter songs…"
                  aria-label="Filter songs"
                  bind:value={filterQuery}
                />
              </label>
            {/if}
            <button
              type="button"
              class={{ "icon-pill": true, active: filterOpen || filterQuery.length > 0 }}
              aria-label="Filter songs"
              title="Filter songs"
              onclick={() => {
                filterOpen = !filterOpen;
                if (!filterOpen) filterQuery = "";
              }}
            >
              <Icon name="filter" size={15} />
            </button>
          </div>
        </div>

        {#if saveFeedback}
          <p class="feedback" role="status">{saveFeedback}</p>
        {/if}
      </div>
    </header>

    {#if filteredEntries.length === 0}
      <EmptyState
        icon="music"
        title={filterQuery ? "No matching songs" : "No playable songs found"}
        body={filterQuery
          ? `Nothing matches “${filterQuery}”.`
          : "This collection did not return any playable tracks."}
      />
    {:else}
      <div class="track-table" role="table" aria-label="Track list">
        <div
          class={{ "table-head": true, "album-mode": collection.kind === "album" }}
          role="row"
        >
          <span class="col-num" role="columnheader">#</span>
          <span class="col-song" role="columnheader">Song</span>
          <span class="col-artist" role="columnheader">Artist</span>
          {#if collection.kind === "playlist"}
            <span class="col-album" role="columnheader">Album</span>
          {/if}
          <span class="col-time" role="columnheader">Time</span>
          <span class="col-more" role="columnheader"></span>
        </div>

        <div class="table-body">
          {#each filteredEntries as entry (entry.item.id)}
            <div
              class={{ "track-row": true, "album-mode": collection.kind === "album" }}
              role="row"
            >
              <button
                type="button"
                class="col-num col-num-btn"
                disabled={playing}
                aria-label={`Play ${entry.item.title}`}
                onclick={() => void playFrom(entry.originalIndex, false)}
              >
                <span class="num-text">{entry.originalIndex + 1}</span>
                <span class="num-play"><Icon name="play" size={12} /></span>
              </button>

              <button
                type="button"
                class="col-song col-song-btn"
                disabled={playing}
                onclick={() => void playFrom(entry.originalIndex, false)}
              >
                {#if collection.kind === "playlist"}
                  <span class="thumb">
                    {#if entry.item.artworkUrl}
                      <img
                        src={sizedThumbUrl(entry.item.artworkUrl, 160)}
                        alt=""
                        loading="lazy"
                        decoding="async"
                        referrerpolicy="no-referrer"
                        onerror={handleImgError}
                      />
                    {:else}
                      <Icon name="music" size={14} />
                    {/if}
                  </span>
                {/if}
                <span class="song-title">{entry.item.title}</span>
              </button>

              <span class="col-artist">
                {#if entry.item.artist}
                  <button
                    type="button"
                    class="artist-link"
                    disabled={resolvingArtist !== null}
                    onclick={(e) => {
                      e.stopPropagation();
                      void openArtist(entry.item.artistId, entry.item.artist);
                    }}
                    title={`Open artist ${entry.item.artist}`}
                  >
                    {entry.item.artist}
                  </button>
                {:else}
                  <span class="muted-text">Unknown artist</span>
                {/if}
              </span>

              {#if collection.kind === "playlist"}
                <span class="col-album">
                  {#if entry.item.album && entry.item.albumId}
                    <a
                      class="album-link"
                      href={`/streaming/collection/${encodeURIComponent(entry.item.albumId)}`}
                    >
                      {entry.item.album}
                    </a>
                  {:else}
                    {entry.item.album ?? "—"}
                  {/if}
                </span>
              {/if}

              <span class="col-time">
                {entry.item.durationMs ? formatDuration(entry.item.durationMs) : "—"}
              </span>

              <span class="col-more">
                <TrackContextMenu
                  track={{
                    provider: "youtube-music",
                    providerTrack: entry.providerTrack,
                    title: entry.item.title,
                    artist: entry.item.artist,
                    artistId: entry.item.artistId ?? null,
                    album: entry.item.album ?? (collection.kind === "album" ? collection.title : null),
                    albumId: entry.item.albumId ?? (collection.kind === "album" ? collection.id : null),
                    durationMs: entry.item.durationMs,
                  }}
                />
              </span>
            </div>
          {/each}
        </div>
      </div>
    {/if}
  {/if}
</section>

<style>
  .collection-page {
    display: flex;
    flex-direction: column;
    gap: 22px;
  }

  .error-banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    padding: 12px 16px;
    border-radius: 14px;
    border: 1px solid rgba(255, 140, 140, 0.35);
    background: rgba(255, 100, 100, 0.14);
    color: #ffd9d9;
    font-size: 13px;
  }

  .error-cta {
    display: inline-flex;
    align-items: center;
    height: 30px;
    padding: 0 14px;
    border-radius: 999px;
    background: #f2f8ff;
    color: #081522;
    font-size: 12px;
    font-weight: 700;
    text-decoration: none;
    white-space: nowrap;
  }

  .error-cta:hover {
    filter: brightness(1.06);
  }

  .hero {
    display: flex;
    align-items: flex-end;
    gap: 24px;
    padding: 24px;
    border-radius: 26px;
    border: 1px solid rgba(220, 240, 255, 0.22);
    background: linear-gradient(135deg, rgba(190, 222, 255, 0.14), rgba(142, 208, 255, 0.06));
    backdrop-filter: blur(22px) saturate(150%);
    -webkit-backdrop-filter: blur(22px) saturate(150%);
    box-shadow:
      0 20px 44px rgba(0, 10, 24, 0.34),
      inset 0 1px 0 rgba(255, 255, 255, 0.24);
  }

  .cover {
    width: 196px;
    height: 196px;
    flex-shrink: 0;
    border-radius: 20px;
    overflow: hidden;
    display: grid;
    place-items: center;
    background: rgba(190, 222, 255, 0.12);
    border: 1px solid rgba(220, 240, 255, 0.22);
    color: var(--color-sky);
    box-shadow: 0 16px 36px rgba(0, 8, 20, 0.45);
  }

  .cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .hero-copy {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    flex: 1;
  }

  .eyebrow {
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.1em;
    color: var(--color-sky);
  }

  h1 {
    font-size: clamp(26px, 3vw, 38px);
    font-weight: 700;
    letter-spacing: -0.025em;
    line-height: 1.08;
    color: var(--color-text-primary);
  }

  .subtitle {
    font-size: 13.5px;
    font-weight: 500;
    color: var(--color-text-secondary);
  }

  .description {
    max-width: 68ch;
    font-size: 13px;
    color: var(--color-text-muted);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
    margin-top: 8px;
  }

  .play-btn {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 40px;
    padding: 0 24px;
    border: none;
    border-radius: 999px;
    background: var(--color-accent);
    color: var(--color-accent-ink);
    font-size: 14px;
    font-weight: 700;
    box-shadow: 0 8px 20px rgba(0, 12, 28, 0.35);
    transition: transform var(--duration-fast) var(--ease-liquid);
  }

  .play-btn:hover:not(:disabled) {
    transform: translateY(-1px);
  }

  .glass-btn {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    height: 40px;
    padding: 0 16px;
    border-radius: 999px;
    border: 1px solid rgba(220, 240, 255, 0.24);
    background: rgba(190, 222, 255, 0.12);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.2);
    color: var(--color-text-primary);
    font-size: 13px;
    font-weight: 600;
    transition:
      background-color var(--duration-fast) ease,
      border-color var(--duration-fast) ease;
  }

  .glass-btn:hover:not(:disabled) {
    background: rgba(210, 235, 255, 0.22);
    border-color: rgba(142, 208, 255, 0.42);
  }

  .play-btn:disabled,
  .glass-btn:disabled {
    opacity: 0.55;
  }

  .actions-end {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .filter-input {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 36px;
    padding: 0 12px;
    border-radius: 999px;
    border: 1px solid rgba(220, 240, 255, 0.22);
    background: rgba(190, 222, 255, 0.1);
    color: var(--color-text-secondary);
  }

  .filter-input input {
    width: 170px;
    border: none;
    background: transparent;
    color: var(--color-text-primary);
    font-size: 12.5px;
    outline: none;
  }

  .filter-input input::placeholder {
    color: var(--color-text-muted);
  }

  .icon-pill {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: 50%;
    border: 1px solid rgba(220, 240, 255, 0.22);
    background: rgba(190, 222, 255, 0.1);
    color: var(--color-text-secondary);
  }

  .icon-pill:hover,
  .icon-pill.active {
    background: rgba(142, 208, 255, 0.22);
    border-color: rgba(142, 208, 255, 0.45);
    color: var(--color-text-primary);
  }

  .feedback {
    font-size: 12.5px;
    color: var(--color-sky);
  }

  /* Track table */
  .track-table {
    display: flex;
    flex-direction: column;
    border-radius: 22px;
    border: 1px solid rgba(220, 240, 255, 0.14);
    background: rgba(190, 222, 255, 0.06);
    padding: 8px;
  }

  .table-head {
    display: grid;
    grid-template-columns: 36px minmax(0, 2fr) minmax(0, 1.1fr) minmax(0, 1fr) 64px 36px;
    align-items: center;
    gap: 12px;
    padding: 8px 12px 10px;
    border-bottom: 1px solid rgba(220, 240, 255, 0.12);
    font-size: 11.5px;
    font-weight: 600;
    color: var(--color-text-muted);
    letter-spacing: 0.03em;
  }

  .table-head.album-mode {
    grid-template-columns: 36px minmax(0, 2.2fr) minmax(0, 1.2fr) 64px 36px;
  }

  .table-body {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding-top: 4px;
  }

  .track-row {
    display: grid;
    grid-template-columns: 36px minmax(0, 2fr) minmax(0, 1.1fr) minmax(0, 1fr) 64px 36px;
    align-items: center;
    gap: 12px;
    padding: 7px 12px;
    border-radius: 12px;
    content-visibility: auto;
    contain-intrinsic-size: auto 52px;
    transition: background-color var(--duration-fast) ease;
  }

  .track-row.album-mode {
    grid-template-columns: 36px minmax(0, 2.2fr) minmax(0, 1.2fr) 64px 36px;
  }

  .track-row:hover {
    background: rgba(210, 235, 255, 0.12);
  }

  .col-num-btn,
  .col-song-btn {
    border: none;
    padding: 0;
    background: transparent;
    color: var(--color-text-primary);
    text-align: left;
  }

  .col-num {
    display: grid;
    place-items: center;
    color: var(--color-text-muted);
    font-size: 12.5px;
    font-variant-numeric: tabular-nums;
  }

  .num-play {
    display: none;
    color: var(--color-sky);
  }

  .track-row:hover .num-text {
    display: none;
  }

  .track-row:hover .num-play {
    display: grid;
    place-items: center;
  }

  .col-song {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }

  .col-song-btn:hover:not(:disabled) .song-title {
    color: var(--color-sky);
  }

  .thumb {
    width: 40px;
    height: 40px;
    flex-shrink: 0;
    border-radius: 9px;
    overflow: hidden;
    display: grid;
    place-items: center;
    background: rgba(190, 222, 255, 0.12);
    color: var(--color-text-muted);
  }

  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .song-title,
  .col-artist,
  .col-album,
  .artist-link,
  .album-link {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .song-title {
    font-size: 14px;
    font-weight: 600;
    transition: color var(--duration-fast) ease;
  }

  .col-artist,
  .col-album {
    min-width: 0;
    font-size: 13px;
    color: var(--color-text-secondary);
  }

  .artist-link {
    display: block;
    max-width: 100%;
    padding: 0;
    border: none;
    background: transparent;
    color: var(--color-text-secondary);
    font-size: 13px;
    text-align: left;
    transition: color var(--duration-fast) ease;
  }

  .artist-link:hover:not(:disabled),
  .album-link:hover {
    color: var(--color-sky);
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  .album-link {
    display: block;
    max-width: 100%;
    transition: color var(--duration-fast) ease;
  }

  .muted-text {
    color: var(--color-text-muted);
  }

  .col-time {
    font-size: 12.5px;
    color: var(--color-text-muted);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }

  .col-more {
    display: grid;
    place-items: center;
  }

  /* Skeleton */
  .skeleton {
    align-items: center;
  }

  .cover-skel {
    width: 196px;
    height: 196px;
    border-radius: 20px;
    background: rgba(190, 222, 255, 0.12);
  }

  .meta-skel {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .line {
    display: block;
    border-radius: 999px;
    background: rgba(190, 222, 255, 0.14);
  }

  .line.sm {
    width: 110px;
    height: 12px;
  }

  .line.lg {
    width: 52%;
    height: 32px;
  }

  .line.md {
    width: 34%;
    height: 14px;
  }

  @media (max-width: 820px) {
    .hero {
      flex-direction: column;
      align-items: flex-start;
    }

    .cover {
      width: 148px;
      height: 148px;
    }

    .table-head,
    .table-head.album-mode,
    .track-row,
    .track-row.album-mode {
      grid-template-columns: 28px minmax(0, 1.8fr) minmax(0, 1fr) 52px 36px;
    }

    .col-album {
      display: none;
    }
  }
</style>
