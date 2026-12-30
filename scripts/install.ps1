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
    [switch]$AddToPath
)
$ErrorActionPreference = "Stop"

$repo = "iBlazeX/AltShim"
$rel = Invoke-RestMethod "https://api.github.com/repos/$repo/releases/latest"
$arch = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { "arm64" } else { "x64" }
$assetName = "altshim-$arch.exe"
$asset = $rel.assets | Where-Object { $_.name -eq $assetName } | Select-Object -First 1
if (-not $asset) {
    throw "release $($rel.tag_name) has no $assetName asset — assets: $($rel.assets.name -join ', ')"
}

New-Item -ItemType Directory -Force -Path $Destination | Out-Null
$exe = Join-Path $Destination "altshim.exe"
Invoke-WebRequest $asset.browser_download_url -OutFile $exe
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
