//! owner: C-WP4 — 02 §3.9 (the loader and its behaviour are D1's)

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use super::chats::{Scope, Thread};
use super::diff::{ChangeMode, ChangeSummary, DiffFile};
use super::guide::{Guide, GuideListing};
use super::pr::{PrSummary, PullRequest};
use super::refs::{Branch, BranchInfo, Commit, CommitInfo};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffMode {
    Pr,
    Branch,
    Commit,
    Range,
    Worktree,
}

/// Params as given, "" when absent.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Inputs {
    pub from: String,
    pub to: String,
    pub branch: String,
    pub commits: String,
    pub commit: String,
    pub on: String,
    pub pr: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchSelection {
    #[serde(flatten)]
    pub info: BranchInfo,
    pub first: Option<String>,
    pub last: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lane {
    pub name: String,
    pub base: Option<String>,
    /// oldest first
    pub commits: Vec<Commit>,
    /// newest first
    pub earlier: Vec<Commit>,
}

/// from/to may be unresolved names in range mode
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedRange {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Selection {
    pub from: String,
    /// "" = working tree
    pub to: String,
    pub range: Option<ResolvedRange>,
    pub branch: Option<BranchSelection>,
    pub commit: Option<CommitInfo>,
    pub on: Option<String>,
    pub pr: Option<PullRequest>,
}

/// What the old load returned before `diff` streamed. layout/width/prView are read from Prefs by the UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageData {
    /// root; the requested repo when it couldn't be opened
    pub repo: String,
    pub mode: DiffMode,
    pub inputs: Inputs,
    pub change_mode: ChangeMode,
    /// saved guides for every repo, newest first
    pub guides: Vec<GuideListing>,
    /// main checkout; None when the repo couldn't be opened
    pub main: Option<String>,
    /// checked-out branch ("HEAD" when detached); None on failure
    pub branch: Option<String>,
    pub default_base: Option<String>,
    pub branches: Vec<Branch>,
    pub commits: Vec<Commit>,
}

/// noDiff() shape plus the diff.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffPayload {
    pub selection: Option<Selection>,
    pub lane: Option<Lane>,
    /// file identity: a fresh vector gets a fresh `files_version` (02 §3.1)
    pub files: Arc<Vec<DiffFile>>,
    pub files_version: u64,
    pub changes: Option<ChangeSummary>,
    pub guide: Option<Guide>,
    pub scope: Option<Scope>,
    pub threads: Vec<Thread>,
    /// PR mode without a number; None without gh/GitHub
    pub prs: Option<Vec<PrSummary>>,
    pub error: Option<String>,
    /// Server-Timing of the steps after PageData
    pub timing: String,
}

impl DiffPayload {
    /// Everything empty/None, timing "", a fresh files_version.
    pub fn no_diff(error: Option<String>) -> DiffPayload {
        DiffPayload {
            selection: None,
            lane: None,
            files: Arc::default(),
            files_version: next_files_version(),
            changes: None,
            guide: None,
            scope: None,
            threads: vec![],
            prs: None,
            error,
            timing: String::new(),
        }
    }
}

/// The global counter behind `DiffPayload.files_version` (02 §3.1): one per freshly built file vector.
pub fn next_files_version() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tab {
    Agents,
    Worktree,
    Branch,
    Range,
    Pr,
}

/// Agents "Agents", Worktree "Uncommitted", Branch "Branch", Range "Range", + Pr "PR #{n}".
pub fn modes(pr: Option<u64>) -> Vec<(Tab, String)> {
    let mut m = vec![
        (Tab::Agents, "Agents".to_string()),
        (Tab::Worktree, "Uncommitted".to_string()),
        (Tab::Branch, "Branch".to_string()),
        (Tab::Range, "Range".to_string()),
    ];
    m.extend(pr.map(|n| (Tab::Pr, format!("PR #{n}"))));
    m
}

/// 48 strip + 44 mode bar
pub const HEADER: f32 = 92.0;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentsPage {
    /// main checkout
    pub repo: String,
    /// repo_root(param)
    pub here: String,
}
