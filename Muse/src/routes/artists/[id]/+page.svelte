<script lang="ts">
  import { page } from "$app/state";

  import AlbumCard from "$lib/components/library/AlbumCard.svelte";
  import EmptyState from "$lib/components/library/EmptyState.svelte";
  import PageHeader from "$lib/components/library/PageHeader.svelte";
  import TrackList from "$lib/components/library/TrackList.svelte";
  import { getArtist } from "$lib/services/tauri/library";
  import { playList, playback } from "$lib/stores/playback.svelte";
  import { toAppError, type AppError } from "$lib/types/errors";
  import type { ArtistDetail } from "$lib/types/library";

  const artistId = $derived(Number(page.params.id));

  let detail = $state<ArtistDetail | null>(null);
  let loading = $state(true);
  let error = $state<AppError | null>(null);

  async function load(id: number): Promise<void> {
    loading = true;
    error = null;
    try {
      detail = await getArtist(id);
    } catch (caught) {
      error = toAppError(caught);
      detail = null;
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    if (Number.isFinite(artistId)) void load(artistId);
  });

  function onplay(index: number): void {
    if (detail) void playList(detail.tracks, index);
  }
</script>

<section class="artist-page">
  <PageHeader title="" back={{ href: "/artists", label: "Artists" }} />

  {#if error}
    <p class="error" role="alert">
      {error.message}
      <button type="button" class="link" onclick={() => void load(artistId)}>Retry</button>
    </p>
  {:else if loading}
    <p class="status" role="status">Loading artist…</p>
  {:else if !detail}
    <EmptyState
      icon="user"
      title="Artist not found"
      body="It may have been removed when its tracks or folder were removed."
    >
      <a class="button" href="/artists">Back to Artists</a>
    </EmptyState>
  {:else}
    <header class="hero">
      <span class="avatar" aria-hidden="true">{detail.artist.name.slice(0, 1).toUpperCase()}</span>
      <div class="hero-text">
        <span class="eyebrow">Artist</span>
        <h1>{detail.artist.name}</h1>
        <p class="meta">
          {detail.artist.trackCount}
          {detail.artist.trackCount === 1 ? "track" : "tracks"} · {detail.artist.albumCount}
          {detail.artist.albumCount === 1 ? "album" : "albums"}
        </p>
        <div class="hero-actions">
          <button type="button" onclick={() => onplay(0)} disabled={detail.tracks.every((track) => !track.available)}>
            Play
          </button>
        </div>
      </div>
    </header>

    {#if detail.albums.length > 0}
      <section>
        <h2>Albums <span class="count">{detail.albums.length}</span></h2>
        <div class="album-grid">
          {#each detail.albums as album (album.id)}
            <AlbumCard {album} />
          {/each}
        </div>
      </section>
    {/if}

    <section>
      <h2>Tracks <span class="count">{detail.tracks.length}</span></h2>
      {#if detail.tracks.length === 0}
        <p class="status">No tracks indexed for this artist.</p>
      {:else}
        <TrackList tracks={detail.tracks} currentTrackId={playback.state.trackId} {onplay} />
      {/if}
    </section>
  {/if}
</section>

<style>
  .artist-page {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
  }

  .hero {
    display: flex;
    align-items: flex-end;
    gap: var(--space-5);
    flex-wrap: wrap;
  }

  .avatar {
    display: grid;
    place-items: center;
    width: 148px;
    height: 148px;
    border-radius: 50%;
    border: 1px solid rgba(220, 240, 255, 0.22);
    background: linear-gradient(135deg, rgba(56, 189, 248, 0.42), rgba(59, 91, 181, 0.55));
    font-size: 52px;
    font-weight: 600;
    box-shadow: 0 18px 40px rgba(0, 8, 20, 0.42);
  }

  .hero-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .eyebrow {
    color: var(--color-text-secondary);
    font-size: 12px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.08em;
  }

  h1 {
    font-size: 40px;
    font-weight: 600;
    letter-spacing: -0.01em;
    line-height: 1.1;
  }

  h2 {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    font-size: 15.5px;
    font-weight: 600;
    margin-bottom: var(--space-2);
  }

  .count {
    padding: 1px 8px;
    border-radius: 999px;
    border: 1px solid rgba(220, 240, 255, 0.18);
    background: rgba(190, 222, 255, 0.1);
    color: var(--color-text-secondary);
    font-size: 12px;
    font-weight: 600;
  }

  .meta {
    color: var(--color-text-secondary);
    font-size: 13.5px;
    font-weight: 500;
  }

  .hero-actions {
    margin-top: var(--space-3);
  }

  button,
  .button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    height: 36px;
    padding: 0 var(--space-6);
    border-radius: 999px;
    border: none;
    background: var(--color-accent);
    color: var(--color-accent-ink);
    font-size: 13px;
    font-weight: 600;
    box-shadow: 0 8px 20px rgba(0, 8, 20, 0.32);
    transition:
      filter var(--duration-fast) ease,
      transform var(--duration-fast) ease;
  }

  button:hover:not(:disabled),
  .button:hover {
    filter: brightness(1.06);
  }

  button:active:not(:disabled) {
    transform: scale(0.97);
  }

  button:disabled {
    opacity: 0.45;
  }

  .album-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: var(--space-4);
  }

  .status {
    color: var(--color-text-secondary);
    font-size: 13px;
  }

  .error {
    padding: var(--space-3) var(--space-4);
    border-radius: var(--radius-sm);
    border: 1px solid rgba(255, 120, 120, 0.35);
    background: rgba(255, 90, 90, 0.12);
    color: #ffd9d9;
    font-size: 13px;
  }

  .link {
    margin-left: var(--space-2);
    height: auto;
    padding: 0;
    border: none;
    background: transparent;
    color: var(--color-sky);
    box-shadow: none;
    font-size: 13px;
    font-weight: 600;
    text-decoration: underline;
  }

  .link:hover {
    color: var(--color-text-primary);
    filter: none;
  }

  @media (max-width: 760px) {
    .avatar {
      width: 96px;
      height: 96px;
      font-size: 36px;
    }

    h1 {
      font-size: 30px;
    }
  }
</style>
