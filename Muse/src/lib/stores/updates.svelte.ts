// Reactive update checker store (GitHub Releases API via Rust backend).

import {
  checkAppUpdate,
  MUSE_GITHUB_RELEASES_URL,
  openGithubLink,
  type UpdateCheckResult,
} from "$lib/services/tauri/updates";
import { toAppError } from "$lib/types/errors";

const AUTO_CHECK_KEY = "spot.updates.autoCheck";
const SKIPPED_VERSION_KEY = "spot.updates.skippedVersion";
const STARTUP_DELAY_MS = 3500;

interface UpdatesState {
  checking: boolean;
  autoCheck: boolean;
  skippedVersion: string | null;
  result: UpdateCheckResult | null;
  error: string | null;
  popupOpen: boolean;
  lastCheckedAt: number | null;
}

export const updatesStore = $state<UpdatesState>({
  checking: false,
  autoCheck: true,
  skippedVersion: null,
  result: null,
  error: null,
  popupOpen: false,
  lastCheckedAt: null,
});

let bootScheduled = false;
let startupTimer: ReturnType<typeof setTimeout> | null = null;

function readPrefs(): void {
  try {
    updatesStore.autoCheck = window.localStorage.getItem(AUTO_CHECK_KEY) !== "0";
    const skipped = window.localStorage.getItem(SKIPPED_VERSION_KEY);
    updatesStore.skippedVersion = skipped && skipped.trim() ? skipped.trim() : null;
  } catch {
    updatesStore.autoCheck = true;
    updatesStore.skippedVersion = null;
  }
}

export function setAutoCheckUpdates(enabled: boolean): void {
  updatesStore.autoCheck = enabled;
  try {
    window.localStorage.setItem(AUTO_CHECK_KEY, enabled ? "1" : "0");
  } catch {}
}

export async function runUpdateCheck(options?: {
  silent?: boolean;
  forceOpen?: boolean;
}): Promise<UpdateCheckResult | null> {
  if (updatesStore.checking) return updatesStore.result;
  const silent = options?.silent ?? false;
  const forceOpen = options?.forceOpen ?? false;

  updatesStore.checking = true;
  if (!silent) updatesStore.error = null;

  try {
    const result = await checkAppUpdate();
    updatesStore.result = result;
    updatesStore.error = null;
    updatesStore.lastCheckedAt = Date.now();

    if (result.updateAvailable) {
      const skipped = updatesStore.skippedVersion === result.latestVersion;
      if (forceOpen || !skipped) {
        updatesStore.popupOpen = true;
      }
    }
    return result;
  } catch (err) {
    if (!silent) {
      updatesStore.error = toAppError(err).message || "Could not check for updates.";
    }
    return null;
  } finally {
    updatesStore.checking = false;
  }
}

/** Schedules a non-blocking startup check once in the main window. */
export function initUpdateCheck(): () => void {
  readPrefs();
  if (bootScheduled) return () => {};
  bootScheduled = true;

  if (updatesStore.autoCheck) {
    startupTimer = setTimeout(() => {
      startupTimer = null;
      if (typeof navigator !== "undefined" && !navigator.onLine) return;
      void runUpdateCheck({ silent: true, forceOpen: false });
    }, STARTUP_DELAY_MS);
  }

  return () => {
    if (startupTimer !== null) {
      clearTimeout(startupTimer);
      startupTimer = null;
    }
  };
}

export function openUpdatePopup(): void {
  if (updatesStore.result?.updateAvailable) {
    updatesStore.popupOpen = true;
  }
}

export function dismissUpdatePopup(): void {
  updatesStore.popupOpen = false;
}

export function skipCurrentUpdate(): void {
  const version = updatesStore.result?.latestVersion ?? null;
  updatesStore.skippedVersion = version;
  updatesStore.popupOpen = false;
  try {
    if (version) {
      window.localStorage.setItem(SKIPPED_VERSION_KEY, version);
    }
  } catch {}
}

export async function openUpdateReleasePage(): Promise<void> {
  const target = updatesStore.result?.releaseUrl || MUSE_GITHUB_RELEASES_URL;
  await openGithubLink(target);
}
