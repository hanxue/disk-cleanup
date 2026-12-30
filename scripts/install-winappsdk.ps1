# install-winappsdk.ps1 — install Windows App SDK 2.6.4 runtime (+ optional build-time NuGet).
#
# WHY OWNER-RUN: installing the WinAppSDK runtime is a SYSTEM-level write (framework packages
# under C:\Program Files + registration) and needs an ELEVATED shell. The IDE sandbox confines
# the agent to the project dir, so the agent cannot perform this step — you run it once:
#
#   (elevated pwsh)  pwsh -NoProfile -File scripts/install-winappsdk.ps1
#   (elevated pwsh)  pwsh -NoProfile -File scripts/install-winappsdk.ps1 -FetchSdkNuGet
#
# WHY NOT WINGET: winget only carries Microsoft.WindowsAppRuntime.1.x (max 1.8). The 2.x line
# (2.6.4) is NOT in winget — it ships via the aka.ms runtime installer and the
# Microsoft.WindowsAppSDK NuGet package. Verified 2026-12-30.
#
# Version pinned: 2.6.4 (stable, released 2026-10-27). Framework: windows-reactor 0.101.0 (ADR-0006).
[CmdletBinding()]
param(
    # Also pre-fetch the build-time SDK NuGet (Microsoft.WindowsAppSDK 2.6.4) to the cache dir.
    # Only needed once the reactor crate exists; it is large (~hundreds of MB) — see disk guard.
    [switch]$FetchSdkNuGet,
    [string]$CacheDir = 'D:\cache\winappsdk',
    [string]$NugetDir  = 'D:\cache\nuget',
    [int]$MinFreeGB     = 3
)
$ErrorActionPreference = 'Stop'
$version = '2.6.4'
$installerUrl = "https://aka.ms/windowsappsdk/2.6/$version/windowsappruntimeinstall-x64.exe"

# --- 0. elevation check (runtime install needs admin) ---
$isAdmin = ([Security.Principal.WindowsPrincipal] [Security.Principal.WindowsIdentity]::GetCurrent()
           ).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Warning "Not elevated. The runtime install will likely fail. Re-run from an ADMIN pwsh."
}

# --- 1. disk guard (D: is space-critical) ---
$freeGB = [math]::Round((Get-PSDrive D).Free / 1GB, 2)
Write-Host "D: free = $freeGB GB (guard: >= $MinFreeGB GB)"
if ($FetchSdkNuGet -and $freeGB -lt $MinFreeGB) {
    throw "Refusing -FetchSdkNuGet: only $freeGB GB free on D:. Free space or set -NugetDir elsewhere."
}

New-Item -ItemType Directory -Force -Path $CacheDir | Out-Null

# --- 2. download + run the 2.6.4 runtime installer (installs Framework/Main/Singleton/DDLM) ---
$exe = Join-Path $CacheDir "windowsappruntimeinstall-$version-x64.exe"
Write-Host "Downloading runtime installer -> $exe"
Invoke-WebRequest -Uri $installerUrl -OutFile $exe
Write-Host "Installing WinAppSDK $version runtime (this registers system framework packages)..."
& $exe
$code = $LASTEXITCODE
Write-Host "Installer exit code: $code"
if ($code -ne 0) { throw "Runtime installer failed with exit code $code" }

# --- 3. verify the runtime registered ---
$pkgs = Get-AppxPackage -Name 'Microsoft.WindowsAppRuntime*' -ErrorAction SilentlyContinue |
        Select-Object Name, Version
if ($pkgs) { $pkgs | Format-Table -AutoSize | Out-String | Write-Host }
else { Write-Warning "No Microsoft.WindowsAppRuntime* Appx packages found — check the installer output." }

# --- 4. optional: pre-fetch the build-time SDK NuGet (version-exact, for the reactor crate) ---
if ($FetchSdkNuGet) {
    New-Item -ItemType Directory -Force -Path $NugetDir | Out-Null
    $nupkg = Join-Path $NugetDir "microsoft.windowsappsdk.$version.nupkg"
    $flat = "https://api.nuget.org/v3-flatcontainer/microsoft.windowsappsdk/$version/microsoft.windowsappsdk.$version.nupkg"
    Write-Host "Downloading SDK NuGet -> $nupkg"
    Write-Host "(China network: if nuget.org is slow, configure a mirror in dotnet's NuGet.config.)"
    Invoke-WebRequest -Uri $flat -OutFile $nupkg
    Write-Host ("Downloaded {0:N1} MB" -f ((Get-Item $nupkg).Length / 1MB))
}

Write-Host ""
Write-Host "WinAppSDK $version runtime installed. Next: scaffold the windows-reactor 0.101.0 crate"
Write-Host "(see docs/UI-REACTOR.md). Build-time SDK libs are restored from Microsoft.WindowsAppSDK"
Write-Host "$version NuGet when the reactor crate builds — re-run with -FetchSdkNuGet to pre-stage."
