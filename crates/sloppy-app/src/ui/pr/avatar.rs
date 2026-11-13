//! owner: D7-WP5 — 70 §7.19: Avatar (§7.1)

use rune::{Cx, El, SurfaceFit, el};

use crate::AppState;
use crate::ui::visual::current::t;

/// A `size_px` circle showing `src` (blank while loading, on failure, or for a deleted account). D5 uses it too.
/// Decorative: no accessibility label.
pub fn avatar(s: &AppState, _cx: &mut Cx<AppState>, src: &str, size_px: f32) -> El {
    let t = t();
    let r = size_px / 2.0;
    let circle = el()
        .size(size_px, size_px)
        .radius(r)
        .clip_rounded(r)
        .border(1.0, t.line)
        .shrink()
        .a11y_hidden();
    let img = (!src.is_empty()).then(|| s.pr.images.as_ref()?.get(src)).flatten();
    match img {
        Some(img) => circle.pixels_fit(img.pixels(), SurfaceFit::Fill),
        None => circle.fill(t.subtle),
    }
}
