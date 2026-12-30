<script lang="ts">
  import { page } from "$app/state";

  import EmptyState from "$lib/components/library/EmptyState.svelte";
  import TrackContextMenu from "$lib/components/player/TrackContextMenu.svelte";
  import Icon from "$lib/components/ui/Icon.svelte";
  import { artworkFallback, sizedThumbUrl } from "$lib/format";
  import {
    browseArtist,
    type BrowseArtist,
    type InnerTubeItem,
  } from "$lib/services/tauri/innertube";
  import { providerPlayCollection } from "$lib/services/tauri/providers";
  import { playback } from "$lib/stores/playback.svelte";
  import { toAppError } from "$lib/types/errors";
  import type { ProviderTrack } from "$lib/types/providers";

  const artistId = $derived(page.params.id ?? "");

  let artist = $state<BrowseArtist | null>(null);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let playing = $state(false);

  $effect(() => {
    const id = artistId;
    if (!id) return;
    loading = true;
    error = null;
    artist = null;
    void browseArtist(id)
      .then((res) => {
        if (artistId === id) artist = res;
      })
      .catch((err) => {
        if (artistId === id) error = toAppError(err).message;
      })
      .finally(() => {
        if (artistId === id) loading = false;
      });
  });

  function toProviderTrack(item: InnerTubeItem): ProviderTrack {
    return {
      id: item.id,
      title: item.title,
      artist: item.artist ?? artist?.name ?? null,
      album: item.album ?? null,
      durationMs: item.durationMs ?? null,
      thumbnailUrl: item.artworkUrl ?? artist?.bannerUrl ?? null,
    };
  }

  async function playTopSongs(startIndex = 0, shuffle = false): Promise<void> {
    if (!artist || artist.topSongs.length === 0 || playing) return;
    playing = true;
    error = null;
    try {
      const tracks = artist.topSongs.map(toProviderTrack);
      await providerPlayCollection("youtube-music", tracks, startIndex, shuffle);
    } catch (err) {
      error = toAppError(err).message;
    } finally {
      playing = false;
    }
  }

  function albumSubtitle(item: InnerTubeItem, fallback: string): string {
    if (item.artist) return item.artist;
    if (item.year) return String(item.year);
    return fallback;
  }

  let bannerFailed = $state(false);
  $effect(() => {
    void artistId;
    void artist?.bannerUrl;
    bannerFailed = false;
  });

  const resolvedBannerUrl = $derived(
    (!bannerFailed && artist?.bannerUrl) ||
      artist?.latestRelease?.artworkUrl ||
      artist?.topSongs[0]?.artworkUrl ||
      null,
  );

  function handleImgError(event: Event): void {
    const img = event.currentTarget as HTMLImageElement;
    const next = artworkFallback(img.src);
    if (next && next !== img.src) {
      img.src = next;
      return;
    }
    img.style.visibility = "hidden";
  }

  function handleBannerError(event: Event): void {
    const img = event.currentTarget as HTMLImageElement;
    const next = artworkFallback(img.src);
    if (next && next !== img.src) {
      img.src = next;
      return;
    }
    if (!bannerFailed && artist?.bannerUrl) {
      bannerFailed = true;
      return;
    }
    img.style.visibility = "hidden";
  }
  const displayError = $derived(error ?? playback.error?.message ?? null);
  const needsSettings = $derived(
    Boolean(displayError && /settings|turned off|not configured|youtube music/i.test(displayError)),
  );
</script>

