<script lang="ts">
  // Frosted-glass "Add to playlist" popover with smooth spring entrance,
  // instant check feedback, and inline playlist creation.
  import { onMount } from "svelte";
  import { cubicOut } from "svelte/easing";
  import { scale } from "svelte/transition";

  import { portal } from "$lib/actions/portal";
  import Icon from "$lib/components/ui/Icon.svelte";
  import { addTrackToPlaylistStore, createPlaylistStore, playlists } from "$lib/stores/playlists.svelte";

  let {
    trackId,
    trackTitle = "Track",
    direction = "down",
    align = "right",
    size = 15,
    onopenchange,
  }: {
    trackId: number | null;
    trackTitle?: string;
    direction?: "up" | "down";
    align?: "left" | "right";
    size?: number;
    onopenchange?: (open: boolean) => void;
  } = $props();

  const POPOVER_WIDTH = 236;
  const VIEWPORT_MARGIN = 12;
  const POPOVER_GAP = 8;

  let open = $state(false);
  let creating = $state(false);
  let newName = $state("");
  let busy = $state(false);
  let addedIds = $state<Set<number>>(new Set());
  let lastTrackId: number | null = null;
  let rootEl = $state<HTMLDivElement | null>(null);
  let triggerEl = $state<HTMLButtonElement | null>(null);
  let popoverEl = $state<HTMLDivElement | null>(null);
  let inputEl = $state<HTMLInputElement | null>(null);
  let reduced = $state(false);
  let popCoords = $state<{
    top?: number;
    bottom?: number;
    left: number;
    opensUp: boolean;
    originLeft: boolean;
  } | null>(null);

  const canAdd = $derived(trackId !== null);
  const d = (ms: number) => (reduced ? 0 : ms);

  // Reset per-track "Added" checkmarks whenever the active track changes.
  $effect(() => {
    const currentId = trackId;
    if (currentId !== lastTrackId) {
      lastTrackId = currentId;
      addedIds = new Set();
    }
  });

  const popoverStyle = $derived.by(() => {
    if (!popCoords) return "";
    const vertical =
      popCoords.bottom !== undefined
        ? `bottom: ${popCoords.bottom}px; top: auto;`
        : `top: ${popCoords.top ?? VIEWPORT_MARGIN}px; bottom: auto;`;
    return `${vertical} left: ${popCoords.left}px; right: auto;`;
  });

  function updatePosition(): void {
    if (!triggerEl) return;
    const rect = triggerEl.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const popHeight = popoverEl?.offsetHeight || 280;

    const desiredLeft = align === "left" ? rect.left : rect.right - POPOVER_WIDTH;
    const left = Math.max(VIEWPORT_MARGIN, Math.min(desiredLeft, vw - POPOVER_WIDTH - VIEWPORT_MARGIN));
    const originLeft = left + POPOVER_WIDTH / 2 > rect.left + rect.width / 2;

    const spaceBelow = vh - rect.bottom - VIEWPORT_MARGIN - POPOVER_GAP;
    const spaceAbove = rect.top - VIEWPORT_MARGIN - POPOVER_GAP;
    const opensUp =
      direction === "up"
        ? !(spaceAbove < popHeight && spaceBelow > spaceAbove)
        : spaceBelow < popHeight && spaceAbove > spaceBelow;

    if (opensUp) {
      const bottom = Math.max(VIEWPORT_MARGIN, vh - rect.top + POPOVER_GAP);
      popCoords = { bottom, left, opensUp: true, originLeft };
    } else {
      const maxTop = Math.max(VIEWPORT_MARGIN, vh - VIEWPORT_MARGIN - Math.min(popHeight, vh - VIEWPORT_MARGIN * 2));
      const top = Math.max(VIEWPORT_MARGIN, Math.min(rect.bottom + POPOVER_GAP, maxTop));
      popCoords = { top, left, opensUp: false, originLeft };
    }
  }

  $effect(() => {
    if (!open) return;
    void popoverEl;
    void creating;
    void playlists.items.length;
    updatePosition();
    const onViewportChange = () => updatePosition();
    window.addEventListener("resize", onViewportChange);
    window.addEventListener("scroll", onViewportChange, true);
    return () => {
      window.removeEventListener("resize", onViewportChange);
      window.removeEventListener("scroll", onViewportChange, true);
    };
  });

  onMount(() => {
    const mq = window.matchMedia("(prefers-reduced-motion: reduce)");
    reduced = mq.matches;
    const onMotion = (e: MediaQueryListEvent) => (reduced = e.matches);
    mq.addEventListener("change", onMotion);

    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node;
      if (
        open &&
        rootEl &&
        !rootEl.contains(target) &&
        !(popoverEl && popoverEl.contains(target))
      ) {
        setOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (open && e.key === "Escape") {
        e.stopPropagation();
        setOpen(false);
      }
    };
    window.addEventListener("pointerdown", onPointerDown, true);
    window.addEventListener("keydown", onKey, true);
    return () => {
      mq.removeEventListener("change", onMotion);
      window.removeEventListener("pointerdown", onPointerDown, true);
      window.removeEventListener("keydown", onKey, true);
    };
  });

  function setOpen(next: boolean): void {
    if (next) {
      updatePosition();
    }
    open = next;
    if (!next) {
      creating = false;
      newName = "";
    }
    onopenchange?.(next);
  }

  function toggle(e: MouseEvent): void {
    e.stopPropagation();
    setOpen(!open);
  }

  async function pick(playlistId: number, e: MouseEvent): Promise<void> {
    e.stopPropagation();
    const targetTrackId = trackId;
    if (!canAdd || targetTrackId === null || busy) return;
    busy = true;
    try {
      await addTrackToPlaylistStore(playlistId, targetTrackId);
      if (trackId !== targetTrackId) return;
      const next = new Set(addedIds);
      next.add(playlistId);
      addedIds = next;
      setTimeout(() => {
        if (open) setOpen(false);
      }, 320);
    } finally {
      busy = false;
    }
  }

  function startCreate(e: MouseEvent): void {
    e.stopPropagation();
    creating = true;
    queueMicrotask(() => inputEl?.focus());
  }

  async function submitCreate(e: SubmitEvent): Promise<void> {
    e.preventDefault();
    e.stopPropagation();
    const trimmed = newName.trim();
    const targetTrackId = trackId;
    if (!trimmed || busy) return;
    busy = true;
    try {
      const created = await createPlaylistStore(trimmed);
      if (created && canAdd && targetTrackId !== null) {
        await addTrackToPlaylistStore(created.id, targetTrackId);
        if (trackId === targetTrackId) {
          const next = new Set(addedIds);
          next.add(created.id);
          addedIds = next;
        }
      }
      newName = "";
      creating = false;
      if (created) {
        setTimeout(() => {
          if (open) setOpen(false);
        }, 320);
      }
    } finally {
      busy = false;
    }
  }
