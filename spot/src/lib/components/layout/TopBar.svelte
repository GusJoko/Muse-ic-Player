<script lang="ts">
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { getCurrentWindow } from "@tauri-apps/api/window";

  import { portal } from "$lib/actions/portal";
  import Icon from "$lib/components/ui/Icon.svelte";
  import { sizedThumbUrl } from "$lib/format";
  import {
    searchSuggestions,
    type SearchSuggestionEntity,
    type SearchSuggestionsResponse,
  } from "$lib/services/tauri/innertube";
  import { providerPlay } from "$lib/services/tauri/providers";
  import { refreshFavorites } from "$lib/stores/favorites.svelte";
  import { refreshLibrary } from "$lib/stores/library.svelte";
  import { refreshPlaylists } from "$lib/stores/playlists.svelte";
  import { loadHomeFeed, loadProviders } from "$lib/stores/providers.svelte";

  let query = $state(page.url.searchParams.get("q") ?? "");
  let lastUrlQuery = page.url.searchParams.get("q") ?? "";
  let focused = $state(false);
  let suggestions = $state<SearchSuggestionsResponse>({ queries: [], items: [] });
  let activeIndex = $state(-1);
  let formEl = $state<HTMLFormElement | null>(null);
  let inputEl = $state<HTMLInputElement | null>(null);
  let dropdownEl = $state<HTMLDivElement | null>(null);
  let dropdownStyle = $state("");
  let requestSeq = 0;

  const hasDropdownContent = $derived(
    suggestions.queries.length > 0 || suggestions.items.length > 0,
  );
  const dropdownOpen = $derived(focused && query.trim().length > 0 && hasDropdownContent);
  const totalOptions = $derived(suggestions.queries.length + suggestions.items.length);
  const highlightedQueries = $derived(
    suggestions.queries.map((text) => ({
      text,
      ...splitHighlight(text, query),
    })),
  );

  $effect(() => {
    const urlQuery = page.url.searchParams.get("q");
    if (page.url.pathname === "/search" && urlQuery !== null && urlQuery !== lastUrlQuery) {
      lastUrlQuery = urlQuery;
      query = urlQuery;
    }
  });

  function updateDropdownPosition(): void {
    if (!formEl) return;
    const rect = formEl.getBoundingClientRect();
    const vw = window.innerWidth;
    const width = Math.min(Math.max(rect.width, 320), Math.max(260, vw - 24));
    const left = Math.max(12, Math.min(rect.left, vw - width - 12));
    const top = Math.round(rect.bottom + 8);
    dropdownStyle = `left: ${Math.round(left)}px; top: ${top}px; width: ${Math.round(width)}px;`;
  }

  $effect(() => {
    const trimmed = query.trim();
    if (!focused || !trimmed) {
      suggestions = { queries: [], items: [] };
      activeIndex = -1;
      return;
    }
    const seq = ++requestSeq;
    const timer = setTimeout(() => {
      void searchSuggestions(trimmed)
        .then((res) => {
          if (seq !== requestSeq) return;
          suggestions = {
            queries: res.queries ?? [],
            items: res.items ?? [],
          };
          activeIndex = -1;
          updateDropdownPosition();
        })
        .catch(() => {
          if (seq !== requestSeq) return;
          suggestions = { queries: [], items: [] };
        });
    }, 180);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    if (!dropdownOpen) return;
    updateDropdownPosition();
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node;
      if (formEl?.contains(target) || dropdownEl?.contains(target)) return;
      focused = false;
    };
    const onViewport = () => updateDropdownPosition();
    window.addEventListener("pointerdown", onPointerDown, true);
    window.addEventListener("resize", onViewport);
    return () => {
      window.removeEventListener("pointerdown", onPointerDown, true);
      window.removeEventListener("resize", onViewport);
    };
  });

  function runSearch(text: string): void {
    const q = text.trim();
    query = q;
    lastUrlQuery = q;
    focused = false;
    activeIndex = -1;
    inputEl?.blur();
    void goto(q ? `/search?q=${encodeURIComponent(q)}` : "/search");
  }

  function submit(event: SubmitEvent): void {
    event.preventDefault();
    runSearch(query);
  }

  function clearSearch(): void {
    requestSeq++;
    query = "";
    lastUrlQuery = "";
    suggestions = { queries: [], items: [] };
    activeIndex = -1;
    inputEl?.focus();
    if (page.url.pathname === "/search") {
      void goto("/search", { replaceState: true });
    }
  }

  function selectEntity(entity: SearchSuggestionEntity): void {
    focused = false;
    activeIndex = -1;
    inputEl?.blur();

    if (entity.itemType === "artist") {
      void goto(`/streaming/artist/${encodeURIComponent(entity.id)}`);
      return;
    }
    if (entity.itemType === "album" || entity.itemType === "playlist") {
      void goto(`/streaming/collection/${encodeURIComponent(entity.id)}`);
      return;
    }
    // Track: play immediately via YouTube Music provider; fallback to search page on error.
    const artist = entity.subtitle?.split(/\s*[•·]\s*/)[0]?.trim() || null;
    void providerPlay("youtube-music", {
      id: entity.id,
      title: entity.title,
      artist,
      album: null,
      durationMs: null,
      thumbnailUrl: entity.artworkUrl ?? null,
    }).catch(() => {
      void goto(`/search?q=${encodeURIComponent(entity.title)}`);
    });
  }

  function handleKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      if (dropdownOpen) {
        event.preventDefault();
        focused = false;
        activeIndex = -1;
      } else if (query) {
        event.preventDefault();
        clearSearch();
      }
      return;
    }
    if (!dropdownOpen || totalOptions === 0) return;

    if (event.key === "ArrowDown") {
      event.preventDefault();
      activeIndex = (activeIndex + 1) % totalOptions;
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      activeIndex = activeIndex <= 0 ? totalOptions - 1 : activeIndex - 1;
    } else if (event.key === "Enter" && activeIndex >= 0) {
      event.preventDefault();
      if (activeIndex < suggestions.queries.length) {
        runSearch(suggestions.queries[activeIndex]);
      } else {
        const entity = suggestions.items[activeIndex - suggestions.queries.length];
        if (entity) selectEntity(entity);
      }
    }
  }

  function splitHighlight(suggestion: string, rawQuery: string): { prefix: string; rest: string } {
    const q = rawQuery.trim();
    if (q && suggestion.toLowerCase().startsWith(q.toLowerCase())) {
      return {
        prefix: suggestion.slice(0, q.length),
        rest: suggestion.slice(q.length),
      };
    }
    return { prefix: "", rest: suggestion };
  }

  function windowAction(action: "minimize" | "toggleMaximize" | "close"): void {
    void getCurrentWindow()
      [action]()
      .catch(() => {
        // Outside the Tauri window (plain browser preview) no-op.
      });
  }

  let isFullscreen = $state(false);
  let refreshing = $state(false);

  async function handleRefresh(): Promise<void> {
    if (refreshing) return;
    refreshing = true;
    try {
      window.dispatchEvent(new CustomEvent("muse:refresh"));
      await Promise.allSettled([
        refreshLibrary(),
        refreshPlaylists(),
        refreshFavorites(),
        loadProviders(true).then(() => loadHomeFeed(true)),
      ]);
    } finally {
      setTimeout(() => {
        refreshing = false;
      }, 360);
    }
  }

  function toggleFullscreen(): void {
    void getCurrentWindow()
      .isFullscreen()
      .then((full) => getCurrentWindow().setFullscreen(!full))
      .then(() => getCurrentWindow().isFullscreen())
      .then((full) => (isFullscreen = full))
      .catch(() => {});
  }
