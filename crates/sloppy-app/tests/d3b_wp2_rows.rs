//! owner: D3b-WP2 — Headless rows per `LineKind` × layout (31 R12–R16, R46–R49, R69–R72, §7)

use std::cell::Cell;
use std::collections::HashMap;
use std::time::Instant;

use rune::{Cx, El, ElementInfo, ScrollSpec, col};
use sloppy_app::testing::Headless;
use sloppy_app::ui::chats::Threads;
use sloppy_app::ui::chats::threads::{Cursor, Draft};
use sloppy_app::ui::diff::model::{Mark, Msg, RowItem, Status, flatten};
use sloppy_app::ui::diff::rows::{Chats, Find, Hooks, Rows, SLOT, mark_key};
use sloppy_app::ui::diff::view_state::{RowAddr, WholeLoad};
use sloppy_app::ui::diff::{FileKey, Match};
use sloppy_app::ui::visual::{Theme, t};
use sloppy_core::types::{
    DiffFile, DiffLine, FileStatus, GuideNote, Hunk, Layout, LineKind, LineSpan, LineToken, Thread, TokenType,
};
use sloppy_diff::{Gaps, SplitRow};

const COL_W: f32 = 900.0;

fn line(kind: LineKind, text: &str, old: Option<u32>, new: Option<u32>) -> DiffLine {
    DiffLine {
        kind,
        text: text.into(),
        old,
        new,
        no_newline: false,
        tokens: Vec::new(),
        spans: None,
        reformatted: false,
    }
}

fn fixture() -> DiffFile {
    let mut first = line(LineKind::Ctx, "fn main() {", Some(1), Some(1));
    first.tokens = vec![LineToken {
        start: 0,
        end: 2,
        ty: TokenType::Keyword,
    }];
    let mut novel = line(LineKind::Add, "\tlet a = 2;", None, Some(2));
    novel.spans = Some(vec![(9, 10)]);
    let mut last = line(LineKind::Ctx, "}", Some(4), Some(5));
    last.no_newline = true;
    let lines = vec![
        first,
        line(LineKind::Del, "\tlet a = 1;", Some(2), None),
        novel,
        line(LineKind::Add, "\tlet b = 3;", None, Some(3)),
        line(LineKind::Del, "\tgone();", Some(3), None),
        last,
    ];
    DiffFile {
        id: "f".into(),
        old_path: "src/main.rs".into(),
        new_path: "src/main.rs".into(),
        status: FileStatus::Modified,
        binary: false,
        hunks: vec![Hunk {
            id: "h".into(),
            header: "@@ -1,4 +1,5 @@ fn main".into(),
            section: " fn main ".into(),
            old_start: 1,
            old_lines: 4,
            new_start: 1,
            new_lines: 5,
            lines,
        }],
        additions: 2,
        deletions: 2,
        language: None,
        changes: None,
    }
}

#[derive(Default)]
struct S {
    layout: Option<Layout>,
    ask: bool,
    whole: bool,
    picked: Option<LineSpan>,
    find: Option<String>,
    threads: Threads,
    marks: HashMap<String, Mark>,
    drafts: HashMap<String, usize>,
    flashes: HashMap<RowAddr, Instant>,
    msg: Option<Msg>,
    /// the viewport's height when not 700
    height: Option<f32>,
}

thread_local! {
    /// `view` runs on this thread
    static VIEWS: Cell<usize> = const { Cell::new(0) };
}

fn threads(s: &S) -> &Threads {
    &s.threads
}
fn threads_mut(s: &mut S) -> &mut Threads {
    &mut s.threads
}

