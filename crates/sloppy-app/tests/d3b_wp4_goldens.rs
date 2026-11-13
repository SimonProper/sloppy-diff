//! owner: D3b-WP4 — 31 §9 offer position (R41), confirmed against the old FileDiff.svelte `offerAt`.

use sloppy_app::ui::diff::select::offer_place;

// offerAt(lines, under): width = review ? 200 : 116; top = under.bottom + 4 (+ scrollY);
// left = max(box.left + 8, min(under.right - 40, box.right - 24 - width)) (+ scrollX).

#[test]
fn offer_position_golden() {
    // box [100, 900], under {bottom: 300, right: 500}, ask only → top 304, left max(108, min(460, 760)) = 460
    assert_eq!(offer_place(300.0, 500.0, 100.0, 900.0, false), (304.0, 460.0));
}

#[test]
fn offer_position_clamps_to_the_card() {
    // past the right: box.right - 24 - 116 = 760
    assert_eq!(offer_place(300.0, 950.0, 100.0, 900.0, false), (304.0, 760.0));
    // on a PR the popup is 200 wide: 900 - 24 - 200 = 676
    assert_eq!(offer_place(300.0, 950.0, 100.0, 900.0, true), (304.0, 676.0));
    // past the left: box.left + 8
    assert_eq!(offer_place(20.0, 50.0, 100.0, 900.0, true), (24.0, 108.0));
}
