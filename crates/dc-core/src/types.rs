//! Unified scan types. Every scan mode (walk / MFT / subset) emits the same
//! `FileEntry` shape so downstream code (engine, reports) is mode-agnostic.

use serde::{Deserialize, Serialize};

/// One filesystem entry as observed by a scan. Read-only metadata only.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileEntry {
    /// Absolute path as produced by the scan mode (e.g. `C:\Users\x\file.txt`).
    pub path: String,
    /// Logical size in bytes (directories: 0).
    pub size: u64,
    pub is_dir: bool,
    /// Last modification time, unix seconds (None if unavailable).
    pub modified: Option<i64>,
    /// Win32 file attributes bitfield (0 when the mode cannot provide it, e.g. MFT).
    pub attrs: u32,
    /// NTFS File Record Number — present in MFT mode, None in walk mode.
    pub frn: Option<u64>,
}

/// How a scan was produced. Subset scans are Walk scans with explicit roots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScanMode {
    Walk,
    Mft,
}

impl ScanMode {
    pub fn as_str(self) -> &'static str {
        match self {
            ScanMode::Walk => "walk",
            ScanMode::Mft => "mft",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "walk" => Some(ScanMode::Walk),
            "mft" => Some(ScanMode::Mft),
            _ => None,
        }
    }
}

/// Metadata row for one completed (or running) scan snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanMeta {
    pub id: i64,
    pub mode: String,
    /// Scan roots, joined with `;` (drive roots like `C:\` or subset paths).
    pub roots: String,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub file_count: u64,
    pub dir_count: u64,
    pub total_bytes: u64,
    pub error_count: u64,
}

/// Immediate-content aggregate for one directory (not recursive; see db docs).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirStat {
    pub path: String,
    pub bytes: u64,
    pub file_count: u64,
}

/// How risky it would be to act on a suggestion. Owner approves everything;
/// tiers only guide review order and UI warnings (ADR-0001).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RiskTier {
    /// Regenerable data (caches, temp) — loss is inconvenience only.
    Safe,
    /// Probably disposable but verify first (old downloads, installers).
    Caution,
    /// User data or system components — never suggest without strong evidence.
    Risky,
    /// Not yet classified (engine placeholder).
    Unknown,
}

/// One cleanup suggestion. Pure data: nothing here can execute an action.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Suggestion {
    /// Rule/heuristic that produced this (stable id for tracking across scans).
    pub rule_id: String,
    /// File or directory the suggestion targets.
    pub target: String,
    /// Estimated reclaimable bytes.
    pub est_bytes: u64,
    pub risk: RiskTier,
    /// Human-readable reason.
    pub rationale: String,
    /// Supporting facts (scan ids, sizes, timestamps, growth deltas...).
    pub evidence: Vec<String>,
}

/// Unix seconds from an NTFS timestamp (100ns ticks since 1601-01-01).
pub fn ntfs_ticks_to_unix(ticks: u64) -> Option<i64> {
    const EPOCH_DIFF: u64 = 11_644_473_600_000_000_000;
    if ticks < EPOCH_DIFF {
        return None;
    }
    Some(((ticks - EPOCH_DIFF) / 10_000_000) as i64)
}

/// Unix seconds from std::time::SystemTime.
pub fn systemtime_to_unix(t: std::time::SystemTime) -> Option<i64> {
    t.duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs() as i64)
}