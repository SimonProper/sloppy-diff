//! owner: P0 (frozen wiring; INT after W1) — 04 §4 backend fakes
//! The real API's names and signatures, with no IO: canned values around the Fixture's main..change diff.

use sloppy_core::types::{Branch, BranchBase, BranchInfo, BranchKind, Commit, CommitInfo, Worktree};
use sloppy_core::{GitError, Result};

/// `read_diff(Fixture, "main", "change")`, generated once (tests/p0_fixture.rs, `--ignored`).
pub const FIXTURE_DIFF: &str = include_str!("../assets/fixture/main..change.diff");

const MAIN: &str = "1111111111111111111111111111111111111111";
const CHANGE: &str = "2222222222222222222222222222222222222222";
const DATE: &str = "2026-01-01T00:00:00+00:00";

fn commit(sha: &str, subject: &str, parents: &[&str]) -> Commit {
    Commit {
        sha: sha[..12].into(),
        subject: subject.into(),
        author: "smoke".into(),
        date: DATE.into(),
        refs: vec![],
        parents: parents.iter().map(|p| p[..12].to_string()).collect(),
    }
}

pub async fn git(cwd: &str, args: &[&str]) -> Result<String, GitError> {
    Ok(String::new())
}

pub async fn repo_root(repo: &str) -> Result<String> {
    Ok(repo.to_string())
}

pub async fn current_branch(root: &str) -> Option<String> {
    Some("change".into())
}

pub async fn read_diff(root: &str, from: &str, to: &str) -> Result<String> {
    Ok(FIXTURE_DIFF.to_string())
}

/// The Fixture's files as `change` has them: what ⌘P finds and opens.
const FILES: &[(&str, &str)] = &[
    ("NOTES.txt", include_str!("../assets/fixture/after/NOTES.txt")),
    ("src/cart.ts", include_str!("../assets/fixture/after/src/cart.ts")),
    ("src/format.ts", include_str!("../assets/fixture/after/src/format.ts")),
    ("src/label.ts", include_str!("../assets/fixture/after/src/label.ts")),
    ("src/util.ts", include_str!("../assets/fixture/after/src/util.ts")),
];

pub async fn read_file_at(root: &str, rev: &str, path: &str) -> Result<Option<String>> {
    Ok(FILES.iter().find(|(p, _)| *p == path).map(|(_, text)| text.to_string()))
}

pub async fn list_files(root: &str, rev: &str) -> Result<Vec<String>> {
    Ok(FILES.iter().map(|(p, _)| p.to_string()).collect())
}

pub async fn list_branches(root: &str) -> Result<Vec<Branch>> {
    let branch = |name: &str, sha: &str, current: bool, subject: &str| Branch {
        name: name.into(),
        kind: BranchKind::Local,
        sha: sha[..12].into(),
        current,
        date: DATE.into(),
        subject: subject.into(),
    };
    Ok(vec![
        branch("change", CHANGE, true, "after"),
        branch("main", MAIN, false, "before"),
    ])
}

pub async fn list_commits(root: &str, rev: &str, limit: usize) -> Result<Vec<Commit>> {
    Ok(vec![commit(CHANGE, "after", &[MAIN]), commit(MAIN, "before", &[])])
}

pub async fn recent_commits(root: &str, limit: usize) -> Result<Vec<Commit>> {
    list_commits(root, "HEAD", limit).await
}

pub async fn resolve_commit(root: &str, rev: &str) -> Result<String> {
    Ok(if rev == "main" { MAIN } else { CHANGE }[..12].to_string())
}

pub async fn default_branch(root: &str) -> Option<String> {
    Some("main".into())
}

pub async fn merge_base(root: &str, a: &str, b: &str) -> Result<Option<String>> {
    Ok(Some(MAIN[..12].into()))
}

pub async fn empty_tree(root: &str) -> Result<String> {
    Ok("4b825dc642cb6eb9a060e54bf8d69288fbee4904".into())
}

pub async fn commits_in_range(root: &str, start: &str, stop: &str) -> Result<Vec<Commit>> {
    Ok(vec![commit(CHANGE, "after", &[MAIN])])
}

pub async fn commit_log(root: &str, start: &str, stop: &str) -> Result<String> {
    Ok(format!("{} after\n", &CHANGE[..12]))
}

pub async fn commit_info(root: &str, rev: &str) -> Result<CommitInfo> {
    Ok(CommitInfo {
        sha: CHANGE[..12].into(),
        subject: "after".into(),
        author: "smoke".into(),
        date: DATE.into(),
        parents: vec![MAIN[..12].into()],
        body: String::new(),
        hash: CHANGE.into(),
        parent_hashes: vec![MAIN.into()],
    })
}

pub async fn resolve_start(root: &str, rev: &str) -> Result<String> {
    Ok(MAIN[..12].into())
}

pub async fn ref_state(root: &str) -> Result<String> {
    Ok("fake".into())
}

pub async fn former_tips(root: &str, name: &str) -> Result<Vec<String>> {
    Ok(vec![])
}

pub fn is_default_branch(name: &str, default_base: Option<&str>) -> bool {
    default_base.is_some_and(|base| base == name || base.ends_with(&format!("/{name}")))
}

pub async fn branch_base(root: &str, name: &str, default_base: Option<&str>) -> Result<Option<BranchBase>> {
    Ok((name != "main").then(|| BranchBase {
        name: "main".into(),
        merge_base: MAIN[..12].into(),
        merged: false,
    }))
}

pub async fn describe_branch(root: &str, name: &str, default_base: Option<&str>) -> Result<BranchInfo> {
    Ok(BranchInfo {
        name: name.into(),
        base: "main".into(),
        merge_base: MAIN[..12].into(),
        merged: false,
        tip: CHANGE[..12].into(),
        commits: vec![commit(CHANGE, "after", &[MAIN])],
    })
}

pub async fn nearest_branch(
    root: &str,
    rev: &str,
    default_base: Option<&str>,
    prefer: &[&str],
) -> Result<Option<String>> {
    Ok(Some("main".into()))
}

pub async fn list_worktrees(repo: &str) -> Result<Vec<Worktree>> {
    Ok(vec![Worktree {
        path: repo.into(),
        branch: Some("change".into()),
        head: CHANGE.into(),
        main: true,
        sessions: vec![],
    }])
}

pub async fn main_checkout(repo: &str) -> Result<String> {
    Ok(repo.to_string())
}
