//! owner: D1-WP9 — 10 §6.15 R131–R138: the files-page host (Headless)

use std::cell::RefCell;
use std::sync::Arc;

use rune::{Cx, El, WheelEvent, col, el, text};
use serde_json::Value;
use sloppy_app::AppState;
use sloppy_app::testing::Headless;
use sloppy_app::ui::diff::{Cap, DiffHost, RowItem, page_column};
use sloppy_app::ui::shell::files_host::{self, FilesProps, HostRow};
use sloppy_app::ui::visual::begin_frame;
use sloppy_core::types::{CommitInfo, DiffFile, Layout, LineKind};

const W: f32 = 1200.0;
/// page header 92 + toolbar band 44: where the files viewport starts (D1-R134)
const TOP: f32 = 136.0;

struct Page {
    files: Arc<Vec<DiffFile>>,
    layout: Layout,
    commit: Option<CommitInfo>,
}

thread_local! {
    static PAGE: RefCell<Page> = RefCell::new(Page { files: Arc::new(Vec::new()), layout: Layout::Unified, commit: None });
}

fn column() -> (f32, f32) {
    page_column(W - 16.0, 0.0, 0.0, Cap::Narrow)
}

fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    begin_frame(&s.theme, cx);
    let p = PAGE.with(|p| {
        let p = p.borrow();
        FilesProps {
            files: p.files.clone(),
            files_version: 1,
            layout: p.layout,
            column: column(),
            commit: p.commit.clone(),
            no_changes: Some(text("No changes")),
            asking: false,
            review: None,
            repo: "/repo".into(),
            rev: None,
        }
    });
    col()
        .key("root")
        .w_full()
        .h_full()
        .child(el().w_full().h(TOP))
        .child(files_host::view(s, cx, p))
}

fn open(mut files: Vec<DiffFile>, layout: Layout, commit: Option<CommitInfo>) -> Headless<AppState> {
    sloppy_core::init_for_tests();
    // one payload's ids (each test file was parsed on its own)
    for (i, f) in files.iter_mut().enumerate() {
        f.id = format!("file-{i}");
    }
    PAGE.with(|p| {
        *p.borrow_mut() = Page {
            files: Arc::new(files),
            layout,
            commit,
        }
    });
    let mut h = Headless::new(AppState::default(), view, (W, 900.0));
    frames(&mut h, 5);
    h
}

fn frames(h: &mut Headless<AppState>, n: usize) {
    for _ in 0..n {
        h.frame();
    }
}

fn file(path: &str, lines: usize, width: usize) -> DiffFile {
    let body: String = (0..lines).map(|i| format!("+{i:0width$}\n")).collect();
    sloppy_diff::parse_diff(&format!(
        "diff --git a/{path} b/{path}\nnew file mode 100644\n--- /dev/null\n+++ b/{path}\n@@ -0,0 +1,{lines} @@\n{body}"
    ))
    .remove(0)
}

fn many(n: usize) -> Vec<DiffFile> {
    (0..n).map(|i| file(&format!("src/f{i}.rs"), 20, 4)).collect()
}

fn id(f: usize) -> String {
    PAGE.with(|p| p.borrow().files[f].id.clone())
}

fn rect(e: &Value) -> [f32; 4] {
    let r = &e["rect"];
    [0, 1, 2, 3].map(|i| r[i].as_f64().unwrap() as f32)
}

fn header(f: usize) -> String {
    format!("{}/{:?}", id(f), RowItem::Header)
}

/// Puts file `f`'s first line row at the viewport's top, so its header has scrolled under the sticky line.
fn read_into(h: &mut Headless<AppState>, f: usize) {
    let key = format!("{}/{:?}", id(f), RowItem::Line { hunk: 0, row: 0 });
    h.rt.update(move |_, tx| {
        tx.scroll_into_view(key.clone());
        tx.scroll_key_to(key, 0.0);
    });
    frames(h, 10);
}

/// D1-R131: one virtual list for the page; far files are not built.
#[test]
fn many_files_are_virtualised() {
    let mut h = open(many(300), Layout::Unified, None);
    let host = files_host::host(h.state());
    // 300 × (header + hunk top + 20 lines + end)
    assert_eq!(host.rows().len(), 300 * 23);
    assert_eq!(host.files().len(), 300);
    assert!(matches!(
        host.rows()[0],
        HostRow::File {
            file: 0,
            item: RowItem::Header
        }
    ));
    assert!(h.find_key(&header(0)).is_some());
    assert!(h.find_key(&header(299)).is_none(), "the last file is not mounted");
    let mounted = h.tree()["elements"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["key"].as_str().is_some_and(|k| k.contains("/Line")))
        .count();
    assert!(mounted < 400, "{mounted} line rows mounted");
    frames(&mut h, 2);
}

