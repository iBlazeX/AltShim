# AltShim installer / manager -- one-liner:
#   irm https://raw.githubusercontent.com/iBlazeX/AltShim/master/scripts/install.ps1 | iex
#
# MAS-style guided menu (v0.2.2). Automation switches preserved:
#   & ([scriptblock]::Create((irm .../install.ps1))) -NonInteractive [-AddToPath] [-Destination <dir>] [-Tag <tag>] [-Asset <path>]
#
# PATH rule (spec sec. 6): the menu's PATH action and the install-flow prompt are
# explicit, user-initiated consent -- the only paths that touch User PATH.
param(
    [string]$Destination = "$env:LOCALAPPDATA\Programs\AltShim",
    [string]$Tag,
    [string]$Asset,   # path to a pre-downloaded altshim-<arch>.exe (offline install)
    [switch]$AddToPath,
    [switch]$NonInteractive,
    [switch]$Full     # show the complete scan report (default: concise)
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

function Get-LatestRelease {
    $endpoint = if ($Tag) { "releases/tags/$Tag" } else { "releases/latest" }
    Invoke-RestMethod -Headers $headers -Uri "https://api.github.com/repos/iBlazeX/AltShim/$endpoint"
}

function Install-Exe {
    $rel = Get-LatestRelease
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
            # curl.exe ships with Windows 10+ and handles flaky links better.
            curl.exe -sSL --retry 5 -H "Authorization: token $env:GITHUB_TOKEN" -o $exe $relAsset.browser_download_url
        }
        if (-not (Test-Path $exe) -or (Get-Item $exe).Length -lt 100KB) {
            throw "failed to download $($relAsset.browser_download_url) -- download it manually and pass -Asset <path>"
        }
    }
    Write-Host "downloaded $($rel.tag_name) $assetName -> $exe"
    $script:RelTag = $rel.tag_name
    $script:Arch = $arch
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

function Show-NextSteps {
    # Called when scan applied 0 shims: per-domain guidance, not a skip wall.
    $scanOutput = (& (Join-Path $Destination "altshim.exe") scan) -join "`n"
    $js  = @("bun", "pnpm", "yarn") | Where-Object { Get-Command $_ -ErrorAction SilentlyContinue }
    $py  = @("uv")                  | Where-Object { Get-Command $_ -ErrorAction SilentlyContinue }
    $wsl = (& wsl.exe --list --quiet 2>$null) -match "\S"
    Write-Host ""
    Write-Host "Nothing was shimmed yet -- what altshim found and what to do next:" -ForegroundColor Yellow
    if (-not $js) {
        Write-Host "  js:     no npm/pnpm/yarn alternative installed. Install bun (https://bun.sh),"
        Write-Host "          then run menu option [1] again."
    }
    if (-not $py) {
        Write-Host "  python: no uv installed. Install uv (https://docs.astral.sh/uv/),"
        Write-Host "          then run menu option [1] again."
    }
    if (-not $wsl) {
        Write-Host "  wsl:    no WSL distro detected (or enable via menu option [3])"
    }
    if ($scanOutput -match "conflict") {
        Write-Host "  note:   tools already installed natively were left alone (conflicts)."
    }
}

function Do-Install {
    $exe = Install-Exe
    $scanOut = (& $exe scan --apply 2>&1) | ForEach-Object { "$_" }
    if ($LASTEXITCODE -ne 0) { $scanOut | ForEach-Object { Write-Host $_ }; exit $LASTEXITCODE }
    # v0.2.3: concise by default — route lines + results only; -Full shows
    # the complete scan report.
    if ($Full) {
        $scanOut | ForEach-Object { Write-Host $_ }
    } else {
        $arrow = [string][char]0x2192  # the route arrow in scan output
        $scanOut | Where-Object { $_ -match "applied|removed:|left disabled|$arrow" } | ForEach-Object { Write-Host $_ }
    }
    # v0.2.2: PATH defaults to YES -- an Enter at this prompt is explicit,
    # user-initiated consent (the spec's one documented exception).
    if ($interactive) {
        $answer = "y"
        if (-not $AddToPath) {
            $answer = Read-Host "Add the shim directory to your User PATH? [Y/n]"
        }
        if ($answer -notmatch '^[Nn]') { Add-ShimDirToPath }
    } elseif ($AddToPath) {
        Add-ShimDirToPath
    }
    $scanOutput = (& $exe scan) -join "`n"
    if ($scanOutput -match "applied 0 shim\(s\)") { Show-NextSteps }
    Write-Host ""
    Write-Host "altshim $($script:RelTag) ($($script:Arch)) installed." -ForegroundColor Green
    Write-Host "shims live in $script:ShimDir; check anytime: altshim status"
}

function Do-Uninstall {
    if (Test-Path $script:ConfigDir) {
        Write-Host "This removes ALL altshim shims, $script:ShimDir and $script:ConfigDir" -ForegroundColor Yellow
        $answer = Read-Host "Type 'yes' to confirm"
        if ($answer -eq "yes") {
            if (Test-Path $script:ShimDir) { Remove-Item -Recurse -Force $script:ShimDir }
            Remove-Item -Recurse -Force $script:ConfigDir
            Write-Host "altshim shims + config removed. The exe at $Destination\altshim.exe was left in place."
        } else {
            Write-Host "cancelled."
        }
    } else {
        Write-Host "nothing to remove ($script:ConfigDir not found)."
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

# --- MAS-style menu --------------------------------------------------------
if ($AddToPath) { Add-ShimDirToPath }
while ($true) {
    Write-Host ""
    Write-Host "=============== AltShim manager ===============" -ForegroundColor Cyan
    Write-Host " destination : $Destination"
    Write-Host " shims       : $script:ShimDir"
    Write-Host "===============================================" -ForegroundColor Cyan
    Write-Host " [1] Install / update + apply shims      (default)"
    Write-Host " [2] Scan (dry run - show what would be shimmed)"
    Write-Host " [3] Add shim dir to User PATH"
    Write-Host " [4] Enable WSL domain and apply         (shim linux tools)"
    Write-Host " [5] Status"
    Write-Host " [6] Uninstall shims + config"
    Write-Host " [7] Exit"
    $choice = Read-Host "Choose an option [1]"
    if (-not $choice) { $choice = "1" }
    switch ($choice) {
        "1" { Do-Install }
        "2" {
            $exe = Join-Path $Destination "altshim.exe"
            if (Test-Path $exe) { & $exe scan } else { Write-Host "altshim.exe not found -- run option [1] first." -ForegroundColor Red }
        }
        "3" { Add-ShimDirToPath }
        "4" {
            $exe = Join-Path $Destination "altshim.exe"
            if (-not (Test-Path $exe)) {
                Write-Host "altshim.exe not found -- run option [1] first." -ForegroundColor Red
            } else {
                & $exe scan --domain wsl --apply
            }
        }
        "5" {
            $exe = Join-Path $Destination "altshim.exe"
            if (Test-Path $exe) { & $exe status } else { Write-Host "altshim.exe not found -- run option [1] first." -ForegroundColor Red }
        }
        "6" { Do-Uninstall }
        "7" { return }
        default { Write-Host "unknown option: $choice" -ForegroundColor Red }
    }
}
