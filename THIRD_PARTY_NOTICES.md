# Third-Party Notices

Muse is distributed under the **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)** (see [LICENSE](./LICENSE)).

Release installers (`Muse_*_x64-setup.exe`) and builds produced via `spot/download-libmpv.ps1` bundle or link against the following open-source software:

---

## 1. libmpv / mpv (`libmpv-2.dll`)

- **Project:** [mpv](https://mpv.io/) ([https://github.com/mpv-player/mpv](https://github.com/mpv-player/mpv))
- **Prebuilt Windows x64 Binary Source:** [shinchiro/mpv-winbuild-cmake](https://github.com/shinchiro/mpv-winbuild-cmake) (release `20261210`, commit `afd386480c`, Client API `2.7`)
- **License:** GNU General Public License v2.0 or later / GNU General Public License v3.0 (built with GPLv3 components enabled; LGPLv2.1+ core with GPLv2+/GPLv3 libraries linked in the Windows prebuilt distribution)
- **Source Code Availability:** Complete corresponding source code and build scripts for the bundled `libmpv-2.dll` binary are publicly available at:
  - Upstream mpv source: `https://github.com/mpv-player/mpv/commit/afd386480c`
  - Windows CMake build recipes: `https://github.com/shinchiro/mpv-winbuild-cmake/releases/tag/20261210`

## 2. FFmpeg (statically linked inside `libmpv-2.dll`)

- **Project:** [FFmpeg](https://ffmpeg.org/) ([https://git.ffmpeg.org/ffmpeg.git](https://git.ffmpeg.org/ffmpeg.git))
- **License:** GNU Lesser General Public License v2.1+ / GNU General Public License v2+ / v3 (as configured in `shinchiro/mpv-winbuild-cmake`)

## 3. Core Rust & Frontend Dependencies

- **Tauri 2** (`https://github.com/tauri-apps/tauri`) — MIT OR Apache-2.0
- **Svelte 5 & SvelteKit** (`https://github.com/sveltejs/svelte`) — MIT
- **rodio** (`https://github.com/RustAudio/rodio`) — MIT OR Apache-2.0
- **rusqlite** (`https://github.com/rusqlite/rusqlite`) & **SQLite** (`https://www.sqlite.org/`) — MIT / Public Domain
- **lofty** (`https://github.com/Serial-ATA/lofty-rs`) — MIT OR Apache-2.0
- **reqwest** (`https://github.com/seanmonstar/reqwest`) — MIT OR Apache-2.0
- **keyring** (`https://github.com/hwchen/keyring-rs`) — MIT OR Apache-2.0
- **libmpv-sys** (`https://crates.io/crates/libmpv-sys`) — LGPL-2.1-or-later

## 4. Website Launch Film Audio (`website/assets/muse-promo.mp4`)

- **Background Music:** "Inspired" by Kevin MacLeod (incompetech.com). Licensed under Creative Commons: By Attribution 4.0 ([https://creativecommons.org/licenses/by/4.0/](https://creativecommons.org/licenses/by/4.0/)).
- **UI & Transition Sound Effects:** Interface Sounds, UI Audio, and Impact Sounds by [Kenney](https://kenney.nl/) — CC0 1.0 Public Domain.
