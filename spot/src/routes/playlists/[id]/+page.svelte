<script lang="ts">
  import { goto } from "$app/navigation";
  import { page } from "$app/state";

  import EmptyState from "$lib/components/library/EmptyState.svelte";
  import PageHeader from "$lib/components/library/PageHeader.svelte";
  import TrackList from "$lib/components/library/TrackList.svelte";
  import Icon from "$lib/components/ui/Icon.svelte";
  import { searchLibrary } from "$lib/services/tauri/library";
  import { playList, playback } from "$lib/stores/playback.svelte";
  import {
    addTrackToPlaylistStore,
    deletePlaylistStore,
    openPlaylist,
    playPlaylistStore,
    playlists,
    removeTrackFromPlaylistStore,
    renamePlaylistStore,
    reorderTracks,
  } from "$lib/stores/playlists.svelte";
  import { toAppError } from "$lib/types/errors";
  import type { Track } from "$lib/types/library";

  const playlistId = $derived(Number(page.params.id));
  const detail = $derived(playlists.detail);

  let renaming = $state(false);
  let nameDraft = $state("");
  let renameInput = $state<HTMLInputElement>();
  let pickerOpen = $state(false);
  let pickerQuery = $state("");
  let pickerResults = $state<Track[]>([]);
  let pickerLoading = $state(false);

  $effect(() => {
    if (Number.isFinite(playlistId)) void openPlaylist(playlistId);
  });

  $effect(() => {
    if (renaming) renameInput?.focus();
  });

  async function searchPicker(query: string): Promise<void> {
    const trimmed = query.trim();
    if (!trimmed) {
      pickerResults = [];
      return;
    }
    pickerLoading = true;
    try {
      const results = await searchLibrary(trimmed);
      pickerResults = results.tracks;
    } catch (caught) {
      playlists.error = toAppError(caught);
    } finally {
      pickerLoading = false;
    }
  }

  function startRename(): void {
    if (!detail) return;
    nameDraft = detail.playlist.name;
    renaming = true;
  }

  async function commitRename(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const trimmed = nameDraft.trim();
    if (!detail || !trimmed) return;
    await renamePlaylistStore(detail.playlist.id, trimmed);
    renaming = false;
  }

  function remove(): void {
    if (!detail) return;
    if (window.confirm(`Delete the playlist “${detail.playlist.name}”? Tracks stay in your library.`)) {
      void deletePlaylistStore(detail.playlist.id).then((deleted) => {
        if (deleted) void goto("/playlists");
      });
    }
  }

  function onplay(index: number): void {
    if (detail) void playList(detail.tracks, index);
  }

  function move(index: number, delta: -1 | 1): void {
    if (!detail) return;
    const target = index + delta;
    if (target < 0 || target >= detail.tracks.length) return;
    reorder(index, target);
  }

  function reorder(from: number, to: number): void {
    if (!detail || from === to || to < 0 || to >= detail.tracks.length) return;
    const ids = detail.tracks.map((track) => track.id);
    const [moved] = ids.splice(from, 1);
    ids.splice(to, 0, moved);
    void reorderTracks(detail.playlist.id, ids);
  }

  function removeTrack(track: Track): void {
    if (!detail) return;
    void removeTrackFromPlaylistStore(detail.playlist.id, track.id);
  }

  function addTrack(trackId: number): void {
    if (!detail) return;
    void addTrackToPlaylistStore(detail.playlist.id, trackId);
  }
</script>

