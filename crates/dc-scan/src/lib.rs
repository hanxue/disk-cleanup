//! dc-scan — read-only filesystem scanning.
//!
//! Three modes, one output shape (`dc_core::FileEntry`):
//! - `walk`: parallel directory traversal (jwalk), also used for subset scans.
//! - `mft`: raw $MFT parse (WizTree method) — needs admin + NTFS.
//! - subset: walk rooted at explicit paths (or MFT filtered by path prefix).
//!
//! Safety contract (ADR-0004): every handle opened here is READ-ONLY.
//! This crate never writes, moves or deletes anything on scanned volumes.

pub mod aligned;
pub mod mft;
pub mod volumes;
pub mod walk;

use std::path::PathBuf;

use dc_core::{FileEntry, ScanMode};

/// Sink callbacks: entries and non-fatal errors are streamed, never buffered whole.
pub type EntrySink<'a> = &'a mut dyn FnMut(FileEntry);
pub type ErrorSink<'a> = &'a mut dyn FnMut(String, String);

/// Run a scan. `roots` are drive roots (`C:\`) or subset directories.
/// MFT mode accepts exactly one drive root; subset filtering uses `prefix`.
pub fn run(
    mode: ScanMode,
    roots: &[PathBuf],
    prefix: Option<&str>,
    entries: EntrySink<'_>,
    errors: ErrorSink<'_>,
) -> anyhow::Result<()> {
    match mode {
        ScanMode::Walk => walk::scan_walk(roots, entries, errors),
        ScanMode::Mft => {
            let root = roots
                .first()
                .ok_or_else(|| anyhow::anyhow!("MFT mode needs a drive root"))?;
            let drive = drive_letter(root)?;
            mft::scan_mft(drive, prefix, entries, errors)
        }
    }
}

/// Extract `C` from a root like `C:\` or `C:`.
pub fn drive_letter(root: &std::path::Path) -> anyhow::Result<char> {
    let s = root.to_string_lossy();
    let mut chars = s.chars();
    let c = chars
        .next()
        .filter(|c| c.is_ascii_alphabetic())
        .ok_or_else(|| anyhow::anyhow!("not a drive root: {s}"))?;
    if chars.next() != Some(':') {
        anyhow::bail!("not a drive root: {s}");
    }
    Ok(c.to_ascii_uppercase())
}