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

use std::cell::RefCell;
use std::collections::HashSet;

use rune::{Color, El, ScrollSpec, Tx, col, el, row};

use crate::AppState;

use super::current::t;
use super::icons::{Icon, icon};
use super::theme::{Depth, Radius, Shadow, alpha};

thread_local! {
    // ponytail: never pruned; a key per multi-line field ever taller than its cap
    static OVERFLOWING: RefCell<HashSet<String>> = RefCell::default();
}

/// `rune::auto_grow` in points: a multi-line `field` keyed `key`, `min_h` tall at least and growing to `max_h`, then
/// scrolling inside. It's a scroll viewport only while the field is taller than `max_h`: Rune gives the wheel to the
/// innermost viewport under the pointer even when it has nothing to scroll, so over a short field the page around
/// it didn't scroll. The height is read off a column around the field, which may have an `on_layout` of its own.
pub fn auto_grow(key: &str, field: El, min_h: f32, max_h: f32) -> El {
    let over = OVERFLOWING.with(|o| o.borrow().contains(key));
    let k = key.to_owned();
    let measured = col()
        .key("grow")
        .w_full()
        .child(field.animate_edit_layout())
        .on_layout_tx(move |_: &mut AppState, r: [f32; 4], tx: &mut Tx| {
            let now = r[3] > max_h + 0.5;
            let flipped = OVERFLOWING.with(|o| {
                let mut o = o.borrow_mut();
                if now { o.insert(k.clone()) } else { o.remove(&k) }
            });
            if !flipped {
                tx.live_only();
            }
        });
    let out = col().key("scroll").w_full().shrink().min_h(min_h).max_h(max_h);
    if over {
        out.scroll(ScrollSpec { stick_bottom: false })
    } else {
        out
    }
    .child(measured)
}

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

/// The app's modal: `card` (keyed `key`, `w` wide, the dialog surface) over a black/25 backdrop `{key}/backdrop`
/// blurred 2 pt (unblurred, the page's titles read through right above the card), in the middle of the window or
/// `top` from its top. Esc and the backdrop `dismiss` it. Both are pinned to the window and raised (below the
/// popover layer): siblings, to be the page's (or the window root's) own children. Inside another element they
/// pin to that, and inside another raised layer the backdrop has nothing under it to blur.
/// Each enters and leaves on its own fade, at once. Not one layer around both: Rune draws a fading element with
/// children as one isolated layer, and a backdrop blur inside one blurs only what that layer has drawn (nothing),
/// so the blur showed only once the open fade had landed, about a second after the dim, and went first on close.
pub fn dialog(key: &str, top: Option<f32>, w: f32, card: El, dismiss: impl Fn(&mut AppState) + 'static) -> [El; 2] {
    let t = t();
    let card = depth(
        card.key(key.to_string())
            .w(w)
            .radius(t.radius(Radius::Xxl))
            .border(1.0, t.line)
            .fill(t.surface)
            .clip_rounded(20.0)
            .modal(true, dismiss),
        Depth::Float,
    );
    let mut wrap = col().px(16.0).items_center();
    wrap = match top {
        Some(top) => wrap.pt(top),
        None => wrap.justify_center(),
    };
    let pinned = |e: El| e.pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).raise();
    let backdrop = el()
        .key(format!("{key}/backdrop"))
        .fill(alpha(Color::BLACK, 25.0))
        .backdrop_blur(2.0)
        .a11y_hidden();
    [pinned(backdrop), pinned(wrap.child(card))]
}

#[cfg(test)]
mod tests;
