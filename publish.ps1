<#
.SYNOPSIS
    Builds and publishes a new WinDock GitHub Release for automatic updates.

.DESCRIPTION
    Bumps Cargo.toml version, builds a single-file release windock.exe,
    generates SHA256SUMS.txt, creates a signed/annotated git tag, pushes to
    GitHub, and attaches windock.exe + SHA256SUMS.txt to a GitHub Release.
    Every WinDock installation automatically detects and installs the update.

.EXAMPLE
    .\publish.ps1 1.0.1 "Faster alt-tab previews and smoother animations"

.EXAMPLE
    .\publish.ps1 -Version 1.0.1 -Notes "Bug fixes" -DryRun
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true, Position = 0)]
    [ValidatePattern('^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$')]
    [string]$Version,

    [Parameter(Position = 1)]
    [string]$Notes = "",

    [switch]$IncludeDirty,
    [switch]$DryRun
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $RepoRoot

# Ensure cargo is on PATH if installed in default user profile location
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    $defaultCargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
    if (Test-Path $defaultCargoBin) {
        $env:PATH = "$defaultCargoBin;$env:PATH"
    }
}

foreach ($tool in @("cargo", "git")) {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) {
        throw "Required tool '$tool' was not found on PATH."
    }
}

if (-not $DryRun) {
    if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
        throw "GitHub CLI ('gh') was not found on PATH. Install it from https://cli.github.com/ or push a tag to let GitHub Actions publish."
    }
}

$cargoTomlPath = Join-Path $RepoRoot "Cargo.toml"
if (-not (Test-Path $cargoTomlPath)) {
    throw "Cargo.toml not found in $RepoRoot"
}

$tag = "v$Version"

# Helper to run native commands safely under PowerShell 5.1 (which treats stderr as error when ErrorActionPreference=Stop)
function Invoke-Native {
    param(
        [Parameter(Mandatory = $true)][string]$Exe,
        [string[]]$Arguments = @(),
        [switch]$AllowFailure
    )
    $prevPref = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    try {
        & $Exe @Arguments
        $code = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $prevPref
    }
    if (-not $AllowFailure -and $code -ne 0) {
        throw "Command failed (exit $code): $Exe $($Arguments -join ' ')"
    }
    return $code
}

# Pre-flight git checks
if (-not $DryRun) {
    $dirty = (& git status --porcelain)
    if ($dirty -and -not $IncludeDirty) {
        Write-Host "Uncommitted changes detected:" -ForegroundColor Yellow
        $dirty | ForEach-Object { Write-Host "  $_" }
        throw "Commit your changes before publishing, or re-run with -IncludeDirty."
    }

    $tagExists = (Invoke-Native -Exe "git" -Arguments @("rev-parse", "-q", "--verify", "refs/tags/$tag") -AllowFailure) -eq 0
    if ($tagExists) {
        throw "Git tag '$tag' already exists locally. Pick a higher version number."
    }

    $hasOrigin = (Invoke-Native -Exe "git" -Arguments @("remote", "get-url", "origin") -AllowFailure) -eq 0
    if (-not $hasOrigin) {
        throw "No git 'origin' remote configured. Add your GitHub remote first."
    }

    Invoke-Native -Exe "gh" -Arguments @("auth", "status") | Out-Null
}

# Bump [package] version in Cargo.toml
Write-Host "[1/5] Setting Cargo.toml version to $Version..." -ForegroundColor Cyan
$tomlText = Get-Content -Path $cargoTomlPath -Raw -Encoding UTF8
$updatedToml = [regex]::Replace(
    $tomlText,
    '(?m)(^\[package\][\s\S]*?^version\s*=\s*")([^"]+)(")',
    ('${1}' + $Version + '${3}'),
    1
)
if ($updatedToml -eq $tomlText -and ($tomlText -notmatch ("(?m)^version\s*=\s*`"$([regex]::Escape($Version))`""))) {
    throw "Could not update [package] version in Cargo.toml."
}
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllText($cargoTomlPath, $updatedToml, $utf8NoBom)

# Build single-file release executable
Write-Host "[2/5] Building release windock.exe..." -ForegroundColor Cyan
Invoke-Native -Exe "cargo" -Arguments @("build", "--release") | Out-Null

$exePath = Join-Path $RepoRoot "target\release\windock.exe"
if (-not (Test-Path $exePath)) {
    throw "Expected release binary not found at $exePath"
}

# Package dist/windock.exe + SHA256SUMS.txt
Write-Host "[3/5] Generating SHA256SUMS.txt..." -ForegroundColor Cyan
$distDir = Join-Path $RepoRoot "dist"
New-Item -ItemType Directory -Force -Path $distDir | Out-Null
$distExe = Join-Path $distDir "windock.exe"
Copy-Item -Path $exePath -Destination $distExe -Force

$sha256 = (Get-FileHash -Algorithm SHA256 -Path $distExe).Hash.ToLowerInvariant()
$sumsPath = Join-Path $distDir "SHA256SUMS.txt"
[System.IO.File]::WriteAllText($sumsPath, "$sha256  windock.exe`n", $utf8NoBom)

$sizeMb = [math]::Round((Get-Item $distExe).Length / 1MB, 2)
Write-Host "  Artifact : $distExe ($sizeMb MB)" -ForegroundColor Green
Write-Host "  SHA-256  : $sha256" -ForegroundColor Green

if ($DryRun) {
    Write-Host "[DryRun] Skipping git commit, tag, push, and GitHub Release creation." -ForegroundColor Yellow
    exit 0
}

# Commit, tag, and push
Write-Host "[4/5] Committing and pushing $tag..." -ForegroundColor Cyan
if ($IncludeDirty) {
    Invoke-Native -Exe "git" -Arguments @("add", "-A") | Out-Null
} else {
    Invoke-Native -Exe "git" -Arguments @("add", "Cargo.toml", "Cargo.lock") | Out-Null
}

$staged = (& git diff --cached --name-only)
if ($staged) {
    Invoke-Native -Exe "git" -Arguments @("commit", "-m", "Release $tag") | Out-Null
}

Invoke-Native -Exe "git" -Arguments @("tag", "-a", $tag, "-m", "WinDock $tag") | Out-Null
Invoke-Native -Exe "git" -Arguments @("push", "origin", "HEAD") | Out-Null
Invoke-Native -Exe "git" -Arguments @("push", "origin", $tag) | Out-Null

# Publish GitHub Release
Write-Host "[5/5] Creating GitHub Release $tag..." -ForegroundColor Cyan
$ghArgs = @("release", "create", $tag, $distExe, $sumsPath, "--title", "WinDock $tag")
if ([string]::IsNullOrWhiteSpace($Notes)) {
    $ghArgs += "--generate-notes"
} else {
    $ghArgs += @("--notes", $Notes)
}
Invoke-Native -Exe "gh" -Arguments $ghArgs | Out-Null

Write-Host ""
Write-Host "Published WinDock $tag! Users running WinDock will automatically see the update." -ForegroundColor Green
