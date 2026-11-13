//! owner: D3b-WP4 — 31 §7 states: gutter drag picking, the text-selection offer (position, keys, dismissal),
//! copies (tab restore, `last_copy`), and the `RowIndex` over a host's rects.
#![cfg(feature = "testing")]

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use rune::{Cx, El, Key, KeyEvent, Mods, PhysicalInput, col};
use sloppy_app::testing::Headless;
use sloppy_app::ui::chats::Threads;
use sloppy_app::ui::diff::select::{DiffHost, Rect, RowIndex};
use sloppy_app::ui::diff::{DiffViewState, FileDiff};
use sloppy_core::prefs::Prefs;
use sloppy_core::types::{DiffFile, Layout, LineKind, LineSpan, Side, lines_of};

struct State {
    diff: DiffViewState,
    threads: Threads,
    files: Arc<Vec<DiffFile>>,
    layout: Layout,
}

fn parse(patch: &str) -> DiffFile {
    sloppy_diff::parse_diff(patch).remove(0)
}

/// `[ctx, del, add, ctx, ctx]`; line 3 is long and line 4 starts with a tab.
fn file() -> DiffFile {
    let long = "x".repeat(200);
    parse(&format!(
        "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,4 +1,4 @@\n one\n-two\n+TWO\n {long}\n \tfour\n"
    ))
}

fn state(f: DiffFile) -> State {
    sloppy_core::init_for_tests();
    let files = Arc::new(vec![f]);
    // never the global prefs: in tests they would be the user's own file
    let prefs = Box::leak(Box::new(Prefs::open(PathBuf::from("/nonexistent/d3b_wp4/prefs.json"))));
    let mut threads = Threads::with_prefs(prefs);
    threads.config.files = files.clone();
    // the page's first settle restores what was typed (D5-R65); later ones keep what was picked
    threads.settle();
    State {
        diff: DiffViewState::default(),
        threads,
        files,
        layout: Layout::Unified,
    }
}

fn component(s: &State) -> FileDiff<State> {
    FileDiff::<State>::new(s.files.clone(), 0, 1, (|s| &s.diff, |s| &mut s.diff))
        .threads((|s| &s.threads, |s| &mut s.threads))
        .layout(s.layout)
        .column(900.0)
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    col()
        .key("viewport")
        .w_full()
        .h_full()
        .scroll_xy()
        .child(component(s).build(s, cx))
}

/// What a host does when its FileDiffs change: hand them to the page list.
fn headless(s: State) -> Headless<State> {
    let mut h = Headless::new(s, view, (1200.0, 700.0));
    let page = vec![component(h.state()).page_file()];
    h.state_mut().diff.set_page(page);
    h.rt.poll = Some(|s, _, tx| s.diff.poll(tx));
    h.frame();
    h
}

fn hunk(h: &Headless<State>) -> String {
    h.state().files[0].hunks[0].id.clone()
}

fn rect(h: &Headless<State>, key: &str) -> [f32; 4] {
    let e = h.find_key(key).unwrap_or_else(|| panic!("no element keyed {key}"));
    let r: Vec<f32> = e["rect"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap() as f32)
        .collect();
    [r[0], r[1], r[2], r[3]]
}

fn centre(h: &Headless<State>, key: &str) -> (f32, f32) {
    let [x, y, w, hh] = rect(h, key);
    (x + w / 2.0, y + hh / 2.0)
}

fn span(hunk: &str, start: u32, end: u32, side: Option<Side>) -> LineSpan {
    LineSpan {
        hunk: hunk.into(),
        start,
        end,
        side,
    }
}

fn select(h: &mut Headless<State>, key: String, range: std::ops::Range<usize>) {
    h.rt.update(move |_, tx| tx.select_text(key, range));
    for _ in 0..3 {
        h.frame();
    }
}

fn key(ch: &str, shift: bool) -> KeyEvent {
    KeyEvent {
        key: Key::Text(ch.into()),
        mods: Mods {
            shift,
            ..Mods::default()
        },
    }
}

#[test]
fn gutter_drag_picks_lines_and_asks() {
    let mut h = headless(state(file()));
    let hk = hunk(&h);
    let (x0, y0) = centre(&h, &format!("file-0/gutter/{hk}/0"));
    let (x2, y2) = centre(&h, &format!("file-0/gutter/{hk}/2"));

    h.rt.pointer_down(x0, y0);
    h.frame();
    assert_eq!(h.state().diff.files["file-0"].dragged, Some(span(&hk, 0, 0, None)));
    h.rt.pointer_move(x2, y2);
    h.frame();
    h.frame();
    assert_eq!(h.state().diff.files["file-0"].dragged, Some(span(&hk, 0, 2, None)));
    // over the code text of line 1 counts too (row_at)
    let (cx1, cy1) = centre(&h, &format!("file-0/code/{hk}/1"));
    h.rt.pointer_move(cx1, cy1);
    h.frame();
    h.frame();
    assert_eq!(h.state().diff.files["file-0"].dragged, Some(span(&hk, 0, 1, None)));

    h.rt.pointer_up(cx1, cy1);
    h.frame();
    let f = &h.state().diff.files["file-0"];
    assert!(f.drag.is_none() && f.dragged.is_none());
    let added: Vec<LineSpan> = h
        .state()
        .threads
        .adding()
        .iter()
        .filter_map(|a| lines_of(&a.anchor))
        .collect();
    assert_eq!(added, vec![span(&hk, 0, 1, None)]);
}

