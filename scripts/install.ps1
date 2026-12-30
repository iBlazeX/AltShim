# AltShim installer — one-liner:
#   irm https://raw.githubusercontent.com/iBlazeX/AltShim/master/scripts/install.ps1 | iex
# or, with options:
#   & ([scriptblock]::Create((irm https://raw.githubusercontent.com/iBlazeX/AltShim/master/scripts/install.ps1))) -Destination <dir> -AddToPath -NonInteractive
#
# Guided (v0.2.1): when run from a console it asks before choosing the
# destination and before touching User PATH. NEVER edits PATH silently —
# a y answer to the AddToPath prompt (or the explicit -AddToPath switch)
# is the one documented, user-initiated exception (spec §6).
param(
    [string]$Destination = "$env:LOCALAPPDATA\Programs\AltShim",
    [string]$Tag,
    [string]$Asset,   # path to a pre-downloaded altshim-<arch>.exe (offline install)
    [switch]$AddToPath,
    [switch]$NonInteractive
)
$ErrorActionPreference = "Stop"

$interactive = -not $NonInteractive -and [Environment]::UserInteractive -and `
    -not [Console]::IsOutputRedirected

# Optional: GITHUB_TOKEN enables installs from private repos (and avoids rate
# limits). Public releases need nothing.
$headers = if ($env:GITHUB_TOKEN) {
    @{ Authorization = "Bearer $env:GITHUB_TOKEN"; Accept = "application/vnd.github+json" }
} else {
    @{ Accept = "application/vnd.github+json" }
}

# --- guided: destination -------------------------------------------------
if ($interactive) {
    Write-Host ""
    Write-Host "AltShim installer" -ForegroundColor Cyan
    $answer = Read-Host "Install location [$Destination] (Enter = keep, or type a path)"
    if ($answer -and $answer.Trim()) { $Destination = $answer.Trim() }
}

$repo = "iBlazeX/AltShim"
$endpoint = if ($Tag) { "releases/tags/$Tag" } else { "releases/latest" }
$rel = Invoke-RestMethod -Headers $headers -Uri "https://api.github.com/repos/$repo/$endpoint"
$arch = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { "arm64" } else { "x64" }
$assetName = "altshim-$arch.exe"
$relAsset = $rel.assets | Where-Object { $_.name -eq $assetName } | Select-Object -First 1
if (-not $relAsset) {
    throw "release $($rel.tag_name) has no $assetName asset — assets: $($rel.assets.name -join ', ')"
}

New-Item -ItemType Directory -Force -Path $Destination | Out-Null
$exe = Join-Path $Destination "altshim.exe"
if ($Asset) {
    Copy-Item $Asset $exe
} else {
    $dlHeaders = if ($env:GITHUB_TOKEN) { @{ Authorization = "token $env:GITHUB_TOKEN" } } else { @{} }
    $ok = $false
    foreach ($i in 1..3) {
        try {
            Invoke-WebRequest -Headers $dlHeaders -Uri $relAsset.browser_download_url -OutFile $exe
            $ok = $true
            break
        } catch {
            Write-Host "download attempt $i failed: $($_.Exception.Message)"
            Start-Sleep -Seconds 2
        }
    }
    if (-not $ok) {
        # curl.exe ships with Windows 10+ and handles flaky links better.
        curl.exe -sSL --retry 5 -H "Authorization: token $env:GITHUB_TOKEN" -o $exe $relAsset.browser_download_url
    }
    if (-not (Test-Path $exe) -or (Get-Item $exe).Length -lt 100KB) {
        throw "failed to download $($relAsset.browser_download_url) — download it manually and pass -Asset <path>"
    }
}
Write-Host "downloaded $($rel.tag_name) $assetName -> $exe"

# --- guided: PATH --------------------------------------------------------
$shimDir = "$env:LOCALAPPDATA\altshim\shims"
$doAddToPath = $AddToPath.IsPresent
if ($interactive -and -not $doAddToPath) {
    $answer = Read-Host "Add the shim directory to your User PATH? [y/N]"
    $doAddToPath = ($answer -match '^[Yy]')
}

# Detects installed tools, writes shims + config (copies of THIS binary),
# prints the PATH snippet if the shim dir is not on PATH.
& $exe scan --apply
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

if ($doAddToPath) {
    $user = [Environment]::GetEnvironmentVariable("Path", "User")
    if (($user -split ";") -notcontains $shimDir) {
        [Environment]::SetEnvironmentVariable("Path", "$user;$shimDir", "User")
        Write-Host "added $shimDir to User PATH (you consented at the prompt / -AddToPath)"
    } else {
        Write-Host "$shimDir already on User PATH"
    }
}

# --- guided: what to do next ----------------------------------------------
# When nothing was shimmed, tell the user WHY per domain and what to install —
# never a wall of skips.
$scanOutput = (& $exe scan) -join "`n"
if ($scanOutput -match "applied 0 shim\(s\)") {
    $js  = @("bun", "pnpm", "yarn") | Where-Object { Get-Command $_ -ErrorAction SilentlyContinue }
    $py  = @("uv")                  | Where-Object { Get-Command $_ -ErrorAction SilentlyContinue }
    $wsl = (& wsl.exe --list --quiet 2>$null) -match "\S"
    Write-Host ""
    Write-Host "Nothing was shimmed — what altshim found and what to do next:" -ForegroundColor Yellow
    if (-not $js) {
        Write-Host "  js:     no npm/pnpm/yarn alternative installed. Install bun (https://bun.sh),"
        Write-Host "          then re-run: altshim scan --apply"
    }
    if (-not $py) {
        Write-Host "  python: no uv installed. Install uv (https://docs.astral.sh/uv/),"
        Write-Host "          then re-run: altshim scan --apply"
    }
    if (-not $wsl) {
        Write-Host "  wsl:    no WSL distro detected (or enable the domain: altshim scan --domain wsl)"
    }
    if ($scanOutput -match "conflict") {
        Write-Host "  note:   tools already installed natively were left alone (conflicts)."
    }
}

Write-Host ""
Write-Host "altshim $($rel.tag_name) ($arch) installed." -ForegroundColor Green
Write-Host "shims live in $shimDir; check anytime: altshim status"
