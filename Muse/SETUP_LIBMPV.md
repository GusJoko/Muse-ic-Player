# libmpv-2.dll Setup Guide

SPOT uses **libmpv** for audio playback to support Opus codec (required for YouTube Music streaming via InnerTube).

---

## Why libmpv?

- ✅ **Opus support** - InnerTube streams use Opus WebM format
- ✅ **Wide codec coverage** - MP3, FLAC, AAC, OGG, etc.
- ✅ **Battle-tested** - Used by mpv media player (millions of users)
- ✅ **Cross-platform** - Windows, macOS, Linux

---

## Windows Setup (Required)

### Option 1: Automatic Download (Recommended)

Run this PowerShell script from the `spot` directory:

\`\`\`powershell
# Download libmpv-2.dll from GitHub releases
$url = "https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/20231224/mpv-dev-x86_64-20231224-git-fb51044.7z"
$output = "mpv-dev.7z"

Write-Host "Downloading libmpv-2.dll..." -ForegroundColor Cyan
Invoke-WebRequest -Uri $url -OutFile $output

Write-Host "Extracting..." -ForegroundColor Cyan
# Requires 7-Zip installed (or use Expand-Archive for .zip variants)
7z x $output -o"libmpv-temp" -y

# Copy DLL to project root
Copy-Item "libmpv-temp\libmpv-2.dll" -Destination "." -Force

# Cleanup
Remove-Item $output
Remove-Item "libmpv-temp" -Recurse -Force

Write-Host "✅ libmpv-2.dll installed!" -ForegroundColor Green
Write-Host "Run 'cargo run' to start SPOT with Opus support." -ForegroundColor Yellow
\`\`\`

### Option 2: Manual Download

1. **Download prebuilt libmpv:**
   - **Recommended:** [mpv-winbuild-cmake releases](https://github.com/shinchiro/mpv-winbuild-cmake/releases)
   - Look for `mpv-dev-x86_64-<date>-git-<hash>.7z`
   - Extract the archive

2. **Copy DLL:**
   - Locate `libmpv-2.dll` in extracted folder
   - Copy to `spot/` directory (project root, same level as `src-tauri/`)

3. **Verify:**
   \`\`\`powershell
   # From spot/ directory
   Test-Path libmpv-2.dll
   # Should return: True
   \`\`\`

### Option 3: Build from Source (Advanced)

See [mpv build instructions](https://github.com/mpv-player/mpv/blob/master/DOCS/compile-windows.md)

---

## macOS Setup

libmpv is included via Homebrew in Cargo.toml dependencies. No manual setup needed.

\`\`\`bash
# If not already installed
brew install mpv
\`\`\`

---

## Linux Setup

Install via package manager:

\`\`\`bash
# Debian/Ubuntu
sudo apt install libmpv-dev

# Arch Linux
sudo pacman -S mpv

# Fedora
sudo dnf install mpv-libs-devel
\`\`\`

---

## Verification

After setup, run:

\`\`\`bash
cargo run
\`\`\`

If successful:
- ✅ App starts without "libmpv-2.dll not found" error
- ✅ Audio playback works for local files
- ✅ YouTube Music streams play Opus audio

If you see **"libmpv-2.dll not found"**:
1. Confirm DLL is in `spot/` directory (not `src-tauri/`)
2. Check DLL is 64-bit (x86_64)
3. Verify Windows version compatibility (Win10+ recommended)

---

## File Size

**libmpv-2.dll:** ~40 MB (includes codecs, filters, decoders)

---

## License

libmpv is **LGPL 2.1+**. Dynamic linking (as SPOT does) complies with LGPL without requiring SPOT to be LGPL.

---

## Troubleshooting

### "The code execution cannot proceed because libmpv-2.dll was not found"
- DLL not in correct location
- Solution: Copy `libmpv-2.dll` to `spot/` directory

### "The application was unable to start correctly (0xc000007b)"
- 32-bit/64-bit mismatch
- Solution: Download x86_64 (64-bit) version

### Audio stutters or cracks
- Increase audio buffer in `src-tauri/src/audio/mod.rs`
- Check system audio drivers

### YouTube Music streams fail
- Cookies expired or invalid
- Solution: Re-enter cookies in Settings

---

## Alternative: Pre-bundled Installer (Future)

Future SPOT releases may include libmpv-2.dll in the installer. For now, manual setup is required for development builds.

---

**Next Step:** After libmpv-2.dll is in place, enable YouTube Music in Settings and paste your cookies to start streaming!
