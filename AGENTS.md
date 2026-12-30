# AGENTS.md — disk-cleanup

Machine-wide owner policy lives in `~/.agents/AGENTS.md` (and `~/.agents/AGENTS-storage-policy.md`).
Read those first. This file carries only project-specific overrides and pointers.

## Project in one line
Rust workspace that scans C:/D: (walk, NTFS MFT, or subset), stores scan snapshots in SQLite,
and produces ranked cleanup SUGGESTIONS. It NEVER deletes files. Tauri UI comes later (framework undecided).

## Start here
1. `docs/HANDOVER.md` — living warm-handover doc: current state, next steps, gotchas.
2. `docs/ARCHITECTURE.md` — crate map and design contracts.
3. `docs/DECISIONS.md` — ADR log; do not relitigate accepted decisions without the owner.
4. `docs/ROADMAP.md` — phases and what is deliberately deferred.

## Hard rules (owner)
- NEVER delete any file — system or project, including scratch/temp files — without explicit owner permission.
- The app core must never grow a delete/move API. Suggestions + export only (Phase 1).
  Approval-gated recycle-bin move is a later, separate, gated module (see ADR-0004).
- Writes only under this project dir; caches/toolchains on `D:\cache` (already configured).
- China mirrors for downloads (rsproxy.cn for Rust; pip/pnpm/winget mirrors already set — do not repoint).
- pwsh 7 native, no Docker/VMs. Node work uses pnpm. Rust builds use sccache (`SCCACHE_DIR=D:\cache\sccache`).
- Disk space is critical (C: ~12 GB free, D: ~4 GB free at bootstrap). Keep deps minimal; check space before big builds.

## Workflow
- Git flow: `main` <- `dev` <- `feat/*`. Atomic commits per functionality/feature, not per turn or file.
- Update `docs/HANDOVER.md` at every milestone so another engineer/LLM can resume cold.
- Heavy I/O goes through scripts/CLI writing summarized output to files; never bulk-process details in LLM context.
- UI framework decision is ON HOLD — ask the owner before any frontend/Tauri work.
- Heuristic/rules CONTENT is co-designed with the owner; only traits/contracts exist so far.

## Build / test
```pwsh
cargo build            # uses .cargo/config.toml: rsproxy registry + sccache wrapper
cargo test
cargo run -p dc-cli -- --help
```
Toolchain env (user-level, set by `scripts/setup-rust.ps1`):
`RUSTUP_HOME=D:\cache\rustup`, `CARGO_HOME=D:\cache\cargo`, `CARGO_TARGET_DIR=D:\cache\cargo-target\disk-cleanup`.