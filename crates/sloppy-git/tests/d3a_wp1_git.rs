//! owner: D3a-WP1 — 30 §9.2 T-GIT-1..29 (port of git.test.ts). Each test builds its own graph: the
//! "shared" rows only shared one to save time, none depends on what another added.
#![cfg(feature = "testing")]

use sloppy_core::types::BranchBase;
use sloppy_core::{Error, Failure, ProcessError, error_message};
use sloppy_git::testing::{Fixture, TestRepo};
use sloppy_git::*;

async fn base(r: &TestRepo, name: &str, default: &str) -> Option<BranchBase> {
    branch_base(r.root(), name, Some(default)).await.unwrap()
}

async fn want(r: &TestRepo, name: &str, rev: &str, merged: bool) -> Option<BranchBase> {
    Some(BranchBase {
        name: name.into(),
        merge_base: r.sha(rev).await,
        merged,
    })
}

/// origin is behind on main and has an older copy of feature.
fn remotes() -> TestRepo {
    let r = TestRepo::graph();
    r.git(&["update-ref", "refs/remotes/origin/main", "m2"]);
    r.git(&["update-ref", "refs/remotes/origin/feature", "f1"]);
    r
}

async fn nearest(r: &TestRepo, rev: &str, default: &str, prefer: &[&str]) -> Option<String> {
    nearest_branch(r.root(), rev, Some(default), prefer).await.unwrap()
}

#[tokio::test]
async fn t_git_1_off_main() {
    let r = TestRepo::graph();
    assert_eq!(base(&r, "feature", "main").await, want(&r, "main", "m1", false).await);
}

#[tokio::test]
async fn t_git_2_off_a_feature_branch() {
    let r = TestRepo::graph();
    assert_eq!(
        base(&r, "stacked", "main").await,
        want(&r, "feature", "f1", false).await
    );
}

#[tokio::test]
async fn t_git_3_later_sibling_loses_to_default() {
    let r = TestRepo::graph();
    assert_eq!(base(&r, "feature", "main").await.unwrap().name, "main");
    assert_eq!(base(&r, "sibling", "main").await, want(&r, "main", "m2", false).await);
}

#[tokio::test]
async fn t_git_4_merged() {
    let r = TestRepo::graph();
    assert_eq!(base(&r, "done", "main").await, want(&r, "main", "m1", true).await);
}

#[tokio::test]
async fn t_git_5_nothing_of_its_own() {
    let r = TestRepo::graph();
    r.git(&["branch", "fresh", "main"]);
    r.git(&["branch", "old", "m2"]);
    // made and never committed on: nothing, not the last commit of the branch they were taken off
    assert_eq!(base(&r, "fresh", "main").await, want(&r, "main", "main", false).await);
    assert_eq!(base(&r, "old", "main").await, want(&r, "main", "m2", false).await);
    // still nothing once it's rebased onto a main that moved on, or taken off a branch that isn't the default
    r.git(&["checkout", "-q", "old"]);
    r.git(&["rebase", "-q", "main"]);
    assert_eq!(base(&r, "old", "main").await, want(&r, "main", "main", false).await);
    r.git(&["branch", "side", "feature"]);
    assert_eq!(
        base(&r, "side", "main").await,
        want(&r, "feature", "feature", false).await
    );
    // fast-forwarded into main after work of its own, its last commit is still what it shows
    r.git(&["checkout", "-q", "-b", "landed", "main"]);
    r.commit("l1");
    r.git(&["checkout", "-q", "main"]);
    r.git(&["merge", "-q", "--ff-only", "landed"]);
    assert_eq!(base(&r, "landed", "main").await, want(&r, "main", "main^", false).await);
}

#[tokio::test]
async fn t_git_6_default_without_remote() {
    let r = TestRepo::graph();
    assert_eq!(base(&r, "main", "main").await, None);
}

#[tokio::test]
async fn t_git_7_synced_default_branch() {
    let r = TestRepo::graph();
    r.git(&["update-ref", "refs/remotes/origin/main", "main"]);
    let e = describe_branch(r.root(), "main", Some("origin/main"))
        .await
        .unwrap_err();
    assert!(matches!(&e, Error::NoUnpushedCommits(n) if n == "main"), "{e:?}");
    assert_eq!(
        e.to_string(),
        "main is the default branch and has nothing unpushed, pick a range instead"
    );
}

#[tokio::test]
async fn t_git_8_default_with_unpushed() {
    let r = TestRepo::graph();
    r.git(&["update-ref", "refs/remotes/origin/main", "m2"]);
    let info = describe_branch(r.root(), "main", Some("origin/main")).await.unwrap();
    assert_eq!(info.name, "main");
    assert_eq!(info.base, "origin/main");
    assert_eq!(info.merge_base, r.sha("m2").await);
    assert_eq!(info.tip, r.sha("main").await);
    assert!(info.commits.iter().any(|c| c.subject == "m3"));
}

