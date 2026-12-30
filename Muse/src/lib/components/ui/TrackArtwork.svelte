<script lang="ts">
  import { artworkUrl } from "$lib/stores/artwork.svelte";
  import Icon from "$lib/components/ui/Icon.svelte";
  import type { Track } from "$lib/types/library";
  import { artworkFallback, sizedThumbUrl } from "$lib/format";

  let {
    track = null,
    thumbnailUrl = null,
    size = 160,
  }: { track?: Track | null; thumbnailUrl?: string | null; size?: 160 | 226 | 544 } = $props();

  const url = $derived(sizedThumbUrl(thumbnailUrl, size) ?? artworkUrl(track?.artworkId ?? null));
  let activeSrc = $state<string | null>(null);
  let loaded = $state(false);
  let failed = $state(false);
  let imgEl = $state<HTMLImageElement | null>(null);

  const isLetterboxedYt = $derived(
    Boolean(activeSrc && /i\.ytimg\.com\/vi\/[^/]+\/(sd|hq)default\.jpg/i.test(activeSrc)),
  );

  $effect(() => {
    const next = url;
    activeSrc = next;
    failed = false;
    loaded = Boolean(
      next && imgEl && imgEl.complete && imgEl.naturalWidth > 0 && imgEl.getAttribute("src") === next,
    );
  });
</script>

<span class={{ "track-art-wrap": true, "has-art": !!activeSrc && !failed }}>
  <span class="art-fallback"><Icon name="music" size={16} /></span>
  {#if activeSrc && !loaded && !failed}
    <span class="skeleton" aria-hidden="true"></span>
  {/if}
  {#if activeSrc && !failed}
    <img
      bind:this={imgEl}
      class={{ "track-art": true, loaded, "yt-crop": isLetterboxedYt }}
      src={activeSrc}
      alt=""
      loading="lazy"
      decoding="async"
      referrerpolicy="no-referrer"
      onload={() => (loaded = true)}
      onerror={(e) => {
        const img = e.currentTarget as HTMLImageElement;
        const fallback = artworkFallback(img.src);
        if (fallback) {
          activeSrc = fallback;
          return;
        }
        if (thumbnailUrl && activeSrc !== thumbnailUrl) {
          activeSrc = thumbnailUrl;
          return;
        }
        failed = true;
      }}
    />
  {/if}
</span>

<style>
  .track-art-wrap {
    position: relative;
    display: grid;
    place-items: center;
    width: 100%;
    height: 100%;
    overflow: hidden;
  }

  .track-art {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0;
    transition: opacity 220ms var(--ease-out);
  }

  .track-art.loaded {
    opacity: 1;
  }

  /* YouTube 4:3 sddefault/hqdefault thumbs embed black top/bottom letterbox bars;
     crop cleanly to full-bleed square artwork. */
  .track-art.yt-crop {
    transform: scale(1.34);
  }

  .art-fallback {
    color: var(--color-text-secondary);
  }

  .skeleton {
    position: absolute;
    inset: 0;
    opacity: 0.65;
    background: var(--color-surface);
    border-radius: inherit;
  }

  @media (prefers-reduced-motion: reduce) {
    .track-art {
      transition: none;
    }
  }
</style>
