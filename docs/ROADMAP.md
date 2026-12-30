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

## Phase 4 — UI / tray (BLOCKED on owner UI framework decision, ADR-0006)
- Tauri v2 shell, tray presence, built-in scheduler + notifications, elevated MFT scan helper (UAC),
  suggestion review/approval UX. Ask owner for framework choice before starting.

## Standing constraints
- Never delete files without owner permission (any file, anywhere).
- Writes only under project dir; caches on D:\cache; China mirrors; pwsh native; pnpm for Node.
- Atomic feature commits on feat/* -> dev -> main; docs/HANDOVER.md updated every milestone.