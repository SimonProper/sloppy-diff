//! owner: C-WP3 — 02 §3.2 (repos.ts)

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundRepo {
    pub path: String,
    pub name: String,
    pub branch: Option<String>,
    pub active: Option<String>,
    pub remote: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scan {
    pub home: String,
    pub roots: Vec<String>,
    pub repos: Vec<FoundRepo>,
    pub scanned_at: String,
    pub ms: u64,
    pub folders: u64,
    pub truncated: bool,
}

/// The last non-empty `/` segment, or `path` itself when there is none.
pub fn repo_name(path: &str) -> &str {
    path.rsplit('/').find(|s| !s.is_empty()).unwrap_or(path)
}
