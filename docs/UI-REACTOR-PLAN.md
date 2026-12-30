# windows-reactor: versioning, testing, smoke & gate plan

Companion to `UI-REACTOR.md` (which records the framework decision + API constraints). This doc is
the **maintenance contract** for living on a fast-moving 0.x preview framework. Reactor shipped six
releases in ten days, several breaking; treat every dependency bump as a mini-migration, not a
routine update.

## Compatibility matrix — single source of truth (append-only; never delete old rows)

| Component | Pinned | Why / notes |
|---|---|---|
| `windows-reactor` | `=0.101.0` | Exact pin. 0.x semver permits breaking minor bumps. |
| `windows` (umbrella) | `=0.101.0` | Pinned only if we call WinRT directly (AppNotification/ShellExecute); undergoing breaking metadata migration. |
| Windows App Runtime | `2.6.4` | **Lockstep** with reactor. docs.rs: reactor 0.101.0 "targets runtime 2.6.4". |
| rustc (build) | `1.101.0` (stable-msvc) | Via `rust-toolchain.toml` + `scripts/build.ps1`. |
| MSRV floor | `1.95` | `Cargo.toml [workspace.package] rust-version`; reactor 0.100+ requires it. |
| Rust edition (UI crates) | `2024` | `dc-app` / `dc-scan-helper` set `edition = "2024"`; engine crates stay 2021. |

**Known-good baseline log** (append a row on every successful G3 sign-off):

| Date | reactor | runtime | rustc | Smoke result | Verified by |
|---|---|---|---|---|---|
| 2026-12-30 | 0.101.0 | 2.6.4 | 1.101.0 | crate verified (not yet built) | agent |

## Risk register → mitigation → gate

| # | Risk (owner-flagged) | Mitigation | Caught at gate |
|---|---|---|---|
| 1 | Minor-version API breaks (0.x) | Exact `=` pins; committed `Cargo.lock`; upgrade runbook below | G2 (lock diff) |
| 2 | Bootstrap/lifetime churn (`App::run_application`/`run_component`, `ApplicationContext`, tray lifetime) | Isolate ALL lifetime code in `dc-app::shell` adapter; smoke the bootstrap + tray lifecycle. VERIFIED 0.101.0: NO `App::run_with`/`App::exit` — tray-only lifetime = `run_application::<A: Application>` + `NotifyIcon` | G0 (smoke bin) |
| 3 | Windows App Runtime bumps (2.0.1→2.4.0→2.6.4) | Reactor + runtime upgrade **atomically** (lockstep); matrix records the pair | G3 (real run) |
| 4 | WinUI 3 regressions surfacing via reactor | Smoke checklist + baseline log to bisect against last known-good | G0 + G3 |
| 5 | Setter panics on invalid values (f32/size/thickness) | Boundary validation in `dc-app::guard`; never pass raw/computed values to setters; unit-test the guards | G0 (unit tests) |
| 6 | Tray/menu behavior changes (Oct theming/notification rewrite; menu anchoring open) | Tray + menu are first-class smoke items on EVERY bump; pin reactor until anchoring fixed upstream | G0 + G3 (manual) |
| 7 | `windows` umbrella metadata migration | Prefer reactor wrappers; direct WinRT isolated in `dc-app::winrt` + exact-pinned | G0 (build) + G2 |

## Version-pinning policy

- **Exact pins only** for the reactor line: `windows-reactor = "=0.101.0"` (and `windows = "=0.101.0"`
  if used). NEVER a caret/`^` range — 0.x minors break, and a silent `cargo update` must not be able
  to move the framework under us.
- **`Cargo.lock` is committed** and reviewed on every bump (it is the reproducible record).
- **Reactor ⇄ Windows App Runtime are lockstep.** Self-contained staging pins a specific runtime, so
  upgrading reactor without the matching runtime (or vice versa) breaks at startup. One atomic change.
- If we call WinRT directly through the `windows` umbrella crate (e.g. `AppNotification`,
  `ShellExecute` to open a folder or launch the elevated helper), **pin `windows` too** — its metadata
  is migrating and breaking. Prefer reactor's own wrappers where they exist.

## Upgrade runbook (lockstep reactor + runtime)

1. Read the target reactor release notes; flag bootstrap/lifetime, tray/menu, and "targets runtime X" changes.
2. Bump the exact pins in `Cargo.toml` (`windows-reactor`, and `windows` if used) to the new version.
3. Bump the **Windows App Runtime** to the version the new reactor targets (docs.rs "targets runtime X")
   via `scripts/install-winappsdk.ps1` (owner-run, elevated). Reactor + runtime move together.
