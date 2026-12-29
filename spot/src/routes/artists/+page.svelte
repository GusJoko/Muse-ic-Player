<script lang="ts">
  import { page } from "$app/state";

  import AlbumCard from "$lib/components/library/AlbumCard.svelte";
  import EmptyState from "$lib/components/library/EmptyState.svelte";
  import PageHeader from "$lib/components/library/PageHeader.svelte";
  import { library, refreshLibrary } from "$lib/stores/library.svelte";

  $effect(() => {
    void refreshLibrary();
  });
</script>

<section class="artists-page">
  <PageHeader
    title="Artists"
    subtitle={`${library.artists.length} ${library.artists.length === 1 ? "artist" : "artists"}`}
  />

  {#if library.error}
    <p class="error" role="alert">
      {library.error.message}
      <button type="button" class="link" onclick={() => void refreshLibrary()}>Retry</button>
    </p>
  {/if}

  {#if library.artists.length === 0}
    <EmptyState
      icon="user"
      title={library.loading ? "Loading artists…" : "No artists yet"}
      body="Artists come from track and album tags. Scan tagged music to see them here."
    />
  {:else}
    <div class="artist-grid">
      {#each library.artists as artist (artist.id)}
        <a class="artist-card" href={`/artists/${artist.id}`}>
          <span class="avatar" aria-hidden="true">{artist.name.slice(0, 1).toUpperCase()}</span>
          <span class="name" title={artist.name}>{artist.name}</span>
          <span class="meta">
            {artist.trackCount}
            {artist.trackCount === 1 ? "track" : "tracks"} · {artist.albumCount}
            {artist.albumCount === 1 ? "album" : "albums"}
          </span>
        </a>
      {/each}
    </div>
  {/if}
</section>

<style>
  .artists-page {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
  }

  .artist-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(170px, 1fr));
    gap: var(--space-3);
  }

  .artist-card {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-1);
    padding: var(--space-4) var(--space-3);
    border-radius: var(--radius-md);
    background: rgba(255, 255, 255, 0.05);
    text-align: center;
    transition: background-color var(--duration-fast) ease;
  }

  .artist-card:hover {
    background: rgba(255, 255, 255, 0.1);
  }

  .avatar {
    display: grid;
    place-items: center;
    width: 72px;
    height: 72px;
    margin-bottom: var(--space-1);
    border-radius: 50%;
    background: linear-gradient(160deg, rgba(255, 255, 255, 0.22), rgba(255, 255, 255, 0.06));
    color: var(--color-text-primary);
    font-size: 26px;
    font-weight: 600;
  }

  .name {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 14px;
    font-weight: 600;
  }

  .meta {
    color: var(--color-text-secondary);
    font-size: 12px;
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
    color: var(--color-accent);
    font-size: 13px;
    font-weight: 600;
    text-decoration: underline;
  }
</style>
