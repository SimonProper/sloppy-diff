//! owner: C-WP4 — 02 §3.11: names for anonymous remote-function results (not persisted; camelCase for tests)

use serde::{Deserialize, Serialize};

use super::agents::{FetchState, WorktreeStatus};

/// followWorktrees
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeSnapshot {
    pub worktrees: Vec<WorktreeStatus>,
    pub base: Option<String>,
    pub fetch: FetchState,
}

/// startSession
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Started {
    pub id: String,
    pub cwd: String,
}

/// sendMessage; ms since another CLI wrote
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SendResult {
    pub busy: Option<u64>,
}

/// pullWorktree
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullOutcome {
    pub stash_conflicts: Option<Vec<String>>,
}

/// rebaseWorktree
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RebaseOutcome {
    pub conflicts: Option<Vec<String>>,
    pub stash_conflicts: Option<Vec<String>>,
}
