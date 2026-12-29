/** Shared display formatters (milliseconds → m:ss, catalog durations). */

export function formatDuration(ms: number | null): string {
  if (ms === null || ms <= 0) return "";
  const totalSeconds = Math.max(0, Math.round(ms / 1000));
  return `${Math.floor(totalSeconds / 60)}:${String(totalSeconds % 60).padStart(2, "0")}`;
}

/** Formats a live playback position (floors seconds, always renders `0:00` at zero). */
export function formatTime(ms: number): string {
  const totalSeconds = Math.max(0, Math.floor(ms / 1000));
  return `${Math.floor(totalSeconds / 60)}:${String(totalSeconds % 60).padStart(2, "0")}`;
}

/** Formats an audio bitrate (bits per second) as a human-readable quality label. */
export function formatBitrate(bps: number | null | undefined): string {
  if (bps === null || bps === undefined || bps <= 0) return "";
  const kbps = Math.round(bps / 1000);
  // Never render "0 kbps" when the real value rounds below 1 kbps.
  return kbps === 0 ? "" : `${kbps} kbps`;
}

/** Formats an audio sample rate in Hz (e.g. 48000 → "48 kHz", 44100 → "44.1 kHz"). */
export function formatSampleRate(hz: number | null | undefined): string {
  if (hz === null || hz === undefined || hz <= 0) return "";
  const khz = hz / 1000;
  const formatted = Number.isInteger(khz) ? String(khz) : khz.toFixed(1).replace(/\.0$/, "");
  return `${formatted} kHz`;
}

/**
 * Downsizes Google CDN artwork URLs (`=w544-h544...`) for compact tiles/rows so
 * WebView2 decodes 160–226px bitmaps instead of 544px (~8-11× less decoded RAM).
 * Keep `size = 544` for Hero & Now Playing. Local/non-Google URLs pass through untouched.
 */
export function sizedThumbUrl(
  url: string | null | undefined,
  size: 160 | 226 | 544 = 226,
): string | null {
  if (!url) return null;
  if (size === 544) return url;
  if (url.includes("googleusercontent.com") || url.includes("ggpht.com")) {
    return url.replace(/=w\d+-h\d+/i, `=w${size}-h${size}`);
  }
  return url;
}

/**
 * Artwork fallback chain for YouTube image URLs: maxresdefault → sddefault → hqdefault.
 * maxresdefault 404s on many videos; sddefault is 640x480, hqdefault 480x360.
 * Returns the next URL to try, or null when no tier remains.
 */
export function artworkFallback(src: string): string | null {
  try {
    const u = new URL(src);
    if (u.hostname !== "i.ytimg.com") return null;
    const m = u.pathname.match(/\/vi\/([^/]+)\/(maxres|sd|hq|mq)default\.jpg$/);
    if (!m) return null;
    const [, id, tier] = m;
    const next =
      tier === "maxres" ? "sddefault" : tier === "sddefault" ? "hqdefault" : null;
    return next ? `https://i.ytimg.com/vi/${id}/${next}.jpg` : null;
  } catch {
    return null;
  }
}
