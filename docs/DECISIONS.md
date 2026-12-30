# Decision log (ADRs)

Format: ID / status / decision / rationale / alternatives rejected.
Accepted decisions are not relitigated without the owner.

## ADR-0001 — Action model: phased, suggestions-first (ACCEPTED, owner 2026-12-30)
Phase 1: app only suggests and exports (JSON/MD/inert PS1); owner executes deletions manually.
Phase 3 (later): approval-gated recycle-bin MOVE (recoverable), per-item explicit owner confirmation.
Rationale: owner mandate "NEVER directly delete any files"; recoverability + human gate.
Rejected: suggestions-only forever (owner wants eventual gated action); direct delete (forbidden).

## ADR-0002 — Run model: tray-resident + scheduler, CLI interim (ACCEPTED, owner 2026-12-30)
Target: native WinUI tray app (windows-reactor, see ADR-0006) with built-in periodic scheduler
and notifications; launches a separate elevated helper for MFT scans (see ADR-0008).
Interim (engine-first phases): headless CLI + Windows Task Scheduler registration script.
Rationale: owner chose tray-resident; engine-first kept progress unblocked while UI was on hold.
Rejected: pure on-demand app; CLI-first-forever; Tauri/WebView2 shell (superseded by ADR-0006).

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

## ADR-0006 — UI framework: windows-reactor 0.101.0 / WinUI 3 (ACCEPTED, owner 2026-12-30)
Decision: build the shell with `windows-reactor` 0.101.0 (Microsoft, from `microsoft/windows-rs`),
the Rust MVU framework over native WinUI 3, on Windows App SDK 2.6.4. Supersedes the Tauri
placeholder and the earlier TS/Svelte/React candidates. Full constraints (elevation helper,
virtualization/reconciliation, control-catalogue gaps, notifications, threading) recorded in
docs/UI-REACTOR.md. Reactor is experimental/preview. VERIFIED on crates.io 2026-12-30: latest is
0.101.0 (whole windows-rs family lockstep; no 0.108 exists), MSRV 1.95 (our rustc 1.101.0 OK), and
0.101.0 targets Windows App Runtime 2.6.4 (confirms the WinAppSDK pin).
Rationale: owner wants a native Windows-only Fluent UI in Rust (no web stack), deep OS integration.
Rejected: Tauri/WebView2 (web stack, memory overhead); GPUI/egui/Slint (non-native or non-WinUI).

## ADR-0008 — Elevated MFT scan via separate helper binary (ACCEPTED, owner 2026-12-30)
Reactor has no first-class "launch elevated helper" API, so elevation is done with a SEPARATE
helper binary carrying a `requireAdministrator` manifest while the UI stays `asInvoker`. Set the
level via `/MANIFESTUAC:level='requireAdministrator'` PER BINARY (link.exe always merges a default
asInvoker fragment and mt.exe rejects two conflicting levels, so a lone .manifest file fails).
Precedent: `punktfunk-setup-win`. UI (asInvoker) launches helper (UAC) for MFT raw-volume scans.
Rationale: MFT mode needs admin (ADR-0003); least-privilege — only the helper elevates.
Rejected: elevating the whole UI (worse UX/security); manifest-file-only approach (linker conflict).

## ADR-0007 — Toolchain homes on D:\cache, rsproxy mirror (ACCEPTED, plan approval 2026-12-30)
Rust stable via rsproxy.cn; user env `RUSTUP_HOME=D:\cache\rustup`, `CARGO_HOME=D:\cache\cargo`,
`CARGO_TARGET_DIR=D:\cache\cargo-target\disk-cleanup`. Project-local `.cargo/config.toml`
(rsproxy sparse index + sccache wrapper); no global cargo config changes.
Rationale: C: space critical (12 GB free), owner cache policy, China network.