</script>

<header class="topbar" data-tauri-drag-region>
  <div class="nav">
    <button type="button" aria-label="Back" title="Back" onclick={() => history.back()}>
      <Icon name="chevron-left" size={16} />
    </button>
    <button type="button" aria-label="Forward" title="Forward" onclick={() => history.forward()}>
      <Icon name="chevron-right" size={16} />
    </button>
    <button
      type="button"
      class={{ "refresh-btn": true, spinning: refreshing }}
      aria-label="Refresh"
      title="Refresh view"
      onclick={() => void handleRefresh()}
    >
      <Icon name="refresh" size={15} />
    </button>
  </div>

  <form class="search" role="search" bind:this={formEl} onsubmit={submit}>
    <Icon name="search" size={15} />
    <input
      bind:this={inputEl}
      type="search"
      role="combobox"
      placeholder="Search songs, artists, albums, or playlists..."
      aria-label="Search songs, artists, albums, or playlists"
      aria-autocomplete="list"
      aria-controls="topbar-search-suggestions"
      aria-expanded={dropdownOpen}
      autocomplete="off"
      spellcheck="false"
      bind:value={query}
      onfocus={() => {
        focused = true;
        updateDropdownPosition();
      }}
      onkeydown={handleKeydown}
    />
    {#if query.length > 0}
      <button
        type="button"
        class="clear-btn"
        aria-label="Clear search"
        title="Clear search"
        onpointerdown={(e) => e.preventDefault()}
        onclick={clearSearch}
      >
        <Icon name="close" size={13} />
      </button>
    {/if}
  </form>

  {#if dropdownOpen}
    <div
      {@attach portal}
      id="topbar-search-suggestions"
      bind:this={dropdownEl}
      class="suggest-panel"
      style={dropdownStyle}
      role="listbox"
      aria-label="Search suggestions"
    >
      {#if highlightedQueries.length > 0}
        <div class="suggest-queries">
          {#each highlightedQueries as qItem, i (qItem.text)}
            <button
              type="button"
              role="option"
              aria-selected={activeIndex === i}
              class={{ "query-row": true, active: activeIndex === i }}
              onpointerdown={(e) => e.preventDefault()}
              onclick={() => runSearch(qItem.text)}
            >
              <span class="q-icon" aria-hidden="true">
                <Icon name="search" size={14} />
              </span>
              <span class="q-text">
                {#if qItem.prefix}<strong class="q-match">{qItem.prefix}</strong>{/if}<span class="q-rest">{qItem.rest}</span>
              </span>
            </button>
          {/each}
        </div>
      {/if}

      {#if highlightedQueries.length > 0 && suggestions.items.length > 0}
        <div class="suggest-divider" role="separator"></div>
      {/if}

      {#if suggestions.items.length > 0}
        <div class="suggest-entities">
          {#each suggestions.items as item, idx (`${item.itemType}:${item.id}`)}
            <button
              type="button"
              role="option"
              aria-selected={activeIndex === suggestions.queries.length + idx}
              class={{ "entity-row": true, active: activeIndex === suggestions.queries.length + idx }}
              onpointerdown={(e) => e.preventDefault()}
              onclick={() => selectEntity(item)}
            >
              <span class={{ "entity-art": true, round: item.itemType === "artist" }}>
                {#if item.artworkUrl}
                  <img src={sizedThumbUrl(item.artworkUrl, 160)} alt="" loading="lazy" decoding="async" referrerpolicy="no-referrer" />
                {:else if item.itemType === "artist"}
                  <Icon name="user" size={16} />
                {:else if item.itemType === "album"}
                  <Icon name="disc" size={16} />
                {:else}
                  <Icon name="music" size={16} />
                {/if}
              </span>
              <span class="entity-copy">
                <span class="entity-title">{item.title}</span>
                {#if item.subtitle}
                  <span class="entity-sub">{item.subtitle}</span>
                {:else}
                  <span class="entity-sub">{item.itemType === "artist" ? "Artist" : item.itemType === "album" ? "Album" : item.itemType === "playlist" ? "Playlist" : "Song"}</span>
                {/if}
              </span>
            </button>
          {/each}
        </div>
      {/if}
    </div>
  {/if}

  <div class="window-controls">
    <button type="button" aria-label="Minimize window" title="Minimize" onclick={() => windowAction("minimize")}>
      <Icon name="minimize" size={14} />
    </button>
    <button
      type="button"
      aria-label={isFullscreen ? "Exit fullscreen" : "Fullscreen"}
      title={isFullscreen ? "Exit fullscreen" : "Fullscreen"}
      onclick={toggleFullscreen}
    >
      <Icon name="maximize" size={13} />
    </button>
    <button type="button" class="close" aria-label="Close window" title="Close" onclick={() => windowAction("close")}>
      <Icon name="close" size={14} />
    </button>
  </div>
</header>

<style>
  .topbar {
    position: relative;
    z-index: 2;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    min-height: 52px;
    padding: 12px 18px 4px calc(var(--sidebar-width) + 32px);
  }

  .nav {
    display: flex;
    gap: 8px;
    flex-shrink: 0;
  }

  .nav button {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: 50%;
    border: 1px solid rgba(220, 240, 255, 0.2);
    background: rgba(190, 222, 255, 0.1);
    backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    -webkit-backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    color: var(--color-text-primary);
    transition:
      background-color var(--duration-fast) ease,
      transform var(--duration-fast) ease;
  }

  .nav button:hover {
    background: rgba(210, 235, 255, 0.2);
  }

  .nav button:active {
    transform: scale(0.94);
  }

  .nav button.spinning :global(svg) {
    animation: topbar-spin 650ms linear infinite;
  }

  @keyframes topbar-spin {
    to {
      transform: rotate(360deg);
    }
  }

  .search {
    display: flex;
    align-items: center;
    gap: 10px;
    flex: 1 1 240px;
    min-width: 0;
    max-width: 440px;
    padding: 0 12px 0 16px;
    height: 42px;
    border-radius: 21px;
    border: 1px solid rgba(220, 240, 255, 0.22);
    background: rgba(190, 222, 255, 0.12);
    backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    -webkit-backdrop-filter: blur(var(--lg-blur)) saturate(var(--lg-sat));
    color: var(--color-text-muted);
    transition:
      border-color var(--duration-fast) ease,
      background-color var(--duration-fast) ease;
  }

  .search:focus-within {
    border-color: rgba(142, 208, 255, 0.55);
    background: rgba(190, 222, 255, 0.16);
    color: var(--color-text-primary);
  }

  .search input {
    flex: 1;
    min-width: 0;
    border: none;
    background: transparent;
    color: var(--color-text-primary);
    font-size: 14px;
    outline: none;
  }

  .search input::placeholder {
    color: var(--color-text-muted);
  }

  .search input::-webkit-search-cancel-button {
    -webkit-appearance: none;
    appearance: none;
    display: none;
  }

  .clear-btn {
    -webkit-appearance: none;
    appearance: none;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    padding: 0;
    border: none;
    border-radius: 50%;
    background: rgba(210, 235, 255, 0.12);
    color: var(--color-text-secondary);
    cursor: pointer;
    flex-shrink: 0;
    transition:
      background-color var(--duration-fast) ease,
      color var(--duration-fast) ease,
      transform var(--duration-fast) ease;
  }

  .clear-btn:hover {
    background: rgba(210, 235, 255, 0.24);
    color: var(--color-text-primary);
  }

  .clear-btn:active {
    transform: scale(0.9);
  }

  .suggest-panel {
    position: fixed;
    z-index: 260;
    max-height: min(520px, calc(100vh - 96px));
    overflow-y: auto;
    scrollbar-width: thin;
    scrollbar-color: rgba(210, 235, 255, 0.24) transparent;
    padding: 8px;
    border-radius: 20px;
    background: rgba(14, 34, 56, 0.92);
    backdrop-filter: blur(28px) saturate(175%);
    -webkit-backdrop-filter: blur(28px) saturate(175%);
    border: 1px solid rgba(220, 240, 255, 0.26);
    box-shadow:
      0 20px 48px rgba(0, 8, 20, 0.6),
      inset 0 1px 0 rgba(255, 255, 255, 0.22);
    display: flex;
    flex-direction: column;
    gap: 2px;
    animation: suggest-in 140ms var(--ease-out) both;
  }

  @keyframes suggest-in {
    from {
      opacity: 0;
      transform: translateY(-4px) scale(0.98);
    }
  }

  .suggest-queries,
  .suggest-entities {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .suggest-divider {
    height: 1px;
    margin: 5px 8px;
    background: rgba(220, 240, 255, 0.14);
  }

  .query-row,
  .entity-row {
    -webkit-appearance: none;
    appearance: none;
    display: flex;
    align-items: center;
    gap: 11px;
    width: 100%;
    padding: 8px 10px;
    border: none;
    border-radius: 12px;
    background: transparent;
    color: var(--color-text-primary);
    text-align: left;
    cursor: pointer;
    transition: background-color var(--duration-fast) ease;
  }

  .query-row:hover,
  .query-row.active,
  .entity-row:hover,
  .entity-row.active {
    background: rgba(210, 235, 255, 0.15);
  }

  .q-icon {
    display: grid;
    place-items: center;
    color: var(--color-text-muted);
    flex-shrink: 0;
  }

  .q-text {
    font-size: 13.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .q-match {
    font-weight: 700;
    color: var(--color-text-primary);
  }

  .q-rest {
    font-weight: 400;
    color: var(--color-text-secondary);
  }

  .entity-art {
    width: 40px;
    height: 40px;
    border-radius: 8px;
    overflow: hidden;
    flex-shrink: 0;
    display: grid;
    place-items: center;
    background: rgba(190, 222, 255, 0.12);
    border: 1px solid rgba(220, 240, 255, 0.18);
    color: var(--color-sky);
  }

  .entity-art.round {
    border-radius: 50%;
  }

  .entity-art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .entity-copy {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
    gap: 2px;
  }

  .entity-title,
  .entity-sub {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .entity-title {
    font-size: 13.5px;
    font-weight: 600;
    color: var(--color-text-primary);
  }

  .entity-sub {
    font-size: 12px;
    color: var(--color-text-secondary);
  }

  .window-controls {
    position: relative;
    z-index: 30;
    display: flex;
    gap: 6px;
    margin-left: auto;
  }

  .window-controls button {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border: none;
    border-radius: 50%;
    background: rgba(190, 222, 255, 0.08);
    color: var(--color-text-secondary);
    transition:
      background-color var(--duration-fast) ease,
      color var(--duration-fast) ease;
  }

  .window-controls button:hover {
    background: rgba(210, 235, 255, 0.18);
    color: var(--color-text-primary);
  }

  .window-controls button.close:hover {
    background: #e5484d;
    color: #fff;
  }

  @media (max-width: 820px) {
    .topbar {
      padding-left: 16px;
    }
    .nav {
      display: none;
    }
  }
</style>
