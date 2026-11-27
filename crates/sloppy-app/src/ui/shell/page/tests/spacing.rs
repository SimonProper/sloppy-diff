//! ui-spacing (31–35.png): 8 from every panel to the window edge, 16 between panels, equal insets in rounded
//! containers, and the guide's step header as wide as its file cards.

use rune::ElementInfo;

use super::guide_layout::{guide_at, long_guide};
use super::*;
use crate::ui::diff::model::HEADER;
use crate::ui::visual::space::{EDGE, GAP};

fn rect(els: &[ElementInfo], key: &str) -> [f32; 4] {
    els.iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .unwrap_or_else(|| panic!("no {key}"))
        .rect
}

/// The left and right ends of what `key` holds.
fn span(els: &[ElementInfo], key: &str) -> (f32, f32) {
    let path = &els.iter().find(|e| e.key.as_deref() == Some(key)).unwrap().path;
    els.iter()
        .filter(|e| e.path.starts_with(&format!("{path}/")) && !e.exiting && e.rect[2] > 0.0 && e.opacity > 0.0)
        .fold((f32::MAX, 0.0f32), |(l, r), e| {
            (l.min(e.rect[0]), r.max(e.rect[0] + e.rect[2]))
        })
}

#[test]
fn the_guide_keeps_8_from_the_window_and_16_between_panels() {
    for w in [1000.0, 1440.0] {
        let h = guide_at(w, Layout::Unified);
        let els = h.rt.elements();
        let toggle = rect(&els, "theme-toggle");
        assert_eq!(w - toggle[0] - toggle[2], EDGE, "{w}: the title bar");
        assert_eq!(span(&els, "page-mode-bar"), (EDGE, w - EDGE), "{w}: the mode bar");
        let aside = rect(&els, "sidebar/aside");
        assert_eq!(
            (aside[0], 700.0 - aside[1] - aside[3]),
            (EDGE, EDGE),
            "{w}: the sidebar"
        );
        // the toolbar's first control, its View tabs
        let tabs = els.iter().find(|e| e.label.as_deref() == Some("View")).unwrap().rect;
        assert_eq!(tabs[0] - (aside[0] + aside[2]), GAP, "{w}: the sidebar to the toolbar");
        assert_eq!(w - span(&els, "view-toolbar").1, EDGE, "{w}: the toolbar");
        if w == 1000.0 {
            // narrow: the file cards fill the main column
            let card = rect(&els, "s1-file-0/Header");
            assert_eq!(card[0] - (aside[0] + aside[2]), GAP, "the sidebar to the cards");
            assert_eq!(w - card[0] - card[2], EDGE, "the cards");
        }
    }
}

/// 35.png: the pill sits as far from the track's top and bottom as the first option from its side.
#[test]
fn a_segmented_pill_is_inset_equally() {
    let h = guide_at(1440.0, Layout::Unified);
    let els = h.rt.elements();
    let pills: Vec<_> = els
        .iter()
        .filter(|e| {
            e.key
                .as_deref()
                .is_some_and(|k| k.starts_with("seg-") && k.ends_with("/pill"))
        })
        .collect();
    assert!(!pills.is_empty(), "the toolbar's");
    for pill in pills {
        let key = pill.key.as_deref().unwrap();
        let root = pill.path.strip_suffix(&format!("/{key}")).unwrap();
        let track = els.iter().find(|e| e.path == root).unwrap().rect;
        let first = rect(&els, &key.replace("/pill", "/0"));
        let (p, side) = (pill.rect, first[0] - track[0]);
        assert_eq!(p[1] - track[1], side, "{root}: top");
        assert_eq!(track[1] + track[3] - p[1] - p[3], side, "{root}: bottom");
        assert!(side > 0.0);
    }
}

