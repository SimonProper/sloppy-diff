//! owner: D1-WP3 — 10 §9.1 page load (port of page.server.test.ts) on D3a's fixture.

use std::path::PathBuf;
use std::process::Command;

use futures::StreamExt;
use sloppy_app::nav::{DiffRequest, Location, PageLoadEvent, Route};
use sloppy_app::page::load_page;
use sloppy_core::prefs::Prefs;
use sloppy_core::types::{DiffPayload, FileStatus, PageData};
use sloppy_git::testing::{Fixture, ISOLATED};

/// `Page ∪ Diff`, or the `Redirect` (and whether anything followed it).
enum Data {
    Redirect(Location, usize),
    Loaded(PageData, DiffPayload),
}

impl Data {
    fn diff(&self) -> &DiffPayload {
        match self {
            Data::Loaded(_, d) => d,
            Data::Redirect(..) => panic!("expected a page, got a redirect"),
        }
    }
}

async fn run(root: &str, query: &[(&str, &str)]) -> Data {
    sloppy_core::init_for_tests();
    let mut loc = Location::new(Route::Diff);
    loc.set("repo", root);
    for (k, v) in query {
        loc.set(k, v);
    }
    let prefs = Prefs::open(PathBuf::from("/nonexistent/d1_wp3/prefs.json"));
    let events: Vec<_> = load_page(DiffRequest::from_location(&loc, &prefs, false))
        .map(|e| e.expect("no stream error"))
        .collect()
        .await;
    let mut it = events.into_iter();
    match it.next() {
        Some(PageLoadEvent::Redirect(to)) => Data::Redirect(to, it.count()),
        Some(PageLoadEvent::Page(page)) => match it.next() {
            Some(PageLoadEvent::Diff(diff)) => Data::Loaded(page, diff),
            other => panic!("Page then {other:?}"),
        },
        other => panic!("first event {other:?}"),
    }
}

