//! owner: D8-WP3 — 80 R45–R47, R63 and the `GET /agents` load through the public API.

use std::process::Command;

use sloppy_agents::*;
use sloppy_git::testing::{ISOLATED, TestRepo};

fn git(cwd: &str, args: &[&str]) {
    let ok = Command::new("git")
        .args(["-C", cwd, "-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .envs(ISOLATED)
        .status()
        .unwrap()
        .success();
    assert!(ok, "git {args:?} in {cwd}");
}

/// A repo on `main` with one commit and a linked worktree `<root>-side` on `side`.
fn repo() -> (TestRepo, String) {
    let r = TestRepo::new("sloppy-diff-d8-wp3-");
    git(r.root(), &["init", "-q", "-b", "main"]);
    git(r.root(), &["commit", "-q", "--allow-empty", "-m", "one"]);
    let side = format!("{}/side", r.root());
    git(r.root(), &["worktree", "add", "-q", "-b", "side", &side]);
    (r, side)
}

#[tokio::test]
async fn worktrees_main_first() {
    let (r, side) = repo();
    let trees = list_worktrees(&side).await.unwrap();
    let rows: Vec<_> = trees
        .iter()
        .map(|w| (w.path.as_str(), w.branch.as_deref(), w.main, w.head.len()))
        .collect();
    assert_eq!(
        rows,
        [
            (r.root(), Some("main"), true, 40),
            (side.as_str(), Some("side"), false, 40)
        ]
    );
    assert_eq!(main_checkout(&side).await.unwrap(), r.root());
    assert!(main_checkout(&format!("{}/nowhere", r.root())).await.is_err());
}

#[tokio::test]
async fn only_a_worktree_passes() {
    let (r, side) = repo();
    assert_eq!(check_worktree(r.root(), &side).await.unwrap(), side);
    let elsewhere = format!("{}/x", r.root());
    assert_eq!(
        check_worktree(r.root(), &elsewhere).await.unwrap_err().to_string(),
        format!("{elsewhere} isn't a worktree of {}", r.root())
    );
}

#[tokio::test]
async fn the_agents_page_names_the_main_checkout() {
    let (r, side) = repo();
    std::fs::create_dir(format!("{side}/sub")).unwrap();
    let page = agents_page(Some(&format!("{side}/sub"))).await.unwrap();
    assert_eq!((page.repo.as_str(), page.here.as_str()), (r.root(), side.as_str()));
    let not_a_repo = TestRepo::new("sloppy-diff-d8-wp3-none-");
    assert!(matches!(
        agents_page(Some(not_a_repo.root())).await,
        Err(sloppy_core::Error::BadRequest(_))
    ));
}

#[tokio::test]
async fn nothing_to_abort() {
    let (r, side) = repo();
    assert_eq!(
        abort_worktree(r.root(), &side).await.unwrap_err().to_string(),
        "Nothing is in progress to abort"
    );
    assert_eq!(
        rebase_worktree(r.root(), &side).await.unwrap_err().to_string(),
        "There is no origin/main to rebase onto"
    );
    assert_eq!(
        push_worktree(r.root(), &format!("{}/x", r.root()))
            .await
            .unwrap_err()
            .to_string(),
        format!("{}/x isn't a worktree of {}", r.root(), r.root())
    );
}
