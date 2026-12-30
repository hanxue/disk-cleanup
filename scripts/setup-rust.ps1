# setup-rust.ps1 — one-time Rust toolchain bootstrap for this machine (owner-approved plan M0)
# - China mirror: rsproxy.cn for rustup dist + update root
# - Homes on D:\cache to keep C: clean: RUSTUP_HOME, CARGO_HOME, CARGO_TARGET_DIR
# - Minimal profile + rustfmt + clippy (disk space is tight)
# Idempotent: safe to re-run.
$ErrorActionPreference = 'Stop'

$mirrorDist   = 'https://rsproxy.cn'
$mirrorUpdate = 'https://rsproxy.cn/rustup'
$rustupHome   = 'D:\cache\rustup'
$cargoHome    = 'D:\cache\cargo'
$targetDir    = 'D:\cache\cargo-target\disk-cleanup'

# Persist user-level env vars (approved in architecture plan)
[Environment]::SetEnvironmentVariable('RUSTUP_HOME',        $rustupHome,   'User')
[Environment]::SetEnvironmentVariable('CARGO_HOME',         $cargoHome,    'User')
[Environment]::SetEnvironmentVariable('CARGO_TARGET_DIR',   $targetDir,    'User')
[Environment]::SetEnvironmentVariable('RUSTUP_DIST_SERVER', $mirrorDist,   'User')
[Environment]::SetEnvironmentVariable('RUSTUP_UPDATE_ROOT', $mirrorUpdate, 'User')

# Ensure new cargo bin dir is on user PATH (prepend if missing)
$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
$cargoBin = Join-Path $cargoHome 'bin'
if ($userPath -notlike "*$cargoBin*") {
    [Environment]::SetEnvironmentVariable('Path', "$cargoBin;$userPath", 'User')
    Write-Host "Added $cargoBin to user PATH"
}

# Session env
$env:RUSTUP_HOME        = $rustupHome
$env:CARGO_HOME         = $cargoHome
$env:CARGO_TARGET_DIR   = $targetDir
$env:RUSTUP_DIST_SERVER = $mirrorDist
$env:RUSTUP_UPDATE_ROOT = $mirrorUpdate
$env:Path               = "$cargoBin;$env:Path"

Write-Host 'Installing stable toolchain (minimal + rustfmt + clippy) via rsproxy.cn ...'
rustup toolchain install stable --profile minimal -c rustfmt -c clippy
rustup default stable

Write-Host '--- verify ---'
rustc --version
cargo --version
rustup show active-toolchain
Write-Host "RUSTUP_HOME=$env:RUSTUP_HOME"
Write-Host "CARGO_HOME=$env:CARGO_HOME"
Write-Host "CARGO_TARGET_DIR=$env:CARGO_TARGET_DIR"
Write-Host 'DONE'