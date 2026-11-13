//! owner: D2-WP3 — 20 §7.12: easing curves, durations, reduced_motion()
//! The named CSS curves, the tweens of the §7.12 table as `Curve`s (pass them to
//! `tx.motion_curve`, `opacity_motion`, `offset_motion`, `rotate_motion`), and the infinite
//! animations as `LoopSpec`s (`.looping(..)`). Rune already snaps travel and holds loops still
//! under reduced motion.

use std::any::Any;
use std::time::Instant;

use rune::{Color, Curve, Cx, Easing};
use rune_motion::LoopSpec;

use super::current::t;
use super::theme::alpha;

pub const TW_DEFAULT: Easing = Easing::cubic(0.4, 0.0, 0.2, 1.0);
pub const TW_OUT: Easing = Easing::cubic(0.0, 0.0, 0.2, 1.0);
pub const TW_IN_OUT: Easing = Easing::cubic(0.4, 0.0, 0.2, 1.0);
pub const CSS_EASE: Easing = Easing::cubic(0.25, 0.1, 0.25, 1.0);
pub const CSS_EASE_OUT: Easing = Easing::cubic(0.0, 0.0, 0.58, 1.0);
pub const CSS_EASE_IN_OUT: Easing = Easing::cubic(0.42, 0.0, 0.58, 1.0);
pub const RAIL: Easing = Easing::cubic(0.23, 1.0, 0.32, 1.0);
pub const MAP: Easing = Easing::cubic(0.77, 0.0, 0.175, 1.0);
pub const LIFT: Easing = Easing::cubic(0.32, 0.72, 0.0, 1.0);
pub const HAIRLINE: Easing = Easing::cubic(0.5, 0.0, 0.1, 1.0);
pub const PULSE_TW: Easing = Easing::cubic(0.4, 0.0, 0.6, 1.0);

/// Svelte's `cubicOut` = (t−1)³+1, as the usual cubic-bezier fit (not exact).
pub const CUBIC_OUT: Easing = Easing::cubic(0.33, 1.0, 0.68, 1.0);
/// Svelte's `cubicIn` = t³ (cubic-bezier fit).
pub const CUBIC_IN: Easing = Easing::cubic(0.32, 0.0, 0.67, 0.0);
/// Svelte's `quintOut` = (t−1)⁵+1 (cubic-bezier fit).
pub const QUINT_OUT: Easing = Easing::cubic(0.22, 1.0, 0.36, 1.0);

/// Tailwind `transition*` with no duration: 150 ms TW_DEFAULT.
pub const TW_DURATION: f32 = 0.15;
/// The layout.css `flash`: 0.9 s CSS_EASE_OUT.
pub const FLASH: f32 = 0.9;

/// Tailwind `transition`, `transition-colors|transform|opacity`: chevrons, colours, progress.
pub const TW: Curve = Curve::tween(TW_DURATION, TW_DEFAULT);
/// 150 ms TW_OUT: QuestionList chevron, GuideView card shadow, WorktreeStrip reorder.
pub const TW_150_OUT: Curve = Curve::tween(0.15, TW_OUT);
/// SegmentedControl pill (translate + width).
pub const SEGMENT_PILL: Curve = Curve::tween(0.2, TW_OUT);
/// SegmentedControl item colour.
pub const SEGMENT_COLOR: Curve = Curve::tween(0.2, TW_DEFAULT);
/// SidebarLayout rail closing / opening and moving; its box-shadow.
pub const RAIL_CLOSE: Curve = Curve::tween(0.14, RAIL);
pub const RAIL_OPEN: Curve = Curve::tween(0.2, RAIL);
pub const RAIL_SHADOW: Curve = Curve::tween(0.15, CSS_EASE);
/// SidebarLayout right panel in/out.
pub const PANEL_SLIDE: Curve = Curve::tween(0.2, QUINT_OUT);
/// ChangeMapView box transform.
pub const MAP_BOX: Curve = Curve::tween(0.2, MAP);
/// ChangeMapView `.arrive` (delay 160 ms is the caller's), chat Steps `.unfold`.
pub const ARRIVE: Curve = Curve::tween(0.18, CSS_EASE_OUT);
pub const UNFOLD: Curve = Curve::tween(0.15, CSS_EASE_OUT);
/// chat Working detail swap (Svelte `fly`): in / out.
pub const FLY_IN: Curve = Curve::tween(0.18, CUBIC_OUT);
pub const FLY_OUT: Curve = Curve::tween(0.18, CUBIC_IN);
/// GuideDialog list reveal.
pub const REVEAL: Curve = Curve::tween(0.22, CUBIC_OUT);
/// GuideView description slide in / out.
pub const SLIDE_IN: Curve = Curve::tween(0.18, QUINT_OUT);
pub const SLIDE_OUT: Curve = Curve::tween(0.12, QUINT_OUT);
/// FileDiff thread dot hover scale; `.rv-open` colours and transform.
pub const DOT_SCALE: Curve = Curve::tween(0.12, CSS_EASE);
pub const RV_COLOR: Curve = Curve::tween(0.15, CSS_EASE);
pub const RV_MOVE: Curve = Curve::tween(0.1, CSS_EASE_OUT);
/// Hairline stroke/fill class changes.
pub const HAIRLINE_CHANGE: Curve = Curve::tween(0.26, HAIRLINE);

/// Tailwind `animate-spin`: 360° in 1 s, linear (icons only, SP-VIS R16).
pub const SPIN: LoopSpec = LoopSpec::rotation(1.0);
/// The `.spin` class: 0.8 s.
pub const SPIN_FAST: LoopSpec = LoopSpec::rotation(0.8);
/// `animate-pulse`: opacity 1 → .5 at 50% → 1 over 2 s. Rune eases each half with ease-in-out
/// rather than PULSE_TW.
pub const PULSE: LoopSpec = LoopSpec::opacity(2.0, 0.0, 1.0, 0.5);
/// GuideView `.answering`: opacity → .25 at 50%, 1.2 s.
pub const ANSWERING: LoopSpec = LoopSpec::opacity(1.2, 0.0, 1.0, 0.25);
/// QuestionList `.dot.live`: opacity → .3 at 50%, 1.2 s.
pub const LIVE_DOT: LoopSpec = LoopSpec::opacity(1.2, 0.0, 1.0, 0.3);
/// The skeleton sheen's sweep across its band (see `bone`).
pub const SHEEN: LoopSpec = LoopSpec::slide(1.6, [0.5, 0.0], [-0.5, 0.0]).easing(CSS_EASE_IN_OUT);

pub fn reduced_motion(cx: &Cx<impl Any>) -> bool {
    cx.is_reduced_motion()
}

/// The 0.9 s "flash" (20 §6.9): an inset `alpha(fg, 14)` overlay fading to nothing; None once done.
pub fn flash_overlay(started_at: Instant, now: Instant) -> Option<Color> {
    let p = now.saturating_duration_since(started_at).as_secs_f32() / FLASH;
    (p < 1.0).then(|| alpha(t().fg, 14.0 * (1.0 - CSS_EASE_OUT.eval(p))))
}
