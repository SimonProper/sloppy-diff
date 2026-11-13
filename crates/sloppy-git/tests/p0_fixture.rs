//! owner: P0 — 04 §2.7 fixture smoke test; 04 §2.5 fake diff asset
#![cfg(feature = "testing")]

use std::process::Command;

use sloppy_git::testing::{AFTER, BEFORE, Fixture, ISOLATED, TestRepo};

fn git(root: &str, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .envs(ISOLATED)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn fixture_has_a_change_branch_with_the_five_paths() {
    let f = Fixture::create();
    let paths: Vec<&str> = AFTER.iter().map(|(p, _)| *p).collect();
    assert_eq!(
        paths,
        [
            "src/cart.ts",
            "src/format.ts",
            "src/label.ts",
            "NOTES.txt",
            "src/util.ts"
        ]
    );
    assert_eq!(git(f.root(), &["rev-parse", "--abbrev-ref", "HEAD"]).trim(), "change");
    let mut changed: Vec<String> = git(f.root(), &["diff", "--name-only", "main", "change"])
        .lines()
        .map(String::from)
        .collect();
    changed.sort();
    let mut want: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
    want.sort();
    assert_eq!(changed, want);
    for (path, content) in BEFORE {
        assert_eq!(git(f.root(), &["show", &format!("main:{path}")]), *content);
    }
    assert!(std::path::Path::new(f.root()).is_absolute());
    let root = f.root().to_string();
    drop(f);
    assert!(!std::path::Path::new(&root).exists(), "removed on drop");
}

#[test]
fn fixture_write_and_commit() {
    let f = Fixture::create();
    f.write("deep/new.txt", "hi\n");
    f.commit("more");
    assert_eq!(git(f.root(), &["log", "-1", "--format=%s"]).trim(), "more");
}

#[tokio::test]
async fn graph_matches_git_test_ts() {
    let r = TestRepo::graph();
    assert_eq!(
        r.git(&["log", "--format=%s", "--first-parent", "main"]),
        "m3\nmerge done\nm2\nm1"
    );
    assert_eq!(r.git(&["log", "--format=%s", "done"]), "d1\nm1");
    assert_eq!(r.git(&["log", "--format=%s", "stacked"]), "k1\nf1\nm1");
    assert_eq!(r.sha("m2").await.len(), 12);
    assert_eq!(r.sha("m2").await, r.git(&["rev-parse", "--short=12", "m2"]));
    r.at(1_700_000_000, &["branch", "late", "m1"]);
    assert_eq!(
        r.git(&["reflog", "show", "--date=unix", "--format=%gd", "late"]),
        "late@{1700000000}"
    );
}

/// Regenerates assets/fixture/main..change.diff for the `fake` feature with D3a-R12's exact command:
/// `cargo test -p sloppy-git --features testing --test p0_fixture -- --ignored`
#[test]
#[ignore]
fn regenerate_fake_diff() {
    let f = Fixture::create();
    let args = [
        "-C",
        f.root(),
        "-c",
        "core.quotePath=false",
        "diff",
        "--no-color",
        "--no-ext-diff",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        "--find-renames",
        "main",
        "change",
        "--",
    ];
    let out = Command::new("git").args(args).envs(ISOLATED).output().unwrap();
    assert!(out.status.success());
    let target = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/fixture/main..change.diff");
    std::fs::write(target, out.stdout).unwrap();
}
