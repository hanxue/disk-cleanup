//! dc-report — export scan findings + suggestions for OWNER review.
//!
//! Formats: JSON (machine), Markdown (human), PS1 (inert suggestion script).
//! The PS1 export contains NO active deletion commands — every destructive
//! line is commented out; the owner uncomments/executes manually (ADR-0001/0004).
//! This crate writes only under its output directory (default data/reports/).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use dc_core::{Db, DiffReport, DirStat, FileEntry, ScanMeta, Suggestion};

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct ReportData {
    pub meta: ScanMeta,
    pub top_files: Vec<FileEntry>,
    pub top_dirs: Vec<DirStat>,
    pub suggestions: Vec<Suggestion>,
    pub diff: Option<DiffReport>,
}

/// Assemble a report from the scan DB. Suggestions come from dc-engine (empty until Phase 2).
pub fn build_report(
    db: &Db,
    scan_id: i64,
    top_n: usize,
    suggestions: Vec<Suggestion>,
) -> Result<ReportData> {
    let meta = db
        .scan_meta(scan_id)?
        .with_context(|| format!("scan #{scan_id} not found"))?;
    let prev = db
        .scans()?
        .into_iter()
        .filter(|s| s.id < scan_id && s.finished_at.is_some())
        .next_back()
        .map(|s| s.id);
    let diff = match prev {
        Some(p) => Some(db.diff(p, scan_id, top_n)?),
        None => None,
    };
    Ok(ReportData {
        meta,
        top_files: db.top_files(scan_id, top_n)?,
        top_dirs: db.top_dirs(scan_id, top_n)?,
        suggestions,
        diff,
    })
}

pub fn to_json(data: &ReportData) -> Result<String> {
    Ok(serde_json::to_string_pretty(data)?)
}

fn human(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 { format!("{bytes} B") } else { format!("{v:.2} {}", UNITS[u]) }
}

pub fn to_markdown(data: &ReportData) -> String {
    let m = &data.meta;
    let mut s = String::new();
    s.push_str(&format!("# Disk scan report — scan #{}\n\n", m.id));
    s.push_str(&format!(
        "- mode: `{}`  roots: `{}`\n- files: {}  dirs: {}  total: {}  errors: {}\n\n",
        m.mode, m.roots, m.file_count, m.dir_count, human(m.total_bytes), m.error_count
    ));
    s.push_str("## Cleanup suggestions\n\n");
    if data.suggestions.is_empty() {
        s.push_str("_None yet — the rules/heuristics catalog is Phase 2 (owner co-design)._\n\n");
    } else {
        s.push_str("| Rule | Risk | Est. reclaim | Target | Rationale |\n|---|---|---|---|---|\n");
        for sg in &data.suggestions {
            s.push_str(&format!(
                "| {} | {:?} | {} | `{}` | {} |\n",
                sg.rule_id, sg.risk, human(sg.est_bytes), sg.target, sg.rationale
            ));
        }
        s.push('\n');
    }
    s.push_str(&format!("## Top {} largest files\n\n", data.top_files.len()));
    for f in &data.top_files {
        s.push_str(&format!("- {} — `{}`\n", human(f.size), f.path));
    }
    s.push_str(&format!("\n## Top {} directories (immediate content)\n\n", data.top_dirs.len()));
    for d in &data.top_dirs {
        s.push_str(&format!("- {} ({} files) — `{}`\n", human(d.bytes), d.file_count, d.path));
    }
    if let Some(d) = &data.diff {
        s.push_str(&format!("\n## Growth vs scan #{}\n\n", d.scan_a));
        s.push_str(&format!(
            "- total: {} -> {} ; files added: {} removed: {}\n",
            human(d.total_a), human(d.total_b), d.added_count, d.removed_count
        ));
        for (p, old, new) in &d.grown_top {
            s.push_str(&format!("- grew {} -> {} — `{}`\n", human(*old), human(*new), p));
        }
    }
    s
}

