//! dc-llm — OPTIONAL advisory layer (ADR-0005).
//!
//! Contract:
//! - Off by default. Without the `llm` cargo feature this crate makes NO network
//!   calls; `advise` returns a "disabled" error.
//! - Input is aggregate scan metadata only (totals, top-N paths/sizes, diffs,
//!   suggestion list). File CONTENTS are never read or sent.
//! - Output is advisory commentary for the owner. It never executes actions,
//!   never auto-approves suggestions, and is never fed back into the engine.
//! - Endpoint: OpenAI-compatible chat API; defaults target Bailian (DashScope
//!   compatible mode) per owner preference. API key from env, never committed.

use anyhow::{bail, Result};
use dc_report::ReportData;
use serde_json::json;

/// Client configuration. `api_key` is read from the environment at call time.
#[derive(Debug, Clone)]
pub struct LlmConfig {
    /// OpenAI-compatible base URL (no trailing /chat/completions).
    pub base_url: String,
    pub model: String,
    /// Env var holding the API key.
    pub api_key_env: String,
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            base_url: "https://dashscope.aliyuncs.com/compatible-mode/v1".into(),
            model: "qwen-plus".into(),
            api_key_env: "DASHSCOPE_API_KEY".into(),
        }
    }
}

/// Build the advisory request payload from a report. Aggregates only —
/// the ReportData type itself contains no file contents by construction.
pub fn build_payload(cfg: &LlmConfig, report: &ReportData) -> serde_json::Value {
    let summary = json!({
        "scan": {
            "id": report.meta.id,
            "mode": report.meta.mode,
            "roots": report.meta.roots,
            "file_count": report.meta.file_count,
            "dir_count": report.meta.dir_count,
            "total_bytes": report.meta.total_bytes,
            "error_count": report.meta.error_count,
        },
        "top_files": report.top_files.iter().take(30).map(|f| json!({
            "path": f.path, "size": f.size, "modified": f.modified,
        })).collect::<Vec<_>>(),
        "top_dirs": report.top_dirs.iter().take(30).map(|d| json!({
            "path": d.path, "bytes": d.bytes, "file_count": d.file_count,
        })).collect::<Vec<_>>(),
        "suggestions": report.suggestions,
        "growth": report.diff,
    });
    json!({
        "model": cfg.model,
        "messages": [
            {"role": "system", "content": SYSTEM_PROMPT},
            {"role": "user", "content": format!(
                "Review this disk scan summary and advise the owner which cleanup \
                 suggestions look worthwhile and what to verify first. Do not invent \
                 paths not present in the data.\n\n{summary}"
            )},
        ],
        "temperature": 0.2,
    })
}

const SYSTEM_PROMPT: &str = "You are a disk-cleanup advisor for a Windows machine. \
You receive aggregate scan metadata only. You give cautious, review-oriented advice; \
you never instruct automatic deletion. The owner approves every action manually. \
Flag anything that looks like user data or system components as do-not-touch.";

/// Request advisory commentary. Requires the `llm` feature AND an API key in env.
#[cfg(feature = "llm")]
pub fn advise(cfg: &LlmConfig, report: &ReportData) -> Result<String> {
    let key = std::env::var(&cfg.api_key_env)
        .map_err(|_| anyhow::anyhow!("env var {} not set — LLM advisory is opt-in", cfg.api_key_env))?;
    let payload = build_payload(cfg, report);
    let url = format!("{}/chat/completions", cfg.base_url.trim_end_matches('/'));
    let resp: serde_json::Value = ureq::post(&url)
        .set("Authorization", &format!("Bearer {key}"))
        .send_json(payload)?
        .into_json()?;
    let text = resp["choices"][0]["message"]["content"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("unexpected LLM response shape: {resp}"))?;
    Ok(text.to_string())
}

/// Without the `llm` feature: no network code exists; always refuses.
#[cfg(not(feature = "llm"))]
pub fn advise(_cfg: &LlmConfig, _report: &ReportData) -> Result<String> {
    bail!("LLM advisory disabled (build without the `llm` feature). The app is fully autonomous without it.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_targets_bailian() {
        let cfg = LlmConfig::default();
        assert!(cfg.base_url.contains("dashscope"));
        assert_eq!(cfg.api_key_env, "DASHSCOPE_API_KEY");
    }

    #[test]
    fn disabled_build_refuses() {
        // In a default (no-feature) build this must error, never call the network.
        #[cfg(not(feature = "llm"))]
        {
            let report = dc_report::ReportData {
                meta: dc_core::ScanMeta {
                    id: 1, mode: "walk".into(), roots: "C:\\".into(),
                    started_at: 0, finished_at: Some(1),
                    file_count: 0, dir_count: 0, total_bytes: 0, error_count: 0,
                },
                top_files: vec![], top_dirs: vec![], suggestions: vec![], diff: None,
            };
            assert!(advise(&LlmConfig::default(), &report).is_err());
        }
    }
}