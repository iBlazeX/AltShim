# AltShim bootstrap / manager -- one-liner:
#   irm https://raw.githubusercontent.com/iBlazeX/AltShim/master/scripts/install.ps1 | iex
#
# v0.3: this script is a thin bootstrap. It gets altshim.exe onto the machine
# and then hands over to `altshim` itself, which runs the interactive manager
# (guided mapping, PATH, status, uninstall). Automation switches preserved:
#   & ([scriptblock]::Create((irm .../install.ps1))) -NonInteractive [-AddToPath] [-Destination <dir>] [-Tag <tag>] [-Asset <path>]
param(
    [string]$Destination = "$env:LOCALAPPDATA\Programs\AltShim",
    [string]$Tag,
    [string]$Asset,   # path to a pre-downloaded altshim-<arch>.exe (offline install)
    [switch]$AddToPath,
    [switch]$NonInteractive
)
$ErrorActionPreference = "Stop"
$script:ShimDir = "$env:LOCALAPPDATA\altshim\shims"
$script:ConfigDir = "$env:LOCALAPPDATA\altshim"

$interactive = -not $NonInteractive -and [Environment]::UserInteractive -and `
    -not [Console]::IsOutputRedirected

$headers = if ($env:GITHUB_TOKEN) {
    @{ Authorization = "Bearer $env:GITHUB_TOKEN"; Accept = "application/vnd.github+json" }
} else {
    @{ Accept = "application/vnd.github+json" }
}

function Install-Exe {
    $endpoint = if ($Tag) { "releases/tags/$Tag" } else { "releases/latest" }
    $rel = Invoke-RestMethod -Headers $headers -Uri "https://api.github.com/repos/iBlazeX/AltShim/$endpoint"
    $arch = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { "arm64" } else { "x64" }
    $assetName = "altshim-$arch.exe"
    $relAsset = $rel.assets | Where-Object { $_.name -eq $assetName } | Select-Object -First 1
    if (-not $relAsset) {
        throw "release $($rel.tag_name) has no $assetName asset -- assets: $($rel.assets.name -join ', ')"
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
            curl.exe -sSL --retry 5 -H "Authorization: token $env:GITHUB_TOKEN" -o $exe $relAsset.browser_download_url
        }
        if (-not (Test-Path $exe) -or (Get-Item $exe).Length -lt 100KB) {
            throw "failed to download $($relAsset.browser_download_url) -- download it manually and pass -Asset <path>"
        }
    }
    Write-Host "downloaded $($rel.tag_name) $assetName -> $exe"
    return $exe
}

function Add-ShimDirToPath {
    $user = [Environment]::GetEnvironmentVariable("Path", "User")
    if (($user -split ";") -notcontains $script:ShimDir) {
        [Environment]::SetEnvironmentVariable("Path", "$user;$script:ShimDir", "User")
        Write-Host "added $script:ShimDir to User PATH" -ForegroundColor Green
    } else {
        Write-Host "$script:ShimDir already on User PATH"
    }
}

function Do-Uninstall {
    Write-Host "This removes altshim shims, config, and the exe at $Destination" -ForegroundColor Yellow
    $answer = Read-Host "Type 'yes' to confirm"
    if ($answer -eq "yes") {
        if (Test-Path $script:ShimDir) { Remove-Item -Recurse -Force $script:ShimDir }
        if (Test-Path $script:ConfigDir) { Remove-Item -Recurse -Force $script:ConfigDir }
        if (Test-Path $Destination) { Remove-Item -Recurse -Force $Destination }
        Write-Host "altshim removed." -ForegroundColor Green
    } else {
        Write-Host "cancelled."
    }
}

# --- automation path -------------------------------------------------------
if (-not $interactive) {
    $exe = Install-Exe
    & $exe scan --apply
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    if ($AddToPath) { Add-ShimDirToPath }
    Write-Host "altshim installed (non-interactive). shims: $script:ShimDir -- status: altshim status"
    return
}

# --- menu -------------------------------------------------------------------
if ($AddToPath) { Add-ShimDirToPath }
while ($true) {
    Write-Host ""
    Write-Host "=============== AltShim bootstrap ===============" -ForegroundColor Cyan
    Write-Host " destination : $Destination"
    Write-Host " shims       : $script:ShimDir"
    Write-Host "=================================================" -ForegroundColor Cyan
    Write-Host " [1] Install / update + open the AltShim manager (default)"
    Write-Host " [2] Uninstall (shims + config + exe)"
    Write-Host " [3] Exit"
    $choice = Read-Host "Choose an option [1]"
    if (-not $choice) { $choice = "1" }
    switch ($choice) {
        "1" {
            $exe = Install-Exe
            # hand over to the exe's own interactive manager
            & $exe
        }
        "2" { Do-Uninstall }
        "3" { return }
        default { Write-Host "unknown option: $choice" -ForegroundColor Red }
    }
}
