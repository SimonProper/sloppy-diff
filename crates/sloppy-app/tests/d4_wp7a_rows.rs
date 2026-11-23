//! owner: D4-WP7a — 40 §7.5 GuideView row host (rows, overlays, row-top tracking), Headless.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use rune::{Cx, El, col};
use serde_json::{Value, json};
use sloppy_app::AppState;
use sloppy_app::testing::Headless;
use sloppy_app::ui::diff::{DiffHost, RowItem};
use sloppy_app::ui::guide::view::GuideViewState;
use sloppy_app::ui::guide::{GuideViewProps, guide_view};
use sloppy_core::prefs::Prefs;
use sloppy_core::types::{DiffFile, Guide, Layout};

struct Fix {
    guide: Guide,
    files: Arc<Vec<DiffFile>>,
    layout: Layout,
}

thread_local! {
    static FIX: RefCell<Option<Fix>> = const { RefCell::new(None) };
    static PREFS: RefCell<Option<&'static Prefs>> = const { RefCell::new(None) };
}

fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    s.actions.begin_frame();
    FIX.with(|f| {
        let f = f.borrow();
        let f = f.as_ref().unwrap();
        let props = GuideViewProps {
            guide: &f.guide,
            files: f.files.clone(),
            sticky_top: 136.0,
            panel_top: 92.0,
            toolbar: None,
            layout: f.layout,
            virtualize: true,
            threads: None,
            review: &[],
            on_regenerate: Rc::new(|_, _| {}),
            panel: None,
            panel_width: |s| &mut s.agents.panel_width,
            on_panel_close: Rc::new(|_, _| {}),
        };
        col().key("root").w_full().h_full().child(guide_view(s, cx, props))
    })
}

