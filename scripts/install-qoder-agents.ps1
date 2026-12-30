# install-qoder-agents.ps1 — promote project subagents to user-level (owner-run).
#
# WHY THIS EXISTS: the IDE sandbox confines agent writes to the project dir, so the
# agent cannot create files under ~/.qoder. The three subagents are authored and
# version-controlled at .qoder/agents/ (project-level, higher priority in THIS repo);
# this script copies them to ~/.qoder/agents/ so they are available across ALL your
# projects (user-level, per owner decision 2026-12-30).
#
# Usage (owner, normal shell):
#   pwsh -NoProfile -File scripts/install-qoder-agents.ps1            # install/update
#   pwsh -NoProfile -File scripts/install-qoder-agents.ps1 -Uninstall # remove user-level copies
#
# Idempotent: overwrites existing user-level copies with the project versions.
[CmdletBinding()]
param(
    [switch]$Uninstall
)
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$src  = Join-Path $root '.qoder\agents'
$dst  = Join-Path $env:USERPROFILE '.qoder\agents'
$names = @('dc-implementer.md', 'dc-verifier.md', 'dc-explorer.md')

if (-not (Test-Path $src)) { throw "source not found: $src (expected project-level .qoder/agents)" }
New-Item -ItemType Directory -Force -Path $dst | Out-Null

foreach ($n in $names) {
    $target = Join-Path $dst $n
    if ($Uninstall) {
        if (Test-Path $target) { Remove-Item $target -Force; "removed  $target" }
        else { "absent   $target" }
    } else {
        $s = Join-Path $src $n
        if (-not (Test-Path $s)) { throw "missing project copy: $s" }
        Copy-Item $s $target -Force
        "installed $target"
    }
}

if (-not $Uninstall) {
    ""
    "User-level subagents installed to $dst"
    "Reload the Qoder window to pick them up. Project-level copies in .qoder/agents"
    "still take priority inside this repo. NOTE: Qoder subagents inherit the global IDE"
    "model — there is no per-agent model pin (see docs/SUBAGENTS.md)."
}