#[test]
fn shift_press_extends_the_draft() {
    let mut s = state(file());
    let hk = s.files[0].hunks[0].id.clone();
    s.threads.draft = Some(sloppy_app::ui::chats::threads::Draft {
        span: Some(span(&hk, 1, 2, None)),
        ..Default::default()
    });
    let mut h = headless(s);
    h.rt.physical_input(PhysicalInput::Modifiers(Mods {
        shift: true,
        ..Mods::default()
    }));
    let (x, y) = centre(&h, &format!("file-0/gutter/{hk}/4"));
    h.rt.pointer_down(x, y);
    h.frame();
    // below the draft: extends from its start
    assert_eq!(h.state().diff.files["file-0"].dragged, Some(span(&hk, 1, 4, None)));
    h.rt.pointer_up(x, y);
    h.frame();
}

#[test]
fn text_selection_offers_under_it_and_keys_take_it() {
    let mut h = headless(state(file()));
    let hk = hunk(&h);
    // the whole long line: its right edge is past the card, so the offer clamps to box.right - 24 - 116
    select(&mut h, format!("file-0/code/{hk}/3"), 0..200);
    let offer = h.state().diff.files["file-0"].offer.as_ref().map(|o| o.span.clone());
    assert_eq!(offer, Some(span(&hk, 3, 3, None)));
    assert!(h.find_key("offer/a").is_some());
    assert!(h.find_key("offer/c").is_none(), "comment is for PRs only");

    let line = rect(&h, &format!("file-0/gutter/{hk}/3"));
    let card = rect(&h, "file-0");
    let body = rect(&h, "file-0/offer");
    assert_eq!(body[1], line[1] + line[3] + 4.0, "top = under.bottom + 4");
    assert_eq!(
        body[0],
        card[0] + 900.0 - 24.0 - 116.0,
        "left clamps to the card's right"
    );

    // keys: modified keys pass, `c` is for PRs, Esc dismisses
    let State { diff, threads, .. } = h.state_mut();
    let mut cmd_a = key("a", false);
    cmd_a.mods.cmd = true;
    assert!(!diff.offer_key(threads, &cmd_a));
    assert!(!diff.offer_key(threads, &key("c", false)));
    let esc = KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    };
    assert!(diff.offer_key(threads, &esc));
    assert!(diff.files["file-0"].offer.is_none());
    assert!(!diff.offer_key(threads, &key("a", false)), "no offer, no key");

    // a new selection, then `a` asks about it
    select(&mut h, format!("file-0/code/{hk}/0"), 0..3);
    let State { diff, threads, .. } = h.state_mut();
    assert!(diff.files["file-0"].offer.is_some());
    assert!(diff.offer_key(threads, &key("a", false)));
    assert!(diff.files["file-0"].offer.is_none());
    let added: Vec<LineSpan> = threads.adding().iter().filter_map(|a| lines_of(&a.anchor)).collect();
    assert_eq!(added, vec![span(&hk, 0, 0, None)]); // R43: the next poll clears the text selection the key took
    h.frame();
    assert!(h.rt.text_selection().is_none());
}

#[test]
fn offer_button_asks_and_clearing_the_selection_dismisses() {
    let mut h = headless(state(file()));
    let hk = hunk(&h);
    select(&mut h, format!("file-0/code/{hk}/2"), 0..3);
    assert!(h.state().diff.files["file-0"].offer.is_some());
    // a press on it keeps the selection (old: preventDefault on pointerdown)
    let (x, y) = centre(&h, "offer/a");
    h.rt.pointer_down(x, y);
    assert!(h.rt.text_selection().is_some());
    h.rt.pointer_up(x, y);
    h.frame();
    assert!(h.state().diff.files["file-0"].offer.is_none());
    let added: Vec<LineSpan> = h
        .state()
        .threads
        .adding()
        .iter()
        .filter_map(|a| lines_of(&a.anchor))
        .collect();
    assert_eq!(added, vec![span(&hk, 2, 2, None)]);

    // a selection that goes away takes its offer along (R45)
    select(&mut h, format!("file-0/code/{hk}/0"), 0..2);
    assert!(h.state().diff.files["file-0"].offer.is_some());
    h.rt.update(|_, tx| tx.clear_text_selection());
    for _ in 0..3 {
        h.frame();
    }
    assert!(h.state().diff.files["file-0"].offer.is_none());
}