4. `cargo update -p windows-reactor` (through `scripts/build.ps1`); **review the `Cargo.lock` diff**.
5. Build: `scripts/build.ps1 build`. Expect first breakage in setter signatures + bootstrap/lifetime —
   fix inside the `dc-app::shell` / `dc-app::guard` / `dc-app::winrt` adapters first (that's why they exist).
6. Run G0: unit tests + smoke binary; then the manual smoke checklist.
7. Append a row to the baseline log; update the matrix. G2/G3 sign-off.
8. Commit atomically: `chore(deps): reactor A→B + runtime C→D (lockstep) + smoke green`.

## Architecture for churn containment (build these FIRST when scaffolding dc-app)

- **`dc-app::shell`** — the ONLY module that touches `App::run_application` / `run_component` / `ApplicationContext` /
  window & tray (`NotifyIcon`) lifetime. When bootstrap/lifetime APIs churn (the highest-risk area),
  only this file changes.
- **`dc-app::guard`** — boundary validators for every value handed to a reactor setter (see below).
- **`dc-app::winrt`** — the ONLY module that calls the `windows` umbrella crate directly
  (AppNotification/ShellExecute). Metadata migrations touch one file.
- **`dc-app::data`** — SQLite `LIMIT/OFFSET` paging feeding `VirtualSource` + `keyed()`; the file
  table never rebuilds a whole `Vec`.

## Setter-panic boundary validation (Risk 5 — defensive rule)

Reactor setters **panic the process** on invalid values (NaN/infinite/negative f32, bad size/thickness).
Any computed value can therefore kill the app. Rule:

> Never pass a raw or computed value directly to a reactor setter. Validate/clamp at the boundary.

`dc-app::guard` provides: `finite_f32(v, default)`, `non_neg(v, default)`, `clamp_size(...)`,
`safe_thickness(...)` — each returns a safe value (clamped/defaulted) and logs when it substitutes.
Every guard has unit tests: valid, NaN, +inf/-inf, negative, huge, boundary. These are fast, CI-able,
and are the first thing to re-run after a bump (setter contracts are a common break point).

## Smoke checklist (run at every gate + after every bump)

**Automated — `dc-app-smoke` binary (exits 0 on pass, non-zero on any panic/failure):**
- [ ] App bootstraps via the `shell` adapter (`App::run_application` for tray-only, or `run_component`) and creates a window — no panic.
- [ ] One `Component` create → update(message) → view round-trip completes.
- [ ] `spawn_background` task runs off the UI thread and marshals a result back (async-state sample parity).
- [ ] `VirtualSource` + `keyed()` materializes a paged list from a fixture SQLite DB (`LIMIT/OFFSET`), scrolls.
- [ ] Every `guard` validator rejects NaN/inf/negative/huge without panicking (asserts graceful fallback).
- [ ] `NotifyIcon` (tray) can be created and dropped with the app lifetime — no panic/leak on teardown.

**Manual (WinUI visuals can't be reliably automated — record sign-off):**
- [ ] Tray icon appears; tray menu opens and is **anchored correctly** (menu anchoring is an OPEN
      upstream issue — re-verify on every bump).
- [ ] Tray notification + in-app `InfoBar` "scan finished" card both display.
- [ ] Light/dark **theme switch** renders correctly (October theming rewrite — watch for regressions).
- [ ] Menus overlapping the taskbar use **island hosting** correctly.
- [ ] Large-list scroll is smooth — virtualization actually engaged (not a whole-`Vec` rebuild).
- [ ] Elevated helper launches via UAC (`dc-scan-helper`, `requireAdministrator`) and returns results.

## Gate validation mapping (G0–G3 for the UI crates)

- **G0 — automated (every change):** `scripts/build.ps1 build` + `clippy -- -D warnings` +
  `cargo test` (guard/shell/paging unit tests) + `dc-app-smoke` exits 0.
- **G1 — spec conformance:** diff matches spec; `shell`/`guard`/`winrt` isolation intact; grep review
  confirms no raw value reaches a setter and no direct `windows::` call outside `dc-app::winrt`.
- **G2 — orchestrator:** full workspace build + tests green; `Cargo.lock` diff reviewed; exact pins
  confirmed (`=0.101.0`); compatibility matrix + baseline log updated.
- **G3 — end-to-end:** manual smoke checklist signed off on a real elevated run (tray + MFT helper →
  scan → results render). Append the baseline-log row with reactor/runtime/rustc versions + date.

## WinUI 3 regressions surfacing through reactor (Risk 4)

Reactor wraps native WinUI 3, so a WinUI regression shows up in our app with no reactor change. The
pinned matrix + append-only baseline log let us bisect: when a behavior breaks, compare against the
last known-good row (reactor/runtime/rustc/date) to decide whether the cause is our code, a reactor
bump, or the underlying WinUI/runtime. Never delete baseline rows — they are the regression history.

## Tray/menu specifics (Risk 6 — our core surface)

A tray-resident cleanup advisor lives or dies on tray + menu behavior. Notification dispatch and
theming were **rewritten in October 2026**, and **menu anchoring is still an open upstream issue** —
precisely our surface. Therefore: tray creation, tray menu anchoring, tray notification, and theme
switch are **mandatory smoke items on every single bump**, and we stay pinned to a reactor version
with acceptable anchoring until the upstream issue is resolved.

## Testing strategy summary

| Layer | What | Automatable? | Where |
|---|---|---|---|
| Unit | `guard` validators, `shell` adapter (fake/mock), SQLite paging | Yes (fast) | `dc-app` tests |
| Smoke binary | bootstrap, lifetime, background round-trip, tray create/drop | Yes (exit code) | `dc-app-smoke` |
| Manual checklist | tray/menu anchoring, theme, island hosting, visual scroll, UAC helper | No (human sign-off) | this doc |

All build/test runs go through `scripts/build.ps1` (MSVC + WinAppSDK env). Never bare `cargo`.
