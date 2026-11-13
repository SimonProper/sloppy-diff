//! owner: D2-WP3 — 20 §7.9: spinner
//! A CSS spinner is a bordered circle with its top side recoloured, turning. Rune turns icons
//! only (SP-VIS R16), so it is drawn as icons: a still ring in the ring colour (when it shows)
//! and a turning arc for the coloured part. Each icon's viewBox is `px`, so the border is exact.

use std::f32::consts::FRAC_1_SQRT_2;

use rune::{El, el};
use rune_motion::LoopSpec;

use crate::ui::visual::current::t;
use crate::ui::visual::icons::leak_icon;
use crate::ui::visual::theme::alpha;

/// 20 §7.9 spinner kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Spinner {
    /// `accent` / transparent, 1 s
    Accent,
    /// currentColor / transparent, 1 s. Rune has no inherited colour: it takes the window's
    /// foreground (`Cx::foreground`).
    Current,
    /// `alpha(ink_soft, 40)` / `ink`, 1 s (ChangeMap); 2 px border at 16 px
    Ink,
    /// [`Spinner::Ink`] at 0.8 s (`.spin`: chat Step, +page ask)
    InkFast,
    /// `alpha(surface, 40)` / `surface`, 0.8 s
    OnSolid,
}

pub fn spinner(kind: Spinner, px: f32) -> El {
    let t = t();
    let ink = matches!(kind, Spinner::Ink | Spinner::InkFast);
    let b = if ink && px >= 16.0 { 2.0 } else { 1.5 };
    let period = if matches!(kind, Spinner::InkFast | Spinner::OnSolid) {
        0.8
    } else {
        1.0
    };
    // (still ring, turning arc): with a transparent top, the arc is the other three sides
    let (ring, top) = match kind {
        Spinner::Accent => (None, Some(t.accent)),
        Spinner::Current => (None, None),
        Spinner::Ink | Spinner::InkFast => (Some(alpha(t.ink_soft, 40.0)), Some(t.ink)),
        Spinner::OnSolid => (Some(alpha(t.surface, 40.0)), Some(t.surface)),
    };
    let three_sides = ring.is_none();
    let turning = rune::icon(arc(px, b, three_sides), px)
        .absolute(0.0, 0.0)
        .looping(LoopSpec::rotation(period));
    let turning = match top {
        Some(c) => turning.color(c),
        None => turning,
    };
    let root = el().size(px, px).a11y_hidden();
    match ring {
        Some(c) => root
            .child(rune::icon(circle(px, b), px).absolute(0.0, 0.0).color(c))
            .child(turning),
        None => root.child(turning),
    }
}

fn circle(px: f32, b: f32) -> &'static rune::Icon {
    let (c, r) = (px / 2.0, (px - b) / 2.0);
    leak_icon(
        "spin-ring",
        px,
        format!(r#"<circle cx="{c}" cy="{c}" r="{r}" fill="none" stroke="currentColor" stroke-width="{b}"/>"#),
    )
}

/// The top quarter (between the −135° and −45° corners), or the other three quarters.
fn arc(px: f32, b: f32, three_sides: bool) -> &'static rune::Icon {
    let (c, r) = (px / 2.0, (px - b) / 2.0);
    let k = r * FRAC_1_SQRT_2;
    let (l, rt, y) = (c - k, c + k, c - k);
    let d = if three_sides {
        format!("M{rt} {y}A{r} {r} 0 1 1 {l} {y}")
    } else {
        format!("M{l} {y}A{r} {r} 0 0 1 {rt} {y}")
    };
    leak_icon(
        "spin-arc",
        px,
        format!(r#"<path d="{d}" fill="none" stroke="currentColor" stroke-width="{b}"/>"#),
    )
}
