<script lang="ts">
  import { page } from "$app/state";

  import AlbumCard from "$lib/components/library/AlbumCard.svelte";
  import EmptyState from "$lib/components/library/EmptyState.svelte";
  import PageHeader from "$lib/components/library/PageHeader.svelte";
  import TrackList from "$lib/components/library/TrackList.svelte";
  import Icon from "$lib/components/ui/Icon.svelte";
  import {
    addFolderFromDialog,
    cancelScan,
    library,
    removeFolder,
    setTrackSort,
    startScan,
  } from "$lib/stores/library.svelte";
  import { playList, playback } from "$lib/stores/playback.svelte";
  import { playlists } from "$lib/stores/playlists.svelte";
  import type { TrackSort } from "$lib/types/library";

  type LibraryTab = "songs" | "albums" | "artists" | "folders";
  const tabs: { id: LibraryTab; label: string }[] = [
    { id: "songs", label: "Songs" },
    { id: "albums", label: "Albums" },
    { id: "artists", label: "Artists" },
    { id: "folders", label: "Folders" },
  ];

  const initialTab = (): LibraryTab => {
    const q = page.url.searchParams.get("tab");
    if (q === "albums" || q === "artists" || q === "folders") return q;
    return "songs";
  };

  let activeTab = $state<LibraryTab>(initialTab());
  let addingFolder = $state(false);

  $effect(() => {
    const q = page.url.searchParams.get("tab");
    if (q === "songs" || q === "albums" || q === "artists" || q === "folders") {
      activeTab = q;
    }
  });

  const scanning = $derived(library.scanJobId !== null || library.progress !== null);

  const scanLine = $derived.by(() => {
    const progress = library.progress;
    if (progress) {
      return progress.phase === "discovering"
        ? `Discovering files… ${progress.processed} found`
        : `Indexing ${progress.processed} of ${progress.total}`;
    }
    const last = library.lastScan;
    if (!last) return null;
    const label =
      last.status === "completed" ? "Last scan" : last.status === "cancelled" ? "Scan cancelled" : "Scan failed";
    return `${label}: ${last.added} added, ${last.updated} updated, ${last.failed} failed.`;
  });

  const visibleErrors = $derived(library.lastScan?.errors.slice(0, 8) ?? []);
  const hiddenErrors = $derived(Math.max(0, (library.lastScan?.errors.length ?? 0) - visibleErrors.length));

  function formatDate(ms: number): string {
    return new Date(ms).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
  }

  async function addFolder(): Promise<void> {
    addingFolder = true;
    try {
      await addFolderFromDialog();
    } finally {
      addingFolder = false;
    }
  }

  function remove(folderId: number, path: string): void {
    if (window.confirm(`Remove this folder and its tracks from Muse?\n\n${path}`)) {
      void removeFolder(folderId);
    }
  }

  function onplay(index: number): void {
    void playList(library.tracks, index);
  }
</script>

