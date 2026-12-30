//! MFT engine — the WizTree method: parse the NTFS Master File Table directly
//! from a READ-ONLY raw volume handle instead of walking directories.
//!
//! Requires: admin (raw volume read) + NTFS. Caller should probe
//! `volumes::can_read_raw` first and fall back to walk mode otherwise.
//!
//! Known limits (documented in docs/SCAN-MODES.md):
//! - Hard-linked files are emitted once (first Win32/Dos $FILE_NAME found);
//!   size is counted once per FRN, which is the physically correct accounting.
//! - Alternate data streams are not enumerated; unnamed $DATA size only.
//! - Win32 attrs are approximated (directory flag only); timestamps come from
//!   $STANDARD_INFORMATION.
//! - Orphan records (broken parent chain) are skipped and counted.

use std::collections::HashMap;
use std::fs::File;

use anyhow::{Context, Result};
use ntfs::structured_values::NtfsFileNamespace;
use ntfs::{Ntfs, NtfsAttributeType, NtfsFileFlags};

use dc_core::types::ntfs_ticks_to_unix;
use dc_core::FileEntry;

use crate::{EntrySink, ErrorSink};

/// Minimal per-record info kept in memory for path reconstruction.
struct Rec {
    name: String,
    parent: u64,
    is_dir: bool,
    size: u64,
    modified: Option<i64>,
}

const ROOT_FRN: u64 = 5;
const META_RECORD_LIMIT: u64 = 16; // records 0..15 are NTFS metafiles (except root 5)

pub fn scan_mft(
    drive: char,
    prefix: Option<&str>,
    entries: EntrySink<'_>,
    errors: ErrorSink<'_>,
) -> Result<()> {
    let path = format!("\\\\.\\{drive}:");
    let file = File::open(&path).with_context(|| {
        format!("opening raw volume {path} (MFT mode needs an elevated shell and NTFS)")
    })?;
    // Raw volume reads must be sector-aligned (offset AND length); the `ntfs`
    // crate issues byte-level reads via binrw, so we interpose an aligned,
    // block-cached reader. A plain BufReader lets unaligned fills through and
    // Windows rejects them with ERROR_INVALID_PARAMETER (os error 87).
    // A raw volume handle reports 0 length via File::metadata(); size the aligned
    // reader from the filesystem (GetDiskFreeSpaceExW) so it knows where EOF is.
    // Without this the reader's size is 0 and the first boot-sector read fails with
    // "failed to fill whole buffer".
    let vol_size = crate::volumes::volume_total_bytes(drive);
    if vol_size == 0 {
        anyhow::bail!("cannot determine size of volume {drive}: (GetDiskFreeSpaceExW returned 0)");
    }
    let mut r = crate::aligned::for_volume(file, vol_size);

    let ntfs = Ntfs::new(&mut r).context("parsing NTFS boot sector (is this volume NTFS?)")?;
    let record_size = ntfs.file_record_size() as u64;

    // $MFT itself is record 0; its unnamed $DATA size gives the table length.
    let mft_file = ntfs.file(&mut r, 0).context("reading $MFT record 0")?;
    let mft_bytes = mft_file
        .attributes_raw()
        .filter_map(|a| a.ok())
        .find(|a| a.ty().map(|t| t == NtfsAttributeType::Data).unwrap_or(false))
        .map(|a| a.value_length())
        .context("$MFT has no $DATA attribute")?;
    let record_count = mft_bytes / record_size;

    // Pass 1: collect name/parent/size for every in-use record.
    let mut recs: HashMap<u64, Rec> = HashMap::new();
    let mut invalid = 0u64;
    for n in 0..record_count {
        if n < META_RECORD_LIMIT && n != ROOT_FRN {
            continue;
        }
        let f = match ntfs.file(&mut r, n) {
            Ok(f) => f,
            Err(_) => {
                invalid += 1;
                continue;
            }
        };
        if !f.flags().contains(NtfsFileFlags::IN_USE) {
            continue;
        }
        // Prefer Win32 names, then Dos (8.3), then any namespace.
        let name_attr = f
            .name(&mut r, Some(NtfsFileNamespace::Win32), None)
            .or_else(|| f.name(&mut r, Some(NtfsFileNamespace::Dos), None))
            .or_else(|| f.name(&mut r, None, None));
        let name_attr = match name_attr {
            Some(Ok(n)) => n,
            _ => continue, // no usable $FILE_NAME (metafile etc.)
        };
        let name = match name_attr.name().to_string() {
            Ok(s) => s,
            Err(_) => continue,
        };
        let parent = name_attr.parent_directory_reference().file_record_number();
        let is_dir = f.is_directory();

        let size = if is_dir {
            0
        } else {
            match f.data(&mut r, "") {
                Some(Ok(item)) => item.to_attribute().map(|a| a.value_length()).unwrap_or(0),
                _ => 0,
            }
        };
        let modified = f
            .info()
            .ok()
            .and_then(|si| ntfs_ticks_to_unix(si.modification_time().nt_timestamp()));

        recs.insert(n, Rec { name, parent, is_dir, size, modified });
    }

    // Pass 2: reconstruct paths via parent-FRN chains (memoized, cycle-guarded).
    let mut cache: HashMap<u64, Option<String>> = HashMap::new();
    let root_path = format!("{drive}:\\");
    cache.insert(ROOT_FRN, Some(root_path.clone()));

    let prefix_lc = prefix.map(|p| p.to_lowercase());
    let mut orphans = 0u64;
    let frns: Vec<u64> = recs.keys().copied().collect();
    for n in frns {
        let path = match resolve_path(n, &recs, &mut cache, &root_path) {
            Some(p) => p,
            None => {
                orphans += 1;
                continue;
            }
        };
        if let Some(pfx) = &prefix_lc {
            if !path.to_lowercase().starts_with(pfx) {
                continue;
            }
        }
        let rec = &recs[&n];
        entries(FileEntry {
            path,
            size: rec.size,
            is_dir: rec.is_dir,
            modified: rec.modified,
            attrs: if rec.is_dir { 0x10 } else { 0 },
            frn: Some(n),
        });
    }

    if invalid > 0 {
        errors(format!("{drive}:"), format!("{invalid} unreadable/invalid MFT records skipped"));
    }
    if orphans > 0 {
        errors(format!("{drive}:"), format!("{orphans} orphan records (broken parent chain) skipped"));
    }
    Ok(())
}

/// Iterative parent-chain walk with memoization; None for orphans/cycles.
fn resolve_path(
    frn: u64,
    recs: &HashMap<u64, Rec>,
    cache: &mut HashMap<u64, Option<String>>,
    root_path: &str,
) -> Option<String> {
    if let Some(c) = cache.get(&frn) {
        return c.clone();
    }
    let mut chain: Vec<(u64, String)> = Vec::new();
    let mut cur = frn;
    let base = loop {
        if let Some(c) = cache.get(&cur) {
            break c.clone();
        }
        if cur == ROOT_FRN {
            break Some(root_path.to_string());
        }
        match recs.get(&cur) {
            Some(rec) => {
                chain.push((cur, rec.name.clone()));
                cur = rec.parent;
            }
            None => break None,
        }
        if chain.len() > 4096 {
            break None; // cycle or absurd depth
        }
    };
    let mut acc = base;
    for (f, name) in chain.into_iter().rev() {
        acc = acc.map(|p| {
            if p.ends_with('\\') {
                format!("{p}{name}")
            } else {
                format!("{p}\\{name}")
            }
        });
        cache.insert(f, acc.clone());
    }
    acc
}