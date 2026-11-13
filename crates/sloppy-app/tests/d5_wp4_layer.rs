//! D5-WP4: line picking and the ChatsLayer (50 §6.7 R80–R89, §7.1), over a fake `RowIndex`
//! (D3b-WP4's real one isn't merged). Keys go through `chats_layer_key_in`, the layer is built by `chats_layer`.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::Arc;

use rune::{Cx, El, Key, KeyEvent, Mods, Tx, col, el};
use serde_json::json;
use sloppy_app::AppState;
use sloppy_app::bridge::Bridge;
use sloppy_app::testing::Headless;
use sloppy_app::ui::chats::layer::chats_layer_key_in;
use sloppy_app::ui::chats::threads::{Cursor, Draft, Intent, Threads, ThreadsConfig};
use sloppy_app::ui::chats::{chats_layer, reveal, reveal_anchor};
use sloppy_app::ui::diff::{Rect, RowIndex, RowRef};
use sloppy_core::prefs::Prefs;
use sloppy_core::types::{Anchor, DiffFile, LineKind, LineSpan, Scope, Side, Thread};

/// One line row: (hunk, index, side, kind, rect, split row number).
type Row = (&'static str, usize, Option<Side>, LineKind, Option<Rect>, usize);

#[derive(Default)]
struct Fake {
    rows: Vec<Row>,
    split: bool,
    selected: Option<(LineSpan, Rect)>,
}

impl Fake {
    fn find(&self, hunk: &str, index: usize, side: Option<Side>) -> Option<&Row> {
        let at = |r: &&Row| r.0 == hunk && r.1 == index;
        let rows = || self.rows.iter().filter(at);
        rows().find(|r| side.is_none() || r.2 == side).or_else(|| rows().next())
    }
}

fn row_ref(r: &Row) -> RowRef {
    RowRef {
        hunk: r.0.into(),
        index: r.1,
        side: r.2,
        kind: r.3,
        file: "a.ts".into(),
    }
}

impl RowIndex for Fake {
    fn rows(&self, side: Option<Side>) -> Vec<RowRef> {
        self.rows
            .iter()
            .filter(|r| side.is_none() || r.2 == side)
            .map(row_ref)
            .collect()
    }
    fn row(&self, hunk: &str, index: usize, side: Option<Side>) -> Option<RowRef> {
        self.find(hunk, index, side).map(row_ref)
    }
    fn row_rect(&self, hunk: &str, index: usize, side: Option<Side>) -> Option<Rect> {
        self.find(hunk, index, side).filter(|r| r.2 == side).and_then(|r| r.4)
    }
    fn is_split(&self) -> bool {
        self.split
    }
    fn split_partner(&self, hunk: &str, index: usize, side: Side) -> Option<usize> {
        let pos = self.find(hunk, index, Some(side))?.5;
        let other = Some(if side == Side::New { Side::Old } else { Side::New });
        self.rows
            .iter()
            .find(|r| r.0 == hunk && r.5 == pos && r.2 == other)
            .map(|r| r.1)
    }
    fn card_rect(&self, _: &str) -> Option<Rect> {
        None
    }
    fn card_rect_of(&self, _: &str) -> Option<Rect> {
        None
    }
    fn card_header_bottom(&self, _: &str) -> Option<f32> {
        None
    }
    fn selected_span(&self, _: Option<&String>) -> Option<(LineSpan, Rect)> {
        self.selected.clone()
    }
}

thread_local! {
    static FAKE: RefCell<Fake> = RefCell::default();
    static READY: Cell<bool> = const { Cell::new(false) };
    static CONSUMED: Cell<bool> = const { Cell::new(false) };
}

fn on_key(s: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let b = s.shell.bridge().clone();
    let done = FAKE.with(|f| chats_layer_key_in(s, &b, ev, tx, &*f.borrow()));
    CONSUMED.set(done);
    done
}

fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let root = col().key("root").w_full().h_full();
    if !READY.get() {
        return root;
    }
    // page content under the layer, which must keep its presses
    let under = el()
        .key("under")
        .size(200.0, 40.0)
        .on_press(|s: &mut AppState| s.vim_keys = !s.vim_keys);
    root.child(under).child(chats_layer(s, s.shell.bridge(), cx))
}

