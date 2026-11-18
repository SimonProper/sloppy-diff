//! owner: D7-WP7 — 70 §7.4: PrOverview

use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;
use std::rc::Rc;

use futures::FutureExt;

use rune::{Color, Cx, El, TextStyle, Tx, col, el, row, text};
use sloppy_core::types::{
    Check, CheckOutcome, Checks, DiffFile, Mergeable, PrState, PullRequest, ReviewThread, ReviewerState, Stack,
    VerdictEvent,
};

use super::actions::pr_actions;
use super::avatar::avatar;
use super::comment_field::{FieldAction, FieldProps, Run, comment_field};
use super::comments::comment;
use super::doc::gh_markdown;
use super::jump::jump_to_thread;
use super::merge::merge_panel;
use super::skeleton::{Tone, branches, card, meta_row, pill, title};
use super::started::{OnJump, started_threads};
use super::state::repo;
use crate::AppState;
use crate::nav::Location;
use crate::ui::shell::View;
use crate::ui::shell::page::switch_view;
use crate::ui::shell::pickers::rule;
use crate::ui::visual::current::t;
use crate::ui::visual::icons::{Icon, icon, icon_sw};
use crate::ui::visual::theme::Radius;
use crate::ui::visual::type_ as ty;

#[derive(Default)]
pub struct OverviewUi {
    pub checks_open: bool,
}

/// `{n} {one}` or `{n} {many}`.
fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The settled checks: `{p} passed · {s} skipped`, each only when there are any.
pub fn done_text(c: &Checks) -> String {
    let mut parts = Vec::new();
    if c.passed > 0 {
        parts.push(format!("{} passed", c.passed));
    }
    if c.skipped > 0 {
        parts.push(format!("{} skipped", c.skipped));
    }
    parts.join(" · ")
}

/// `took(s)`: `{s}s` under a minute, else `{m}m {s}s`.
pub fn took(seconds: f64) -> String {
    let s = seconds.round() as u64;
    if s < 60 {
        format!("{s}s")
    } else {
        format!("{}m {}s", s / 60, s % 60)
    }
}

/// The verdict words after the reviewers: approved, changes requested, commented, waiting (DISMISSED isn't counted).
pub fn verdicts(pr: &PullRequest) -> String {
    let count = |st: ReviewerState| pr.reviewers.iter().filter(|r| r.state == st).count();
    [
        (ReviewerState::Approved, "approved"),
        (ReviewerState::ChangesRequested, "changes requested"),
        (ReviewerState::Commented, "commented"),
        (ReviewerState::Requested, "waiting"),
    ]
    .iter()
    .filter_map(|&(st, word)| Some(count(st)).filter(|&n| n > 0).map(|n| format!("{n} {word}")))
    .collect::<Vec<_>>()
    .join(" · ")
}

/// The Activity count: comments with something said (or no verdict), plus each one's threads' comments.
pub fn activity_total(pr: &PullRequest) -> usize {
    let by_id: HashMap<&str, &ReviewThread> = pr.threads.iter().map(|t| (t.id.as_str(), t)).collect();
    pr.comments
        .iter()
        .map(|c| {
            let own = usize::from(c.review.is_none() || !c.body.trim().is_empty());
            let threads: usize = c
                .threads
                .iter()
                .flatten()
                .filter_map(|id| by_id.get(id.as_str()))
                .map(|t| t.comments.len())
                .sum();
            own + threads
        })
        .sum()
}