#[test]
fn copy_restores_tabs_and_records_last_copy() {
    let mut h = headless(state(file()));
    let hk = hunk(&h);
    // "\tfour" draws as 8 spaces + "four"
    select(&mut h, format!("file-0/code/{hk}/4"), 0..12);
    h.key("cmd+c");
    h.frame();
    let copy = h.state().diff.last_copy().cloned().expect("a diff copy");
    assert_eq!((copy.text.as_str(), copy.path.as_str()), ("\tfour", "src/a.rs"));

    // a non-diff copy path clears it, also before the next poll delivers a pending one
    h.state_mut().diff.clear_last_copy();
    assert!(h.state().diff.last_copy().is_none());
    select(&mut h, format!("file-0/code/{hk}/0"), 0..3);
    h.key("cmd+c");
    h.state_mut().diff.clear_last_copy();
    h.frame();
    assert!(h.state().diff.last_copy().is_none());
}

/// A host's rects from the last commit: every row 20 px tall, in list order.
struct Host {
    keys: Vec<String>,
    rects: HashMap<String, Rect>,
}

impl DiffHost for Host {
    fn column(&self) -> (f32, f32) {
        (0.0, 900.0)
    }
    fn files(&self) -> &[String] {
        &self.keys
    }
    fn rect(&self, row_key: &str) -> Option<Rect> {
        self.rects.get(row_key).copied()
    }
}

fn host(s: &State) -> Host {
    let f = component(s);
    let rects = f
        .rows(s)
        .iter()
        .enumerate()
        .map(|(i, r)| (f.row_key(r), [0.0, 100.0 + 20.0 * i as f32, 900.0, 20.0]))
        .collect();
    Host {
        keys: vec!["file-0".into()],
        rects,
    }
}

#[test]
fn row_index_split_partner_rows_and_rects() {
    let mut s = state(file());
    s.layout = Layout::Split;
    let page = vec![component(&s).page_file()];
    s.diff.set_page(page);
    let hk = s.files[0].hunks[0].id.clone();
    let host = host(&s);
    let ix = s.diff.index(&host);

    assert!(ix.is_split());
    let cells: Vec<(usize, Option<Side>)> = ix.rows(None).iter().map(|r| (r.index, r.side)).collect();
    // ctx both sides, then the del faces the add, then ctx, ctx
    assert_eq!(
        cells,
        vec![
            (0, Some(Side::Old)),
            (0, Some(Side::New)),
            (1, Some(Side::Old)),
            (2, Some(Side::New)),
            (3, Some(Side::Old)),
            (3, Some(Side::New)),
            (4, Some(Side::Old)),
            (4, Some(Side::New)),
        ]
    );
    let new: Vec<usize> = ix.rows(Some(Side::New)).iter().map(|r| r.index).collect();
    assert_eq!(new, vec![0, 2, 3, 4]);
    assert_eq!(ix.rows(Some(Side::New))[1].kind, LineKind::Add);

    assert_eq!(ix.split_partner(&hk, 1, Side::Old), Some(2));
    assert_eq!(ix.split_partner(&hk, 2, Side::New), Some(1));
    assert_eq!(ix.split_partner(&hk, 3, Side::New), Some(3));
    // the del line has no new cell: rowOf falls back to its old one
    assert_eq!(ix.row(&hk, 1, Some(Side::New)).map(|r| r.side), Some(Some(Side::Old)));
    assert!(ix.row("nope", 0, None).is_none());

    // rects: header row 0, hunk top row 1, split row 0 = list row 2; the new cell is the right half
    assert_eq!(ix.row_rect(&hk, 0, Some(Side::New)), Some([450.0, 140.0, 450.0, 20.0]));
    assert_eq!(ix.row_rect(&hk, 2, Some(Side::New)), Some([450.0, 160.0, 450.0, 20.0]));
    let card = ix.card_rect("src/a.rs").unwrap();
    assert_eq!((card[1], card[2]), (100.0, 900.0));
    assert_eq!(ix.card_rect_of(&hk), Some(card));
    assert_eq!(ix.card_header_bottom("src/a.rs"), Some(120.0));
    assert!(ix.selected_span(None).is_none());
}

#[test]
fn row_index_unified_has_no_sides_and_skips_closed_files() {
    let mut s = state(file());
    let page = vec![component(&s).page_file()];
    s.diff.set_page(page);
    let hk = s.files[0].hunks[0].id.clone();
    let host = host(&s);
    {
        let ix = s.diff.index(&host);
        assert!(!ix.is_split());
        assert_eq!(ix.rows(None).len(), 5);
        assert!(ix.rows(Some(Side::New)).is_empty());
        assert_eq!(ix.split_partner(&hk, 0, Side::Old), None);
        assert_eq!(ix.row(&hk, 2, Some(Side::New)).map(|r| r.side), Some(None));
    }
    // folded by hand: no rows
    let identity = s.diff.page[0].identity();
    let f = s.diff.files.entry("file-0".into()).or_default();
    (f.open, f.open_for) = (Some(false), Some(identity));
    let ix = s.diff.index(&host);
    assert!(ix.rows(None).is_empty());
    assert!(ix.row(&hk, 0, None).is_none());
}