fn temp_prefs(name: &str) -> &'static Prefs {
    let dir = std::env::temp_dir().join(format!("d4-wp7a-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Box::leak(Box::new(Prefs::open(dir.join("prefs.json"))))
}

/// `n` added files of `lines` lines each, one hunk per file, ids `file-<i>` as one payload numbers them.
fn files(n: usize, lines: usize) -> Vec<DiffFile> {
    let mut diff = String::new();
    for i in 0..n {
        let body: String = (0..lines).map(|l| format!("+line {l} of file {i}\n")).collect();
        diff += &format!(
            "diff --git a/src/f{i}.ts b/src/f{i}.ts\nnew file mode 100644\n--- /dev/null\n+++ b/src/f{i}.ts\n@@ -0,0 +1,{lines} @@\n{body}"
        );
    }
    sloppy_diff::parse_diff(&diff)
}

/// Sections `s1..`, each holding the hunks of the files listed for it, all `core` (reading order = this order).
fn guide(files: &[DiffFile], sections: &[&[usize]]) -> Guide {
    let sections: Vec<Value> = sections
        .iter()
        .enumerate()
        .map(|(i, fs)| {
            json!({
                "title": format!("Step number {}", i + 1),
                "kind": "core",
                "rationale": format!("Why step {} matters.", i + 1),
                "commits": [],
                "hunks": fs.iter().map(|&f| files[f].hunks[0].id.clone()).collect::<Vec<_>>(),
                "notes": [],
                "id": format!("s{}", i + 1),
            })
        })
        .collect();
    let g = json!({
        "version": 1, "repo": "/r", "start": "aaaa", "stop": "bbbb",
        "createdAt": "2026-01-01T00:00:00.000Z", "model": "opus",
        "title": "A guide", "summary": "What changed.", "sections": sections,
    });
    sloppy_ai::prepare_guide(serde_json::from_value(g).unwrap(), files)
}

fn open(name: &str, guide: Guide, files: Vec<DiffFile>, layout: Layout, size: (f32, f32)) -> Headless<AppState> {
    sloppy_core::init_for_tests();
    let prefs = temp_prefs(name);
    PREFS.with(|p| *p.borrow_mut() = Some(prefs));
    FIX.with(|f| {
        *f.borrow_mut() = Some(Fix {
            guide,
            files: Arc::new(files),
            layout,
        })
    });
    let state = AppState {
        guide: sloppy_app::ui::guide::GuideUi {
            view: GuideViewState::with_prefs(prefs),
            ..Default::default()
        },
        ..Default::default()
    };
    let mut h = Headless::new(state, view, size);
    h.rt.on_key = Some(sloppy_app::actions::dispatch);
    frames(&mut h, 6);
    h
}

fn frames(h: &mut Headless<AppState>, n: usize) {
    for _ in 0..n {
        h.frame();
    }
}

fn rect(h: &Headless<AppState>, key: &str) -> [f32; 4] {
    let e = h.find_key(key).unwrap_or_else(|| panic!("no element keyed {key:?}"));
    [0, 1, 2, 3].map(|i| e["rect"][i].as_f64().unwrap() as f32)
}

fn y(h: &Headless<AppState>, key: &str) -> f32 {
    rect(h, key)[1]
}

/// The viewport's window top.
fn top(h: &Headless<AppState>) -> f32 {
    y(h, "guide-rows")
}

fn header(section: &str, file: usize) -> String {
    format!("{section}-file-{file}/{:?}", RowItem::Header)
}

fn line(section: &str, file: usize, row: usize) -> String {
    format!("{section}-file-{file}/{:?}", RowItem::Line { hunk: 0, row })
}

fn texts_under(h: &Headless<AppState>, key: &str) -> Vec<String> {
    let tree = h.tree();
    let all = tree["elements"].as_array().unwrap();
    let Some(root) = all.iter().find(|e| e["key"] == key) else {
        return vec![];
    };
    let path = root["path"].as_str().unwrap().to_owned();
    all.iter()
        .filter(|e| e["path"].as_str().is_some_and(|p| p.starts_with(&path)))
        .filter_map(|e| e["text"].as_str().map(str::to_owned))
        .collect()
}

fn press_j(h: &mut Headless<AppState>, k: &str) {
    h.key(k);
    frames(h, 60);
}

const WIDE: (f32, f32) = (3000.0, 900.0);
const NARROW: (f32, f32) = (1100.0, 500.0);

/// 40 §7.5 host item 2: each section's lead row, then its files' FileDiff rows, in reading order.
#[test]
fn sections_show_their_diffs_in_order() {
    for (layout, size) in [
        (Layout::Unified, NARROW),
        (Layout::Unified, WIDE),
        (Layout::Split, NARROW),
    ] {
        let f = files(3, 3);
        let g = guide(&f, &[&[1], &[0, 2]]);
        let mut h = open("order", g, f, layout, (size.0, 2400.0));
        frames(&mut h, 4);
        let order = [
            "intro".to_owned(),
            "step-s1".into(),
            header("s1", 1),
            line("s1", 1, 2),
            "step-s2".into(),
            header("s2", 0),
            header("s2", 2),
            "end".into(),
        ];
        let ys: Vec<f32> = order.iter().map(|k| y(&h, k)).collect();
        // (wide, a lead row is a zero-height marker at its first file's top)
        assert!(
            ys.windows(2).all(|w| w[0] <= w[1]),
            "{layout:?} {size:?}: {order:?} {ys:?}"
        );
        assert!(
            ys[1] < ys[3] && ys[3] < ys[4] && ys[5] < ys[6],
            "{layout:?} {size:?}: {order:?} {ys:?}"
        );
        // a file is shown once per section that holds it, under that section's anchor
        assert!(h.find_key(&header("s1", 0)).is_none());
        assert!(h.find_text("line 2 of file 1").is_some());
        // narrow: the description row; wide: the step's column beside the diffs
        if size == NARROW {
            assert!(h.find_key("desc-s1").is_some());
            assert!(h.find_key("col-s1").is_none());
        } else {
            assert!(h.find_key("desc-s1").is_none());
            // the column fills the grid's left track, the diffs' column starts past it and the 64 px gap
            let col = rect(&h, "col-s1");
            let left = rect(&h, "guide-rows")[0];
            assert!(
                col[0] + col[2] + 64.0 <= left + h.state().guide.rows.column().0 + 0.5,
                "{col:?}"
            );
        }
    }
}

/// Host item 4/5: narrow, the section whose lead row has scrolled above the viewport's top keeps its title bar
/// there as the `step-overlay`; it swaps when the next lead row reaches the top.
#[test]
fn lead_rows_stick_as_an_overlay() {
    let f = files(6, 30);
    let g = guide(&f, &[&[0, 1], &[2, 3], &[4, 5]]);
    let mut h = open("sticky", g, f, Layout::Unified, NARROW);
    assert!(h.find_key("step-overlay").is_none());
    press_j(&mut h, "j");
    assert!(
        (y(&h, "step-s1") - top(&h)).abs() < 2.0,
        "j lands the lead row at the top"
    );
    assert!(h.find_key("step-overlay").is_none(), "the lead row itself shows");
    h.scroll("guide-rows", -300.0);
    frames(&mut h, 20);
    assert_eq!(h.state().guide.rows.top_section(), Some("s1"));
    assert!((y(&h, "step-overlay") - top(&h)).abs() < 1.0);
    assert!(texts_under(&h, "step-overlay").contains(&"Step number 1".to_owned()));
    // the file header sticks under it, at 184 − 136 = 48 below the top (its 16 px band above that)
    assert_eq!(h.state().guide.rows.top_file(), Some("s1-file-0"));
    assert!(
        (y(&h, "sticky") + 16.0 - (top(&h) + 48.0)).abs() < 1.0,
        "{}",
        y(&h, "sticky")
    );
    press_j(&mut h, "j");
    assert!((y(&h, "step-s2") - top(&h)).abs() < 2.0);
    h.scroll("guide-rows", -100.0);
    frames(&mut h, 20);
    assert_eq!(h.state().guide.rows.top_section(), Some("s2"));
    assert!(texts_under(&h, "step-overlay").contains(&"Step number 2".to_owned()));
}

/// Host item 4: `reading` is the lead rows' scroll spy; j/k step through sections from the row tops, also to
/// sections whose rows aren't mounted yet.
#[test]
fn reading_and_j_k_follow_the_row_tops() {
    let f = files(10, 40);
    let g = guide(&f, &[&[0, 1], &[2, 3], &[4, 5], &[6, 7], &[8, 9]]);
    let mut h = open("jk", g, f, Layout::Unified, NARROW);
    assert_eq!(h.state().guide.view.reading.as_deref(), Some("s1"));
    assert!(h.find_key("step-s4").is_none(), "far sections aren't built");
    for id in ["s1", "s2", "s3", "s4"] {
        press_j(&mut h, "j");
        assert!(
            (y(&h, &format!("step-{id}")) - top(&h)).abs() < 2.0,
            "j lands {id} at the top"
        );
        assert_eq!(h.state().guide.view.reading.as_deref(), Some(id));
        assert!(h.find_key(&format!("guide/here/{id}")).is_some());
    }
    press_j(&mut h, "k");
    assert!((y(&h, "step-s3") - top(&h)).abs() < 2.0, "k goes back a section");
    assert_eq!(h.state().guide.view.reading.as_deref(), Some("s3"));
    // part way into s3, k goes back to s3's own top
    h.scroll("guide-rows", -200.0);
    frames(&mut h, 20);
    press_j(&mut h, "k");
    assert!((y(&h, "step-s3") - top(&h)).abs() < 2.0);
}

/// `past[id]`: narrow, a description that has scrolled above 184 shows the ⓘ in the step overlay; back in view
/// it goes, and an open description closes.
#[test]
fn past_comes_from_the_description_row() {
    let f = files(4, 40);
    let g = guide(&f, &[&[0, 1], &[2, 3]]);
    let mut h = open("past", g, f, Layout::Unified, NARROW);
    press_j(&mut h, "j");
    assert!(!h.state().guide.view.past.contains("s1"));
    h.scroll("guide-rows", -150.0);
    frames(&mut h, 20);
    assert!(h.state().guide.view.past.contains("s1"));
    assert!(texts_under(&h, "step-overlay").contains(&"Step number 1".to_owned()));
    h.click("guide/info/s1");
    assert_eq!(h.state().guide.view.described.as_deref(), Some("s1"));
    assert!(h.find_key("s1-described").is_some());
    h.scroll("guide-rows", 150.0);
    frames(&mut h, 20);
    assert!(!h.state().guide.view.past.contains("s1"));
    assert_eq!(h.state().guide.view.described, None);
}

/// Wide: the file header overlay sits on the 152 px line (its band at the viewport's top); the step column is
/// drawn beside the diffs, held `column_top` from the top while its section scrolls under it.
#[test]
fn wide_overlays() {
    let f = files(4, 60);
    let g = guide(&f, &[&[0, 1], &[2, 3]]);
    let mut h = open("wide", g, f, Layout::Unified, WIDE);
    press_j(&mut h, "j");
    h.scroll("guide-rows", -400.0);
    frames(&mut h, 20);
    assert_eq!(h.state().guide.rows.top_file(), Some("s1-file-0"));
    assert!((y(&h, "sticky") - top(&h)).abs() < 1.0);
    assert!(h.find_key("step-overlay").is_none(), "no step overlay when wide");
    let col = rect(&h, "col-s1");
    assert!(
        col[0] + col[2] <= rect(&h, "sticky")[0],
        "the column is left of the diffs"
    );
    let held = y(&h, "col-s1") - top(&h);
    assert!(held >= 16.0 - 0.5, "column_top is at least 16 below the top: {held}");
    h.scroll("guide-rows", -300.0);
    frames(&mut h, 20);
    assert!(
        (y(&h, "col-s1") - top(&h) - held).abs() < 1.0,
        "stuck while its section scrolls"
    );
}

/// Wide, with a line long enough to scroll sideways: the viewport is the diffs' track, and the intro still spans
/// the grid from the step column's left, over its own place in the rows, and scrolls away with them.
#[test]
fn wide_intro_spans_the_grid_while_a_hunk_scrolls_sideways() {
    let mut f = files(2, 60);
    f[0].hunks[0].lines[0].text = "x".repeat(400);
    let g = guide(&f, &[&[0], &[1]]);
    let mut h = open("wide-sideways", g, f, Layout::Unified, WIDE);
    frames(&mut h, 10);
    let port = rect(&h, "guide-rows");
    assert!(h.state().guide.rows.content_width() > port[2], "sideways");
    let (intro, col) = (rect(&h, "intro-over"), rect(&h, "col-s1"));
    assert_eq!(intro[0], col[0], "from the step column's left: {intro:?}");
    assert!(
        (intro[0] + intro[2] - (port[0] + port[2])).abs() < 1.0,
        "to the diffs' right: {intro:?} in {port:?}"
    );
    let head = rect(&h, &header("s1", 0));
    assert!(
        head[1] >= intro[1] + intro[3],
        "the first file is under it: {head:?}, {intro:?}"
    );
    h.scroll("guide-rows", -50.0);
    frames(&mut h, 2);
    assert!(
        (y(&h, "intro-over") - (intro[1] - 50.0)).abs() < 1.0,
        "it scrolls with the rows"
    );
    assert!((y(&h, &header("s1", 0)) - (head[1] - 50.0)).abs() < 1.0);
}

/// Host item 6: a file row's link lands that FileDiff's header row at 200 px (narrow), mounting it first; any row
/// is reachable by its `row_key`.
#[test]
fn reveals_unmounted_rows_by_key() {
    let f = files(10, 40);
    let g = guide(&f, &[&[0, 1], &[2, 3], &[4, 5], &[6, 7], &[8, 9]]);
    let mut h = open("reveal", g, f, Layout::Unified, NARROW);
    let far = line("s5", 9, 30);
    assert!(h.find_key(&far).is_none());
    let k = far.clone();
    h.rt.update(move |_, tx| tx.scroll_into_view(k));
    frames(&mut h, 20);
    assert!(h.find_key(&far).is_some(), "a row is reachable by its row_key");
    // the sidebar's file row (narrow lists the files under each step)
    assert!(h.find_key(&header("s2", 3)).is_none());
    h.click("guide/file/s2/file-3");
    frames(&mut h, 20);
    assert!((y(&h, &header("s2", 3)) - (top(&h) + 64.0)).abs() < 2.0);
}

/// Host item 7: GuideView is a `DiffHost` over its rows; find sources are bumped when the list changes.
#[test]
fn diff_host_over_the_rows() {
    let f = files(3, 3);
    let g = guide(&f, &[&[1], &[0, 2]]);
    let h = open("host", g, f, Layout::Unified, (1100.0, 2400.0));
    let host = &h.state().guide.rows;
    assert_eq!(host.files(), ["s1-file-1", "s2-file-0", "s2-file-2"]);
    let (margin, width) = host.column();
    let card = rect(&h, &header("s1", 1));
    assert!((width - card[2]).abs() < 1.0, "{width} vs {card:?}");
    assert!(margin > 0.0);
    let r = host.rect(&header("s2", 0)).expect("mounted rows report their rect");
    assert!((r[1] - y(&h, &header("s2", 0))).abs() < 1.0);
    assert!(h.state().diff.find.sources_version > 0);
}

/// An old-app guide file renders its diffs: notes in place, a legacy step mark folds the step's files.
#[test]
fn old_app_guide_file_renders_diffs() {
    let f = files(2, 4);
    let ids: Vec<String> = f.iter().map(|f| f.hunks[0].id.clone()).collect();
    let json = r#"{
	"version": 1,
	"repo": "/r",
	"start": "aaaa",
	"stop": "bbbb",
	"createdAt": "2026-01-01T00:00:00.000Z",
	"model": "opus",
	"title": "Old guide",
	"summary": "From the old app.",
	"summaryHtml": "<p>From the old app.</p>",
	"sections": [
		{"title": "First", "kind": "core", "rationale": "One.", "commits": [], "hunks": ["H0"],
		 "notes": [{"hunk": "H0", "text": "a note on the first hunk"}], "id": "s1", "html": "<p>One.</p>"},
		{"title": "Second", "kind": "chore", "rationale": "Two.", "commits": [], "hunks": ["H1"], "notes": [], "id": "s2"}
	]
}"#
    .replace("H0", &ids[0])
    .replace("H1", &ids[1]);
    let g: Guide = serde_json::from_str(&json).unwrap();
    let g = sloppy_ai::prepare_guide(g, &f);
    let key = format!("sloppy-code:reviewed:/r:aaaa..bbbb:{}", g.created_at);
    let mut h = open("old", g, f, Layout::Unified, (1100.0, 2400.0));
    assert!(h.find_text("a note on the first hunk").is_some());
    assert!(h.find_key(&line("s2", 1, 0)).is_some());
    // reviewed in the old way (a whole-step mark): the step's file folds to its header
    let prefs = PREFS.with(|p| p.borrow().unwrap());
    prefs.set(&key, &[format!("s2 {}", ids[1])]);
    h.updates().update(|_, _| {});
    frames(&mut h, 40); // past the exit fade of the rows that went
    assert!(h.find_key(&header("s2", 1)).is_some());
    assert!(h.find_key(&line("s2", 1, 0)).is_none());
}

