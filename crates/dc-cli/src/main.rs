//! `dc` — headless CLI for the disk-cleanup advisor.
//!
//! Phase 1 contract (ADR-0001/0004): scan, index, report. NEVER deletes or moves files.
//! Subcommands: volumes / scan / top / diff / scans.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use dc_core::{Db, ScanMode};

#[derive(Parser)]
#[command(
    name = "dc",
    version,
    about = "Disk-cleanup advisor: scan C:/D:, index space usage, suggest cleanups. Never deletes files.",
    long_about = "Scans NTFS volumes via parallel walk, raw $MFT (WizTree method, needs admin), \
                  or subset paths. Stores per-scan SQLite snapshots under data/ and exports \
                  reviewable reports. All cleanup actions are owner-executed; this tool has no \
                  delete capability by design."
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// List fixed volumes: filesystem, capacity, raw-read (MFT) capability.
    Volumes,
    /// Run a scan and store a snapshot in the scan DB.
    Scan {
        /// walk | mft | auto (auto: mft when elevated+NTFS, else walk)
        #[arg(long, default_value = "auto")]
        mode: String,
        /// Drive letters to scan, e.g. --drive CD (default C and D)
        #[arg(long, default_value = "CD")]
        drive: String,
        /// Subset scan: explicit directory roots (overrides --drive)
        #[arg(long)]
        path: Vec<PathBuf>,
        /// Scan database location
        #[arg(long, default_value = "data/scans.db")]
        db: PathBuf,
    },
    /// Largest files (or directories with --dirs) of a scan.
    Top {
        /// How many entries
        #[arg(default_value_t = 30)]
        n: usize,
        /// Scan id (default: latest finished)
        #[arg(long)]
        scan: Option<i64>,
        /// Rank directories by immediate content size instead of files
        #[arg(long)]
        dirs: bool,
        #[arg(long, default_value = "data/scans.db")]
        db: PathBuf,
    },
    /// Compare two scans: totals, new/removed files, fastest growth.
    Diff {
        a: i64,
        b: i64,
        #[arg(long, default_value_t = 15)]
        top: usize,
        #[arg(long, default_value = "data/scans.db")]
        db: PathBuf,
    },
    /// List stored scan snapshots.
    Scans {
        #[arg(long, default_value = "data/scans.db")]
        db: PathBuf,
    },
    /// Export a reviewable report (json | md | ps1). PS1 exports are inert.
    Report {
        /// Scan id (default: latest finished)
        #[arg(long)]
        scan: Option<i64>,
        #[arg(long, default_value_t = 30)]
        top: usize,
        /// json | md | ps1
        #[arg(long, default_value = "md")]
        format: String,
        /// Output directory
        #[arg(long, default_value = "data/reports")]
        out: PathBuf,
        #[arg(long, default_value = "data/scans.db")]
        db: PathBuf,
    },
    /// Optional LLM advisory on a scan report (build with --features llm; needs DASHSCOPE_API_KEY).
    #[cfg(feature = "llm")]
    Advise {
        /// Scan id (default: latest finished)
        #[arg(long)]
        scan: Option<i64>,
        #[arg(long, default_value = "data/scans.db")]
        db: PathBuf,
    },
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn human(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.2} {}", UNITS[u])
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Volumes => {
            let vols = dc_scan::volumes::list_volumes()?;
            println!(
                "{:<6} {:<8} {:>12} {:>12} {:>10}",
                "Drive", "FS", "Total", "Free", "MFT-ready"
            );
            for v in vols {
                println!(
                    "{:<6} {:<8} {:>12} {:>12} {:>10}",
                    format!("{}:", v.drive),
                    v.fs_type,
                    human(v.total_bytes),
                    human(v.free_bytes),
                    if v.raw_read_ok { "yes" } else { "no (run elevated)" }
                );
            }
            if !dc_scan::volumes::is_elevated() {
                println!("\nNote: not elevated — MFT mode unavailable; scans fall back to walk.");
            }
        }

        Cmd::Scan { mode, drive, path, db } => {
            let subset = !path.is_empty();
            let roots: Vec<PathBuf> = if subset {
                path.clone()
            } else {
                drive
                    .chars()
                    .filter(|c| c.is_ascii_alphabetic())
                    .map(|c| PathBuf::from(format!("{}:\\", c.to_ascii_uppercase())))
                    .collect()
            };
            if roots.is_empty() {
                anyhow::bail!("no scan roots given");
            }

            // Resolve mode. auto = MFT only if every target drive is NTFS + raw-readable.
            let chosen = match mode.as_str() {
                "walk" => ScanMode::Walk,
                "mft" => ScanMode::Mft,
                "auto" => {
                    let vols = dc_scan::volumes::list_volumes()?;
                    let all_ready = roots.iter().all(|r| {
                        let d = dc_scan::drive_letter(r).unwrap_or('?');
                        vols.iter()
                            .any(|v| v.drive == d && v.fs_type == "NTFS" && v.raw_read_ok)
                    });
                    if all_ready {
                        ScanMode::Mft
                    } else {
                        eprintln!("auto: MFT unavailable (need elevated + NTFS) — using walk");
                        ScanMode::Walk
                    }
                }
                other => anyhow::bail!("unknown mode '{other}' (walk|mft|auto)"),
            };
            // Subset + mft: derive drive + prefix from the first path; one MFT pass per drive.
            let prefix: Option<String> = if subset && chosen == ScanMode::Mft {
                let d = dc_scan::drive_letter(&roots[0])?;
                if !roots.iter().all(|r| dc_scan::drive_letter(r).map(|c| c == d).unwrap_or(false)) {
                    anyhow::bail!("MFT subset scan supports paths on a single drive only");
                }
                Some(roots[0].to_string_lossy().into_owned())
            } else {
                None
            };

            let db_path = db;
            let db = Db::open(&db_path)?;
            let root_strs: Vec<String> = roots.iter().map(|r| r.to_string_lossy().into_owned()).collect();
            let started = now_unix();
            let scan_id = db.begin_scan(chosen, &root_strs, started)?;
            eprintln!(
                "scan #{scan_id}: mode={} roots={}",
                chosen.as_str(),
                root_strs.join(";")
            );

            let mut writer = db.writer(scan_id);
            let mut count = 0u64;
            let mut pending_errors: Vec<(String, String)> = Vec::new();
            {
                let mut on_entry = |e: dc_core::FileEntry| {
                    count += 1;
                    if count % 200_000 == 0 {
                        eprintln!("  ...{count} entries");
                    }
                    if let Err(err) = writer.push(e) {
                        eprintln!("db write error: {err:#}");
                    }
                };
                // Errors are buffered and flushed after the scan (avoids double &mut writer).
                let mut on_error = |p: String, m: String| {
                    pending_errors.push((p, m));
                };
                if chosen == ScanMode::Mft {
                    // One full MFT pass per distinct drive (prefix filters subsets).
                    let mut drives: Vec<char> = roots
                        .iter()
                        .filter_map(|r| dc_scan::drive_letter(r).ok())
                        .collect();
                    drives.sort_unstable();
                    drives.dedup();
                    for d in drives {
                        let root = PathBuf::from(format!("{d}:\\"));
                        dc_scan::run(ScanMode::Mft, &[root], prefix.as_deref(), &mut on_entry, &mut on_error)?;
                    }
                } else {
                    dc_scan::run(ScanMode::Walk, &roots, None, &mut on_entry, &mut on_error)?;
                }
            }
            for (p, m) in &pending_errors {
                writer.error(p, m)?;
            }
            writer.finish(now_unix())?;
            let meta = db.scan_meta(scan_id)?.context("scan row vanished")?;
            println!(
                "scan #{scan_id} done: {} files, {} dirs, {} total, {} errors, {}s",
                meta.file_count,
                meta.dir_count,
                human(meta.total_bytes),
                meta.error_count,
                meta.finished_at.unwrap_or(started) - started
            );
            println!("DB: {}", db_path.display());
        }

        Cmd::Top { n, scan, dirs, db } => {
            let db = Db::open(&db)?;
            let id = resolve_scan(&db, scan)?;
            if dirs {
                for (i, d) in db.top_dirs(id, n)?.iter().enumerate() {
                    println!("{:>3}. {:>12}  {:>8} files  {}", i + 1, human(d.bytes), d.file_count, d.path);
                }
            } else {
                for (i, f) in db.top_files(id, n)?.iter().enumerate() {
                    println!("{:>3}. {:>12}  {}", i + 1, human(f.size), f.path);
                }
            }
        }

        Cmd::Diff { a, b, top, db } => {
            let db = Db::open(&db)?;
            let d = db.diff(a, b, top)?;
            println!("scan #{a} -> #{b}");
            println!("  total: {} -> {} (delta {})", human(d.total_a), human(d.total_b),
                if d.total_b >= d.total_a { format!("+{}", human(d.total_b - d.total_a)) }
                else { format!("-{}", human(d.total_a - d.total_b)) });
            println!("  files: {} -> {} (added {}, removed {})", d.files_a, d.files_b, d.added_count, d.removed_count);
            println!("  biggest new files:");
            for (p, s) in &d.added_top {
                println!("    {:>12}  {}", human(*s), p);
            }
            println!("  fastest growth:");
            for (p, old, new) in &d.grown_top {
                println!("    {:>12} -> {:>12}  {}", human(*old), human(*new), p);
            }
        }

        Cmd::Scans { db } => {
            let db = Db::open(&db)?;
            println!("{:>4} {:<6} {:>12} {:>9} {:>9} {:>7}  roots", "id", "mode", "total", "files", "dirs", "errors");
            for s in db.scans()? {
                println!(
                    "{:>4} {:<6} {:>12} {:>9} {:>9} {:>7}  {}",
                    s.id, s.mode, human(s.total_bytes), s.file_count, s.dir_count, s.error_count, s.roots
                );
            }
        }

        Cmd::Report { scan, top, format, out, db } => {
            let db = Db::open(&db)?;
            let id = resolve_scan(&db, scan)?;
            let prev = db
                .scans()?
                .into_iter()
                .filter(|s| s.id < id && s.finished_at.is_some())
                .next_back()
                .map(|s| s.id);
            let ctx = dc_engine::ScanContext { db: &db, scan_id: id, prev_scan_id: prev };
            let policy = dc_engine::policy::SafetyPolicy::default();
            // Rules/heuristics catalog is Phase 2 (owner co-design): empty for now.
            let suggestions = dc_engine::evaluate_all(&ctx, &[], &[], &policy)?;
            let data = dc_report::build_report(&db, id, top, suggestions)?;
            let fmt = dc_report::Format::parse(&format)
                .with_context(|| format!("unknown format '{format}' (json|md|ps1)"))?;
            let path = dc_report::write_report(&data, fmt, &out)?;
            println!("report written: {}", path.display());
        }

        #[cfg(feature = "llm")]
        Cmd::Advise { scan, db } => {
            let db = Db::open(&db)?;
            let id = resolve_scan(&db, scan)?;
            let data = dc_report::build_report(&db, id, 30, vec![])?;
            let cfg = dc_llm::LlmConfig::default();
            let advice = dc_llm::advise(&cfg, &data)?;
            println!("{advice}");
        }
    }
    Ok(())
}

fn resolve_scan(db: &Db, scan: Option<i64>) -> Result<i64> {
    match scan {
        Some(id) => {
            db.scan_meta(id)?.context(format!("scan #{id} not found"))?;
            Ok(id)
        }
        None => db.latest_scan()?.context("no finished scans yet — run `dc scan` first"),
    }
}