# UI framework: windows-reactor (WinUI 3) — decision & constraints

Status: DECIDED by owner 2026-12-30 (resolves the ADR-0006 hold). Phase 4 is unblocked.

## Choice
- **Framework:** `windows-reactor` **0.108** (Microsoft, from `microsoft/windows-rs`) — the Rust
  MVU (Model-View-Update) way to build native **WinUI 3** apps with no XAML. Reactor is
  experimental/preview (no support policy or API guarantees); pin the version and verify APIs
  against the pinned docs before relying on them.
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
- **Virtualization is mandatory, not optional:**
  - `ListView<T>` — **not virtualized**, best under ~50 items. Do NOT use for the file table.
  - `LazyVStack<T>` — virtualizes by default.
  - `VirtualList` — count-based, async-loaded primitive for millions of items; maps directly onto
    **SQLite `LIMIT`/`OFFSET` paging** over the scan DB. This is the right primitive for the file
    list. **Verify Rust parity for `VirtualList` against the pinned 0.108** before committing
    (the C# docs are explicit; Rust surface must be confirmed).

## Control catalogue gaps (Rust catalogue = generated WinUI control set)
- **No `DataGrid` / `PropertyGrid`** in Rust (those are C#-first Reactor controls). The file table
  is a **`ListView` with templated rows + column headers**, not a spreadsheet-grade grid.
- **No charts.** For "top folders / growth" visualisations use **`windows-canvas`** (Task Manager
  sample precedent) or simple **bar primitives**.
- **Cannot restyle a WinUI control's internals from Reactor** — to change appearance you must
  **compose a replacement** from primitives, not re-template the built-in control.
- **Menus that overlap the taskbar still need island hosting.**
- **Built-in command labels are English-only.**

## Notifications
- Reactor has a **notifications API gap**. Workaround, in priority order:
  1. **Tray balloon + in-app "scan finished" card** — sufficient for a cleanup advisor; do this first.
  2. If richer toasts are needed later, call the **WinRT notifications API directly through the
     `windows` crate**.

## Open verification items (before scaffolding the crate)
1. Confirm `windows-reactor` **0.108** resolves on the crates mirror (USTC/rsproxy) and its exact
   crate name + MSRV + required `windows` crate feature set.
2. Confirm **`VirtualList`** exists in the Rust 0.108 surface (else fall back to `LazyVStack<T>`
   with manual paging).
3. Confirm the reactor build wiring for **per-binary `/MANIFESTUAC`** (helper = requireAdministrator,
   UI = asInvoker) — mirror `punktfunk-setup-win`.
4. Confirm WinAppSDK **2.6.4** is the version reactor 0.108 expects (reactor may pin a specific
   WinAppSDK/WinUI runtime; do not assume 2.6.4 without checking reactor's manifest).

## Where this lands in the workspace
- New crate(s) under `crates/` (e.g. `dc-ui` for the Reactor shell, `dc-scan-helper` for the
  elevated MFT helper binary), consuming `dc-core` (DB) and `dc-engine` (suggestions) — never
  re-implementing scan/delete logic. The `app/` Tauri placeholder is retired.
