//! owner: D3b-WP6 — 31 R53–R59, §7 FindBar states, U6 (headless)
#![cfg(feature = "testing")]

use std::sync::Arc;

use rune::{Chord, Cx, El, KeyEvent, Tx, col};
use sloppy_app::testing::Headless;
use sloppy_app::ui::diff::find::{self, FindSource, occurrences, search};
use sloppy_app::ui::diff::find_bar::FIELD;
use sloppy_app::ui::diff::find_bar::open;
use sloppy_app::ui::diff::{DiffViewState, FileDiff, Lens, find_bar};
use sloppy_core::types::DiffFile;

const LENS: Lens<State, DiffViewState> = (|s| &s.diff, |s| &mut s.diff);

struct State {
    diff: DiffViewState,
    files: Arc<Vec<DiffFile>>,
}

fn diffs() -> Arc<Vec<DiffFile>> {
    Arc::new(sloppy_diff::parse_diff(concat!(
        "diff --git a/src/a.ts b/src/a.ts\n--- a/src/a.ts\n+++ b/src/a.ts\n",
        "@@ -1,2 +1,2 @@\n foo one\n-foo two\n+Foo three foo\n",
        "diff --git a/src/b.ts b/src/b.ts\n--- a/src/b.ts\n+++ b/src/b.ts\n",
        "@@ -1,1 +1,2 @@\n bar\n+foo\n",
        // a noise file starts closed: stepping to its match opens it (R50, R56)
        "diff --git a/Cargo.lock b/Cargo.lock\n--- a/Cargo.lock\n+++ b/Cargo.lock\n",
        "@@ -1,1 +1,1 @@\n-x\n+lockfoo\n",
    )))
}

fn component(s: &State, i: usize) -> FileDiff<State> {
    FileDiff::new(s.files.clone(), i, 1, LENS)
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    let mut files = col().key("viewport").w_full().grow(1.0).scroll_xy();
    for i in 0..s.files.len() {
        files = files.child(component(s, i).build(s, cx));
    }
    col().w_full().h_full().child(find_bar(s, LENS)).child(files)
}

/// The page's find actions (`find_actions`, AppState's) over this state: ⌘F opens unless the field has the
/// focus, ⌘G / ⇧⌘G step while open.
fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let hit = |keys: &[&str]| {
        keys.iter()
            .any(|k| k.parse::<Chord>().is_ok_and(|c| c.matches_tx(ev, tx)))
    };
    let field = tx.focused() == Some(FIELD);
    let st = (LENS.1)(s);
    if hit(&["mod+f", "ctrl+f"]) && !field {
        open(st, tx);
    } else if hit(&["mod+g", "ctrl+g"]) && st.find.open {
        find::step(st, 1, tx);
    } else if hit(&["mod+shift+g", "ctrl+shift+g"]) && st.find.open {
        find::step(st, -1, tx);
    } else {
        return false;
    }
    true
}

fn headless() -> Headless<State> {
    sloppy_core::init_for_tests();
    let files = diffs();
    let s = State {
        diff: DiffViewState::default(),
        files,
    };
    let mut h = Headless::new(s, view, (1200., 800.));
    h.rt.on_key = Some(on_key);
    // the host hands its sources in page order (GAP(D3b-WP6-1))
    let sources: Vec<FindSource> = (0..3).map(|i| component(h.state(), i).find_source()).collect();
    h.rt.update(move |s, _| s.diff.find.set_sources(sources));
    // and its page list (D3b-WP4 `set_page`)
    let page = (0..3).map(|i| component(h.state(), i).page_file()).collect();
    h.state_mut().diff.set_page(page);
    h.frame();
    h
}

