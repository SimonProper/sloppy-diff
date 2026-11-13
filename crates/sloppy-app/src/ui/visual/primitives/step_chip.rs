//! owner: D2-WP3 — 20 §7.6: step_chip

use rune::{El, Tx, el, text};
pub use sloppy_core::types::guide::StepChip;

use super::button::hover_border;
use crate::ui::visual::current::t;
use crate::ui::visual::icons::{Icon, icon_sw};
use crate::ui::visual::theme::{Radius, alpha};
use crate::ui::visual::type_ as ty;

/// A 16 px numbered circle (a check when done) that activates like a link.
pub fn step_chip<S: 'static>(step: &StepChip, on_press: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let t = t();
    let tip = format!(
        "Step {}: {}{}",
        step.n,
        step.title,
        if step.done { ", reviewed" } else { "" }
    );
    let r = t.radius(Radius::Full);
    let chip = el()
        .role("link")
        .focusable(true)
        .label(format!("Also in step {}: {}", step.n, step.title))
        .help(tip)
        .size(16.0, 16.0)
        .center()
        .radius(r)
        .on_press_tx(on_press);
    if step.done {
        // hover opacity 0.8 ≈ a 20% wash of the canvas
        chip.border(1.0, t.add)
            .fill(t.add)
            .hover(alpha(t.canvas, 20.0))
            .child(icon_sw(Icon::Check, 8.0, t.surface, 2.5))
    } else {
        chip.border(1.0, t.line)
            .hover_group()
            .child(hover_border(r, t.muted))
            .child(
                text(step.n.to_string())
                    .font(ty::CHIP_NUM)
                    .color(t.muted)
                    .group_color(t.fg),
            )
    }
}
