<script lang="ts">
  import type { Snippet } from "svelte";

  import Icon from "$lib/components/ui/Icon.svelte";
  import type { IconName } from "$lib/components/ui/icons";

  let {
    icon = "music",
    title,
    body = null,
    children,
  }: {
    icon?: IconName;
    title: string;
    body?: string | null;
    children?: Snippet;
  } = $props();
</script>

<div class="empty-state">
  <span class="glyph" aria-hidden="true"><Icon name={icon} size={26} /></span>
  <h2>{title}</h2>
  {#if body}<p>{body}</p>{/if}
  {#if children}
    <div class="cta">{@render children()}</div>
  {/if}
</div>

<style>
  .empty-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-8) var(--space-4);
    border-radius: var(--radius-md);
    border: 1px dashed rgba(220, 240, 255, 0.22);
    background: rgba(190, 222, 255, 0.06);
    text-align: center;
  }

  .glyph {
    display: grid;
    place-items: center;
    width: 52px;
    height: 52px;
    border-radius: 50%;
    border: 1px solid rgba(220, 240, 255, 0.18);
    background: rgba(190, 222, 255, 0.12);
    color: var(--color-sky);
  }

  h2 {
    font-size: 16px;
    font-weight: 600;
  }

  p {
    max-width: 46ch;
    color: var(--color-text-secondary);
    font-size: 13px;
  }

  .cta {
    margin-top: var(--space-2);
    display: flex;
    gap: var(--space-2);
  }
</style>
