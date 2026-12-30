<script lang="ts">
  import { goto } from "$app/navigation";
  import { page } from "$app/state";

  import EmptyState from "$lib/components/library/EmptyState.svelte";
  import PageHeader from "$lib/components/library/PageHeader.svelte";
  import { createPlaylistStore, playlists, refreshPlaylists } from "$lib/stores/playlists.svelte";

  let name = $state("");
  let creating = $state(false);
  let createInput = $state<HTMLInputElement>();

  const focusNew = $derived(page.url.searchParams.has("new"));

  $effect(() => {
    void refreshPlaylists();
  });

  $effect(() => {
    if (focusNew) createInput?.focus();
  });

  async function submit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const trimmed = name.trim();
    if (!trimmed || creating) return;
    creating = true;
    try {
      const playlist = await createPlaylistStore(trimmed);
      if (playlist) {
        name = "";
        void goto(`/playlists/${playlist.id}`);
      }
    } finally {
      creating = false;
    }
  }
</script>

<section class="playlists-page">
  <PageHeader
    title="Playlists"
    subtitle={`${playlists.items.length} ${playlists.items.length === 1 ? "playlist" : "playlists"}`}
  />

  {#if playlists.error}
    <p class="error" role="alert">{playlists.error.message}</p>
  {/if}

  <form class="create" onsubmit={submit}>
    <input
      type="text"
      placeholder="New playlist name"
      aria-label="New playlist name"
      maxlength="120"
      bind:value={name}
      bind:this={createInput}
    />
    <button type="submit" disabled={creating || name.trim().length === 0}>
      {creating ? "Creating…" : "Create playlist"}
    </button>
  </form>

  {#if playlists.loading && playlists.items.length === 0}
    <p class="status" role="status">Loading playlists…</p>
  {:else if playlists.items.length === 0}
    <EmptyState icon="library" title="No playlists yet" body="Create one above, then add tracks from your library." />
  {:else}
    <ul class="playlist-list">
      {#each playlists.items as playlist (playlist.id)}
        <li>
          <a href={`/playlists/${playlist.id}`}>
            <span class="cover" aria-hidden="true">♪</span>
            <span class="text">
              <span class="name">{playlist.name}</span>
              <span class="meta">{playlist.trackCount} {playlist.trackCount === 1 ? "track" : "tracks"}</span>
            </span>
          </a>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .playlists-page {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
  }

  .create {
    display: flex;
    gap: var(--space-2);
    flex-wrap: wrap;
  }

  .create input {
    flex: 1;
    min-width: 200px;
    height: 38px;
    padding: 0 var(--space-4);
    border-radius: 999px;
    border: 1px solid rgba(220, 240, 255, 0.22);
    background: rgba(190, 222, 255, 0.09);
    color: var(--color-text-primary);
    font-size: 13.5px;
    outline: none;
    transition:
      border-color var(--duration-fast) ease,
      background-color var(--duration-fast) ease;
  }

  .create input::placeholder {
    color: var(--color-text-muted);
  }

  .create input:focus {
    border-color: rgba(142, 208, 255, 0.55);
    background: rgba(190, 222, 255, 0.14);
  }

  button {
    height: 38px;
    padding: 0 var(--space-5);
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

  button:hover:not(:disabled) {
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

  .playlist-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: var(--space-2);
  }

  .playlist-list a {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2);
    border-radius: var(--radius-sm);
    border: 1px solid transparent;
    transition:
      background-color var(--duration-fast) ease,
      border-color var(--duration-fast) ease;
  }

  .playlist-list a:hover {
    background: rgba(190, 222, 255, 0.12);
    border-color: rgba(220, 240, 255, 0.16);
  }

  .cover {
    display: grid;
    place-items: center;
    width: 52px;
    height: 52px;
    flex-shrink: 0;
    border-radius: 14px;
    border: 1px solid rgba(220, 240, 255, 0.18);
    background: linear-gradient(135deg, rgba(31, 111, 174, 0.72), rgba(42, 143, 158, 0.72));
    color: var(--color-text-primary);
    font-size: 20px;
  }

  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .name {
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
</style>