/// Per frame of a wheel scroll (UI-fixes C.B/C.C), each group's header is drawn as CSS `position: sticky` inside its
/// card puts it: its row while below the line; past it, a copy held on the line (never a frame above it) until the
/// card's end pushes it out (up under the viewport's top `top`). `groups`: (section, file). Returns (frames stuck,
/// frames pushed).
fn check_sticky_frame(h: &Headless<AppState>, groups: &[(&str, usize)], top: f32, line: f32) -> (u32, u32) {
    let tree = h.tree();
    let els = tree["elements"].as_array().unwrap();
    // a rect with a NaN in it (not drawn) is null
    let rect = |e: &Value| {
        let r: Option<Vec<f32>> = e["rect"]
            .as_array()?
            .iter()
            .map(|v| v.as_f64().map(|v| v as f32))
            .collect();
        r.map(|r| [r[0], r[1], r[2], r[3]])
    };
    let by_key = |k: &str| els.iter().find(|e| e["key"] == k).and_then(rect);
    let sticky = els.iter().find(|e| e["key"] == "sticky");
    let (mut stuck, mut pushed) = (0, 0);
    for &(sec, f) in groups {
        let end_key = format!("{sec}-file-{f}/{:?}", RowItem::End);
        let (Some(row), Some(last)) = (by_key(&header(sec, f)), by_key(&end_key)) else {
            continue;
        };
        let (head, end, hh) = (row[1], last[1] + last[3], row[3]);
        let name = format!("f{f}.ts");
        let copy = by_key(&format!("pin/{}", header(sec, f))).or_else(|| {
            let path = sticky?["path"].as_str()?;
            els.iter()
                .any(|e| {
                    e["path"].as_str().is_some_and(|p| p.starts_with(path))
                        && e["text"].as_str().is_some_and(|t| t.contains(&name))
                })
                .then(|| rect(sticky?))
                .flatten()
        });
        let shown = copy.filter(|c| c[1] > -1000.0);
        if head >= line || end <= top {
            assert!(
                shown.is_none_or(|c| (c[1] - head).abs() < 0.5),
                "{sec} f{f}: a copy {shown:?} off its row at {head}"
            );
            continue;
        }
        let want = line.min(end - hh);
        let c = shown.unwrap_or_else(|| panic!("{sec} f{f}: its row at {head} passed the line {line}, no copy on it"));
        assert!(
            (c[1] - want).abs() < 0.5,
            "{sec} f{f}: copy at {}, want {want} (row {head}, card end {end})",
            c[1]
        );
        assert!(c[1] + c[3] <= end + 0.5, "{sec} f{f}: its card's end pushes it out");
        if want < line - 0.5 { pushed += 1 } else { stuck += 1 }
    }
    (stuck, pushed)
}