/// `a.ts`: hunk h1 = ` one`, `+two`, `+three`, ` four`; hunk h2 = ` five`, `-six`.
fn files() -> Arc<Vec<DiffFile>> {
    let line = |kind: &str, text: &str, old: Option<u32>, new: Option<u32>| json!({"kind": kind, "text": text, "old": old, "new": new});
    Arc::new(
        serde_json::from_value(json!([{
            "id": "a.ts", "oldPath": "a.ts", "newPath": "a.ts", "status": "modified", "binary": false,
            "additions": 2, "deletions": 1, "language": null,
            "hunks": [{
                "id": "h1", "header": "@@ -1,2 +1,4 @@", "section": "",
                "oldStart": 1, "oldLines": 2, "newStart": 1, "newLines": 4,
                "lines": [
                    line("ctx", "one", Some(1), Some(1)),
                    line("add", "two", None, Some(2)),
                    line("add", "three", None, Some(3)),
                    line("ctx", "four", Some(2), Some(4)),
                ]
            }, {
                "id": "h2", "header": "@@ -10,2 +12,1 @@", "section": "",
                "oldStart": 10, "oldLines": 2, "newStart": 12, "newLines": 1,
                "lines": [line("ctx", "five", Some(10), Some(12)), line("del", "six", Some(11), None)]
            }]
        }]))
        .unwrap(),
    )
}

fn chat(id: &str) -> Thread {
    serde_json::from_value(json!({
        "id": id, "anchor": {"path": "", "label": "whole change", "code": ""},
        "messages": [
            {"role": "user", "text": "why?", "createdAt": "2026-01-01T00:00:00Z"},
            {"role": "assistant", "text": "because", "createdAt": "2026-01-01T00:00:01Z"}
        ],
        "createdAt": "2026-01-01T00:00:00Z"
    }))
    .unwrap()
}

fn config(pr: bool) -> ThreadsConfig {
    ThreadsConfig {
        repo: "/r".into(),
        scope: Scope::worktree(),
        threads: Arc::new(vec![chat("t1")]),
        threads_version: 1,
        files: files(),
        pr: pr.then_some(7),
        pr_id: pr.then(|| "PR_7".into()),
        ..Default::default()
    }
}

/// Unified rows, all on screen (window 1000×800, covered top 184): h1:0..3, then h2:0..1.
fn unified() -> Fake {
    let r = |hunk, index, kind, y: f32| (hunk, index, None, kind, Some([0.0, y, 600.0, 20.0]), 0);
    Fake {
        rows: vec![
            r("h1", 0, LineKind::Ctx, 200.0),
            r("h1", 1, LineKind::Add, 220.0),
            r("h1", 2, LineKind::Add, 240.0),
            r("h1", 3, LineKind::Ctx, 260.0),
            r("h2", 0, LineKind::Ctx, 300.0),
            r("h2", 1, LineKind::Del, 320.0),
        ],
        ..Default::default()
    }
}

fn setup(pr: bool, fake: Fake) -> Headless<AppState> {
    sloppy_core::init_for_tests();
    FAKE.with(|f| *f.borrow_mut() = fake);
    READY.set(false);
    let prefs = Box::leak(Box::new(Prefs::open(PathBuf::from("/nonexistent/d5_wp4/prefs.json"))));
    let mut threads = Threads::with_prefs(prefs);
    threads.configure(config(pr));
    let s = AppState {
        threads,
        ..Default::default()
    };
    let mut h = Headless::new(s, view, (1000.0, 800.0));
    h.rt.on_key = Some(on_key);
    let b = Bridge::for_test(h.updates());
    h.rt.update(move |s, _| s.shell.connect(b, || true));
    READY.set(true);
    h.frame();
    h.frame();
    h
}

fn cursor(hunk: &str, head: usize, anchor: usize, side: Option<Side>) -> Option<Cursor> {
    Some(Cursor {
        hunk: hunk.into(),
        head,
        anchor,
        side,
    })
}

fn span(hunk: &str, start: u32, end: u32, side: Option<Side>) -> LineSpan {
    LineSpan {
        hunk: hunk.into(),
        start,
        end,
        side,
    }
}

/// The hint bar's items, by label.
fn hints(h: &Headless<AppState>) -> Vec<String> {
    let tree = h.tree();
    tree["elements"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["key"].as_str().is_some_and(|k| k.starts_with("chat-hints/")))
        .map(|e| e["label"].as_str().unwrap().to_string())
        .collect()
}

/// The span of the lines added to chat `id`.
fn added(h: &Headless<AppState>, id: &str) -> Vec<LineSpan> {
    let t = &h.state().threads;
    t.attached
        .get(id)
        .into_iter()
        .flatten()
        .filter_map(|a| sloppy_core::types::lines_of(&a.anchor))
        .collect()
}

