# Architecture — disk-cleanup advisor

Status: M0 bootstrap. Engine-first; UI framework undecided (owner hold).
Read `DECISIONS.md` for the why; this doc is the what/where.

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
| `app/` | Tauri v2 shell — placeholder until owner picks UI framework | — | — |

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
- Target: tray-resident Tauri app with built-in scheduler; launches elevated scan helper
  (UAC) for MFT mode. Built only after the UI framework decision.

## LLM option (ADR-0005)
- Cargo feature `llm` on `dc-llm`; default build has zero network code paths.
- OpenAI-compatible chat API (owner prefers Bailian hosted endpoint).
- Contract: aggregates/top-N metadata only, never file contents; advisory text only,
  never executes or auto-approves anything. API key via env var, never committed.

## Build environment
- `.cargo/config.toml`: rsproxy.cn sparse registry (China mirror), `RUSTC_WRAPPER=sccache`.
- User env: `RUSTUP_HOME=D:\cache\rustup`, `CARGO_HOME=D:\cache\cargo`,
  `CARGO_TARGET_DIR=D:\cache\cargo-target\disk-cleanup`, `SCCACHE_DIR=D:\cache\sccache`.
- MSVC Build Tools 2022 + WebView2 already present (Tauri-ready when UI phase starts).