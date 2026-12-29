<script lang="ts">
  import EmptyState from "$lib/components/library/EmptyState.svelte";
  import TrackList from "$lib/components/library/TrackList.svelte";
  import Icon from "$lib/components/ui/Icon.svelte";
  import { favorites, refreshFavorites } from "$lib/stores/favorites.svelte";
  import { playList, playback } from "$lib/stores/playback.svelte";

  $effect(() => {
    void refreshFavorites();
  });

  function onplay(index: number): void {
    void playList(favorites.tracks, index);
  }
</script>

<section class="favorites-page">
  {#if favorites.error}
    <p class="error" role="alert">
      {favorites.error.message}
      <button type="button" class="link" onclick={() => void refreshFavorites()}>Retry</button>
    </p>
  {/if}

  {#if favorites.loading && favorites.tracks.length === 0}
    <p class="status" role="status">Loading Liked Songs…</p>
  {:else if favorites.tracks.length === 0}
    <header class="hero-header">
      <span class="glyph" aria-hidden="true"><Icon name="heart-filled" size={38} /></span>
      <div class="hero-meta">
        <h1>Liked Songs</h1>
        <p class="sub">0 tracks</p>
      </div>
    </header>
    <EmptyState icon="heart" title="No liked songs yet" body="Tap the heart on any track to add it here.">
      <a class="button" href="/library">Browse library</a>
    </EmptyState>
  {:else}
    <header class="hero-header">
      <span class="glyph" aria-hidden="true"><Icon name="heart-filled" size={40} /></span>
      <div class="hero-meta">
        <h1>Liked Songs</h1>
        <p class="sub">
          {favorites.tracks.length}
          {favorites.tracks.length === 1 ? "track" : "tracks"}
        </p>
      </div>
      <button
        type="button"
        class="play-all"
        aria-label="Play Liked Songs"
        title="Play Liked Songs"
        onclick={() => onplay(0)}
      >
        <Icon name="play" size={18} />
      </button>
    </header>
    <TrackList tracks={favorites.tracks} currentTrackId={playback.state.trackId} {onplay} />
  {/if}
</section>

<style>
  .favorites-page {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
  }

  .hero-header {
    display: flex;
    align-items: center;
    gap: var(--space-5);
    padding: var(--space-4);
    border-radius: var(--radius-md);
    background: linear-gradient(135deg, rgba(56, 189, 248, 0.16), rgba(190, 222, 255, 0.07));
    border: 1px solid rgba(220, 240, 255, 0.2);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.16);
  }

  .glyph {
    display: grid;
    place-items: center;
    width: 88px;
    height: 88px;
    flex-shrink: 0;
    border-radius: var(--radius-md);
    background: linear-gradient(135deg, #38bdf8, #3b5bb5);
    color: #f2f8ff;
    box-shadow: 0 16px 36px rgba(0, 8, 20, 0.42);
  }

  .hero-meta {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    flex: 1;
  }

  .hero-meta h1 {
    font-size: clamp(24px, 3vw, 32px);
    font-weight: 700;
    letter-spacing: -0.03em;
    line-height: 1.1;
  }

  .sub {
    font-size: 13px;
    color: var(--color-text-secondary);
  }

  .play-all {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    flex-shrink: 0;
    border: none;
    border-radius: 50%;
    background: var(--color-accent);
    color: var(--color-accent-ink);
    box-shadow: 0 10px 24px rgba(0, 8, 20, 0.42), 0 0 16px rgba(142, 208, 255, 0.22);
    transition: transform var(--duration-fast) var(--ease-liquid);
  }

  .play-all:hover {
    transform: scale(1.06);
  }

  .play-all:active {
    transform: scale(0.95);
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
    border: none;
    background: transparent;
    color: var(--color-sky);
    font-size: 13px;
    font-weight: 600;
    text-decoration: underline;
  }

  .link:hover {
    color: var(--color-text-primary);
  }

  .button {
    display: inline-flex;
    align-items: center;
    height: 36px;
    padding: 0 var(--space-5);
    border-radius: 999px;
    background: var(--color-accent);
    color: var(--color-accent-ink);
    font-size: 13px;
    font-weight: 600;
    box-shadow: 0 8px 20px rgba(0, 8, 20, 0.32);
    transition: filter var(--duration-fast) ease;
  }

  .button:hover {
    filter: brightness(1.06);
  }
</style>
