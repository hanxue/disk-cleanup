# Decision log (ADRs)

Format: ID / status / decision / rationale / alternatives rejected.
Accepted decisions are not relitigated without the owner.

## ADR-0001 — Action model: phased, suggestions-first (ACCEPTED, owner 2026-12-30)
Phase 1: app only suggests and exports (JSON/MD/inert PS1); owner executes deletions manually.
Phase 3 (later): approval-gated recycle-bin MOVE (recoverable), per-item explicit owner confirmation.
Rationale: owner mandate "NEVER directly delete any files"; recoverability + human gate.
Rejected: suggestions-only forever (owner wants eventual gated action); direct delete (forbidden).

## ADR-0002 — Run model: tray-resident + scheduler, CLI interim (ACCEPTED, owner 2026-12-30)
Target: Tauri tray app with built-in periodic scheduler and notifications.
Interim (engine-first phases): headless CLI + Windows Task Scheduler registration script.
Rationale: owner chose tray-resident; UI framework is on hold so CLI keeps progress unblocked.
Rejected: pure on-demand app; CLI-first-forever.

## ADR-0003 — Scan substrate: three modes (ACCEPTED, owner 2026-12-30)
1. Full walk (jwalk, parallel, no reparse-point following).
2. MFT raw-read (WizTree method, `ntfs` crate) — admin + NTFS required, graceful fallback to walk.
3. Subset scan of owner-specified directories (walk-rooted; MFT path-prefix filter).
All modes emit one unified `FileEntry` shape into per-scan SQLite snapshots.
Rationale: owner explicitly requested all three; unified shape keeps engine mode-agnostic.
Rejected: targeted-probes-only (misses unknown hogs); full-index-every-scan (slow first scan).

## ADR-0004 — Safety by construction (ACCEPTED, plan approval 2026-12-30)
Core crates expose NO delete/move/write-to-target API. Exported scripts are inert artifacts.
Future recycle-bin execution lives in a separate gated module behind per-item approval +
protected-path policy. Standing owner rule: never delete ANY file (even project scratch) without permission.
Rationale: makes accidental deletion structurally impossible in Phase 1 code paths.

## ADR-0005 — LLM strictly optional, advisory-only (ACCEPTED, plan approval 2026-12-30)
Feature-gated `dc-llm` (cargo feature `llm`, off by default). OpenAI-compatible endpoint
(Bailian hosted per owner preference). Sends aggregate summaries only, never file contents;
output is commentary, never actions or auto-approvals. Key via env var, never committed.
Rationale: app must be fully autonomous without any LLM dependency; owner prefers hosted API.

## ADR-0006 — UI framework ON HOLD (OWNER PENDING, 2026-12-30)
Engine-first. Owner is researching frontend options; ASK OWNER before any Tauri/frontend work.
Candidates discussed: vanilla TS+Vite, Svelte, React. No decision recorded yet.

## ADR-0007 — Toolchain homes on D:\cache, rsproxy mirror (ACCEPTED, plan approval 2026-12-30)
Rust stable via rsproxy.cn; user env `RUSTUP_HOME=D:\cache\rustup`, `CARGO_HOME=D:\cache\cargo`,
`CARGO_TARGET_DIR=D:\cache\cargo-target\disk-cleanup`. Project-local `.cargo/config.toml`
(rsproxy sparse index + sccache wrapper); no global cargo config changes.
Rationale: C: space critical (12 GB free), owner cache policy, China network.