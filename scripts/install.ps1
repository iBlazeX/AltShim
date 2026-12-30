# AltShim installer — one-liner:
#   irm https://raw.githubusercontent.com/iBlazeX/AltShim/master/scripts/install.ps1 | iex
# or, with options:
#   & ([scriptblock]::Create((irm https://raw.githubusercontent.com/iBlazeX/AltShim/master/scripts/install.ps1))) -Destination <dir> -AddToPath
#
# NEVER edits PATH silently: `altshim scan --apply` prints the PATH snippet
# (spec §6). Only the explicit -AddToPath switch touches User PATH — the one
# documented, user-initiated exception.
param(
    [string]$Destination = "$env:LOCALAPPDATA\Programs\AltShim",
    [string]$Tag,
    [string]$Asset,   # path to a pre-downloaded altshim-<arch>.exe (offline install)
    [switch]$AddToPath
)
$ErrorActionPreference = "Stop"

# Optional: GITHUB_TOKEN enables installs from private repos (and avoids rate
# limits). Public releases need nothing.
$headers = if ($env:GITHUB_TOKEN) {
    @{ Authorization = "Bearer $env:GITHUB_TOKEN"; Accept = "application/vnd.github+json" }
} else {
    @{ Accept = "application/vnd.github+json" }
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

# Detects installed tools, writes shims + config (copies of THIS binary),
# prints the PATH snippet if the shim dir is not on PATH.
& $exe scan --apply
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

if ($AddToPath) {
    $shimDir = "$env:LOCALAPPDATA\altshim\shims"
    $user = [Environment]::GetEnvironmentVariable("Path", "User")
    if (($user -split ";") -notcontains $shimDir) {
        [Environment]::SetEnvironmentVariable("Path", "$user;$shimDir", "User")
        Write-Host "added $shimDir to User PATH (explicit -AddToPath)"
    } else {
        Write-Host "$shimDir already on User PATH"
    }
}
Write-Host "altshim $($rel.tag_name) ($arch) installed."
Write-Host "shims live in $env:LOCALAPPDATA\altshim\shims; status: altshim status"
