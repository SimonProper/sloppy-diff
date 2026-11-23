//! owner: D4-WP7b — 40 §7.5 GuideView chrome, one Headless test per state.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use rune::{Cx, El, KeyEvent, Tx, WheelEvent, col};
use serde_json::Value;
use sloppy_app::AppState;
use sloppy_app::testing::Headless;
use sloppy_app::ui::guide::view::GuideViewState;
use sloppy_app::ui::guide::{GuideViewProps, guide_view};
use sloppy_core::prefs::Prefs;
use sloppy_core::types::{DiffFile, Guide, Layout};

const DIFF: &str = "diff --git a/src/a.ts b/src/a.ts\n--- a/src/a.ts\n+++ b/src/a.ts\n@@ -1 +1 @@\n-one\n+uno\n@@ -10 +10 @@\n-two\n+dos\ndiff --git a/src/b.ts b/src/b.ts\n--- a/src/b.ts\n+++ b/src/b.ts\n@@ -1 +1,2 @@\n-three\n+tres\n+cuatro\n";

struct Fix {
    guide: Guide,
    files: Arc<Vec<DiffFile>>,
    regenerated: Rc<RefCell<u32>>,
}

thread_local! {
    static FIX: RefCell<Option<Fix>> = const { RefCell::new(None) };
}

fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    s.actions.begin_frame();
    FIX.with(|f| {
        let f = f.borrow();
        let f = f.as_ref().unwrap();
        let regenerated = f.regenerated.clone();
        col().key("root").w_full().h_full().child(guide_view(
            s,
            cx,
            GuideViewProps {
                guide: &f.guide,
                files: f.files.clone(),
                sticky_top: 136.0,
                panel_top: 92.0,
                toolbar: None,
                layout: Layout::Unified,
                virtualize: false,
                threads: Some(&s.threads),
                review: &[],
                on_regenerate: Rc::new(move |_, _| *regenerated.borrow_mut() += 1),
                panel: None,
                panel_width: |s| &mut s.agents.panel_width, // any Option<f32> lens: no panel here
                on_panel_close: Rc::new(|_, _| {}),
            },
        ))
    })
}

fn temp_prefs(name: &str) -> &'static Prefs {
    let dir = std::env::temp_dir().join(format!("d4-wp7b-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Box::leak(Box::new(Prefs::open(dir.join("prefs.json"))))
}

fn files() -> Vec<DiffFile> {
    sloppy_diff::parse_diff(DIFF)
}

/// An old-app guide file (no provider, `summaryHtml`/`html` kept), hunks `H0..H2` replaced by the diff's ids.
fn old_guide(files: &[DiffFile]) -> Guide {
    let ids: Vec<&str> = files
        .iter()
        .flat_map(|f| f.hunks.iter().map(|h| h.id.as_str()))
        .collect();
    let json = r#"{
	"version": 1,
	"repo": "/r",
	"start": "aaaa",
	"stop": "bbbb",
	"createdAt": "2026-01-01T00:00:00.000Z",
	"model": "opus",
	"title": "Spanish numbers",
	"summary": "The change translates the numbers and adds a **fourth** one.",
	"summaryHtml": "<p>The change translates the numbers.</p>",
	"sections": [
		{
			"title": "Tidy the second file",
			"kind": "chore",
			"rationale": "Only words change here.",
			"commits": [],
			"hunks": ["H2"],
			"notes": [],
			"id": "s1",
			"html": "<p>Only words change here.</p>"
		},
		{
			"title": "Translate the first file",
			"kind": "core",
			"rationale": "The first hunk of `a.ts` moves to *Spanish*.",
			"commits": ["bbbb123"],
			"hunks": ["H0"],
			"notes": [{"hunk": "H0", "text": "uno, not one"}],
			"id": "s2",
			"html": "<p>Both hunks</p>"
		},
		{
			"title": "Finish the first file",
			"kind": "supporting",
			"rationale": "Its second hunk.",
			"commits": [],
			"hunks": ["H1"],
			"notes": [],
			"id": "s3"
		}
	]
}"#
    .replace("H0", ids[0])
    .replace("H1", ids[1])
    .replace("H2", ids[2]);
    let g: Guide = serde_json::from_str(&json).unwrap();
    sloppy_ai::prepare_guide(g, files)
}

