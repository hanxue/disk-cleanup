//! Safety policy skeleton (ADR-0004).
//!
//! CONSERVATIVE PLACEHOLDER defaults below — the real protected-path catalog
//! is Phase 2 owner co-design. The policy is a hard filter: any suggestion
//! targeting a protected path is dropped before it ever reaches a report.

/// Paths that must never appear as cleanup targets.
#[derive(Debug, Clone)]
pub struct SafetyPolicy {
    /// Case-insensitive path prefixes. A target equal to or under any of these
    /// is protected.
    pub protected_prefixes: Vec<String>,
}

impl Default for SafetyPolicy {
    fn default() -> Self {
        // Placeholder skeleton — deliberately broad. Owner workshop (Phase 2)
        // will refine this into the real catalog (e.g. allow Windows\Temp
        // subpaths while protecting the rest of Windows).
        Self {
            protected_prefixes: vec![
                r"C:\Windows".into(),
                r"C:\Program Files".into(),
                r"C:\Program Files (x86)".into(),
                r"C:\ProgramData".into(),
                r"C:\Users\All Users".into(),
                // The project itself and its data must never be suggested.
                r"D:\LLM_models".into(),
            ],
        }
    }
}

impl SafetyPolicy {
    pub fn is_protected(&self, target: &str) -> bool {
        let t = target.to_lowercase();
        self.protected_prefixes.iter().any(|p| {
            let p = p.to_lowercase();
            t == p || t.starts_with(&format!("{p}\\")) || t.starts_with(&format!("{p}/"))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_matching() {
        let p = SafetyPolicy::default();
        assert!(p.is_protected(r"C:\Windows\System32\x.dll"));
        assert!(p.is_protected(r"c:\windows"));
        assert!(!p.is_protected(r"C:\Windows.old\junk")); // prefix, not substring
        assert!(!p.is_protected(r"C:\Users\x\AppData\Local\Temp\a.tmp"));
    }
}