//! owner: D3b-WP3 — 31 §7 states: headless FileDiff (loading, flash, reveal, overrides, header, split, overlay, host)
#![cfg(feature = "testing")]

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rune::{Cx, El, GrowthSpec, ScrollSpec, col};
use sloppy_app::testing::Headless;
use sloppy_app::ui::chats::Threads;
use sloppy_app::ui::diff::model::RowItem;
use sloppy_app::ui::diff::{Align, DiffViewState, FileDiff, RowAddr};
use sloppy_core::types::{DiffFile, GuideNote, Layout, LineKind, LineSpan, Side, StepChip, Thread};

struct State {
    diff: DiffViewState,
    threads: Threads,
    files: Arc<Vec<DiffFile>>,
    version: u64,
    reviewed: bool,
    layout: Layout,
    floating: bool,
    extras: bool,
    source: Option<(String, String)>,
}

fn state(file: DiffFile) -> State {
    sloppy_core::init_for_tests();
    State {
        diff: DiffViewState::default(),
        threads: Threads::default(),
        files: Arc::new(vec![file]),
        version: 1,
        reviewed: false,
        layout: Layout::Unified,
        floating: false,
        extras: false,
        source: None,
    }
}

fn component(s: &State) -> FileDiff<State> {
    let mut f = FileDiff::<State>::new(s.files.clone(), 0, s.version, (|s| &s.diff, |s| &mut s.diff))
        .reviewed(s.reviewed, Rc::new(|s, on| s.reviewed = on))
        .layout(s.layout)
        .floating(s.floating)
        .column(900.0);
    if let Some((repo, rev)) = &s.source {
        f = f.source(repo.clone(), rev.clone());
    }
    if s.extras {
        let hunk = s.files[0].hunks[0].id.clone();
        f = f
            .threads((|s| &s.threads, |s| &mut s.threads))
            .notes(vec![GuideNote {
                hunk,
                text: "Why this hunk".into(),
            }])
            .also(vec![StepChip {
                n: 2,
                title: "Later".into(),
                target: "step-2".into(),
                done: false,
            }])
            .href("#file-0".into());
    }
    f
}

fn card(s: &State, cx: &mut Cx<State>) -> El {
    col()
        .key("viewport")
        .w_full()
        .h_full()
        .scroll_xy()
        .child(component(s).build(s, cx))
}

/// The overlay copy (R30) above the card, as a host draws it.
fn with_overlay(s: &State, cx: &mut Cx<State>) -> El {
    let f = component(s);
    col()
        .w_full()
        .h_full()
        .child(f.header(s, cx, true))
        .child(f.build(s, cx))
}

/// A one-file virtual host (10 §6.15 in small): rows keyed by `row_key`, built with a retyped Cx.
fn host(s: &State, cx: &mut Cx<State>) -> El {
    let f = component(s);
    let rows = f.rows(s);
    let keys: Vec<String> = rows.iter().map(|r| f.row_key(r)).collect();
    let row_cx = Rc::new(RefCell::new(cx.retype::<State>()));
    let list = col()
        .key("rows")
        .w_full()
        .min_w(f.content_width(s, 7.5).max(900.0))
        .growth(GrowthSpec::default())
        .virtual_rows(
            rows.len(),
            20.0,
            move |_, i| keys[i].clone().into(),
            move |s: &State, i| component(s).build_row(s, &mut row_cx.borrow_mut(), &rows[i]),
        );
    col()
        .key("viewport")
        .w_full()
        .h_full()
        .scroll(ScrollSpec { stick_bottom: false })
        .scroll_xy()
        .child(list)
}

fn parse(patch: &str) -> DiffFile {
    sloppy_diff::parse_diff(patch).remove(0)
}

fn file() -> DiffFile {
    parse(
        "diff --git a/src/a.ts b/src/a.ts\n--- a/src/a.ts\n+++ b/src/a.ts\n@@ -1,2 +1,2 @@ title\n unchanged\n-old\n+new\n",
    )
}

fn tall(n: usize) -> DiffFile {
    let body: String = (0..n).map(|i| format!(" line {i}\n")).collect();
    parse(&format!(
        "diff --git a/t.rs b/t.rs\n--- a/t.rs\n+++ b/t.rs\n@@ -1,{n} +1,{n} @@\n{body}"
    ))
}

/// What a host does when its FileDiffs change: hand them to the page list (D3b-WP4 `set_page`).
fn listed(h: &mut Headless<State>) {
    let page = vec![component(h.state()).page_file()];
    h.state_mut().diff.set_page(page);
}

/// Runs the view again after a direct state change, with no exit fades left in the tree.
fn rebuild(h: &mut Headless<State>) {
    listed(h);
    h.rt.update(|_, tx| tx.instant());
    h.frame();
}