#[tokio::test]
async fn t_git_9_unrelated() {
    let r = TestRepo::graph();
    r.git(&["checkout", "-q", "--orphan", "unrelated"]);
    r.commit("u1");
    let e = describe_branch(r.root(), "unrelated", Some("main")).await.unwrap_err();
    assert!(!matches!(e, Error::NoUnpushedCommits(_)));
    assert_eq!(
        e.to_string(),
        "Couldn't tell which branch unrelated was taken from, pick a range instead"
    );
}

#[tokio::test]
async fn t_git_10_root_only_range() {
    let r = TestRepo::graph();
    r.git(&["branch", "root-only", "m1"]);
    let start = resolve_start(r.root(), "root-only^").await.unwrap();
    let stop = resolve_commit(r.root(), "root-only").await.unwrap();
    assert_eq!(start, empty_tree(r.root()).await.unwrap());
    assert_ne!(stop, r.sha("HEAD").await);
    let subjects: Vec<String> = commits_in_range(r.root(), &start, &stop)
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.subject)
        .collect();
    assert_eq!(subjects, ["m1"]);
}

#[tokio::test]
async fn t_git_11_merged_in_branch_is_not_the_base() {
    let r = TestRepo::graph();
    r.git(&["checkout", "-q", "-b", "combined", "f1"]);
    r.git(&["merge", "-q", "--no-ff", "-m", "merge sibling", "sibling"]);
    assert_eq!(
        base(&r, "combined", "main").await,
        want(&r, "feature", "f1", false).await
    );
}

#[tokio::test]
async fn t_git_12_caught_up_with_main() {
    let r = TestRepo::graph();
    r.git(&["checkout", "-q", "-b", "catchup", "m2"]);
    r.commit("c1");
    r.git(&["checkout", "-q", "main"]);
    r.commit("m4");
    r.git(&["checkout", "-q", "catchup"]);
    r.git(&["merge", "-q", "--no-ff", "-m", "merge main", "main"]);
    r.commit("c2");
    assert_eq!(base(&r, "catchup", "main").await, want(&r, "main", "main", false).await);
}

#[tokio::test]
async fn t_git_13_own_remote_copy_is_not_the_base() {
    let r = remotes();
    assert_eq!(base(&r, "feature", "origin/main").await.unwrap().name, "main");
}

#[tokio::test]
async fn t_git_14_default_against_pushed() {
    let r = remotes();
    assert_eq!(
        base(&r, "main", "origin/main").await,
        want(&r, "origin/main", "m2", false).await
    );
}

#[tokio::test]
async fn t_git_15_taken_off_the_pushed_copy() {
    let r = TestRepo::graph();
    r.at(1, &["update-ref", "refs/remotes/origin/sibling", "sibling"]);
    r.at(2, &["branch", "next", "origin/sibling"]);
    r.git(&["branch", "-D", "sibling"]);
    r.at(3, &["checkout", "-q", "-b", "sibling", "origin/sibling"]);
    r.commit("s2");
    assert_eq!(base(&r, "sibling", "main").await, want(&r, "main", "m2", false).await);
}

#[tokio::test]
async fn t_git_16_taken_off_the_pushed_copy_only_on_a_remote() {
    let r = TestRepo::graph();
    r.at(1, &["update-ref", "refs/remotes/origin/sibling", "sibling"]);
    r.at(2, &["checkout", "-q", "-b", "next", "origin/sibling"]);
    r.commit("n1");
    r.at(3, &["update-ref", "refs/remotes/origin/next", "next"]);
    r.git(&["checkout", "-q", "sibling"]);
    r.git(&["branch", "-D", "next"]);
    r.commit("s2");
    assert_eq!(base(&r, "sibling", "main").await, want(&r, "main", "m2", false).await);
}

#[tokio::test]
async fn t_git_17_taken_off_a_remote_only_branch() {
    let r = TestRepo::graph();
    r.git(&["checkout", "-q", "-b", "theirs", "main"]);
    r.commit("t1");
    r.at(1, &["update-ref", "refs/remotes/origin/theirs", "theirs"]);
    r.git(&["checkout", "-q", "main"]);
    r.git(&["branch", "-D", "theirs"]);
    r.at(2, &["checkout", "-q", "-b", "mine", "origin/theirs"]);
    r.commit("y1");
    assert_eq!(
        base(&r, "mine", "main").await,
        want(&r, "origin/theirs", "origin/theirs", false).await
    );
}

