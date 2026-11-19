//! owner: D1-WP2 — 10 §9.3 discover (discover.test.ts), plus pick_repo's error (D1-R31).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use sloppy_app::repos::{pick_repo, scan_repos};
use sloppy_core::env::{override_var, test_lock};

/// A folder that looks like a repo to the scanner: a .git with HEAD and config.
fn repo(root: &Path, path: &str, branch: &str, remote: &str, active: Option<SystemTime>) {
    let git = root.join(path).join(".git");
    fs::create_dir_all(git.join("logs")).unwrap();
    fs::write(git.join("HEAD"), format!("ref: refs/heads/{branch}\n")).unwrap();
    let config = if remote.is_empty() {
        "[core]\n".to_string()
    } else {
        format!("[core]\n\tbare = false\n[remote \"origin\"]\n\turl = {remote}\n")
    };
    fs::write(git.join("config"), config).unwrap();
    fs::write(git.join("logs/HEAD"), "").unwrap();
    if let Some(when) = active {
        for f in ["HEAD", "config", "logs/HEAD"] {
            fs::File::options()
                .write(true)
                .open(git.join(f))
                .unwrap()
                .set_modified(when)
                .unwrap();
        }
    }
}

fn fixture() -> PathBuf {
    let tmp = std::env::temp_dir().join(format!("sloppy-code-scan-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();
    let root = fs::canonicalize(&tmp).unwrap();
    let now = SystemTime::now();
    repo(
        &root,
        "code/app",
        "main",
        "git@github.com:me/app.git",
        Some(now - Duration::from_secs(60)),
    );
    // 2024-01-01T00:00:00Z
    repo(
        &root,
        "code/old",
        "legacy",
        "",
        Some(SystemTime::UNIX_EPOCH + Duration::from_secs(1_704_067_200)),
    );
    // junk the scan must never report
    repo(&root, "code/app/packages/vendored", "main", "", None);
    repo(&root, "code/site/node_modules/some-dep", "main", "", None);
    repo(&root, ".cargo/registry/src/crate", "main", "", None);
    repo(&root, "code/tool/target/generated", "main", "", None);
    repo(&root, "a/b/c/d/too-deep", "main", "", None);
    // a worktree has a .git file pointing at the real git folder
    repo(&root, "gitdirs/wt-target", "feature", "", None);
    fs::create_dir_all(root.join("code/worktree")).unwrap();
    let pointer = format!("gitdir: {}\n", root.join("gitdirs/wt-target/.git").display());
    fs::write(root.join("code/worktree/.git"), pointer).unwrap();
    root
}

#[tokio::test]
#[allow(clippy::await_holding_lock, reason = "test_lock serialises the env overrides")]
async fn discover_goldens() {
    let _lock = test_lock();
    let root = fixture();
    let _roots = override_var("REPO_ROOTS", Some(root.to_str().unwrap()));
    let _depth = override_var("REPO_SCAN_DEPTH", Some("4"));

    // finds real repositories and none of the junk
    let scan = scan_repos().await;
    let prefix = format!("{}/", root.display());
    let mut found: Vec<&str> = scan
        .repos
        .iter()
        .map(|r| r.path.strip_prefix(&prefix).unwrap())
        .collect();
    found.sort();
    assert_eq!(found, ["code/app", "code/old", "code/worktree", "gitdirs/wt-target"]);
    assert!(!scan.truncated);
    assert_eq!(scan.roots, [root.display().to_string()]);

    // reads branch, remote and last activity from the .git folder
    let by_name = |n: &str| scan.repos.iter().find(|r| r.name == n).unwrap();
    assert_eq!(by_name("app").branch.as_deref(), Some("main"));
    assert_eq!(by_name("app").remote.as_deref(), Some("git@github.com:me/app.git"));
    assert_eq!(by_name("old").branch.as_deref(), Some("legacy"));
    assert_eq!(by_name("old").active.as_deref(), Some("2024-01-01T00:00:00.000Z"));
    assert_eq!(by_name("worktree").branch.as_deref(), Some("feature"));

    // lists the most recently active repositories first
    let names: Vec<&str> = scan.repos.iter().map(|r| r.name.as_str()).collect();
    let at = |n: &str| names.iter().position(|x| *x == n).unwrap();
    assert!(at("app") < at("old"));
    assert_eq!(names.last(), Some(&"old"));

    fs::remove_dir_all(&root).unwrap();
}

#[tokio::test]
async fn pick_repo_outside_a_repo() {
    sloppy_core::init_for_tests();
    let dir = std::env::temp_dir().join(format!("sloppy-code-pick-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let err = pick_repo(dir.clone()).await.unwrap_err();
    assert_eq!(
        err.to_string(),
        format!("{} is not inside a git repository", dir.display())
    );
    fs::remove_dir_all(&dir).unwrap();
}
