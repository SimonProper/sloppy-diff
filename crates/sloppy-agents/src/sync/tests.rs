use std::path::Path;
use std::process::Command;

use sloppy_core::types::Operation;
use sloppy_git::testing::{ISOLATED, TestRepo};

use super::*;
use crate::worktrees::{branch_for, remove_worktree};

/// `git -C <cwd> -c user.name=t -c user.email=t@t <args>`, trimmed stdout; None when it fails.
fn try_git(cwd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(["-C", cwd, "-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .envs(ISOLATED)
        .output()
        .unwrap();
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn git(cwd: &str, args: &[&str]) -> String {
    try_git(cwd, args).unwrap_or_else(|| panic!("git {args:?} failed in {cwd}"))
}

fn write(dir: &str, file: &str, text: &str) {
    std::fs::write(Path::new(dir).join(file), text).unwrap();
}

/// The app's runner uses the user's own git config: the repo's pins what a test relies on.
fn pin_config(cwd: &str) {
    for (k, v) in [
        ("user.name", "t"),
        ("user.email", "t@t"),
        ("commit.gpgsign", "false"),
        ("rebase.autoStash", "false"),
        ("core.hooksPath", "/dev/null"),
    ] {
        git(cwd, &["config", k, v]);
    }
}

fn conflicts(c: &[&str]) -> Option<Vec<String>> {
    Some(c.iter().map(|s| s.to_string()).collect())
}

#[tokio::test]
async fn a_worktree() {
    let r = TestRepo::new("sloppy-code-agents-test-");
    let repo = r.root();
    git(repo, &["init", "-q", "-b", "main"]);
    pin_config(repo);
    write(repo, "a.txt", "one\ntwo\n");
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", "first"]);

    // 1. a branch named after what it was asked, one that is free
    assert_eq!(
        branch_for(repo, "Fix the *weird* sidebar!\nand more").await.unwrap(),
        "fix-the-weird-sidebar"
    );
    git(repo, &["branch", "fix-the-weird-sidebar"]);
    assert_eq!(
        branch_for(repo, "Fix the weird sidebar").await.unwrap(),
        "fix-the-weird-sidebar-2"
    );

    // 2. what it has uncommitted, and nothing upstream without one
    write(repo, "a.txt", "one\n2\nthree\n");
    assert_eq!(
        sync_of(repo, None).await,
        Sync {
            added: 2,
            removed: 1,
            dirty: true,
            ..Sync::default()
        }
    );
    git(repo, &["checkout", "-q", "--", "a.txt"]);

    // 3. a rebase stopped on its conflicts, and aborted
    git(repo, &["checkout", "-q", "-b", "feature"]);
    write(repo, "a.txt", "one\nfeature\n");
    git(repo, &["commit", "-qam", "feature"]);
    git(repo, &["checkout", "-q", "main"]);
    write(repo, "a.txt", "one\nmain\n");
    git(repo, &["commit", "-qam", "main"]);
    git(repo, &["checkout", "-q", "feature"]);
    let sync = sync_of(repo, Some("main")).await;
    assert_eq!(
        (sync.base.as_deref(), sync.behind_base, sync.ahead_base),
        (Some("main"), Some(1), Some(1))
    );
    assert_eq!(
        rebase(repo, "main").await.unwrap(),
        RebaseOutcome {
            conflicts: conflicts(&["a.txt"]),
            stash_conflicts: None
        }
    );
    assert_eq!(sync_of(repo, Some("main")).await.conflicts, conflicts(&["a.txt"]));
    abort_operation(repo).await.unwrap();
    assert_eq!(sync_of(repo, Some("main")).await.conflicts, None);

    // 4. an upstream that is the base is counted once, as the base
    git(repo, &["checkout", "-q", "-b", "tracking", "main~1"]);
    git(repo, &["branch", "-q", "--set-upstream-to", "main"]);
    let sync = sync_of(repo, Some("main")).await;
    assert_eq!(
        (sync.behind_base, sync.ahead_base, sync.behind),
        (Some(1), Some(0), None)
    );
    git(repo, &["checkout", "-q", "feature"]);

    // 5. a merge stopped on conflicts, told from a stash's, and aborted
    git(repo, &["checkout", "-q", "-b", "merging", "feature"]);
    assert!(try_git(repo, &["merge", "-q", "main"]).is_none());
    let sync = sync_of(repo, Some("main")).await;
    assert_eq!(sync.operation, Some(Operation::Merge));
    assert_eq!(sync.conflicts, conflicts(&["a.txt"]));
    assert!(!sync.stash_conflict);
    abort_operation(repo).await.unwrap();
    assert_eq!(sync_of(repo, Some("main")).await.operation, None);
    git(repo, &["checkout", "-q", "feature"]);

    // 6. a rebase with uncommitted work, stashed and put back
    git(repo, &["checkout", "-q", "-b", "dirty", "main~1"]);
    write(repo, "b.txt", "mine\n");
    git(repo, &["add", "b.txt"]);
    git(repo, &["commit", "-qm", "b"]);
    write(repo, "b.txt", "mine, more\n");
    assert_eq!(
        rebase(repo, "main").await.unwrap(),
        RebaseOutcome {
            conflicts: None,
            stash_conflicts: None
        }
    );
    let sync = sync_of(repo, Some("main")).await;
    assert_eq!((sync.behind_base, sync.dirty), (Some(0), true));
    git(repo, &["checkout", "-q", "--", "b.txt"]);

    // 7. stashed work that conflicts going back, kept in the stash
    git(repo, &["checkout", "-q", "-b", "clash", "main~1"]);
    write(repo, "a.txt", "one\nmine\n");
    assert_eq!(
        rebase(repo, "main").await.unwrap(),
        RebaseOutcome {
            conflicts: None,
            stash_conflicts: conflicts(&["a.txt"])
        }
    );
    let sync = sync_of(repo, Some("main")).await;
    assert_eq!(sync.conflicts, conflicts(&["a.txt"]));
    assert_eq!(sync.operation, None);
    assert!(sync.stash_conflict);
    assert_ne!(git(repo, &["stash", "list"]), "");
    git(repo, &["reset", "-q", "--hard"]);
    git(repo, &["stash", "drop", "-q"]);

    // 8. fast-forwarded to its upstream, refused when it would have to merge
    git(repo, &["checkout", "-q", "-b", "behind", "main~1"]);
    git(repo, &["branch", "-q", "--set-upstream-to", "main"]);
    let sync = sync_of(repo, None).await;
    assert_eq!((sync.behind, sync.ahead), (Some(1), Some(0)));
    pull(repo).await.unwrap();
    let sync = sync_of(repo, None).await;
    assert_eq!((sync.behind, sync.ahead), (Some(0), Some(0)));
    git(repo, &["checkout", "-q", "feature"]);
    git(repo, &["branch", "-q", "--set-upstream-to", "main"]);
    assert!(pull(repo).await.is_err());

    // 9. onto another branch in place: what's uncommitted comes along, or it's refused and nothing moves
    write(repo, "new.txt", "kept\n");
    switch(repo, "main").await.unwrap();
    assert_eq!(git(repo, &["branch", "--show-current"]), "main");
    assert!(Path::new(repo).join("new.txt").exists());
    assert!(switch(repo, "nope").await.is_err());
    git(repo, &["checkout", "-q", "-b", "edited"]);
    write(repo, "a.txt", "edited\n");
    git(repo, &["commit", "-qam", "edited"]);
    git(repo, &["checkout", "-q", "main"]);
    write(repo, "a.txt", "mine\n");
    assert!(switch(repo, "edited").await.is_err());
    assert_eq!(git(repo, &["branch", "--show-current"]), "main");
}

#[tokio::test]
async fn pushing_a_worktree() {
    let d = TestRepo::new("sloppy-code-push-test-");
    let [origin, repo, other] = ["origin", "repo", "other"].map(|n| format!("{}/{n}", d.root()));
    let (origin, repo, other) = (origin.as_str(), repo.as_str(), other.as_str());
    let commit = |cwd: &str, file: &str| {
        write(cwd, file, file);
        git(cwd, &["add", file]);
        git(cwd, &["commit", "-qm", file]);
    };
    git(d.root(), &["init", "-q", "--bare", "-b", "main", origin]);
    git(d.root(), &["clone", "-q", origin, repo]);
    pin_config(repo);
    commit(repo, "a");
    git(repo, &["push", "-q", "origin", "main"]);
    git(repo, &["checkout", "-q", "-b", "feature"]);

    // 1. pushed the first time, made its upstream
    commit(repo, "b");
    push(repo, Some("origin/main")).await.unwrap();
    assert_eq!(
        git(repo, &["rev-parse", "--abbrev-ref", "@{upstream}"]),
        "origin/feature"
    );
    assert_eq!(
        git(origin, &["rev-parse", "feature"]),
        git(repo, &["rev-parse", "HEAD"])
    );

    // 2. force pushed once a rebase rewrote it
    git(d.root(), &["clone", "-q", origin, other]);
    commit(other, "c");
    git(other, &["push", "-q", "origin", "main"]);
    git(repo, &["fetch", "-q"]);
    git(repo, &["rebase", "-q", "origin/main"]);
    let sync = sync_of(repo, Some("origin/main")).await;
    assert_eq!((sync.ahead, sync.behind), (Some(2), Some(1)));
    push(repo, Some("origin/main")).await.unwrap();
    assert_eq!(
        git(origin, &["rev-parse", "feature"]),
        git(repo, &["rev-parse", "HEAD"])
    );

    // 3. never forced over a commit someone else pushed, though it's been fetched
    git(other, &["fetch", "-q"]);
    git(other, &["checkout", "-q", "feature"]);
    commit(other, "d");
    git(other, &["push", "-q", "origin", "feature"]);
    git(repo, &["fetch", "-q"]);
    git(repo, &["commit", "-q", "--amend", "-m", "b, amended"]);
    assert!(push(repo, Some("origin/main")).await.is_err());
    assert_eq!(git(origin, &["log", "-1", "--format=%s", "feature"]), "d");

    // 4. its branch goes with it when removed, but not the default branch
    let tree = format!("{}/tree", d.root());
    git(repo, &["worktree", "add", "-q", "-b", "gone", &tree]);
    commit(&tree, "e");
    remove_worktree(repo, &tree, false).await.unwrap();
    assert_eq!(git(repo, &["branch", "--list", "gone"]), "");
    git(repo, &["worktree", "add", "-q", &tree, "main"]);
    remove_worktree(repo, &tree, false).await.unwrap();
    assert_ne!(git(repo, &["branch", "--list", "main"]), "");
}
