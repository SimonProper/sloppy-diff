use rune::Cx;
use sloppy_core::types::{DiffLine, LineKind};

use super::*;
use crate::testing::Headless;

fn files() -> Arc<Vec<DiffFile>> {
    let lines = (1..=9)
        .map(|n| DiffLine {
            kind: if n == 6 { LineKind::Add } else { LineKind::Ctx },
            text: format!("code {n}"),
            old: (n != 6).then_some(n),
            new: Some(n),
            no_newline: false,
            tokens: Vec::new(),
            spans: None,
            reformatted: false,
        })
        .collect();
    let mut f = whole_as_diff(
        "src/a.ts",
        &WholeFile {
            text: Vec::new(),
            tokens: Vec::new(),
        },
    );
    f.hunks[0].lines = lines;
    Arc::new(vec![f])
}

fn view(s: &AppState, _: &mut Cx<AppState>) -> El {
    let r = AnswerRefs::new(s, "t/1".into(), None, files());
    col().w_full().child(answer_with_refs(
        "See src/a.ts:6 here.\n\nThen more.",
        &r,
        MarkdownOpts::default(),
    ))
}

fn drawing_view(s: &AppState, _: &mut Cx<AppState>) -> El {
    let r = AnswerRefs::new(s, "t/2".into(), None, files());
    let md = "Before.\n\n```svg\n<svg viewBox=\"0 0 200 100\"><desc data-step=\"1\">first</desc>\
<desc data-step=\"2\">second</desc><g data-step=\"1\" data-ref=\"src/a.ts:6\"><rect x=\"24\" y=\"24\" \
width=\"64\" height=\"32\"/></g><g data-step=\"2\"><rect x=\"112\" y=\"24\" width=\"64\" height=\"32\"/>\
</g></svg>\n```\n\nAfter.";
    let answer = answer_with_refs(md, &r, MarkdownOpts::default());
    col()
        .w_full()
        .child(answer)
        .children(crate::ui::chat::diagram_view::take_dialogs())
}

fn keyed(h: &Headless<AppState>, end: &str) -> String {
    let tree = h.tree();
    let found = tree["elements"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["key"].as_str())
        .find(|k| k.ends_with(end));
    found.unwrap_or_else(|| panic!("no key ending {end}")).to_string()
}

// 35eaee8: an answer's drawing stepped through; a part's ref opens its lines under the drawing
#[test]
fn a_drawing_steps_through_and_its_parts_open_their_lines_under_it() {
    let mut h = Headless::new(AppState::default(), drawing_view, (600.0, 800.0));
    h.settle();
    assert!(h.find_text("first").is_some());
    assert!(h.find_text("```").is_none());
    h.click(&keyed(&h, "/next"));
    h.settle();
    assert_eq!(h.state().threads.refs.diagrams.values().next().map(|s| s.at), Some(2));
    assert!(h.find_text("second").is_some());
    h.state_mut().threads.refs.open.insert("t/2#src/a.ts:6".into());
    h.rt.update(|s: &mut AppState, _| s.vim_keys = !s.vim_keys);
    h.settle();
    let y = |t: &str| h.find_text(t).unwrap()["rect"][1].as_f64().unwrap();
    assert!(y("second") < y("code 6") && y("code 6") < y("After."));
    h.click(&keyed(&h, "/expand"));
    h.settle();
    assert!(h.state().threads.refs.enlarged.is_some());
    assert!(
        h.tree()["elements"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["key"].as_str().is_some_and(|k| k.ends_with("/dialog")))
    );
}

