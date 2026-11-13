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
