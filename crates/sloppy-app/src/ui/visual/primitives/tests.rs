use rune::{Cx, El, col, row, text};

use super::path_text::path_text;
use super::tip::place;
use crate::AppState;
use crate::testing::Headless;
use crate::ui::visual::space::EDGE;
use crate::ui::visual::ty;

const PATH: &str = "web/src/routes/workspace/[workspace_id]/reports/(pages)/config/csv/handler.ts";

/// 45.png's suggestion card: "#1", then the path and its lines, in a card narrower than the path.
fn card(_: &AppState, _: &mut Cx<AppState>) -> El {
    let place = row()
        .gap(8.0)
        .min_w(0.0)
        .shrink()
        .child(path_text(PATH).key("path").font(ty::META))
        .child(text("L12").font(ty::META));
    let card = col()
        .w(240.0)
        .px(12.0)
        .key("card")
        .child(row().gap(8.0).child(text("#1").font(ty::META)).child(place));
    col().child(card)
}

#[test]
fn a_long_path_ends_inside_a_narrow_card() {
    let mut h = Headless::new(AppState::default(), card, (600.0, 200.0));
    h.frame();
    h.frame();
    let els = h.rt.elements();
    let get = |k: &str| els.iter().find(|e| e.key.as_deref() == Some(k)).expect(k);
    let (card, path) = (get("card").rect, get("path"));
    assert!(
        path.rect[0] + path.rect[2] <= card[0] + card[2] - 12.0 + 0.5,
        "{:?} in {card:?}",
        path.rect
    );
    // cut from the start (its whole-path tooltip shows only when cut), with room for "…handler.ts"
    assert_eq!(path.help.as_deref(), Some(PATH));
    assert!(
        path.rect[2] >= rune::text::advance("…handler.ts", ty::META),
        "{:?}",
        path.rect
    );
}

#[test]
fn a_tip_stays_edge_inside_the_window() {
    let win = (800.0, 600.0);
    // centred under its control where there's room
    assert_eq!(place([300.0, 100.0, 100.0, 20.0], (60.0, 20.0), win), (320.0, 126.0));
    // at the right edge: pulled in to EDGE
    assert_eq!(
        place([760.0, 100.0, 40.0, 20.0], (200.0, 20.0), win),
        (800.0 - 200.0 - EDGE, 126.0)
    );
    // at the left edge, and above a control at the bottom
    assert_eq!(place([0.0, 570.0, 20.0, 20.0], (200.0, 20.0), win), (EDGE, 544.0));
}

/// A 300 pt page that scrolls, an `auto_grow` field capped at 100 pt at its top, then 1000 pt more.
fn grow_page(field: &str) -> El {
    let input = rune::text_input(&rune::TextEdit::new(field), ty::UI).key("f").w_full();
    col()
        .key("page")
        .h(300.0)
        .w_full()
        .scroll(rune::ScrollSpec { stick_bottom: false })
        .child(
            col()
                .child(super::auto_grow("f", input, 20.0, 100.0))
                .child(col().key("below").h(1000.0).w_full()),
        )
}

fn short_field(_: &AppState, _: &mut Cx<AppState>) -> El {
    grow_page("one line")
}

fn long_field(_: &AppState, _: &mut Cx<AppState>) -> El {
    grow_page(&"a line\n".repeat(40))
}

fn y(h: &Headless<AppState>, k: &str) -> f32 {
    h.rt.elements()
        .iter()
        .find(|e| e.key.as_deref() == Some(k))
        .expect(k)
        .rect[1]
}

#[test]
fn the_wheel_over_a_short_auto_grow_field_scrolls_the_page() {
    let mut h = Headless::new(AppState::default(), short_field, (400.0, 300.0));
    h.frame();
    h.frame();
    let before = y(&h, "below");
    h.scroll("f", -80.0);
    h.frame();
    assert!(
        y(&h, "below") < before - 40.0,
        "the page didn't scroll: {before} → {}",
        y(&h, "below")
    );
}

#[test]
fn the_wheel_over_a_long_auto_grow_field_scrolls_the_field() {
    let mut h = Headless::new(AppState::default(), long_field, (400.0, 300.0));
    h.frame();
    h.frame();
    let (field, below) = (y(&h, "f"), y(&h, "below"));
    assert!(
        below <= 100.0 + 0.5,
        "the field isn't capped: what's below it starts at {below}"
    );
    // the field's centre is below its cap: the wheel goes inside the cap
    h.rt.wheel(200.0, 50.0, -80.0);
    h.frame();
    assert!(
        y(&h, "f") < field - 40.0,
        "the field didn't scroll: {field} → {}",
        y(&h, "f")
    );
    assert_eq!(y(&h, "below"), below, "the page scrolled under a field that scrolls");
}

fn typed_field(s: &AppState, _: &mut Cx<AppState>) -> El {
    let input = rune::text_input(&s.agents.query, ty::UI)
        .key("f")
        .w_full()
        .on_edit(|s: &mut AppState| &mut s.agents.query);
    col().w_full().child(super::auto_grow("f", input, 20.0, 100.0))
}

#[test]
fn typing_past_an_auto_grow_cap_keeps_the_caret_in_view() {
    let mut h = Headless::new(AppState::default(), typed_field, (400.0, 300.0));
    h.frame();
    h.click("f");
    for _ in 0..12 {
        h.type_text("line");
        h.key("shift+enter");
    }
    h.type_text("last");
    h.settle();
    let f =
        h.rt.elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("f"))
            .expect("f")
            .rect;
    assert!(f[3] > 150.0, "the field didn't grow past its cap: {f:?}");
    // the last line, with the caret, is inside the 100 pt box
    let last = f[1] + f[3];
    assert!(
        last - 20.0 >= 0.0 && last <= 100.0 + 0.5,
        "the caret's line is out of view: {f:?}"
    );
}
