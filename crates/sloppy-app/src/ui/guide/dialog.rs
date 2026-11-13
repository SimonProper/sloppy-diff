//! owner: D4-WP6 — 40 §7.2: GuideDialog
//! Its effects (branch info, range info) run from `sync` after every change to the state they read, so
//! the view itself stays read-only. A result applies only while its sequence number is still the current one.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use rune::memo::layout_size;
use rune::{Color, El, ScrollSpec, Span, TextStyle, Tx, col, el, rich, row, text};
use sloppy_ai::{BranchStatus, GuideRange, RangeInfo};
use sloppy_core::types::{Branch, Commit, GuideListing};

use super::job::{Action, GuideRequest, OnRange, Resolved, open_if_still};
use super::running::guide_running;
use super::saved::{SavedGuidesProps, saved_guides};
use crate::AppState;
use crate::bridge::Bridge;
use crate::ui::shell::pickers::{ago, rule};
use crate::ui::shell::{CommitListProps, RefPickerProps, RefTab, commit_list, ref_picker};
use crate::ui::visual::primitives::button::disabled;
use crate::ui::visual::primitives::modal_layer;
use crate::ui::visual::theme::{Radius, alpha};
use crate::ui::visual::{Icon, Look, Opt, Segmented, Size, Variant, button, icon, segmented, t, ty};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum GuideTab {
    #[default]
    Branch,
    Range,
}

/// The header's `New guide` | `Saved` (40 §7.2 `view`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DialogView {
    #[default]
    New,
    Saved,
}

/// What D1 computes from the screen (40 §7.2 `initial`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DialogInitial {
    pub tab: GuideTab,
    pub branch: String,
    pub first: Option<String>,
    pub last: Option<String>,
    pub start: String,
    pub stop: String,
}

pub struct GuideDialogProps<'a> {
    pub repo: &'a str,
    pub initial: DialogInitial,
    pub guides: &'a [GuideListing],
    pub branches: &'a [Branch],
    pub commits: &'a [Commit],
    /// the repo has commits
    pub can_generate: bool,
    pub onscreen: bool,
    /// only when onscreen
    pub pr: Option<u64>,
    pub on_open: OnRange,
    pub on_close: Action,
}

/// `AppState.guide.dialog`: tab, branch, first/last, start/stop, info, range and their errors, view (40 §7.2).
#[derive(Default)]
pub struct DialogState {
    /// set up from the props (on the panel's first layout)
    pub open: bool,
    pub tab: GuideTab,
    pub branch: String,
    pub first: Option<String>,
    pub last: Option<String>,
    pub start: String,
    pub stop: String,
    pub info: Option<BranchStatus>,
    pub info_error: String,
    pub range: Option<RangeInfo>,
    pub range_error: String,
    pub view: DialogView,
    // what the effects need from the props, kept from the opening
    repo: String,
    can_generate: bool,
    on_open: Option<OnRange>,
    // the effects' last inputs and current requests
    asked_branch: Option<String>,
    asked_target: Option<Option<(String, String)>>,
    branch_seq: u64,
    range_seq: u64,
}

impl DialogState {
    /// The state a dialog opens with (40 §7.2 "State").
    fn opening(repo: &str, initial: &DialogInitial, can_generate: bool, onscreen: bool, on_open: OnRange) -> Self {
        DialogState {
            tab: if onscreen { GuideTab::Range } else { initial.tab },
            branch: initial.branch.clone(),
            first: initial.first.clone(),
            last: initial.last.clone(),
            start: initial.start.clone(),
            stop: initial.stop.clone(),
            view: if can_generate || onscreen {
                DialogView::New
            } else {
                DialogView::Saved
            },
            repo: repo.to_owned(),
            can_generate,
            on_open: Some(on_open),
            ..DialogState::default()
        }
    }

    /// `target`: what the guide covers (40 §7.2 "Derived").
    pub fn target(&self) -> Option<(String, String)> {
        if self.tab == GuideTab::Range {
            return Some((self.start.clone(), self.stop.clone()));
        }
        let Some(BranchStatus::Ready(info)) = &self.info else {
            return None;
        };
        if info.name != self.branch {
            return None;
        }
        let (Some(first), Some(last)) = (&self.first, &self.last) else {
            return Some((info.merge_base.clone(), info.tip.clone()));
        };
        // findIndex: a missing one is -1
        let at = |sha: &str| {
            info.commits
                .iter()
                .position(|c| c.sha == sha)
                .map_or(-1, |i| i as isize)
        };
        let (a, b) = if at(first) <= at(last) {
            (first, last)
        } else {
            (last, first)
        };
        Some((format!("{a}^"), b.clone()))
    }