</script>

<div class="add-pl-root" bind:this={rootEl}>
  <button
    type="button"
    bind:this={triggerEl}
    class={{ trigger: true, active: open }}
    aria-label={`Add ${trackTitle} to playlist`}
    aria-expanded={open}
    aria-haspopup="menu"
    title="Add to playlist"
    onclick={toggle}
  >
    <Icon name="plus" {size} />
  </button>

  {#if open}
    <div
      {@attach portal}
      bind:this={popoverEl}
      class={{
        popover: true,
        glass: true,
        up: popCoords ? popCoords.opensUp : direction === "up",
        left: popCoords ? popCoords.originLeft : align === "left",
      }}
      style={popoverStyle}
      role="menu"
      aria-label="Choose a playlist"
      in:scale={{ start: 0.9, duration: d(180), easing: cubicOut }}
      out:scale={{ start: 0.92, duration: d(130), easing: cubicOut }}
    >
      <div class="pop-head">
        <span>Add to playlist</span>
        <span class="pop-sub" title={trackTitle}>{trackTitle}</span>
      </div>

      {#if !canAdd}
        <p class="pop-note">Play a track to add it to a playlist.</p>
      {:else}
        <div class="pop-list">
          {#if playlists.items.length === 0 && !creating}
            <p class="pop-empty">No playlists yet.</p>
          {:else}
            {#each playlists.items as pl (pl.id)}
              <button
                type="button"
                class={{ "pop-item": true, added: addedIds.has(pl.id) }}
                role="menuitem"
                disabled={busy}
                onclick={(e) => void pick(pl.id, e)}
              >
                <span class="pl-badge" aria-hidden="true">
                  <Icon name={addedIds.has(pl.id) ? "check" : "library"} size={13} />
                </span>
                <span class="pl-text">
                  <span class="pl-name">{pl.name}</span>
                  <span class="pl-count">{pl.trackCount} {pl.trackCount === 1 ? "track" : "tracks"}</span>
                </span>
                {#if addedIds.has(pl.id)}
                  <span class="pl-done">Added</span>
                {/if}
              </button>
            {/each}
          {/if}
        </div>

        <div class="pop-sep"></div>

        {#if creating}
          <form class="create-inline" onsubmit={submitCreate}>
            <input
              type="text"
              placeholder="Playlist name…"
              aria-label="New playlist name"
              maxlength="120"
              bind:value={newName}
              bind:this={inputEl}
              onclick={(e) => e.stopPropagation()}
            />
            <button type="submit" class="create-go" disabled={busy || !newName.trim()}>Add</button>
          </form>
        {:else}
          <button type="button" class="pop-item create-trigger" role="menuitem" onclick={startCreate}>
            <span class="pl-badge accent" aria-hidden="true">
              <Icon name="plus" size={13} />
            </span>
            <span class="pl-name">New playlist</span>
          </button>
        {/if}
      {/if}
    </div>
  {/if}
</div>

<style>
  .add-pl-root {
    position: relative;
    display: inline-flex;
  }

  .trigger {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    padding: 0;
    border: none;
    border-radius: 50%;
    background: transparent;
    color: var(--color-text-secondary);
    cursor: pointer;
    transition:
      background-color 160ms var(--ease-spring),
      color 160ms var(--ease-spring),
      transform 160ms var(--ease-pop);
  }

  .trigger:hover,
  .trigger.active {
    background: rgba(210, 235, 255, 0.16);
    color: var(--color-text-primary);
  }

  .trigger:active {
    transform: scale(0.9);
  }

  .popover {
    position: fixed;
    z-index: 200;
    width: 236px;
    max-height: calc(100vh - 24px);
    padding: 8px;
    border-radius: 16px;
    background-color: rgba(14, 34, 56, 0.9);
    border: 1px solid rgba(220, 240, 255, 0.24);
    box-shadow:
      0 18px 44px rgba(0, 8, 20, 0.54),
      inset 0 1px 0 rgba(255, 255, 255, 0.22);
    transform-origin: top right;
  }

  .popover.up {
    transform-origin: bottom right;
  }

  .popover.left {
    transform-origin: top left;
  }

  .popover.up.left {
    transform-origin: bottom left;
  }

  .pop-head {
    display: flex;
    flex-direction: column;
    gap: 1px;
    padding: 4px 8px 8px;
    border-bottom: 1px solid rgba(220, 240, 255, 0.14);
    margin-bottom: 6px;
  }

  .pop-head > span:first-child {
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--color-text-muted);
  }

  .pop-sub {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--color-text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .pop-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 210px;
    overflow-y: auto;
    scrollbar-width: none;
    -ms-overflow-style: none;
  }

  .pop-list::-webkit-scrollbar {
    display: none;
  }

  .pop-item {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    padding: 7px 8px;
    border: none;
    border-radius: 10px;
    background: transparent;
    color: var(--color-text-primary);
    text-align: left;
    cursor: pointer;
    transition:
      background-color 140ms var(--ease-spring),
      transform 140ms var(--ease-spring);
  }

  .pop-item:hover:not(:disabled) {
    background: rgba(210, 235, 255, 0.14);
  }

  .pop-item:active:not(:disabled) {
    transform: scale(0.98);
  }

  .pop-item.added {
    background: rgba(56, 189, 248, 0.18);
  }

  .pl-badge {
    width: 26px;
    height: 26px;
    border-radius: 7px;
    border: 1px solid rgba(220, 240, 255, 0.14);
    background: rgba(190, 222, 255, 0.1);
    display: grid;
    place-items: center;
    flex-shrink: 0;
    color: var(--color-text-secondary);
  }

  .pop-item.added .pl-badge {
    border-color: transparent;
    background: var(--color-sky-strong);
    color: var(--color-accent-ink);
  }

  .pl-badge.accent {
    border-color: rgba(142, 208, 255, 0.32);
    background: rgba(56, 189, 248, 0.18);
    color: var(--color-sky);
  }

  .pl-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
  }

  .pl-name {
    font-size: 13px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .pl-count {
    font-size: 11px;
    color: var(--color-text-muted);
  }

  .pl-done {
    font-size: 11px;
    font-weight: 600;
    color: var(--color-sky);
    flex-shrink: 0;
  }

  .pop-sep {
    height: 1px;
    background: rgba(220, 240, 255, 0.14);
    margin: 6px 2px;
  }

  .pop-note,
  .pop-empty {
    margin: 0;
    padding: 8px;
    font-size: 12px;
    color: var(--color-text-secondary);
  }

  .create-inline {
    display: flex;
    gap: 6px;
    padding: 2px;
  }

  .create-inline input {
    flex: 1;
    min-width: 0;
    height: 30px;
    padding: 0 10px;
    border-radius: 8px;
    border: 1px solid rgba(220, 240, 255, 0.22);
    background: rgba(8, 21, 34, 0.5);
    color: var(--color-text-primary);
    font-size: 12.5px;
    outline: none;
    transition: border-color var(--duration-fast) ease;
  }

  .create-inline input::placeholder {
    color: var(--color-text-muted);
  }

  .create-inline input:focus {
    border-color: var(--color-sky);
  }

  .create-go {
    height: 30px;
    padding: 0 10px;
    border: none;
    border-radius: 8px;
    background: var(--color-accent);
    color: var(--color-accent-ink);
    font-size: 12px;
    font-weight: 700;
    cursor: pointer;
    flex-shrink: 0;
    transition: filter var(--duration-fast) ease;
  }

  .create-go:hover:not(:disabled) {
    filter: brightness(1.06);
  }

  .create-go:disabled {
    opacity: 0.45;
  }

  @media (prefers-reduced-motion: reduce) {
    .trigger,
    .pop-item {
      transition: none;
    }
  }
</style>
