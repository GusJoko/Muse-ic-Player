<script lang="ts">
  import { goto } from "$app/navigation";
  import { page } from "$app/state";

  import EmptyState from "$lib/components/library/EmptyState.svelte";
  import PageHeader from "$lib/components/library/PageHeader.svelte";
  import TrackList from "$lib/components/library/TrackList.svelte";
  import Icon from "$lib/components/ui/Icon.svelte";
  import TrackArtwork from "$lib/components/ui/TrackArtwork.svelte";
  import { formatDuration } from "$lib/format";
  import { searchLibrary } from "$lib/services/tauri/library";
  import { setSmartShuffle } from "$lib/services/tauri/playback";
  import { getProviderConfig, providerSearch } from "$lib/services/tauri/providers";
  import { playList, playback, runPlaybackCommand } from "$lib/stores/playback.svelte";
  import {
    addProviderTrackToPlaylistStore,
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
  import type { ProviderTrack } from "$lib/types/providers";

  const YOUTUBE_PROVIDER = "youtube-music";

  const playlistId = $derived(Number(page.params.id));
  const detail = $derived(playlists.detail);
  const existingTrackIds = $derived(new Set((detail?.tracks ?? []).map((track) => track.id)));

  let renaming = $state(false);
  let nameDraft = $state("");
  let renameInput = $state<HTMLInputElement>();
  let pickerOpen = $state(false);
  let pickerSource = $state<"all" | "local" | "streaming">("all");
  let pickerQuery = $state("");
  let pickerLocal = $state<Track[]>([]);
  let pickerRemote = $state<ProviderTrack[]>([]);
  let pickerLoadingLocal = $state(false);
  let pickerLoadingRemote = $state(false);
  let pickerStreamError = $state<string | null>(null);
  let ytEnabled = $state<boolean | null>(null);
  let addingKeys = $state<Set<string>>(new Set());
  let addedRemoteIds = $state<Set<string>>(new Set());
  let pickerReqId = 0;
  let remoteDebounce: ReturnType<typeof setTimeout> | null = null;

  $effect(() => {
    if (Number.isFinite(playlistId)) {
      addedRemoteIds = new Set();
      void openPlaylist(playlistId);
    }
  });

  $effect(() => {
    if (renaming) renameInput?.focus();
  });

  $effect(() => {
    if (!pickerOpen || ytEnabled !== null) return;
    void getProviderConfig(YOUTUBE_PROVIDER)
      .then((cfg) => {
        ytEnabled = cfg !== null;
      })
      .catch(() => {
        ytEnabled = false;
      });
  });

  $effect(() => {
    return () => {
      if (remoteDebounce !== null) clearTimeout(remoteDebounce);
    };
  });

  function searchPicker(query: string): void {
    const trimmed = query.trim();
    const reqId = ++pickerReqId;
    if (remoteDebounce !== null) {
      clearTimeout(remoteDebounce);
      remoteDebounce = null;
    }
    pickerStreamError = null;
    if (!trimmed) {
      pickerLocal = [];
      pickerRemote = [];
      pickerLoadingLocal = false;
      pickerLoadingRemote = false;
      return;
    }

    pickerLoadingLocal = true;
    void searchLibrary(trimmed)
      .then((results) => {
        if (reqId !== pickerReqId) return;
        pickerLocal = results.tracks;
      })
      .catch((caught) => {
        if (reqId !== pickerReqId) return;
        playlists.error = toAppError(caught);
      })
      .finally(() => {
        if (reqId === pickerReqId) pickerLoadingLocal = false;
      });

    if (ytEnabled === false) {
      pickerRemote = [];
      pickerLoadingRemote = false;
      return;
    }

    pickerLoadingRemote = true;
    remoteDebounce = setTimeout(() => {
      remoteDebounce = null;
      void providerSearch(YOUTUBE_PROVIDER, trimmed, 10)
        .then((tracks) => {
          if (reqId !== pickerReqId) return;
          ytEnabled = true;
          pickerRemote = tracks;
        })
        .catch((caught) => {
          if (reqId !== pickerReqId) return;
          const err = toAppError(caught);
          pickerRemote = [];
          if (err.code === "PROVIDER_NOT_CONFIGURED") {
            ytEnabled = false;
          } else {
            pickerStreamError = err.message;
          }
        })
        .finally(() => {
          if (reqId === pickerReqId) pickerLoadingRemote = false;
        });
    }, 280);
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

  async function addTrack(trackId: number): Promise<void> {
    if (!detail) return;
    const key = `local:${trackId}`;
    if (addingKeys.has(key)) return;
    const next = new Set(addingKeys);
    next.add(key);
    addingKeys = next;
    try {
      await addTrackToPlaylistStore(detail.playlist.id, trackId);
    } finally {
      const done = new Set(addingKeys);
      done.delete(key);
      addingKeys = done;
    }
  }

  async function addRemoteTrack(track: ProviderTrack): Promise<void> {
    if (!detail) return;
    const key = `remote:${track.id}`;
    if (addingKeys.has(key)) return;
    const next = new Set(addingKeys);
    next.add(key);
    addingKeys = next;
    try {
      const ok = await addProviderTrackToPlaylistStore(detail.playlist.id, YOUTUBE_PROVIDER, track);
      if (ok) {
        const added = new Set(addedRemoteIds);
        added.add(track.id);
        addedRemoteIds = added;
      }
    } finally {
      const done = new Set(addingKeys);
      done.delete(key);
      addingKeys = done;
    }
  }

  const showLocalSection = $derived(pickerSource === "all" || pickerSource === "local");
  const showRemoteSection = $derived(pickerSource === "all" || pickerSource === "streaming");
  const visibleLocal = $derived(showLocalSection ? pickerLocal : []);
  const visibleRemote = $derived(showRemoteSection ? pickerRemote : []);
  const pickerSearching = $derived(
    (showLocalSection && pickerLoadingLocal) || (showRemoteSection && pickerLoadingRemote),
  );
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
          <button
            type="button"
            class="ghost smart-btn"
            title="Play this playlist with Spotify-style Smart Shuffle recommendations"
            onclick={() => {
              void playPlaylistStore(detail.playlist.id).then(() =>
                runPlaybackCommand(() => setSmartShuffle(true)),
              );
            }}
            disabled={detail.tracks.every((track) => !track.available)}
          >
            <Icon name="shuffle-smart" size={14} /> Smart Shuffle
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
        <div class="picker-top">
          <div class="picker-search">
            <Icon name="search" size={14} />
            <input
              type="search"
              placeholder="Search your library or YouTube Music to add tracks"
              aria-label="Search your library or YouTube Music to add tracks"
              bind:value={pickerQuery}
              oninput={() => searchPicker(pickerQuery)}
            />
          </div>
          <div class="picker-tabs" role="tablist" aria-label="Track source">
            <button
              type="button"
              role="tab"
              aria-selected={pickerSource === "all"}
              class={{ "picker-tab": true, active: pickerSource === "all" }}
              onclick={() => (pickerSource = "all")}
            >
              All
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={pickerSource === "local"}
              class={{ "picker-tab": true, active: pickerSource === "local" }}
              onclick={() => (pickerSource = "local")}
            >
              Library
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={pickerSource === "streaming"}
              class={{ "picker-tab": true, active: pickerSource === "streaming" }}
              onclick={() => (pickerSource = "streaming")}
            >
              YouTube Music
            </button>
          </div>
        </div>

        {#if pickerSearching && visibleLocal.length === 0 && visibleRemote.length === 0}
          <p class="status" role="status">Searching…</p>
        {:else if pickerQuery.trim() && !pickerSearching && visibleLocal.length === 0 && visibleRemote.length === 0}
          {#if pickerSource === "streaming" && ytEnabled === false}
            <p class="status">
              YouTube Music is turned off. <a class="picker-link" href="/settings">Enable it in Settings</a> to search online tracks.
            </p>
          {:else if pickerStreamError && pickerSource === "streaming"}
            <p class="status">{pickerStreamError}</p>
          {:else}
            <p class="status">No tracks match “{pickerQuery.trim()}”.</p>
          {/if}
        {:else if visibleLocal.length > 0 || visibleRemote.length > 0}
          <div class="picker-scroll">
            {#if visibleLocal.length > 0}
              <p class="picker-group-label">From your library</p>
              <ul class="picker-results">
                {#each visibleLocal as track (track.id)}
                  <li>
                    <span class="picker-art" aria-hidden="true">
                      <TrackArtwork {track} />
                    </span>
                    <span class="text">
                      <span class="name">{track.title}</span>
                      <span class="meta">
                        {[track.artist, track.album, track.durationMs ? formatDuration(track.durationMs) : null]
                          .filter(Boolean)
                          .join(" · ") || track.extension.toUpperCase()}
                      </span>
                    </span>
                    <button
                      type="button"
                      class={{ ghost: true, added: existingTrackIds.has(track.id) }}
                      onclick={() => void addTrack(track.id)}
                      disabled={!track.available || existingTrackIds.has(track.id) || addingKeys.has(`local:${track.id}`)}
                    >
                      {#if existingTrackIds.has(track.id)}
                        <Icon name="check" size={13} /> Added
                      {:else if addingKeys.has(`local:${track.id}`)}
                        Adding…
                      {:else}
                        Add
                      {/if}
                    </button>
                  </li>
                {/each}
              </ul>
            {/if}

            {#if visibleRemote.length > 0}
              <p class="picker-group-label">YouTube Music</p>
              <ul class="picker-results">
                {#each visibleRemote as track (track.id)}
                  <li>
                    <span class="picker-art" aria-hidden="true">
                      <TrackArtwork thumbnailUrl={track.thumbnailUrl} />
                    </span>
                    <span class="text">
                      <span class="name">{track.title}</span>
                      <span class="meta">
                        {[track.artist, track.album, track.durationMs ? formatDuration(track.durationMs) : null]
                          .filter(Boolean)
                          .join(" · ") || "YouTube Music"}
                      </span>
                    </span>
                    <button
                      type="button"
                      class={{ ghost: true, added: addedRemoteIds.has(track.id) }}
                      onclick={() => void addRemoteTrack(track)}
                      disabled={addedRemoteIds.has(track.id) || addingKeys.has(`remote:${track.id}`)}
                    >
                      {#if addedRemoteIds.has(track.id)}
                        <Icon name="check" size={13} /> Added
                      {:else if addingKeys.has(`remote:${track.id}`)}
                        Adding…
                      {:else}
                        Add
                      {/if}
                    </button>
                  </li>
                {/each}
              </ul>
            {/if}
          </div>
        {/if}

        {#if pickerQuery.trim() && showRemoteSection && ytEnabled === false && visibleLocal.length > 0}
          <p class="picker-hint">
            Want online songs too? <a class="picker-link" href="/settings">Enable YouTube Music in Settings</a>.
          </p>
        {:else if pickerQuery.trim() && showRemoteSection && pickerLoadingRemote && visibleLocal.length > 0}
          <p class="picker-hint">Searching YouTube Music…</p>
        {/if}
      </section>
    {/if}

    {#if detail.tracks.length === 0}
      <EmptyState
        icon="music"
        title="This playlist is empty"
        body="Use Add tracks to add songs from your library or YouTube Music."
      >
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

  button.smart-btn {
    border-color: rgba(56, 189, 248, 0.34);
    background: rgba(56, 189, 248, 0.14);
    color: var(--color-sky);
  }

  button.smart-btn:hover:not(:disabled) {
    background: rgba(56, 189, 248, 0.24);
    border-color: rgba(125, 211, 252, 0.5);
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

  .picker-top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  .picker-search {
    flex: 1 1 240px;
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

  .picker-tabs {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 3px;
    border-radius: 999px;
    border: 1px solid rgba(220, 240, 255, 0.18);
    background: rgba(8, 21, 34, 0.4);
  }

  .picker-tab {
    height: 30px;
    padding: 0 12px;
    border-radius: 999px;
    border: none;
    background: transparent;
    color: var(--color-text-secondary);
    font-size: 12px;
    font-weight: 600;
    box-shadow: none;
  }

  .picker-tab:hover:not(.active) {
    background: rgba(210, 235, 255, 0.12);
    color: var(--color-text-primary);
    filter: none;
  }

  .picker-tab.active {
    background: #f2f8ff;
    color: #081522;
    box-shadow: 0 2px 8px rgba(0, 8, 20, 0.28);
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

  .picker-scroll {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    max-height: 320px;
    overflow-y: auto;
    scrollbar-width: none;
  }

  .picker-scroll::-webkit-scrollbar {
    display: none;
  }

  .picker-group-label {
    margin: var(--space-1) 0 0;
    padding: 0 var(--space-2);
    color: var(--color-text-muted);
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }

  .picker-results {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .picker-results li {
    display: grid;
    grid-template-columns: 36px minmax(0, 1fr) auto;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-1) var(--space-2);
    border-radius: var(--radius-sm);
    content-visibility: auto;
    contain-intrinsic-size: auto 48px;
    transition: background-color var(--duration-fast) ease;
  }

  .picker-results li:hover {
    background: rgba(190, 222, 255, 0.1);
  }

  .picker-art {
    position: relative;
    width: 36px;
    height: 36px;
    border-radius: 7px;
    overflow: hidden;
    background: rgba(190, 222, 255, 0.12);
    border: 1px solid rgba(220, 240, 255, 0.16);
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

  .picker-results button.added {
    border-color: rgba(125, 211, 252, 0.35);
    background: rgba(56, 189, 248, 0.16);
    color: var(--color-sky);
    opacity: 1;
  }

  .picker-hint {
    margin: 0;
    padding: 0 var(--space-2);
    color: var(--color-text-muted);
    font-size: 12px;
  }

  .picker-link {
    color: var(--color-sky);
    text-decoration: underline;
    text-underline-offset: 2px;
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