<section class="library-page">
  <PageHeader
    title="Library"
    subtitle={`${library.total} local ${library.total === 1 ? "song" : "songs"} · ${library.albums.length} ${library.albums.length === 1 ? "album" : "albums"} · ${library.folders.length} ${library.folders.length === 1 ? "folder" : "folders"}`}
  >
    <button type="button" class="ghost-btn" onclick={() => void addFolder()} disabled={addingFolder || scanning}>
      {addingFolder ? "Adding…" : "+ Folder"}
    </button>
    {#if scanning}
      <button type="button" class="ghost-btn" onclick={() => void cancelScan()}>Cancel scan</button>
    {:else}
      <button type="button" class="primary-btn" onclick={() => void startScan()} disabled={library.folders.length === 0 || addingFolder}>
        Scan
      </button>
    {/if}
  </PageHeader>

  <div class="toolbar">
    <div class="tabs" role="tablist" aria-label="Library sections">
      {#each tabs as tab (tab.id)}
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === tab.id}
          class={{ tab: true, active: activeTab === tab.id }}
          onclick={() => (activeTab = tab.id)}
        >
          {tab.label}
        </button>
      {/each}
    </div>

    {#if activeTab === "songs"}
      <div class="sort" role="group" aria-label="Sort songs">
        {#each [["title", "Title"], ["recent", "Recent"]] as const as [value, label] (value)}
          <button
            type="button"
            class={{ "sort-button": true, on: library.sort === value }}
            aria-pressed={library.sort === value}
            onclick={() => void setTrackSort(value as TrackSort)}
          >
            {label}
          </button>
        {/each}
      </div>
    {/if}
  </div>

  {#if scanLine}
    <p class="status" role={scanning ? "status" : undefined} aria-live={scanning ? "polite" : undefined}>{scanLine}</p>
  {/if}

  {#if library.error}
    <p class="error" role="alert">{library.error.message}</p>
  {/if}
  {#if playlists.error}
    <p class="error" role="alert">{playlists.error.message}</p>
  {/if}

  {#if activeTab === "songs"}
    {#if library.tracks.length === 0}
      {#if library.folders.length === 0}
        <EmptyState
          icon="folder"
          title="Your library is empty"
          body="Add a music folder and Muse will index the audio files inside it."
        >
          <button type="button" class="primary-btn" onclick={() => void addFolder()} disabled={addingFolder}>+ Folder</button>
        </EmptyState>
      {:else}
        <EmptyState
          icon="music"
          title={scanning ? "Scanning…" : "No songs indexed yet"}
          body={scanning
            ? "Files will appear as the scan finishes."
            : "Run Scan to index the audio files in your folders."}
        >
          {#if !scanning}
            <button type="button" class="primary-btn" onclick={() => void startScan()}>Scan</button>
          {/if}
        </EmptyState>
      {/if}
    {:else}
      <TrackList tracks={library.tracks} currentTrackId={playback.state.trackId} {onplay} />
      {#if library.total > library.tracks.length}
        <p class="hint">Showing the first {library.tracks.length} of {library.total} songs.</p>
      {/if}
    {/if}
  {:else if activeTab === "albums"}
    {#if library.albums.length === 0}
      <EmptyState
        icon="disc"
        title="No local albums yet"
        body="Albums are built from the tags of scanned audio files."
      />
    {:else}
      <div class="album-grid">
        {#each library.albums as album (album.id)}
          <AlbumCard {album} />
        {/each}
      </div>
    {/if}
  {:else if activeTab === "artists"}
    {#if library.artists.length === 0}
      <EmptyState
        icon="user"
        title="No local artists yet"
        body="Artists appear once your local tracks are scanned."
      />
    {:else}
      <div class="artist-grid">
        {#each library.artists as artist (artist.id)}
          <a class="artist-card" href={`/artists/${artist.id}`}>
            <span class="avatar" aria-hidden="true">{artist.name.slice(0, 1).toUpperCase()}</span>
            <span class="name" title={artist.name}>{artist.name}</span>
            <span class="meta">
              {artist.trackCount} {artist.trackCount === 1 ? "song" : "songs"} · {artist.albumCount}
              {artist.albumCount === 1 ? "album" : "albums"}
            </span>
          </a>
        {/each}
      </div>
    {/if}
  {:else if activeTab === "folders"}
    <section class="folders" aria-label="Music folders">
      {#if library.folders.length === 0}
        <EmptyState
          icon="folder"
          title="No music folders connected"
          body="Add a folder to register it for local scanning."
        >
          <button type="button" class="primary-btn" onclick={() => void addFolder()} disabled={addingFolder}>+ Folder</button>
        </EmptyState>
      {:else}
        <ul class="folder-list">
          {#each library.folders as folder (folder.id)}
            <li>
              <span class="folder-icon" aria-hidden="true"><Icon name="folder" size={18} /></span>
              <span class="folder-path" title={folder.path}>{folder.path}</span>
              <span class="folder-date">Added {formatDate(folder.addedAt)}</span>
              <button
                type="button"
                class="icon-button"
                aria-label={`Remove folder ${folder.path}`}
                title="Remove folder"
                disabled={scanning}
                onclick={() => remove(folder.id, folder.path)}
              >
                <Icon name="trash" size={15} />
              </button>
            </li>
          {/each}
        </ul>
      {/if}

      {#if visibleErrors.length > 0}
        <section class="scan-errors" aria-labelledby="errors-heading">
          <h2 id="errors-heading">Skipped during scan</h2>
          <ul>
            {#each visibleErrors as error, index (index)}
              <li>
                <span class="path" title={error.path}>{error.path || "Scan"}</span>
                <span class="message">{error.message}</span>
              </li>
            {/each}
          </ul>
          {#if hiddenErrors > 0}
            <p class="hint">…and {hiddenErrors} more.</p>
          {/if}
        </section>
      {/if}
    </section>
  {/if}
</section>

<style>
  .library-page {
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .tabs {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }

  .tab {
    padding: 6px 16px;
    border-radius: 999px;
    border: 1px solid rgba(220, 240, 255, 0.2);
    background: rgba(190, 222, 255, 0.1);
    color: var(--color-text-secondary);
    font-size: 13px;
    font-weight: 600;
    transition: background-color var(--duration-fast) ease;
  }

  .tab:hover {
    background: rgba(210, 235, 255, 0.18);
    color: var(--color-text-primary);
  }

  .tab.active {
    background: var(--color-accent);
    border-color: transparent;
    color: var(--color-accent-ink);
  }

  .sort {
    display: flex;
    gap: 2px;
    padding: 3px;
    border-radius: 999px;
    border: 1px solid rgba(220, 240, 255, 0.16);
    background: rgba(190, 222, 255, 0.08);
  }

  .sort-button {
    height: 26px;
    padding: 0 12px;
    border: none;
    border-radius: 999px;
    background: transparent;
    color: var(--color-text-muted);
    font-size: 12px;
    font-weight: 600;
    transition:
      background-color var(--duration-fast) ease,
      color var(--duration-fast) ease;
  }

  .sort-button:hover:not(.on) {
    color: var(--color-text-primary);
  }

  .sort-button.on {
    background: var(--color-accent);
    color: var(--color-accent-ink);
  }

  .status,
  .hint {
    color: var(--color-text-secondary);
    font-size: 12.5px;
  }

  .error {
    padding: 12px 16px;
    border-radius: 12px;
    border: 1px solid rgba(255, 140, 140, 0.35);
    background: rgba(255, 100, 100, 0.14);
    color: #ffd9d9;
    font-size: 13px;
  }

  .album-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(156px, 1fr));
    gap: 16px;
  }

  .artist-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(168px, 1fr));
    gap: 14px;
  }

  .artist-card {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 16px 12px;
    border-radius: 16px;
    border: 1px solid rgba(220, 240, 255, 0.14);
    background: rgba(190, 222, 255, 0.08);
    text-align: center;
    transition: background-color var(--duration-fast) ease;
  }

  .artist-card:hover {
    background: rgba(210, 235, 255, 0.16);
  }

  .avatar {
    display: grid;
    place-items: center;
    width: 72px;
    height: 72px;
    margin-bottom: 4px;
    border-radius: 50%;
    background: linear-gradient(135deg, rgba(56, 189, 248, 0.4), rgba(59, 91, 181, 0.5));
    font-size: 26px;
    font-weight: 700;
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
    font-size: 12px;
    color: var(--color-text-muted);
  }

  .folder-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .folder-list li {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 14px;
    border-radius: 14px;
    border: 1px solid rgba(220, 240, 255, 0.14);
    background: rgba(190, 222, 255, 0.08);
  }

  .folder-icon {
    color: var(--color-sky);
  }

  .folder-path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 13.5px;
    font-weight: 500;
  }

  .folder-date {
    font-size: 12px;
    color: var(--color-text-muted);
  }

  .icon-button {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border: none;
    border-radius: 50%;
    background: transparent;
    color: var(--color-text-secondary);
    transition:
      background-color var(--duration-fast) ease,
      color var(--duration-fast) ease;
  }

  .icon-button:hover:not(:disabled) {
    background: rgba(255, 110, 110, 0.2);
    color: #ffd9d9;
  }

  .icon-button:disabled {
    opacity: 0.35;
  }

  .scan-errors {
    margin-top: 16px;
    padding: 14px 16px;
    border-radius: 14px;
    border: 1px solid rgba(255, 140, 140, 0.28);
    background: rgba(255, 100, 100, 0.08);
  }

  .scan-errors h2 {
    font-size: 14px;
    margin-bottom: 8px;
  }

  .scan-errors ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 12.5px;
  }

  .scan-errors li {
    display: flex;
    justify-content: space-between;
    gap: 12px;
  }

  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--color-text-secondary);
  }

  .message {
    color: #ffd9d9;
    flex-shrink: 0;
  }

  .primary-btn,
  .ghost-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 36px;
    padding: 0 18px;
    border-radius: 999px;
    font-size: 13px;
    font-weight: 600;
    transition:
      background-color var(--duration-fast) ease,
      border-color var(--duration-fast) ease,
      filter var(--duration-fast) ease,
      transform var(--duration-fast) ease;
  }

  .primary-btn {
    border: none;
    background: var(--color-accent);
    color: var(--color-accent-ink);
    box-shadow: 0 8px 20px rgba(0, 8, 20, 0.32);
  }

  .primary-btn:hover:not(:disabled) {
    filter: brightness(1.06);
  }

  .primary-btn:active:not(:disabled),
  .ghost-btn:active:not(:disabled) {
    transform: scale(0.97);
  }

  .ghost-btn {
    border: 1px solid rgba(220, 240, 255, 0.24);
    background: rgba(190, 222, 255, 0.1);
    color: var(--color-text-primary);
  }

  .ghost-btn:hover:not(:disabled) {
    background: rgba(210, 235, 255, 0.18);
    border-color: rgba(220, 240, 255, 0.34);
  }

  .primary-btn:disabled,
  .ghost-btn:disabled {
    opacity: 0.45;
  }
</style>
