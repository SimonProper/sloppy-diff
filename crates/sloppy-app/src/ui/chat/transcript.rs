//! The transcript every chat is read in: questions and what answers them, in turns, in one column that
//! scrolls and follows its end. What scrolls is keyed `key`, a turn `{key}/turn/{n}`.

use rune::{El, ScrollSpec, Spring, col, el, row};
use rune_motion::motion::DEFAULT;

#[derive(Default)]
pub struct Transcript {
    pub key: String,
    /// a question, when the turn has one, and what answers it
    pub turns: Vec<Vec<El>>,
    /// stuck to the top of what scrolls
    pub head: Option<El>,
    /// room under the last turn, for a field that floats over the foot
    pub foot: f32,
    /// it's being written: a question's answer, a session's turn
    pub live: bool,
    /// mounted beside the column, laid out with nothing
    pub marks: Vec<El>,
}

pub fn transcript(p: Transcript) -> El {
    let mut column = col().w_full().max_w(768.0).px(12.0).pt(16.0).pb(24.0).gap(8.0);
    for (i, children) in p.turns.into_iter().enumerate() {
        let turn = col().key(format!("{}/turn/{i}", p.key)).w_full().gap(8.0);
        column = column.child(turn.children(children));
    }
    let mut out = col()
        .key(p.key.clone())
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: true })
        .children(p.head)
        .child(row().w_full().justify_center().child(column));
    // The last of what scrolls, and what its end is read from: what scrolls follows its end as it's drawn.
    // While the transcript is written it springs, so the end comes down as what's written opens and everything
    // above eases up from a still foot; landing at once, the view went to its new end in one frame. Idle, it
    // lands at once: a line pressed is held in place then, and an end still on its way when something above it
    // closed made the view jump by what closed and slide back.
    let tail = el().key(format!("{}/foot-room", p.key)).h(p.foot);
    out = out.child(tail.motion(if p.live { DEFAULT } else { Spring::NONE }));
    out.children(p.marks)
}
