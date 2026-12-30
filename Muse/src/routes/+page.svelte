<script lang="ts">
  import { goto } from "$app/navigation";
  import { onMount } from "svelte";

  import AlbumCard from "$lib/components/library/AlbumCard.svelte";
  import TrackContextMenu from "$lib/components/player/TrackContextMenu.svelte";
  import Icon from "$lib/components/ui/Icon.svelte";
  import TrackArtwork from "$lib/components/ui/TrackArtwork.svelte";
  import { artworkFallback, formatBitrate, formatDuration, sizedThumbUrl } from "$lib/format";
  import {
    browseMood,
    getHome,
    search as searchInnerTube,
    type HomeResponse,
    type MoodChip,
    type ShelfItem,
  } from "$lib/services/tauri/innertube";
  import {
    clearRecentlyPlayed,
    listRecentlyPlayed,
    onRecentlyPlayedChanged,
  } from "$lib/services/tauri/library";
  import { getForYouRecommendations } from "$lib/services/tauri/stats";
  import { pausePlayback, resumePlayback } from "$lib/services/tauri/playback";
  import { favorites, toggleFavorite } from "$lib/stores/favorites.svelte";
  import { cancelScan, library } from "$lib/stores/library.svelte";
  import { playback, playList, runPlaybackCommand } from "$lib/stores/playback.svelte";
  import { loadHomeFeed, loadProviders, playProviderTrack, providersStore } from "$lib/stores/providers.svelte";
  import { toAppError } from "$lib/types/errors";
  import type { Track } from "$lib/types/library";
  import type { ProviderTrack } from "$lib/types/providers";

  const scanning = $derived(library.scanJobId !== null || library.progress !== null);
  const ytEnabled = $derived(!!providersStore.configs["youtube-music"]?.enabled);

  const scanTitle = $derived.by(() => {
    const progress = library.progress;
    if (!progress) return "Scanning library…";
    if (progress.phase === "discovering") {
      return `Discovering files… ${progress.processed} found`;
    }
    return `Indexing ${progress.processed} of ${progress.total}`;
  });

  const currentFile = $derived.by(() => {
    const path = library.progress?.currentFile;
    if (!path) return null;
    const parts = path.split(/[\\/]/);
    return parts[parts.length - 1] || path;
  });

  let structuredHome = $state<HomeResponse | null>(null);
  let recentlyPlayed = $state<Track[]>([]);
  let forYouTracks = $state<ProviderTrack[]>([]);
  let activeMood = $state<string | null>(null);
  let loadingHome = $state(false);
  let playingKey = $state<string | null>(null);
  let resolvingArtist = $state<string | null>(null);
  let streamError = $state<string | null>(null);

  interface SongMixEntry {
    track: ProviderTrack;
    artistId: string | null;
    albumId: string | null;
  }

  function cleanArtistSubtitle(raw?: string | null): string | null {
    if (!raw) return null;
    const parts = raw
      .split(/\s*[•·]\s*/)
      .map((p) => p.trim())
      .filter(
        (p) =>
          p.length > 0 &&
          !/^(song|video|album|single|ep)$/i.test(p) &&
          !/\b(plays|views|listeners|subscribers)$/i.test(p),
      );
    return parts.length > 0 ? parts.join(" · ") : null;
  }

  function extractPrimaryArtist(raw: string): string {
    const parts = raw
      .split(/\s*[•·]\s*/)
      .map((p) => p.trim())
      .filter(
        (p) =>
          p.length > 0 &&
          !/^(song|video|album|single|ep)$/i.test(p) &&
          !/\b(plays|views|listeners|subscribers)$/i.test(p),
      );
    return parts[0] ?? raw.trim();
  }

  const last = $derived(
    playback.state.queueIndex !== null ? playback.state.queue[playback.state.queueIndex] : null,
  );
  const lastTrack = $derived(
    last !== null ? (library.tracks.find((t) => t.id === last.id) ?? null) : null,
  );
  const lastIsFav = $derived(playback.state.trackId !== null && favorites.ids.has(playback.state.trackId));
  const isPlaying = $derived(playback.state.status === "playing");

  const featuredAlbums = $derived(library.albums.slice(0, 6));
  const recentTracks = $derived<Track[]>(library.tracks.filter((t) => t.available).slice(0, 6));

  // Separate quick-pick track mixes from Trending/Playlists/Albums shelves so
  // "Trending songs for you" stays as its own full card shelf.
  const songMixShelf = $derived.by(() => {
    const shelves = structuredHome?.shelves ?? [];
    return (
      shelves.find(
        (s) =>
          !s.title.toLowerCase().includes("trending") &&
          s.items.some((i) => i.itemType === "track") &&
          s.items.every((i) => i.itemType === "track"),
      ) ?? null
    );
  });

  const collectionShelves = $derived.by(() => {
    const shelves = structuredHome?.shelves ?? [];
    return shelves.filter((s) => s !== songMixShelf && s.items.length > 0);
  });

  // Fallback track mix when InnerTube structured shelves are empty but home tracks exist.
  const songMixItems = $derived.by<SongMixEntry[]>(() => {
    if (songMixShelf) {
      return songMixShelf.items.slice(0, 6).map((item) => ({
        track: {
          id: item.id,
          title: item.title,
          artist: cleanArtistSubtitle(item.subtitle),
          album: null,
          durationMs: item.durationMs ?? null,
          thumbnailUrl: item.thumbnailUrl ?? null,
        },
        artistId: item.artistId ?? null,
        albumId: item.albumId ?? null,
      }));
    }
    return providersStore.home.tracks.slice(0, 6).map((track) => ({
      track,
      artistId: null,
      albumId: null,
    }));
  });

  const heroMeta = $derived.by(() => {
    if (!last) return { artistId: null as string | null, albumId: null as string | null };
    const match = songMixItems.find(
      (entry) =>
        entry.track.title === last.title &&
        (!last.artist || entry.track.artist === last.artist),
    );
    return {
      artistId: match?.artistId ?? null,
      albumId: match?.albumId ?? null,
    };
  });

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

  async function refreshStructuredHome(force = false): Promise<void> {
    if (!providersStore.configs["youtube-music"]?.enabled) return;
    loadingHome = true;
    streamError = null;
    try {
      const [homeRes, fyRes] = await Promise.all([
        activeMood ? browseMood(activeMood) : getHome(),
        activeMood ? Promise.resolve(forYouTracks) : getForYouRecommendations().catch(() => [] as ProviderTrack[]),
        loadHomeFeed(force),
      ]);
      structuredHome = homeRes;
      if (!activeMood && fyRes.length > 0) {
        forYouTracks = fyRes;
      }
    } catch (err) {
      // Fall back quietly to providersStore.home tracks; never break local UI.
      if (providersStore.home.tracks.length === 0) {
        streamError = toAppError(err).message;
      }
    } finally {
      loadingHome = false;
    }
  }

  async function loadRecentlyPlayed(): Promise<void> {
    try {
      recentlyPlayed = await listRecentlyPlayed(12);
    } catch {
      // Keep previous list if DB read fails transiently.
    }
  }

  async function handleClearRecentlyPlayed(): Promise<void> {
    try {
      await clearRecentlyPlayed();
      recentlyPlayed = [];
    } catch (err) {
      streamError = toAppError(err).message;
    }
  }

  function playRecent(index: number): void {
    const target = recentlyPlayed[index];
    if (!target || !target.available) return;
    if (playback.state.trackId === target.id) {
      void runPlaybackCommand(() => (isPlaying ? pausePlayback() : resumePlayback()));
      return;
    }
    void playList(recentlyPlayed, index);
  }

  onMount(() => {
    void loadRecentlyPlayed();
    void loadProviders().then(() => {
      if (providersStore.configs["youtube-music"]?.enabled) {
        void refreshStructuredHome();
      }
    });
    const onGlobalRefresh = () => {
      void loadRecentlyPlayed();
      if (providersStore.configs["youtube-music"]?.enabled) {
        void refreshStructuredHome(true);
      }
    };
    window.addEventListener("muse:refresh", onGlobalRefresh);
    let unlistenRecent: (() => void) | null = null;
    let disposed = false;
    void onRecentlyPlayedChanged(() => {
      void loadRecentlyPlayed();
    }).then((fn) => {
      if (disposed) fn();
      else unlistenRecent = fn;
    });
    return () => {
      disposed = true;
      window.removeEventListener("muse:refresh", onGlobalRefresh);
      unlistenRecent?.();
    };
  });

  function handleCardImgError(event: Event): void {
    const img = event.currentTarget as HTMLImageElement;
    const next = artworkFallback(img.src);
    if (next && next !== img.src) {
      img.src = next;
      return;
    }
    img.style.visibility = "hidden";
  }

  async function selectMood(chip: MoodChip | null): Promise<void> {
    const nextParams = chip && activeMood !== chip.params ? chip.params : null;
    activeMood = nextParams;
    await refreshStructuredHome(false);
  }

  async function playStream(track: ProviderTrack): Promise<void> {
    playingKey = track.id;
    streamError = null;
    try {
      await playProviderTrack("youtube-music", track);
    } catch (err) {
      streamError = toAppError(err).message;
    } finally {
      if (playingKey === track.id) playingKey = null;
    }
  }

  function handleShelfItemClick(item: ShelfItem): void {
    if (item.itemType === "track") {
      void playStream({
        id: item.id,
        title: item.title,
        artist: cleanArtistSubtitle(item.subtitle),
        album: null,
        durationMs: item.durationMs ?? null,
        thumbnailUrl: item.thumbnailUrl ?? null,
      });
    } else if (item.itemType === "artist") {
      void goto(`/streaming/artist/${encodeURIComponent(item.id)}`);
    } else {
      // Both online playlists and online albums open in our full interactive detail view!
      void goto(`/streaming/collection/${encodeURIComponent(item.id)}`);
    }
  }
