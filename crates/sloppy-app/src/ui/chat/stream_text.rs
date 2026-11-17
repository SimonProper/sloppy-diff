//! owner: D5-WP5 — 50 §6.8: streamed answer text
//! Like the editor, the per-instance reveal state lives in the caller's state, reached through a lens.
//!
//! Frames (D5-R95, 50 §10): a view registers each mounted StreamText; the app's `poll` calls [`poll`],
//! which steps them on the frame clock and asks for the next frame while any is still moving. A view
//! that finds one needing frames (new text, a changed `streaming`, a fade due) mounts a fresh 0×0
//! kicker whose first layout wakes the next poll, so an update arriving while everything is idle
//! starts the frames again. No word fade (S4).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use rune::{El, Tx, col, el};
use sloppy_chat::{Reveal, advance, start_reveal};

use crate::AppState;
use crate::ui::chat::{MarkdownOpts, markdown, model_markdown};

/// ms a frame counts for when the frames (re)start
const FRAME_MS: f64 = 1000.0 / 60.0;
/// s from idle (and not streaming) to settled; 0 with reduced motion
const FADE: f64 = 0.24;

/// The props (D5-R95).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StreamText {
    pub text: String,
    pub streaming: bool,
    /// the text with placed suggestion blocks cut out; None = `text`
    pub display: Option<String>,
    /// a newly arrived answer that is already complete still fades in
    pub fresh: bool,
    /// 29b2e3d: its `path:line` refs as chips that open into their lines, once it's all in
    pub refs: Option<super::refs::AnswerRefs>,
}

/// One StreamText's state; the owner keeps one per shown text (Default = not mounted yet).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StreamTextState {
    pub(crate) reveal: Option<Reveal>,
    pub(crate) faded: bool,
    /// the `streaming` the last step saw
    streaming: bool,
    /// the clock of the last step; None while the frames are stopped
    last: Option<f64>,
    /// when `faded` turns on
    fade_at: Option<f64>,
}

impl StreamTextState {
    /// The reveal as mounted, or as it would mount now.
    fn current(&self, p: &StreamText) -> (Reveal, bool) {
        match &self.reveal {
            Some(r) => (r.clone(), self.faded),
            None => {
                let loaded = !p.streaming && !p.fresh;
                (start_reveal(&p.text, loaded), loaded)
            }
        }
    }

    /// Bytes of the text on screen.
    pub fn shown(&self) -> usize {
        self.reveal.as_ref().map_or(0, |r| r.shown)
    }

    /// All of it is on screen and faded in: `display` shows, and the old `after(settled)` slot opens.
    pub fn settled(&self, p: &StreamText) -> bool {
        let (r, faded) = self.current(p);
        faded && !p.streaming && r.source == p.text && r.shown == p.text.len()
    }

    fn needs_frames(&self, p: &StreamText) -> bool {
        match &self.reveal {
            None => true,
            Some(r) => !r.idle || r.source != p.text || self.streaming != p.streaming || self.fade_at.is_some(),
        }
    }

    /// One frame at `clock` (s). True when anything the view reads changed.
    fn step(&mut self, p: &StreamText, clock: f64, reduced: bool) -> bool {
        let before = self.clone();
        if self.reveal.is_none() {
            let (r, faded) = self.current(p);
            (self.reveal, self.faded, self.streaming) = (Some(r), faded, p.streaming);
        }
        let r = self.reveal.as_ref().unwrap();
        if !r.idle || r.source != p.text || self.streaming != p.streaming {
            // a text or streaming change restarts the frames, and the fade waits again
            self.fade_at = None;
            let ms = self.last.map_or(FRAME_MS, |l| (clock - l) * 1000.0);
            let r = advance(r, &p.text, p.streaming, ms, reduced);
            self.last = (!r.idle).then_some(clock);
            if r.idle && !p.streaming && !self.faded {
                self.fade_at = Some(clock + if reduced { 0.0 } else { FADE });
            }
            self.reveal = Some(r);
            self.streaming = p.streaming;
        }
        if self.fade_at.is_some_and(|at| clock >= at) {
            (self.faded, self.fade_at) = (true, None);
        }
        // the clock alone isn't something the view reads
        let changed = |s: &StreamTextState| (s.reveal.clone(), s.faded);
        changed(self) != changed(&before)
    }
}

type Lens = Rc<dyn Fn(&mut AppState) -> &mut StreamTextState>;

/// (the state's address as the view saw it, its lens, the props)
type Mounted = (usize, Lens, StreamText);

thread_local! {
    /// What the views mounted, stepped by `poll`.
    static MOUNTED: RefCell<Vec<Mounted>> = const { RefCell::new(Vec::new()) };
    static KICKS: Cell<u64> = const { Cell::new(0) };
}

/// Steps every mounted StreamText. The app's `poll` calls it each frame (`reduced` = the system's
/// reduced-motion setting); true when a view must re-run.
pub fn poll(s: &mut AppState, clock: f64, reduced: bool, tx: &mut Tx) -> bool {
    let mounted = MOUNTED.take();
    let mut changed = false;
    let mut seen = Vec::new();
    let mut keep = Vec::new();
    for (_, lens, p) in mounted {
        let st = lens(s);
        let at = st as *const StreamTextState as usize;
        if seen.contains(&at) {
            continue;
        }
        seen.push(at);
        changed |= st.step(&p, clock, reduced);
        if st.needs_frames(&p) {
            keep.push((at, lens, p));
        }
    }
    if !keep.is_empty() {
        tx.wake_after(Duration::from_millis(16));
    }
    // a view can't run inside poll, so nothing registered meanwhile
    MOUNTED.set(keep);
    changed
}

pub fn stream_text(
    st: &StreamTextState,
    lens: impl for<'a> Fn(&'a mut AppState) -> &'a mut StreamTextState + 'static,
    p: StreamText,
) -> El {
    let settled = st.settled(&p);
    let (r, _) = st.current(&p);
    let md = if settled {
        let opts = MarkdownOpts {
            highlight: true,
            selectable: true,
            ..Default::default()
        };
        let md = p.display.as_deref().unwrap_or(&p.text);
        match &p.refs {
            Some(r) => super::refs::answer_with_refs(md, r, opts),
            None => markdown(&model_markdown(md), opts),
        }
    } else {
        let md = markdown(
            &model_markdown(&r.source[..r.shown]),
            MarkdownOpts {
                streaming: p.streaming,
                selectable: true,
                // 35eaee8: drawn once it's all in
                diagrams: p.refs.is_some().then(|| {
                    Rc::new(|_: &str, _| Some(crate::ui::chat::diagram_view::placeholder()))
                        as Rc<dyn Fn(&str, bool) -> Option<El>>
                }),
                ..Default::default()
            },
        );
        match &p.refs {
            Some(r) => super::refs::answer_unsettled(r, md),
            None => md,
        }
    };
    let mut out = col().w_full().child(md);
    if st.needs_frames(&p) {
        // the newest props for this state replace any not yet polled
        let at = st as *const StreamTextState as usize;
        MOUNTED.with_borrow_mut(|m| {
            m.retain(|e| e.0 != at);
            m.push((at, Rc::new(lens), p));
        });
        let kick = KICKS.get() + 1;
        KICKS.set(kick);
        out = out.child(
            el().key(format!("stream-kick-{kick}"))
                .absolute(0.0, 0.0)
                .size(0.0, 0.0)
                .on_layout_tx(|_: &mut AppState, _, tx: &mut Tx| {
                    tx.wake_after(Duration::ZERO);
                    tx.live_only();
                }),
        );
    }
    out
}
