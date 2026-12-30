//! dc-core — domain types + SQLite scan storage.
//!
//! Safety contract (ADR-0004): this crate only reads filesystem metadata (via dc-scan)
//! and writes its OWN database under `data/`. It exposes no delete/move/rename API
//! and must never grow one.

pub mod db;
pub mod types;

pub use db::{Db, DiffReport, ScanWriter};
pub use types::{DirStat, FileEntry, RiskTier, ScanMeta, ScanMode, Suggestion};