<section class="playlist-page">
  <PageHeader
    title={detail?.playlist.name ?? ""}
    subtitle={detail ? `${detail.tracks.length} ${detail.tracks.length === 1 ? "track" : "tracks"}` : undefined}
    back={{ href: "/playlists", label: "Playlists" }}
  >
    {#snippet cover()}
      <span class="cover" aria-hidden="true">♪</span>
    {/snippet}
    {#snippet actions()}
      {#if detail}
        {#if renaming}
          <form class="rename" onsubmit={commitRename}>
            <input
              type="text"
              aria-label="Playlist name"
              maxlength="120"
              bind:value={nameDraft}
              bind:this={renameInput}
            />
            <button type="submit" class="icon" aria-label="Save name" title="Save">
              <Icon name="check" size={16} />
            </button>
            <button
              type="button"
              class="icon"
              aria-label="Cancel rename"
              title="Cancel"
              onclick={() => (renaming = false)}
            >
              <Icon name="x" size={16} />
            </button>
          </form>
        {:else}
          <button
            type="button"
            onclick={() => void playPlaylistStore(detail.playlist.id)}
            disabled={detail.tracks.every((track) => !track.available)}
          >
            Play
          </button>
          <button type="button" class="ghost" onclick={startRename} disabled={renaming}>
            <Icon name="edit" size={14} /> Rename
          </button>
          <button type="button" class="ghost" onclick={remove}>
            <Icon name="trash" size={14} /> Delete
          </button>
          <button type="button" class="ghost" onclick={() => (pickerOpen = !pickerOpen)}>
            <Icon name="plus" size={14} /> Add tracks
          </button>
        {/if}
      {/if}
    {/snippet}
  </PageHeader>

  {#if playlists.error}
    <p class="error" role="alert">{playlists.error.message}</p>
  {/if}

  {#if playlists.loading && !detail}
    <p class="status" role="status">Loading playlist…</p>
  {:else if !detail}
    <EmptyState icon="library" title="Playlist not found" body="It may have been deleted.">
      <a class="button" href="/playlists">Back to Playlists</a>
    </EmptyState>
  {:else}
    {#if pickerOpen}
      <section class="picker" aria-label="Add tracks">
        <div class="picker-search">
          <Icon name="search" size={14} />
          <input
            type="search"
            placeholder="Search your library to add tracks"
            aria-label="Search your library to add tracks"
            bind:value={pickerQuery}
            oninput={() => void searchPicker(pickerQuery)}
          />
        </div>
        {#if pickerLoading}
          <p class="status" role="status">Searching…</p>
        {:else if pickerQuery.trim() && pickerResults.length === 0}
          <p class="status">No tracks match “{pickerQuery.trim()}”.</p>
        {:else if pickerResults.length > 0}
          <ul class="picker-results">
            {#each pickerResults as track (track.id)}
              <li>
                <span class="text">
                  <span class="name">{track.title}</span>
                  <span class="meta">
                    {[track.artist, track.album].filter(Boolean).join(" · ") || track.extension.toUpperCase()}
                  </span>
                </span>
                <button type="button" class="ghost" onclick={() => addTrack(track.id)} disabled={!track.available}>
                  Add
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {/if}

    {#if detail.tracks.length === 0}
      <EmptyState icon="music" title="This playlist is empty" body="Use Add tracks to pick songs from your library.">
        <button type="button" onclick={() => (pickerOpen = true)}>Add tracks</button>
      </EmptyState>
    {:else}
      <TrackList
        tracks={detail.tracks}
        currentTrackId={playback.state.trackId}
        {onplay}
        onremove={removeTrack}
        onmove={move}
        onreorder={reorder}
      />
    {/if}
  {/if}
</section>

<style>
  .playlist-page {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
  }

  .cover {
    display: grid;
    place-items: center;
    width: 100%;
    height: 100%;
    border-radius: inherit;
    background: linear-gradient(135deg, rgba(31, 111, 174, 0.72), rgba(42, 143, 158, 0.72));
    color: var(--color-text-primary);
    font-size: 28px;
  }

  .meta {
    color: var(--color-text-secondary);
    font-size: 13.5px;
    font-weight: 500;
  }

  button,
  .button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 36px;
    padding: 0 var(--space-4);
    border-radius: 999px;
    border: none;
    background: var(--color-accent);
    color: var(--color-accent-ink);
    font-size: 13px;
    font-weight: 600;
    box-shadow: 0 8px 20px rgba(0, 8, 20, 0.32);
    transition:
      background-color var(--duration-fast) ease,
      border-color var(--duration-fast) ease,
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

  button.ghost {
    border: 1px solid rgba(220, 240, 255, 0.24);
    background: rgba(190, 222, 255, 0.1);
    color: var(--color-text-primary);
    box-shadow: none;
  }

  button.ghost:hover:not(:disabled) {
    background: rgba(210, 235, 255, 0.18);
    border-color: rgba(220, 240, 255, 0.34);
    filter: none;
  }

  .rename {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .rename input {
    height: 40px;
    padding: 0 var(--space-3);
    border-radius: 12px;
    border: 1px solid rgba(220, 240, 255, 0.26);
    background: rgba(190, 222, 255, 0.1);
    color: var(--color-text-primary);
    font-size: 20px;
    font-weight: 600;
    outline: none;
    transition: border-color var(--duration-fast) ease;
  }

  .rename input:focus {
    border-color: var(--color-sky);
  }

  button.icon {
    width: 32px;
    height: 32px;
    padding: 0;
    border-radius: 50%;
    border: 1px solid rgba(220, 240, 255, 0.22);
    background: rgba(190, 222, 255, 0.12);
    color: var(--color-text-primary);
    box-shadow: none;
  }

  button.icon:hover:not(:disabled) {
    background: rgba(210, 235, 255, 0.22);
    filter: none;
  }

  .picker {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-3);
    border-radius: var(--radius-md);
    border: 1px solid rgba(220, 240, 255, 0.18);
    background: rgba(190, 222, 255, 0.08);
  }

  .picker-search {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    height: 38px;
    padding: 0 var(--space-3);
    border-radius: 999px;
    border: 1px solid rgba(220, 240, 255, 0.22);
    background: rgba(8, 21, 34, 0.45);
    color: var(--color-text-secondary);
    transition: border-color var(--duration-fast) ease;
  }

  .picker-search:focus-within {
    border-color: rgba(142, 208, 255, 0.55);
  }

  .picker-search input {
    flex: 1;
    min-width: 0;
    border: none;
    background: transparent;
    color: var(--color-text-primary);
    font-size: 13.5px;
    outline: none;
  }

  .picker-search input::placeholder {
    color: var(--color-text-muted);
  }

  .picker-results {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 260px;
    overflow-y: auto;
  }

  .picker-results li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: var(--space-1) var(--space-2);
    border-radius: var(--radius-sm);
    transition: background-color var(--duration-fast) ease;
  }

  .picker-results li {
    content-visibility: auto;
    contain-intrinsic-size: auto 44px;
  }

  .picker-results li:hover {
    background: rgba(190, 222, 255, 0.1);
  }

  .picker-results .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 13.5px;
    font-weight: 500;
  }

  .picker-results .meta {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12px;
  }

  .picker-results button {
    height: 28px;
    padding: 0 var(--space-3);
    flex-shrink: 0;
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
</style>