fn count(h: &Headless<State>) -> String {
    h.find_key("find/count").unwrap()["text"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

fn focused(h: &Headless<State>) -> bool {
    h.find_key(FIELD).is_some_and(|e| e["focused"] == true)
}

#[test]
fn closed_by_default() {
    let h = headless();
    assert!(h.find_key("find-bar").is_none());
    assert!(h.find_key(FIELD).is_none());
}

#[test]
fn cmd_f_opens_and_focuses_the_field() {
    let mut h = headless();
    h.key("cmd+f");
    assert!(h.state().diff.find.open);
    assert!(h.find_key("find-bar").is_some());
    assert!(focused(&h));
    assert_eq!(h.find_key(FIELD).unwrap()["label"], "Find in the diffs");
    // no query, no count
    assert_eq!(count(&h), "");
    for (key, label) in [
        ("find/prev", "Previous match"),
        ("find/next", "Next match"),
        ("find/close", "Close"),
    ] {
        assert_eq!(h.find_key(key).unwrap()["label"], label);
    }
}

#[test]
fn ctrl_f_opens_too() {
    let mut h = headless();
    h.key("ctrl+f");
    assert!(focused(&h));
    let mut h = headless();
    h.key("alt+ctrl+f");
    assert!(h.find_key("find-bar").is_none());
}

#[test]
fn typing_counts_every_occurrence() {
    let mut h = headless();
    h.key("cmd+f");
    h.type_text("foo");
    let st = &h.state().diff.find;
    assert_eq!(st.query, "foo");
    // M2: the count is the sum of `occurrences` over the page's lines
    let total: usize = h
        .state()
        .files
        .iter()
        .flat_map(|f| &f.hunks)
        .flat_map(|hk| &hk.lines)
        .map(|l| occurrences(&l.text, "foo").len())
        .sum();
    assert_eq!(total, 6);
    assert_eq!(st.matches.len(), total);
    assert_eq!(count(&h), "1 of 6");
    // R54 order: page order, hunk, line, nth
    let m = &st.matches;
    assert_eq!((m[2].index, m[2].nth, m[3].index, m[3].nth), (2, 0, 2, 1));
    assert_eq!(m[5].file, h.state().files[2].id);
    // capitals make it case-sensitive (R53)
    let mut h = headless();
    h.key("cmd+f");
    h.type_text("Foo");
    assert_eq!(count(&h), "1 of 1");
}

#[test]
fn no_match() {
    let mut h = headless();
    h.key("cmd+f");
    h.type_text("zzz");
    assert!(h.state().diff.find.matches.is_empty());
    assert_eq!(h.state().diff.find.at, None);
    assert_eq!(count(&h), "No results");
    // Previous / Next do nothing without matches
    h.key("enter");
    assert_eq!(count(&h), "No results");
}

#[test]
fn enter_and_shift_enter_step_and_wrap() {
    let mut h = headless();
    h.key("cmd+f");
    h.type_text("foo");
    h.key("enter");
    assert_eq!(count(&h), "2 of 6");
    h.key("shift+enter");
    h.key("shift+enter");
    assert_eq!(count(&h), "6 of 6");
    h.key("enter");
    assert_eq!(count(&h), "1 of 6");
    // ⌘G / ⇧⌘G step as well, and so do the buttons
    h.key("cmd+g");
    assert_eq!(count(&h), "2 of 6");
    h.key("shift+cmd+g");
    assert_eq!(count(&h), "1 of 6");
    h.click("find/prev");
    assert_eq!(count(&h), "6 of 6");
    h.click("find/next");
    assert_eq!(count(&h), "1 of 6");
}

#[test]
fn stepping_reveals_a_closed_file() {
    let mut h = headless();
    let lock = h.state().files[2].id.clone();
    let row = |h: &Headless<State>| {
        let tree = h.tree();
        tree["elements"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["text"] == "lockfoo" && e["key"] != FIELD)
    };
    assert!(!row(&h));
    h.key("cmd+f");
    h.type_text("lockfoo");
    // the closed Cargo.lock's only line is the match: it opens (R50) and is current
    assert_eq!(count(&h), "1 of 1");
    assert_eq!(h.state().diff.files[&lock].open, Some(true));
    assert!(row(&h));
}

#[test]
fn escape_closes_keeps_the_query_and_returns_focus() {
    let mut h = headless();
    h.key("cmd+f");
    h.type_text("foo");
    h.key("escape");
    let st = &h.state().diff.find;
    assert!(!st.open);
    assert_eq!(st.query, "foo");
    assert!(st.matches.is_empty() && st.at.is_none());
    assert!(h.find_key("find-bar").is_none());
    assert!(!focused(&h));
    // ⌘G does nothing while closed
    h.key("cmd+g");
    assert!(!h.state().diff.find.open);
    // reopening searches the kept query again, with the field's text selected
    h.key("cmd+f");
    assert_eq!(count(&h), "1 of 6");
    h.type_text("bar");
    assert_eq!(h.state().diff.find.query, "bar");
    assert_eq!(count(&h), "1 of 1");
}

#[test]
fn close_button_closes() {
    let mut h = headless();
    h.key("cmd+f");
    h.type_text("foo");
    // the pill widens to show it (clipped until then)
    for _ in 0..30 {
        h.frame();
    }
    h.click("find/close");
    assert!(h.find_key("find-bar").is_none());
    assert_eq!(h.state().diff.find.query, "foo");
}

/// U6: ⌘F in the focused field does nothing (the old app fell through to the browser's find).
#[test]
fn second_cmd_f_is_a_no_op() {
    let mut h = headless();
    h.key("cmd+f");
    h.type_text("foo");
    h.key("enter");
    h.key("cmd+f");
    assert_eq!(count(&h), "2 of 6");
    assert!(focused(&h));
    // the text wasn't selected again: typing appends
    h.type_text("x");
    assert_eq!(h.state().diff.find.query, "foox");
}

/// R55: new sources search again; the current match is the first.
#[test]
fn new_sources_search_again() {
    let mut h = headless();
    h.key("cmd+f");
    h.type_text("foo");
    h.key("enter");
    let first: Vec<FindSource> = vec![component(h.state(), 1).find_source()];
    let v = h.state().diff.find.sources_version;
    let sources = first.clone();
    h.rt.update(move |s, _| s.diff.find.set_sources(sources));
    h.frame();
    assert_eq!(h.state().diff.find.sources_version, v + 1);
    assert_eq!(count(&h), "1 of 1");
    assert_eq!(h.state().diff.find.matches, search(&first, "foo"));
}