fn view(s: &S, _: &mut Cx<S>) -> El {
    VIEWS.with(|v| v.set(v.get() + 1));
    let file = fixture();
    let layout = s.layout.unwrap_or(Layout::Unified);
    let hunks: Vec<&Hunk> = file.hunks.iter().collect();
    // `split_rows` of the fixture's [ctx, del, add, add, del, ctx], written out: the fake build
    // (`--features fake`) swaps `sloppy_diff::split_rows` for a stub
    let sr = |left, right| SplitRow { left, right };
    let splits = vec![vec![
        sr(Some(0), Some(0)),
        sr(Some(1), Some(2)),
        sr(None, Some(3)),
        sr(Some(4), None),
        sr(Some(5), Some(5)),
    ]];
    let gaps = Gaps {
        before: vec![vec![line(LineKind::Ctx, "use std;", Some(1), Some(1))]],
        after: vec![line(LineKind::Ctx, "// end", Some(9), Some(10))],
    };
    let notes = vec![GuideNote {
        hunk: "h".into(),
        text: "Look here".into(),
    }];
    let key: FileKey = "f".into();
    let current = Match {
        file: "f".into(),
        hunk: "h".into(),
        index: 1,
        nth: 0,
    };
    let rows = Rows {
        file: &key,
        hunks: &hunks,
        splits: &splits,
        wrap: false,
        layout,
        col_w: COL_W,
        whole: s.whole,
        gaps: s.whole.then_some(&gaps),
        notes: &notes,
        ask: s.ask.then_some(Chats {
            threads: &s.threads,
            lens: (threads, threads_mut),
            marks: &s.marks,
            drafts: &s.drafts,
            picked: s.picked.as_ref(),
            adding: &[],
        }),
        find: s.find.as_deref().map(|q| Find {
            query: q,
            current: Some(&current),
        }),
        flashes: &s.flashes,
        now: Instant::now(),
        hooks: Hooks::default(),
    };
    let whole = WholeLoad {
        file_version: 0,
        gaps: s.whole.then(|| gaps.clone()),
        error: None,
    };
    let mut items = flatten(
        &file,
        &hunks,
        layout,
        true,
        s.whole.then_some(&whole),
        &notes,
        false,
        false,
    );
    // the line rows from the written-out splits (flatten counts them with `split_rows`)
    let n = if layout == Layout::Split {
        splits[0].len()
    } else {
        hunks[0].lines.len()
    };
    let top = items.iter().position(|i| *i == RowItem::HunkTop { hunk: 0 }).unwrap();
    items.retain(|i| !matches!(i, RowItem::Line { .. }));
    items.splice(top + 1..top + 1, (0..n).map(|row| RowItem::Line { hunk: 0, row }));
    if let Some(m) = &s.msg {
        items.push(RowItem::Message(m.clone()));
    }
    // R24 A: unified scrolls sideways under a content_width wider than the column; split doesn't
    let content_w = if layout == Layout::Split { COL_W } else { COL_W + 400.0 };
    let mut list = col().key("list").w_full().min_w(content_w);
    for (i, item) in items.iter().enumerate() {
        if let Some(e) = rows.item(item) {
            list = list.child(e.key(format!("row{i}")));
        }
    }
    // a parent, so a `height` viewport isn't stretched to the window
    col().child(
        col()
            .key("vp")
            .size(COL_W, s.height.unwrap_or(700.0))
            .scroll(ScrollSpec { stick_bottom: false })
            .scroll_xy()
            .child(list),
    )
}

fn run(s: S) -> Headless<S> {
    let mut h = Headless::new(s, view, (COL_W, 700.0));
    h.frame();
    h
}

fn els(h: &Headless<S>) -> Vec<ElementInfo> {
    h.rt.elements()
}
fn by_key<'a>(es: &'a [ElementInfo], key: &str) -> Option<&'a ElementInfo> {
    es.iter().find(|e| e.key.as_deref() == Some(key))
}
fn count(es: &[ElementInfo], key: &str) -> usize {
    es.iter().filter(|e| e.key.as_deref() == Some(key)).count()
}
/// The fill of the nearest ancestor of `key` that paints one.
fn row_fill(es: &[ElementInfo], key: &str) -> rune::Color {
    let mut at = es.iter().position(|e| e.key.as_deref() == Some(key)).expect(key);
    loop {
        at = es[at].parent.expect("a filled ancestor");
        if es[at].fill.a > 0.0 && es[at].key.as_deref().is_some_and(|k| k.starts_with("row")) {
            return es[at].fill;
        }
    }
}

#[test]
fn unified_rows_by_kind() {
    let h = run(S::default());
    let es = els(&h);
    let th: std::rc::Rc<Theme> = t();
    for i in 0..6 {
        assert!(by_key(&es, &format!("f/code/h/{i}")).is_some(), "line {i}");
    }
    // tabs at 8 columns (R16); the kept text is what `rich` draws
    assert_eq!(
        by_key(&es, "f/code/h/1").unwrap().text.as_deref(),
        Some("        let a = 1;")
    );
    // R14: plain context, tinted add/del, untinted when the line has novel spans
    assert_eq!(row_fill(&es, "f/code/h/0"), th.surface);
    assert_eq!(row_fill(&es, "f/code/h/1"), th.del_bg);
    assert_eq!(row_fill(&es, "f/code/h/2"), th.surface);
    assert_eq!(row_fill(&es, "f/code/h/3"), th.add_bg);
    // gutter numbers and the "no newline" note (R15)
    assert!(h.find_text("No newline").is_none());
    assert!(es.iter().any(|e| e.text.as_deref() == Some("no newline")));
    assert!(es.iter().any(|e| e.text.as_deref() == Some("5")));
    // R10 hunk top; no marker slot without threads (R12)
    assert!(es.iter().any(|e| e.text.as_deref() == Some("@@ -1,4 +1,5 @@")));
    assert!(es.iter().any(|e| e.text.as_deref() == Some("fn main")));
    assert_eq!(count(&es, "mk"), 0);
}