/// D1-R134 step 1 / R135: the overlay header follows the file under the sticky line.
#[test]
fn overlay_header_follows_scroll() {
    let mut h = open(many(40), Layout::Unified, None);
    assert!(h.find_key("sticky").is_none(), "nothing is stuck at the top");
    assert_eq!(files_host::host(h.state()).top_file(), None);

    read_into(&mut h, 3);
    assert_eq!(files_host::host(h.state()).top_file(), Some(3));
    let sticky = h.find_key("sticky").expect("the overlay header");
    // its bar sits on the 152 px line, the band above it; the column's left edge
    let r = rect(&sticky);
    assert_eq!(r[1], TOP, "overlay at viewport y 0 (band) + 16 (bar)");
    assert_eq!(r[0], 8.0 + column().0);
    assert_eq!(r[2], column().1);
    assert!(h.find_text("f3.rs").is_some());

    read_into(&mut h, 7);
    assert_eq!(files_host::host(h.state()).top_file(), Some(7));

    // back at the top: the first header is in place, so nothing is stuck
    h.rt.update(|_, tx| tx.scroll_to_instant("files-viewport", 0.0, 0.0));
    frames(&mut h, 40); // past the overlay's exit fade
    assert_eq!(files_host::host(h.state()).top_file(), None);
    assert!(h.find_key("sticky").is_none());
}

/// D1-R134 step 2 / R125: the scroll spy reads tops from the file row ranges.
#[test]
fn scroll_spy_tracks_the_current_file() {
    let mut h = open(many(40), Layout::Unified, None);
    assert_eq!(files_host::current_file(h.state()), Some(id(0).as_str()));
    read_into(&mut h, 12);
    assert_eq!(files_host::current_file(h.state()), Some(id(12).as_str()));
    read_into(&mut h, 30);
    assert_eq!(files_host::current_file(h.state()), Some(id(30).as_str()));
}

/// D1-R136: a jump to an unmounted file mounts its header row and lands it at 172 px from the window top.
#[test]
fn jump_reveals_an_unmounted_file() {
    let mut h = open(many(300), Layout::Unified, None);
    let target = id(250);
    assert!(h.find_key(&header(250)).is_none());
    let t = target.clone();
    h.rt.update(move |s, tx| files_host::jump(s, tx, &t));
    frames(&mut h, 20);
    let row = h.find_key(&header(250)).expect("the header row is mounted");
    assert_eq!(rect(&row)[1], 172.0);
    assert!(files_host::scroll_y(h.state()) > 0.0);

    // FileList's on_pick has no Tx: the jump runs on the next commit
    h.rt.update(|s, _| files_host::jump_later(s, "file-40"));
    frames(&mut h, 20);
    assert_eq!(rect(&h.find_key(&header(40)).expect("file 40's header"))[1], 172.0);
}

/// D1-R132 / D3b-R24 option A: one horizontal offset for the page, the list as wide as the widest hunk.
#[test]
fn content_width_and_one_horizontal_offset() {
    let files = vec![file("a.rs", 3, 300), file("b.rs", 3, 4)];
    let mut h = open(files, Layout::Unified, None);
    let ch = rune::text::advance(&"0".repeat(100), sloppy_app::ui::visual::ty::CODE) / 100.0;
    let host = files_host::host(h.state());
    let want = 300.0 * ch + sloppy_app::ui::diff::model::CHROME;
    assert!(
        (host.content_width() - want).abs() < 0.5,
        "{} vs {want}",
        host.content_width()
    );
    assert!(host.content_width() > column().1);
    // viewport coords: the list's 8 px padding plus the column's margin
    assert_eq!(host.column(), (8.0 + column().0, column().1));

    let code = |h: &Headless<AppState>, f: usize| {
        let hunk = PAGE.with(|p| p.borrow().files[f].hunks[0].id.clone());
        rect(&h.find_key(&format!("{}/code/{hunk}/0", id(f))).unwrap())[0]
    };
    let (a, b) = (code(&h, 0), code(&h, 1));
    h.rt.update(|_, tx| tx.scroll_to_x("files-viewport", 200.0));
    frames(&mut h, 5);
    assert_eq!(code(&h, 0), a - 200.0, "file a scrolled");
    assert_eq!(code(&h, 1), b - 200.0, "file b scrolled by the same offset");

    // split wraps: the content is the column, nothing scrolls sideways
    let h = open(vec![file("a.rs", 3, 300)], Layout::Split, None);
    assert_eq!(files_host::host(h.state()).content_width(), column().1);
}

