//! owner: D5-WP6 — 50 §7.10: Step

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
    /// of a tool step, unique where it scrolls: pressed, its line is held in place as its detail opens
    pub key: String,
    /// the transcript it's in is being written. Pressed then, it isn't held in place: the transcript keeps
    /// following its end, where what's written comes in. Otherwise its line stays under the pointer
    pub live: bool,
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

/// The spinner, the failed dot, or the step's icon, each in the same 12-wide cell: the text beside it stays put
/// when one takes another's place.
fn mark(p: &StepProps) -> El {
    if p.latest {
        row().w(12.0).justify_center().child(spinner(Spinner::InkFast, 10.0))
    } else if p.failed {
        row()
            .w(12.0)
            .justify_center()
            .child(el().size(6.0, 6.0).radius(3.0).fill(t().del))
    } else if p.detail.is_some() {
        glyph("▸")
            .rotate(if p.open { FRAC_PI_2 } else { 0.0 })
            .rotate_motion(TW)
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
        // the thought being written: its last seven lines, the older ones fading out on top. Written, it's the
        // same elements without the clip, so it isn't taken out and put back when the next step starts
        StepKind::Thinking => {
            let out = col().child(text(p.text).font(THINKING).color(t.muted).wrap());
            if p.latest {
                out.max_h(THINKING.line_height * 7.0)
                    .justify_end()
                    .clip_fade_linear(0.0, 2.5 * 12.0, 0.0, 0.0)
            } else {
                out
            }
        }
        StepKind::Text => text(p.text).font(ty::ROW).color(t.muted).wrap(),
        // one tree whether it's running or done, with a detail to open or none: a step that finishes keeps its
        // line, where another shape would take it out and put it back (a fade out and in)
        StepKind::Tool => {
            let mut summary = row()
                .gap(7.0)
                .items_center()
                .min_w(0.0)
                .child(mark(&p))
                .child(tool_text_in(&p.text, TOOL, Some(t.muted)));
            // keyed with a detail or none: a key that came with the detail would take the line out and put it back
            if !p.key.is_empty() {
                summary = summary.key(p.key.clone());
            }
            let detail = p.detail.take();
            if detail.is_some() {
                summary = summary.role("button").focusable(true).expanded(p.open).hover_group();
                if let Some(on) = p.on_toggle {
                    let (key, live) = (p.key, p.live);
                    summary = summary.on_press_tx(move |s: &mut AppState, tx: &mut Tx| {
                        if !key.is_empty() && !live {
                            tx.keep_on_screen(key.clone());
                        }
                        on(s, tx)
                    });
                }
            }
            let detail = detail
                .filter(|_| p.open)
                .map(|d| col().pt(4.0).ml(20.0).gap(6.0).child(d));
            col().child(summary).child(super::steps::unfold(detail))
        }
    }
}
