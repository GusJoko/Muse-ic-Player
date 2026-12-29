// Native folder picker (dialog plugin). Kept separate from IPC wrappers.

import { open } from "@tauri-apps/plugin-dialog";

/** Returns the selected folder path, or null when cancelled. */
export async function pickMusicFolder(): Promise<string | null> {
  const selected = await open({ multiple: false, directory: true, title: "Add music folder" });
  return typeof selected === "string" ? selected : null;
}