/// The Wrap option: a unified line longer than the column wraps inside the card, where it scrolled sideways.
#[test]
fn wrapped_unified_lines_stay_in_the_column() {
    let mut h = open(vec![file("a.md", 3, 300), file("b.rs", 3, 4)], Layout::Unified, None);
    assert!(files_host::host(h.state()).content_width() > column().1);
    // at once, as the switch does it: animated, the list is off its place for the frames it takes to narrow
    h.rt.update(|s, tx| {
        tx.instant();
        s.diff.wrap = true;
        s.diff.version += 1;
    });
    frames(&mut h, 2);
    assert_eq!(files_host::host(h.state()).content_width(), column().1);
    let code = |h: &Headless<AppState>, f: usize| {
        let hunk = PAGE.with(|p| p.borrow().files[f].hunks[0].id.clone());
        rect(&h.find_key(&format!("{}/code/{hunk}/0", id(f))).unwrap())
    };
    let (long, short) = (code(&h, 0), code(&h, 1));
    let right = 8.0 + column().0 + column().1;
    assert!(long[3] >= 3.0 * 20.0, "300 characters take several lines: {long:?}");
    assert!(long[0] + long[2] <= right, "and end inside the card: {long:?}");
    assert_eq!(short[3], 20.0, "a short line is one row");
    // the next file starts under the wrapped rows, not over them
    assert!(rect(&h.find_key(&header(1)).unwrap())[1] >= long[1] + 3.0 * long[3]);
    assert_eq!(shown_outside_card(&h), Vec::<String>::new());
}

/// D1-R131 row 3: no files → the "No changes" row; row 1: a single commit's card.
#[test]
fn empty_diff_and_commit_card() {
    let h = open(Vec::new(), Layout::Unified, None);
    assert!(matches!(files_host::host(h.state()).rows(), [HostRow::NoChanges]));
    assert!(h.find_key("no-changes").is_some());
    assert!(h.find_text("No changes").is_some());
    assert!(h.find_key("sticky").is_none());
    assert!(files_host::host(h.state()).files().is_empty());

    let commit = CommitInfo {
        sha: "abc1234".into(),
        subject: "Fix the cart".into(),
        author: "Ada".into(),
        date: "2026-01-01T00:00:00Z".into(),
        parents: Vec::new(),
        body: String::new(),
        hash: "abc1234def".into(),
        parent_hashes: Vec::new(),
    };
    let h = open(many(2), Layout::Unified, Some(commit));
    assert!(matches!(files_host::host(h.state()).rows()[0], HostRow::CommitCard));
    assert!(h.find_key("commit-card").is_some());
    assert!(h.find_text("Fix the cart").is_some());
}

/// DiffHost: page-order file keys, the column, rects of rows on screen.
#[test]
fn diff_host_reports_files_and_rects() {
    let h = open(many(5), Layout::Unified, None);
    let host = files_host::host(h.state());
    let ids: Vec<String> = (0..5).map(id).collect();
    assert_eq!(host.files(), ids.as_slice());
    let r = host.rect(&header(0)).expect("the first header's rect");
    assert_eq!(r[1], TOP + 8.0, "list padding top 8");
    assert!(host.rect("nope").is_none());
}

/// M1 core on the real Fixture: an unsaved edit to src/cart.ts shows as a highlighted add row.
#[test]
fn fixture_edit_renders_highlighted() {
    use sloppy_git::testing::Fixture;
    let fix = Fixture::create();
    let path = std::path::Path::new(fix.root()).join("src/cart.ts");
    let mut cart = std::fs::read_to_string(&path).unwrap();
    cart.push_str("export const unsaved = 42;\n");
    fix.write("src/cart.ts", &cart);
    let out = std::process::Command::new("git")
        .args(["-C", fix.root(), "diff", "HEAD", "--"])
        .output()
        .unwrap();
    let mut files = sloppy_diff::parse_diff(&String::from_utf8(out.stdout).unwrap());
    for f in &mut files {
        sloppy_diff::highlight_file(f, None);
    }
    let h = open(files, Layout::Unified, None);
    let f = PAGE.with(|p| {
        p.borrow()
            .files
            .iter()
            .position(|f| f.new_path == "src/cart.ts")
            .unwrap()
    });
    assert!(
        h.find_key(&header(f)).is_some(),
        "the src/cart.ts header is in the tree"
    );
    assert!(h.find_text("cart.ts").is_some());
    let line = PAGE.with(|p| {
        let files = p.borrow().files.clone();
        let (hunk, i, l) = files[f]
            .hunks
            .iter()
            .flat_map(|hk| {
                hk.lines
                    .iter()
                    .enumerate()
                    .map(move |(i, l)| (hk.id.clone(), i, l.clone()))
            })
            .find(|(_, _, l)| l.text.contains("unsaved"))
            .unwrap();
        assert_eq!(l.kind, LineKind::Add);
        assert!(!l.tokens.is_empty(), "the edited line has syntax tokens");
        (hunk, i)
    });
    assert!(
        h.find_key(&format!("{}/code/{}/{}", id(f), line.0, line.1)).is_some(),
        "its add row is mounted"
    );
}

