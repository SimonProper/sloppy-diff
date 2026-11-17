//! The transcript every chat is read in: questions and what answers them, in turns, in one column that
//! scrolls and follows its end. What scrolls is keyed `key`, a turn `{key}/turn/{n}`.

use rune::{El, ScrollSpec, col, el, row};

#[derive(Default)]
pub struct Transcript {
    pub key: String,
    /// a question, when the turn has one, and what answers it
    pub turns: Vec<Vec<El>>,
    /// stuck to the top of what scrolls
    pub head: Option<El>,
    /// room under the last turn, for a field that floats over the foot
    pub foot: f32,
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
    if p.foot > 0.0 {
        out = out.child(el().key(format!("{}/foot-room", p.key)).h(p.foot));
    }
    out.children(p.marks)
}