    /// `info` is `NoUnpushedCommits` for the chosen branch.
    pub fn branch_needs_range(&self) -> bool {
        matches!(&self.info, Some(BranchStatus::NoUnpushedCommits { name }) if *name == self.branch)
    }
}

fn next_seq() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Runs the two effects of 40 §7.2 whose inputs changed since they last ran.
fn sync(s: &mut AppState, b: &Bridge<AppState>) {
    let st = &mut s.guide.dialog;
    if !st.open {
        return;
    }
    // 1. branch info
    let branch = (st.can_generate && st.tab == GuideTab::Branch && !st.branch.is_empty()).then(|| st.branch.clone());
    if branch != st.asked_branch {
        st.asked_branch = branch.clone();
        st.branch_seq = next_seq();
        if let Some(branch) = branch {
            st.info_error.clear();
            let (seq, repo, again) = (st.branch_seq, st.repo.clone(), b.clone());
            b.command(
                async move { sloppy_ai::get_branch(&repo, &branch).await },
                move |s, _, r| {
                    let st = &mut s.guide.dialog;
                    if st.branch_seq != seq {
                        return;
                    }
                    match r {
                        Ok(v) => st.info = Some(v),
                        Err(e) => {
                            st.info = None;
                            st.info_error = e.to_string();
                        }
                    }
                    sync(s, &again);
                },
            );
        }
    }
    // 2. range info: a stale range never drives Open or Generate
    let target = st.target();
    if st.asked_target.as_ref() != Some(&target) {
        st.asked_target = Some(target.clone());
        st.range = None;
        st.range_error.clear();
        st.range_seq = next_seq();
        if let (true, Some((start, stop))) = (st.can_generate, target) {
            let (seq, repo, follow_b) = (st.range_seq, st.repo.clone(), b.clone());
            let follow_repo = repo.clone();
            b.command(
                async move { sloppy_ai::get_range(&repo, &start, &stop).await },
                move |s, _, r| {
                    if s.guide.dialog.range_seq != seq {
                        return;
                    }
                    match r {
                        Ok(v) => {
                            let follow = v.running && !s.guide.job.running;
                            let range = GuideRange {
                                repo: follow_repo,
                                start: v.start.clone(),
                                stop: v.stop.clone(),
                            };
                            let commits = v.commits.len();
                            s.guide.dialog.range = Some(v);
                            if let (true, Some(on_open)) = (follow, s.guide.dialog.on_open.clone()) {
                                let ondone = open_if_still(s, &follow_b, on_open);
                                s.guide.job.follow(&follow_b, range, commits, ondone);
                            }
                        }
                        Err(e) => s.guide.dialog.range_error = e.to_string(),
                    }
                },
            );
        }
    }
}

/// `invalidate_all`: the open dialog asks for its branch and range again.
pub(crate) fn refresh(s: &mut AppState, b: &Bridge<AppState>) {
    let st = &mut s.guide.dialog;
    st.asked_branch = None;
    st.asked_target = None;
    sync(s, b);
}

