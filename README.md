# Muse

A modern, lightweight Windows desktop music player built with **Tauri 2**, **Svelte 5**, and **Rust** — combining lossless local playback, synchronized lyrics with romanization/translation, a native Win32 Dynamic Island, and optional personal streaming integrations in a **Blue Liquid Glass** interface.

**Website:** [https://gusjoko.github.io/Muse-ic-Player/](https://gusjoko.github.io/Muse-ic-Player/) · **Download:** [Latest Windows Installer (`v0.1.2`)](https://github.com/GusJoko/Muse-ic-Player/releases/latest)

---

## Highlights

- **Local Lossless Library:** Plays `FLAC`, `WAV`, `MP3`, `M4A/AAC`, and `OGG Vorbis` offline via a dedicated Rust audio thread (`rodio`), with background folder scanning, embedded cover caching, albums/artists views, playlists, and favorites.
- **Native Win32 Dynamic Island:** Solid-black floating desktop notch rendered with native Win32 + GDI+ (~1–2 MB RAM, zero extra browser process), featuring live waveform bars, interactive seekbar, hover volume, quick tuck to sliver, and automatic hiding during fullscreen videos or games.
- **Synchronized Lyrics & Language Assist:** Line- and word-synced lyrics across selectable external providers, manual timing offset per track, plus **Romaji / Hangul RR romanization** and **Indonesian / English translation** with offline Kana/Hangul fallback and local SQLite caching.
- **Optional Personal Streaming Providers:**
  - **Navidrome & Jellyfin:** Connect your own self-hosted music servers (credentials stored in Windows Credential Manager).
  - **YouTube Music (Unofficial / Opt-in):** Personal streaming, live search suggestions, artist/album/playlist browsing, and radio autoplay via `libmpv` (**disabled by default** — enable in *Settings*).
  - **Spotify Public Playlist Import:** Metadata-only import of public Spotify playlists.
- **Smart Ranking & Listening Stats:** Relevance-ranked search (penalizing unwanted cover/karaoke/sped-up variants unless requested), semantic duplicate filtering, Like/Skip affinity-weighted shuffle, and local *Mini Wrapped* listening statistics.
- **Deep Windows 11 Integration:** System Media Transport Controls (SMTC hardware media keys & lock-screen flyout), global desktop hotkeys (`Ctrl+Alt+Space`, `Ctrl+Alt+Arrows`, `Ctrl+Alt+L`), Discord Rich Presence over local IPC named pipes, and automatic WebView2 memory suspension when minimized to the system tray.

---

## Quick Install (End Users — Windows 10 / 11 x64)

1. Go to the [**Releases**](../../releases) page and download the latest **`Muse_*_x64-setup.exe`** installer.
2. Run the installer and follow the setup wizard (`libmpv` is already bundled inside the installer — no extra downloads, terminal commands, or 7-Zip needed).
3. *Note on Windows SmartScreen:* Because community open-source builds are not signed with a paid EV certificate, Windows may show *"Windows protected your PC"* on first launch. Click **More info → Run anyway**.
4. Add your local music folders in **Library**, or optionally toggle **YouTube Music** / configure **Navidrome** or **Jellyfin** in **Settings**.

---

## Building from Source (Developers)

### Prerequisites
- **Windows 10 / 11 (x64)** with WebView2 Runtime (preinstalled on Windows 11)
- **Node.js 22 LTS** & **pnpm 9+**
- **Rust stable** (`x86_64-pc-windows-msvc`) + Visual Studio 2022 C++ Build Tools
- **7-Zip** (`7z.exe`, used once by the setup script to unpack `libmpv`)

### Setup & Run

```powershell
# 1. Download & verify pinned libmpv-2.dll (API 2.7) and generate mpv.lib
powershell -ExecutionPolicy Bypass -File .\Muse\download-libmpv.ps1

# 2. Install frontend dependencies & start development mode
cd Muse
pnpm install
pnpm tauri dev
```

### Build Production Installer

```powershell
cd Muse
pnpm tauri build --bundles nsis
```

### Quality Checks

```powershell
cd Muse
pnpm check
pnpm format:check

cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

---

## Disclaimer

- **Unofficial Integrations:** The optional YouTube Music integration uses InnerTube (an undocumented API), ships **disabled by default**, and is intended strictly for **personal playback experimentation**. Availability is not guaranteed and may change at any time; when unavailable, Muse falls back cleanly to local playback.
- **No Audio Downloading or Redistribution:** Muse does **not** download, rip, store, or redistribute copyrighted audio streams. Spotify playlist import transfers track metadata (title, artist, album) only.
- **No Affiliation:** Muse is an independent open-source project and is not affiliated with, endorsed by, or sponsored by Google, YouTube, Spotify, Navidrome, Jellyfin, or Discord.

---

## License

Muse is licensed under the **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)** — built by [@GusJoko](https://github.com/GusJoko). See [LICENSE](./LICENSE) and [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md) for full license terms and third-party attributions (`libmpv` / `mpv`, `FFmpeg`, and Rust/Svelte dependencies).
