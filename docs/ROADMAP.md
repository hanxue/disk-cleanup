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
- [ ] **PARKED study task (do BEFORE scaffold):** analyze reference projects to learn what reactor can
      do / what breaks — **punktfunk Windows client** (per-binary /MANIFESTUAC elevated-setup pattern)
      and **Microsoft Reactor Task Manager sample, Nov 2026** (Canvas charts). Deliverable: findings note
      (bootstrap/lifetime, tray NotifyIcon + menu anchoring, /MANIFESTUAC, Canvas, VirtualSource).
- [ ] Scaffold **`dc-app`** crate (windows-reactor, edition 2024). Dep direction `dc-app -> {dc-core,
      dc-engine, dc-report, dc-llm}`; nothing depends on `dc-app`; keep or rename `app/`. Churn-containment
      modules `shell`/`guard`/`winrt`/`data`. Zero-window tray lifetime via **`App::run_application::<A:
      Application>`** (VERIFIED 0.101.0: there is NO `App::run_with`/`App::exit`; app exits when no windows
      AND no NotifyIcon remain) + `NotifyIcon` tray; confirm exit/tray commands on `ApplicationContext`.
      OPEN: dc-app excludes dc-scan → all scans run out-of-process (dc / dc-scan-helper) via spawn_background.
- [ ] Ship **`dc-scan-helper.exe`** (`requireAdministrator`, per-binary `/MANIFESTUAC` — punktfunk pattern);
      UI stays `asInvoker`; `spawn_background` waits on the child without blocking the UI thread.
- [ ] Scheduler: reactor has NONE. Long scans stay in **Windows Task Scheduler + headless `dc`**; the tray
      only observes + notifies. `DispatcherTimer` for in-process UI timers only.
- [ ] File table: keyed virtualized list (`VirtualSource`) + checkboxes + confirm dialog + progress; SQLite
      paged (LIMIT/OFFSET), never load the full scan into memory. `ListView` templated rows; `Canvas` for
      bars/charts (Task Manager precedent); no DataGrid.
- [ ] Notifications: tray notification icon + in-app banner now; `Microsoft.Windows.AppNotifications` via the
      `windows` crate only if rich toasts become a requirement.
- [ ] Destructive actions gated behind in-app confirm dialog (ADR-0001/0004); reversible actions on click.
- [ ] UI smoke tests on a **self-hosted Windows runner**, not headless Linux CI.

## Standing constraints
- Never delete files without owner permission (any file, anywhere).
- Writes only under project dir; caches on D:\cache; China mirrors; pwsh native; pnpm for Node.
- Atomic feature commits on feat/* -> dev -> main; docs/HANDOVER.md updated every milestone.