fn headless(name: &str, guide: Guide, files: Vec<DiffFile>, size: (f32, f32)) -> (Headless<AppState>, &'static Prefs) {
    let prefs = temp_prefs(name);
    FIX.with(|f| {
        *f.borrow_mut() = Some(Fix {
            guide,
            files: Arc::new(files),
            regenerated: Rc::default(),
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
    // the window's key routing (D1), which hears keys whatever has focus
    h.rt.on_key = Some(sloppy_app::actions::dispatch);
    for _ in 0..4 {
        h.frame();
    }
    (h, prefs)
}

fn texts(h: &Headless<AppState>) -> Vec<String> {
    h.tree()["elements"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["text"].as_str().map(str::to_owned))
        .collect()
}

fn y(h: &Headless<AppState>, key: &str) -> f32 {
    let e = h.find_key(key).unwrap_or_else(|| panic!("no element keyed {key:?}"));
    e["rect"][1].as_f64().unwrap() as f32
}

fn labelled(h: &Headless<AppState>, label: &str) -> bool {
    h.tree()["elements"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["label"] == label)
}

fn label(h: &Headless<AppState>, key: &str) -> String {
    let e: Value = h.find_key(key).unwrap_or_else(|| panic!("no element keyed {key:?}"));
    e["label"].as_str().unwrap_or_default().to_owned()
}

const WIDE: (f32, f32) = (3000.0, 900.0);
const NARROW: (f32, f32) = (1100.0, 350.0);
/// room for the full 960 diff column and the step column (`Ctx::wide`)
const TWO_COL: (f32, f32) = (3000.0, 900.0);

#[test]
fn empty_guide() {
    let files = files();
    let mut g = old_guide(&files);
    g.sections.clear();
    let (h, _) = headless("empty", g, files, WIDE);
    let all = texts(&h);
    assert!(
        all.iter()
            .any(|t| t.starts_with("0 sections · opus · ") && t.ends_with(" ago")),
        "{all:?}"
    );
    assert!(h.find_text("0/0").is_some());
    assert!(h.find_text("Spanish numbers").is_some());
    assert!(h.find_text("to move between sections.").is_some());
    assert!(h.find_text("CORE").is_none());
    assert!(h.find_key("step-s1").is_none());
}

#[test]
fn files_not_loaded_yet() {
    let files = files();
    let g = old_guide(&files);
    // the guide is there before the diff is: sections show without stats or file rows
    let (h, _) = headless("loading", g, vec![], WIDE);
    assert!(h.find_text("3 sections · opus").is_some());
    assert!(texts(&h).iter().filter(|t| *t == "+0").count() >= 3);
    assert!(h.find_text("−0").is_some());
    assert!(h.find_key("guide/file/s2/file-0").is_none());
}

#[test]
fn sections_in_reading_order() {
    let files = files();
    let (h, _) = headless("order", old_guide(&files), files, WIDE);
    // kinds core, supporting, chores, whatever order the guide wrote them in
    assert!(y(&h, "guide/kind/core") < y(&h, "guide/kind/supporting"));
    assert!(y(&h, "guide/kind/supporting") < y(&h, "guide/kind/chore"));
    assert_eq!(h.find_key("guide/kind/core").unwrap()["text"], "CORE");
    assert_eq!(h.find_key("guide/kind/chore").unwrap()["text"], "CHORES");
    // numbered in that order, in the sidebar and in the main column
    assert_eq!(label(&h, "guide/check/s2"), "Mark reviewed: Translate the first file");
    assert!(y(&h, "guide/step/s2") < y(&h, "guide/step/s3"));
    assert!(y(&h, "guide/step/s3") < y(&h, "guide/step/s1"));
    assert!(y(&h, "step-s2") < y(&h, "step-s3"));
    assert!(y(&h, "step-s3") < y(&h, "step-s1"));
    assert!(h.find_text("01 / 03").is_some());
    assert!(h.find_text("03 / 03").is_some());
    // stats: s1 holds b.ts (+2 −1)
    assert!(h.find_text("−1").is_some());
    // a.ts is split over s2 and s3: each file row shows 1 of its 2 hunks, and a chip to the other step
    assert!(h.find_key("guide/file/s3/file-0").is_some());
    assert!(h.find_text("1/2").is_some());
    assert!(labelled(&h, "Also in step 1: Translate the first file"));
    assert!(labelled(&h, "Also in step 2: Finish the first file"));
}

#[test]
fn summary_and_rationale_are_markdown() {
    let files = files();
    let (h, _) = headless("markdown", old_guide(&files), files, WIDE);
    let all = texts(&h).join("\n");
    assert!(all.contains("fourth"), "{all}");
    assert!(!all.contains("**fourth**"), "{all}");
    assert!(!all.contains("<p>"), "the old html is never shown: {all}");
    assert!(all.contains("Spanish"));
    assert!(!all.contains("*Spanish*"));
    assert!(h.find_text("from").is_some());
    assert!(h.find_text("bbbb123").is_some());
}

#[test]
fn reviewing_marks_files_and_moves_progress() {
    let files = files();
    let g = old_guide(&files);
    let key = format!("sloppy-code:reviewed:/r:aaaa..bbbb:{}", g.created_at);
    let ids: Vec<String> = files[0].hunks.iter().map(|h| h.id.clone()).collect();
    let (mut h, prefs) = headless("review", g, files, WIDE);
    assert!(h.find_text("0/3").is_some());
    h.click("guide/check/s2");
    let marks: Vec<String> = prefs.get(&key).unwrap();
    assert_eq!(marks, [format!("s2/file-0 {}", ids[0])]);
    assert!(h.find_text("1/3").is_some());
    assert_eq!(
        label(&h, "guide/check/s2"),
        "Mark as not reviewed: Translate the first file"
    );
    assert!(h.find_text("Reviewed").is_some());
    // the file row's own check takes it back
    h.click("guide/file-check/s2/file-0");
    assert_eq!(prefs.get::<Vec<String>>(&key).unwrap(), Vec::<String>::new());
    assert!(h.find_text("0/3").is_some());
}

#[test]
fn legacy_step_mark_spreads_to_files() {
    let files = files();
    let g = old_guide(&files);
    let key = format!("sloppy-code:reviewed:/r:aaaa..bbbb:{}", g.created_at);
    let ids: Vec<String> = files[0].hunks.iter().map(|h| h.id.clone()).collect();
    let (mut h, prefs) = headless("legacy", g, files, WIDE);
    prefs.set(&key, &[format!("s2 {}", ids[0])]);
    h.updates().update(|_, _| {}); // a commit, so the view reads the pref again
    h.frame();
    assert!(h.find_text("1/3").is_some());
    h.click("guide/file-check/s2/file-0");
    // the step mark became file marks, then the file's mark went
    assert_eq!(prefs.get::<Vec<String>>(&key).unwrap(), Vec::<String>::new());
    assert!(h.find_text("0/3").is_some());
}

#[test]
fn an_updated_guide_keeps_the_marks_of_what_didnt_change() {
    let files = files();
    let old = old_guide(&files);
    let key = format!("sloppy-code:reviewed:{}", old.marks_key());
    let ids: Vec<String> = files[0].hunks.iter().map(|h| h.id.clone()).collect();
    // the update: written later for a later range, its steps under the ids they had
    let new = Guide {
        version: 2,
        stop: "cccc".into(),
        created_at: "2026-02-02T00:00:00.000Z".into(),
        review_key: Some(old.marks_key()),
        ..old
    };
    let (mut h, prefs) = headless("updated", new, files, WIDE);
    // read on the old guide: a.ts in s2 as it still is, b.ts in s1 with a hunk the push changed
    prefs.set(&key, &[format!("s2/file-0 {}", ids[0]), "s1/file-1 hgone".to_string()]);
    h.updates().update(|_, _| {});
    h.frame();
    assert!(h.find_text("1/3").is_some());
    assert_eq!(
        label(&h, "guide/check/s2"),
        "Mark as not reviewed: Translate the first file"
    );
    assert!(label(&h, "guide/check/s1").starts_with("Mark reviewed: "));
    // and a mark made on the update lands beside them
    h.click("guide/check/s1");
    assert_eq!(prefs.get::<Vec<String>>(&key).unwrap().len(), 3);
}

#[test]
fn selected_section_follows_the_scroll() {
    let files = files();
    let (mut h, _) = headless("reading", old_guide(&files), files, (1600.0, 400.0));
    assert_eq!(h.state().guide.view.reading.as_deref(), Some("s2"));
    assert!(h.find_key("guide/here/s2").is_some());
    h.scroll("guide-rows", -3000.0);
    for _ in 0..60 {
        h.frame();
    }
    let reading = h.state().guide.view.reading.clone().unwrap();
    assert_ne!(reading, "s2");
    assert!(y(&h, &format!("step-{reading}")) <= 28.0);
    assert!(h.find_key(&format!("guide/here/{reading}")).is_some());
    assert!(h.find_key("guide/here/s2").is_none());
}

#[test]
fn j_and_k_step_through_sections() {
    let files = files();
    let (mut h, _) = headless("jk", old_guide(&files), files, NARROW);
    let before = y(&h, "step-s2");
    h.key("j");
    for _ in 0..60 {
        h.frame();
    }
    let after = y(&h, "step-s2");
    assert!(
        after < before - 50.0,
        "j moves to the first section: {before} -> {after}"
    );
    h.key("j");
    for _ in 0..60 {
        h.frame();
    }
    let s3 = y(&h, "step-s3");
    assert!(
        (s3 - after).abs() < 2.0,
        "j lands the next step where the first did: {s3} vs {after}"
    );
    h.key("k");
    for _ in 0..60 {
        h.frame();
    }
    assert!((y(&h, "step-s2") - after).abs() < 2.0, "k goes back");
    // modifiers and typing leave j alone
    let at = y(&h, "step-s2");
    h.key("cmd+j");
    // under a dialog's layer
    drop(h.state().actions.push_layer());
    h.key("j");
    for _ in 0..30 {
        h.frame();
    }
    assert!((y(&h, "step-s2") - at).abs() < 1.0);
}

#[test]
fn escape_closes_an_open_description() {
    let files = files();
    let (mut h, _) = headless("esc", old_guide(&files), files, NARROW);
    h.state_mut().guide.view.described = Some("s2".into());
    let mut tx = Tx::default();
    let esc = KeyEvent {
        key: rune::Key::Escape,
        mods: rune::Mods::default(),
    };
    assert!(sloppy_app::actions::dispatch(h.state_mut(), &esc, &mut tx));
    assert_eq!(h.state().guide.view.described, None);
    // nothing open: Escape is not ours
    assert!(!sloppy_app::actions::dispatch(h.state_mut(), &esc, &mut tx));
    // a press outside the card closes it too
    h.state_mut().guide.view.described = Some("s2".into());
    assert!(sloppy_app::ui::guide::view::close_description(h.state_mut()));
    assert_eq!(h.state().guide.view.described, None);
}

#[test]
fn old_app_guide_file_renders() {
    let files = files();
    let g = old_guide(&files);
    assert_eq!(g.provider, None);
    let (h, _) = headless("old", g, files, NARROW);
    assert!(h.find_text("Spanish numbers").is_some());
    assert!(h.find_text("Translate the first file").is_some());
    // narrow: the sidebar lists each step's files, a.ts in s2
    assert!(h.find_key("guide/file/s2/file-0").is_some());
    assert!(h.find_text("a.ts").is_some());
}

#[test]
fn earlier_guide_offers_regenerate() {
    let files = files();
    let mut g = old_guide(&files);
    g.earlier = true;
    g.changed = 2;
    g.sections[1].changed = true;
    let (mut h, _) = headless("earlier", g, files, WIDE);
    assert!(h.find_text("Written for an earlier version of this change.").is_some());
    assert!(
        h.find_text(" 2 steps have changed since, their descriptions may be out of date.")
            .is_some()
    );
    assert!(h.find_text("· changed").is_some());
    h.click("guide/regenerate");
    assert_eq!(FIX.with(|f| *f.borrow().as_ref().unwrap().regenerated.borrow()), 1);
}

#[test]
fn description_opens_from_the_step_bar_once_scrolled_away() {
    let files = files();
    let (mut h, _) = headless("described", old_guide(&files), files, NARROW);
    assert!(h.find_key("guide/info/s2").is_none());
    h.key("j");
    for _ in 0..60 {
        h.frame();
    }
    // the description goes up under the bar
    h.scroll("guide-rows", -55.0);
    for _ in 0..30 {
        h.frame();
    }
    assert!(h.state().guide.view.past.contains("s2"));
    assert_eq!(
        label(&h, "guide/info/s2"),
        "Show the description of Translate the first file"
    );
    h.click("guide/info/s2");
    assert_eq!(h.state().guide.view.described.as_deref(), Some("s2"));
    assert!(h.find_key("s2-described").is_some());
    h.click("guide/info/s2");
    assert_eq!(h.state().guide.view.described, None);
    // back in view, its ⓘ goes
    h.scroll("guide-rows", 400.0);
    for _ in 0..30 {
        h.frame();
    }
    assert!(!h.state().guide.view.past.contains("s2"));
}

#[test]
fn rail_when_the_sidebar_folds() {
    let files = files();
    let (mut h, _) = headless("rail", old_guide(&files), files, (700.0, 400.0));
    assert_eq!(h.find_key("guide/rail/progress").unwrap()["text"], "0/3");
    assert_eq!(label(&h, "guide/rail/s3"), "Finish the first file");
    assert!(y(&h, "guide/rail/kind/core") < y(&h, "guide/rail/s2"));
    assert!(y(&h, "guide/rail/s2") < y(&h, "guide/rail/kind/supporting"));
    // the last step can't reach the top: at the page's end, the one jumped to is current
    h.click("guide/rail/s1");
    for _ in 0..10 {
        h.frame();
    }
    assert_eq!(h.state().guide.view.reading.as_deref(), Some("s1"));
}

/// User report 11: a line wider than the diff column shows only inside its card (the `guide-rows` viewport is the
/// diffs' column while it scrolls sideways), narrow and wide (never in the step column's track), scrolled or not.
#[test]
fn long_lines_show_only_inside_the_card() {
    let long = format!("+{}\n", "x".repeat(400));
    let files = sloppy_diff::parse_diff(&DIFF.replacen("+uno\n", &long, 1));
    let id = files[0].id.clone();
    for size in [NARROW, WIDE, TWO_COL] {
        let (mut h, _) = headless("long", old_guide(&files), files.clone(), size);
        let mut still = None;
        for scrolled in [false, true] {
            if scrolled {
                h.rt.update(|_, tx| tx.scroll_to_x("guide-rows", 300.0));
                for _ in 0..5 {
                    h.frame();
                }
            }
            let tree = h.tree();
            let els = tree["elements"].as_array().unwrap();
            let r = |e: &Value| [0, 1, 2, 3].map(|i| e["rect"][i].as_f64().unwrap_or(f64::NAN) as f32);
            let port = r(els.iter().find(|e| e["key"] == "guide-rows").unwrap());
            // the long line's card: its header row in the list
            let card = r(els
                .iter()
                .find(|e| {
                    let k = e["key"].as_str().unwrap_or("");
                    k.contains(&id) && k.ends_with("/Header") && e["path"].as_str().unwrap().contains("/guide-rows/")
                })
                .unwrap());
            // the card holds still while its rows scroll sideways (not pinned to the step column's track)
            assert_eq!(*still.get_or_insert(card), card, "{size:?}: the card moved");
            let mut out = Vec::new();
            for e in els {
                let p = e["path"].as_str().unwrap_or("");
                if !(p.contains("/Line {") || p.contains("/HunkTop {"))
                    || !p.contains("/guide-rows/")
                    || !p.contains(&id)
                {
                    continue;
                }
                let x = r(e);
                let (l, rt) = (x[0].max(port[0]), (x[0] + x[2]).min(port[0] + port[2]));
                if rt > l && (l < card[0] - 0.5 || rt > card[0] + card[2] + 0.5) {
                    out.push(format!("{p} shows {l}..{rt}, card {}..{}", card[0], card[0] + card[2]));
                }
            }
            assert_eq!(out, Vec::<String>::new(), "{size:?} scrolled {scrolled}");
        }
        // diff-clip 2: the wheel left of the viewport (the margin, or wide the gap before the diffs) scrolls it
        let y = |h: &Headless<AppState>| {
            let card = h.rt.elements().into_iter().find(|e| {
                e.key
                    .as_deref()
                    .is_some_and(|k| k.contains(&id) && k.ends_with("/Header"))
                    && e.path.contains("/guide-rows/")
            });
            card.map(|e| e.rect[1]).unwrap()
        };
        let port =
            h.rt.elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some("guide-rows"))
                .unwrap()
                .rect;
        let (x, at) = (port[0] - 20.0, port[1] + 40.0);
        let before = y(&h);
        h.rt.wheel_event(WheelEvent::new(0.0, -30.0).at(x, at));
        for _ in 0..3 {
            h.frame();
        }
        assert_eq!(y(&h), before - 30.0, "{size:?}: the wheel beside the viewport");
    }
}

/// guide-wide: the layout depends on the window width alone, never on the guide's longest line.
#[test]
fn wide_depends_on_the_window_only() {
    let long = format!("+{}\n", "x".repeat(400));
    let short = sloppy_diff::parse_diff(DIFF);
    let longer = sloppy_diff::parse_diff(&DIFF.replacen("+uno\n", &long, 1));
    // side by side: the gap before a step is 96 beside the step column, 64 stacked
    let side = |files: &[DiffFile], w: f32| {
        let (h, _) = headless("wide-only", old_guide(files), files.to_vec(), (w, 900.0));
        h.rt.elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("gap-s2"))
            .unwrap()
            .rect[3]
            == 96.0
    };
    let widths: Vec<f32> = (0..15).map(|i| 1500.0 + 50.0 * i as f32).collect();
    let a: Vec<bool> = widths.iter().map(|&w| side(&short, w)).collect();
    let b: Vec<bool> = widths.iter().map(|&w| side(&longer, w)).collect();
    assert_eq!(a, b);
    assert!(!a[0] && a[a.len() - 1], "{a:?}");
    assert!(a.windows(2).all(|p| p[0] <= p[1]), "{a:?}");
}
