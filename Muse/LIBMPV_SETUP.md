# libmpv Setup for SPOT

## Why we need libmpv

- **Opus codec support** (InnerTube YouTube Music streams use Opus in WebM)
- **HTTP streaming** built-in
- **All audio codecs** supported (AAC, MP3, FLAC, etc.)
- Simpler audio engine code (500 lines → 150 lines)

## Download libmpv-2.dll

### Option 1: Automated (using 7-Zip)

```powershell
# 1. Install 7-Zip if not already installed
winget install 7zip.7zip

# 2. Download mpv-dev package
$url = "https://sourceforge.net/projects/mpv-player-windows/files/libmpv/mpv-dev-x86_64-20240929-git-634a8fa.7z/download"
Invoke-WebRequest -Uri $url -OutFile "$env:TEMP\mpv-dev.7z"

# 3. Extract
7z x "$env:TEMP\mpv-dev.7z" -o"$env:TEMP\mpv-dev"

# 4. Copy libmpv-2.dll
Copy-Item "$env:TEMP\mpv-dev\libmpv-2.dll" -Destination ".\src-tauri\resources\libmpv-2.dll"
```

### Option 2: Manual Download

1. **Go to:** https://sourceforge.net/projects/mpv-player-windows/files/libmpv/
2. **Download:** `mpv-dev-x86_64-<date>-git-<hash>.7z` (latest version)
3. **Extract** with 7-Zip or WinRAR
4. **Find** `libmpv-2.dll` inside the extracted folder
5. **Copy** to `spot/src-tauri/resources/libmpv-2.dll`

### Option 3: Alternative Source (GitHub)

1. **Go to:** https://github.com/shinchiro/mpv-winbuild-cmake/releases
2. **Download:** `mpv-dev-x86_64-<date>-git-<hash>.7z`
3. **Extract** and copy `libmpv-2.dll`

## Verify Installation

Run in PowerShell:

```powershell
Get-Item ".\src-tauri\resources\libmpv-2.dll"
```

Expected output:

```
Name          Length      LastWriteTime
----          ------      -------------
libmpv-2.dll  ~10000000   <recent date>
```

## For Development

During `cargo run`, libmpv-2.dll must be in one of these locations:

1. `src-tauri/resources/` (bundled with app)
2. Same directory as the executable
3. System PATH

The Rust `libmpv` crate will find it automatically.

## For Release Build

Tauri will bundle `resources/libmpv-2.dll` into the installer automatically via:

```json
// tauri.conf.json
{
  "bundle": {
    "resources": ["resources/*"]
  }
}
```

Final installer will be ~25 MB total (15 MB app + 10 MB libmpv).

## Troubleshooting

### "libmpv-2.dll not found"

- Ensure the file is in `src-tauri/resources/`
- Check file name exactly: `libmpv-2.dll` (not `mpv-2.dll`)

### "Entry point not found"

- Wrong architecture (need x86_64, not x86)
- Download from official sources above

### Build fails with linking errors

- Ensure `libmpv` crate version matches DLL API version
- Use `libmpv = "2.0"` in Cargo.toml (compatible with libmpv-2.dll)

## Status

- [ ] Downloaded libmpv-2.dll
- [ ] Placed in `src-tauri/resources/`
- [ ] Verified file size (~10 MB)
- [ ] Ready for audio engine rework

**Next step after setup:** Update Cargo.toml and rewrite audio engine.
