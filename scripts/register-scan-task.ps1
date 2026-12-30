# register-scan-task.ps1 — interim scheduler (ADR-0002).
# Registers a Windows Task Scheduler job that runs a periodic scan + report.
# The in-app scheduler arrives with the tray/UI phase; this is the interim.
#
# Usage (normal user; task runs as current user, non-elevated => walk mode):
#   pwsh -File scripts/register-scan-task.ps1                 # weekly, C+D walk
#   pwsh -File scripts/register-scan-task.ps1 -Daily -Hour 9
#   pwsh -File scripts/register-scan-task.ps1 -Unregister
#
# NOTE: registers a task (system state change outside project dir) — owner-approved
# interim design per ADR-0002. Run it only when the owner asks for periodic scans.
param(
    [switch]$Daily,
    [int]$Hour = 3,
    [string]$Drives = 'CD',
    [string]$Mode = 'auto',
    [switch]$Unregister
)
$ErrorActionPreference = 'Stop'
$taskName = 'DiskCleanupAdvisor-Scan'

if ($Unregister) {
    Unregister-ScheduledTask -TaskName $taskName -Confirm:$false
    Write-Host "Removed task $taskName"
    return
}

$root = Split-Path -Parent $PSScriptRoot
$dc = Join-Path $root 'target\debug\dc.exe'
if (-not (Test-Path $dc)) {
    # CARGO_TARGET_DIR is on D:\cache for this machine
    $dc = 'D:\cache\cargo-target\disk-cleanup\debug\dc.exe'
}
if (-not (Test-Path $dc)) { throw "dc.exe not found — build first: pwsh -File scripts/build.ps1 build" }

$action = New-ScheduledTaskAction -Execute $dc `
    -Argument "scan --mode $Mode --drive $Drives --db `"$root\data\scans.db`"" `
    -WorkingDirectory $root
$trigger = if ($Daily) {
    New-ScheduledTaskTrigger -Daily -At ([datetime]::Today.AddHours($Hour))
} else {
    New-ScheduledTaskTrigger -Weekly -DaysOfWeek Sunday -At ([datetime]::Today.AddHours($Hour))
}
$settings = New-ScheduledTaskSettingsSet -StartWhenAvailable -ExecutionTimeLimit (New-TimeSpan -Hours 2)

Register-ScheduledTask -TaskName $taskName -Action $action -Trigger $trigger -Settings $settings `
    -Description 'disk-cleanup advisor: periodic read-only scan (never deletes files)' | Out-Null
Write-Host "Registered $taskName ($(if ($Daily) {'daily' } else { 'weekly Sunday' }) at ${Hour}:00, drives $Drives, mode $Mode)"
Write-Host 'Reports: run `dc report` after scans, or extend this task with a second action later.'