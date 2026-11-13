//! owner: D8-WP4 — 80 R68, R70 through the public API (the §9.2 goldens are inline in watch.rs).

use std::time::Duration;

use futures::{Stream, StreamExt};
use sloppy_agents::*;
use sloppy_core::Result;
use sloppy_core::types::WorktreeSnapshot;
use sloppy_git::testing::TestRepo;
use tokio::time::timeout;

/// A repo on `main` with `a.txt` committed.
fn repo() -> TestRepo {
    // sessions and settings read the Claude config dir: keep it a temp one, never the real ~/.claude
    static CONFIG: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    CONFIG.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("sloppy-d8-wp4-claude-{}", std::process::id()));
        std::mem::forget(sloppy_core::env::override_var("CLAUDE_CONFIG_DIR", dir.to_str()));
        dir
    });
    let r = TestRepo::new("sloppy-diff-d8-wp4-");
    r.git(&["init", "-q", "-b", "main"]);
    std::fs::write(format!("{}/a.txt", r.root()), "one\n").unwrap();
    r.git(&["add", "."]);
    r.git(&["commit", "-qm", "first"]);
    r
}

/// The next snapshot, within 30 s (FS events can be slow; under a loaded machine 10 s was not enough).
async fn next(s: &mut (impl Stream<Item = Result<WorktreeSnapshot>> + Unpin)) -> WorktreeSnapshot {
    timeout(Duration::from_secs(30), s.next())
        .await
        .expect("a snapshot within 30 s")
        .expect("the stream goes on")
        .expect("a snapshot, not an error")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_snapshot_at_once_then_one_per_change() {
    let r = repo();
    let mut s = Box::pin(follow_worktrees(r.root().to_string(), false));
    let now = next(&mut s).await;
    assert_eq!(now.worktrees.len(), 1);
    let tree = &now.worktrees[0];
    assert_eq!(
        (tree.tree.path.as_str(), tree.tree.branch.as_deref(), tree.tree.main),
        (r.root(), Some("main"), true)
    );
    assert!(!tree.sync.dirty);
    assert!(tree.tree.sessions.is_empty());
    assert_eq!(now.base, None);
    assert!(!now.fetch.fetching);

    std::fs::write(format!("{}/a.txt", r.root()), "two\n").unwrap();
    let now = next(&mut s).await;
    assert!(now.worktrees[0].sync.dirty);
    assert_eq!((now.worktrees[0].sync.added, now.worktrees[0].sync.removed), (1, 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_worktree_shows() {
    let r = repo();
    let mut s = Box::pin(follow_worktrees(r.root().to_string(), false));
    assert_eq!(next(&mut s).await.worktrees.len(), 1);
    let side = format!("{}/side", r.root());
    r.git(&["worktree", "add", "-q", "-b", "side", &side]);
    let mut now = next(&mut s).await;
    // a burst of events may settle in more than one read
    while now.worktrees.len() < 2 {
        now = next(&mut s).await;
    }
    let side_tree = &now.worktrees[1];
    assert_eq!(
        (side_tree.tree.path.as_str(), side_tree.tree.main),
        (side.as_str(), false)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn notify_reads_it_again() {
    let r = repo();
    let mut s = Box::pin(follow_worktrees(r.root().to_string(), false));
    next(&mut s).await;
    // what the files don't tell, the window's focus does (R72)
    tokio::time::sleep(Duration::from_millis(500)).await;
    notify(r.root());
    next(&mut s).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn outside_a_repo_the_first_item_is_the_error() {
    let dir = TestRepo::new("sloppy-diff-d8-wp4-none-");
    let mut s = Box::pin(follow_worktrees(dir.root().to_string(), false));
    let first = timeout(Duration::from_secs(30), s.next()).await.unwrap();
    assert!(matches!(first, Some(Err(_))), "{first:?}");
    assert!(timeout(Duration::from_secs(30), s.next()).await.unwrap().is_none());
}