#[test]
fn whole_file_loads_through_poll() {
    use sloppy_git::testing::Fixture;
    let fix = Fixture::create();
    let out = std::process::Command::new("git")
        .args(["-C", fix.root(), "diff", "--unified=0", "main", "change"])
        .output()
        .unwrap();
    let f = sloppy_diff::parse_diff(&String::from_utf8(out.stdout).unwrap())
        .into_iter()
        .find(|f| f.new_path == "src/cart.ts")
        .unwrap();
    let mut s = state(f);
    s.source = Some((fix.root().into(), "change".into()));
    let mut h = Headless::new(s, card, (1400.0, 1600.0));
    listed(&mut h);
    let key = format!("{}/whole", h.state().files[0].id);
    let has_gap = |h: &Headless<State>| {
        component(h.state())
            .rows(h.state())
            .iter()
            .any(|r| matches!(r, RowItem::Gap { .. }))
    };

    // loading: on, nothing delivered until the host polls
    h.click(&key);
    let fv = &h.state().diff.files[&h.state().files[0].id];
    assert!(fv.show_whole && fv.whole.is_none());
    assert!(!has_gap(&h));

    h.rt.poll = Some(|s, _, tx| s.diff.poll(tx));
    let deadline = Instant::now() + Duration::from_secs(10);
    while h.state().diff.files[&h.state().files[0].id].whole.is_none() {
        assert!(Instant::now() < deadline, "the whole file never arrived");
        std::thread::sleep(Duration::from_millis(2));
        h.frame();
    }
    if sloppy_core::fixtures::enabled() {
        // the fake read is an empty file, which no longer matches the hunks (R19 banner)
        assert!(
            h.find_text("The file changed since the diff was read, reload to see it whole")
                .is_some()
        );
        assert!(!has_gap(&h));
    } else {
        assert!(has_gap(&h));
        let w = component(h.state()).content_width(h.state(), 7.5);
        assert!(w > 0.0);
    }

    // off and on again reuses the read
    h.click(&key);
    assert!(!has_gap(&h));
    h.click(&key);
    assert!(h.state().diff.files[&h.state().files[0].id].whole.is_some());
}

#[test]
fn flash_marks_rows_and_poll_fades_it() {
    let mut s = state(file());
    s.layout = Layout::Split;
    let mut h = Headless::new(s, card, (1200.0, 700.0));
    rebuild(&mut h);
    let hunk = h.state().files[0].hunks[0].id.clone();
    let addr = |index, side| RowAddr {
        file: "file-0".into(),
        hunk: hunk.clone(),
        index,
        side,
    };

    // split with a side: only that side's cells (the del line has no new cell)
    let span = LineSpan {
        hunk: hunk.clone(),
        start: 0,
        end: 2,
        side: Some(Side::New),
    };
    h.state_mut().diff.flash(&span);
    let mut got: Vec<_> = h.state().diff.flashes.keys().cloned().collect();
    got.sort_by_key(|a| a.index);
    assert_eq!(got, vec![addr(0, Some(Side::New)), addr(2, Some(Side::New))]);

    // the wash runs while poll keeps waking, then clears
    h.rt.update(|s, tx| assert!(s.diff.poll(tx)));
    for at in h.state_mut().diff.flashes.values_mut() {
        *at -= Duration::from_secs(1);
    }
    h.rt.update(|s, tx| assert!(s.diff.poll(tx)));
    assert!(h.state().diff.flashes.is_empty());
    h.rt.update(|s, tx| assert!(!s.diff.poll(tx)));

    // unified: no side
    h.state_mut().layout = Layout::Unified;
    rebuild(&mut h);
    h.state_mut().diff.flash(&LineSpan {
        hunk: hunk.clone(),
        start: 1,
        end: 1,
        side: Some(Side::Old),
    });
    assert_eq!(
        h.state().diff.flashes.keys().cloned().collect::<Vec<_>>(),
        vec![addr(1, None)]
    );
}

#[test]
fn reveal_opens_a_folded_file_and_answers_the_new_cell() {
    let mut f = file();
    f.new_path = "Cargo.lock".into();
    let mut s = state(f);
    s.layout = Layout::Split;
    let mut h = Headless::new(s, card, (1200.0, 700.0));
    rebuild(&mut h);
    assert!(h.find_text("new").is_none());
    let hunk = h.state().files[0].hunks[0].id.clone();

    let reveal = |h: &mut Headless<State>, i| futures::executor::block_on(h.state_mut().diff.reveal_line(&hunk, i));
    let ctx = reveal(&mut h, 0).unwrap();
    assert_eq!(
        (ctx.side, ctx.kind, ctx.file.as_str()),
        (Some(Side::New), LineKind::Ctx, "file-0")
    );
    let del = reveal(&mut h, 1).unwrap();
    assert_eq!((del.side, del.kind), (Some(Side::Old), LineKind::Del));
    assert!(futures::executor::block_on(h.state_mut().diff.reveal_line("nope", 0)).is_none());
    rebuild(&mut h);
    assert!(h.find_text("new").is_some());
}