#[tokio::test]
async fn t_git_18_local_copy_wins() {
    let r = remotes();
    assert_eq!(base(&r, "stacked", "origin/main").await.unwrap().name, "feature");
}

#[tokio::test]
async fn t_git_19_local_over_remote_copy() {
    let r = remotes();
    assert_eq!(
        nearest(&r, "f1", "main", &["feature"]).await.as_deref(),
        Some("feature")
    );
    assert_eq!(
        nearest(&r, "f1", "main", &["stacked"]).await.as_deref(),
        Some("stacked")
    );
}

#[tokio::test]
async fn t_git_20_default_named_by_remote() {
    let r = remotes();
    assert_eq!(nearest(&r, "m1", "origin/main", &[]).await.as_deref(), Some("main"));
}

#[tokio::test]
async fn t_git_21_former_tips_after_rebase() {
    let r = TestRepo::graph();
    let before = r.git(&["rev-parse", "feature"]);
    r.git(&["rebase", "-q", "main", "feature"]);
    let tips = former_tips(r.root(), "feature").await.unwrap();
    assert_eq!(tips[0], r.git(&["rev-parse", "feature"]));
    assert!(tips.contains(&before));
}

#[tokio::test]
async fn t_git_22_main_commits_belong_to_main() {
    let r = TestRepo::graph();
    assert_eq!(nearest(&r, "m1", "main", &[]).await.as_deref(), Some("main"));
    assert_eq!(nearest(&r, "m2", "main", &[]).await.as_deref(), Some("main"));
}

#[tokio::test]
async fn t_git_23_branch_commits_belong_to_their_branch() {
    let r = TestRepo::graph();
    for b in ["feature", "stacked", "done"] {
        assert_eq!(nearest(&r, b, "main", &[]).await.as_deref(), Some(b));
    }
}

#[tokio::test]
async fn t_git_24_ties_go_to_preferred() {
    let r = TestRepo::graph();
    assert_eq!(
        nearest(&r, "f1", "main", &["stacked"]).await.as_deref(),
        Some("stacked")
    );
}

#[tokio::test]
async fn t_git_25_read_file_at_stays_inside() {
    let root = std::env::temp_dir().canonicalize().unwrap();
    let root = root.to_str().unwrap();
    let err = |r: Result<Option<String>, Error>| r.unwrap_err().to_string();
    assert!(err(read_file_at(root, "", "../etc/passwd").await).starts_with("Invalid path"));
    assert!(err(read_file_at(root, "", "/etc/passwd").await).starts_with("Invalid path"));
    assert!(err(read_file_at(root, "--output=x", "a").await).starts_with("Invalid revision"));
}

#[test]
fn t_git_26_error_message() {
    let e = |stderr: &str| {
        Error::Process(ProcessError {
            program: "git".into(),
            args: vec!["show".into()],
            argv: vec!["-C".into(), "/r".into(), "show".into()],
            cwd: Some("/r".into()),
            code: Some(128),
            failure: Failure::Exit,
            stdout: String::new(),
            stderr: stderr.into(),
        })
    };
    assert_eq!(error_message(&e("fatal: bad revision 'x'\n")), "bad revision 'x'");
    assert_eq!(error_message(&e("")), "Command failed: git -C /r show");
}

#[tokio::test]
async fn t_git_26_real_git_error() {
    let r = TestRepo::graph();
    let Error::Process(e) = resolve_commit(r.root(), "nope").await.unwrap_err() else {
        panic!()
    };
    assert_eq!(e.args, ["rev-parse", "--short=12", "--verify", "nope^{commit}"]);
    assert_eq!(e.cwd.as_deref(), Some(std::path::Path::new(r.root())));
    assert_eq!(e.code, Some(128));
    assert!(e.message().starts_with(&format!(
        "Command failed: git -C {} rev-parse --short=12 --verify nope^{{commit}}\n",
        r.root()
    )));
    assert_eq!(
        git(r.root(), &["rev-parse", "--abbrev-ref", "HEAD"]).await.unwrap(),
        "main\n"
    );
}

#[tokio::test]
async fn t_git_27_check_rev() {
    let r = TestRepo::graph();
    for bad in ["", "-x", "a b", "a\tb"] {
        let e = resolve_commit(r.root(), bad).await.unwrap_err();
        assert!(matches!(e, Error::BadRequest(_)));
        assert_eq!(e.to_string(), format!("Invalid revision: {bad}"));
    }
    // accepted: reaches git, which may still not find it
    for ok in ["HEAD~3", "a..b", "main^{commit}"] {
        let e = list_commits(r.root(), ok, 1).await;
        assert!(e.is_ok(), "{ok}: {e:?}");
    }
}

