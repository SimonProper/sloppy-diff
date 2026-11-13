//! owner: D1-WP6 — 10 §6.12–6.13 D1-R111..R123, §7.7–7.8: SidebarLayout, ResizeHandle

use sloppy_app::ui::diff::model::CHROME;
use sloppy_app::ui::diff::{Cap, page_column};
use sloppy_app::ui::shell::diff_width;
use sloppy_core::types::Layout;

/// D1-R118: D1's CHROME / COLUMN agree with D3b's R22 chrome and R23 caps.
#[test]
fn d1_r118_diff_width_matches_d3b() {
    for ch in [7.0, 7.5, 7.83] {
        for n in [1u32, 10, 40, 100] {
            let unified = diff_width(Layout::Unified, n, ch);
            assert!(
                (unified - 2.0 - (n as f32 * ch + CHROME)).abs() < 1e-3,
                "unified n={n} ch={ch}"
            );
            let split = diff_width(Layout::Split, n, ch);
            assert!((split - (2.0 * (48.0 + 12.0 + 16.0 + 14.0) + 2.0 + 2.0 * n as f32 * ch)).abs() < 1e-3);
        }
    }
    // COLUMN = the page column's capped width, wherever there is room beyond the cap
    let (_, narrow) = page_column(5000.0, 0.0, 0.0, Cap::Narrow);
    let (_, wide) = page_column(5000.0, 0.0, 0.0, Cap::Wide);
    assert_eq!(diff_width(Layout::Unified, 10_000, 7.5), narrow);
    assert_eq!(diff_width(Layout::Split, 10_000, 7.5), wide);
}