#[test]
fn split_rows_fillers_and_sides() {
    let h = run(S {
        layout: Some(Layout::Split),
        ..S::default()
    });
    let es = els(&h);
    // context lines show in both cells with the same index (R13)
    assert!(by_key(&es, "f/code/h/0/old").is_some());
    assert!(by_key(&es, "f/code/h/0/new").is_some());
    // del 1 faces add 2, del 4 faces add 3, …
    assert!(by_key(&es, "f/code/h/1/old").is_some());
    assert!(by_key(&es, "f/code/h/2/new").is_some());
    assert!(by_key(&es, "f/code/h/1/new").is_none());
    // split rows of [ctx, del, add, add, del, ctx]: (0,0) (1,2) (-,3) (4,-) (5,5) → two fillers
    assert_eq!(count(&es, "filler"), 2);
    let f = es.iter().find(|e| e.key.as_deref() == Some("filler")).unwrap();
    assert!((f.rect[2] - COL_W / 2.0).abs() < 1.0, "half the column: {:?}", f.rect);
    // the filler's stripe canvas is clipped to the cell
    assert!(f.visible[2] <= COL_W / 2.0 + 0.5);
}

#[test]
fn whole_file_gap_rows_and_notes() {
    let h = run(S {
        whole: true,
        ..S::default()
    });
    let es = els(&h);
    assert!(by_key(&es, "f/gapcode/0/0").is_some());
    assert!(by_key(&es, "f/gapcode/after/0").is_some());
    // whole: the hunk top is a 0 px marker (R10)
    assert!(!es.iter().any(|e| e.text.as_deref() == Some("@@ -1,4 +1,5 @@")));
    assert!(h.find_text("Look here").is_some());
    let h = run(S {
        whole: true,
        layout: Some(Layout::Split),
        ..S::default()
    });
    let es = els(&h);
    assert!(by_key(&es, "f/gapcode/0/0/old").is_some() && by_key(&es, "f/gapcode/0/0/new").is_some());
}

#[test]
fn messages() {
    for (m, want) in [
        (Msg::Binary, "Binary file not shown"),
        (Msg::NoChanges, "No content changes"),
        (Msg::WholeError("boom".into()), "boom"),
    ] {
        let h = run(S {
            msg: Some(m),
            ..S::default()
        });
        assert!(h.find_text(want).is_some(), "{want}");
    }
}

fn thread(id: &str, label: &str) -> Thread {
    serde_json::from_value(serde_json::json!({
        "id": id, "anchor": {"hunk": "h", "start": 1, "end": 2, "path": "src/main.rs", "label": label, "code": ""},
        "messages": [], "createdAt": "2026-01-01T00:00:00Z"
    }))
    .expect("thread json")
}

