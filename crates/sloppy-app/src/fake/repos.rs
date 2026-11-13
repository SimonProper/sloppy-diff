//! owner: D1-WP0 (INT after W1) — 04 §4 backend fakes: one canned repo, no IO.

use std::path::PathBuf;

use sloppy_core::Result;
use sloppy_core::types::{FoundRepo, Scan};

pub async fn scan_repos() -> Scan {
    Scan {
        home: "/Users/fake".into(),
        roots: vec!["/Users/fake".into()],
        repos: vec![FoundRepo {
            path: "/Users/fake/fixture".into(),
            name: "fixture".into(),
            branch: Some("change".into()),
            active: Some("2026-01-01T00:00:00.000Z".into()),
            remote: None,
        }],
        scanned_at: "2026-01-01T00:00:00.000Z".into(),
        ms: 1,
        folders: 1,
        truncated: false,
    }
}

pub async fn get_repos() -> Result<Scan> {
    Ok(scan_repos().await)
}

pub async fn rescan_repos() -> Result<Scan> {
    Ok(scan_repos().await)
}

pub async fn pick_repo(folder: PathBuf) -> Result<String> {
    Ok(folder.display().to_string())
}
