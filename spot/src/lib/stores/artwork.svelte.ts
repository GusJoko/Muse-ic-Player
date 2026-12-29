// Bounded LRU cache for embedded artwork using compact `blob:` object URLs
// instead of giant Base64 `data:` strings in JS/DOM memory. Revokes evicted
// URLs so WebView2 releases decoded image memory cleanly.

import { getArtwork } from "$lib/services/tauri/library";

const MAX_CACHED_ARTWORK = 24;

const urls = $state<Record<number, string>>({});
const lruOrder: number[] = [];
const pending = new Set<number>();

function base64ToBlobUrl(mime: string, base64: string): string {
  const binary = atob(base64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) {
    bytes[i] = binary.charCodeAt(i);
  }
  return URL.createObjectURL(new Blob([bytes], { type: mime }));
}

function touchLru(artworkId: number): void {
  const idx = lruOrder.indexOf(artworkId);
  if (idx !== -1) lruOrder.splice(idx, 1);
  lruOrder.push(artworkId);
}

function evictIfNeeded(): void {
  while (lruOrder.length > MAX_CACHED_ARTWORK) {
    const oldest = lruOrder.shift();
    if (oldest === undefined) break;
    const evicted = urls[oldest];
    if (evicted) {
      URL.revokeObjectURL(evicted);
      delete urls[oldest];
    }
  }
}

/** Object URL for an artwork id, or null while loading / when it has none. */
export function artworkUrl(artworkId: number | null): string | null {
  if (artworkId === null) return null;
  const cached = urls[artworkId];
  if (cached) {
    touchLru(artworkId);
    return cached;
  }
  if (!pending.has(artworkId)) {
    pending.add(artworkId);
    void getArtwork(artworkId)
      .then((artwork) => {
        if (!artwork) return;
        const blobUrl = base64ToBlobUrl(artwork.mime, artwork.dataBase64);
        urls[artworkId] = blobUrl;
        touchLru(artworkId);
        evictIfNeeded();
      })
      .catch(() => {
        // Artwork is optional; the placeholder tile stays.
      })
      .finally(() => pending.delete(artworkId));
  }
  return null;
}
