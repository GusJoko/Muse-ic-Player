// Provider store: catalogue, per-provider configs, home feed, search, and playback.

import {
  getProviders,
  getProviderConfig,
  saveProviderConfig as tauriSaveProviderConfig,
  deleteProviderConfig,
  testProvider as tauriTestProvider,
  providerHome as tauriProviderHome,
  providerSearch as tauriProviderSearch,
  providerPlay as tauriProviderPlay,
  openExternalUrl,
} from "$lib/services/tauri/providers";
import { toAppError } from "$lib/types/errors";
import type { ProviderInfo, ProviderConfigView, ProviderTrack } from "$lib/types/providers";

export type SearchStatus = "idle" | "loading";

export const providersStore = $state<{
  catalog: ProviderInfo[];
  configs: Record<string, ProviderConfigView | null>;
  loading: boolean;
  error: string | null;
  errorsByProvider: Record<string, string | null>;
  home: {
    status: SearchStatus;
    tracks: ProviderTrack[];
    error: string | null;
    loadedAt: number;
  };
  search: {
    status: SearchStatus;
    query: string;
    results: Record<string, ProviderTrack[]>;
    errors: Record<string, string>;
  };
}>({
  catalog: [],
  configs: {},
  loading: false,
  error: null,
  errorsByProvider: {},
  home: {
    status: "idle",
    tracks: [],
    error: null,
    loadedAt: 0,
  },
  search: {
    status: "idle",
    query: "",
    results: {},
    errors: {},
  },
});

let loadedOnce = false;
let homeLoadingPromise: Promise<void> | null = null;
const HOME_TTL_MS = 5 * 60 * 1000;

/** Load all providers from the backend and fill `configs`. Set `force` to re-read. */
export async function loadProviders(force = false): Promise<void> {
  if (loadedOnce && !force) return;
  providersStore.loading = true;
  providersStore.error = null;
  try {
    const catalog = await getProviders();
    providersStore.catalog = catalog;

    const newConfigs: Record<string, ProviderConfigView | null> = {};
    for (const provider of catalog) {
      const cfg = await getProviderConfig(provider.id);
      newConfigs[provider.id] = cfg ?? null;
    }
    providersStore.configs = newConfigs;
    loadedOnce = true;
  } catch (err) {
    providersStore.error = toAppError(err).message;
  } finally {
    providersStore.loading = false;
  }
}

/** Fetches the live YouTube Music home feed when enabled; never breaks local UI. */
export async function loadHomeFeed(force = false): Promise<void> {
  if (homeLoadingPromise) return homeLoadingPromise;
  if (!force && providersStore.home.tracks.length > 0 && Date.now() - providersStore.home.loadedAt < HOME_TTL_MS) {
    return;
  }
  await loadProviders();
  if (!providersStore.configs["youtube-music"]?.enabled) {
    providersStore.home = { status: "idle", tracks: [], error: null, loadedAt: 0 };
    return;
  }
  providersStore.home.status = "loading";
  providersStore.home.error = null;
  homeLoadingPromise = (async () => {
    try {
      const tracks = await tauriProviderHome("youtube-music", 12);
      providersStore.home = { status: "idle", tracks, error: null, loadedAt: Date.now() };
    } catch (err) {
      providersStore.home = {
        status: "idle",
        tracks: providersStore.home.tracks,
        error: toAppError(err).message,
        loadedAt: Date.now(),
      };
    } finally {
      homeLoadingPromise = null;
    }
  })();
  return homeLoadingPromise;
}

/** Save a provider's config. Throws after recording per-provider error state. */
export async function saveProviderConfig(
  provider: string,
  baseUrl: string | null,
  username: string | null,
  secret: string | null,
): Promise<void> {
  providersStore.errorsByProvider[provider] = null;
  try {
    await tauriSaveProviderConfig(provider, baseUrl, username, secret);
    const cfg = await getProviderConfig(provider);
    providersStore.configs[provider] = cfg ?? null;
    if (provider === "youtube-music") {
      void loadHomeFeed(true);
    }
  } catch (err) {
    const appErr = toAppError(err);
    providersStore.errorsByProvider[provider] = appErr.message;
    throw appErr;
  }
}

/** Remove a provider's config and its OS credential. */
export async function removeProvider(provider: string): Promise<void> {
  providersStore.errorsByProvider[provider] = null;
  await deleteProviderConfig(provider);
  providersStore.configs[provider] = null;
  if (provider === "youtube-music") {
    providersStore.home = { status: "idle", tracks: [], error: null, loadedAt: 0 };
  }
}

/** Test connectivity to a provider. Returns `null` on success, else the error message. */
export async function testProvider(provider: string): Promise<string | null> {
  providersStore.errorsByProvider[provider] = null;
  try {
    await tauriTestProvider(provider);
    return null;
  } catch (err) {
    const message = toAppError(err).message;
    providersStore.errorsByProvider[provider] = message;
    return message;
  }
}

/** Search enabled providers for a query. Fills `search.results` / `search.errors` per provider. */
export async function searchProviders(query: string): Promise<void> {
  const trimmed = query.trim();
  const enabledProviders = providersStore.catalog.filter((p) => providersStore.configs[p.id]?.enabled);

  if (!trimmed || enabledProviders.length === 0) {
    providersStore.search = { status: "idle", query: trimmed, results: {}, errors: {} };
    return;
  }

  providersStore.search = {
    status: "loading",
    query: trimmed,
    results: {},
    errors: {},
  };

  await Promise.all(
    enabledProviders.map(async (p) => {
      try {
        const results = await tauriProviderSearch(p.id, trimmed, 20);
        providersStore.search.results[p.id] = results;
      } catch (err) {
        providersStore.search.errors[p.id] = toAppError(err).message;
      }
    }),
  );

  providersStore.search.status = "idle";
}

/** Play a track from a provider through the backend audio engine. */
export async function playProviderTrack(provider: string, track: ProviderTrack): Promise<void> {
  await tauriProviderPlay(provider, track);
}

/** Open a track in YouTube Music (builds the watch URL and calls the OS opener). */
export async function openInYouTubeMusic(track: ProviderTrack): Promise<void> {
  if (!track.id) return;
  await openExternalUrl(`https://music.youtube.com/watch?v=${track.id}`);
}
