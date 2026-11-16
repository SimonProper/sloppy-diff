//! owner: P0 (frozen wiring; INT after W1) — 30 §2, §3
//! git CLI wrapper: shells out to `git`, the same commands as the old app.
//! The API calls the real fns, or `fake` while fixtures are on (04 §2.5, gaps/INT-fixtures.md).

mod branch_base;
mod reads;
mod run;
mod worktrees;

pub mod fake;
#[cfg(feature = "testing")]
pub mod testing;

use sloppy_core::Result;
use sloppy_core::types::{Branch, BranchBase, BranchInfo, Commit, CommitInfo, Worktree};
pub use sloppy_core::{GitError, error_message};

sloppy_core::io_fns! { branch_base, fake;
    pub async fn branch_base(root: &str, name: &str, default_base: Option<&str>) -> Result<Option<BranchBase>>;
    pub async fn describe_branch(root: &str, name: &str, default_base: Option<&str>) -> Result<BranchInfo>;
    pub async fn nearest_branch(root: &str, rev: &str, default_base: Option<&str>, prefer: &[&str]) -> Result<Option<String>>;
}

sloppy_core::io_fns! { reads, fake;
    pub async fn commit_info(root: &str, rev: &str) -> Result<CommitInfo>;
    pub async fn commit_log(root: &str, start: &str, stop: &str) -> Result<String>;
    pub async fn commits_in_range(root: &str, start: &str, stop: &str) -> Result<Vec<Commit>>;
    pub async fn current_branch(root: &str) -> Option<String>;
    pub async fn default_branch(root: &str) -> Option<String>;
    pub async fn empty_tree(root: &str) -> Result<String>;
    pub async fn former_tips(root: &str, name: &str) -> Result<Vec<String>>;
    pub fn is_default_branch(name: &str, default_base: Option<&str>) -> bool;
    pub async fn list_branches(root: &str) -> Result<Vec<Branch>>;
    pub async fn list_files(root: &str, rev: &str) -> Result<Vec<String>>;
    pub async fn list_commits(root: &str, rev: &str, limit: usize) -> Result<Vec<Commit>>;
    pub async fn merge_base(root: &str, a: &str, b: &str) -> Result<Option<String>>;
    pub async fn read_diff(root: &str, from: &str, to: &str) -> Result<String>;
    pub async fn read_file_at(root: &str, rev: &str, path: &str) -> Result<Option<String>>;
    pub async fn recent_commits(root: &str, limit: usize) -> Result<Vec<Commit>>;
    pub async fn ref_state(root: &str) -> Result<String>;
    pub async fn repo_root(repo: &str) -> Result<String>;
    pub async fn resolve_commit(root: &str, rev: &str) -> Result<String>;
    pub async fn resolve_start(root: &str, rev: &str) -> Result<String>;
}

sloppy_core::io_fns! { run, fake;
    pub async fn git(cwd: &str, args: &[&str]) -> Result<String, GitError>;
}

sloppy_core::io_fns! { worktrees, fake;
    pub async fn list_worktrees(repo: &str) -> Result<Vec<Worktree>>;
    pub async fn main_checkout(repo: &str) -> Result<String>;
}