/// R131 memo: a fold bumps `DiffViewState.version`, and the list is built again.
#[test]
fn folding_rebuilds_the_rows() {
    let mut h = open(many(3), Layout::Unified, None);
    assert_eq!(files_host::host(h.state()).rows().len(), 3 * 23);
    h.click("file-1/toggle");
    frames(&mut h, 3);
    assert_eq!(files_host::host(h.state()).rows().len(), 2 * 23 + 1);
    assert!(h.find_key(&format!("{}/{:?}", id(1), RowItem::End)).is_none());
}

/// Per frame of a wheel scroll, file `f`'s header is drawn where CSS `position: sticky` inside its card puts it:
/// its in-list row while below the line; past it, a copy held on the line (never a frame above it, UI-fixes C.B)
/// until the next card's header reaches it and pushes it out (C.C). Returns (frames stuck, frames pushed).
fn check_sticky_frame(h: &Headless<AppState>, files: usize, header: &dyn Fn(usize) -> String, top: f32) -> (u32, u32) {
    let tree = h.tree();
    let els = tree["elements"].as_array().unwrap();
    // a rect with a NaN in it (not drawn) is null
    let rect = |e: &Value| {
        e["rect"]
            .as_array()?
            .iter()
            .map(|v| v.as_f64().map(|v| v as f32))
            .collect::<Option<Vec<_>>>()
    };
    let rect = |e: &Value| rect(e).map(|r| [r[0], r[1], r[2], r[3]]);
    let by_key = |k: &str| els.iter().find(|e| e["key"] == k).and_then(rect);
    let sticky = els.iter().find(|e| e["key"] == "sticky");
    let (mut stuck, mut pushed) = (0, 0);
    for f in 0..files.saturating_sub(1) {
        let (Some(row), Some(next)) = (by_key(&header(f)), by_key(&header(f + 1))) else {
            continue;
        };
        let (head, end, hh) = (row[1], next[1], row[3]);
        // the copy: keyed "sticky" while it is the stuck one (its subtree shows the file's name), else "pin/<row>"
        let name = format!("f{f}.rs");
        let copy = by_key(&format!("pin/{}", header(f))).or_else(|| {
            let s = sticky?;
            let path = s["path"].as_str()?;
            els.iter()
                .any(|e| {
                    e["path"].as_str().is_some_and(|p| p.starts_with(path))
                        && e["text"].as_str().is_some_and(|t| t.contains(&name))
                })
                .then(|| rect(s))
                .flatten()
        });
        let shown = copy.filter(|c| c[1] > -1000.0);
        if head >= top || end <= top {
            assert!(
                shown.is_none_or(|c| (c[1] - head).abs() < 0.5),
                "file {f}: a copy {shown:?} off its row at {head}"
            );
            continue;
        }
        let want = top.min(end - hh);
        let c = shown.unwrap_or_else(|| panic!("file {f}: its row at {head} passed the line {top}, no copy on it"));
        assert!(
            (c[1] - want).abs() < 0.5,
            "file {f}: copy at {}, want {want} (row {head}, next card {end})",
            c[1]
        );
        assert!(c[1] <= top + 0.5, "file {f}: never below the line");
        assert!(
            c[1] + c[3] <= end + 0.5,
            "file {f}: the next card's header pushes it out"
        );
        if want < top - 0.5 { pushed += 1 } else { stuck += 1 }
    }
    (stuck, pushed)
}

/// UI-fixes C.B/C.C: the stuck header sits still on its line and the next card's header pushes it out, every frame
/// of a scroll down and back up (short files too).
#[test]
fn stuck_header_holds_then_is_pushed_out_every_frame() {
    let files: Vec<DiffFile> = (0..24)
        .map(|i| file(&format!("src/f{i}.rs"), [20, 3, 9][i % 3], 4))
        .collect();
    let n = files.len();
    let mut h = open(files, Layout::Unified, None);
    let (mut stuck, mut pushed) = (0, 0);
    for (i, dy) in [5.0, 9.0, 13.0, 23.0, 37.0, 3.0].iter().cycle().take(150).enumerate() {
        h.scroll(files_host::VIEWPORT, if i < 110 { -dy } else { *dy });
        let (s, p) = check_sticky_frame(&h, n, &header, TOP);
        (stuck, pushed) = (stuck + s, pushed + p);
    }
    assert!(
        stuck > 20 && pushed > 5,
        "the scroll held {stuck} and pushed {pushed} frames"
    );
}

