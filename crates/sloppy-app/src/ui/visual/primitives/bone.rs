//! owner: D2-WP3 — 20 §6.9: bone
//! A `line` block with the sheen: a band twice the bone's width carrying the 100° gradient
//! (transparent 40% → `subtle` 50% → transparent 60%) slides from +100% to −100% over 1.6 s.
//! G11: each bone sweeps in its own box, not as one sweep pinned to the viewport (a bone has
//! no key to read its window x by).

use rune::{El, el};

use crate::ui::visual::current::t;
use crate::ui::visual::motion::SHEEN;
use crate::ui::visual::theme::{Radius, alpha};

/// Skeleton block with the sheen. `w` None = full width.
pub fn bone(w: Option<f32>, h: f32, radius: Radius) -> El {
    let t = t();
    let r = t.radius(radius);
    let clear = alpha(t.subtle, 0.0);
    let band = el()
        .pin(Some(0.0), Some(0.0), None, Some(0.0))
        .w_frac(2.0)
        .linear_gradient(100f32.to_radians(), [(0.4, clear), (0.5, t.subtle), (0.6, clear)])
        .looping(SHEEN)
        .a11y_hidden();
    let b = el().h(h).fill(t.line).radius(r).clip_rounded(r).child(band);
    match w {
        Some(w) => b.w(w),
        None => b.w_full(),
    }
}
