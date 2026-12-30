# Muse libmpv-2.dll & mpv.lib Downloader
# Downloads pinned prebuilt libmpv-2.dll (Client API 2.7) for Windows x64,
# verifies its SHA-256 checksum, and generates mpv.lib for MSVC Cargo builds.

param(
    [switch]$Force
)

$ErrorActionPreference = "Stop"

$resourcesDir = Join-Path $PSScriptRoot "src-tauri\resources"
$dllDest = Join-Path $resourcesDir "libmpv-2.dll"
$libDest = Join-Path $resourcesDir "mpv.lib"

Write-Host ""
Write-Host "========================================" -ForegroundColor Cyan
Write-Host "  Muse libmpv Setup (API 2.7 / x86_64)" -ForegroundColor Cyan
Write-Host "========================================" -ForegroundColor Cyan
Write-Host ""

if ((Test-Path $dllDest) -and (Test-Path $libDest) -and (-not $Force)) {
    Write-Host "libmpv-2.dll and mpv.lib already exist in src-tauri\resources." -ForegroundColor Yellow
    $overwrite = Read-Host "Overwrite? (y/n)"
    if ($overwrite -ne "y") {
        Write-Host "Cancelled." -ForegroundColor Yellow
        exit 0
    }
}

# Pinned mpv-winbuild-cmake release matching Client API 2.7 (mpv v0.42.0-269-gafd386480)
$url = "https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/20261210/mpv-dev-x86_64-20261210-git-afd386480c.7z"
$expectedSha256 = "9f7cb0c52e4e1297aa5ab2e33fe59273b81646a8d93b9361042d8d4c875d3af5"

$workRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("muse-libmpv-" + [System.Guid]::NewGuid().ToString("N"))
$archivePath = Join-Path $workRoot "mpv-dev.7z"
$extractDir = Join-Path $workRoot "extracted"

New-Item -ItemType Directory -Force -Path $workRoot | Out-Null
New-Item -ItemType Directory -Force -Path $extractDir | Out-Null
New-Item -ItemType Directory -Force -Path $resourcesDir | Out-Null

try {
    Write-Host "Downloading libmpv from GitHub..." -ForegroundColor Cyan
    Write-Host "  Source: $url" -ForegroundColor Gray
    & curl.exe -fSL $url -o $archivePath
    if ($LASTEXITCODE -ne 0) {
        throw "curl.exe failed with exit code $LASTEXITCODE"
    }

    Write-Host "Verifying SHA-256 checksum..." -ForegroundColor Cyan
    $actualSha256 = (Get-FileHash -Path $archivePath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actualSha256 -ne $expectedSha256) {
        throw "SHA-256 mismatch! Expected $expectedSha256, got $actualSha256"
    }
    Write-Host "SHA-256 verified: $actualSha256" -ForegroundColor Green

    $sevenZip = $null
    $cmd7z = Get-Command 7z -ErrorAction SilentlyContinue
    if ($cmd7z) {
        $sevenZip = $cmd7z.Source
    } elseif (Test-Path "C:\Program Files\7-Zip\7z.exe") {
        $sevenZip = "C:\Program Files\7-Zip\7z.exe"
    } elseif (Test-Path "C:\Program Files (x86)\7-Zip\7z.exe") {
        $sevenZip = "C:\Program Files (x86)\7-Zip\7z.exe"
    } else {
        throw "7-Zip (7z.exe) is required to extract mpv-dev.7z. Install from https://www.7-zip.org/"
    }

    Write-Host "Extracting archive..." -ForegroundColor Cyan
    & $sevenZip x $archivePath -o"$extractDir" -y | Out-Null
    if ($LASTEXITCODE -ne 0) {
        throw "7-Zip extraction failed with exit code $LASTEXITCODE"
    }

    $dllFound = Get-ChildItem -Path $extractDir -Filter "libmpv-2.dll" -Recurse | Select-Object -First 1
    if ($null -eq $dllFound) {
        throw "libmpv-2.dll not found in extracted archive"
    }
    Copy-Item -Path $dllFound.FullName -Destination $dllDest -Force

    # Build MSVC mpv.lib import library from libmpv-2.dll exports using Visual Studio Build Tools.
    $builtLib = $false
    $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    if (Test-Path $vswhere) {
        $vcInstall = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
        if ($vcInstall) {
            $libExe = Get-ChildItem -Path "$vcInstall\VC\Tools\MSVC" -Recurse -Filter "lib.exe" |
                Where-Object { $_.FullName -match "Hostx64\\x64\\lib\.exe$" } |
                Select-Object -Last 1
            if ($libExe) {
                $msvcBin = $libExe.DirectoryName
                $dumpbinExe = Join-Path $msvcBin "dumpbin.exe"
                $defPath = Join-Path $workRoot "mpv.def"
                $exportsRaw = & $dumpbinExe /exports $dllFound.FullName
                $defLines = New-Object System.Collections.Generic.List[string]
                $defLines.Add("LIBRARY libmpv-2.dll")
                $defLines.Add("EXPORTS")
                foreach ($line in $exportsRaw) {
                    if ($line -match "^\s+\d+\s+[0-9A-Fa-f]+\s+[0-9A-Fa-f]+\s+([A-Za-z_][A-Za-z0-9_]*)\s*$") {
                        $defLines.Add("  " + $Matches[1])
                    }
                }
                [System.IO.File]::WriteAllLines($defPath, $defLines)
                & $libExe.FullName "/nologo" "/def:$defPath" "/out:$libDest" "/machine:x64" | Out-Null
                if (($LASTEXITCODE -eq 0) -and (Test-Path $libDest)) {
                    $builtLib = $true
                }
            }
        }
    }

    if (-not $builtLib) {
        $dllA = Get-ChildItem -Path $extractDir -Filter "libmpv.dll.a" -Recurse | Select-Object -First 1
        if ($null -eq $dllA) {
            throw "Could not generate mpv.lib and libmpv.dll.a was not found"
        }
        Copy-Item -Path $dllA.FullName -Destination $libDest -Force
    }

    Write-Host ""
    Write-Host "Installed successfully:" -ForegroundColor Green
    Write-Host "  DLL: $dllDest ($([math]::Round((Get-Item $dllDest).Length / 1MB, 1)) MB)" -ForegroundColor White
    Write-Host "  LIB: $libDest ($([math]::Round((Get-Item $libDest).Length / 1KB, 1)) KB)" -ForegroundColor White
    Write-Host ""
} finally {
    if (Test-Path $workRoot) {
        Remove-Item -Path $workRoot -Recurse -Force -ErrorAction SilentlyContinue
    }
}
