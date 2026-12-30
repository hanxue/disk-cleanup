# Warm handover — disk-cleanup

Last updated: 2026-12-30 (M0–M2 COMPLETE: builds clean, 9/9 tests pass, CLI smoke-verified).
Audience: another engineer or LLM harness resuming this project cold. Read AGENTS.md first.

## What this project is
Rust cargo workspace that scans C:/D: NTFS volumes three ways (parallel walk, raw $MFT
"WizTree method", subset), stores per-scan SQLite snapshots under data/, and will produce
ranked cleanup SUGGESTIONS via a rules+heuristics engine. It NEVER deletes files.
Optional feature-gated LLM advisory (Bailian/OpenAI-compatible). Tauri UI later — framework
decision ON HOLD with owner (ADR-0006); do not start frontend work without asking.

## Current state
- Branch feat/bootstrap (git flow: main <- dev <- feat/*). M0+M1+M2 done and committed.
- Full workspace builds clean (only warning: binrw v0.11.3 future-incompat — transitive dep of
  ntfs crate, not our code; watch for ntfs crate updates).
- Tests: 9/9 pass (`pwsh -File scripts/build.ps1 test`): dc-core db roundtrip+diff (2),
  dc-engine policy (2), dc-report json+ps1-inert (2), dc-llm config+refusal (2), dc-scan walk fixture (1).
- CLI smoke-verified non-elevated: `dc volumes` (detects no-admin, MFT fallback note),
  `dc scan --mode walk --path data/smoke-fixture`, `dc top 5 [--dirs]`, `dc diff 1 2`
  (correctly caught +300 KiB growth), `dc scans`, `dc report --format md|ps1|json`.
  Explicit `--mode mft` non-elevated fails loudly with elevation guidance (os error 5), as designed.
- Crates:
  - dc-core: FileEntry/ScanMeta/Suggestion/RiskTier types; SQLite Db + ScanWriter + diff.
  - dc-scan: walk (jwalk) + subset; MFT engine (ntfs crate, 2-pass FRN path reconstruction);
    volumes.rs (Win32 metadata + raw-read elevation probe); aligned.rs (sector-aligned block
    reader over raw volumes — fixes ntfs-crate os-error-87 panic, see SCAN-MODES §2).
  - dc-engine: Rule/Heuristic traits, ScanContext, evaluate_all runner, SafetyPolicy skeleton
    (conservative placeholder prefixes; real catalog = Phase 2 owner workshop).
  - dc-report: ReportData + JSON/Markdown/inert-PS1 export, write_report.
  - dc-llm: feature `llm` (off by default), Bailian-compatible config, aggregate-only payload;
    dc-cli has `dc advise` behind cfg(feature = "llm").
  - dc-cli: volumes / scan (--mode walk|mft|auto, --drive, --path subset) / top N [--dirs] /
    diff A B / scans / report / advise (llm feature only).
- scripts/: setup-rust.ps1 (done), build.ps1 (cargo wrapper: VsDevShell + msvc-kit SDK env +
  D:\cache homes + SCCACHE_CACHE_SIZE=2G + CARGO_INCREMENTAL=0 — USE THIS for all cargo commands),
  register-scan-task.ps1 (interim scheduler, run only when owner asks), free-d-cache.ps1
  (owner-run cache reclamation, already executed once).
- docs/: ARCHITECTURE, DECISIONS (ADR-0001..0007), ROADMAP, SCAN-MODES all current.

## Windows SDK — RESOLVED via msvc-kit (owner chose this over winget SDK)
- MSVC Build Tools 2022 present but NO Windows SDK => link.exe LNK1181 kernel32.lib.
- Owner directive: use `msvc-kit` (winget pkg loonghao.msvc-kit). SDK 10.0.26100.0 downloaded
  portably to D:\cache\msvc-kit\Windows Kits\10 via:
  msvc-kit --config scripts/msvc-kit.config.toml download --no-msvc --sdk-version 10.0.26100.0
- `msvc-kit env`/`query` don't work with --no-msvc installs => build.ps1 wires LIB/INCLUDE/PATH
  manually (auto-detects newest SDK version under the msvc-kit root).
- Installer payloads (D:\cache\msvc-kit\downloads, 0.5 GB) deleted with owner permission
  2026-12-30 to free D:. Re-download needed only if SDK is reinstalled.

## Environment notes learned this session
- crates mirror: USTC sparse (rsproxy static CDN lf9-static.rsproxy.cn timed out repeatedly);
  rustup mirror rsproxy.cn works. Config in .cargo/config.toml.
- rustup proxies were missing in new CARGO_HOME\bin; fixed by copying rustup.exe + hardlinks
  (cargo/rustc/etc). Old C:\Users\hanxu\.cargo\bin still on PATH (holds sccache.exe, cargo-apk...).
- cargo check ALSO links build scripts => SDK needed even for check.
- sccache: incremental compilation is NON-CACHEABLE => build.ps1 sets CARGO_INCREMENTAL=0.
  Bin crates (dc-cli link step) are also non-cacheable ("crate-type (bin)") — normal; the 5 lib
  crates cache fine (verified 5 hits / 50% on touch-rebuild). Cache capped at 2 GB (owner decision).
- IDE sandbox blocks deletes/writes outside the project dir (even D:\cache) and user-registry
  env writes => owner-run scripts (e.g. free-d-cache.ps1) for those; winget installs also blocked.
- Write tool sometimes reports spurious save failures; files actually land — verify with ls.

## Next steps (in order)
1. Elevated MFT smoke: owner runs `dc scan --mode mft --drive D` in an ADMIN terminal
   (dc.exe at D:\cache\cargo-target\disk-cleanup\debug\dc.exe); compare row counts vs walk.
   NOTE: first attempt panicked with os error 87 (unaligned raw-volume read); FIXED via
   dc-scan::aligned (2026-12-30) — needs owner re-run to confirm on a real elevated volume.
2. Phase 2 workshop with owner: rules catalog + protected-path policy content.
3. Ask owner for UI framework decision (ADR-0006) before any Tauri work.
4. Optional: real full-drive walk scan when D: space allows (scan DB grows with file count;
   D: was at ~0.5 GB free after cleanup — check space first).

## Gotchas / environment facts
- Machine: Windows, pwsh 7 native (no bash/Docker). China network: USTC mirror for crates,
  rsproxy.cn for rustup; pip/pnpm/winget mirrors preconfigured — do not repoint.
- Disk critically tight: C: ~1.8 GB free, D: ~0.5 GB free (2026-12-30, after owner-approved
  cache reclamation). Keep deps minimal; check free space before large builds or full-drive
  scans; sccache dir D:\cache\sccache capped 2 GB (env SCCACHE_DIR + SCCACHE_CACHE_SIZE).
- MFT mode needs ADMIN (raw \\.\C: read). Dev shell is normally non-admin: expect fallback
  to walk; MFT smoke tests must skip gracefully when not elevated.
- Both C: and D: are NTFS (verified 2026-12-30).
- MSVC Build Tools 2022 + WebView2 present; Node 26 + pnpm 12.3.4 present (for later UI).
- NEVER delete any file without owner permission — including scratch/temp files you create.
- Heavy I/O: write scripts/CLI that dump summaries to files; do not bulk-read details into LLM context.

## Key contracts not to break
- Unified FileEntry shape across all scan modes; engine consumes DB rows, never the scanner directly.
- No delete/move API in core crates (ADR-0004). PS1 exports are inert.
- dc-llm: aggregates only, never file contents; advisory only; off by default.