#[test]
fn an_open_ref_shows_its_lines_under_its_paragraph_and_folds_back() {
    let mut h = Headless::new(AppState::default(), view, (600.0, 600.0));
    h.settle();
    assert!(h.find_text("a.ts · line 6").is_some());
    assert!(h.find_text("code 6").is_none());
    h.state_mut().threads.refs.open.insert("t/1#src/a.ts:6".into());
    h.rt.update(|s: &mut AppState, _| s.vim_keys = !s.vim_keys);
    h.settle();
    // its lines with three around them, under the paragraph and before the next
    for n in 3..=9 {
        assert!(h.find_text(&format!("code {n}")).is_some(), "code {n}");
    }
    assert!(h.find_text("code 2").is_none());
    let y = |t: &str| h.find_text(t).unwrap()["rect"][1].as_f64().unwrap();
    assert!(y("See") < y("code 6") && y("code 6") < y("Then more."));
    h.click("t/1#src/a.ts:6/head");
    h.settle();
    assert!(h.state().threads.refs.open.is_empty());
}

#[test]
fn a_ref_opens_after_its_paragraph_or_its_list_item() {
    let md = "One a.ts:1 here.\n\n- first b.ts:2\n- second\n\nlast";
    let b = blocks(md);
    let of = |needle: &str| {
        let at = md.find(needle).unwrap();
        let r = b.iter().find(|r| r.contains(&at)).unwrap();
        md[r.clone()].trim_end().to_string()
    };
    assert_eq!(of("a.ts"), "One a.ts:1 here.");
    assert_eq!(of("b.ts"), "- first b.ts:2");
    assert_eq!(of("second"), "- second");
    assert_eq!(of("last"), "last");
}

fn bar_view(s: &AppState, _: &mut Cx<AppState>) -> El {
    let r = AnswerRefs::new(s, "t/3".into(), None, files());
    // long enough to wrap: the header keeps its place and its height around it
    let long = "The value is checked before it is clamped, which is the whole of the change here. ".repeat(4);
    let md = format!("{long}\n\n`src/a.ts:6`\n\n- src/a.ts:2-3\n\nThen more.");
    col().w_full().child(answer_with_refs(&md, &r, MarkdownOpts::default()))
}

#[test]
fn a_ref_on_a_line_of_its_own_is_the_header_of_its_lines_and_opens_in_place() {
    let mut h = Headless::new(AppState::default(), bar_view, (600.0, 900.0));
    h.settle();
    let rect = |h: &Headless<AppState>, k: &str| {
        let e = h.find_key(k).unwrap_or_else(|| panic!("no {k}"));
        [0, 1, 2, 3].map(|i| e["rect"][i].as_f64().unwrap() as f32)
    };
    let y = |h: &Headless<AppState>, t: &str| h.find_text(t).unwrap()["rect"][1].as_f64().unwrap() as f32;
    // a header as wide as the answer for each, the bullet's too, no chip nor bullet left of them
    let (a, b) = (rect(&h, "t/3#src/a.ts:6/card"), rect(&h, "t/3#src/a.ts:2-3/card"));
    assert_eq!((a[2], a[3], b[2], b[3]), (600.0, 30.0, 600.0, 30.0));
    assert!(y(&h, "The value") < a[1] && a[1] < b[1] && b[1] < y(&h, "Then more."));
    assert!(h.find_text("▸ a.ts").is_none() && h.find_text("code 6").is_none());
    h.click("t/3#src/a.ts:6/head");
    // the card eases open
    (0..40).for_each(|_| h.frame());
    // open where it was, its lines under its header and the rest moved down
    let open = rect(&h, "t/3#src/a.ts:6/card");
    assert_eq!((open[0], open[1], open[2]), (a[0], a[1], a[2]));
    assert!(open[3] > 100.0 && y(&h, "code 6") > open[1] && y(&h, "code 6") < open[1] + open[3]);
    assert!(rect(&h, "t/3#src/a.ts:2-3/card")[1] >= open[1] + open[3]);
    h.click("t/3#src/a.ts:6/head");
    (0..40).for_each(|_| h.frame());
    assert!(h.state().threads.refs.open.is_empty() && h.find_text("code 6").is_none());
    assert_eq!(rect(&h, "t/3#src/a.ts:6/card"), a);
}
