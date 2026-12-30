//! Walk engine: parallel directory traversal via jwalk.
//! Also serves subset scans (roots are explicit directories).
//! Never follows symlinks/junctions; per-entry errors are recorded, not fatal.

use std::os::windows::fs::MetadataExt;
use std::path::PathBuf;

use dc_core::types::systemtime_to_unix;
use dc_core::FileEntry;

use crate::{EntrySink, ErrorSink};

pub fn scan_walk(roots: &[PathBuf], entries: EntrySink<'_>, errors: ErrorSink<'_>) -> anyhow::Result<()> {
    for root in roots {
        if !root.exists() {
            errors(root.to_string_lossy().into_owned(), "root does not exist".into());
            continue;
        }
        let walker = jwalk::WalkDir::new(root)
            .follow_links(false)
            .skip_hidden(false);

        for item in walker {
            match item {
                Ok(e) => {
                    let path = e.path();
                    let is_dir = e.file_type().is_dir();
                    match e.metadata() {
                        Ok(md) => {
                            let attrs = md.file_attributes();
                            entries(FileEntry {
                                path: path.to_string_lossy().into_owned(),
                                size: if is_dir { 0 } else { md.len() },
                                is_dir,
                                modified: md.modified().ok().and_then(systemtime_to_unix),
                                attrs,
                                frn: None,
                            });
                        }
                        Err(err) => {
                            errors(path.to_string_lossy().into_owned(), err.to_string());
                        }
                    }
                }
                Err(err) => {
                    // Directory unreadable (e.g. access denied): record and keep going.
                    errors(String::new(), err.to_string());
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixture tree under the project dir (owner write rule); no auto-delete.
    fn fixture() -> PathBuf {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/test-tmp/walk-fixture");
        std::fs::create_dir_all(base.join("sub")).unwrap();
        std::fs::write(base.join("a.bin"), vec![0u8; 100]).unwrap();
        std::fs::write(base.join("sub/b.bin"), vec![0u8; 250]).unwrap();
        base
    }

    #[test]
    fn walk_finds_fixture_files() {
        let base = fixture();
        let mut found: Vec<FileEntry> = Vec::new();
        let mut errs: Vec<(String, String)> = Vec::new();
        scan_walk(
            &[base.clone()],
            &mut |e| found.push(e),
            &mut |p, m| errs.push((p, m)),
        )
        .unwrap();
        assert!(errs.is_empty(), "unexpected errors: {errs:?}");
        let files: Vec<_> = found.iter().filter(|e| !e.is_dir).collect();
        assert_eq!(files.len(), 2);
        let total: u64 = files.iter().map(|e| e.size).sum();
        assert_eq!(total, 350);
        assert!(found.iter().any(|e| e.is_dir && e.path.ends_with("sub")));
    }
}