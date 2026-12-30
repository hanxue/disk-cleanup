# Scan modes — how each engine works, limits, elevation

All modes emit the same `dc_core::FileEntry` shape into per-scan SQLite snapshots
(`data/scans.db`). Downstream code (engine, reports) is mode-agnostic.

## 1. walk (also serves subset scans)
- Crate: `dc-scan::walk`, built on `jwalk` (rayon-parallel directory traversal).
- Roots: drive roots (`C:\`, `D:\`) for full scans, or explicit directories for subset scans
  (`dc scan --path D:\some\dir`).
- Never follows symlinks/junctions (`follow_links(false)`); reparse-point entries are recorded
  with their own metadata but not traversed.
- Per-entry errors (access denied, vanished files) are recorded in `scan_errors` and the scan
  continues. A full C: walk as non-admin will have many access-denied dirs — expected.
- Sizes: logical file size (`metadata.len()`), dirs = 0. Timestamps: Win32 last-write time.
- Cost: O(files) syscalls; minutes on a full system drive. No elevation needed.

## 2. mft — the WizTree method
- Crate: `dc-scan::mft`, built on the `ntfs` crate.
- Opens `\\.\C:` / `\\.\D:` as a READ-ONLY raw volume handle behind a **sector-aligned block
  reader** (`dc-scan::aligned`, 4 MiB blocks via `seek_read`), validates the NTFS boot sector,
  locates `$MFT` (record 0) and enumerates every file record.
  - Why aligned: raw volume handles reject reads whose offset/length aren't sector-aligned with
    `ERROR_INVALID_PARAMETER` (os error 87). The `ntfs` crate reads via binrw byte-level calls, and
    a plain `BufReader` lets unaligned fills through — this panicked mid boot-sector parse. The
    adapter issues only 4096-aligned block reads and serves byte ranges from cache (regression
    tests in `aligned.rs` enforce alignment via a fake volume that fails unaligned reads).
- Pass 1: for each in-use record collect name (prefer Win32 namespace, then Dos 8.3),
  parent FRN (from `$FILE_NAME`), size (unnamed `$DATA` attribute `data_size`),
  mtime (`$STANDARD_INFORMATION`). Records 0–15 are NTFS metafiles and skipped (except root, FRN 5).
- Pass 2: reconstruct full paths by walking parent-FRN chains with memoization and a
  4096-deep cycle guard. Orphans (broken chains) are skipped and counted.
- Cost: ~1 GB sequential read per million records; typically seconds, not minutes.
- **Requires admin + NTFS.** Probe: `dc volumes` shows `MFT-ready` per drive
  (`volumes::can_read_raw` tries the raw handle). `--mode auto` uses MFT only when every
  target drive is NTFS and raw-readable, else falls back to walk with a notice.
- Subset with MFT: `dc scan --mode mft --path C:\Users\x\Downloads` parses the whole drive
  MFT once, then filters by path prefix (single drive per scan).

### MFT accounting limits (documented, deliberate)
- Hard links: emitted once per FRN (first Win32/Dos name); size counted once — physically
  correct, but a walk scan counts each link path. Cross-mode diffs can show false add/remove.
- Alternate data streams: not enumerated; unnamed `$DATA` only.
- Win32 attribute bits: approximated (directory flag only); `attrs` is 0/0x10 in MFT mode.
- `$FILE_NAME` fallback sizes not used; `$DATA.data_size` is authoritative for logical size.
- Deleted-but-in-MFT records: skipped via IN_USE flag.
- Path case comes from `$FILE_NAME` as stored; walk case comes from directory enumeration.
  Exact-path diff joins can mismatch on case differences between modes (M1 limitation).

## 3. subset
- Walk-rooted at owner-specified paths (default), or MFT prefix-filtered (`--mode mft`).
- Same DB snapshot shape; `roots` column records the subset paths.

## Elevation story
- Dev shell is normally non-admin. `dc volumes` reports capability; scans fall back gracefully.
- To run MFT: elevated pwsh (`Start-Process pwsh -Verb RunAs`), then `dc scan --mode mft`.
- Future tray app (Phase 4): launches an elevated scan helper via UAC; the app itself stays
  non-elevated. Nothing in the current code requests or performs elevation automatically.

## Verification recipe (heavy I/O stays in scripts)
```pwsh
# walk a fixture, then compare DB counts against filesystem truth
pwsh -File scripts/build.ps1 run -p dc-cli -- scan --mode walk --path data/test-tmp/walk-fixture
pwsh -File scripts/build.ps1 run -p dc-cli -- top 10
# elevated MFT smoke (owner runs in elevated terminal):
#   dc scan --mode mft --drive D ; dc top 20 ; dc scans
```