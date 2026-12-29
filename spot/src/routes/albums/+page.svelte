<script lang="ts">
  import AlbumCard from "$lib/components/library/AlbumCard.svelte";
  import EmptyState from "$lib/components/library/EmptyState.svelte";
  import PageHeader from "$lib/components/library/PageHeader.svelte";
  import { library, refreshLibrary } from "$lib/stores/library.svelte";
</script>

<section class="albums-page">
  <PageHeader
    title="Albums"
    subtitle={`${library.albums.length} ${library.albums.length === 1 ? "album" : "albums"}`}
  />

  {#if library.error}
    <p class="error" role="alert">
      {library.error.message}
      <button type="button" class="link" onclick={() => void refreshLibrary()}>Retry</button>
    </p>
  {/if}

  {#if library.albums.length === 0}
    <EmptyState
      icon="disc"
      title={library.loading ? "Loading albums…" : "No albums yet"}
      body="Albums come from the tags of indexed tracks. Add a music folder and scan to build them."
    />
  {:else}
    <div class="album-grid">
      {#each library.albums as album (album.id)}
        <AlbumCard {album} />
      {/each}
    </div>
  {/if}
</section>

<style>
  .albums-page {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
  }

  .album-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: var(--space-4);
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