/// The branch line of the status strip (only while open): text and whether it's a warning colour.
pub fn branch_line(pr: &PullRequest) -> Option<(String, BranchTone)> {
    if pr.state != PrState::Open {
        return None;
    }
    if pr.mergeable == Mergeable::Conflicting {
        return Some((format!("Conflicts with {}", pr.base_ref_name), BranchTone::Del));
    }
    match pr.behind? {
        0 => Some((format!("Up to date with {}", pr.base_ref_name), BranchTone::Muted)),
        n => Some((
            format!(
                "{} behind {}",
                plural(n as usize, "commit", "commits"),
                pr.base_ref_name
            ),
            BranchTone::Mod,
        )),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchTone {
    Del,
    Muted,
    Mod,
}

/// One of `reviewing`'s verdict buttons beside the comment field.
#[derive(Debug, Clone, PartialEq)]
pub struct Verdict {
    pub label: &'static str,
    pub title: String,
    pub event: VerdictEvent,
    /// hover colour: Some(true) del, Some(false) add
    pub del: Option<bool>,
}

/// 70 §7.4 `reviewing`: empty unless open; GitHub won't take a verdict on your own PR.
pub fn reviewing(pr: &PullRequest) -> Vec<Verdict> {
    if pr.state != PrState::Open {
        return Vec::new();
    }
    let k: usize = pr
        .threads
        .iter()
        .flat_map(|t| &t.comments)
        .filter(|c| c.pending)
        .count();
    let yours = if k > 0 {
        format!(" with your {}", plural(k, "pending comment", "pending comments"))
    } else {
        String::new()
    };
    let mut out = Vec::new();
    if pr.pending_review_id.is_some() {
        out.push(Verdict {
            label: "Submit review",
            title: format!("Submits your review{yours}, what’s typed its summary"),
            event: VerdictEvent::Comment,
            del: None,
        });
    }
    if !pr.mine {
        out.push(Verdict {
            label: "Request changes",
            title: format!("Requests changes{yours}, what’s typed says which"),
            event: VerdictEvent::RequestChanges,
            del: Some(true),
        });
        out.push(Verdict {
            label: "Approve",
            title: format!("Approves{yours}, what’s typed its summary"),
            event: VerdictEvent::Approve,
            del: Some(false),
        });
    }
    out
}

/// D1 places it in the overview view.
/// `href` is where another pull request opens (a layer of this one's stack).
pub fn pr_overview(
    s: &AppState,
    cx: &mut Cx<AppState>,
    pr: &PullRequest,
    files: &[DiffFile],
    href: &Rc<dyn Fn(u64) -> Location>,
) -> El {
    let mut root = col()
        .key("pr-overview")
        .w_full()
        .max_w(896.0)
        .self_center()
        .gap(24.0)
        .child(header(s, cx, pr, href));
    // a stacked one doesn't merge from here (`pr_actions`)
    if s.pr.merge.form.is_some() && pr.state == PrState::Open && !pr.is_draft && pr.stack.is_none() {
        root = root.child(merge_panel(s, cx, pr));
    }
    if let Some(c) = &pr.checks {
        root = root.child(checks_section(s, c));
    }
    root.child(activity(s, cx, pr, files))
}

fn status_pill(pr: &PullRequest) -> El {
    state_pill(pr.state, pr.is_draft)
}

fn state_pill(state: PrState, is_draft: bool) -> El {
    let t = t();
    let font = TextStyle {
        weight: 500.0,
        ..ty::EYEBROW
    };
    let draft = is_draft && state == PrState::Open;
    let (label, tone) = match state {
        _ if draft => ("Draft", Tone::Plain),
        PrState::Open => ("Open", Tone::Of(t.add)),
        PrState::Merged => ("Merged", Tone::Of(t.r#move)),
        PrState::Closed => ("Closed", Tone::Of(t.del)),
    };
    pill(label, tone, font)
}

/// The gh stack this pull request is a layer of, bottom first: each layer's state, its title where the open
/// list has it (a merged one isn't listed: its branch then) and its number. The others open on a press.
fn stack_section(s: &AppState, pr: &PullRequest, stack: &Stack, href: &Rc<dyn Fn(u64) -> Location>) -> El {
    let t = t();
    let listed = s
        .shell
        .strip
        .prs
        .current
        .as_ref()
        .and_then(|p| p.as_deref())
        .unwrap_or(&[]);
    let size = stack.layers.len();
    let at = stack.position(pr.number).unwrap_or(0);
    let lead = format!("Stack #{} ", stack.number);
    let all = format!("{lead}· layer {at} of {size}, lands on {}", stack.base_ref_name);
    let end = all.len();
    let heading = rune::rich(all, vec![rune::Span::new(lead.len(), end).weight(400.0).color(t.faint)])
        .font(TextStyle {
            weight: 500.0,
            ..ty::UI
        })
        .color(t.muted)
        .px(12.0)
        .pb(4.0);
    let mut rows = col().key("pr-stack").px(8.0).py(10.0).child(heading);
    for (i, l) in stack.layers.iter().enumerate() {
        let here = l.number == pr.number;
        let weight = if here { 500.0 } else { 400.0 };
        let font = TextStyle { weight, ..ty::UI };
        let name = match listed.iter().find(|p| p.number == l.number) {
            _ if here => text(pr.title.clone()).font(font),
            Some(p) => text(p.title.trim().to_owned()).font(font),
            None => text(l.head_ref_name.clone()).font(ty::META.mono()),
        };
        let mut r = row()
            .key(format!("pr-stack/{}", l.number))
            .center_y()
            .gap(8.0)
            .px(12.0)
            .py(5.0)
            .radius(t.radius(Radius::Lg))
            .child(
                text((i + 1).to_string())
                    .font(ty::META.features(ty::TNUM))
                    .color(t.faint)
                    .w(rune::text::advance("00", ty::META.features(ty::TNUM))),
            )
            // the pills in a column of their own width, so the names start at one x
            .child(row().w(52.0).child(state_pill(l.state, l.is_draft)))
            .child(
                name.color(if here { t.fg } else { t.muted })
                    .truncate()
                    .min_w(0.0)
                    .grow(1.0),
            )
            .child(
                text(format!("#{}", l.number))
                    .font(ty::UI.features(ty::TNUM))
                    .color(t.faint)
                    .shrink(),
            );
        if here {
            r = r
                .fill(t.subtle)
                .label(format!("Layer {} of {size}, this pull request", i + 1));
        } else {
            let to = href(l.number);
            r = r
                .role("link")
                .hover(t.subtle)
                .on_press_tx(move |s: &mut AppState, tx: &mut Tx| super::list::go(s, tx, to.clone()));
        }
        rows = rows.child(r);
    }
    rows
}

fn header(s: &AppState, cx: &mut Cx<AppState>, pr: &PullRequest, href: &Rc<dyn Fn(u64) -> Location>) -> El {
    let t = t();
    let meta = meta_row()
        .child(status_pill(pr))
        .child(
            row()
                .gap(6.0)
                .center_y()
                .child(avatar(s, cx, &pr.avatar, 16.0))
                .child(text(pr.author.clone()).font(ty::SMALL).color(t.muted)),
        )
        .child(text("·").font(ty::SMALL).color(t.faint))
        .child(branches(&pr.base_ref_name, &pr.head_ref_name));
    let mut body = col().padding(20.0).child(title(&pr.title, pr.number)).child(meta);
    if !pr.body_md.is_empty() {
        body = body.child(col().mt(16.0).child(gh_markdown(s, cx, &pr.body_md, 13.0)));
    }
    let mut c = card().child(body);
    if let Some(stack) = &pr.stack {
        c = c.child(rule()).child(stack_section(s, pr, stack, href));
    }
    let shown = !pr.reviewers.is_empty()
        || pr.checks.is_some()
        || branch_line(pr).is_some()
        || !pr.issues.is_empty()
        || pr.can_edit
        || pr.can_merge;
    if shown {
        c = c.child(rule()).child(status_strip(s, cx, pr));
    }
    c
}

/// A press that opens `url` in the browser (70 §7.0 links).
fn link(el: El, url: String) -> El {
    el.role("link")
        .on_press_tx(move |_: &mut AppState, tx: &mut Tx| drop(tx.open_url(&url)))
}

fn status_strip(s: &AppState, cx: &mut Cx<AppState>, pr: &PullRequest) -> El {
    let t = t();
    let font = ty::UI;
    let mut strip = row()
        .flex_wrap()
        .gaps(8.0, 20.0)
        .center_y()
        .px(20.0)
        .py(10.0)
        .fill(t.subtle);
    if !pr.reviewers.is_empty() {
        let mut faces = row().center_y();
        for (i, r) in pr.reviewers.iter().enumerate() {
            let said = match r.state {
                ReviewerState::Requested => "review requested".to_owned(),
                // the wire name, lower-cased, its first '_' a space: `changes requested`
                st => serde_json::to_value(st)
                    .ok()
                    .and_then(|v| v.as_str().map(|w| w.to_lowercase().replacen('_', " ", 1)))
                    .unwrap_or_default(),
            };
            let mut face = el()
                .help(format!("{}: {said}", r.name))
                .child(avatar(s, cx, &r.avatar, 16.0));
            if r.state == ReviewerState::Requested {
                face = face.opacity(0.5);
            }
            let badge = match r.state {
                ReviewerState::Approved => Some((Icon::Check, t.add)),
                ReviewerState::ChangesRequested => Some((Icon::Close, t.del)),
                _ => None,
            };
            if let Some((i, c)) = badge {
                face = face.child(
                    el().absolute(10.0, 10.0)
                        .size(10.0, 10.0)
                        .radius(5.0)
                        .fill(t.canvas)
                        .center()
                        .child(icon_sw(i, 10.0, c, 2.5)),
                );
            }
            faces = faces.child(if i > 0 { face.ml(-4.0) } else { face });
        }
        strip = strip.child(
            row()
                .gap(8.0)
                .center_y()
                .child(faces)
                .child(text(verdicts(pr)).font(font).color(t.muted)),
        );
    }
    if let Some(c) = &pr.checks {
        let colour = if c.failing > 0 {
            t.del
        } else if c.running > 0 {
            t.r#mod
        } else {
            t.faint
        };
        let mut l = row()
            .gap(6.0)
            .center_y()
            .hover_group()
            .child(icon(Icon::Checklist, 14.0, colour));
        if c.failing > 0 {
            l = l.child(text(format!("{} failing", c.failing)).font(font).color(t.del));
        }
        if c.running > 0 {
            l = l.child(text(format!("{} running", c.running)).font(font).color(t.r#mod));
        }
        l = l.child(text(done_text(c)).font(font).color(t.muted).group_color(t.fg));
        strip = strip.child(link(l, format!("{}/checks", pr.url)));
    }
    if let Some((line, tone)) = branch_line(pr) {
        let (c, ic) = match tone {
            BranchTone::Del => (t.del, t.del),
            BranchTone::Mod => (t.r#mod, t.r#mod),
            BranchTone::Muted => (t.muted, t.faint),
        };
        strip = strip.child(
            row()
                .gap(6.0)
                .center_y()
                .child(icon(Icon::Branch, 14.0, ic))
                .child(text(line).font(font).color(c)),
        );
    }
    for issue in &pr.issues {
        let all = format!("Closes #{}", issue.number);
        let l = row()
            .gap(6.0)
            .center_y()
            .help(issue.title.clone())
            .child(icon(Icon::Issue, 14.0, t.faint))
            .child(
                rune::rich(
                    all,
                    vec![
                        rune::Span::new(7, 7 + 1 + issue.number.to_string().len())
                            .mono()
                            .size(11.0)
                            .color(t.fg),
                    ],
                )
                .font(font)
                .color(t.muted),
            );
        strip = strip.child(link(l, issue.url.clone()));
    }
    strip.child(row().grow(1.0).min_w(0.0).justify_end().child(pr_actions(s, cx, pr)))
}

fn outcome(o: CheckOutcome) -> (Icon, Color, &'static str) {
    let t = t();
    match o {
        CheckOutcome::Failing => (Icon::Close, t.del, "failing"),
        CheckOutcome::Running => (Icon::Clock, t.r#mod, "running"),
        CheckOutcome::Passed => (Icon::Check, t.add, "passed"),
        CheckOutcome::Skipped => (Icon::Minus, t.faint, "skipped"),
    }
}

fn check_row(c: &Check) -> El {
    let t = t();
    let (i, colour, word) = outcome(c.outcome);
    let name = if c.workflow.is_empty() {
        text(c.name.clone())
    } else {
        let lead = format!("{} / ", c.workflow);
        let all = format!("{lead}{}", c.name);
        rune::rich(all, vec![rune::Span::new(0, lead.len()).color(t.faint)])
    };
    let r = row()
        .gap(8.0)
        .px(14.0)
        .py(8.0)
        .center_y()
        .child(icon(i, 14.0, colour))
        .child(name.font(ty::UI).color(t.fg).truncate().min_w(0.0).grow(1.0))
        .child(
            text(c.seconds.map_or_else(|| word.to_owned(), took))
                .font(ty::META.features(ty::TNUM))
                .color(t.faint)
                .shrink(),
        );
    if c.url.is_empty() {
        r
    } else {
        link(r.hover(t.subtle), c.url.clone())
    }
}

fn h2(label: &str, n: usize) -> El {
    let t = t();
    row()
        .px(4.0)
        .gap(4.0)
        .child(
            text(label.to_owned())
                .font(TextStyle {
                    weight: 500.0,
                    ..ty::UI
                })
                .color(t.muted)
                .role("heading"),
        )
        .child(text(n.to_string()).font(ty::UI.features(ty::TNUM)).color(t.faint))
}

fn divided(rows: Vec<El>) -> El {
    let mut c = col();
    for (i, r) in rows.into_iter().enumerate() {
        if i > 0 {
            c = c.child(rule());
        }
        c = c.child(r);
    }
    c
}

fn checks_section(s: &AppState, c: &Checks) -> El {
    let t = t();
    let open = s.pr.overview.checks_open;
    let settled = |o: CheckOutcome| matches!(o, CheckOutcome::Passed | CheckOutcome::Skipped);
    let mut rows: Vec<El> = c.runs.iter().filter(|r| !settled(r.outcome)).map(check_row).collect();
    if c.runs.iter().any(|r| settled(r.outcome)) {
        let toggle = row()
            .key("pr-checks-done")
            .role("button")
            .expanded(open)
            .gap(8.0)
            .px(14.0)
            .py(8.0)
            .center_y()
            .hover(t.subtle)
            .child(icon_sw(Icon::ChevronRight, 14.0, t.faint, 1.75).rotate(if open { FRAC_PI_2 } else { 0.0 }))
            .child(text(done_text(c)).font(ty::UI).color(t.muted))
            .on_press(|s: &mut AppState| s.pr.overview.checks_open = !s.pr.overview.checks_open);
        let mut done = col().child(toggle);
        if open {
            done = done.child(rule()).child(divided(
                c.runs.iter().filter(|r| settled(r.outcome)).map(check_row).collect(),
            ));
        }
        rows.push(done);
    }
    col()
        .key("pr-checks")
        .child(h2("Checks", c.runs.len()))
        .child(card().mt(12.0).child(divided(rows)))
}

fn activity(s: &AppState, cx: &mut Cx<AppState>, pr: &PullRequest, files: &[DiffFile]) -> El {
    let t = t();
    let mut list = col().mt(12.0).gap(12.0);
    // "Go to comment": the files view, then the thread (D1's part of §7.13)
    let on_jump: OnJump = Rc::new(|s: &mut AppState, tx: &mut Tx, thread: &ReviewThread| {
        let thread = thread.clone();
        let then = Box::new(move |s: &mut AppState, tx: &mut Tx| {
            let files = s.page.diff.payload.files.clone();
            jump_to_thread(s, tx, &thread, &files);
        });
        switch_view(s, tx, View::Files, Some(then));
    });
    for c in &pr.comments {
        let ids = c.threads.as_deref().unwrap_or_default();
        let said = !c.body_md.is_empty() || !ids.is_empty();
        let mut item = col()
            .key(format!("pr-comment/{}", c.id))
            .child(comment(s, cx, c, Some(ids.len())));
        if !ids.is_empty() {
            item = item.child(col().pl(28.0).child(started_threads(
                s,
                cx,
                &c.id,
                ids,
                &pr.threads,
                &pr.viewer_avatar,
                files,
                on_jump.clone(),
            )));
        }
        list = list.child(if said {
            let r = t.radius(Radius::Xxl);
            item.px(14.0).py(12.0).radius(r).border(1.0, t.line).fill(t.surface)
        } else {
            item.px(15.0)
        });
    }
    list = list.child(comment_field(s, cx, field(pr)));
    col()
        .key("pr-activity")
        .child(h2("Activity", activity_total(pr)))
        .child(list)
}

/// The overview's CommentField (§7.4): a comment on the PR, with the verdicts beside it. Each run is the gh write
/// alone; the field refreshes after it.
fn field(pr: &PullRequest) -> FieldProps {
    let t = t();
    let (n, id) = (pr.number, pr.id.clone());
    let on_send: Run = Rc::new(move |s: &mut AppState, body: String| {
        let (root, id) = (repo(s), id.clone());
        async move { sloppy_gh::add_comment(&root, n, &id, &body).await }.boxed()
    });
    let mut p = FieldProps::new(pr.id.clone(), on_send);
    p.avatar = Some(pr.viewer_avatar.clone());
    p.card = true;
    p.placeholder = Some("Leave a comment…".into());
    p.action = Some("Comment".into());
    p.hint = Some("⌘↵ to comment".into());
    p.actions = reviewing(pr)
        .into_iter()
        .map(|v| {
            let id = pr.id.clone();
            let event = v.event;
            let run: Run = Rc::new(move |s: &mut AppState, body: String| {
                let (root, id) = (repo(s), id.clone());
                async move { sloppy_gh::finish_review(&root, n, &id, event, &body).await }.boxed()
            });
            FieldAction {
                label: v.label.into(),
                title: v.title,
                tone: v.del.map(|d| if d { t.del } else { t.add }),
                run,
            }
        })
        .collect();
    p
}
