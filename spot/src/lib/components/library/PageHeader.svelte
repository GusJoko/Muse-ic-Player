<script lang="ts">
  import type { Snippet } from "svelte";

  import Icon from "$lib/components/ui/Icon.svelte";

  interface PageHeaderProps {
    title: string;
    subtitle?: string | null;
    back?: { href: string; label: string } | null;
    children?: Snippet;
    cover?: Snippet;
    actions?: Snippet;
  }

  let { title, subtitle = null, back = null, children, cover, actions }: PageHeaderProps = $props();
</script>

<header class="page-header">
  {#if cover}
    <div class="cover">{@render cover()}</div>
  {:else if back}
    <a class="back" href={back.href}>
      <Icon name="chevron-left" size={14} />
      <span>{back.label}</span>
    </a>
  {/if}
  <div class="heading">
    <h1>{title}</h1>
    {#if subtitle}<p class="subtitle">{subtitle}</p>{/if}
  </div>
  <div class="actions">
    {@render children?.()}
    {@render actions?.()}
  </div>
</header>

<style>
  .page-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
    flex-wrap: wrap;
  }

  .cover {
    display: grid;
    place-items: center;
    width: 72px;
    height: 72px;
    flex-shrink: 0;
    border-radius: var(--radius-md);
    background: rgba(190, 222, 255, 0.1);
    border: 1px solid rgba(220, 240, 255, 0.18);
    color: var(--color-text-secondary);
    font-size: 28px;
  }

  .heading {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .back {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    width: fit-content;
    color: var(--color-text-secondary);
    font-size: 12.5px;
    font-weight: 500;
    transition: color var(--duration-fast) ease;
  }

  .back:hover {
    color: var(--color-sky);
  }

  h1 {
    font-size: 30px;
    font-weight: 600;
    letter-spacing: -0.01em;
    line-height: 1.15;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .subtitle {
    color: var(--color-text-secondary);
    font-size: 13px;
    font-weight: 500;
  }

  .actions {
    display: flex;
    gap: var(--space-2);
    align-items: center;
    flex-shrink: 0;
  }

  @media (max-width: 760px) {
    .page-header {
      flex-direction: column;
      align-items: flex-start;
    }
    .cover {
      width: 56px;
      height: 56px;
      font-size: 22px;
    }
    .actions {
      width: 100%;
      justify-content: flex-end;
      margin-top: var(--space-2);
    }
  }
</style>
