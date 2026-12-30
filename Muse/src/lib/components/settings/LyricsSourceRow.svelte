<script lang="ts">
  // One lyric source row: switch + reorder arrows, matching the reference layout.
  import Icon from "$lib/components/ui/Icon.svelte";
  import type { LyricsSource } from "$lib/types/lyrics";

  let {
    source,
    index,
    enabled,
    isFirst,
    isLast,
    locked,
    dragging = false,
    dropBefore = false,
    dropAfter = false,
    onToggle,
    onMoveUp,
    onMoveDown,
    onPointerDragStart,
  }: {
    source: LyricsSource;
    index: number;
    enabled: boolean;
    isFirst: boolean;
    isLast: boolean;
    locked: boolean;
    dragging?: boolean;
    dropBefore?: boolean;
    dropAfter?: boolean;
    onToggle: () => void;
    onMoveUp: () => void;
    onMoveDown: () => void;
    onPointerDragStart: (index: number, event: PointerEvent) => void;
  } = $props();

  const disabled = $derived(!source.available || locked);

  function handlePointerDown(event: PointerEvent): void {
    if (disabled || event.button !== 0) return;
    const target = event.target as HTMLElement | null;
    if (target?.closest("button")) return;
    onPointerDragStart(index, event);
  }
</script>

<div
  class={{
    row: true,
    unavailable: !source.available,
    draggable: !disabled,
    dragging,
    "drop-before": dropBefore,
    "drop-after": dropAfter,
  }}
  role="listitem"
  data-source-index={index}
  onpointerdown={handlePointerDown}
>
  <span class="grip" aria-hidden="true" title="Drag to reorder">
    <Icon name="grip" size={14} />
  </span>

  <div class="copy">
    <span class="label">{source.name}</span>
    <span class="hint">{source.description}</span>
    {#if source.note}
      <span class="note">{source.note}</span>
    {/if}
  </div>

  <div class="controls">
    <button
      type="button"
      class="arrow"
      aria-label={`Move ${source.name} up`}
      title="Move up"
      disabled={isFirst || disabled}
      onclick={onMoveUp}
    >
      <Icon name="arrow-up" size={14} />
    </button>
    <button
      type="button"
      class="arrow"
      aria-label={`Move ${source.name} down`}
      title="Move down"
      disabled={isLast || disabled}
      onclick={onMoveDown}
    >
      <Icon name="arrow-down" size={14} />
    </button>
    <button
      type="button"
      role="switch"
      aria-checked={enabled}
      aria-label={`Use ${source.name}`}
      class={{ toggle: true, on: enabled }}
      {disabled}
      onclick={onToggle}
    >
      <span class="knob"></span>
    </button>
  </div>
</div>

<style>
  .row {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-2);
    border-radius: var(--radius-sm);
    transition:
      background-color var(--duration-fast) ease,
      opacity var(--duration-fast) ease;
  }

  .row.draggable {
    cursor: grab;
    user-select: none;
    touch-action: none;
  }

  .row.draggable:hover {
    background: rgba(190, 222, 255, 0.08);
  }

  .row.dragging {
    opacity: 0.45;
    cursor: grabbing;
  }

  .row.drop-before::before,
  .row.drop-after::after {
    content: "";
    position: absolute;
    left: var(--space-2);
    right: var(--space-2);
    height: 2px;
    border-radius: 999px;
    background: var(--color-sky);
  }

  .row.drop-before::before {
    top: -1px;
  }

  .row.drop-after::after {
    bottom: -1px;
  }

  .grip {
    display: grid;
    place-items: center;
    flex-shrink: 0;
    color: var(--color-text-muted);
    opacity: 0.65;
  }

  .row.draggable:hover .grip {
    color: var(--color-text-primary);
    opacity: 1;
  }

  .row.unavailable {
    opacity: 0.55;
  }

  .copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex: 1;
    min-width: 0;
  }

  .label {
    font-size: 13.5px;
    font-weight: 500;
  }

  .hint {
    color: var(--color-text-secondary);
    font-size: 12.5px;
  }

  .note {
    color: var(--color-text-secondary);
    font-size: 11.5px;
    font-style: italic;
  }

  .controls {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .arrow {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    padding: 0;
    border: 1px solid rgba(220, 240, 255, 0.2);
    border-radius: 8px;
    background: rgba(190, 222, 255, 0.1);
    color: var(--color-text-secondary);
    transition:
      background-color var(--duration-fast) ease,
      border-color var(--duration-fast) ease,
      color var(--duration-fast) ease;
  }

  .arrow:hover:not(:disabled) {
    background: rgba(210, 235, 255, 0.2);
    border-color: rgba(220, 240, 255, 0.32);
    color: var(--color-text-primary);
  }

  .arrow:disabled {
    opacity: 0.3;
  }

  .toggle {
    position: relative;
    width: 44px;
    height: 24px;
    flex-shrink: 0;
    padding: 0;
    border: 1px solid rgba(220, 240, 255, 0.24);
    border-radius: 999px;
    background: rgba(190, 222, 255, 0.14);
    transition:
      background-color var(--duration-fast) ease,
      border-color var(--duration-fast) ease,
      box-shadow var(--duration-fast) ease;
  }

  .toggle:hover:not(:disabled):not(.on) {
    background: rgba(210, 235, 255, 0.22);
  }

  .toggle.on {
    border-color: rgba(142, 208, 255, 0.45);
    background: var(--color-sky-strong);
    box-shadow: 0 0 12px rgba(56, 189, 248, 0.35);
  }

  .toggle:disabled {
    opacity: 0.4;
  }

  .knob {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: #f2f8ff;
    box-shadow: 0 1px 4px rgba(0, 8, 20, 0.35);
    transition: transform 180ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .toggle.on .knob {
    transform: translateX(20px);
  }
</style>
