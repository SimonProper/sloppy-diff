//! owner: D2-WP3 — 20 §7.1–7.6: primitives

pub mod bone;
pub mod button;
pub mod change_bar;
pub mod file_icon;
pub mod logo;
pub mod path_text;
pub mod pill_select;
pub mod popover;
pub mod segmented;
pub mod spinner;
pub mod status_badge;
pub mod step_chip;
pub mod tip;
pub mod tool_text;

use rune::{Color, El, el, row};

use super::current::t;
use super::icons::{Icon, icon};
use super::theme::{Depth, Radius, Shadow, alpha};

/// The app's search field (the Files panel's, the PR list's): a round 32 px box, a search icon, then `input` (a
/// single-line `text_input` without a height of its own, so the row centres its line).
pub fn search_field(focused: bool, input: El) -> El {
    let t = t();
    row()
        .h(32.0)
        .items_center()
        .gap(8.0)
        .px(8.0)
        .radius(t.radius(Radius::Full))
        .border(1.0, if focused { t.muted } else { t.line })
        .fill(t.canvas)
        .child(icon(Icon::Search, 12.0, t.faint))
        .child(input.grow(1.0).min_w(0.0))
}

/// `el` with the theme's `depth` shadows (`shadow-float`, `-raised`, …): every one, outer and
/// inset (SP-VIS R14: more than four draw).
pub fn depth(el: El, depth: Depth) -> El {
    shadows(el, t().shadow(depth))
}

/// `el` with these box-shadows, in CSS order.
pub fn shadows(el: El, list: &[Shadow]) -> El {
    list.iter().fold(el, |el, s| {
        el.box_shadow(rune::Shadow {
            x: s.x,
            y: s.y,
            blur: s.blur,
            // an inset spread ≥ 100vmax paints the whole box (20 §5.1 `fill`)
            spread: if s.fill { 1.0e4 } else { s.spread },
            color: s.color,
            inset: s.inset,
        })
    })
}

/// A modal over the page, raised (below the popover layer): a black/25 backdrop `{key}/backdrop`, blurred by
/// `blur` points (0: none), and `dialog` over it, both pinned to the window: siblings to put in the page together.
/// Each enters and leaves on its own fade, at once. Not one layer around both: Rune draws a fading element with
/// children as one isolated layer, and a backdrop blur inside one blurs only what that layer has drawn (nothing),
/// so the blur showed only once the open fade had landed, about a second after the dim, and went first on close.
pub fn modal_layer(key: &str, blur: f32, dialog: El) -> [El; 2] {
    let pinned = |e: El| e.pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).raise();
    let backdrop = el()
        .key(format!("{key}/backdrop"))
        .fill(alpha(Color::BLACK, 25.0))
        .backdrop_blur(blur)
        .a11y_hidden();
    [pinned(backdrop), pinned(dialog)]
}

#[cfg(test)]
mod tests;
