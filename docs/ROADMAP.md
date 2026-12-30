# Roadmap

## Phase 1 — engine-first (current)
- [x] M0 Bootstrap: toolchain (rsproxy + D:\cache homes), git flow, docs, workspace skeleton, `dc --help`
- [x] M1 Scan substrate: dc-core SQLite snapshots; walk / MFT / subset engines; `dc volumes|scan|top|diff`; SCAN-MODES.md
- [x] M2 Contracts + reporting skeleton: dc-engine traits + safety policy (NO rules content); dc-report JSON/MD/inert PS1; dc-llm feature stub; Task Scheduler script; HANDOVER current
- [ ] Elevated MFT smoke on real volume (needs owner's admin terminal)

## Phase 2 — rules & heuristics content (co-design with owner)
- Workshop with owner: rule catalog (temp/cache locations, Windows Update, hibernation, WSL vhdx,
  browser/app caches, installer leftovers, large-file heuristics, growth-diff heuristics).
- Protected-path policy content; risk-tier calibration; suggestion ranking.
- MFT findings from real scans inform the catalog.

## Phase 3 — approval-gated action (ADR-0001)
- Separate gated module: recycle-bin MOVE only (`trash` crate), per-item explicit owner approval,
  protected-path enforcement, action audit log. Never auto-delete.

## Phase 4 — UI / tray (UNBLOCKED: windows-reactor 0.101.0 chosen, ADR-0006; see docs/UI-REACTOR.md + docs/UI-REACTOR-PLAN.md)
- [x] Install Windows App SDK 2.6.4 runtime (owner-run `scripts/install-winappsdk.ps1`, elevated) — DONE 2026-12-30.
- [x] Verify reactor crate (crates.io): latest **0.101.0** (no 0.108), MSRV 1.95, targets runtime 2.6.4; virtualization = `VirtualSource`+`keyed()` (no `VirtualList`). Per-binary /MANIFESTUAC still to confirm at scaffold.
- [x] Pin toolchain in repo: `rust-toolchain.toml` (MSVC), workspace MSRV 1.95, exact pins `windows-reactor`/`windows =0.101.0`; UI crates use edition 2024. Maintenance/smoke/gate plan in docs/UI-REACTOR-PLAN.md.
- [ ] Scaffold `dc-ui` (reactor WinUI 3 shell, tray, STA-thread discipline) + `dc-scan-helper`
      (elevated `requireAdministrator` MFT helper, ADR-0008); retire the `app/` Tauri placeholder.
- [ ] Virtualized file table (`VirtualSource` + `keyed()`, SQLite LIMIT/OFFSET paging, stable keys, incremental updates).
- [ ] Built-in scheduler + tray-balloon/in-app notifications; suggestion review/approval UX
      (destructive actions gated behind in-app confirmation — ADR-0001/0004).

## Standing constraints
- Never delete files without owner permission (any file, anywhere).
- Writes only under project dir; caches on D:\cache; China mirrors; pwsh native; pnpm for Node.
- Atomic feature commits on feat/* -> dev -> main; docs/HANDOVER.md updated every milestone.