/// 31.png: the step's header card has the file cards' left and width.
#[test]
fn the_step_header_is_as_wide_as_the_file_cards() {
    for layout in [Layout::Unified, Layout::Split] {
        for w in [1000.0, 1440.0] {
            let h = guide_at(w, layout);
            let els = h.rt.elements();
            let card = |key: &str, h: f32| {
                let path = &els.iter().find(|e| e.key.as_deref() == Some(key)).unwrap().path;
                els.iter()
                    .find(|e| e.path.starts_with(&format!("{path}/")) && e.rect[3] == h && e.fill.a > 0.0)
                    .unwrap_or_else(|| panic!("{key}: no card"))
                    .rect
            };
            let (step, file) = (card("step-s1", 40.0), card("s1-file-0/Header", HEADER));
            assert_eq!((step[0], step[2]), (file[0], file[2]), "{layout:?} at {w}");
        }
    }
}

/// The guide's page on its Files view: the file list in the sidebar.
fn files_at(w: f32) -> crate::testing::Headless<AppState> {
    let (files, _) = long_guide();
    let mut s = page(DiffMode::Range, "/?repo=r");
    s.page.diff.payload.selection = Some(selection(Some(("a", "b"))));
    s.page.diff.payload.scope = Some(sloppy_core::types::Scope::worktree());
    s.page.diff.payload.files = files;
    s.page.prefs_read = true;
    let mut h = connected_at(s, (1440.0, 700.0));
    for _ in 0..10 {
        h.frame();
    }
    h
}

/// The track of the segmented control whose pill or first option is under `path`.
fn tracks(els: &[ElementInfo], under: &str) -> Vec<[f32; 4]> {
    els.iter()
        .filter(|e| {
            e.path.starts_with(under)
                && e.key
                    .as_deref()
                    .is_some_and(|k| k.starts_with("seg-") && k.ends_with("/0"))
        })
        .map(|e| {
            let key = e.key.as_deref().unwrap();
            let root = e.path.strip_suffix(&format!("/{key}")).unwrap();
            els.iter().find(|x| x.path == root).unwrap().rect
        })
        .collect()
}

/// 40.png: the list/tree switch ends on the panel's right inset (where the Fold button ends), as the find field does;
/// the find field's text sits on its box's middle.
#[test]
fn the_file_list_switch_sits_on_the_panels_right_inset() {
    let h = files_at(1440.0);
    let els = h.rt.elements();
    // the list fills the panel's width
    let panel = rect(&els, "file-list");
    let right = panel[0] + panel[2] - EDGE;
    let path = &els.iter().find(|e| e.key.as_deref() == Some("file-list")).unwrap().path;
    let switch = tracks(&els, path);
    assert_eq!(switch.len(), 1);
    let input = rect(&els, "file-list/search#field");
    let field = els
        .iter()
        .find(|e| input[1] > e.rect[1] && e.rect[3] == 32.0 && e.path.starts_with(path.as_str()))
        .unwrap()
        .rect;
    for (what, r) in [("switch", switch[0]), ("field", field)] {
        assert_eq!(r[0] + r[2], right, "{what}");
    }
    let mid = |r: [f32; 4]| r[1] + r[3] / 2.0;
    assert!((mid(input) - mid(field)).abs() <= 1.0, "{input:?} in {field:?}");
}

/// 42.png: the View menu's switches share one right edge.
#[test]
fn the_view_menus_switches_share_a_right_edge() {
    let mut h = files_at(1440.0);
    h.click("changes-toolbar/trigger");
    for _ in 0..4 {
        h.frame();
    }
    let els = h.rt.elements();
    let body = rect(&els, "changes-toolbar/body");
    let switches = tracks(&els, "root/changes-toolbar/body");
    // Layout, Width, Long lines, Changes (Keys went: its Vim mode isn't built)
    assert_eq!(switches.len(), 4);
    for s in switches {
        assert_eq!(s[0] + s[2], body[0] + body[2] - 12.0, "{s:?}");
    }
}

fn composer_view(s: &AppState, _: &mut rune::Cx<AppState>) -> rune::El {
    use crate::ui::chat::composer::{Composer, composer};
    use crate::ui::chat::editor::field::{ChatFieldOpts, chat_field};
    let field = chat_field(
        &s.agents.field,
        |s: &mut AppState| &mut s.agents.field,
        ChatFieldOpts {
            key: "c".into(),
            placeholder: "Ask".into(),
            bare: true,
            below: Some(rune::el().key("pill").size(80.0, 24.0)),
            ..ChatFieldOpts::default()
        },
    );
    composer(Composer {
        children: vec![field],
        ..Composer::default()
    })
}