/// UI-fixes C.B/C.C on the guide host, narrow (under the step bar) and wide.
#[test]
fn stuck_header_holds_then_is_pushed_out_every_frame() {
    for (size, line) in [(NARROW, 48.0 - 16.0), (WIDE, 0.0)] {
        let f = files(8, 12);
        let g = guide(&f, &[&[0, 1, 2], &[3, 4], &[5, 6, 7]]);
        let groups = [
            ("s1", 0),
            ("s1", 1),
            ("s1", 2),
            ("s2", 3),
            ("s2", 4),
            ("s3", 5),
            ("s3", 6),
            ("s3", 7),
        ];
        let mut h = open("pinned", g, f, Layout::Unified, size);
        let (mut stuck, mut pushed) = (0, 0);
        for (i, dy) in [5.0, 9.0, 13.0, 23.0, 37.0, 3.0].iter().cycle().take(80).enumerate() {
            h.scroll("guide-rows", if i < 60 { -dy } else { *dy });
            let (s, p) = check_sticky_frame(&h, &groups, top(&h), top(&h) + line);
            (stuck, pushed) = (stuck + s, pushed + p);
        }
        assert!(
            stuck > 20 && pushed > 5,
            "{size:?}: the scroll held {stuck} and pushed {pushed} frames"
        );
    }
}

