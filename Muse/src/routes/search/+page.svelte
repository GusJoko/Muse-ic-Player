<script lang="ts">
  // Search is streaming-first: find songs, albums, playlists, and artists on the
  // connected streaming providers (YouTube Music via InnerTube). Local library
  // browsing lives on the Library page.
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { onMount } from "svelte";

  import EmptyState from "$lib/components/library/EmptyState.svelte";
  import PageHeader from "$lib/components/library/PageHeader.svelte";
  import TrackContextMenu from "$lib/components/player/TrackContextMenu.svelte";
  import Icon from "$lib/components/ui/Icon.svelte";
  import { formatDuration, sizedThumbUrl } from "$lib/format";
  import {
    search as searchInnerTube,
    type InnerTubeItem,
    type InnerTubeSearch,
  } from "$lib/services/tauri/innertube";
  import { providerPlay } from "$lib/services/tauri/providers";
  import { loadProviders, providersStore } from "$lib/stores/providers.svelte";
  import { toAppError } from "$lib/types/errors";
  import type { ProviderTrack } from "$lib/types/providers";

  const query = $derived(page.url.searchParams.get("q")?.trim() ?? "");
  const ytEnabled = $derived(!!providersStore.configs["youtube-music"]?.enabled);

  let loading = $state(false);
  let error = $state<string | null>(null);
  let results = $state<InnerTubeSearch>({
    tracks: [],
    albums: [],
    artists: [],
    playlists: [],
  });
  let playingKey = $state<string | null>(null);
  let resolvingArtist = $state<string | null>(null);

  onMount(() => {
    void loadProviders();
  });

  function artistLabel(ar: InnerTubeItem): string {
    return ar.name ?? ar.title ?? "Artist";
  }

  function extractPrimaryArtist(raw: string): string {
    const parts = raw
      .split(/\s*[•·]\s*/)
      .map((p) => p.trim())
      .filter((p) => p.length > 0 && !/^(song|video|album|single|ep)$/i.test(p));
    return parts[0] ?? raw.trim();
  }

  $effect(() => {
    const q = query;
    if (!q) {
      results = { tracks: [], albums: [], artists: [], playlists: [] };
      error = null;
      loading = false;
      return;
    }
    let cancelled = false;
    loading = true;
    error = null;
    searchInnerTube(q)
      .then((res) => {
        if (cancelled) return;
        results = {
          tracks: res.tracks ?? [],
          albums: res.albums ?? [],
          artists: res.artists ?? [],
          playlists: res.playlists ?? [],
        };
      })
      .catch((err) => {
        if (cancelled) return;
        error = toAppError(err).message;
        results = { tracks: [], albums: [], artists: [], playlists: [] };
      })
      .finally(() => {
        if (!cancelled) loading = false;
      });
    return () => {
      cancelled = true;
    };
  });

  const topArtist = $derived.by(() => {
    const first = results.artists[0];
    if (!first) return null;
    const q = query.toLowerCase();
    const name = artistLabel(first).toLowerCase();
    if (!q || !name) return null;
    if (name === q || name.includes(q) || q.includes(name)) {
      return first;
    }
    return null;
  });

  const top = $derived(results.tracks[0] ?? null);
  const listTracks = $derived(topArtist ? results.tracks : results.tracks.slice(1));
  const hasAny = $derived(
    Boolean(top) ||
      results.albums.length > 0 ||
      results.playlists.length > 0 ||
      results.artists.length > 0,
  );

  function toProviderTrack(t: InnerTubeItem): ProviderTrack {
    return {
      id: t.id,
      title: t.title,
      artist: t.artist,
      album: t.album ?? null,
      durationMs: t.durationMs ?? null,
      thumbnailUrl: t.artworkUrl ?? null,
    };
  }

  function playTrack(t: InnerTubeItem): void {
    if (playingKey) return;
    playingKey = t.id;
    error = null;
    void providerPlay("youtube-music", toProviderTrack(t))
      .catch((err) => {
        error = toAppError(err).message;
      })
      .finally(() => {
        if (playingKey === t.id) playingKey = null;
      });
  }

  async function openArtist(artistId?: string | null, artistName?: string | null): Promise<void> {
    if (artistId) {
      await goto(`/streaming/artist/${encodeURIComponent(artistId)}`);
      return;
    }
    const cleanName = artistName?.trim();
    if (!cleanName) return;
    const primaryName = extractPrimaryArtist(cleanName);
    const lower = primaryName.toLowerCase();

    // First match against already-loaded artist results on this page.
    const localMatch =
      results.artists.find((a) => artistLabel(a).toLowerCase() === lower) ??
      results.artists.find((a) => artistLabel(a).toLowerCase().includes(lower));
    if (localMatch?.id) {
      await goto(`/streaming/artist/${encodeURIComponent(localMatch.id)}`);
      return;
    }

    if (resolvingArtist === primaryName) return;
    resolvingArtist = primaryName;
    try {
      const res = await searchInnerTube(primaryName);
      const matched =
        res.artists.find((a) => artistLabel(a).toLowerCase() === lower) ??
        res.artists.find((a) => artistLabel(a).toLowerCase().includes(lower)) ??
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
</script>

<section class="search-page">
  <PageHeader
    title="Search"
    subtitle={query ? `Streaming results for “${query}”` : "Find songs, albums, playlists, and artists"}
  />

  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  {#if !query}
    <EmptyState
      icon="search"
      title="Search streaming"
      body="Type in the search bar at the top to find songs, albums, playlists, and artists."
    />
  {:else if !ytEnabled}
    <EmptyState
      icon="music"
      title="No streaming provider enabled"
      body="Enable YouTube Music in Settings to search streaming platforms."
    />
  {:else if loading && !hasAny}
    <p class="status" role="status">Searching…</p>
  {:else if hasAny}
    {#if topArtist}
      <a
        class="top-card top-artist-card"
        href={`/streaming/artist/${encodeURIComponent(topArtist.id)}`}
      >
        <span class="top-art round">
          {#if topArtist.artworkUrl}
            <img src={topArtist.artworkUrl} alt="" loading="lazy" decoding="async" referrerpolicy="no-referrer" />
          {:else}
            <Icon name="user" size={30} />
          {/if}
        </span>
        <span class="top-text">
          <span class="top-kind">Top result · Artist</span>
          <span class="top-title">{artistLabel(topArtist)}</span>
          <span class="top-sub">Artist</span>
        </span>
        <span class="top-cta-pill">
          <span>View artist</span>
          <Icon name="chevron-right" size={14} />
        </span>
      </a>
    {:else if top}
      <div class="top-card">
        <button
          type="button"
          class="top-art-btn"
          onclick={() => playTrack(top)}
          disabled={playingKey !== null}
          aria-label={`Play ${top.title}`}
        >
          <span class="top-art">
            {#if top.artworkUrl}
              <img src={top.artworkUrl} alt="" loading="lazy" decoding="async" referrerpolicy="no-referrer" />
            {:else}
              <Icon name="music" size={28} />
            {/if}
          </span>
        </button>

        <div class="top-text">
          <span class="top-kind">Top result · Song</span>
          <button
            type="button"
            class="top-title-btn"
            onclick={() => playTrack(top)}
            disabled={playingKey !== null}
            title={top.title}
          >
            {top.title}
          </button>
          {#if top.artist}
            <button
              type="button"
              class="artist-link top-artist-link"
              disabled={resolvingArtist !== null}
              onclick={(e) => {
                e.stopPropagation();
                void openArtist(top.artistId, top.artist);
              }}
              title={`Open artist ${top.artist}`}
            >
              {top.artist}
            </button>
          {:else}
            <span class="top-sub">Unknown artist</span>
          {/if}
        </div>

        <button
          type="button"
          class="round-play"
          onclick={() => playTrack(top)}
          disabled={playingKey !== null}
          aria-label={`Play ${top.title}`}
        >
          <Icon name={playingKey === top.id ? "pause" : "play"} size={16} />
        </button>

        <TrackContextMenu
          track={{
            provider: "youtube-music",
            providerTrack: toProviderTrack(top),
            title: top.title,
            artist: top.artist,
            artistId: top.artistId ?? null,
            album: top.album ?? null,
            albumId: top.albumId ?? null,
            durationMs: top.durationMs ?? null,
          }}
        />
      </div>
    {/if}

    {#if listTracks.length > 0}
      <h2 class="group-title">Songs</h2>
      <ul class="song-list">
        {#each listTracks as t (t.id)}
          <li class="song-item">
            <button
              type="button"
              class="song-art"
              onclick={() => playTrack(t)}
              disabled={playingKey !== null}
              aria-label={`Play ${t.title}`}
            >
              {#if t.artworkUrl}
                <img src={sizedThumbUrl(t.artworkUrl, 160)} alt="" loading="lazy" decoding="async" referrerpolicy="no-referrer" />
              {:else}
                <Icon name="music" size={14} />
              {/if}
              <span class="art-play" aria-hidden="true">
                <Icon name={playingKey === t.id ? "pause" : "play"} size={12} />
              </span>
            </button>

            <div class="song-text">
              <button
                type="button"
                class="song-title-btn"
                onclick={() => playTrack(t)}
                disabled={playingKey !== null}
                title={t.title}
              >
                {t.title}
              </button>
              {#if t.artist}
                <button
                  type="button"
                  class="artist-link"
                  disabled={resolvingArtist !== null}
                  onclick={(e) => {
                    e.stopPropagation();
                    void openArtist(t.artistId, t.artist);
                  }}
                  title={`Open artist ${t.artist}`}
                >
                  {t.artist}
                </button>
              {:else}
                <span class="song-sub">Unknown artist</span>
              {/if}
            </div>

            {#if t.durationMs}
              <span class="song-dur">{formatDuration(t.durationMs)}</span>
            {/if}

            <TrackContextMenu
              track={{
                provider: "youtube-music",
                providerTrack: toProviderTrack(t),
                title: t.title,
                artist: t.artist,
                artistId: t.artistId ?? null,
                album: t.album ?? null,
                albumId: t.albumId ?? null,
                durationMs: t.durationMs ?? null,
              }}
            />
          </li>
        {/each}
      </ul>
    {/if}

    {#if results.artists.length > 0}
      <h2 class="group-title">Artists</h2>
      <div class="shelf">
        {#each results.artists as ar (ar.id)}
          <a
            class="shelf-card artist-card"
            href={`/streaming/artist/${encodeURIComponent(ar.id)}`}
          >
            <span class="shelf-art round">
              {#if ar.artworkUrl}
                <img src={sizedThumbUrl(ar.artworkUrl, 226)} alt="" loading="lazy" decoding="async" referrerpolicy="no-referrer" />
              {:else}
                <Icon name="user" size={24} />
              {/if}
            </span>
            <span class="shelf-title">{artistLabel(ar)}</span>
            <span class="shelf-sub">Artist</span>
          </a>
        {/each}
      </div>
    {/if}

    {#if results.albums.length > 0}
      <h2 class="group-title">Albums</h2>
      <div class="shelf">
        {#each results.albums as a (a.id)}
          <a class="shelf-card" href={`/streaming/collection/${encodeURIComponent(a.id)}`}>
            <span class="shelf-art">
              {#if a.artworkUrl}
                <img src={sizedThumbUrl(a.artworkUrl, 226)} alt="" loading="lazy" decoding="async" referrerpolicy="no-referrer" />
              {:else}
                <Icon name="disc" size={24} />
              {/if}
            </span>
            <span class="shelf-title">{a.title}</span>
            <span class="shelf-sub">{a.artist ?? "Album"}</span>
          </a>
        {/each}
      </div>
    {/if}

    {#if results.playlists.length > 0}
      <h2 class="group-title">Playlists</h2>
      <div class="shelf">
        {#each results.playlists as p (p.id)}
          <a class="shelf-card" href={`/streaming/collection/${encodeURIComponent(p.id)}`}>
            <span class="shelf-art">
              {#if p.artworkUrl}
                <img src={sizedThumbUrl(p.artworkUrl, 226)} alt="" loading="lazy" decoding="async" referrerpolicy="no-referrer" />
              {:else}
                <Icon name="library" size={24} />
              {/if}
            </span>
            <span class="shelf-title">{p.title}</span>
            <span class="shelf-sub">{p.description ?? p.artist ?? "Playlist"}</span>
          </a>
        {/each}
      </div>
    {/if}
  {:else}
    <EmptyState
      icon="search"
      title="No streaming matches"
      body="Nothing found on your streaming providers. Try another keyword."
    />
  {/if}
</section>

<style>
  .search-page {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .error {
    padding: 12px 16px;
    border-radius: 14px;
    border: 1px solid rgba(255, 140, 140, 0.35);
    background: rgba(255, 100, 100, 0.14);
    color: #ffd9d9;
    font-size: 13px;
  }

  .status {
    color: var(--color-text-secondary);
    font-size: 13px;
  }

  .group-title {
    margin: 8px 0 0;
    font-size: 17px;
    font-weight: 700;
    letter-spacing: -0.015em;
  }

  .top-card {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 14px 16px;
    border: var(--lg-border);
    border-radius: 22px;
    background: var(--lg-gradient);
    backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    -webkit-backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    box-shadow: var(--lg-shadow), var(--lg-inset);
    transition:
      transform var(--duration-fast) var(--ease-liquid),
      background-color var(--duration-fast) ease,
      border-color var(--duration-fast) ease;
  }

  .top-artist-card:hover {
    transform: translateY(-2px);
    border-color: rgba(142, 208, 255, 0.36);
    background: linear-gradient(145deg, rgba(190, 222, 255, 0.2), rgba(142, 208, 255, 0.1));
  }

  .top-art-btn {
    padding: 0;
    border: none;
    background: transparent;
    flex-shrink: 0;
    border-radius: 14px;
  }

  .top-art {
    width: 78px;
    height: 78px;
    border-radius: 14px;
    overflow: hidden;
    flex-shrink: 0;
    display: grid;
    place-items: center;
    background: rgba(190, 222, 255, 0.12);
    border: 1px solid rgba(220, 240, 255, 0.2);
    color: var(--color-sky);
    box-shadow: 0 10px 24px rgba(0, 8, 20, 0.35);
  }

  .top-art.round {
    border-radius: 50%;
  }

  .top-art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .top-text {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    min-width: 0;
    flex: 1;
    gap: 3px;
  }

  .top-kind {
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--color-sky);
  }

  .top-title,
  .top-title-btn,
  .top-sub {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .top-title,
  .top-title-btn {
    font-size: 18px;
    font-weight: 700;
    color: var(--color-text-primary);
  }

  .top-title-btn {
    padding: 0;
    border: none;
    background: transparent;
    text-align: left;
  }

  .top-title-btn:hover:not(:disabled) {
    color: var(--color-sky);
  }

  .top-sub {
    font-size: 13px;
    color: var(--color-text-secondary);
  }

  .top-cta-pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 36px;
    padding: 0 16px;
    border-radius: 999px;
    border: 1px solid rgba(220, 240, 255, 0.24);
    background: rgba(190, 222, 255, 0.14);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.22);
    color: var(--color-text-primary);
    font-size: 12.5px;
    font-weight: 600;
    flex-shrink: 0;
    transition: background-color var(--duration-fast) ease;
  }

  .top-artist-card:hover .top-cta-pill {
    background: rgba(142, 208, 255, 0.24);
    border-color: rgba(142, 208, 255, 0.45);
  }

  .round-play {
    display: grid;
    place-items: center;
    width: 42px;
    height: 42px;
    border: none;
    border-radius: 50%;
    background: var(--color-accent);
    color: var(--color-accent-ink);
    box-shadow: 0 8px 20px rgba(0, 10, 24, 0.38);
    flex-shrink: 0;
    transition: transform var(--duration-fast) var(--ease-liquid);
  }

  .round-play:hover:not(:disabled) {
    transform: scale(1.06);
  }

  .round-play:disabled {
    opacity: 0.55;
  }

  .song-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .song-item {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 6px 10px;
    border-radius: 13px;
    border: 1px solid transparent;
    content-visibility: auto;
    contain-intrinsic-size: auto 54px;
    transition:
      background-color var(--duration-fast) ease,
      border-color var(--duration-fast) ease;
  }

  .song-item:hover {
    background: rgba(210, 235, 255, 0.11);
    border-color: rgba(220, 240, 255, 0.16);
  }

  .song-art {
    position: relative;
    width: 42px;
    height: 42px;
    padding: 0;
    border: none;
    border-radius: 9px;
    overflow: hidden;
    flex-shrink: 0;
    display: grid;
    place-items: center;
    background: rgba(190, 222, 255, 0.12);
    color: var(--color-text-muted);
  }

  .song-art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .art-play {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    background: rgba(8, 21, 34, 0.58);
    color: #f2f8ff;
    opacity: 0;
    transition: opacity var(--duration-fast) ease;
  }

  .song-item:hover .art-play,
  .song-art:focus-visible .art-play {
    opacity: 1;
  }

  .song-text {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    min-width: 0;
    flex: 1;
    gap: 1px;
  }

  .song-title-btn,
  .song-sub,
  .artist-link {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .song-title-btn {
    padding: 0;
    border: none;
    background: transparent;
    color: var(--color-text-primary);
    font-size: 13.5px;
    font-weight: 600;
    text-align: left;
  }

  .song-title-btn:hover:not(:disabled) {
    color: var(--color-sky);
  }

  .song-sub {
    font-size: 12px;
    color: var(--color-text-secondary);
  }

  .artist-link {
    padding: 0;
    border: none;
    background: transparent;
    color: var(--color-text-secondary);
    font-size: 12px;
    text-align: left;
    transition: color var(--duration-fast) ease;
  }

  .top-artist-link {
    font-size: 13px;
  }

  .artist-link:hover:not(:disabled) {
    color: var(--color-sky);
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  .song-dur {
    font-size: 12px;
    color: var(--color-text-muted);
    font-variant-numeric: tabular-nums;
    flex-shrink: 0;
  }

  .shelf {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 14px;
  }

  .shelf-card {
    display: flex;
    flex-direction: column;
    gap: 7px;
    padding: 12px;
    border: 1px solid rgba(220, 240, 255, 0.18);
    border-radius: 18px;
    background: rgba(190, 222, 255, 0.08);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.14);
    color: var(--color-text-primary);
    text-align: left;
    transition:
      transform var(--duration-fast) var(--ease-liquid),
      background-color var(--duration-fast) ease,
      border-color var(--duration-fast) ease;
  }

  .shelf-card:hover {
    transform: translateY(-2px);
    background: rgba(210, 235, 255, 0.16);
    border-color: rgba(142, 208, 255, 0.34);
  }

  .artist-card {
    align-items: center;
    text-align: center;
  }

  .artist-card .shelf-art {
    width: 100%;
  }

  .artist-card .shelf-title,
  .artist-card .shelf-sub {
    width: 100%;
  }

  .shelf-art {
    aspect-ratio: 1 / 1;
    border-radius: 12px;
    overflow: hidden;
    display: grid;
    place-items: center;
    background: rgba(190, 222, 255, 0.12);
    border: 1px solid rgba(220, 240, 255, 0.16);
    color: var(--color-sky);
  }

  .shelf-art.round {
    border-radius: 50%;
  }

  .shelf-art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .shelf-title,
  .shelf-sub {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .shelf-title {
    font-size: 13.5px;
    font-weight: 600;
  }

  .shelf-sub {
    font-size: 12px;
    color: var(--color-text-muted);
  }
</style>