/// §7.1 no selection: `a` starts the cursor on the first changed row in view, and the hint bar shows.
#[test]
fn a_starts_the_cursor_on_the_first_changed_row_in_view() {
    let mut fake = unified();
    // a changed row under the page header and the sticky bars is not in view
    fake.rows
        .insert(0, ("h0", 0, None, LineKind::Add, Some([0.0, 100.0, 600.0, 20.0]), 0));
    let mut h = setup(false, fake);
    assert!(h.find_key("chat-hints").is_none(), "no hints without a cursor");
    h.key("a");
    assert!(CONSUMED.get());
    assert_eq!(h.state().threads.cursor, cursor("h1", 1, 1, None));
    assert_eq!(h.find_key("chat-hints").unwrap()["role"], "status");
    assert_eq!(
        hints(&h),
        ["↑↓ line", "⇧↑↓ more lines", "↵ ask", "⇧↵ new chat", "esc cancel"]
    );
}

/// R81: only rows fully between the covered top (184) and the window bottom count; else the first visible row.
#[test]
fn start_falls_back_to_the_first_visible_row() {
    let mut fake = unified();
    for r in &mut fake.rows {
        if r.3 != LineKind::Ctx {
            r.4 = Some([0.0, 790.0, 600.0, 20.0]); // its bottom is past the window
        }
    }
    let mut h = setup(false, fake);
    h.key("a");
    assert_eq!(h.state().threads.cursor, cursor("h1", 0, 0, None));
}

/// R81: nothing mounted in view, no cursor (the key is still taken).
#[test]
fn a_with_no_row_in_view_starts_nothing() {
    let mut fake = unified();
    for r in &mut fake.rows {
        r.4 = None;
    }
    let mut h = setup(false, fake);
    h.key("a");
    assert!(CONSUMED.get());
    assert_eq!(h.state().threads.cursor, None);
    assert!(h.find_key("chat-hints").is_none());
}

/// R82: ↑↓ move through the open files' rows in model order; ⇧ extends the pick but stays in its hunk.
#[test]
fn arrows_move_and_shift_extends_within_the_hunk() {
    let mut h = setup(false, unified());
    h.state_mut().threads.cursor = cursor("h1", 1, 1, None);
    h.key("down");
    assert_eq!(h.state().threads.cursor, cursor("h1", 2, 2, None));
    h.key("shift+up");
    h.key("shift+up");
    assert_eq!(h.state().threads.cursor, cursor("h1", 0, 2, None));
    h.key("shift+up");
    assert_eq!(
        h.state().threads.cursor,
        cursor("h1", 0, 2, None),
        "no row before the first"
    );
    h.state_mut().threads.cursor = cursor("h1", 3, 2, None);
    h.key("shift+down");
    assert_eq!(
        h.state().threads.cursor,
        cursor("h1", 3, 2, None),
        "extending stops at the hunk's end"
    );
    h.key("down");
    assert_eq!(
        h.state().threads.cursor,
        cursor("h2", 0, 0, None),
        "moving crosses into the next hunk"
    );
    h.key("down");
    h.key("down");
    assert_eq!(
        h.state().threads.cursor,
        cursor("h2", 1, 1, None),
        "no row after the last"
    );
    h.key("x");
    assert!(!CONSUMED.get(), "other keys pass through while picking");
}

/// R80 ↵ / R55: the pick goes to the chat the panel shows, the panel opens, the cursor goes.
#[test]
fn enter_adds_the_pick_and_opens_the_panel() {
    let mut h = setup(false, unified());
    h.state_mut().threads.cursor = cursor("h1", 1, 2, None);
    h.key("enter");
    assert!(CONSUMED.get());
    let t = &h.state().threads;
    assert_eq!(t.cursor, None);
    assert!(t.panel);
    assert_eq!(added(&h, ""), [span("h1", 1, 2, None)]);
    assert!(h.find_key("chat-hints").is_none());
}

