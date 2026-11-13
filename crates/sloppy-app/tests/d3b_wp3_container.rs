//! owner: D3b-WP3 — 31 R4–R11, R17–R34: headless FileDiff goldens
#![cfg(feature = "testing")]

use rune::{Cx, El, col};
use sloppy_app::{
    testing::Headless,
    ui::diff::{DiffViewState, FileDiff},
};
use sloppy_core::types::{DiffFile, FileChanges, FileStatus, Layout};
use std::{rc::Rc, sync::Arc};

struct State {
    diff: DiffViewState,
    files: Arc<Vec<DiffFile>>,
    version: u64,
    reviewed: bool,
    expanded: bool,
    layout: Layout,
    only: Option<Vec<String>>,
    source: Option<(String, String)>,
}
fn state(file: DiffFile) -> State {
    sloppy_core::init_for_tests();
    State {
        diff: DiffViewState::default(),
        files: Arc::new(vec![file]),
        version: 1,
        reviewed: false,
        expanded: false,
        layout: Layout::Unified,
        only: None,
        source: None,
    }
}
fn component(s: &State) -> FileDiff<State> {
    let mut f = FileDiff::<State>::new(s.files.clone(), 0, s.version, (|s| &s.diff, |s| &mut s.diff))
        .reviewed(s.reviewed, Rc::new(|s, on| s.reviewed = on))
        .expanded(s.expanded)
        .layout(s.layout);
    if let Some(only) = &s.only {
        f = f.only(only.clone());
    }
    if let Some((repo, rev)) = &s.source {
        f = f.source(repo.clone(), rev.clone());
    }
    f
}
fn view(s: &State, cx: &mut Cx<State>) -> El {
    col()
        .key("viewport")
        .w_full()
        .h_full()
        .scroll_xy()
        .child(component(s).build(s, cx))
}
fn file() -> DiffFile {
    sloppy_diff::parse_diff("diff --git a/src/a.ts b/src/a.ts\n--- a/src/a.ts\n+++ b/src/a.ts\n@@ -1,2 +1,2 @@ title\n unchanged\n-old\n+new\n").remove(0)
}

#[test]
fn header_and_fold_toggle() {
    let mut h = Headless::new(state(file()), view, (1200., 700.));
    assert!(h.find_text("a.ts").is_some());
    assert!(h.find_text("+1").is_some());
    assert!(h.find_text("−1").is_some());
    assert!(h.find_text("new").is_some());
    h.click("file-0/toggle");
    assert!(h.find_text("new").is_none());
    h.click("file-0/toggle");
    assert!(h.find_text("new").is_some());
}

#[test]
fn noise_formatting_reviewed_and_expanded_headers() {
    for kind in 0..3 {
        let mut f = file();
        if kind == 0 {
            f.new_path = "Cargo.lock".into();
        }
        if kind == 1 {
            f.changes = Some(FileChanges { formatting_only: true });
        }
        let mut s = state(f);
        s.reviewed = kind == 2;
        let mut h = Headless::new(s, view, (1200., 700.));
        assert!(h.find_text("new").is_none());
        if kind == 1 {
            assert!(h.find_text("formatting only").is_some());
        }
        h.click("file-0/toggle");
        assert!(h.find_text("new").is_some());
    }
    let mut f = file();
    f.new_path = "Cargo.lock".into();
    let mut s = state(f);
    s.expanded = true;
    assert!(Headless::new(s, view, (1200., 700.)).find_text("new").is_some());
}

#[test]
fn binary_empty_rename_delete_and_subset() {
    let mut f = file();
    f.binary = true;
    assert!(
        Headless::new(state(f), view, (1200., 700.))
            .find_text("Binary file not shown")
            .is_some()
    );
    let mut f = file();
    f.hunks.clear();
    assert!(
        Headless::new(state(f), view, (1200., 700.))
            .find_text("No content changes")
            .is_some()
    );
    let mut f = file();
    f.status = FileStatus::Renamed;
    f.old_path = "old.ts".into();
    let h = Headless::new(state(f), view, (1200., 700.));
    assert!(h.find_text("old.ts").is_some());
    assert!(h.find_text("→").is_some());
    let mut f = file();
    f.status = FileStatus::Deleted;
    f.old_path = "deleted.ts".into();
    assert!(
        Headless::new(state(f), view, (1200., 700.))
            .find_text("deleted.ts")
            .is_some()
    );
    let mut s = state(file());
    s.only = Some(vec![]);
    let h = Headless::new(s, view, (1200., 700.));
    assert!(h.find_text("0/1").is_some());
    assert!(h.find_text("No content changes").is_some());
}

#[test]
fn whole_file_fixture_expansion() {
    use sloppy_app::ui::diff::view_state::{FileViewState, WholeLoad};
    use sloppy_git::testing::Fixture;
    sloppy_core::init_for_tests();
    let fix = Fixture::create();
    let (f, whole) = tokio::runtime::Runtime::new().unwrap().block_on(async {
        let output = std::process::Command::new("git")
            .args(["-C", fix.root(), "diff", "--unified=0", "main", "change"])
            .output()
            .unwrap();
        assert!(output.status.success());
        let patch = String::from_utf8(output.stdout).unwrap();
        let f = sloppy_diff::parse_diff(&patch)
            .into_iter()
            .find(|f| f.new_path == "src/cart.ts")
            .unwrap();
        let w = sloppy_diff::get_whole_file(fix.root(), "change", &f.new_path)
            .await
            .unwrap();
        (f, w)
    });
    let gaps = sloppy_diff::gaps_of(&f.hunks, &whole).unwrap();
    assert!(!gaps.after.is_empty() || gaps.before.iter().any(|g| !g.is_empty()));
    let gap_text = gaps
        .before
        .iter()
        .chain([&gaps.after])
        .flatten()
        .find(|l| !l.text.is_empty())
        .unwrap()
        .text
        .clone();
    let mut s = state(f);
    s.source = Some((fix.root().into(), "change".into()));
    s.diff.files.insert(
        s.files[0].id.clone(),
        FileViewState {
            whole: Some(WholeLoad {
                file_version: 1,
                gaps: Some(gaps),
                error: None,
            }),
            ..Default::default()
        },
    );
    let key = format!("{}/whole", s.files[0].id);
    let mut h = Headless::new(s, view, (1400., 1600.));
    h.click(&key);
    assert!(h.find_text(&gap_text).is_some());
    assert!(
        component(h.state())
            .rows(h.state())
            .iter()
            .any(|r| matches!(r, sloppy_app::ui::diff::model::RowItem::Gap { .. }))
    );
    h.click(&key);
    assert!(
        !component(h.state())
            .rows(h.state())
            .iter()
            .any(|r| matches!(r, sloppy_app::ui::diff::model::RowItem::Gap { .. }))
    );
}
