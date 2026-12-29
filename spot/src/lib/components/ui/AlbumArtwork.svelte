<script lang="ts">
  import { artworkUrl } from "$lib/stores/artwork.svelte";

  let { artworkId }: { artworkId: number | null } = $props();

  const url = $derived(artworkUrl(artworkId));
  let loaded = $state(false);
  let failed = $state(false);
  let imgEl = $state<HTMLImageElement | null>(null);

  $effect(() => {
    void url;
    failed = false;
    loaded = Boolean(imgEl && imgEl.complete && imgEl.naturalWidth > 0);
  });
</script>

{#if url && !loaded && !failed}
  <span class="skeleton" aria-hidden="true"></span>
{/if}
{#if url && !failed}
  <img
    bind:this={imgEl}
    class={{ art: true, loaded }}
    src={url}
    alt=""
    loading="lazy"
    decoding="async"
    onload={() => (loaded = true)}
    onerror={() => (failed = true)}
  />
{/if}

<style>
  .art {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0;
    transition: opacity 220ms var(--ease-out);
  }

  .art.loaded {
    opacity: 1;
  }

  .skeleton {
    position: absolute;
    inset: 0;
    opacity: 0.65;
    background: var(--color-surface);
    border-radius: inherit;
  }

  @media (prefers-reduced-motion: reduce) {
    .art {
      transition: none;
    }
  }
</style>
