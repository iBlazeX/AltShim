# AltShim bootstrap -- one-liner:
#   irm https://raw.githubusercontent.com/iBlazeX/AltShim/master/scripts/install.ps1 | iex
#
# v0.4: first run installs altshim (asks yes / no / custom path), later runs
# check for updates, then both paths launch the altshim manager directly.
# Single folder: altshim.exe, the shims, and the config all live together.
param(
    [string]$Destination = "$env:LOCALAPPDATA\AltShim",
    [string]$Tag,
    [string]$Asset,   # path to a pre-downloaded altshim-<arch>.exe (offline install)
    [switch]$AddToPath,
    [switch]$NonInteractive
)
$ErrorActionPreference = "Stop"

function Add-ShimDirToPath {
    $user = [Environment]::GetEnvironmentVariable("Path", "User")
    if (($user -split ";") -notcontains $Destination) {
        [Environment]::SetEnvironmentVariable("Path", "$user;$Destination", "User")
        Write-Host "added $Destination to User PATH" -ForegroundColor Green
    } else {
        Write-Host "$Destination already on User PATH"
    }
}


$interactive = -not $NonInteractive -and [Environment]::UserInteractive -and `
    -not [Console]::IsOutputRedirected
$headers = if ($env:GITHUB_TOKEN) {
    @{ Authorization = "Bearer $env:GITHUB_TOKEN"; Accept = "application/vnd.github+json" }
} else {
    @{ Accept = "application/vnd.github+json" }
}

function Get-LatestTag {
    $endpoint = if ($Tag) { "releases/tags/$Tag" } else { "releases/latest" }
    (Invoke-RestMethod -Headers $headers -Uri "https://api.github.com/repos/iBlazeX/AltShim/$endpoint").tag_name
}

function Compare-Versions([string]$a, [string]$b) {
    # returns $true when $a is newer than $b
    $pa = ($a -replace '^v', '').Split('.') | ForEach-Object { [int]($_ -replace '\D', '') }
    $pb = ($b -replace '^v', '').Split('.') | ForEach-Object { [int]($_ -replace '\D', '') }
    for ($i = 0; $i -lt 3; $i++) {
        $x = if ($i -lt $pa.Count) { $pa[$i] } else { 0 }
        $y = if ($i -lt $pb.Count) { $pb[$i] } else { 0 }
        if ($x -ne $y) { return $x -gt $y }
    }
    return $false
}

function Download-Exe([string]$tag, [string]$into) {
    $rel = Invoke-RestMethod -Headers $headers -Uri "https://api.github.com/repos/iBlazeX/AltShim/releases/tags/$tag"
    $arch = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { "arm64" } else { "x64" }
    $assetName = "altshim-$arch.exe"
    $relAsset = $rel.assets | Where-Object { $_.name -eq $assetName } | Select-Object -First 1
    if (-not $relAsset) {
        throw "release $tag has no $assetName asset -- assets: $($rel.assets.name -join ', ')"
    }
    New-Item -ItemType Directory -Force -Path $into | Out-Null
    $target = Join-Path $into "altshim.exe"
    if ($Asset) {
        Copy-Item $Asset $target
    } else {
        $dlHeaders = if ($env:GITHUB_TOKEN) { @{ Authorization = "token $env:GITHUB_TOKEN" } } else { @{} }
        $ok = $false
        foreach ($i in 1..3) {
            try {
                Invoke-WebRequest -Headers $dlHeaders -Uri $relAsset.browser_download_url -OutFile $target
                $ok = $true
                break
            } catch {
                Write-Host "download attempt $i failed: $($_.Exception.Message)"
                Start-Sleep -Seconds 2
            }
        }
        if (-not $ok) {
            curl.exe -sSL --retry 5 -H "Authorization: token $env:GITHUB_TOKEN" -o $target $relAsset.browser_download_url
        }
        if (-not (Test-Path $target) -or (Get-Item $target).Length -lt 100KB) {
            throw "failed to download $($relAsset.browser_download_url) -- download it manually and pass -Asset <path>"
        }
    }
    Write-Host "downloaded $tag $assetName -> $target" -ForegroundColor Green
    return $target
}

$exe = Join-Path $Destination "altshim.exe"

if (Test-Path $exe) {
    # ---- existing install: update check, then manager ----
    $installed = (& $exe --version) -replace '^altshim\s*', ''
    $latest = Get-LatestTag
    if (Compare-Versions $latest $installed) {
        Write-Host "update available: $latest (installed $installed)" -ForegroundColor Yellow
        $ans = if ($interactive) { Read-Host "Update now? [Y/n]" } else { "y" }
        if ($ans -notmatch '^[Nn]') {
            Download-Exe $latest $Destination | Out-Null
        }
    }
}
elseif ($interactive) {
    # ---- first run: install? ----
    Write-Host ""
    Write-Host "Welcome to AltShim" -ForegroundColor Cyan
    Write-Host "It puts tiny shims on your PATH so commands like npm can run a faster tool you already have (e.g. bun)."
    $ans = Read-Host "Install AltShim to [$Destination]? [Y/n] (or type a different folder)"
    if ($ans -match '^[Nn]$') {
        Write-Host "cancelled."
        return
    }
    if ($ans.Trim() -and -not ($ans -match '^[Yy]')) { $Destination = $ans.Trim() }
    $tag = Get-LatestTag
    Download-Exe $tag $Destination | Out-Null
    $pAns = Read-Host "Add AltShim to your User PATH (so altshim and the shims work everywhere)? [Y/n]"
    if ($pAns -notmatch '^[Nn]') {
        $user = [Environment]::GetEnvironmentVariable("Path", "User")
        if (($user -split ";") -notcontains $Destination) {
            [Environment]::SetEnvironmentVariable("Path", "$user;$Destination", "User")
            Write-Host "added $Destination to User PATH" -ForegroundColor Green
        } else {
            Write-Host "$Destination already on User PATH"
        }
    }
}
else {
    # ---- non-interactive first run: install straight away ----
    $tag = Get-LatestTag
    Download-Exe $tag $Destination | Out-Null
    if ($AddToPath) {
        $user = [Environment]::GetEnvironmentVariable("Path", "User")
        if (($user -split ";") -notcontains $Destination) {
            [Environment]::SetEnvironmentVariable("Path", "$user;$Destination", "User")
            Write-Host "added $Destination to User PATH" -ForegroundColor Green
        }
    }
}

# ---- launch the manager (it lives in the exe now) ----
& $exe