/// 36.png: the send button and the pickers sit one inset from the composer's edges, in one row at its foot; the
/// text a little further in from the sides, which evens out the air its line box has over the capitals.
#[test]
fn the_composer_insets_its_text_and_pills_equally() {
    use crate::ui::chat::composer::{INSET, TEXT_INDENT};
    let mut h = crate::testing::Headless::new(AppState::default(), composer_view, (800.0, 400.0));
    h.frame();
    let els = h.rt.elements();
    let card = rect(&els, "chat/composer/card");
    let text = els
        .iter()
        .find(|e| e.key.as_deref().is_some_and(|k| k.ends_with("#field")))
        .unwrap()
        .rect;
    let (pill, send) = (rect(&els, "pill"), rect(&els, "chat-field/send"));
    assert_eq!(text[0] - card[0], INSET + TEXT_INDENT, "text left");
    assert_eq!(pill[0] - card[0], INSET, "pills left");
    assert_eq!(text[1] - card[1], INSET, "top");
    assert_eq!(card[1] + card[3] - pill[1] - pill[3], INSET, "bottom");
    assert_eq!(card[0] + card[2] - send[0] - send[2], INSET, "send right");
    // with no token count beside it too: the button in the corner, on the pills' line
    assert_eq!(card[1] + card[3] - send[1] - send[3], INSET, "send bottom");
    assert_eq!(send[1], pill[1], "one row");
}

/// The pickers of an agent and its token count, in a composer narrower than them (docked beside a diff).
fn narrow_composer_view(s: &AppState, _: &mut rune::Cx<AppState>) -> rune::El {
    use crate::ui::chat::composer::{Composer, composer};
    use crate::ui::chat::editor::field::{ChatFieldOpts, chat_field};
    let pill = |i: usize, w: f32| rune::el().key(format!("pill/{i}")).size(w, 24.0);
    let pickers = rune::row()
        .gap(6.0)
        .flex_wrap()
        .min_w(0.0)
        .child(pill(0, 110.0))
        .child(pill(1, 260.0))
        .child(pill(2, 110.0));
    let field = chat_field(
        &s.agents.field,
        |s: &mut AppState| &mut s.agents.field,
        ChatFieldOpts {
            key: "c".into(),
            placeholder: "Reply".into(),
            bare: true,
            below: Some(pickers),
            spent: Some("525k tokens · $50.45".into()),
            ..ChatFieldOpts::default()
        },
    );
    composer(Composer {
        children: vec![field],
        ..Composer::default()
    })
}

/// User report: an agent docked beside a diff had its pickers and token count run past the composer's edge, the
/// send button pushed out with them. They wrap now, inside it, and the button stays in the corner.
#[test]
fn a_narrow_composer_wraps_its_pickers_and_keeps_the_send_button() {
    use crate::ui::chat::composer::INSET;
    let mut h = crate::testing::Headless::new(AppState::default(), narrow_composer_view, (480.0, 400.0));
    h.frame();
    h.frame();
    let els = h.rt.elements();
    let card = rect(&els, "chat/composer/card");
    let send = rect(&els, "chat-field/send");
    assert_eq!(
        card[0] + card[2] - send[0] - send[2],
        INSET,
        "send right: {send:?} in {card:?}"
    );
    assert_eq!(card[1] + card[3] - send[1] - send[3], INSET, "send bottom");
    let inside = |r: [f32; 4]| r[0] >= card[0] + INSET - 0.5 && r[0] + r[2] <= send[0] + 0.5;
    for key in ["pill/0", "pill/1", "pill/2", "chat-field/spent"] {
        let r = rect(&els, key);
        assert!(inside(r), "{key} {r:?} left of the button, in {card:?}");
    }
    assert!(rect(&els, "pill/2")[1] > rect(&els, "pill/0")[1], "the pickers wrapped");
}