fn git(root: &str, args: &[&str]) -> String {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(root)
        .envs(ISOLATED)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn paths(d: &DiffPayload) -> Vec<String> {
    let mut p: Vec<String> = d.files.iter().map(|f| f.new_path.clone()).collect();
    p.sort();
    p
}

fn total(timing: &str) -> bool {
    timing
        .split("total;dur=")
        .nth(1)
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
}

#[tokio::test]
async fn t1_each_mode_loads_with_timing() {
    let f = Fixture::create();
    for query in [
        &[][..],
        &[("branch", "change")],
        &[("commit", "change")],
        &[("from", "main"), ("to", "change")],
    ] {
        let data = run(f.root(), query).await;
        let d = data.diff();
        assert_eq!(d.error, None, "{query:?}");
        assert!(total(&d.timing), "{query:?}: {}", d.timing);
    }
}

#[tokio::test]
async fn t2_second_visit_is_cached() {
    let f = Fixture::create();
    run(f.root(), &[("commit", "change")]).await;
    let data = run(f.root(), &[("commit", "change")]).await;
    let d = data.diff();
    assert_eq!(
        paths(d),
        [
            "NOTES.txt",
            "src/cart.ts",
            "src/format.ts",
            "src/label.ts",
            "src/util.ts"
        ]
    );
    assert!(total(&d.timing), "{}", d.timing);
    // `\bdiff;`: no step named exactly "diff"
    assert!(!d.timing.split(", ").any(|e| e.starts_with("diff;")), "{}", d.timing);
}

#[tokio::test]
async fn t3_commit_steps_along_its_branch() {
    let f = Fixture::create();
    let data = run(f.root(), &[("commit", "change")]).await;
    let d = data.diff();
    assert_eq!(d.selection.as_ref().unwrap().on.as_deref(), Some("change"));
    let lane = d.lane.as_ref().unwrap();
    assert_eq!(lane.name, "change");
    assert_eq!(lane.base.as_deref(), Some("main"));
    let subjects: Vec<&str> = lane.commits.iter().map(|c| c.subject.as_str()).collect();
    assert_eq!(subjects, ["after"]);
    assert_eq!(lane.earlier[0].subject, "before");
}

#[tokio::test]
async fn t4_default_branch_redirects_to_its_last_commit() {
    let f = Fixture::create();
    let Data::Redirect(to, after) = run(f.root(), &[("branch", "main"), ("commits", "abc")]).await else {
        panic!("expected a redirect");
    };
    assert_eq!(after, 0, "nothing after the Redirect");
    assert_eq!(
        to.get("commit"),
        Some(git(f.root(), &["rev-parse", "--short=12", "main"]).as_str())
    );
    assert_eq!(to.get("on"), Some("main"));
    assert_eq!(to.get("repo"), Some(f.root()));
    assert!(!to.has("branch") && !to.has("commits"));
}

#[tokio::test]
async fn t5_commit_on_default_branch_follows_history() {
    let f = Fixture::create();
    let data = run(f.root(), &[("commit", "main")]).await;
    let lane = data.diff().lane.clone().unwrap();
    assert_eq!(lane.name, "main");
    assert_eq!(lane.base, None);
    assert!(lane.earlier.is_empty());
}

#[tokio::test]
async fn t6_given_branch_wins() {
    let f = Fixture::create();
    let data = run(f.root(), &[("commit", "main"), ("on", "change")]).await;
    assert_eq!(data.diff().lane.as_ref().unwrap().name, "change");
}

#[tokio::test]
async fn t7_first_commit_as_range_from_nothing() {
    let f = Fixture::create();
    let first = git(f.root(), &["rev-list", "--max-parents=0", "main"]);
    let data = run(f.root(), &[("from", &format!("{first}^")), ("to", &first)]).await;
    let d = data.diff();
    assert_eq!(d.error, None);
    assert!(paths(d).contains(&"src/cart.ts".to_string()));
}

#[tokio::test]
async fn t8_new_commit_on_checked_out_branch() {
    let f = Fixture::create();
    let count = |d: &DiffPayload| {
        d.selection
            .as_ref()
            .unwrap()
            .branch
            .as_ref()
            .unwrap()
            .info
            .commits
            .len()
    };
    assert_eq!(count(run(f.root(), &[("branch", "change")]).await.diff()), 1);
    f.write("extra.txt", "more\n");
    f.commit("another");
    assert_eq!(count(run(f.root(), &[("branch", "change")]).await.diff()), 2);
}

#[tokio::test]
async fn t9_branch_in_a_folder_moves() {
    let f = Fixture::create();
    // a commit of its own on top of `change`, then moved back onto it
    git(f.root(), &["checkout", "-q", "-b", "team/topic", "change"]);
    f.write("topic.txt", "x\n");
    f.commit("topic");
    let short = |rev: &str| git(f.root(), &["rev-parse", "--short=7", rev]);
    let shas = |d: &DiffPayload| -> Vec<String> {
        let b = d.selection.as_ref().unwrap().branch.as_ref().unwrap();
        b.info.commits.iter().map(|c| c.sha.clone()).collect()
    };
    let before = shas(run(f.root(), &[("branch", "team/topic")]).await.diff());
    assert_eq!(before, [short("team/topic")]);
    git(f.root(), &["checkout", "-q", "main"]);
    git(f.root(), &["branch", "-f", "team/topic", "change"]);
    let after = shas(run(f.root(), &[("branch", "team/topic")]).await.diff());
    assert_eq!(after, [short("change")]);
}

#[tokio::test]
async fn t10_range_to_a_moved_branch() {
    let f = Fixture::create();
    git(f.root(), &["branch", "moving", "change"]);
    let q = [("from", "main"), ("to", "moving")];
    assert!(paths(run(f.root(), &q).await.diff()).contains(&"src/cart.ts".to_string()));
    git(f.root(), &["checkout", "-q", "-b", "other", "main"]);
    f.write("only-here.txt", "x\n");
    f.commit("only here");
    git(f.root(), &["branch", "-f", "moving", "other"]);
    assert_eq!(paths(run(f.root(), &q).await.diff()), ["only-here.txt"]);
}

#[tokio::test]
async fn t11_uncommitted_new_files_whatever_the_prefixes() {
    let f = Fixture::create();
    git(f.root(), &["config", "diff.mnemonicPrefix", "true"]);
    f.write("src/cart.ts", "// edited\n");
    f.write("brand-new.ts", "export const x = 1;\n");
    let data = run(f.root(), &[]).await;
    let d = data.diff();
    assert_eq!(paths(d), ["brand-new.ts", "src/cart.ts"]);
    let added = d.files.iter().find(|f| f.new_path == "brand-new.ts").unwrap();
    assert_eq!(added.status, FileStatus::Added);
}

#[tokio::test]
async fn t12_deleted_repo_is_an_error_message() {
    let f = Fixture::create();
    run(f.root(), &[]).await;
    std::fs::remove_dir_all(f.root()).unwrap();
    let data = run(f.root(), &[]).await;
    let Data::Loaded(page, d) = data else {
        panic!("expected a page")
    };
    let e = d.error.unwrap();
    assert!(e.contains("cannot change to") || e.contains("No such file"), "{e}");
    assert!(d.files.is_empty());
    assert_eq!(page.main, None);
    assert_eq!(page.repo, f.root());
}