#[test]
fn hand_override_clears_when_the_file_or_reviewed_changes() {
    let mut f = file();
    f.new_path = "Cargo.lock".into();
    let mut h = Headless::new(state(f), card, (1200.0, 700.0));
    h.click("file-0/toggle");
    assert!(h.find_text("new").is_some());
    // a reloaded diff (new files_version) starts from the derived state again
    h.state_mut().version = 2;
    rebuild(&mut h);
    assert!(h.find_text("new").is_none());
    // reviewing closes, unreviewing goes back to the default, not to the old override
    h.click("file-0/toggle");
    assert!(h.find_text("new").is_some());
    h.click("file-0/reviewed");
    assert!(h.state().reviewed);
    assert!(h.find_text("new").is_none());
    h.click("file-0/reviewed");
    assert!(h.find_text("new").is_none());
}

#[test]
fn header_with_threads_notes_steps_and_link() {
    let mut s = state(file());
    s.extras = true;
    let thread: Thread = serde_json::from_value(serde_json::json!({
        "id": "aaaaaaaaaaaa", "anchor": {"path": "src/a.ts", "label": "whole file", "code": ""},
        "messages": [], "createdAt": ""
    }))
    .unwrap();
    s.threads.list = vec![thread];
    let h = Headless::new(s, card, (1400.0, 700.0));
    assert!(h.find_key("chat-file-0").is_some());
    assert!(h.find_key("file-0/questions").is_some());
    assert_eq!(
        h.find_key("file-0/questions").unwrap()["label"],
        "1 question to AI in this file, open the first"
    );
    assert!(h.find_text("also in").is_some());
    assert!(h.find_text("Why this hunk").is_some());
    assert!(h.find_key("file-0/view").is_some());
    assert!(h.find_text("@@ -1,2 +1,2 @@").is_some());
    // no source: no whole-file toggle (R17)
    assert!(h.find_key("file-0/whole").is_none());
}

#[test]
fn estimates_add_up_and_floating_has_band_and_end() {
    let f = parse(
        "diff --git a/b.ts b/b.ts\n--- a/b.ts\n+++ b/b.ts\n@@ -1,3 +1,3 @@\n a\n-b\n+c\n@@ -10,4 +10,4 @@\n d\n e\n-f\n+g\n f\n",
    );
    assert_eq!(f.hunks.iter().map(|h| h.lines.len()).collect::<Vec<_>>(), vec![3, 5]);
    let mut s = state(f);
    let total = |s: &State| {
        let c = component(s);
        c.rows(s).iter().map(|r| c.estimate(s, r)).sum::<f32>()
    };
    // §9: 40 + (28+60) + (28+100) = 256 (the header 40 since ui-spacing)
    assert_eq!(total(&s), 256.0);
    s.floating = true;
    assert_eq!(total(&s), 16.0 + 256.0 + 16.0);
    assert_eq!(component(&s).rows(&s).last(), Some(&RowItem::End));
    assert_eq!(component(&s).sticky_inset(), 152.0);
    let h = Headless::new(s, card, (1200.0, 700.0));
    assert!(h.find_key("file-0/End").is_some());
}

#[test]
fn split_rows_and_filler() {
    let f = parse("diff --git a/c.ts b/c.ts\n--- a/c.ts\n+++ b/c.ts\n@@ -1,1 +1,2 @@\n a\n+b\n");
    let mut s = state(f);
    s.layout = Layout::Split;
    let lines = component(&s)
        .rows(&s)
        .iter()
        .filter(|r| matches!(r, RowItem::Line { .. }))
        .count();
    assert_eq!(lines, 2);
    assert_eq!(component(&s).content_width(&s, 7.5), 900.0);
    let h = Headless::new(s, card, (1200.0, 700.0));
    assert!(h.find_key("filler").is_some());
    let hunk = &h.state().files[0].hunks[0].id;
    assert!(h.find_key(&format!("file-0/code/{hunk}/1/new")).is_some());
}

#[test]
fn overlay_header_drives_the_same_file() {
    let mut s = state(file());
    s.floating = true;
    let mut h = Headless::new(s, with_overlay, (1200.0, 700.0));
    assert!(h.find_key("sticky").is_some());
    assert!(h.find_text("new").is_some());
    h.click("sticky/file-0/toggle");
    assert!(h.find_text("new").is_none());
    assert_eq!(h.state().diff.files["file-0"].open, Some(false));
}

#[test]
fn host_reveals_unmounted_rows_by_key() {
    let mut h = Headless::new(state(tall(400)), host, (1200.0, 400.0));
    rebuild(&mut h);
    let hunk = h.state().files[0].hunks[0].id.clone();
    let far = format!("file-0/code/{hunk}/350");
    assert!(h.find_key(&far).is_none());
    let at = hunk.clone();
    h.rt.update(move |s, tx| s.diff.scroll_row(tx, &at, 350, None, Align::Center));
    for _ in 0..30 {
        h.frame();
    }
    assert!(h.find_key(&far).is_some(), "row 350 not mounted after scroll_row");

    h.rt.update(|s, tx| s.diff.scroll_to_file(tx, "t.rs"));
    for _ in 0..30 {
        h.frame();
    }
    assert!(h.find_key("file-0/Header").is_some());
    assert!(h.find_key(&far).is_none());
}
