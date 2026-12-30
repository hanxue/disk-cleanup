# free-d-cache.ps1 — owner-approved cache reclamation (2026-12-30).
# The IDE sandbox cannot delete outside the project dir, so the OWNER runs this once:
#   pwsh -NoProfile -File scripts/free-d-cache.ps1
#
# Approved actions (owner chose A + C):
#   A. Delete D:\cache\msvc-kit\downloads (~0.5 GB) — SDK installer payloads already
#      extracted to D:\cache\msvc-kit; only needed again if the SDK is reinstalled.
#   C. Cap sccache at 2 GB (was 4 GB). sccache evicts LRU entries on subsequent builds;
#      no age-based purge exists. Also set as user env var so non-cargo builds honor it.
$ErrorActionPreference = 'Stop'

$dl = 'D:\cache\msvc-kit\downloads'
if (Test-Path $dl) {
    $sz = (Get-ChildItem $dl -Recurse -File | Measure-Object Length -Sum).Sum / 1GB
    Remove-Item $dl -Recurse -Force
    Write-Host ("Deleted {0} ({1:N2} GB)" -f $dl, $sz)
} else {
    Write-Host "$dl already gone"
}

[Environment]::SetEnvironmentVariable('SCCACHE_CACHE_SIZE', '2G', 'User')
Write-Host 'Set user env SCCACHE_CACHE_SIZE=2G'

# Restart the sccache server so it picks up the new cap (auto-restarts on next build).
$sccache = Get-Command sccache -ErrorAction SilentlyContinue
if ($sccache) { & $sccache.Source --stop-server | Out-Null; Write-Host 'sccache server stopped (restarts on next build)' }

Get-PSDrive D | ForEach-Object { 'D: free now: {0:N2} GB' -f ($_.Free / 1GB) }