/// §7.1 offer accepted → lens: in the lens on a chat, ↵ adds the lines to it and the lens stays;
/// a pick started with ⇧A goes to a new chat, which leaves the lens for the list.
#[test]
fn pick_joins_the_open_chat_and_shift_a_starts_a_new_one() {
    let mut h = setup(false, unified());
    h.rt.update(|s, _| {
        s.threads.open_lens("t1");
        s.threads.expanded = true;
    });
    h.frame();
    assert!(h.find_key("chat-dock/lens").is_some(), "the lens shows the open chat");

    // the lens is modal (window keys don't reach the layer under it), so its keys go to the layer directly
    let press = |h: &mut Headless<AppState>, key: Key| {
        let ev = KeyEvent {
            key,
            mods: Mods::default(),
        };
        h.rt.update(move |s, tx| {
            on_key(s, &ev, tx);
        });
        h.frame();
    };
    press(&mut h, Key::Text("a".into()));
    press(&mut h, Key::Enter);
    assert_eq!(added(&h, "t1"), [span("h1", 1, 1, None)]);
    assert!(h.find_key("chat-dock/lens").is_some(), "the lens stays on its chat");

    press(&mut h, Key::Text("A".into()));
    press(&mut h, Key::Down);
    press(&mut h, Key::Enter);
    let t = &h.state().threads;
    assert_eq!((t.open.as_deref(), t.expanded), (None, false));
    assert_eq!(added(&h, ""), [span("h1", 2, 2, None)]);
    for _ in 0..60 {
        h.frame(); // past the exit fade
    }
    assert!(h.find_key("chat-dock/lens").is_none());
}

/// R80 ⇧↵: a new chat, also when the pick was started with plain `a`.
#[test]
fn shift_enter_takes_the_pick_to_a_new_chat() {
    let mut h = setup(false, unified());
    h.state_mut().threads.open_lens("t1");
    h.key("a");
    h.key("shift+enter");
    assert_eq!(h.state().threads.open, None);
    assert_eq!(added(&h, ""), [span("h1", 1, 1, None)]);
    assert!(added(&h, "t1").is_empty());
}

/// R85 (the gutter-drag/selection state): a text selection in the diff is asked about at once.
#[test]
fn a_with_a_text_selection_adds_it_at_once() {
    let mut fake = unified();
    fake.selected = Some((span("h1", 1, 2, None), [0.0, 220.0, 300.0, 40.0]));
    let mut h = setup(false, fake);
    h.key("a");
    let t = &h.state().threads;
    assert_eq!(t.cursor, None);
    assert!(t.panel);
    assert_eq!(added(&h, ""), [span("h1", 1, 2, None)]);
}

/// R81/R83 split: the cursor starts on the new side; ←→ go to the other cell of the row, unless it's a filler.
#[test]
fn split_layout_starts_new_and_switches_sides() {
    let at = |y: f32| Some([0.0, y, 300.0, 20.0]);
    let fake = Fake {
        rows: vec![
            ("h1", 0, Some(Side::Old), LineKind::Ctx, at(200.0), 0),
            ("h1", 0, Some(Side::New), LineKind::Ctx, at(200.0), 0),
            ("h1", 1, Some(Side::New), LineKind::Add, at(220.0), 1),
            ("h2", 0, Some(Side::Old), LineKind::Ctx, at(300.0), 2),
            ("h2", 0, Some(Side::New), LineKind::Ctx, at(300.0), 2),
            ("h2", 1, Some(Side::Old), LineKind::Del, at(320.0), 3),
        ],
        split: true,
        ..Default::default()
    };
    let mut h = setup(false, fake);
    h.key("a");
    assert_eq!(h.state().threads.cursor, cursor("h1", 1, 1, Some(Side::New)));
    assert!(hints(&h).contains(&"←→ other side".to_string()));
    h.key("right");
    assert_eq!(
        h.state().threads.cursor,
        cursor("h1", 1, 1, Some(Side::New)),
        "the old cell is a filler"
    );
    h.state_mut().threads.cursor = cursor("h1", 0, 0, Some(Side::New));
    h.key("left");
    assert_eq!(h.state().threads.cursor, cursor("h1", 0, 0, Some(Side::Old)));
    h.key("down");
    assert_eq!(
        h.state().threads.cursor,
        cursor("h2", 0, 0, Some(Side::Old)),
        "one side's rows only"
    );
    h.key("enter");
    assert_eq!(added(&h, ""), [span("h2", 0, 0, Some(Side::Old))]);
}

/// R80 on a PR: `c` comments (hint `↵ comment`, no new chat), `a` asks; without a PR `c` passes through.
#[test]
fn c_comments_on_a_pull_request_only() {
    let mut h = setup(false, unified());
    h.key("c");
    assert!(!CONSUMED.get());
    assert_eq!(h.state().threads.cursor, None);

    let mut h = setup(true, unified());
    h.key("c");
    assert!(CONSUMED.get());
    assert_eq!(h.state().threads.intent, Intent::Comment);
    assert_eq!(hints(&h), ["↑↓ line", "⇧↑↓ more lines", "↵ comment", "esc cancel"]);
    h.key("enter");
    let t = &h.state().threads;
    assert!(t.composing);
    assert_eq!(t.draft.as_ref().unwrap().span, Some(span("h1", 1, 1, None)));
    h.key("escape");
    h.key("a");
    assert_eq!(h.state().threads.intent, Intent::Ask);
    assert_eq!(hints(&h)[2], "↵ ask");
}

