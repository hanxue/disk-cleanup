//! dc-engine — suggestion production contracts.
//!
//! IMPORTANT (owner directive, ADR roadmap Phase 2): this crate deliberately
//! contains NO rules or heuristics content yet. Only the contracts, the safety
//! policy skeleton, and the evaluation runner exist. Rule catalog design is a
//! workshop with the owner, informed by real scan findings.
//!
//! Safety contract (ADR-0004): the engine only READS the scan DB and emits
//! `Suggestion` data. It has no capability to delete, move or modify anything.

pub mod policy;

use anyhow::Result;
use dc_core::{Db, Suggestion};

/// Read-only view of one scan (plus optional previous scan for growth heuristics).
pub struct ScanContext<'a> {
    pub db: &'a Db,
    pub scan_id: i64,
    /// Previous scan for diff-based heuristics, if available.
    pub prev_scan_id: Option<i64>,
}

impl ScanContext<'_> {
    /// Convenience: growth report vs the previous scan (None if no previous).
    pub fn diff(&self, top_n: usize) -> Result<Option<dc_core::DiffReport>> {
        match self.prev_scan_id {
            Some(prev) => Ok(Some(self.db.diff(prev, self.scan_id, top_n)?)),
            None => Ok(None),
        }
    }
}

/// A deterministic, owner-auditable cleanup rule (e.g. "Windows temp files older than N days").
/// Implementations arrive in Phase 2 after the owner workshop.
pub trait Rule {
    /// Stable identifier, e.g. `win.temp.old`. Used in reports and tracking.
    fn id(&self) -> &str;
    /// One-line human description for reports/UI.
    fn description(&self) -> &str;
    /// Produce suggestions from the scan context. Must be side-effect free.
    fn evaluate(&self, ctx: &ScanContext<'_>) -> Result<Vec<Suggestion>>;
}

/// A statistical/heuristic signal (e.g. "directory grew >1 GiB since last scan").
/// Same contract as Rule; separate trait so ranking can weight them differently.
pub trait Heuristic {
    fn id(&self) -> &str;
    fn description(&self) -> &str;
    fn evaluate(&self, ctx: &ScanContext<'_>) -> Result<Vec<Suggestion>>;
}

/// Evaluate all rules + heuristics, drop suggestions hitting protected paths,
/// and rank by estimated reclaimable bytes (descending).
pub fn evaluate_all(
    ctx: &ScanContext<'_>,
    rules: &[&dyn Rule],
    heuristics: &[&dyn Heuristic],
    policy: &policy::SafetyPolicy,
) -> Result<Vec<Suggestion>> {
    let mut out = Vec::new();
    for r in rules {
        out.extend(r.evaluate(ctx)?);
    }
    for h in heuristics {
        out.extend(h.evaluate(ctx)?);
    }
    out.retain(|s| !policy.is_protected(&s.target));
    out.sort_by(|a, b| b.est_bytes.cmp(&a.est_bytes));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dc_core::{RiskTier, ScanMode};

    struct DummyRule;
    impl Rule for DummyRule {
        fn id(&self) -> &str { "test.dummy" }
        fn description(&self) -> &str { "test rule" }
        fn evaluate(&self, _ctx: &ScanContext<'_>) -> Result<Vec<Suggestion>> {
            Ok(vec![
                Suggestion {
                    rule_id: self.id().into(),
                    target: r"C:\Windows\system32\kernel32.dll".into(),
                    est_bytes: 1_000_000,
                    risk: RiskTier::Risky,
                    rationale: "should be filtered by policy".into(),
                    evidence: vec![],
                },
                Suggestion {
                    rule_id: self.id().into(),
                    target: r"C:\Users\x\AppData\Local\Temp\junk.tmp".into(),
                    est_bytes: 500,
                    risk: RiskTier::Safe,
                    rationale: "temp junk".into(),
                    evidence: vec![],
                },
            ])
        }
    }

    #[test]
    fn protected_targets_are_filtered() -> Result<()> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/test-tmp")
            .join(format!("engine-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let db = Db::open(&dir.join("t.db"))?;
        let id = db.begin_scan(ScanMode::Walk, &["C:\\".into()], 1)?;
        db.writer(id).finish(2)?;
        let ctx = ScanContext { db: &db, scan_id: id, prev_scan_id: None };
        let policy = policy::SafetyPolicy::default();
        let rules: Vec<&dyn Rule> = vec![&DummyRule];
        let out = evaluate_all(&ctx, &rules, &[], &policy)?;
        assert_eq!(out.len(), 1);
        assert!(out[0].target.contains("Temp"));
        Ok(())
    }
}