#[test]
fn marker_slot_marks_dot_and_draft() {
    let mut s = S {
        ask: true,
        ..S::default()
    };
    s.threads.list = vec![thread("aaaaaaaaaaaa", "main.rs:2")];
    let mk = |first, last, dot: Option<&str>| Mark {
        status: Status::Unread,
        first,
        last,
        dot: dot.map(Into::into),
    };
    s.marks
        .insert(mark_key("h", 1, None), mk(true, false, Some("aaaaaaaaaaaa")));
    s.marks.insert(mark_key("h", 2, None), mk(false, true, None));
    s.threads.drafts = vec![Draft {
        text: "  first line\nsecond".into(),
        ..Draft::default()
    }];
    s.drafts.insert(mark_key("h", 3, None), 0);
    let mut h = run(s);
    let es = els(&h);
    // a slot on every line row (R12), pinned to the column's right edge (SP-ROWS R7)
    assert_eq!(count(&es, "mk"), 6);
    for e in es.iter().filter(|e| e.key.as_deref() == Some("mk")) {
        assert!((e.rect[0] - (COL_W - SLOT - 1.0)).abs() < 0.5, "slot x {:?}", e.rect);
    }
    // scrolled sideways, the slot stays at the visible right edge
    h.rt.update(|_, tx| tx.scroll_to_x("vp", 300.0));
    h.frame();
    h.frame();
    let scrolled = els(&h);
    let code = by_key(&scrolled, "f/code/h/0").unwrap();
    assert!(code.rect[0] < 0.0, "scrolled: {:?}", code.rect);
    for e in scrolled.iter().filter(|e| e.key.as_deref() == Some("mk")) {
        assert!(
            (e.rect[0] - (COL_W - SLOT - 1.0)).abs() < 0.5,
            "stuck slot x {:?}",
            e.rect
        );
    }
    h.rt.update(|_, tx| tx.scroll_to_x("vp", 0.0));
    h.frame();
    h.frame();
    let dot = by_key(&es, "f/dot/aaaaaaaaaaaa").expect("dot");
    assert_eq!(dot.label.as_deref(), Some("Open the question about main.rs:2"));
    assert!(
        es.iter()
            .any(|e| e.label.as_deref() == Some("Your comment, not sent: first line"))
    );

    // R49: resting on the dot for 300 ms peeks it, leaving clears it
    let (x, y) = (dot.rect[0] + 8.0, dot.rect[1] + 8.0);
    h.rt.pointer_move(x, y);
    for _ in 0..30 {
        h.frame();
    }
    let peek = h.state().threads.peek.as_ref().expect("peek after 300 ms");
    assert_eq!(peek.id, "aaaaaaaaaaaa");
    assert!((peek.x - dot.rect[0]).abs() < 0.5 && (peek.y - dot.rect[1]).abs() < 0.5);
    h.rt.pointer_move(5.0, 600.0);
    h.frame();
    assert!(h.state().threads.peek.is_none());
}

/// PERF-scroll: a dot reads its rect when hovered, so scrolling past it runs no view.
#[test]
fn scrolling_past_a_dot_runs_no_view() {
    let mut s = S {
        ask: true,
        height: Some(120.0),
        ..S::default()
    };
    s.threads.list = vec![thread("aaaaaaaaaaaa", "main.rs:2")];
    s.marks.insert(
        mark_key("h", 1, None),
        Mark {
            status: Status::Unread,
            first: true,
            last: true,
            dot: Some("aaaaaaaaaaaa".into()),
        },
    );
    let mut h = run(s);
    for _ in 0..5 {
        h.frame();
    }
    let top = |h: &Headless<S>| by_key(&els(h), "f/dot/aaaaaaaaaaaa").expect("dot").rect[1];
    let (y, views) = (top(&h), VIEWS.with(Cell::get));
    for _ in 0..6 {
        h.scroll("vp", -4.0);
    }
    assert!((top(&h) - y).abs() > 1.0, "scrolled: {y} -> {}", top(&h));
    assert_eq!(VIEWS.with(Cell::get), views, "views while scrolling");
}

#[test]
fn picked_and_cursor_states() {
    let th = t();
    let mut s = S {
        ask: true,
        picked: Some(LineSpan {
            hunk: "h".into(),
            start: 0,
            end: 1,
            side: None,
        }),
        ..S::default()
    };
    s.threads.cursor = Some(Cursor {
        hunk: "h".into(),
        head: 3,
        anchor: 3,
        side: None,
    });
    let h = run(s);
    let es = els(&h);
    let wash = |c: rune::Color| sloppy_app::ui::visual::mix_oklab(th.ink_wash.alpha(1.0), th.ink_wash.a * 100.0, c);
    assert_eq!(row_fill(&es, "f/code/h/0"), wash(th.surface));
    assert_eq!(row_fill(&es, "f/code/h/1"), wash(th.del_bg));
    assert_eq!(row_fill(&es, "f/code/h/3"), th.add_bg);
}

#[test]
fn find_and_flash_paint() {
    let th = t();
    let mut s = S {
        find: Some("let".into()),
        ..S::default()
    };
    s.flashes.insert(
        RowAddr {
            file: "f".into(),
            hunk: "h".into(),
            index: 0,
            side: None,
        },
        Instant::now(),
    );
    let h = run(s);
    let es = els(&h);
    // the flash washes the row (R34)
    assert_ne!(row_fill(&es, "f/code/h/0"), th.surface);
    assert!(by_key(&es, "f/code/h/1").is_some());
}