</script>

<section class="home">
  <!-- Mood filter chips (live YouTube Music discovery when streaming is enabled) -->
  {#if ytEnabled && structuredHome && structuredHome.moodChips.length > 0}
    <div class="mood-chips" role="tablist" aria-label="Mood filters">
      <button
        type="button"
        role="tab"
        aria-selected={activeMood === null}
        class={{ chip: true, active: activeMood === null }}
        onclick={() => void selectMood(null)}
      >
        All
      </button>
      {#each structuredHome.moodChips as chip (chip.params)}
        <button
          type="button"
          role="tab"
          aria-selected={activeMood === chip.params}
          class={{ chip: true, active: activeMood === chip.params }}
          onclick={() => void selectMood(chip)}
        >
          {chip.title}
        </button>
      {/each}
    </div>
  {/if}

  {#if scanning}
    <div class="banner" role="status" aria-live="polite">
      <div class="text">
        <h2>{scanTitle}</h2>
        <p class="path" title={currentFile ?? undefined}>{currentFile ?? "Reading folders…"}</p>
      </div>
      <button type="button" class="chip-btn" onclick={() => void cancelScan()}>Cancel</button>
    </div>
  {/if}

  {#if library.error}
    <p class="error" role="alert">{library.error.message}</p>
  {/if}

  {#if streamError}
    <div class="error error-dismissible" role="alert">
      <span>{streamError}</span>
      <button
        type="button"
        class="error-close"
        aria-label="Dismiss error"
        title="Dismiss"
        onclick={() => (streamError = null)}
      >
        <Icon name="x" size={14} />
      </button>
    </div>
  {/if}

  <!-- Blue Liquid Glass Continue Listening Hero Card -->
  {#if playback.state.trackId !== null && last}
    <section class="hero-card" aria-label="Continue listening">
      <div class="hero-art">
        <TrackArtwork track={lastTrack} thumbnailUrl={last.thumbnailUrl ?? null} size={544} />
      </div>
      <div class="hero-copy">
        <span class="hero-meta-tag">
          {last.id < 0 ? "YouTube Music" : "Local Library"}
          {#if formatBitrate(playback.state.bitrate)}
            · {formatBitrate(playback.state.bitrate)}
          {/if}
        </span>
        <h1 class="hero-title" title={last.title}>{last.title}</h1>
        <p class="hero-sub">
          {#if last.artist && ytEnabled}
            <button
              type="button"
              class="hero-artist-link"
              disabled={resolvingArtist !== null}
              onclick={() => void openArtist(heroMeta.artistId, last?.artist)}
              title={`Open artist ${last.artist}`}
            >
              {last.artist}
            </button>
          {:else}
            <span>{last.artist ?? "Unknown artist"}</span>
          {/if}
          {#if last.album ?? lastTrack?.album}
            <span> · {last.album ?? lastTrack?.album}</span>
          {/if}
        </p>
        <div class="hero-actions">
          <button
            type="button"
            class="hero-cta"
            onclick={() =>
              void runPlaybackCommand(() => (isPlaying ? pausePlayback() : resumePlayback()))}
          >
            <Icon name={isPlaying ? "pause" : "play"} size={15} />
            <span>{isPlaying ? "Pause" : "Play again"}</span>
          </button>
          <button
            type="button"
            class={{ "hero-icon-btn": true, active: lastIsFav }}
            aria-label={lastIsFav ? "Remove from Liked Songs" : "Add to Liked Songs"}
            aria-pressed={lastIsFav}
            onclick={() => {
              if (playback.state.trackId !== null) void toggleFavorite(playback.state.trackId);
            }}
          >
            <Icon name={lastIsFav ? "heart-filled" : "heart"} size={17} />
          </button>
          <TrackContextMenu
            track={{
              localTrackId: last.id > 0 ? last.id : null,
              title: last.title,
              artist: last.artist,
              artistId: heroMeta.artistId,
              album: last.album ?? lastTrack?.album ?? null,
              albumId: heroMeta.albumId,
              durationMs: last.durationMs,
              formatLabel: formatBitrate(playback.state.bitrate) || null,
            }}
            align="left"
          />
        </div>
      </div>
    </section>
  {/if}

  <!-- Recently Played shelf (local + streaming history persisted in SQLite) -->
  {#if recentlyPlayed.length > 0}
    <section class="shelf" aria-label="Recently played">
      <div class="shelf-head">
        <h2>Recently played</h2>
        <button type="button" class="link-btn" onclick={() => void handleClearRecentlyPlayed()}>
          Clear
        </button>
      </div>
      <div class="recent-strip">
        {#each recentlyPlayed as track, index (track.id)}
          <article
            class={{
              "recent-card": true,
              active: playback.state.trackId === track.id,
              unavailable: !track.available,
            }}
          >
            <div class="recent-art-wrap">
              <button
                type="button"
                class="recent-art"
                disabled={!track.available}
                onclick={() => playRecent(index)}
                aria-label={track.available ? `Play ${track.title}` : `${track.title} unavailable`}
                title={track.available ? `Play ${track.title}` : "Provider disabled or file unavailable"}
              >
                <TrackArtwork {track} thumbnailUrl={track.thumbnailUrl ?? null} size={226} />
                <span class="recent-play-badge" aria-hidden="true">
                  <Icon
                    name={playback.state.trackId === track.id && isPlaying ? "pause" : "play"}
                    size={14}
                  />
                </span>
              </button>
              <div class="recent-menu">
                <TrackContextMenu
                  track={{
                    localTrackId: track.id,
                    title: track.title,
                    artist: track.artist,
                    album: track.album,
                    durationMs: track.durationMs,
                    formatLabel:
                      track.id < 0
                        ? "YouTube Music"
                        : `${track.extension.toUpperCase()}${track.bitrateKbps ? ` · ${track.bitrateKbps} kbps` : ""}`,
                  }}
                />
              </div>
            </div>
            <button
              type="button"
              class="recent-title"
              disabled={!track.available}
              onclick={() => playRecent(index)}
              title={track.title}
            >
              {track.title}
            </button>
            {#if track.artist && (ytEnabled || track.artistId)}
              <button
                type="button"
                class="recent-artist"
                disabled={resolvingArtist !== null}
                onclick={() => {
                  if (track.artistId) void goto(`/artists/${track.artistId}`);
                  else void openArtist(null, track.artist);
                }}
                title={`Open artist ${track.artist}`}
              >
                {track.artist}
              </button>
            {:else}
              <span class="recent-sub">{track.artist ?? "Unknown artist"}</span>
            {/if}
          </article>
        {/each}
      </div>
    </section>
  {/if}

  <!-- Personalized "For you" recommendations (compact grid like Song mixes) -->
  {#if ytEnabled && !activeMood && forYouTracks.length > 0}
    <section class="shelf" aria-label="For you">
      <div class="shelf-head">
        <h2>For you</h2>
      </div>
      <div class="mix-grid">
        {#each forYouTracks.slice(0, 8) as track (track.id)}
          <div class={{ "mix-row": true, busy: playingKey === track.id }}>
            <button
              type="button"
              class="mix-cover"
              disabled={playingKey === track.id}
              onclick={() => void playStream(track)}
              aria-label={`Play ${track.title}`}
            >
              {#if track.thumbnailUrl}
                <img
                  src={sizedThumbUrl(track.thumbnailUrl, 160)}
                  alt=""
                  loading="lazy"
                  decoding="async"
                  referrerpolicy="no-referrer"
                  onerror={handleCardImgError}
                />
              {:else}
                <Icon name="music" size={18} />
              {/if}
              <span class="mix-play-overlay" aria-hidden="true">
                <Icon name={playingKey === track.id ? "more" : "play"} size={15} />
              </span>
            </button>
            <div class="mix-text">
              <button
                type="button"
                class="mix-title-btn"
                disabled={playingKey === track.id}
                onclick={() => void playStream(track)}
                title={track.title}
              >
                {track.title}
              </button>
              {#if track.artist}
                <button
                  type="button"
                  class="mix-artist-link"
                  disabled={resolvingArtist !== null}
                  onclick={(e) => {
                    e.stopPropagation();
                    void openArtist(null, track.artist);
                  }}
                  title={`Open artist ${track.artist}`}
                >
                  {track.artist}
                </button>
              {:else}
                <span class="mix-sub">YouTube Music</span>
              {/if}
            </div>
            <div class="mix-menu">
              <TrackContextMenu
                track={{
                  provider: "youtube-music",
                  providerTrack: track,
                  title: track.title,
                  artist: track.artist,
                  album: track.album,
                  durationMs: track.durationMs,
                }}
              />
            </div>
          </div>
        {/each}
      </div>
    </section>
  {/if}

  <!-- Song mixes: multi-column quick-pick grid with hover play overlay & context menu -->
  {#if ytEnabled}
    <section class="shelf" aria-label="Song mixes">
      <div class="shelf-head">
        <h2>{songMixShelf?.title ?? "Song mixes"}</h2>
        <button
          type="button"
          class="link-btn"
          disabled={loadingHome || providersStore.home.status === "loading"}
          onclick={() => void refreshStructuredHome(true)}
        >
          {loadingHome ? "Refreshing…" : "Refresh"}
        </button>
      </div>

      {#if songMixItems.length > 0}
        <div class="mix-grid">
          {#each songMixItems as entry (entry.track.id)}
            <div class={{ "mix-row": true, busy: playingKey === entry.track.id }}>
              <button
                type="button"
                class="mix-cover"
                disabled={playingKey === entry.track.id}
                onclick={() => void playStream(entry.track)}
                aria-label={`Play ${entry.track.title}`}
              >
                {#if entry.track.thumbnailUrl}
                  <img
                    src={sizedThumbUrl(entry.track.thumbnailUrl, 160)}
                    alt=""
                    loading="lazy"
                    decoding="async"
                    referrerpolicy="no-referrer"
                  />
                {:else}
                  <Icon name="music" size={18} />
                {/if}
                <span class="mix-play-overlay" aria-hidden="true">
                  <Icon name={playingKey === entry.track.id ? "more" : "play"} size={15} />
                </span>
              </button>
              <div class="mix-text">
                <button
                  type="button"
                  class="mix-title-btn"
                  disabled={playingKey === entry.track.id}
                  onclick={() => void playStream(entry.track)}
                  title={entry.track.title}
                >
                  {entry.track.title}
                </button>
                {#if entry.track.artist}
                  <button
                    type="button"
                    class="mix-artist-link"
                    disabled={resolvingArtist !== null}
                    onclick={(e) => {
                      e.stopPropagation();
                      void openArtist(entry.artistId, entry.track.artist);
                    }}
                    title={`Open artist ${entry.track.artist}`}
                  >
                    {entry.track.artist}
                  </button>
                {:else}
                  <span class="mix-sub">YouTube Music</span>
                {/if}
              </div>
              <div class="mix-menu">
                <TrackContextMenu
                  track={{
                    provider: "youtube-music",
                    providerTrack: entry.track,
                    title: entry.track.title,
                    artist: entry.track.artist,
                    artistId: entry.artistId,
                    album: entry.track.album,
                    albumId: entry.albumId,
                    durationMs: entry.track.durationMs,
                  }}
                />
              </div>
            </div>
          {/each}
        </div>
      {:else if loadingHome || providersStore.home.status === "loading"}
        <div class="mix-grid">
          {#each [0, 1, 2, 3, 4, 5] as i (i)}
            <div class="mix-row skeleton-row" aria-hidden="true">
              <div class="mix-cover skeleton"></div>
              <div class="mix-text">
                <div class="sk-line"></div>
                <div class="sk-line short"></div>
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </section>

    <!-- Clickable Online Playlists, Albums, and Artists shelves -->
    {#each collectionShelves as shelf (shelf.title)}
      <section class="shelf" aria-label={shelf.title}>
        <div class="shelf-head">
          <h2>{shelf.title}</h2>
        </div>
        <div class="collection-grid">
          {#each shelf.items.slice(0, 10) as item (item.id)}
            {#if item.itemType === "track"}
              <button
                type="button"
                class="collection-card"
                onclick={() => handleShelfItemClick(item)}
                title={`Play ${item.title}`}
              >
                <span class="c-cover">
                  {#if item.thumbnailUrl}
                    <img
                      src={sizedThumbUrl(item.thumbnailUrl, 226)}
                      alt=""
                      loading="lazy"
                      decoding="async"
                      referrerpolicy="no-referrer"
                      onerror={handleCardImgError}
                    />
                  {:else}
                    <Icon name="music" size={28} />
                  {/if}
                  <span class="c-badge" aria-hidden="true">
                    <Icon name="play" size={11} />
                  </span>
                </span>
                <span class="c-title" title={item.title}>{item.title}</span>
                <span class="c-sub" title={item.subtitle ?? "Track"}>
                  {item.subtitle ?? "Song"}
                </span>
              </button>
            {:else}
              <a
                class="collection-card"
                href={item.itemType === "artist"
                  ? `/streaming/artist/${encodeURIComponent(item.id)}`
                  : `/streaming/collection/${encodeURIComponent(item.id)}`}
                title={`Open ${item.title}`}
              >
                <span class={{ "c-cover": true, round: item.itemType === "artist" }}>
                  {#if item.thumbnailUrl}
                    <img
                      src={sizedThumbUrl(item.thumbnailUrl, 226)}
                      alt=""
                      loading="lazy"
                      decoding="async"
                      referrerpolicy="no-referrer"
                      onerror={handleCardImgError}
                    />
                  {:else}
                    <Icon
                      name={item.itemType === "artist" ? "user" : item.itemType === "album" ? "disc" : "music"}
                      size={28}
                    />
                  {/if}
                  <span class="c-badge" aria-hidden="true">
                    <Icon name={item.itemType === "artist" ? "user" : "play"} size={11} />
                  </span>
                </span>
                <span class="c-title" title={item.title}>{item.title}</span>
                <span class="c-sub" title={item.subtitle ?? item.itemType}>
                  {item.subtitle ??
                    (item.itemType === "album"
                      ? "Online Album"
                      : item.itemType === "artist"
                        ? "Artist"
                        : "Online Playlist")}
                </span>
              </a>
            {/if}
          {/each}
        </div>
      </section>
    {/each}
  {/if}

  <!-- Local Albums shelf (always available offline) -->
  {#if featuredAlbums.length > 0}
    <section class="shelf" aria-label="Local albums">
      <div class="shelf-head">
        <h2>Local albums</h2>
        <a href="/library?tab=albums" class="link-btn">See all</a>
      </div>
      <div class="collection-grid">
        {#each featuredAlbums as album (album.id)}
          <AlbumCard {album} />
        {/each}
      </div>
    </section>
  {/if}

  <!-- Local Tracks quick-play shelf -->
  {#if recentTracks.length > 0}
    <section class="shelf" aria-label="From your library">
      <div class="shelf-head">
        <h2>From your library</h2>
        <a href="/library" class="link-btn">Open library</a>
      </div>
      <div class="mix-grid">
        {#each recentTracks as track, index (track.id)}
          <div class={{ "mix-row": true, active: playback.state.trackId === track.id }}>
            <button type="button" class="mix-hit" onclick={() => void playList(recentTracks, index)}>
              <span class="mix-cover">
                <Icon name="music" size={16} />
                <TrackArtwork {track} />
                <span class="mix-play-overlay" aria-hidden="true">
                  <Icon name="play" size={15} />
                </span>
              </span>
              <span class="mix-text">
                <span class="mix-title" title={track.title}>{track.title}</span>
                <span class="mix-sub">
                  {[track.artist, track.extension.toUpperCase(), track.durationMs ? formatDuration(track.durationMs) : null]
                    .filter(Boolean)
                    .join(" · ")}
                </span>
              </span>
            </button>
            <div class="mix-menu">
              <TrackContextMenu
                track={{
                  localTrackId: track.id,
                  title: track.title,
                  artist: track.artist,
                  album: track.album,
                  durationMs: track.durationMs,
                  formatLabel: `${track.extension.toUpperCase()}${track.bitrateKbps ? ` · ${track.bitrateKbps} kbps` : ""}`,
                }}
              />
            </div>
          </div>
        {/each}
      </div>
    </section>
  {/if}

  {#if library.total === 0 && !ytEnabled}
    <div class="banner">
      <div class="text">
        <h2>Start listening in seconds</h2>
        <p>
          Add a local music folder in <a href="/library">Library</a>, or enable YouTube Music streaming in
          <a href="/settings">Settings</a>.
        </p>
      </div>
      <a href="/settings" class="chip-btn primary">Open Settings</a>
    </div>
  {/if}
</section>

<style>
  .home {
    display: flex;
    flex-direction: column;
    gap: 24px;
    padding-right: 4px;
  }

  .mood-chips {
    display: flex;
    gap: 8px;
    overflow-x: auto;
    padding-bottom: 2px;
    scrollbar-width: none;
  }

  .mood-chips::-webkit-scrollbar {
    display: none;
  }

  .chip {
    flex: 0 0 auto;
    padding: 7px 16px;
    border-radius: 999px;
    border: 1px solid rgba(220, 240, 255, 0.2);
    background: rgba(190, 222, 255, 0.1);
    color: var(--color-text-secondary);
    font-size: 13px;
    font-weight: 500;
    transition:
      background-color var(--duration-fast) ease,
      color var(--duration-fast) ease;
  }

  .chip:hover {
    background: rgba(210, 235, 255, 0.18);
    color: var(--color-text-primary);
  }

  .chip.active {
    background: var(--color-accent);
    border-color: transparent;
    color: var(--color-accent-ink);
    font-weight: 700;
  }

  /* Hero Resume Glass Card */
  .hero-card {
    display: flex;
    align-items: center;
    gap: 24px;
    padding: 22px 24px;
    border-radius: 26px;
    background: rgba(190, 222, 255, 0.1);
    backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    -webkit-backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    border: var(--lg-border);
    box-shadow: var(--lg-shadow), var(--lg-inset);
  }

  .hero-art {
    width: 140px;
    height: 140px;
    flex-shrink: 0;
    border-radius: 18px;
    overflow: hidden;
    background: rgba(190, 222, 255, 0.14);
    box-shadow: 0 14px 32px rgba(0, 8, 20, 0.45);
  }

  .hero-copy {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    flex: 1;
  }

  .hero-meta-tag {
    font-size: 12px;
    font-weight: 600;
    color: var(--color-sky);
  }

  .hero-title {
    font-size: clamp(26px, 3vw, 38px);
    font-weight: 800;
    letter-spacing: -0.025em;
    line-height: 1.08;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .hero-sub {
    font-size: 14.5px;
    color: var(--color-text-secondary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .hero-artist-link {
    padding: 0;
    border: none;
    background: transparent;
    color: var(--color-text-secondary);
    font-weight: 500;
    transition: color var(--duration-fast) ease;
  }

  .hero-artist-link:hover:not(:disabled) {
    color: var(--color-sky);
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  .hero-actions {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 8px;
  }

  .hero-cta {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 40px;
    padding: 0 22px;
    border: none;
    border-radius: 999px;
    background: var(--color-accent);
    color: var(--color-accent-ink);
    font-size: 13.5px;
    font-weight: 700;
    box-shadow: 0 8px 20px rgba(0, 8, 20, 0.35);
    transition: transform var(--duration-fast) var(--ease-liquid);
  }

  .hero-cta:hover {
    transform: scale(1.03);
  }

  .hero-icon-btn {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    border-radius: 50%;
    border: 1px solid rgba(220, 240, 255, 0.22);
    background: rgba(190, 222, 255, 0.12);
    color: var(--color-text-primary);
    transition: background-color var(--duration-fast) ease;
  }

  .hero-icon-btn:hover {
    background: rgba(210, 235, 255, 0.22);
  }

  .hero-icon-btn.active {
    color: var(--color-sky-strong);
    border-color: rgba(56, 189, 248, 0.45);
  }

  /* Shelves */
  .shelf {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .shelf-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
  }

  h2 {
    font-size: 19px;
    font-weight: 700;
    letter-spacing: -0.015em;
  }

  .link-btn {
    padding: 0;
    border: none;
    background: transparent;
    color: var(--color-sky);
    font-size: 12.5px;
    font-weight: 600;
  }

  .link-btn:hover:not(:disabled) {
    color: var(--color-text-primary);
  }

  /* Recently Played horizontal card strip (zero backdrop-filter for 60fps scroll) */
  .recent-strip {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: 148px;
    gap: 14px;
    overflow-x: auto;
    padding: 2px 2px 6px;
    scrollbar-width: thin;
    scrollbar-color: rgba(210, 235, 255, 0.22) transparent;
  }

  .recent-card {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    transition: transform var(--duration-normal) var(--ease-liquid);
  }

  .recent-card:hover {
    transform: translateY(-3px);
  }

  .recent-card.unavailable {
    opacity: 0.55;
  }

  .recent-art-wrap {
    position: relative;
    width: 100%;
    aspect-ratio: 1;
  }

  .recent-art {
    position: relative;
    display: block;
    width: 100%;
    height: 100%;
    padding: 0;
    border-radius: 15px;
    overflow: hidden;
    border: 1px solid rgba(220, 240, 255, 0.2);
    background: rgba(190, 222, 255, 0.12);
    box-shadow: 0 10px 24px rgba(0, 8, 20, 0.34);
    transition: border-color var(--duration-fast) ease;
  }

  .recent-card.active .recent-art {
    border-color: rgba(142, 208, 255, 0.65);
    box-shadow:
      0 10px 26px rgba(0, 8, 20, 0.42),
      0 0 0 1px rgba(142, 208, 255, 0.35);
  }

  .recent-play-badge {
    position: absolute;
    right: 9px;
    bottom: 9px;
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border-radius: 50%;
    background: var(--color-accent);
    color: var(--color-accent-ink);
    box-shadow: 0 6px 18px rgba(0, 8, 20, 0.45);
    opacity: 0;
    transform: translateY(4px) scale(0.92);
    transition:
      opacity var(--duration-fast) ease,
      transform var(--duration-fast) var(--ease-liquid);
  }

  .recent-card:hover .recent-play-badge,
  .recent-card:focus-within .recent-play-badge,
  .recent-card.active .recent-play-badge {
    opacity: 1;
    transform: translateY(0) scale(1);
  }

  .recent-menu {
    position: absolute;
    top: 7px;
    right: 7px;
    border-radius: 50%;
    background: rgba(8, 21, 34, 0.72);
    opacity: 0;
    transition: opacity var(--duration-fast) ease;
  }

  .recent-card:hover .recent-menu,
  .recent-card:focus-within .recent-menu {
    opacity: 1;
  }

  .recent-title,
  .recent-artist,
  .recent-sub {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .recent-title {
    padding: 0;
    border: none;
    background: transparent;
    color: var(--color-text-primary);
    font-size: 13.5px;
    font-weight: 600;
    text-align: left;
  }

  .recent-title:hover:not(:disabled),
  .recent-card.active .recent-title {
    color: var(--color-sky);
  }

  .recent-artist,
  .recent-sub {
    font-size: 12px;
    color: var(--color-text-muted);
  }

  .recent-artist {
    padding: 0;
    border: none;
    background: transparent;
    text-align: left;
    transition: color var(--duration-fast) ease;
  }

  .recent-artist:hover:not(:disabled) {
    color: var(--color-sky);
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  /* Song mixes 3-column compact grid */
  .mix-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(270px, 1fr));
    gap: 8px 16px;
  }

  .mix-row {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px;
    border-radius: 13px;
    border: 1px solid transparent;
    transition:
      background-color var(--duration-fast) ease,
      border-color var(--duration-fast) ease;
  }

  .mix-row:hover,
  .mix-row:focus-within,
  .mix-row.active {
    background: rgba(210, 235, 255, 0.11);
    border-color: rgba(220, 240, 255, 0.18);
  }

  .mix-row.busy {
    opacity: 0.7;
  }

  .mix-hit {
    display: flex;
    align-items: center;
    gap: 12px;
    flex: 1;
    min-width: 0;
    border: none;
    padding: 0;
    background: transparent;
    color: inherit;
    text-align: left;
  }

  .mix-cover {
    position: relative;
    display: grid;
    place-items: center;
    width: 46px;
    height: 46px;
    padding: 0;
    border: none;
    flex-shrink: 0;
    border-radius: 10px;
    overflow: hidden;
    background: rgba(190, 222, 255, 0.12);
    color: var(--color-text-secondary);
  }

  .mix-cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .mix-play-overlay {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    background: rgba(8, 21, 34, 0.62);
    color: var(--color-text-primary);
    opacity: 0;
    transition: opacity var(--duration-fast) ease;
  }

  .mix-row:hover .mix-play-overlay,
  .mix-row:focus-within .mix-play-overlay {
    opacity: 1;
  }

  .mix-text {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    min-width: 0;
    flex: 1;
    gap: 1px;
  }

  .mix-title,
  .mix-title-btn,
  .mix-sub,
  .mix-artist-link {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .mix-title,
  .mix-title-btn {
    font-size: 13.5px;
    font-weight: 600;
    color: var(--color-text-primary);
  }

  .mix-title-btn {
    padding: 0;
    border: none;
    background: transparent;
    text-align: left;
  }

  .mix-title-btn:hover:not(:disabled) {
    color: var(--color-sky);
  }

  .mix-sub,
  .mix-artist-link {
    font-size: 12px;
    color: var(--color-text-muted);
  }

  .mix-artist-link {
    padding: 0;
    border: none;
    background: transparent;
    text-align: left;
    transition: color var(--duration-fast) ease;
  }

  .mix-artist-link:hover:not(:disabled) {
    color: var(--color-sky);
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  .mix-menu {
    opacity: 0;
    transition: opacity var(--duration-fast) ease;
  }

  .mix-row:hover .mix-menu,
  .mix-row:focus-within .mix-menu {
    opacity: 1;
  }

  /* Clickable Online Playlists, Albums, and Artists grid */
  .collection-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(168px, 1fr));
    gap: 16px;
  }

  .collection-card {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 0;
    border: none;
    background: transparent;
    color: var(--color-text-primary);
    text-align: left;
    transition: transform var(--duration-normal) var(--ease-liquid);
  }

  .collection-card:hover {
    transform: translateY(-3px);
  }

  .c-cover {
    position: relative;
    display: grid;
    place-items: center;
    width: 100%;
    aspect-ratio: 1;
    border-radius: 15px;
    overflow: hidden;
    background: rgba(190, 222, 255, 0.12);
    border: 1px solid rgba(220, 240, 255, 0.2);
    box-shadow: 0 12px 28px rgba(0, 8, 20, 0.35);
    color: var(--color-text-secondary);
  }

  .c-cover.round {
    border-radius: 50%;
  }

  .c-cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .c-badge {
    position: absolute;
    top: 10px;
    left: 10px;
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 50%;
    background: rgba(8, 21, 34, 0.65);
    border: 1px solid rgba(255, 255, 255, 0.28);
    color: var(--color-text-primary);
    transition: transform var(--duration-fast) ease;
  }

  .collection-card:hover .c-badge {
    transform: scale(1.08);
    background: var(--color-accent);
    color: var(--color-accent-ink);
  }

  .c-title,
  .c-sub {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .c-title {
    font-size: 13.5px;
    font-weight: 600;
  }

  .c-sub {
    font-size: 12px;
    color: var(--color-text-muted);
  }

  .banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 16px 20px;
    border-radius: 18px;
    border: var(--lg-border);
    background: rgba(190, 222, 255, 0.09);
  }

  .banner h2 {
    font-size: 15px;
  }

  .banner p {
    color: var(--color-text-secondary);
    font-size: 13px;
    margin-top: 2px;
  }

  .banner a:not(.chip-btn) {
    color: var(--color-sky);
    font-weight: 600;
  }

  .chip-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    height: 34px;
    padding: 0 16px;
    border-radius: 999px;
    border: 1px solid rgba(220, 240, 255, 0.24);
    background: rgba(190, 222, 255, 0.12);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.2);
    color: var(--color-text-primary);
    font-size: 12.5px;
    font-weight: 600;
    transition:
      background-color var(--duration-fast) ease,
      transform var(--duration-fast) var(--ease-liquid);
  }

  .chip-btn:hover {
    background: rgba(210, 235, 255, 0.22);
  }

  .chip-btn.primary {
    border-color: transparent;
    background: var(--color-accent);
    color: var(--color-accent-ink);
    box-shadow: 0 8px 20px rgba(0, 10, 24, 0.32);
  }

  .chip-btn.primary:hover {
    transform: translateY(-1px);
  }

  .error {
    padding: 12px 16px;
    border-radius: 12px;
    border: 1px solid rgba(255, 140, 140, 0.35);
    background: rgba(255, 100, 100, 0.14);
    color: #ffd9d9;
    font-size: 13px;
  }

  .error-dismissible {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .error-close {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: inherit;
  }

  .sk-line {
    height: 12px;
    width: 72%;
    border-radius: 6px;
    background: rgba(190, 222, 255, 0.12);
  }

  .sk-line.short {
    margin-top: 6px;
    width: 48%;
  }

  @media (prefers-reduced-motion: reduce) {
    .recent-card,
    .recent-play-badge {
      transition: none;
    }
    .recent-card:hover {
      transform: none;
    }
  }

  @media (max-width: 760px) {
    .hero-card {
      flex-direction: column;
      align-items: flex-start;
    }
    .hero-art {
      width: 112px;
      height: 112px;
    }
  }
</style>
