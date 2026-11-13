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
    h.click("t/1#src/a.ts:6/close");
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
