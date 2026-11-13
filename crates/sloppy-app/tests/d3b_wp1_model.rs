//! owner: D3b-WP1 — 31 §9 goldens: folds, `shown_keys`, mark merge, `page_column`, estimate, `expand_tabs`,
//! plus the row model (flattening, widths, RowAddr / split-row mapping).

use sloppy_app::ui::diff::folds::Folds;
use sloppy_app::ui::diff::model::{
    RowItem, Status, cells, content_width, draft_marks, expand_tabs, file_estimate, flatten, item_estimate, marks,
    row_of, shown_hunks, shown_keys, starts_open,
};
use sloppy_app::ui::diff::view_state::{RowAddr, WholeLoad};
use sloppy_app::ui::diff::{Cap, Msg, page_column};
use sloppy_core::prefs::{Prefs, keys};
use sloppy_core::types::{
    Anchor, DiffFile, DiffLine, FileChanges, FileStatus, GuideNote, Hunk, Layout, LineKind, LineSpan, Side, Thread,
};
use sloppy_diff::{Gaps, SplitRow};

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
fn ctx(n: u32) -> DiffLine {
    line(LineKind::Ctx, "c", Some(n), Some(n))
}
fn del(n: u32) -> DiffLine {
    line(LineKind::Del, "d", Some(n), None)
}
fn add(n: u32) -> DiffLine {
    line(LineKind::Add, "a", None, Some(n))
}
fn hunk(id: &str, lines: Vec<DiffLine>) -> Hunk {
    Hunk {
        id: id.into(),
        header: String::new(),
        section: String::new(),
        old_start: 1,
        old_lines: 1,
        new_start: 1,
        new_lines: 1,
        lines,
    }
}
fn file(path: &str, hunks: Vec<Hunk>) -> DiffFile {
    DiffFile {
        id: "file-0".into(),
        old_path: path.into(),
        new_path: path.into(),
        status: FileStatus::Modified,
        binary: false,
        hunks,
        additions: 0,
        deletions: 0,
        language: None,
        changes: None,
    }
}
fn span(hunk: &str, start: u32, end: u32, side: Option<Side>) -> LineSpan {
    LineSpan {
        hunk: hunk.into(),
        start,
        end,
        side,
    }
}
fn thread(id: &str, s: LineSpan) -> Thread {
    let anchor = Anchor {
        hunk: Some(s.hunk),
        start: Some(s.start),
        end: Some(s.end),
        side: s.side,
        path: "a.ts".into(),
        label: String::new(),
        code: String::new(),
    };
    serde_json::from_value(serde_json::json!({
        "id": id, "anchor": anchor, "messages": [], "createdAt": "",
    }))
    .unwrap()
}
fn temp_prefs(name: &str) -> &'static Prefs {
    let dir = std::env::temp_dir().join(format!("d3b-wp1-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Box::leak(Box::new(Prefs::open(dir.join("prefs.json"))))
}

// ---- folds (R3)

#[test]
fn folds_store_and_clear() {
    let prefs = temp_prefs("folds");
    let mut f = Folds::with_prefs(prefs);
    assert_eq!(f.stored_open("s", "p"), None);
    f.store_open("s", "p", false, true);
    assert_eq!(f.stored_open("s", "p"), Some(false));
    let disk: Vec<(String, bool)> = prefs.get(keys::FILE_FOLDS).unwrap();
    assert_eq!(disk, vec![("s\np".to_string(), false)]);
    f.store_open("s", "p", true, true);
    assert_eq!(f.stored_open("s", "p"), None);
    let disk: Vec<(String, bool)> = prefs.get(keys::FILE_FOLDS).unwrap();
    assert!(disk.is_empty());
}

#[test]
fn folds_evict_oldest_past_1000() {
    let prefs = temp_prefs("evict");
    let mut f = Folds::with_prefs(prefs);
    for i in 0..1001 {
        f.store_open("s", &format!("p{i}"), true, false);
    }
    assert_eq!(f.stored_open("s", "p0"), None);
    assert_eq!(f.stored_open("s", "p1"), Some(true));
    assert_eq!(f.stored_open("s", "p1000"), Some(true));
    let disk: Vec<(String, bool)> = prefs.get(keys::FILE_FOLDS).unwrap();
    assert_eq!(disk.len(), 1000);
    // re-storing moves a key to the newest end
    f.store_open("s", "p1", false, true);
    let disk: Vec<(String, bool)> = prefs.get(keys::FILE_FOLDS).unwrap();
    assert_eq!(disk.last().unwrap(), &("s\np1".to_string(), false));
}

#[test]
fn folds_load_lazily_from_disk() {
    let prefs = temp_prefs("load");
    prefs.set(keys::FILE_FOLDS, &vec![("repo\na.ts", false)]);
    assert_eq!(Folds::with_prefs(prefs).stored_open("repo", "a.ts"), Some(false));
}

// ---- shown_keys (R46)

fn h3() -> Hunk {
    hunk("h", vec![ctx(1), del(2), add(2)])
}

#[test]
fn shown_keys_unified_and_split() {
    let h = h3();
    let hs = [&h];
    assert_eq!(
        shown_keys(&hs, Layout::Unified, &span("h", 0, 2, None)),
        ["h:0", "h:1", "h:2"]
    );
    assert_eq!(
        shown_keys(&hs, Layout::Split, &span("h", 0, 2, None)),
        ["h:0:new", "h:2:new"]
    );
    assert_eq!(shown_keys(&hs, Layout::Split, &span("h", 1, 1, None)), ["h:1:old"]);
    assert!(shown_keys(&hs, Layout::Unified, &span("x", 0, 2, None)).is_empty());
}

// ---- mark merge (R47, R48)

#[test]
fn mark_merge() {
    let h = h3();
    let hs = [&h];
    let a = thread("aaaaaaaaaaaa", span("h", 0, 1, None));
    let b = thread("bbbbbbbbbbbb", span("h", 1, 2, None));
    let m = marks(&hs, Layout::Unified, [(&a, Status::Unread), (&b, Status::Live)]);
    let at = &m["h:1"];
    assert_eq!((at.status, at.first, at.last), (Status::Live, true, true));
    assert_eq!(at.dot.as_deref(), Some("bbbbbbbbbbbb"));
    let h0 = &m["h:0"];
    assert_eq!((h0.status, h0.first, h0.last), (Status::Unread, true, false));
    assert_eq!(h0.dot.as_deref(), Some("aaaaaaaaaaaa"));

    let m = marks(&hs, Layout::Unified, [(&a, Status::Live), (&b, Status::Seen)]);
    assert_eq!(m["h:1"].status, Status::Live);
    assert_eq!(m["h:2"].status, Status::Seen);
}

#[test]
fn draft_marks_last_key_later_wins() {
    let h = h3();
    let hs = [&h];
    let one = span("h", 0, 2, None);
    let two = span("h", 2, 2, None);
    let m = draft_marks(&hs, Layout::Unified, [Some(&one), None, Some(&two)]);
    assert_eq!(m.len(), 1);
    assert_eq!(m["h:2"], 2);
}

// ---- page_column (R23)

#[test]
fn page_column_goldens() {
    assert_eq!(page_column(1000.0, 0.0, 0.0, Cap::Narrow), (8.0, 984.0));
    assert_eq!(page_column(2000.0, 0.0, 0.0, Cap::Narrow), (520.0, 960.0));
    assert_eq!(page_column(1500.0, 300.0, 0.0, Cap::Full), (0.0, 1500.0));
    // a wider right panel pushes the column left, within [gutter, slack - gutter]
    assert_eq!(page_column(2000.0, 0.0, 400.0, Cap::Narrow), (720.0, 960.0));
    assert_eq!(page_column(3000.0, 0.0, 0.0, Cap::Wide), (540.0, 1920.0));
}

// ---- estimate (R26, R27)

#[test]
fn estimate_goldens() {
    let f = file(
        "a.ts",
        vec![
            hunk("h1", vec![ctx(1), ctx(2), ctx(3)]),
            hunk("h2", (1..=5).map(ctx).collect()),
        ],
    );
    let hs = shown_hunks(&f, None);
    assert_eq!(file_estimate(&hs, Layout::Unified, true), 256.0);
    assert_eq!(file_estimate(&hs, Layout::Unified, false), 40.0);
    let h = h3();
    // split: [ctx], [del|add] = 2 rows
    assert_eq!(file_estimate(&[&h], Layout::Split, true), 40.0 + 28.0 + 40.0);

    assert_eq!(item_estimate(&RowItem::Header, false), 40.0);
    assert_eq!(item_estimate(&RowItem::HunkTop { hunk: 0 }, false), 28.0);
    assert_eq!(item_estimate(&RowItem::HunkTop { hunk: 0 }, true), 0.0);
    assert_eq!(item_estimate(&RowItem::Line { hunk: 0, row: 0 }, false), 20.0);
    assert_eq!(item_estimate(&RowItem::Note { hunk: 0, n: 0 }, false), 44.0);
    assert_eq!(item_estimate(&RowItem::Message(Msg::Binary), false), 72.0);
    assert_eq!(item_estimate(&RowItem::Gap { before: None, n: 0 }, true), 20.0);
}

// ---- expand_tabs (R16)

#[test]
fn expand_tabs_goldens() {
    assert_eq!(expand_tabs("\tx", &[(1, 2)]), ("        x".to_string(), vec![(8, 9)]));
    assert_eq!(expand_tabs("ab\tc", &[]), ("ab      c".to_string(), vec![]));
    assert_eq!(expand_tabs("ab\tc", &[(0, 4), (2, 3)]).1, vec![(0, 9), (2, 8)]);
    // multi-byte chars count one column each, offsets stay bytes
    assert_eq!(
        expand_tabs("é\tx", &[(0, 2), (3, 4)]),
        ("é       x".to_string(), vec![(0, 2), (9, 10)])
    );
    assert_eq!(expand_tabs("no tabs", &[(1, 3)]), ("no tabs".to_string(), vec![(1, 3)]));
}

// ---- open default (R29)

#[test]
fn noise_and_formatting_only_start_closed() {
    let mut f = file("pnpm-lock.yaml", vec![h3()]);
    assert!(!starts_open(&f, false));
    assert!(starts_open(&f, true));
    f.new_path = "a.ts".into();
    assert!(starts_open(&f, false));
    f.changes = Some(FileChanges { formatting_only: true });
    assert!(!starts_open(&f, false));
}

// ---- flattening (R8, R27)

#[test]
fn flatten_body_order() {
    let mut f = file("a.ts", vec![h3(), hunk("g", vec![add(9)])]);
    let notes = vec![
        GuideNote {
            hunk: "g".into(),
            text: "n".into(),
        },
        GuideNote {
            hunk: "zz".into(),
            text: "other".into(),
        },
    ];
    let hs = shown_hunks(&f, None);
    use RowItem::*;
    assert_eq!(
        flatten(&f, &hs, Layout::Unified, false, None, &notes, false, false),
        vec![Header]
    );
    assert_eq!(
        flatten(&f, &hs, Layout::Unified, true, None, &notes, true, true),
        vec![
            Header,
            HunkTop { hunk: 0 },
            Line { hunk: 0, row: 0 },
            Line { hunk: 0, row: 1 },
            Line { hunk: 0, row: 2 },
            Note { hunk: 1, n: 0 },
            HunkTop { hunk: 1 },
            Line { hunk: 1, row: 0 },
            Unplaced,
            End,
        ]
    );
    assert_eq!(
        flatten(&f, &hs, Layout::Split, true, None, &[], false, false),
        vec![
            Header,
            HunkTop { hunk: 0 },
            Line { hunk: 0, row: 0 },
            Line { hunk: 0, row: 1 },
            HunkTop { hunk: 1 },
            Line { hunk: 1, row: 0 },
        ]
    );

    // whole file: gap runs around the hunks
    let gaps = Gaps {
        before: vec![vec![ctx(1)], vec![]],
        after: vec![ctx(7), ctx(8)],
    };
    let whole = WholeLoad {
        file_version: 1,
        gaps: Some(gaps),
        error: None,
    };
    let rows = flatten(&f, &hs, Layout::Unified, true, Some(&whole), &[], false, false);
    assert_eq!(rows[..3], [Header, Gap { before: Some(0), n: 0 }, HunkTop { hunk: 0 }]);
    assert_eq!(
        rows[rows.len() - 2..],
        [Gap { before: None, n: 0 }, Gap { before: None, n: 1 }]
    );

    // whole file that failed: a banner, then plain hunks
    let failed = WholeLoad {
        file_version: 1,
        gaps: None,
        error: None,
    };
    let rows = flatten(&f, &hs, Layout::Unified, true, Some(&failed), &[], false, false);
    assert_eq!(
        rows[1],
        Message(Msg::WholeError(
            "The file changed since the diff was read, reload to see it whole".into()
        ))
    );

    let only = vec!["g".to_string()];
    let shown = shown_hunks(&f, Some(&only));
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].id, "g");
    assert_eq!(
        flatten(&f, &[], Layout::Unified, true, None, &[], false, true),
        vec![Header, Message(Msg::NoChanges), End]
    );
    f.binary = true;
    assert_eq!(
        flatten(
            &f,
            &shown_hunks(&f, None),
            Layout::Unified,
            true,
            None,
            &[],
            false,
            false
        ),
        vec![Header, Message(Msg::Binary)]
    );
}