<section class="artist-page">
  {#if displayError}
    <div class="error-banner" role="alert">
      <span>{displayError}</span>
      {#if needsSettings}
        <a class="error-cta" href="/settings">Open Settings</a>
      {/if}
    </div>
  {/if}

  {#if loading}
    <div class="banner-skel" aria-busy="true"></div>
  {:else if !artist}
    <EmptyState
      icon="user"
      title="Could not load artist"
      body="Make sure YouTube Music is enabled in Settings and try again."
    />
  {:else}
    <!-- Full-bleed artist banner fading smoothly into #081522 -->
    <header class="banner">
      {#if resolvedBannerUrl}
        {#key resolvedBannerUrl}
          <img
            class="banner-img"
            src={resolvedBannerUrl}
            alt=""
            decoding="async"
            referrerpolicy="no-referrer"
            onerror={handleBannerError}
          />
        {/key}
      {:else}
        <div class="banner-fallback" aria-hidden="true"></div>
      {/if}
      <div class="banner-scrim" aria-hidden="true"></div>

      <div class="banner-center">
        <h1>{artist.name}</h1>
        {#if artist.topSongs.length > 0}
          <div class="banner-actions">
            <button
              type="button"
              class="hero-play"
              aria-label={`Play ${artist.name}`}
              title={`Play ${artist.name}`}
              disabled={playing}
              onclick={() => void playTopSongs(0, false)}
            >
              <Icon name="play" size={22} />
            </button>
            {#if artist.topSongs.length > 1}
              <button
                type="button"
                class="hero-glass-btn"
                aria-label={`Shuffle ${artist.name}`}
                title="Shuffle"
                disabled={playing}
                onclick={() => void playTopSongs(0, true)}
              >
                <Icon name="shuffle" size={16} />
                <span>Shuffle</span>
              </button>
            {/if}
          </div>
        {/if}
      </div>
    </header>

    <!-- Latest Release + Top Songs side by side -->
    <div class={{ "featured-row": true, "has-latest": Boolean(artist.latestRelease) }}>
      {#if artist.latestRelease}
        <section class="latest-col" aria-labelledby="latest-heading">
          <h2 id="latest-heading">Latest Release</h2>
          <a
            class="latest-card"
            href={`/streaming/collection/${encodeURIComponent(artist.latestRelease.id)}`}
          >
            <span class="latest-cover">
              {#if artist.latestRelease.artworkUrl}
                <img
                  src={sizedThumbUrl(artist.latestRelease.artworkUrl, 226)}
                  alt=""
                  loading="lazy"
                  decoding="async"
                  referrerpolicy="no-referrer"
                  onerror={handleImgError}
                />
              {:else}
                <Icon name="disc" size={34} />
              {/if}
            </span>
            <span class="latest-meta">
              <span class="latest-sub">{albumSubtitle(artist.latestRelease, "Release")}</span>
              <span class="latest-title">{artist.latestRelease.title}</span>
              {#if artist.latestRelease.year && !(artist.latestRelease.artist?.includes(String(artist.latestRelease.year)))}
                <span class="latest-year">{artist.latestRelease.year}</span>
              {/if}
            </span>
          </a>
        </section>
      {/if}

      {#if artist.topSongs.length > 0}
        <section class="top-col" aria-labelledby="top-songs-heading">
          <h2 id="top-songs-heading">Top Songs</h2>
          <div class="top-grid">
            {#each artist.topSongs.slice(0, 8) as song, index (song.id)}
              <div class="song-tile">
                <button
                  type="button"
                  class="song-hit"
                  disabled={playing}
                  onclick={() => void playTopSongs(index)}
                >
                  <span class="song-art">
                    {#if song.artworkUrl}
                      <img
                        src={sizedThumbUrl(song.artworkUrl, 160)}
                        alt=""
                        loading="lazy"
                        decoding="async"
                        referrerpolicy="no-referrer"
                        onerror={handleImgError}
                      />
                    {:else}
                      <Icon name="music" size={16} />
                    {/if}
                    <span class="play-overlay" aria-hidden="true">
                      <Icon name="play" size={14} />
                    </span>
                  </span>
                  <span class="song-copy">
                    <span class="song-title">{song.title}</span>
                    <span class="song-artist">{song.artist ?? artist.name}</span>
                  </span>
                </button>
                <TrackContextMenu
                  track={{
                    provider: "youtube-music",
                    providerTrack: toProviderTrack(song),
                    title: song.title,
                    artist: song.artist ?? artist.name,
                    artistId: artist.id,
                    album: song.album ?? null,
                    albumId: song.albumId ?? null,
                    durationMs: song.durationMs ?? null,
                  }}
                />
              </div>
            {/each}
          </div>
        </section>
      {/if}
    </div>

    {#if artist.albums.length > 0}
      <section class="albums-section" aria-labelledby="albums-heading">
        <h2 id="albums-heading">Albums</h2>
        <div class="album-shelf">
          {#each artist.albums as album (album.id)}
            <a
              class="album-card"
              href={`/streaming/collection/${encodeURIComponent(album.id)}`}
            >
              <span class="album-cover">
                {#if album.artworkUrl}
                  <img
                    src={sizedThumbUrl(album.artworkUrl, 226)}
                    alt=""
                    loading="lazy"
                    decoding="async"
                    referrerpolicy="no-referrer"
                    onerror={handleImgError}
                  />
                {:else}
                  <Icon name="disc" size={28} />
                {/if}
              </span>
              <span class="album-title">{album.title}</span>
              <span class="album-sub">
                {albumSubtitle(album, "Album")}
              </span>
            </a>
          {/each}
        </div>
      </section>
    {/if}

    {#if artist.description}
      <section class="about" aria-labelledby="about-heading">
        <h2 id="about-heading">About</h2>
        <p>{artist.description}</p>
      </section>
    {/if}
  {/if}
</section>

<style>
  .artist-page {
    display: flex;
    flex-direction: column;
    gap: 28px;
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

  /* Full-bleed banner fading seamlessly into #081522 */
  .banner {
    position: relative;
    height: 300px;
    margin: -12px -24px 0;
    overflow: hidden;
    display: flex;
    align-items: flex-end;
    justify-content: center;
    padding-bottom: 26px;
  }

  .banner-img,
  .banner-fallback {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    object-position: center 22%;
  }

  .banner-fallback {
    background: radial-gradient(circle at 50% 25%, rgba(56, 189, 248, 0.4), rgba(8, 21, 34, 0.96));
  }

  .banner-scrim {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      180deg,
      rgba(8, 21, 34, 0.08) 0%,
      rgba(8, 21, 34, 0.42) 55%,
      rgba(8, 21, 34, 0.88) 84%,
      #081522 100%
    );
  }

  .banner-center {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    text-align: center;
    padding: 0 24px;
  }

  .banner-center h1 {
    font-size: clamp(32px, 4.4vw, 52px);
    font-weight: 800;
    letter-spacing: -0.03em;
    line-height: 1.04;
    color: #f2f8ff;
    text-shadow: 0 6px 26px rgba(0, 8, 20, 0.65);
  }

  .banner-actions {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .hero-play {
    display: grid;
    place-items: center;
    width: 52px;
    height: 52px;
    border: none;
    border-radius: 50%;
    background: var(--color-accent);
    color: var(--color-accent-ink);
    box-shadow: 0 10px 28px rgba(0, 10, 24, 0.5);
    transition: transform var(--duration-fast) var(--ease-liquid);
  }

  .hero-play:hover:not(:disabled) {
    transform: scale(1.06);
  }

  .hero-play:disabled,
  .hero-glass-btn:disabled {
    opacity: 0.55;
  }

  .hero-glass-btn {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    height: 44px;
    padding: 0 18px;
    border-radius: 999px;
    border: 1px solid rgba(220, 240, 255, 0.28);
    background: rgba(190, 222, 255, 0.14);
    backdrop-filter: blur(18px) saturate(160%);
    -webkit-backdrop-filter: blur(18px) saturate(160%);
    box-shadow:
      0 10px 26px rgba(0, 10, 24, 0.36),
      inset 0 1px 0 rgba(255, 255, 255, 0.24);
    color: var(--color-text-primary);
    font-size: 13.5px;
    font-weight: 600;
    transition:
      background-color var(--duration-fast) ease,
      border-color var(--duration-fast) ease,
      transform var(--duration-fast) var(--ease-liquid);
  }

  .hero-glass-btn:hover:not(:disabled) {
    transform: translateY(-1px);
    background: rgba(210, 235, 255, 0.24);
    border-color: rgba(142, 208, 255, 0.45);
  }

  h2 {
    font-size: 18px;
    font-weight: 700;
    letter-spacing: -0.015em;
    margin-bottom: 12px;
    color: var(--color-text-primary);
  }

  .featured-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 24px;
    align-items: start;
  }

  .featured-row.has-latest {
    grid-template-columns: minmax(260px, 340px) minmax(0, 1fr);
  }

  .latest-card {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 14px;
    border-radius: 20px;
    border: 1px solid rgba(220, 240, 255, 0.22);
    background: var(--lg-gradient);
    backdrop-filter: blur(18px) saturate(160%);
    -webkit-backdrop-filter: blur(18px) saturate(160%);
    box-shadow: var(--lg-shadow), var(--lg-inset);
    transition:
      transform var(--duration-fast) var(--ease-liquid),
      background-color var(--duration-fast) ease,
      border-color var(--duration-fast) ease;
  }

  .latest-card:hover {
    transform: translateY(-2px);
    border-color: rgba(142, 208, 255, 0.36);
    background: linear-gradient(145deg, rgba(190, 222, 255, 0.2), rgba(142, 208, 255, 0.1));
  }

  .latest-cover {
    width: 112px;
    height: 112px;
    flex-shrink: 0;
    border-radius: 14px;
    overflow: hidden;
    display: grid;
    place-items: center;
    background: rgba(190, 222, 255, 0.12);
    color: var(--color-sky);
  }

  .latest-cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .latest-meta {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .latest-sub {
    font-size: 11.5px;
    font-weight: 600;
    color: var(--color-sky);
  }

  .latest-title {
    font-size: 15px;
    font-weight: 700;
    color: var(--color-text-primary);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .latest-year {
    font-size: 12px;
    color: var(--color-text-muted);
  }

  /* Top songs 2-column grid */
  .top-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px 14px;
  }

  .song-tile {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 8px;
    border-radius: 14px;
    transition: background-color var(--duration-fast) ease;
  }

  .song-tile:hover {
    background: rgba(210, 235, 255, 0.12);
  }

  .song-hit {
    display: flex;
    align-items: center;
    gap: 12px;
    flex: 1;
    min-width: 0;
    border: none;
    background: transparent;
    color: var(--color-text-primary);
    text-align: left;
  }

  .song-art {
    position: relative;
    width: 46px;
    height: 46px;
    flex-shrink: 0;
    border-radius: 10px;
    overflow: hidden;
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

  .play-overlay {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    background: rgba(8, 21, 34, 0.58);
    color: #f2f8ff;
    opacity: 0;
    transition: opacity var(--duration-fast) ease;
  }

  .song-tile:hover .play-overlay {
    opacity: 1;
  }

  .song-copy {
    display: flex;
    flex-direction: column;
    min-width: 0;
    gap: 2px;
  }

  .song-title,
  .song-artist {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .song-title {
    font-size: 13.5px;
    font-weight: 600;
  }

  .song-artist {
    font-size: 12px;
    color: var(--color-text-secondary);
  }

  /* Albums shelf */
  .album-shelf {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(156px, 1fr));
    gap: 14px;
  }

  .album-card {
    display: flex;
    flex-direction: column;
    gap: 7px;
    padding: 12px;
    border-radius: 18px;
    border: 1px solid rgba(220, 240, 255, 0.18);
    background: rgba(190, 222, 255, 0.08);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.14);
    transition:
      transform var(--duration-fast) var(--ease-liquid),
      background-color var(--duration-fast) ease,
      border-color var(--duration-fast) ease;
  }

  .album-card:hover {
    transform: translateY(-2px);
    background: rgba(210, 235, 255, 0.16);
    border-color: rgba(142, 208, 255, 0.34);
  }

  .album-cover {
    aspect-ratio: 1 / 1;
    border-radius: 12px;
    overflow: hidden;
    display: grid;
    place-items: center;
    background: rgba(190, 222, 255, 0.12);
    color: var(--color-sky);
  }

  .album-cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .album-title,
  .album-sub {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .album-title {
    font-size: 13.5px;
    font-weight: 600;
    color: var(--color-text-primary);
  }

  .album-sub {
    font-size: 12px;
    color: var(--color-text-muted);
  }

  .about p {
    max-width: 72ch;
    font-size: 13.5px;
    line-height: 1.6;
    color: var(--color-text-secondary);
  }

  .banner-skel {
    height: 300px;
    border-radius: 22px;
    background: rgba(190, 222, 255, 0.1);
  }

  @media (max-width: 960px) {
    .featured-row.has-latest {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  @media (max-width: 680px) {
    .top-grid {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
