<script lang="ts">
  import { page } from "$app/state";

  import EmptyState from "$lib/components/library/EmptyState.svelte";
  import PageHeader from "$lib/components/library/PageHeader.svelte";
  import TrackList from "$lib/components/library/TrackList.svelte";
  import AlbumArtwork from "$lib/components/ui/AlbumArtwork.svelte";
  import Icon from "$lib/components/ui/Icon.svelte";
  import { getAlbum } from "$lib/services/tauri/library";
  import { playList, playback } from "$lib/stores/playback.svelte";
  import { toAppError, type AppError } from "$lib/types/errors";
  import type { AlbumDetail } from "$lib/types/library";

  const albumId = $derived(Number(page.params.id));

  let detail = $state<AlbumDetail | null>(null);
  let loading = $state(true);
  let error = $state<AppError | null>(null);

  async function load(id: number): Promise<void> {
    loading = true;
    error = null;
    try {
      detail = await getAlbum(id);
    } catch (caught) {
      error = toAppError(caught);
      detail = null;
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    if (Number.isFinite(albumId)) void load(albumId);
  });

  function onplay(index: number): void {
    if (detail) void playList(detail.tracks, index);
  }
</script>

<section class="album-page">
  <PageHeader
    title={detail?.album.title ?? ""}
    subtitle={detail
      ? `${detail.album.artist ?? "Unknown artist"} · ${detail.tracks.length} ${detail.tracks.length === 1 ? "track" : "tracks"}`
      : undefined}
    back={{ href: "/albums", label: "Albums" }}
  >
    {#snippet cover()}
      <span class="cover" aria-hidden="true">
        {#if detail?.album.artworkId}
          <AlbumArtwork artworkId={detail.album.artworkId} />
        {:else}
          <Icon name="disc" size={46} />
        {/if}
      </span>
    {/snippet}
    {#snippet actions()}
      {#if detail}
        <button type="button" onclick={() => onplay(0)} disabled={detail.tracks.every((track) => !track.available)}>
          Play
        </button>
      {/if}
    {/snippet}
  </PageHeader>

  {#if error}
    <p class="error" role="alert">
      {error.message}
      <button type="button" class="link" onclick={() => void load(albumId)}>Retry</button>
    </p>
  {:else if loading}
    <p class="status" role="status">Loading album…</p>
  {:else if !detail}
    <EmptyState
      icon="disc"
      title="Album not found"
      body="It may have been removed when its tracks or folder were removed."
    >
      <a class="button" href="/albums">Back to Albums</a>
    </EmptyState>
  {:else}
    <TrackList tracks={detail.tracks} currentTrackId={playback.state.trackId} showAlbum={false} {onplay} />
  {/if}
</section>

<style>
  .album-page {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
  }

  .cover {
    position: relative;
    overflow: hidden;
    display: grid;
    place-items: center;
    width: 176px;
    height: 176px;
    border-radius: var(--radius-md);
    border: 1px solid rgba(220, 240, 255, 0.18);
    background: rgba(190, 222, 255, 0.1);
    color: var(--color-text-secondary);
    box-shadow: 0 18px 40px rgba(0, 8, 20, 0.42);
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
    .cover {
      width: 120px;
      height: 120px;
    }
  }
</style>