// ---- widths (R22)

#[test]
fn content_width_is_widest_line_plus_chrome() {
    let mut h = h3();
    h.lines[0].text = "\tabc".into(); // 8 + 3 = 11 columns
    assert_eq!(content_width(&[&h], None, 10.0), 110.0 + 154.0);
    let gaps = Gaps {
        before: vec![vec![line(LineKind::Ctx, &"x".repeat(20), Some(1), Some(1))]],
        after: vec![],
    };
    assert_eq!(content_width(&[&h], Some(&gaps), 10.0), 200.0 + 154.0);
    assert_eq!(content_width(&[], None, 10.0), 0.0);
}

// ---- RowAddr / split-row mapping

#[test]
fn split_rows_map_both_ways() {
    // [ctx | ctx], [del | add]
    let h = hunk("h", vec![ctx(1), del(2), add(2), del(3)]);
    let splits = [
        SplitRow {
            left: Some(0),
            right: Some(0),
        },
        SplitRow {
            left: Some(1),
            right: Some(2),
        },
        SplitRow {
            left: Some(3),
            right: None,
        },
    ];
    assert_eq!(cells(Layout::Unified, &h, &[], 1), vec![(1, None)]);
    assert_eq!(
        cells(Layout::Split, &h, &splits, 0),
        vec![(0, Some(Side::Old)), (0, Some(Side::New))]
    );
    assert_eq!(cells(Layout::Split, &h, &splits, 2), vec![(3, Some(Side::Old))]);

    assert_eq!(row_of(Layout::Unified, &h, &[], 3, None), Some(3));
    assert_eq!(row_of(Layout::Unified, &h, &[], 4, None), None);
    assert_eq!(row_of(Layout::Split, &h, &splits, 2, None), Some(1));
    assert_eq!(row_of(Layout::Split, &h, &splits, 2, Some(Side::Old)), None);
    assert_eq!(row_of(Layout::Split, &h, &splits, 3, Some(Side::Old)), Some(2));
}

#[test]
fn row_addr_code_keys_round_trip() {
    let a = RowAddr {
        file: "src/a.ts".into(),
        hunk: "h1a2b3c4-2".into(),
        index: 7,
        side: Some(Side::Old),
    };
    assert_eq!(a.code_key(), "src/a.ts/code/h1a2b3c4-2/7/old");
    assert_eq!(RowAddr::from_code_key(&a.code_key()), Some(a.clone()));
    let u = RowAddr { side: None, ..a };
    assert_eq!(u.code_key(), "src/a.ts/code/h1a2b3c4-2/7");
    assert_eq!(RowAddr::from_code_key(&u.code_key()), Some(u));
    assert_eq!(RowAddr::from_code_key("file-0/gap/3"), None);
}