/// R80 Esc: the cursor, else the open composer, else the draft (put away), else the panel; else not taken.
#[test]
fn escape_unwinds_one_thing_at_a_time() {
    let mut h = setup(false, unified());
    let t = &mut h.state_mut().threads;
    t.cursor = cursor("h1", 1, 1, None);
    t.draft = Some(Draft {
        span: Some(span("h1", 1, 1, None)),
        text: "nit".into(),
        ..Default::default()
    });
    t.composing = true;
    t.panel = true;
    h.key("escape");
    assert_eq!(h.state().threads.cursor, None);
    assert!(h.state().threads.composing);
    h.key("escape");
    assert!(!h.state().threads.composing);
    assert!(h.state().threads.draft.is_some());
    h.key("escape");
    let t = &h.state().threads;
    assert!(t.draft.is_none());
    assert_eq!(t.drafts.len(), 1, "a typed draft is put away, not lost");
    assert!(t.panel);
    h.key("escape");
    assert!(!h.state().threads.panel);
    h.key("escape");
    assert!(!CONSUMED.get());
}

/// §7.1: the layer covers the window but takes no presses; the hint bar is inert.
#[test]
fn the_layer_lets_presses_through() {
    let mut h = setup(false, unified());
    h.click("under");
    assert!(h.state().vim_keys);
    h.key("a");
    assert!(h.find_key("chat-hints").is_some());
    h.click("under");
    assert!(!h.state().vim_keys);
}

/// R80 `q`: opens the panel, then closes it.
#[test]
fn q_toggles_the_panel() {
    let mut h = setup(false, unified());
    h.key("q");
    assert!(h.state().threads.panel);
    h.key("q");
    assert!(!h.state().threads.panel);
}

/// R80/R89: ⌘/Ctrl/Alt chords (⌘C copy, ⌘V paste) pass through untouched, as does every key while typing.
#[test]
fn copy_and_paste_chords_and_typing_pass_through() {
    let mut h = setup(false, unified());
    for chord in ["cmd+c", "cmd+v", "ctrl+a", "alt+a", "cmd+a"] {
        h.key(chord);
        assert!(!CONSUMED.get(), "{chord}");
    }
    assert_eq!(h.state().threads.cursor, None);
    assert!(h.state().diff.last_copy().is_none());
    // under a dialog's layer the window's actions leave the layer's keys alone
    drop(h.state().actions.push_layer());
    h.state_mut().threads.cursor = cursor("h1", 1, 1, None);
    for key in [Key::Text("a".into()), Key::Down] {
        let ev = KeyEvent {
            key,
            mods: Mods::default(),
        };
        h.rt.update(move |s, tx| assert!(!sloppy_app::actions::dispatch(s, &ev, tx)));
    }
    assert_eq!(h.state().threads.cursor, cursor("h1", 1, 1, None));
}

/// R84.
#[test]
fn span_orders_its_ends() {
    assert_eq!(
        sloppy_app::ui::chats::rows::span("h1", 5, 2, Some(Side::New)),
        span("h1", 2, 5, Some(Side::New))
    );
    assert_eq!(
        sloppy_app::ui::chats::rows::span("h1", 1, 1, None),
        span("h1", 1, 1, None)
    );
}

/// R86/R87 without a page: nothing to reveal, and no panic.
#[test]
fn reveal_without_a_page_does_nothing() {
    let mut h = setup(false, unified());
    let b = h.state().shell.bridge().clone();
    h.rt.update(move |s, tx| {
        reveal(s, &b, tx, &span("h1", 1, 2, None));
        let anchor = |path: &str, label: &str| Anchor {
            hunk: None,
            start: None,
            end: None,
            side: None,
            path: path.into(),
            label: label.into(),
            code: String::new(),
        };
        reveal_anchor(s, &b, tx, &anchor("a.ts", "whole file"));
        reveal_anchor(s, &b, tx, &anchor("", "whole change"));
    });
    h.frame();
    assert!(h.state().diff.flashes.is_empty());
}