/// What of each row and its text shows: its rect cut by the viewport's (a scroll viewport clips).
fn shown_outside_card(h: &Headless<AppState>) -> Vec<String> {
    let tree = h.tree();
    let els = tree["elements"].as_array().unwrap();
    let port = rect(els.iter().find(|e| e["key"] == files_host::VIEWPORT).unwrap());
    let card = rect(&h.find_key(&header(0)).unwrap());
    let mut out = Vec::new();
    for e in els {
        let path = e["path"].as_str().unwrap_or("");
        let Some(row) = path.split("/files-rows/").nth(1) else {
            continue;
        };
        let Some(r) = e["rect"].as_array().map(|_| rect(e)) else {
            continue;
        };
        let (l, rt) = (r[0].max(port[0]), (r[0] + r[2]).min(port[0] + port[2]));
        if rt > l && (l < card[0] - 0.5 || rt > card[0] + card[2] + 0.5) {
            out.push(format!(
                "{row} shows {l}..{rt}, card {}..{}",
                card[0],
                card[0] + card[2]
            ));
        }
    }
    out
}

/// User report 11: a hunk wider than the column scrolls sideways inside the card, never past its edges (the
/// viewport is the column), its frame stays on the card, and the right border is drawn without sideways
/// scroll too.
#[test]
fn rows_never_show_outside_the_card() {
    let mut h = open(vec![file("a.rs", 3, 300)], Layout::Unified, None);
    assert!(files_host::host(h.state()).content_width() > column().1);
    assert_eq!(shown_outside_card(&h), Vec::<String>::new());
    let card = rect(&h.find_key(&header(0)).unwrap());
    h.rt.update(|_, tx| tx.scroll_to_x("files-viewport", 400.0));
    frames(&mut h, 5);
    assert_eq!(shown_outside_card(&h), Vec::<String>::new(), "scrolled sideways");
    assert_eq!(
        rect(&h.find_key(&header(0)).unwrap()),
        card,
        "the frame stays on the card"
    );
    // the long line still reaches its end
    let hunk = PAGE.with(|p| p.borrow().files[0].hunks[0].id.clone());
    let code = rect(&h.find_key(&format!("{}/code/{hunk}/0", id(0))).unwrap());
    assert!(code[0] < card[0] - 300.0, "scrolled: {code:?}");

    // split wraps: no sideways scroll, and the card's right border sits on its right edge
    let h = open(vec![file("a.rs", 3, 300)], Layout::Split, None);
    assert_eq!(shown_outside_card(&h), Vec::<String>::new());
    let card = rect(&h.find_key(&header(0)).unwrap());
    let line = format!("{}/{:?}", id(0), RowItem::Line { hunk: 0, row: 0 });
    let side = h.tree()["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["path"].as_str().is_some_and(|p| p.ends_with(&format!("/{line}/#2"))))
        .map(rect)
        .unwrap();
    assert_eq!(side[0], card[0] + card[2] - 1.0, "right border");
}

/// diff-clip 2: while a hunk scrolls sideways the viewport is the card's column (it clips there), yet the wheel
/// over the margins beside it still scrolls the page, two deltas in one frame adding up.
#[test]
fn the_wheel_over_the_margins_scrolls_the_page() {
    let files = (0..6).map(|i| file(&format!("src/f{i}.rs"), 40, 300)).collect();
    let mut h = open(files, Layout::Unified, None);
    assert!(files_host::host(h.state()).content_width() > column().1);
    let port = rect(&h.find_key(files_host::VIEWPORT).unwrap());
    assert!(
        port[0] > 40.0 && port[0] + port[2] < W - 40.0,
        "the viewport is the column: {port:?}"
    );
    for x in [port[0] / 2.0, (port[0] + port[2] + W) / 2.0] {
        let before = files_host::scroll_y(h.state());
        h.rt.wheel_event(WheelEvent::new(0.0, -50.0).at(x, 500.0));
        h.rt.wheel_event(WheelEvent::new(0.0, -70.0).at(x, 500.0));
        frames(&mut h, 3);
        assert_eq!(files_host::scroll_y(h.state()), before + 120.0, "the wheel at x {x}");
    }
}
