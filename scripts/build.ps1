# build.ps1 — cargo wrapper for this machine.
# Fixes fallback-shell gaps: MSVC env (VsDevShell), Windows SDK (msvc-kit on D:\cache),
# and D:\cache toolchain homes.
# Usage: pwsh -File scripts/build.ps1 [cargo args...]   (default: build)
#   e.g. pwsh -File scripts/build.ps1 test
#        pwsh -File scripts/build.ps1 run -p dc-cli -- --help
param([Parameter(ValueFromRemainingArguments = $true)][string[]]$CargoArgs = @('build'))
$ErrorActionPreference = 'Stop'

# Toolchain homes (user env vars exist, but non-profile shells may not load them)
$env:RUSTUP_HOME      = 'D:\cache\rustup'
$env:CARGO_HOME       = 'D:\cache\cargo'
$env:CARGO_TARGET_DIR = 'D:\cache\cargo-target\disk-cleanup'
$env:Path             = "D:\cache\cargo\bin;C:\Users\hanxu\.cargo\bin;$env:Path"
# sccache cap (owner decision: 2G, D: is space-critical). Set here so the server
# inherits it even when the shell lacks fresh user env vars.
$env:SCCACHE_CACHE_SIZE = '2G'
# Incremental compilation is non-cacheable by sccache and eats D: space; disable it
# so rebuilds actually hit the shared cache.
$env:CARGO_INCREMENTAL = '0'

# Locate VS Build Tools and enter dev environment (link.exe, LIB, INCLUDE)
$vswhere = 'C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe'
$vsPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vsPath) { throw 'MSVC Build Tools not found' }
$devShell = Join-Path $vsPath 'Common7\Tools\Launch-VsDevShell.ps1'

Write-Host "cargo $($CargoArgs -join ' ')  (VS: $vsPath)"
& $devShell -Arch amd64 -SkipAutomaticLocation | Out-Null

# Windows SDK via msvc-kit (owner chose msvc-kit over the SDK installer; see HANDOVER).
# SDK lives at D:\cache\msvc-kit\Windows Kits\10 — append to the MSVC env from VsDevShell.
$sdkRoot = 'D:\cache\msvc-kit\Windows Kits\10'
$sdkVer = Get-ChildItem "$sdkRoot\Lib" -Directory -ErrorAction SilentlyContinue |
    Sort-Object Name -Descending | Select-Object -First 1 -ExpandProperty Name
if (-not $sdkVer) { throw "Windows SDK not found under $sdkRoot — run: msvc-kit --config scripts/msvc-kit.config.toml download --no-msvc --sdk-version 10.0.26100.0" }
$env:LIB = "$env:LIB;$sdkRoot\Lib\$sdkVer\um\x64;$sdkRoot\Lib\$sdkVer\ucrt\x64"
$env:INCLUDE = "$env:INCLUDE;$sdkRoot\Include\$sdkVer\um;$sdkRoot\Include\$sdkVer\ucrt;$sdkRoot\Include\$sdkVer\shared;$sdkRoot\Include\$sdkVer\winrt;$sdkRoot\Include\$sdkVer\cppwinrt"
$env:Path = "$env:Path;$sdkRoot\bin\$sdkVer\x64"
$env:WindowsSDKVersion = "$sdkVer\"

cargo @CargoArgs
exit $LASTEXITCODE