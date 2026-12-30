// Typed Tauri IPC wrappers for GitHub Releases update checking and validated GitHub links.

import { invoke } from "@tauri-apps/api/core";

export const MUSE_GITHUB_AUTHOR_URL = "https://github.com/GusJoko";
export const MUSE_GITHUB_REPO_URL = "https://github.com/GusJoko/Muse-ic-Player";
export const MUSE_GITHUB_RELEASES_URL = "https://github.com/GusJoko/Muse-ic-Player/releases";

export interface UpdateCheckResult {
  currentVersion: string;
  latestVersion: string;
  updateAvailable: boolean;
  releaseName: string;
  releaseNotes: string;
  releaseUrl: string;
  publishedAt: string | null;
}

export function checkAppUpdate(): Promise<UpdateCheckResult> {
  return invoke<UpdateCheckResult>("check_app_update");
}

export function openGithubLink(url: string): Promise<void> {
  return invoke<void>("open_github_link", { url });
}