#[test]
fn t_git_28_is_default_branch() {
    assert!(is_default_branch("main", Some("main")));
    assert!(is_default_branch("main", Some("origin/main")));
    assert!(!is_default_branch("origin/main", Some("main")));
    assert!(!is_default_branch("main", None));
}

#[tokio::test]
async fn t_git_29_working_tree_has_untracked() {
    let f = Fixture::create();
    f.write("x.txt", "hi\n");
    let diff = read_diff(f.root(), "", "").await.unwrap();
    assert!(
        diff.ends_with(
            "diff --git a/x.txt b/x.txt\nnew file mode 100644\nindex 0000000..45b983b\n--- /dev/null\n+++ b/x.txt\n@@ -0,0 +1 @@\n+hi\n"
        ),
        "{diff}"
    );
}

// Beyond the table: the other reads, against the Fixture and the graph.

#[tokio::test]
async fn reads_on_the_fixture() {
    let f = Fixture::create();
    let root = f.root();
    assert_eq!(repo_root(root).await.unwrap(), root);
    assert_eq!(current_branch(root).await.as_deref(), Some("change"));
    assert_eq!(default_branch(root).await.as_deref(), Some("main"));
    assert_eq!(
        read_diff(root, "main", "change").await.unwrap(),
        sloppy_git_fixture_diff()
    );
    let before = sloppy_git::testing::BEFORE[0];
    assert_eq!(
        read_file_at(root, "main", before.0).await.unwrap().as_deref(),
        Some(before.1)
    );
    assert_eq!(read_file_at(root, "main", "nope.txt").await.unwrap(), None);
    f.write("w.txt", "here\n");
    assert_eq!(
        read_file_at(root, "", "w.txt").await.unwrap().as_deref(),
        Some("here\n")
    );
    assert_eq!(read_file_at(root, "", "gone.txt").await.unwrap(), None);
    // every file at a rev, and in the working tree with the new one
    let at_main = list_files(root, "main").await.unwrap();
    assert!(at_main.contains(&before.0.to_string()), "{at_main:?}");
    assert!(!at_main.contains(&"w.txt".to_string()));
    assert!(list_files(root, "").await.unwrap().contains(&"w.txt".to_string()));
    assert!(list_files(root, "--output=x").await.is_err());
    // untracked files with a space and a binary
    f.write("new file.txt", "hello\n");
    std::fs::write(format!("{root}/b.bin"), [0u8, 1, 2]).unwrap();
    let wt = read_diff(root, "", "").await.unwrap();
    assert!(wt.contains("+++ b/new file.txt\t\n@@ -0,0 +1 @@\n+hello\n"), "{wt}");
    assert!(wt.contains("Binary files /dev/null and b/b.bin differ\n"), "{wt}");

    let branches = list_branches(root).await.unwrap();
    let names: Vec<&str> = branches.iter().map(|b| b.name.as_str()).collect();
    assert!(names.contains(&"main") && names.contains(&"change"), "{names:?}");
    assert!(
        branches
            .iter()
            .any(|b| b.name == "change" && b.current && b.subject == "after")
    );

    let commits = list_commits(root, "", 200).await.unwrap();
    assert_eq!(
        commits.iter().map(|c| c.subject.as_str()).collect::<Vec<_>>(),
        ["after", "before"]
    );
    assert_eq!(commits[0].refs, ["change"]);
    assert_eq!(commits[0].parents, [commits[1].sha.clone()]);
    assert!(commits[1].parents.is_empty());
    assert_eq!(recent_commits(root, 300).await.unwrap().len(), 2);

    let info = commit_info(root, "change").await.unwrap();
    assert_eq!((info.subject.as_str(), info.body.as_str()), ("after", ""));
    assert_eq!(info.hash.len(), 40);
    assert_eq!(info.parent_hashes.len(), 1);
    assert_eq!(
        commit_info(root, "nope").await.unwrap_err().to_string(),
        "No commit named nope"
    );
    assert_eq!(
        merge_base(root, "main", "change").await.unwrap(),
        Some(resolve_commit(root, "main").await.unwrap())
    );
    assert_eq!(merge_base(root, "main", "nope").await.unwrap(), None);
    assert!(commit_log(root, "main", "change").await.unwrap().starts_with("commit "));
    let state = ref_state(root).await.unwrap();
    assert!(
        state.starts_with(&format!("{}\nrefs/heads/change\n", info.hash)),
        "{state}"
    );
}

fn sloppy_git_fixture_diff() -> &'static str {
    include_str!("../assets/fixture/main..change.diff")
}
