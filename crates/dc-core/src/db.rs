//! SQLite scan storage: one snapshot per scan, diffable across scans.
//!
//! Tables: `scans`, `files`, `dir_stats`, `scan_errors`.
//! `dir_stats` holds IMMEDIATE-content aggregates per directory (sum of direct
//! child file sizes), accumulated in memory during the scan and flushed at the
//! end. Recursive rollups are a query-time concern for later phases.
//!
//! This module writes ONLY to its own database file. No scanned path is ever
//! opened for writing (ADR-0004).

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, Result};
use rusqlite::{params, Connection};

use crate::types::{DirStat, FileEntry, ScanMeta, ScanMode};

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS scans(
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    mode         TEXT NOT NULL,
    roots        TEXT NOT NULL,
    started_at   INTEGER NOT NULL,
    finished_at  INTEGER,
    file_count   INTEGER NOT NULL DEFAULT 0,
    dir_count    INTEGER NOT NULL DEFAULT 0,
    total_bytes  INTEGER NOT NULL DEFAULT 0,
    error_count  INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS files(
    scan_id  INTEGER NOT NULL,
    path     TEXT NOT NULL,
    size     INTEGER NOT NULL,
    is_dir   INTEGER NOT NULL,
    modified INTEGER,
    attrs    INTEGER NOT NULL DEFAULT 0,
    frn      INTEGER,
    PRIMARY KEY(scan_id, path)
);
CREATE TABLE IF NOT EXISTS dir_stats(
    scan_id    INTEGER NOT NULL,
    path       TEXT NOT NULL,
    bytes      INTEGER NOT NULL,
    file_count INTEGER NOT NULL,
    PRIMARY KEY(scan_id, path)
);
CREATE TABLE IF NOT EXISTS scan_errors(
    scan_id INTEGER NOT NULL,
    path    TEXT NOT NULL,
    message TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_files_size ON files(scan_id, size DESC);
"#;

pub struct Db {
    conn: Connection,
}

impl Db {
    /// Open (creating if needed) the scan database. Parent dirs are created.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating db dir {}", parent.display()))?;
        }
        let conn = Connection::open(path)
            .with_context(|| format!("opening scan db {}", path.display()))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "temp_store", "MEMORY")?;
        conn.pragma_update(None, "cache_size", -65536)?; // 64 MiB page cache
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn })
    }

    /// Register a new scan snapshot; returns its id.
    pub fn begin_scan(&self, mode: ScanMode, roots: &[String], started_at: i64) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO scans(mode, roots, started_at) VALUES(?1, ?2, ?3)",
            params![mode.as_str(), roots.join(";"), started_at],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn writer(&self, scan_id: i64) -> ScanWriter<'_> {
        ScanWriter {
            db: self,
            scan_id,
            buf: Vec::with_capacity(4096),
            dirs: HashMap::new(),
            file_count: 0,
            dir_count: 0,
            total_bytes: 0,
            error_count: 0,
        }
    }

    pub fn latest_scan(&self) -> Result<Option<i64>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id FROM scans WHERE finished_at IS NOT NULL ORDER BY id DESC LIMIT 1")?;
        let mut rows = stmt.query([])?;
        Ok(rows.next()?.map(|r| r.get(0)).transpose()?)
    }

    pub fn scans(&self) -> Result<Vec<ScanMeta>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, mode, roots, started_at, finished_at, file_count, dir_count, total_bytes, error_count \
             FROM scans ORDER BY id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(ScanMeta {
                id: r.get(0)?,
                mode: r.get(1)?,
                roots: r.get(2)?,
                started_at: r.get(3)?,
                finished_at: r.get(4)?,
                file_count: r.get::<_, i64>(5)? as u64,
                dir_count: r.get::<_, i64>(6)? as u64,
                total_bytes: r.get::<_, i64>(7)? as u64,
                error_count: r.get::<_, i64>(8)? as u64,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn scan_meta(&self, id: i64) -> Result<Option<ScanMeta>> {
        Ok(self.scans()?.into_iter().find(|s| s.id == id))
    }

    /// Largest files of a scan (directories excluded).
    pub fn top_files(&self, scan_id: i64, n: usize) -> Result<Vec<FileEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT path, size, is_dir, modified, attrs, frn FROM files \
             WHERE scan_id = ?1 AND is_dir = 0 ORDER BY size DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![scan_id, n as i64], |r| {
            Ok(FileEntry {
                path: r.get(0)?,
                size: r.get::<_, i64>(1)? as u64,
                is_dir: r.get::<_, i64>(2)? != 0,
                modified: r.get(3)?,
                attrs: r.get::<_, i64>(4)? as u32,
                frn: r.get::<_, Option<i64>>(5)?.map(|v| v as u64),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Directories ranked by immediate content size.
    pub fn top_dirs(&self, scan_id: i64, n: usize) -> Result<Vec<DirStat>> {
        let mut stmt = self.conn.prepare(
            "SELECT path, bytes, file_count FROM dir_stats \
             WHERE scan_id = ?1 ORDER BY bytes DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![scan_id, n as i64], |r| {
            Ok(DirStat {
                path: r.get(0)?,
                bytes: r.get::<_, i64>(1)? as u64,
                file_count: r.get::<_, i64>(2)? as u64,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn errors(&self, scan_id: i64, limit: usize) -> Result<Vec<(String, String)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT path, message FROM scan_errors WHERE scan_id = ?1 LIMIT ?2")?;
        let rows = stmt.query_map(params![scan_id, limit as i64], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Compare two scans: totals, added/removed counts, biggest new and grown files.
    /// Paths are matched exactly; case differences between scan modes can cause
    /// false add/remove pairs (documented in SCAN-MODES.md).
    pub fn diff(&self, a: i64, b: i64, top_n: usize) -> Result<DiffReport> {
        let total = |id: i64| -> Result<i64> {
            Ok(self.conn.query_row(
                "SELECT COALESCE(SUM(size),0) FROM files WHERE scan_id = ?1 AND is_dir = 0",
                params![id],
                |r| r.get(0),
            )?)
        };
        let count = |id: i64| -> Result<i64> {
            Ok(self.conn.query_row(
                "SELECT COUNT(*) FROM files WHERE scan_id = ?1 AND is_dir = 0",
                params![id],
                |r| r.get(0),
            )?)
        };
        let (ta, tb, ca, cb) = (total(a)?, total(b)?, count(a)?, count(b)?);

        let mut added_stmt = self.conn.prepare(
            "SELECT b.path, b.size FROM files b \
             LEFT JOIN files a ON a.path = b.path AND a.scan_id = ?1 \
             WHERE b.scan_id = ?2 AND b.is_dir = 0 AND a.path IS NULL \
             ORDER BY b.size DESC LIMIT ?3",
        )?;
        let added_top: Vec<(String, u64)> = added_stmt
            .query_map(params![a, b, top_n as i64], |r| {
                Ok((r.get(0)?, r.get::<_, i64>(1)? as u64))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let mut grown_stmt = self.conn.prepare(
            "SELECT b.path, a.size, b.size FROM files b \
             JOIN files a ON a.path = b.path AND a.scan_id = ?1 \
             WHERE b.scan_id = ?2 AND b.is_dir = 0 AND b.size > a.size \
             ORDER BY (b.size - a.size) DESC LIMIT ?3",
        )?;
        let grown_top: Vec<(String, u64, u64)> = grown_stmt
            .query_map(params![a, b, top_n as i64], |r| {
                Ok((r.get(0)?, r.get::<_, i64>(1)? as u64, r.get::<_, i64>(2)? as u64))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let added_count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM files b LEFT JOIN files a ON a.path = b.path AND a.scan_id = ?1 \
             WHERE b.scan_id = ?2 AND b.is_dir = 0 AND a.path IS NULL",
            params![a, b],
            |r| r.get(0),
        )?;
        let removed_count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM files a LEFT JOIN files b ON b.path = a.path AND b.scan_id = ?2 \
             WHERE a.scan_id = ?1 AND a.is_dir = 0 AND b.path IS NULL",
            params![a, b],
            |r| r.get(0),
        )?;

        Ok(DiffReport {
            scan_a: a,
            scan_b: b,
            total_a: ta as u64,
            total_b: tb as u64,
            files_a: ca as u64,
            files_b: cb as u64,
            added_count: added_count as u64,
            removed_count: removed_count as u64,
            added_top,
            grown_top,
        })
    }
}

/// Growth comparison between two scans (see `Db::diff`).
#[derive(Debug, Clone, serde::Serialize)]
pub struct DiffReport {
    pub scan_a: i64,
    pub scan_b: i64,
    pub total_a: u64,
    pub total_b: u64,
    pub files_a: u64,
    pub files_b: u64,
    pub added_count: u64,
    pub removed_count: u64,
    /// (path, size) of the largest files present only in scan B.
    pub added_top: Vec<(String, u64)>,
    /// (path, old_size, new_size) of the fastest-growing files.
    pub grown_top: Vec<(String, u64, u64)>,
}

/// Buffered batch writer for one scan. Push entries, then `finish()`.
pub struct ScanWriter<'a> {
    db: &'a Db,
    scan_id: i64,
    buf: Vec<FileEntry>,
    /// parent dir -> (immediate bytes, immediate file count)
    dirs: HashMap<String, (u64, u64)>,
    file_count: u64,
    dir_count: u64,
    total_bytes: u64,
    error_count: u64,
}

impl ScanWriter<'_> {
    pub fn push(&mut self, e: FileEntry) -> Result<()> {
        if e.is_dir {
            self.dir_count += 1;
        } else {
            self.file_count += 1;
            self.total_bytes += e.size;
            if let Some(parent) = parent_dir(&e.path) {
                let acc = self.dirs.entry(parent).or_insert((0, 0));
                acc.0 += e.size;
                acc.1 += 1;
            }
        }
        self.buf.push(e);
        if self.buf.len() >= 4096 {
            self.flush()?;
        }
        Ok(())
    }

    pub fn error(&mut self, path: &str, message: &str) -> Result<()> {
        self.error_count += 1;
        self.db.conn.execute(
            "INSERT INTO scan_errors(scan_id, path, message) VALUES(?1, ?2, ?3)",
            params![self.scan_id, path, message],
        )?;
        Ok(())
    }

    fn flush(&mut self) -> Result<()> {
        if self.buf.is_empty() {
            return Ok(());
        }
        let tx = self.db.conn.unchecked_transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO files(scan_id, path, size, is_dir, modified, attrs, frn) \
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            for e in self.buf.drain(..) {
                stmt.execute(params![
                    self.scan_id,
                    e.path,
                    e.size as i64,
                    e.is_dir as i64,
                    e.modified,
                    e.attrs as i64,
                    e.frn.map(|v| v as i64),
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Flush remaining entries + dir aggregates, finalize the scan row.
    pub fn finish(mut self, finished_at: i64) -> Result<ScanMeta> {
        self.flush()?;
        let tx = self.db.conn.unchecked_transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO dir_stats(scan_id, path, bytes, file_count) VALUES(?1, ?2, ?3, ?4)",
            )?;
            for (path, (bytes, count)) in &self.dirs {
                stmt.execute(params![self.scan_id, path, *bytes as i64, *count as i64])?;
            }
        }
        tx.commit()?;
        self.db.conn.execute(
            "UPDATE scans SET finished_at = ?2, file_count = ?3, dir_count = ?4, \
             total_bytes = ?5, error_count = ?6 WHERE id = ?1",
            params![
                self.scan_id,
                finished_at,
                self.file_count as i64,
                self.dir_count as i64,
                self.total_bytes as i64,
                self.error_count as i64
            ],
        )?;
        Ok(ScanMeta {
            id: self.scan_id,
            mode: String::new(), // filled by caller from scan_meta if needed
            roots: String::new(),
            started_at: 0,
            finished_at: Some(finished_at),
            file_count: self.file_count,
            dir_count: self.dir_count,
            total_bytes: self.total_bytes,
            error_count: self.error_count,
        })
    }
}

/// Parent directory of a Windows-style absolute path string.
fn parent_dir(path: &str) -> Option<String> {
    let idx = path.rfind(['\\', '/'])?;
    if idx == 2 && path.as_bytes().get(1) == Some(&b':') {
        // "C:\file" -> root "C:\"
        return Some(path[..3].to_string());
    }
    if idx == 0 {
        return None;
    }
    Some(path[..idx].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parent_dir_windows() {
        assert_eq!(parent_dir(r"C:\a\b.txt").as_deref(), Some(r"C:\a"));
        assert_eq!(parent_dir(r"C:\file.txt").as_deref(), Some(r"C:\"));
        assert_eq!(parent_dir(r"C:\a\b\c").as_deref(), Some(r"C:\a\b"));
    }

    #[test]
    fn roundtrip_and_diff() -> Result<()> {
        // Writes stay under the project dir (owner rule): data/test-tmp is gitignored.
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/test-tmp")
            .join(format!("core-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let db = Db::open(&dir.join("t.db"))?;

        let id1 = db.begin_scan(ScanMode::Walk, &["C:\\".into()], 100)?;
        let mut w = db.writer(id1);
        w.push(FileEntry { path: r"C:\a\x.bin".into(), size: 100, is_dir: false, modified: Some(1), attrs: 0, frn: None })?;
        w.push(FileEntry { path: r"C:\a\y.bin".into(), size: 50, is_dir: false, modified: Some(1), attrs: 0, frn: None })?;
        w.push(FileEntry { path: r"C:\a".into(), size: 0, is_dir: true, modified: None, attrs: 16, frn: None })?;
        w.finish(110)?;

        let id2 = db.begin_scan(ScanMode::Walk, &["C:\\".into()], 200)?;
        let mut w = db.writer(id2);
        w.push(FileEntry { path: r"C:\a\x.bin".into(), size: 300, is_dir: false, modified: Some(2), attrs: 0, frn: None })?;
        w.push(FileEntry { path: r"C:\a\new.bin".into(), size: 500, is_dir: false, modified: Some(2), attrs: 0, frn: None })?;
        w.finish(210)?;

        let top = db.top_files(id2, 10)?;
        assert_eq!(top[0].path, r"C:\a\new.bin");
        let dirs = db.top_dirs(id1, 10)?;
        assert_eq!(dirs[0].path, r"C:\a");
        assert_eq!(dirs[0].bytes, 150);

        let d = db.diff(id1, id2, 10)?;
        assert_eq!(d.total_a, 150);
        assert_eq!(d.total_b, 800);
        assert_eq!(d.added_count, 1);
        assert_eq!(d.removed_count, 1);
        assert_eq!(d.grown_top[0].0, r"C:\a\x.bin");
        assert_eq!(db.latest_scan()?, Some(id2));

        // Test artifacts live in OS temp; leave cleanup to the OS/owner (no auto-delete rule).
        Ok(())
    }
}