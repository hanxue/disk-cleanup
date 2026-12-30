# UI framework: windows-reactor (WinUI 3) — decision & constraints

Status: DECIDED by owner 2026-12-30 (resolves the ADR-0006 hold). Phase 4 is unblocked.

## Choice
- **Framework:** `windows-reactor` **0.101.0** (Microsoft, from `microsoft/windows-rs`) — the Rust
  MVU (Model-View-Update) way to build native **WinUI 3** apps with no XAML. Reactor is
  experimental/preview (no support policy or API guarantees); pin the version and verify APIs
  against the pinned docs before relying on them.
  - VERIFIED on crates.io (2026-12-30): published versions are 0.0.0 / 0.100.0 / **0.101.0**
    (latest). There is **no 0.108** — the whole windows-rs family (`windows`, `windows-core`,
    `windows-reactor`) is lockstep at 0.101.0. Cargo pin: `windows-reactor = "0.101"`. MSRV **1.95**
    (our rustc 1.101.0 is fine). docs.rs states 0.101.0 **targets runtime 2.6.4** (confirms below).
- **Platform SDK:** **Windows App SDK 2.6.4** (stable, released 2026-10-27).
  - Install: `scripts/install-winappsdk.ps1` (owner-run, elevated). winget does NOT carry the 2.x
    line (only `Microsoft.WindowsAppRuntime.1.x`, max 1.8), so the runtime comes from the aka.ms
    installer and build-time libs from the `Microsoft.WindowsAppSDK` **2.6.4** NuGet.
- **Supersedes:** the earlier Tauri placeholder (ADR-0002 run model is unchanged — tray +
  scheduler — but the shell is now native WinUI via Reactor, not Tauri/WebView2).

## Elevation — separate helper binary (no first-class Reactor API)
Reactor has **no** "launch elevated helper" API. MFT scanning needs admin, so:
- Ship a **separate elevated helper binary** (the scan helper) with a `requireAdministrator`
  manifest; the main UI stays `asInvoker`.
- **Build-system trap:** `link.exe` always merges its own default `asInvoker` UAC fragment, and
  `mt.exe` refuses two fragments whose `level` disagrees. The working pattern is
  **`/MANIFESTUAC:level='requireAdministrator'` per binary** — so only the helper elevates and the
  UI does not. Do NOT try to set the level via a `.manifest` file alone (conflicts with the
  linker's merged fragment).
- Precedent: **`punktfunk-setup-win`** is a real installer built on windows-reactor that does
  exactly this per-binary `/MANIFESTUAC` pattern — copy its build wiring.
- Flow: UI (asInvoker) → launches helper (requireAdministrator, UAC prompt) → helper runs the MFT
  raw-volume scan, writes to the shared SQLite snapshot → UI reads results. Aligns with ADR-0003
  (MFT needs admin) and ADR-0002 (elevated scan helper).

## Actions & safety (aligns ADR-0001 / ADR-0004)
- **Reversible UI actions** → plain click handlers.
- **Destructive actions** → gated behind **in-app confirmation** (explicit per-item approval).
  This is the Phase-3 approval-gated recycle-bin move surfaced in UI; the core still never
  auto-deletes. No action executes without the owner confirming in-app.

## Rendering / threading model
- **Everything runs on a single STA UI thread.** Update and view functions must stay quick;
  **all blocking work (scans, DB queries, file I/O) goes through `spawn_background`**, marshalling
  results back to the UI thread. Never block the UI thread on a scan or a SQLite read.

## Reconciliation & list performance (critical for a file browser)
- Reactor does **keyed reconciliation**: use **stable keys** and **incremental updates**.
  **Index-as-key defeats reconciliation** — do not use it.
- Do **NOT** "rebuild the whole `Vec` and diff". The published 3.1 ms reconcile figure is for
  **4,900 cells with a 10% change**; replacing an entire million-row list will NOT be 3.1 ms.
- **Virtualization is mandatory, not optional** (verified against the Rust 0.101.0 API):
  - `ListView` — present, but NOT the virtualizing primitive; small lists only.
  - **`VirtualSource`** — "a lazily materialized keyed source for a virtualizing declaration": this
    is the Rust virtualization primitive (the C# `VirtualList`/`LazyVStack` concept). Pair with
    `keyed()` / `KeyedView` for stable keys and drive it from **SQLite `LIMIT`/`OFFSET` paging**
    over the scan DB for the file table. There is **no `VirtualList`/`LazyVStack` type** in the Rust
    crate — `VirtualSource` is the parity.

## Control catalogue gaps (Rust catalogue = generated WinUI control set)
- **No `DataGrid` / `PropertyGrid`** in Rust (those are C#-first Reactor controls). The file table
  is a **`ListView` with templated rows + column headers**, not a spreadsheet-grade grid.
- **No charts.** For "top folders / growth" visualisations use reactor's **`Canvas`** /
  **`SwapChainPanel`** (both confirmed present in 0.101.0) or simple **bar primitives**.
- **Cannot restyle a WinUI control's internals from Reactor** — to change appearance you must
  **compose a replacement** from primitives, not re-template the built-in control.
- **Menus that overlap the taskbar still need island hosting.**
- **Built-in command labels are English-only.**

## Notifications
- Reactor 0.101.0 has first-class **`NotifyIcon`** (tray) and in-app **`InfoBar`/`TeachingTip`/
  `ContentDialog`**, but no toast/balloon API. Plan, in priority order:
  1. **`NotifyIcon` tray + in-app "scan finished" `InfoBar` card** — sufficient for a cleanup advisor.
  2. If richer toasts are needed later, call the **WinRT notifications API directly through the
     `windows` crate**.

## Verification status (crates.io + docs.rs, 2026-12-30)
1. DONE — `windows-reactor` resolves; latest **0.101.0** (no 0.108). Deps: `windows-{collections,
   core,future,reference,threading,time,window}` all `^0.101.0`; no cargo features. MSRV **1.95**.
   (The USTC sparse mirror 403s browser-style fetches; rsproxy and index.crates.io work. Cargo uses
   the configured mirror normally — this only affected manual index inspection.)
2. DONE — virtualization primitive is **`VirtualSource`** (+ `keyed()`/`KeyedView`), not `VirtualList`.
   Rich WinUI catalogue IS in-crate (Button, StackPanel, Grid, NavigationView, TabView, ListView,
   TreeView, InfoBar, ContentDialog, NotifyIcon, Canvas, SwapChainPanel, ...). No DataGrid (confirmed).
3. OPEN — reactor build wiring for **per-binary `/MANIFESTUAC`** (helper = requireAdministrator, UI =
   asInvoker). Reactor ships **`windows-reactor-setup`** (from `build.rs`) for self-contained runtime
   staging; confirm how to inject the UAC level per binary — mirror `punktfunk-setup-win`.
4. DONE — docs.rs states 0.101.0 **targets Windows App Runtime 2.6.4**, matching the owner install.

## Where this lands in the workspace
- New crate(s) under `crates/` (e.g. `dc-app` for the Reactor shell, `dc-scan-helper` for the
  elevated MFT helper binary), consuming `dc-core` (DB) and `dc-engine` (suggestions) — never
  re-implementing scan/delete logic. The `app/` Tauri placeholder is retired.
