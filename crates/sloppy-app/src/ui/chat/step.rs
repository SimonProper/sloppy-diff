//! owner: D5-WP6 — 50 §7.10: Step
//! The live thought is keyed `step/thinking-live`.

use std::f32::consts::FRAC_PI_2;
use std::rc::Rc;

use rune::{El, TextStyle, Tx, col, el, row, text};

use crate::AppState;
use crate::ui::visual::motion::TW;
use crate::ui::visual::primitives::tool_text::tool_text_in;
use crate::ui::visual::type_ as ty;
use crate::ui::visual::{Spinner, spinner, t};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StepKind {
    Thinking,
    Text,
    #[default]
    Tool,
}

/// Named `StepProps`, not `Step`: callers also hold `sloppy_core::types::Step`.
#[derive(Default)]
pub struct StepProps {
    pub kind: StepKind,
    pub text: String,
    pub latest: bool,
    pub failed: bool,
    /// Some = a disclosure (tool steps)
    pub detail: Option<El>,
    /// the disclosure is open
    pub open: bool,
    pub on_toggle: Option<Rc<dyn Fn(&mut AppState, &mut Tx)>>,
}

const THINKING: TextStyle = TextStyle::new(12.0, 400.0).lh(12.0 * 1.55);
const TOOL: TextStyle = TextStyle::new(11.5, 400.0).mono().lh(11.5 * 1.5);

/// A 12-wide glyph cell in `faint`.
fn glyph(s: &str) -> El {
    row()
        .w(12.0)
        .justify_center()
        .child(text(s).font(TOOL).color(t().faint))
}

/// The spinner, the failed dot, or the step's icon.
fn mark(p: &StepProps) -> El {
    if p.latest {
        spinner(Spinner::InkFast, 10.0)
    } else if p.failed {
        row()
            .w(12.0)
            .justify_center()
            .child(el().size(6.0, 6.0).radius(3.0).fill(t().del))
    } else if p.text.starts_with("Reading") {
        glyph("◧")
    } else if p.text.starts_with("Searching") || p.text.starts_with("Looking") {
        glyph("⌕")
    } else {
        glyph("›")
    }
}

pub fn step(mut p: StepProps) -> El {
    let t = t();
    match p.kind {
        // the thought being written: its last seven lines, the older ones fading out on top
        StepKind::Thinking if p.latest => col()
            .key("step/thinking-live")
            .max_h(THINKING.line_height * 7.0)
            .justify_end()
            .clip_fade_linear(0.0, 2.5 * 12.0, 0.0, 0.0)
            .child(text(p.text).font(THINKING).color(t.muted).wrap()),
        StepKind::Thinking => text(p.text).font(THINKING).color(t.muted).wrap(),
        StepKind::Text => text(p.text).font(ty::ROW).color(t.muted).wrap(),
        StepKind::Tool => {
            let line = |lead: El| {
                row()
                    .gap(7.0)
                    .items_center()
                    .min_w(0.0)
                    .child(lead)
                    .child(tool_text_in(&p.text, TOOL, Some(t.muted)))
            };
            let Some(detail) = p.detail.take() else {
                return line(mark(&p));
            };
            let lead = if p.latest || p.failed {
                mark(&p)
            } else {
                glyph("▸")
                    .rotate(if p.open { FRAC_PI_2 } else { 0.0 })
                    .rotate_motion(TW)
            };
            let summary = line(lead).role("button").focusable(true).expanded(p.open).hover_group();
            let summary = match p.on_toggle {
                Some(on) => summary.on_press_tx(move |s: &mut AppState, tx: &mut Tx| on(s, tx)),
                None => summary,
            };
            let mut out = col().child(summary);
            if p.open {
                out = out.child(col().mt(4.0).ml(20.0).gap(6.0).child(detail));
            }
            out
        }
    }
}