/// A handler that changes the dialog's state, then lets the effects catch up.
fn act(b: &Bridge<AppState>, f: impl Fn(&mut DialogState) + 'static) -> impl Fn(&mut AppState, &mut Tx) + 'static {
    let b = b.clone();
    move |s, _| {
        f(&mut s.guide.dialog);
        sync(s, &b);
    }
}

fn close(s: &mut AppState, tx: &mut Tx, on_close: &Action) {
    s.guide.dialog = DialogState::default();
    on_close(s, tx);
}

/// An error line: a 6 px `del` dot and the message.
fn failure_line(msg: &str, font: TextStyle) -> El {
    let t = t();
    row()
        .gap(6.0)
        .items_center()
        .child(el().size(6.0, 6.0).radius(3.0).fill(t.del).a11y_hidden())
        .child(text(msg).font(font).color(t.del).wrap_anywhere().shrink().min_w(0.0))
}

/// Rune text has no alignment: a short line is centred by its row.
fn centered(line: El) -> El {
    row().w_full().center().child(line)
}

fn short(sha: &str) -> String {
    sha.chars().take(7).collect()
}

fn medium(look: Look) -> TextStyle {
    TextStyle {
        weight: 500.0,
        ..look.font()
    }
}

fn lg(variant: Variant) -> Look {
    Look {
        variant,
        size: Size::Lg,
        ..Look::default()
    }
}

thread_local! {
    /// the `Saved` count for `saved_count`, which Segmented takes as a plain fn
    static SAVED: Cell<usize> = const { Cell::new(0) };
}

fn saved_count(o: &Opt<DialogView>) -> El {
    let n = SAVED.get();
    if o.value != DialogView::Saved || n == 0 {
        return el();
    }
    text(n.to_string()).font(ty::META.features(ty::TNUM)).color(t().faint)
}

/// The modal, a layer over the page while open (40 §7.2).
pub fn guide_dialog(s: &AppState, b: &Bridge<AppState>, p: GuideDialogProps) -> [El; 2] {
    // a layer of its own: the page's shortcuts are off under it
    let _layer = s.actions.push_layer();
    let t = t();
    let fresh;
    let st = if s.guide.dialog.open {
        &s.guide.dialog
    } else {
        fresh = DialogState::opening(p.repo, &p.initial, p.can_generate, p.onscreen, p.on_open.clone());
        &fresh
    };
    let job = &s.guide.job;
    let on_close = p.on_close.clone();
    let close_with: Action = Rc::new(move |s, tx| close(s, tx, &on_close));

    // header
    let mut header = row().justify_between().items_center().gap(16.0).px(16.0).py(12.0);
    header = if p.onscreen {
        header.child(text("Review guide").font(ty::DIALOG_TITLE).color(t.fg).px(4.0))
    } else {
        let opt = |value, label: &str| Opt {
            value,
            label: label.into(),
            title: None,
        };
        let mut views = Segmented::new(
            vec![opt(DialogView::New, "New guide"), opt(DialogView::Saved, "Saved")],
            st.view,
            Rc::new(|s: &mut AppState, _: &mut Tx, v| s.guide.dialog.view = v),
        );
        views.ghost = true;
        views.label = Some("Guides".into());
        views.after = Some(saved_count);
        SAVED.set(p.guides.len());
        header.child(segmented(views))
    };
    let ghost = Look {
        variant: Variant::Ghost,
        icon: true,
        ..Look::default()
    };
    let x = close_with.clone();
    header = header.child(
        button(ghost)
            .key("guide-dialog/close")
            .label("Close")
            .child(ghost.icon(Icon::Close, 14.0))
            .on_press_tx(move |s: &mut AppState, tx: &mut Tx| x(s, tx)),
    );

    let mut panel = col()
        .key("guide-dialog")
        .w(576.0)
        .radius(t.radius(Radius::Xxl))
        .border(1.0, t.line)
        .fill(t.surface)
        .box_shadow(rune::Shadow {
            x: 0.0,
            y: 24.0,
            blur: 80.0,
            spread: -24.0,
            color: alpha(Color::BLACK, 35.0),
            inset: false,
        })
        .child(header)
        .child(rule());
    if let Some([w, _]) = layout_size("root") {
        panel = panel.max_w((w - 32.0).max(0.0));
    }
    // switching tabs keeps its height; onscreen the card sizes to its content, so nothing in it may grow (a grown
    // child's basis is 0 and it would collapse, its content spilling out of the card)
    let fill = |e: El| if p.onscreen { e } else { e.grow(1.0).min_h(0.0) };
    if !p.onscreen {
        panel = panel.h(512.0);
    }

    panel = if st.view == DialogView::Saved {
        let body = if p.guides.is_empty() {
            centered(text("No saved guides yet.").font(ty::UI).color(t.faint))
                .px(8.0)
                .py(24.0)
        } else {
            saved_guides(
                s,
                b,
                SavedGuidesProps {
                    guides: p.guides,
                    repo: p.repo,
                    on_navigate: close_with.clone(),
                },
            )
        };
        panel.child(
            fill(col().key("guide-dialog/saved"))
                .px(12.0)
                .py(8.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(body),
        )
    } else if !p.can_generate {
        let more = if p.guides.is_empty() {
            ""
        } else {
            ", or open a saved one"
        };
        panel.child(
            text(format!(
                "This repo has no commit history to guide yet. Open a repo with commits to generate a guide{more}."
            ))
            .font(ty::ROW)
            .color(t.muted)
            .wrap()
            .px(20.0)
            .py(16.0),
        )
    } else if job.running {
        let look = lg(Variant::Danger);
        panel
            .child(fill(col()).padding(20.0).child(guide_running(s, t.surface)))
            .child(rule())
            .child(
                row()
                    .justify_between()
                    .items_center()
                    .gap(8.0)
                    .px(20.0)
                    .py(12.0)
                    .child(
                        text("Closing keeps it running in the background.")
                            .font(ty::SMALL)
                            .color(t.faint),
                    )
                    .child(
                        button(look)
                            .key("guide-dialog/cancel")
                            .child(look.label("Cancel").font(medium(look)))
                            .on_press(|s: &mut AppState| s.guide.job.cancel()),
                    ),
            )
    } else {
        panel
            .child(fill(new_guide(s, b, &p, st)))
            .child(rule())
            .child(footer(b, &p, st, &close_with))
    };

    let dismiss = close_with;
    // GAP(D4-WP6-1): Escape / backdrop dismiss gets no Tx from Rune
    let panel = panel
        .modal(true, move |s: &mut AppState| dismiss(s, &mut Tx::default()))
        .on_layout({
            let (b, repo, initial, can_generate, onscreen, on_open) = (
                b.clone(),
                p.repo.to_owned(),
                p.initial.clone(),
                p.can_generate,
                p.onscreen,
                p.on_open.clone(),
            );
            move |s: &mut AppState, _| {
                if s.guide.dialog.open {
                    return;
                }
                s.guide.dialog = DialogState::opening(&repo, &initial, can_generate, onscreen, on_open.clone());
                s.guide.dialog.open = true;
                sync(s, &b);
            }
        });
    // over every raised page layer (the sticky band); the old `backdrop-blur-[2px]`
    modal_layer("guide-dialog", 2.0, el().center().child(panel))
}

/// Body (4): intro, tab and pickers, the Branch or Range box, errors.
fn new_guide(s: &AppState, b: &Bridge<AppState>, p: &GuideDialogProps, st: &DialogState) -> El {
    let t = t();
    let mut body = col().gap(16.0).px(20.0).py(16.0).child(
        text("Your selected agent reads the commits and splits the change into sections to review in order.")
            .font(ty::UI)
            .color(t.muted)
            .wrap(),
    );

    if !p.onscreen {
        let opt = |value, label: &str| Opt {
            value,
            label: label.into(),
            title: None,
        };
        let set_tab = act(b, |_| {});
        let mut tabs = Segmented::new(
            vec![opt(GuideTab::Branch, "Branch"), opt(GuideTab::Range, "Range")],
            st.tab,
            Rc::new(move |s: &mut AppState, tx: &mut Tx, next| {
                let d = &mut s.guide.dialog;
                // the range starts out as whatever the branch covered
                if next == GuideTab::Range
                    && let Some((start, stop)) = d.target()
                {
                    (d.start, d.stop) = (start, stop);
                }
                d.tab = next;
                set_tab(s, tx);
            }),
        );
        tabs.size = Size::Lg;
        tabs.label = Some("Guide".into());
        let mut line = row().gap(8.0).items_center().child(segmented(tabs));
        if st.tab == GuideTab::Branch {
            let pick = Rc::new(act_with(b, |d, v| {
                d.branch = v;
                (d.first, d.last) = (None, None);
            }));
            line = line.child(ref_picker(
                s,
                "guide-branch",
                RefPickerProps {
                    label: "branch".into(),
                    value: st.branch.clone(),
                    only: Some(vec![RefTab::Branches]),
                    placeholder: "Filter branches".into(),
                    ..refs(p, pick)
                },
            ));
        }
        body = body.child(line);
    }

    if st.tab == GuideTab::Branch {
        body = body.child(branch_box(s, b, st));
    } else {
        if !p.onscreen {
            let start = Rc::new(act_with(b, |d, v| d.start = v));
            let stop = Rc::new(act_with(b, |d, v| d.stop = v));
            body = body.child(
                row()
                    .gap(8.0)
                    .items_center()
                    .child(ref_picker(
                        s,
                        "guide-start",
                        RefPickerProps {
                            label: "start".into(),
                            value: st.start.clone(),
                            ..refs(p, start)
                        },
                    ))
                    .child(icon(Icon::ArrowRight, 14.0, t.faint))
                    .child(ref_picker(
                        s,
                        "guide-stop",
                        RefPickerProps {
                            label: "stop".into(),
                            value: st.stop.clone(),
                            ..refs(p, stop)
                        },
                    )),
            );
        }
        body = body.child(range_box(st));
    }
    if st.tab == GuideTab::Branch && !st.range_error.is_empty() {
        body = body.child(failure_line(&st.range_error, ty::UI));
    }
    if !s.guide.job.failure.is_empty() {
        body = body.child(failure_line(&s.guide.job.failure, ty::UI));
    }
    body
}

/// [`act`] for a picker's chosen value.
fn act_with(
    b: &Bridge<AppState>,
    f: impl Fn(&mut DialogState, String) + 'static,
) -> impl Fn(&mut AppState, &mut Tx, String) + 'static {
    let b = b.clone();
    move |s, _, v| {
        f(&mut s.guide.dialog, v);
        sync(s, &b);
    }
}

/// A RefPicker over the dialog's branches and commits.
fn refs(p: &GuideDialogProps, on_select: Rc<dyn Fn(&mut AppState, &mut Tx, String)>) -> RefPickerProps {
    RefPickerProps {
        label: String::new(),
        compact: false,
        value: String::new(),
        fallback: String::new(),
        branches: p.branches.to_vec(),
        commits: p.commits.to_vec(),
        more: vec![],
        more_label: String::new(),
        prs: vec![],
        only: None,
        placeholder: "Filter, or type any revision".into(),
        on_select,
    }
}

fn boxed() -> El {
    let t = t();
    col()
        .radius(t.radius(Radius::Xl))
        .border(1.0, t.line)
        .clip_rounded(t.radius(Radius::Xl))
}

fn branch_box(s: &AppState, b: &Bridge<AppState>, st: &DialogState) -> El {
    let t = t();
    let note = |s: &str| text(s).font(ty::SMALL).color(t.muted).px(12.0).py(10.0);
    let inner = match &st.info {
        _ if st.branch_needs_range() => {
            let lead = "No unpushed commits on ";
            row()
                .gap(12.0)
                .padding(16.0)
                .items_start()
                .child(
                    row()
                        .size(32.0, 32.0)
                        .center()
                        .radius(t.radius(Radius::Lg))
                        .border(1.0, t.line)
                        .fill(t.subtle)
                        .child(icon(Icon::Branch, 16.0, t.muted))
                        .a11y_hidden(),
                )
                .child(
                    col()
                        .shrink()
                        .min_w(0.0)
                        .child(
                            rich(
                                format!("{lead}{}", st.branch),
                                vec![Span::new(lead.len(), lead.len() + st.branch.len()).mono()],
                            )
                            .font(TextStyle { weight: 500.0, ..ty::ROW })
                            .color(t.fg),
                        )
                        .child(
                            text(
                                "Choose a commit range to create a guide from changes already in this branch’s history.",
                            )
                            .font(ty::UI.lh(12.0 * ty::LEADING_RELAXED))
                            .color(t.muted)
                            .wrap()
                            .max_w(384.0)
                            .mt(4.0),
                        ),
                )
        }
        _ if !st.info_error.is_empty() => failure_line(&st.info_error, ty::SMALL).px(12.0).py(10.0),
        Some(BranchStatus::Ready(info)) if info.name == st.branch => {
            let mut from = row()
                .gap(6.0)
                .items_center()
                .px(12.0)
                .py(8.0)
                .child(text("from").font(ty::SMALL).color(t.faint))
                .child(text(info.base.clone()).font(ty::SMALL.mono()).color(t.fg))
                .child(text(short(&info.merge_base)).font(ty::SMALL.mono()).color(t.accent));
            if info.merged {
                from = from.child(
                    row()
                        .radius(t.radius(Radius::Sm))
                        .border(1.0, t.line)
                        .px(4.0)
                        .child(text("merged").font(ty::TINY).color(t.muted)),
                );
            }
            let select = b.clone();
            col().child(from).child(rule()).child(commit_list(
                s,
                "guide-dialog",
                CommitListProps {
                    commits: info.commits.clone(),
                    first: st.first.clone(),
                    last: st.last.clone(),
                    name: None,
                    can_show_all: true,
                    fill: false,
                    on_select: Rc::new(move |s: &mut AppState, _: &mut Tx, a, z| {
                        (s.guide.dialog.first, s.guide.dialog.last) = (a, z);
                        sync(s, &select);
                    }),
                },
            ))
        }
        _ => note("Loading commits…"),
    };
    boxed().child(inner)
}

fn range_box(st: &DialogState) -> El {
    let t = t();
    let mut header = row().justify_between().items_center().gap(8.0).px(12.0).py(8.0);
    header = match &st.range {
        _ if !st.range_error.is_empty() => header.child(failure_line(&st.range_error, ty::SMALL)),
        Some(r) => {
            let n = r.commits.len();
            header
                .child(
                    text(format!("{n} {} in range", if n == 1 { "commit" } else { "commits" }))
                        .font(ty::SMALL)
                        .color(t.muted),
                )
                .child(
                    text(format!("{}..{}", short(&r.start), short(&r.stop)))
                        .font(ty::SMALL.mono())
                        .color(t.faint),
                )
        }
        None => header.child(text("Loading commits…").font(ty::SMALL).color(t.muted)),
    };
    let mut out = boxed().child(header).child(rule());
    if let Some(r) = &st.range {
        // the commits come in after the dialog opens: they fade in under their count (40 §10)
        let mut list = col()
            .key("guide-dialog/commits")
            .max_h(176.0)
            .padding(4.0)
            .scroll(ScrollSpec { stick_bottom: false });
        if r.commits.is_empty() {
            list = list.child(
                centered(
                    text("No commits between these two points. Is start an ancestor of stop?")
                        .font(ty::UI)
                        .color(t.faint)
                        .wrap(),
                )
                .px(8.0)
                .py(12.0),
            );
        }
        for c in &r.commits {
            list = list.child(
                row()
                    .gap(10.0)
                    .items_center()
                    .radius(t.radius(Radius::Lg))
                    .px(8.0)
                    .py(4.0)
                    .child(text(c.sha.clone()).font(ty::META.mono()).color(t.accent))
                    .child(
                        text(c.subject.clone())
                            .font(ty::UI)
                            .color(t.fg)
                            .truncate()
                            .grow(1.0)
                            .min_w(0.0),
                    )
                    .child(text(ago(&c.date)).font(ty::META.features(ty::TNUM)).color(t.faint)),
            );
        }
        out = out.child(list);
    }
    out
}

/// Footer (5), under the new-guide body only.
fn footer(b: &Bridge<AppState>, p: &GuideDialogProps, st: &DialogState, close_with: &Action) -> El {
    let mut out = row().justify_end().items_center().gap(8.0).px(20.0).py(12.0);
    if st.tab == GuideTab::Branch && st.branch_needs_range() {
        let look = lg(Variant::Solid);
        // a first commit's parent resolves to the empty tree, so this works for one-commit branches too
        let choose = act(b, |d| {
            (d.start, d.stop) = (format!("{}^", d.branch), d.branch.clone());
            d.tab = GuideTab::Range;
        });
        return out.child(
            button(look)
                .key("guide-dialog/choose-range")
                .child(look.label("Choose a commit range"))
                .child(look.icon(Icon::ArrowRight, 14.0))
                .on_press_tx(choose),
        );
    }
    let range = st.range.as_ref();
    if let Some(r) = range.filter(|r| r.has_guide) {
        let look = lg(Variant::Outline);
        let (start, stop, close_with, on_open) =
            (r.start.clone(), r.stop.clone(), close_with.clone(), p.on_open.clone());
        out = out.child(
            button(look)
                .key("guide-dialog/open")
                .child(look.label("Open existing guide").font(medium(look)))
                .on_press_tx(move |s: &mut AppState, tx: &mut Tx| {
                    close_with(s, tx);
                    on_open(s, tx, &start, &stop);
                }),
        );
    }
    let look = lg(Variant::Solid);
    let label = if range.is_some_and(|r| r.has_guide) {
        "Regenerate"
    } else {
        "Generate guide"
    };
    let off = st.target().is_none() || range.is_none_or(|r| r.commits.is_empty());
    let generate = {
        let (b, repo, pr, close_with, on_open) = (
            b.clone(),
            p.repo.to_owned(),
            p.pr,
            close_with.clone(),
            p.on_open.clone(),
        );
        move |s: &mut AppState, tx: &mut Tx| {
            let d = &s.guide.dialog;
            let (Some((start, stop)), Some(r)) = (d.target(), &d.range) else {
                return;
            };
            let request = GuideRequest {
                repo: repo.clone(),
                start,
                stop,
                pr,
            };
            let resolved = Resolved {
                start: r.start.clone(),
                stop: r.stop.clone(),
                commits: r.commits.len(),
            };
            let ondone = open_if_still(s, &b, on_open.clone());
            s.guide.job.generate(&b, request, resolved, ondone);
            // the dialog closes; the progress shows on the page while the agent writes
            close_with(s, tx);
        }
    };
    let mut go = button(look).key("guide-dialog/generate").child(look.label(label));
    if !off {
        go = go.on_press_tx(generate);
    }
    out.child(disabled(go, off))
}
