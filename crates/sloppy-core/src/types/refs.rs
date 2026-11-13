//! owner: C-WP3 — 02 §3.2 (git.ts, refs.ts)

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BranchKind {
    Local,
    Remote,
    Tag,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Branch {
    pub name: String,
    pub kind: BranchKind,
    pub sha: String,
    pub current: bool,
    pub date: String,
    pub subject: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Commit {
    pub sha: String,
    pub subject: String,
    pub author: String,
    pub date: String,
    pub refs: Vec<String>,
    /// short, first = its line
    pub parents: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitInfo {
    pub sha: String,
    pub subject: String,
    pub author: String,
    pub date: String,
    pub parents: Vec<String>,
    pub body: String,
    pub hash: String,
    pub parent_hashes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchBase {
    pub name: String,
    pub merge_base: String,
    pub merged: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchInfo {
    pub name: String,
    pub base: String,
    pub merge_base: String,
    pub merged: bool,
    pub tip: String,
    /// oldest first
    pub commits: Vec<Commit>,
}

/// `a == b`, or one is a prefix of the other and both have at least 7 chars.
pub fn same_sha(a: &str, b: &str) -> bool {
    a == b || (a.len() >= 7 && b.len() >= 7 && (a.starts_with(b) || b.starts_with(a)))
}

/// `now`, `5m`, `3h`, `2d`, `1w`, `4mo`, `1y`; `""` when `iso` doesn't parse.
pub fn time_ago(iso: &str, now_ms: f64) -> String {
    const UNITS: [(f64, &str); 7] = [
        (60.0, "s"),
        (60.0, "m"),
        (24.0, "h"),
        (7.0, "d"),
        (4.35, "w"),
        (12.0, "mo"),
        (f64::INFINITY, "y"),
    ];
    let Ok(at) = chrono::DateTime::parse_from_rfc3339(iso) else {
        return String::new();
    };
    // the same divisions in the same order as the TS, so the unit boundaries match it exactly
    let mut value = ((now_ms - at.timestamp_millis() as f64) / 1000.0).max(0.0);
    for (size, unit) in UNITS {
        if value < size {
            return if unit == "s" {
                "now".into()
            } else {
                format!("{}{unit}", value.floor())
            };
        }
        value /= size;
    }
    String::new()
}
