# Architecture — disk-cleanup advisor

Status: engine substrate done (M0–M2). UI decided: windows-reactor 0.101.0 / WinUI 3 (ADR-0006);
see docs/UI-REACTOR.md. Read `DECISIONS.md` for the why; this doc is the what/where.

## Purpose
Periodically scan C: and D: (focus C:), index what occupies space, and produce ranked,
evidence-backed cleanup SUGGESTIONS via a rules + heuristics engine. The app NEVER deletes
files. An optional, feature-gated LLM advisory layer may comment on aggregate findings.

## Crate map (cargo workspace)

| Crate | Role | May do | Must never do |
|---|---|---|---|
| `dc-core` | Domain types (`FileEntry`, `Suggestion`, `RiskTier`), config, SQLite scan DB | read/write its own DB under `data/` | touch scanned files beyond metadata reads |
| `dc-scan` | Scan engines: walk, MFT, subset; volume metadata | read filesystem metadata / raw volume (read-only handle) | write/delete anything on scanned volumes |
| `dc-engine` | `Rule`/`Heuristic` traits, safety policy, suggestion production | evaluate scan DB rows | delete/move; rules content TBD with owner |
| `dc-report` | Ranking + export (JSON / Markdown / owner-run PS1) | write reports under `data/reports/` | execute exported scripts |
| `dc-llm` | Optional advisory client (Bailian/OpenAI-compatible), feature `llm` | send aggregate summaries when explicitly enabled | send file contents; act on suggestions |
| `dc-cli` | Binary `dc`: `volumes`, `scan`, `top`, `diff`, `report` | orchestrate the above | delete |
| `dc-app` (Phase 4) | windows-reactor 0.101.0 WinUI 3 shell (tray, review/approval UX) | read DB + suggestions; render | delete; block the STA UI thread on I/O |
| `dc-scan-helper` (Phase 4) | Elevated (`requireAdministrator`) MFT scan helper launched by the UI | raw-volume MFT scan → DB | delete; run as the UI process |

Dependency direction: `dc-cli -> {dc-scan, dc-engine, dc-report, dc-llm} -> dc-core`.
No crate depends on `dc-cli`. `dc-engine` never depends on `dc-scan` (it consumes DB rows,
so engines stay swappable and the engine is testable from fixtures).

## Data flow
```
scan engine (walk | mft | subset)
   -> FileEntry stream
   -> dc-core SQLite snapshot (data/scans.db, one row-set per scan_id)
   -> dc-engine rules/heuristics evaluate snapshot (+ diffs vs previous scans)
   -> Suggestion { target, est_bytes, risk_tier, evidence[], rule_id }
   -> dc-report exports JSON / Markdown / inert PS1 for owner review
   -> (optional, feature-gated) dc-llm advisory commentary on aggregates
```

## Scan modes (detail in SCAN-MODES.md, written at M1)
1. **walk** — parallel directory traversal (`jwalk`), never follows reparse points,
   records per-directory access errors instead of failing.
2. **mft** — WizTree method: read-only raw volume handle `\\.\C:`, parse `$MFT`
   (`ntfs` crate), reconstruct paths from parent FRNs. Requires admin + NTFS;
   otherwise detect, warn, fall back to walk (`--mode auto`).
3. **subset** — walk rooted at owner-specified path(s); MFT variant filters by path prefix.

All modes emit the same `FileEntry` shape so downstream code is mode-agnostic.

## Storage
- `data/scans.db` (SQLite, `rusqlite` bundled): tables `scans`, `files`, `dir_stats`, `scan_errors`.
  Per-scan snapshots enable growth diffs (feeds future heuristics).
- `data/reports/`: exported artifacts. Everything under `data/` is gitignored.
- DB writes are the ONLY writes the scanner performs outside reports.

## Safety by construction (ADR-0004)
- No delete/move/rename/write-to-scanned-path API exists in any core crate.
- PS1 exports are inert suggestion lists; the owner executes manually.
- Phase 3 (later): separate approval-gated recycle-bin module (`trash` crate),
  per-item explicit owner confirmation, protected-path policy enforced before any move.

## Scheduling / run model (ADR-0002)
- Interim: headless `dc` CLI + Windows Task Scheduler (`scripts/register-scan-task.ps1`, M2+).
- Target: tray-resident windows-reactor (WinUI 3) app with built-in scheduler; launches a separate
  elevated helper binary (`dc-scan-helper`, `requireAdministrator`) for MFT mode (ADR-0008).

## UI shell (ADR-0006, Phase 4 — detail in UI-REACTOR.md)
- windows-reactor 0.101.0 (Rust MVU over native WinUI 3, no XAML), on Windows App SDK 2.6.4
  (`scripts/install-winappsdk.ps1`, owner-run). Preview framework; verified 0.101.0 targets runtime 2.6.4, MSRV 1.95.
- Single STA UI thread: keep update/view fast; blocking work (scans, SQLite) via `spawn_background`.
- File table = virtualized list (`VirtualSource` + `keyed()`, SQLite LIMIT/OFFSET paging) with stable
  keys + incremental updates — never rebuild-the-whole-Vec, never index-as-key. No DataGrid/charts
  in the Rust catalogue: ListView+templates for the table, windows-canvas/bar primitives for visuals.
- Destructive actions gated behind in-app confirmation (ADR-0001/0004); reversible actions on click.
- Notifications: tray balloon + in-app card (direct WinRT via `windows` crate later if needed).

## LLM option (ADR-0005)
- Cargo feature `llm` on `dc-llm`; default build has zero network code paths.
- OpenAI-compatible chat API (owner prefers Bailian hosted endpoint).
- Contract: aggregates/top-N metadata only, never file contents; advisory text only,
  never executes or auto-approves anything. API key via env var, never committed.

## Build environment
- `.cargo/config.toml`: rsproxy.cn sparse registry (China mirror), `RUSTC_WRAPPER=sccache`.
- User env: `RUSTUP_HOME=D:\cache\rustup`, `CARGO_HOME=D:\cache\cargo`,
  `CARGO_TARGET_DIR=D:\cache\cargo-target\disk-cleanup`, `SCCACHE_DIR=D:\cache\sccache`.
- MSVC Build Tools 2022 + msvc-kit Windows SDK 10.0.26100 on D:\cache (build via scripts/build.ps1).
- Phase 4 adds Windows App SDK 2.6.4 (owner-run scripts/install-winappsdk.ps1) for windows-reactor.