/// Inert PowerShell suggestion artifact. ALL destructive lines are commented.
/// The owner reviews, uncomments selectively, and runs manually.
pub fn to_ps1(data: &ReportData) -> String {
    let mut s = String::new();
    s.push_str("# ============================================================\n");
    s.push_str("# disk-cleanup advisor — SUGGESTION ARTIFACT (INERT)\n");
    s.push_str("# This script deletes NOTHING as written. Every Remove-Item line\n");
    s.push_str("# is commented out. Review each target, uncomment ONLY what you\n");
    s.push_str("# approve, and run manually. Prefer Recycle Bin moves over deletes.\n");
    s.push_str(&format!("# Source: scan #{} (mode {}, roots {})\n", data.meta.id, data.meta.mode, data.meta.roots));
    s.push_str("# ============================================================\n\n");
    if data.suggestions.is_empty() {
        s.push_str("# No suggestions yet (rules catalog is Phase 2).\n");
        s.push_str("# Raw findings below are informational only.\n\n");
    }
    for sg in &data.suggestions {
        s.push_str(&format!(
            "# [{}] risk={:?} est={} — {}\n# Remove-Item -LiteralPath '{}' -Recurse -WhatIf\n\n",
            sg.rule_id, sg.risk, human(sg.est_bytes), sg.rationale, sg.target.replace('\'', "''")
        ));
    }
    s.push_str("# --- informational: largest files (NOT suggestions) ---\n");
    for f in data.top_files.iter().take(20) {
        s.push_str(&format!("# {:>12}  {}\n", human(f.size), f.path));
    }
    s
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Json,
    Markdown,
    Ps1,
}

impl Format {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "json" => Some(Format::Json),
            "md" | "markdown" => Some(Format::Markdown),
            "ps1" => Some(Format::Ps1),
            _ => None,
        }
    }
    fn ext(self) -> &'static str {
        match self {
            Format::Json => "json",
            Format::Markdown => "md",
            Format::Ps1 => "ps1",
        }
    }
}

/// Write the report under `out_dir` (created if needed). Returns the file path.
pub fn write_report(data: &ReportData, format: Format, out_dir: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(out_dir)
        .with_context(|| format!("creating report dir {}", out_dir.display()))?;
    let content = match format {
        Format::Json => to_json(data)?,
        Format::Markdown => to_markdown(data),
        Format::Ps1 => to_ps1(data),
    };
    let path = out_dir.join(format!("scan-{}-report.{}", data.meta.id, format.ext()));
    std::fs::write(&path, content).with_context(|| format!("writing {}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> ReportData {
        ReportData {
            meta: ScanMeta {
                id: 1, mode: "walk".into(), roots: "C:\\".into(),
                started_at: 0, finished_at: Some(1),
                file_count: 1, dir_count: 0, total_bytes: 100, error_count: 0,
            },
            top_files: vec![FileEntry {
                path: r"C:\big.bin".into(), size: 100, is_dir: false,
                modified: None, attrs: 0, frn: None,
            }],
            top_dirs: vec![],
            suggestions: vec![Suggestion {
                rule_id: "test.rule".into(),
                target: r"C:\Users\x\AppData\Local\Temp\junk.tmp".into(),
                est_bytes: 100, risk: dc_core::RiskTier::Safe,
                rationale: "temp junk".into(), evidence: vec![],
            }],
            diff: None,
        }
    }

    #[test]
    fn ps1_is_inert() {
        let ps1 = to_ps1(&sample());
        // No active Remove-Item: every occurrence must be on a comment line.
        for line in ps1.lines() {
            if line.contains("Remove-Item") {
                assert!(line.trim_start().starts_with('#'), "active destructive line: {line}");
            }
        }
    }

    #[test]
    fn json_roundtrip() -> Result<()> {
        let data = sample();
        let json = to_json(&data)?;
        let v: serde_json::Value = serde_json::from_str(&json)?;
        assert_eq!(v["meta"]["id"], 1);
        assert_eq!(v["suggestions"][0]["risk"], "safe");
        Ok(())
    }
}