//! owner: D4-WP6 — 40 §6.10 R55–R59: GuideJob store, open_if_still; the guide UI state

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use futures::StreamExt;
use futures::stream;
use rune::Tx;
use sloppy_ai::{GuideProgress, GuideRange};
use sloppy_core::types::same_sha;

use super::agent_picker::PickerState;
use super::dialog::DialogState;
use super::saved::SavedState;
use super::view::GuideViewState;
use super::view_rows::GuideRows;
use crate::AppState;
use crate::bridge::{Bridge, LiveHandle};
use crate::ui::shell::invalidate_all;

/// `(start, stop)` on the UI thread: `ondone` / `on_open`. Send, since it runs inside `AppHandle::update`.
pub type OnRange = Arc<dyn Fn(&mut AppState, &mut Tx, &str, &str) + Send + Sync>;
/// A plain UI callback (`on_close`, `on_navigate`, `on_regenerate`).
pub type Action = Rc<dyn Fn(&mut AppState, &mut Tx)>;

/// `AppState.guide`: one sub-struct per file, each owned by that file's WP.
#[derive(Default)]
pub struct GuideUi {
    pub job: GuideJob,
    pub dialog: DialogState,
    pub saved: SavedState,
    pub picker: PickerState,
    pub view: GuideViewState,
    pub rows: GuideRows,
}

/// The one guide job of the window (D4-R55); survives the dialog closing and navigation.
#[derive(Default)]
pub struct GuideJob {
    /// the request's repo, not the root, so `covers` matches the page's repo (D4-R56)
    pub repo: String,
    pub start: String,
    pub stop: String,
    pub commits: usize,
    pub progress: Option<GuideProgress>,
    pub running: bool,
    pub done: bool,
    pub failure: String,
    /// the current follow's token; a later follow takes over (D4-R57)
    follow: u64,
    /// the drained `follow_guide`; replacing it stops the previous one
    stream: Option<LiveHandle>,
}

/// One item of a follow, tagged with the follow it belongs to.
struct Step {
    token: u64,
    ondone: OnRange,
    kind: StepKind,
}

enum StepKind {
    Progress(GuideProgress),
    Failed(String),
    End,
}

/// `generate`'s first argument (D4-R56).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideRequest {
    pub repo: String,
    pub start: String,
    pub stop: String,
    pub pr: Option<u64>,
    /// the range of the earlier guide this one updates
    pub previous: Option<(String, String)>,
}

/// `generate`'s second argument: the range as `get_range` resolved it (D4-R56).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub start: String,
    pub stop: String,
    pub commits: usize,
}

impl GuideJob {
    /// D4-R56.
    pub fn generate(&mut self, b: &Bridge<AppState>, request: GuideRequest, resolved: Resolved, ondone: OnRange) {
        self.follow = 0;
        self.stream = None;
        self.repo = request.repo.clone();
        self.start = resolved.start;
        self.stop = resolved.stop;
        self.commits = resolved.commits;
        self.reset();
        let (commits, follow_b) = (resolved.commits, b.clone());
        let GuideRequest {
            repo,
            start,
            stop,
            pr,
            previous,
        } = request;
        b.command(
            async move {
                let started = sloppy_ai::generate_guide(&repo, &start, &stop, pr, previous).await?;
                Ok(GuideRange { repo, ..started })
            },
            move |s, _, r| match r {
                Ok(range) => s.guide.job.follow(&follow_b, range, commits, ondone),
                Err(e) => {
                    s.guide.job.failure = e.to_string();
                    s.guide.job.running = false;
                }
            },
        );
    }

    /// D4-R57: `range.repo` is the page's repo. GAP(D4-WP6-3): `follow_guide` looks the job up by root.
    pub fn follow(&mut self, b: &Bridge<AppState>, range: GuideRange, commits: usize, ondone: OnRange) {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let token = NEXT.fetch_add(1, Ordering::Relaxed);
        self.follow = token;
        self.repo = range.repo.clone();
        self.start = range.start.clone();
        self.stop = range.stop.clone();
        self.commits = commits;
        self.reset();
        let open = move |cancel| {
            let items = match sloppy_ai::follow_guide(&range.repo, &range.start, &range.stop, cancel) {
                Ok(items) => items.map(StepKind::Progress).boxed(),
                Err(e) => stream::iter([StepKind::Failed(e.to_string())]).boxed(),
            };
            items
                .chain(stream::iter([StepKind::End]))
                .map(move |kind| {
                    Ok(Step {
                        token,
                        ondone: ondone.clone(),
                        kind,
                    })
                })
                .boxed()
        };
        self.stream = Some(b.every(open, apply));
    }

    /// If running, `cancel_guide` without waiting (D4-R58).
    pub fn cancel(&self) {
        if self.running {
            sloppy_ai::cancel_guide(&self.repo, &self.start, &self.stop);
        }
    }

    /// `repo` equal, both ends `same_sha` (D4-R58).
    pub fn covers(&self, repo: &str, start: &str, stop: &str) -> bool {
        self.repo == repo && same_sha(&self.start, start) && same_sha(&self.stop, stop)
    }

    fn reset(&mut self) {
        self.running = true;
        self.done = false;
        self.failure.clear();
        self.progress = None;
    }
}

/// D4-R57 step 3–5, for each item still belonging to the current follow.
fn apply(s: &mut AppState, tx: &mut Tx, items: Vec<sloppy_core::Result<Step>>) {
    for step in items.into_iter().flatten() {
        let job = &mut s.guide.job;
        if job.follow != step.token {
            return;
        }
        match step.kind {
            StepKind::Progress(p) => {
                let (done, error) = (p.done.clone(), p.error.clone());
                job.progress = Some(p);
                if let Some((start, stop)) = done {
                    job.done = true;
                    (step.ondone)(s, tx, &start, &stop);
                }
                if let Some(e) = error {
                    s.guide.job.failure = e;
                }
            }
            StepKind::Failed(e) => job.failure = e,
            StepKind::End => job.running = false,
        }
    }
}

/// Captures the current `Location`; the callback opens only if it is unchanged, else `invalidate_all` (D4-R59).
pub fn open_if_still(s: &AppState, b: &Bridge<AppState>, open: OnRange) -> OnRange {
    let (at, b) = (s.shell.location().clone(), b.clone());
    Arc::new(move |s, tx, start, stop| {
        if *s.shell.location() == at {
            open(s, tx, start, stop);
        } else {
            drop(invalidate_all(s, &b));
        }
    })
}

/// D4's `invalidate_all` hook (02 §4.3): re-issues the mounted non-live guide queries.
pub fn refresh_queries(s: &mut AppState, b: &Bridge<AppState>) {
    super::dialog::refresh(s, b);
}