/// A keyed element's drawn rect, when it is in the tree and drawn.
fn drawn(els: &[Value], key: &str) -> Option<[f32; 4]> {
    let r = els.iter().find(|e| e["key"] == key)?["rect"].as_array()?.clone();
    let r: Option<Vec<f32>> = r.iter().map(|v| v.as_f64().map(|v| v as f32)).collect();
    r.map(|r| [r[0], r[1], r[2], r[3]])
}

/// Per frame of a wheel scroll (guide fixes #2): narrow, a section's title bar sticks at the viewport's top once its
/// lead row has passed it, until its last row (`last`) pushes it out; wide, its step column rides its lead row and
/// is held mid-viewport (at least 16 down), pushed up by its pad row. Returns the frames checked while held.
fn check_steps_frame(h: &Headless<AppState>, sections: &[(&str, &str)], wide: bool) -> u32 {
    let tree = h.tree();
    let els = tree["elements"].as_array().unwrap();
    let port = drawn(els, "guide-rows").unwrap();
    let (top, mut held) = (port[1], 0);
    for (n, &(id, last)) in sections.iter().enumerate() {
        let end_key = if wide { format!("pad-{id}") } else { last.to_owned() };
        let (Some(lead), Some(end)) = (drawn(els, &format!("step-{id}")), drawn(els, &end_key)) else {
            continue;
        };
        let end = end[1] + end[3];
        if wide {
            let Some(c) = drawn(els, &format!("col-{id}")) else {
                continue;
            };
            let line = top + 16f32.max((port[3] - c[3]) / 2.0);
            let want = lead[1].max(line).min(end - c[3]);
            assert!(
                (c[1] - want).abs() < 0.5,
                "{id}: column at {}, want {want} (lead {}, end {end})",
                c[1],
                lead[1]
            );
            held += u32::from(lead[1] < line);
            continue;
        }
        let bar = drawn(els, &format!("pin/step-{id}")).or_else(|| {
            let o = els.iter().find(|e| e["key"] == "step-overlay")?;
            let path = o["path"].as_str()?;
            let name = format!("Step number {}", n + 1);
            let mine = els.iter().any(|e| {
                e["path"].as_str().is_some_and(|p| p.starts_with(path)) && e["text"].as_str() == Some(name.as_str())
            });
            drawn(els, "step-overlay").filter(|_| mine)
        });
        let shown = bar.filter(|b| b[1] > -1000.0);
        if lead[1] >= top || end <= top {
            assert!(
                shown.is_none_or(|b| (b[1] - lead[1]).abs() < 0.5),
                "{id}: a bar {shown:?} off its row"
            );
            continue;
        }
        let want = top.min(end - lead[3]);
        let b = shown.unwrap_or_else(|| panic!("{id}: its lead row at {} passed the top {top}, no bar on it", lead[1]));
        assert!(
            (b[1] - want).abs() < 0.5,
            "{id}: bar at {}, want {want} (lead {}, end {end})",
            b[1],
            lead[1]
        );
        held += 1;
    }
    held
}

/// Guide fixes #2: the narrow step bar and the wide step columns are placed in the frame that scrolls them.
#[test]
fn step_bars_and_columns_follow_the_scroll_every_frame() {
    for (size, wide) in [(NARROW, false), (WIDE, true)] {
        let f = files(6, 14);
        let g = guide(&f, &[&[0, 1], &[2, 3], &[4, 5]]);
        let last = |s: &str, f: usize| format!("{s}-file-{f}/{:?}", RowItem::End);
        let (l1, l2, l3) = (last("s1", 1), last("s2", 3), last("s3", 5));
        let sections = [("s1", l1.as_str()), ("s2", l2.as_str()), ("s3", l3.as_str())];
        let mut h = open("steps", g, f, Layout::Unified, size);
        let mut held = 0;
        for (i, dy) in [5.0, 9.0, 13.0, 23.0, 37.0, 3.0].iter().cycle().take(80).enumerate() {
            h.scroll("guide-rows", if i < 60 { -dy } else { *dy });
            held += check_steps_frame(&h, &sections, wide);
        }
        assert!(held > 20, "{size:?}: held {held} frames");
    }
}
