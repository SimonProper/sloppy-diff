//! The factory's overview: a field a flow is started from, and the repo's flows, each with where it is and
//! what's yours to do. The flows and what moves them are `sloppy_agents::factory`; this draws
//! `follow_flows(repo)` and calls its four commands.
//! A card says whose move it is first (`Turn`): its marker, its status and the pill of its stage are yours,
//! working or stopped, and the list has what's yours on top.

use std::collections::HashSet;
use std::rc::Rc;

use futures::StreamExt;
use rune::{Color, Cx, El, TextStyle, Tx, col, el, row, text};
use sloppy_agents::factory::{Flow, MAX_ROUNDS, Stage};
use sloppy_core::json::now_ms;
use sloppy_core::types::{SessionSummary, WorktreeStatus, time_ago};

use super::band::band;
use super::page::{Page, act, bridge, label, show};
use crate::AppState;
use crate::bridge::LiveQuery;
use crate::nav::{Location, Route};
use crate::ui::chat::composer;
use crate::ui::chat::editor::field::{ChatFieldOpts, EditorState, Frame, chat_field};
use crate::ui::shell::Nav;
use crate::ui::visual::primitives::depth;
use crate::ui::visual::{Depth, Look, Radius, Size, Spinner, Variant, alpha, button, spinner, t, ty};

/// The lines of a spec, a log or an error a card shows until it's asked for all of it.
const LINES: usize = 12;

/// `AgentsUi.factory`.
#[derive(Default)]
pub struct FactoryUi {
    /// `follow_flows(repo)`, for the repo in `flows_for`
    pub flows: LiveQuery<Vec<Flow>>,
    pub flows_for: Option<String>,
    pub field: EditorState,
    pub starting: bool,
    /// the flow whose spec is shown though it isn't waiting on it
    pub open: Option<String>,
    /// the blocks shown whole, by their key
    pub whole: HashSet<String>,
}

const STEPS: [(Stage, &str); 6] = [
    (Stage::Spec, "Spec"),
    (Stage::Approve, "Approval"),
    (Stage::Build, "Build"),
    (Stage::Checks, "Checks"),
    (Stage::Review, "Review"),
    (Stage::Ready, "Your review"),
];

/// Whose move a flow is, in the order the list has them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Turn {
    Yours,
    /// the factory's to move, with nothing moving it: it failed, or the app was closed under it
    Stopped,
    Working,
}

fn turn(f: &Flow, session: Option<&SessionSummary>) -> Turn {
    if f.stage.yours() {
        Turn::Yours
    } else if !f.running {
        Turn::Stopped
    } else if f.stage == Stage::Build && session.is_some_and(|x| x.waiting) {
        Turn::Yours
    } else {
        Turn::Working
    }
}

/// The repo's flows, followed while the page is this repo's.
pub fn follow(s: &mut AppState, repo: &str) {
    if s.agents.factory.flows_for.as_deref() == Some(repo) {
        return;
    }
    s.agents.factory.flows_for = Some(repo.to_string());
    let (b, repo) = (bridge(s), repo.to_string());
    b.live(
        s,
        |s| &mut s.agents.factory.flows,
        move |_| sloppy_agents::follow_flows(repo).boxed(),
    );
}

fn name_of(stage: Stage) -> &'static str {
    STEPS.iter().find(|(s, _)| *s == stage).map_or("", |(_, name)| name)
}

fn failing(f: &Flow) -> bool {
    f.checks.as_ref().is_some_and(|c| !c.ok)
}

/// What the card says of where it is.
fn says(f: &Flow, turn: Turn) -> String {
    let unfixed = match f.findings.len() {
        1 => "1 finding".to_string(),
        n => format!("{n} findings"),
    };
    match (turn, f.stage) {
        (Turn::Stopped, stage) => match &f.error {
            Some(e) => format!("Stopped at {}: {}", name_of(stage), sloppy_chat::first_line(e)),
            None => format!("Interrupted at {} when the app closed", name_of(stage)),
        },
        (_, Stage::Spec) => "Writing the spec".into(),
        (_, Stage::Approve) => "Spec ready for your approval".into(),
        (Turn::Yours, Stage::Build) => "Building, waiting for you in its session".into(),
        (_, Stage::Build) if f.round == 0 => "Building".into(),
        (_, Stage::Build) if failing(f) => format!("Fixing failed checks ({} of {MAX_ROUNDS})", f.round),
        (_, Stage::Build) => format!("Fixing {unfixed} ({} of {MAX_ROUNDS})", f.round),
        (_, Stage::Checks) => "Running the checks".into(),
        (_, Stage::Review) => "Being reviewed".into(),
        (_, Stage::Ready) if failing(f) => "Ready for your review, checks failing".into(),
        (_, Stage::Ready) if f.findings.is_empty() => "Ready for your review".into(),
        (_, Stage::Ready) => format!("Ready for your review, {unfixed} unfixed"),
    }
}

/// The worktree's changes in the diff: what its branch adds, once it has commits of its own.
fn review(s: &mut AppState, tx: &mut Tx, cwd: &str, branch: Option<&str>) {
    let mut to = Location::new(Route::Diff);
    to.set("repo", cwd);
    if let Some(b) = branch {
        to.set("branch", b);
    }
    let b = bridge(s);
    s.shell.navigate(to, Nav::default(), &b, tx);
}

fn weight(w: f32) -> TextStyle {
    TextStyle { weight: w, ..ty::META }
}

/// The stage it's at: solid when the move is yours, spinning while the factory works, red when it's stopped.
fn pill(name: &str, turn: Turn) -> El {
    let t = t();
    let (fill, ink) = match turn {
        Turn::Yours => (t.fg, t.surface),
        Turn::Working => (t.subtle, t.fg),
        Turn::Stopped => (alpha(t.del, 18.0), t.del),
    };
    let mut pill = row()
        .gap(6.0)
        .items_center()
        .px(8.0)
        .py(3.0)
        .radius(t.radius(Radius::Full))
        .fill(fill);
    if turn == Turn::Working {
        pill = pill.child(spinner(Spinner::Current, 9.0));
    }
    pill.child(text(name).font(weight(600.0)).color(ink))
}

/// A stage behind the one it's at, as it ended: checks that failed and findings left aren't ticked.
fn done(f: &Flow, stage: Stage, name: &str) -> El {
    let t = t();
    let (said, color) = match stage {
        Stage::Checks if f.checks.is_none() => ("No checks".to_string(), alpha(t.muted, 70.0)),
        Stage::Checks if failing(f) => (format!("✕ {name}"), t.del),
        Stage::Review if !f.findings.is_empty() => (format!("! {name}"), t.r#mod),
        _ => (format!("✓ {name}"), t.muted),
    };
    text(said).font(ty::META).color(color)
}

/// The stages in a line: the ones behind as they ended, the one it's at in its pill, the ones to come dimmed.
fn track(f: &Flow, turn: Turn) -> El {
    let t = t();
    let now = STEPS.iter().position(|(s, _)| *s == f.stage).unwrap_or(0);
    let mut line = row().gap(6.0).items_center();
    for (i, (stage, name)) in STEPS.iter().enumerate() {
        if i > 0 {
            line = line.child(el().size(10.0, 1.0).fill(alpha(t.muted, 40.0)));
        }
        line = line.child(match i.cmp(&now) {
            std::cmp::Ordering::Less => done(f, *stage, name),
            std::cmp::Ordering::Equal => pill(name, turn),
            std::cmp::Ordering::Greater => text(*name).font(ty::META).color(alpha(t.muted, 70.0)),
        });
    }
    line
}

/// One of the flow's commands, its error in the page's toast.
fn command(
    look: Look,
    key: String,
    name: &str,
    p: &Page,
    f: &Flow,
    run: fn(String, String) -> futures::future::BoxFuture<'static, sloppy_core::Result<()>>,
) -> El {
    let (repo, id) = (p.repo.clone(), f.id.clone());
    button(look)
        .key(key)
        .child(look.label(name))
        .on_press(move |s: &mut AppState| act(s, run(repo.clone(), id.clone()), |_, _, _| {}))
}

/// `LINES` of `body`, its first or its last, and how many more it has.
fn clamp(body: &str, end: bool) -> (String, usize) {
    let lines: Vec<&str> = body.lines().collect();
    if lines.len() <= LINES {
        return (body.to_string(), 0);
    }
    let kept = if end {
        &lines[lines.len() - LINES..]
    } else {
        &lines[..LINES]
    };
    (kept.join("\n"), lines.len() - LINES)
}

/// A titled part of the card, under a rule.
fn block(key: String, title: String, body: El) -> El {
    let t = t();
    col()
        .key(key)
        .w_full()
        .gap(6.0)
        .pt(12.0)
        .child(el().pin(Some(0.0), Some(0.0), Some(0.0), None).h(1.0).fill(t.line))
        .child(text(title).font(ty::EYEBROW).color(t.muted))
        .child(body)
}

/// A block of the flow's own text, `LINES` of it until it's asked for whole: a log's end, anything else's start.
fn prose(s: &AppState, key: String, title: &str, body: &str, font: TextStyle, color: Color, end: bool) -> El {
    let whole = s.agents.factory.whole.contains(&key);
    let (shown, more) = if whole { (body.to_string(), 0) } else { clamp(body, end) };
    let mut part = col()
        .w_full()
        .gap(6.0)
        .items_start()
        .child(text(shown).font(font).color(color).wrap_anywhere().w_full());
    if whole || more > 0 {
        let look = Look {
            variant: Variant::Ghost,
            size: Size::Xs,
            ..Look::default()
        };
        let toggled = key.clone();
        let name = match (whole, more) {
            (true, _) => "Show less".to_string(),
            (false, 1) => "Show all, 1 more line".to_string(),
            (false, n) => format!("Show all, {n} more lines"),
        };
        part = part.child(
            button(look)
                .key(format!("{key}/whole"))
                .child(look.label(name))
                .on_press(move |s: &mut AppState| {
                    let whole = &mut s.agents.factory.whole;
                    if !whole.remove(&toggled) {
                        whole.insert(toggled.clone());
                    }
                }),
        );
    }
    block(key, title.to_string(), part)
}

fn card(s: &AppState, p: &Page, f: &Flow) -> El {
    let t = t();
    let tree: Option<&WorktreeStatus> = p.trees.iter().find(|x| Some(&x.tree.path) == f.cwd.as_ref()).copied();
    let session = tree.and_then(|x| x.tree.sessions.iter().find(|x| Some(&x.id) == f.session.as_ref()));
    let turn = turn(f, session);
    let key = format!("factory/flow/{}", f.id);
    let ghost = Look {
        variant: Variant::Ghost,
        size: Size::Sm,
        ..Look::default()
    };
    let solid = Look {
        variant: Variant::Solid,
        ..ghost
    };

    // the same slot on every card, so their titles line up
    let marker = match turn {
        Turn::Yours => t.fg,
        Turn::Stopped => t.del,
        Turn::Working => alpha(t.muted, 60.0),
    };
    let place = match (tree, &f.cwd) {
        (Some(x), _) => label(x),
        (None, Some(_)) if p.snapshot.is_some() => "worktree removed".into(),
        (None, Some(_)) => String::new(),
        (None, None) => format!("from {}", f.base),
    };
    let age = time_ago(&f.created_at, now_ms());
    let beside = [place, age].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>();
    let head = row()
        .w_full()
        .min_w(0.0)
        .gap(8.0)
        .items_center()
        .child(
            row()
                .size(10.0, 10.0)
                .items_center()
                .justify_center()
                .child(el().size(6.0, 6.0).radius(3.0).fill(marker)),
        )
        // a long request gives way to where it's built
        .child(
            text(sloppy_chat::first_line(&f.request))
                .font(ty::TITLE_S)
                .color(t.fg)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(
            text(beside.join(" · "))
                .font(ty::META.mono())
                .color(t.muted)
                .truncate()
                .max_w(280.0),
        );
    let status = text(says(f, turn))
        .key(format!("{key}/status"))
        .font(ty::UI)
        .color(match turn {
            Turn::Stopped => t.del,
            Turn::Yours if f.stage == Stage::Ready && failing(f) => t.del,
            Turn::Yours => t.fg,
            Turn::Working => t.muted,
        })
        .truncate()
        .w_full()
        .pl(18.0);

    // what's yours to press first, straight under where it is; taking it off the list apart, on the right
    let mut actions = row().gap(6.0).items_center();
    if f.stage == Stage::Approve {
        actions = actions.child(command(
            solid,
            format!("{key}/approve"),
            "Approve the spec",
            p,
            f,
            |r, i| Box::pin(async move { sloppy_agents::approve_flow(&r, &i).await }),
        ));
        let (repo, id, request) = (p.repo.clone(), f.id.clone(), f.request.clone());
        actions = actions.child(
            button(ghost)
                .key(format!("{key}/revise"))
                .help("Puts the request back in the field to change it, and takes this flow off the list")
                .child(ghost.label("Revise the request"))
                .on_press(move |s: &mut AppState| {
                    s.agents.factory.field.set_value(&request);
                    s.agents.factory.field.focus();
                    let (repo, id) = (repo.clone(), id.clone());
                    act(
                        s,
                        async move { sloppy_agents::forget_flow(&repo, &id).await },
                        |_, _, _| {},
                    );
                }),
        );
    }
    if turn == Turn::Stopped {
        actions = actions.child(command(solid, format!("{key}/resume"), "Resume", p, f, |r, i| {
            Box::pin(async move { sloppy_agents::resume_flow(&r, &i).await })
        }));
    }
    if let (Some(cwd), true) = (f.cwd.clone(), f.stage == Stage::Ready) {
        let ahead = tree.filter(|x| x.sync.ahead_base.is_some_and(|n| n > 0));
        let branch = ahead.and_then(|x| x.tree.branch.clone());
        actions = actions.child(
            button(solid)
                .key(format!("{key}/review"))
                .child(solid.label("Review the changes"))
                .on_press_tx(move |s: &mut AppState, tx: &mut Tx| review(s, tx, &cwd, branch.as_deref())),
        );
    }
    if let Some(x) = session {
        // it's the one thing to press while the builder waits on you
        let look = if f.stage == Stage::Build && x.waiting {
            solid
        } else {
            ghost
        };
        let (repo, x) = (p.repo.clone(), x.clone());
        actions = actions.child(
            button(look)
                .key(format!("{key}/open"))
                .child(look.label("Open the session"))
                .on_press_tx(move |s: &mut AppState, tx: &mut Tx| show(s, tx, &repo, &x)),
        );
    }
    let shown = f.stage == Stage::Approve || s.agents.factory.open.as_ref() == Some(&f.id);
    if f.spec.is_some() && f.stage != Stage::Approve {
        let id = f.id.clone();
        let pressed = Look {
            pressed: shown,
            ..ghost
        };
        actions = actions.child(
            button(pressed)
                .key(format!("{key}/spec"))
                .child(pressed.label("Spec"))
                .on_press(move |s: &mut AppState| {
                    let open = &mut s.agents.factory.open;
                    *open = if open.as_ref() == Some(&id) {
                        None
                    } else {
                        Some(id.clone())
                    };
                }),
        );
    }
    let remove = if f.running { "Stop and remove" } else { "Remove" };
    let forget = command(ghost, format!("{key}/forget"), remove, p, f, |r, i| {
        Box::pin(async move { sloppy_agents::forget_flow(&r, &i).await })
    })
    .help("Takes it off this list. Its session and its worktree stay.");
    let actions = row()
        .w_full()
        .items_center()
        .child(actions)
        .child(el().grow(1.0))
        .child(forget);

    let mut card = col()
        .key(key.clone())
        .w_full()
        .gap(12.0)
        .padding(16.0)
        .radius(t.radius(Radius::Xl))
        .border(1.0, t.line)
        .fill(t.surface)
        .child(col().w_full().gap(4.0).child(head).child(status))
        .child(track(f, turn))
        .child(actions);
    if let Some(e) = &f.error {
        let title = "What stopped it";
        card = card.child(prose(s, format!("{key}/error"), title, e, ty::CODE, t.del, true));
    }
    // while the builder is fixing them, the log is its to read
    if let Some(c) = f.checks.as_ref().filter(|c| !c.ok && turn != Turn::Working) {
        let title = "The checks failed";
        card = card.child(prose(s, format!("{key}/checks"), title, &c.log, ty::CODE, t.fg, true));
    }
    if !f.findings.is_empty() && f.stage == Stage::Ready {
        let list = col().w_full().gap(8.0).children(f.findings.iter().map(|x| {
            let at = match x.line {
                Some(n) => format!("{}:{n}", x.path),
                None => x.path.clone(),
            };
            col()
                .w_full()
                .gap(2.0)
                .child(text(at).font(ty::META.mono()).color(t.muted).wrap_anywhere().w_full())
                .child(text(&x.text).font(ty::UI).color(t.fg).wrap().w_full())
        }));
        let title = format!("Findings the builder didn't fix · {}", f.findings.len());
        card = card.child(block(format!("{key}/findings"), title, list));
    }
    if shown {
        // the title cuts a long request short: what the spec is read against, whole
        if f.stage == Stage::Approve {
            let title = "The request";
            card = card.child(prose(
                s,
                format!("{key}/request"),
                title,
                &f.request,
                ty::UI,
                t.fg,
                false,
            ));
        }
        if let Some(spec) = &f.spec {
            let title = "The spec";
            card = card.child(prose(s, format!("{key}/spec-text"), title, spec, ty::UI, t.fg, false));
        }
    }
    card
}

/// The page's middle column while the route has `factory`.
pub fn overview(s: &AppState, _: &mut Cx<AppState>, p: &Page) -> El {
    let t = t();
    let f = &s.agents.factory;
    let (repo, base) = (p.repo.clone(), p.main_branch());
    let from = text(format!("Built in a worktree of its own, from {base}"))
        .font(ty::META)
        .color(t.muted);
    let field = chat_field(
        &f.field,
        |s: &mut AppState| &mut s.agents.factory.field,
        ChatFieldOpts {
            key: "factory/composer".into(),
            placeholder: "Describe a change to start a flow".into(),
            hints: [String::new(), "⌘↵ to start".into()],
            busy: f.starting,
            action: Some("Start".into()),
            autofocus: true,
            bare: true,
            frame: Some(Frame {
                key: "factory/card".into(),
                radius: composer::RADIUS,
            }),
            below: Some(from),
            on_send: Some(Rc::new(move |s: &mut AppState, _: &mut Tx, text: String| {
                s.agents.factory.starting = true;
                let (repo, base) = (repo.clone(), base.clone());
                act(
                    s,
                    async move { sloppy_agents::start_flow(&repo, &text, &base).await },
                    |s, _, started| {
                        s.agents.factory.starting = false;
                        if started.is_some() {
                            s.agents.factory.field.set_value("");
                        }
                    },
                );
            })),
            ..ChatFieldOpts::default()
        },
    );
    let composer = depth(
        col()
            .key("factory/card")
            .w_full()
            .radius(composer::RADIUS)
            .border(1.0, t.line)
            .fill(t.surface)
            .padding(composer::INSET)
            .child(field),
        Depth::Float,
    );
    let mut column = col()
        .w_full()
        .max_w(768.0)
        .gap(12.0)
        .px(12.0)
        .pt(24.0)
        .pb(96.0)
        .child(composer);
    // loose text keeps the cards' own left edge
    if let Some(e) = &f.flows.q.error {
        column = column.child(text(e).font(ty::UI).color(t.del).wrap().px(16.0));
    }
    let mut flows: Vec<(Turn, &Flow)> = (f.flows.q.current.iter().flatten())
        .map(|x| {
            let session = p
                .trees
                .iter()
                .flat_map(|t| &t.tree.sessions)
                .find(|y| Some(&y.id) == x.session.as_ref());
            (turn(x, session), x)
        })
        .collect();
    // stable: newest first within each
    flows.sort_by_key(|(turn, _)| *turn);
    if flows.is_empty() && f.flows.q.current.is_some() {
        column = column.child(
            text(
                "A flow takes a request to your review. A spec is written for you to approve, then it's built in \
                 a worktree of its own, checked with the repo's checks, and read by a reviewer whose findings go \
                 back to the builder. What comes out is a diff for you: nothing is merged.",
            )
            .key("factory/empty")
            .font(ty::UI)
            .color(t.muted)
            .wrap()
            .px(16.0),
        );
    }
    let column = column.children(flows.into_iter().map(|(_, x)| card(s, p, x)));
    col()
        .w_full()
        .child(band(vec![text("Factory").font(ty::TITLE_S).color(t.fg)]))
        .child(row().w_full().justify_center().child(column))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flow(stage: Stage, running: bool) -> Flow {
        Flow {
            id: "f".into(),
            repo: "/r".into(),
            request: "Clamp the total".into(),
            created_at: String::new(),
            base: "main".into(),
            stage,
            spec: None,
            session: None,
            cwd: None,
            round: 0,
            checks: None,
            findings: Vec::new(),
            error: None,
            running,
        }
    }

    #[test]
    fn a_card_says_whose_move_it_is() {
        // the two stages that are yours never read as stopped, though nothing drives them
        assert_eq!(turn(&flow(Stage::Approve, false), None), Turn::Yours);
        assert_eq!(turn(&flow(Stage::Ready, false), None), Turn::Yours);
        assert_eq!(turn(&flow(Stage::Checks, true), None), Turn::Working);
        let mut stopped = flow(Stage::Build, false);
        assert_eq!(turn(&stopped, None), Turn::Stopped);
        assert_eq!(
            says(&stopped, Turn::Stopped),
            "Interrupted at Build when the app closed"
        );
        stopped.error = Some("git worktree add failed\nfatal: no such ref".into());
        assert_eq!(
            says(&stopped, Turn::Stopped),
            "Stopped at Build: git worktree add failed"
        );
        // yours sorts over stopped over working
        assert!(Turn::Yours < Turn::Stopped && Turn::Stopped < Turn::Working);
    }

    #[test]
    fn a_fix_round_says_what_it_fixes() {
        let mut f = flow(Stage::Build, true);
        assert_eq!(says(&f, Turn::Working), "Building");
        f.round = 1;
        f.checks = Some(sloppy_agents::factory::Checks {
            ok: false,
            log: String::new(),
        });
        assert_eq!(says(&f, Turn::Working), "Fixing failed checks (1 of 2)");
    }

    #[test]
    fn a_long_text_is_cut_to_its_start_or_its_end() {
        let body: Vec<String> = (1..=LINES + 3).map(|n| format!("line {n}")).collect();
        let body = body.join("\n");
        let (start, more) = clamp(&body, false);
        assert!(start.starts_with("line 1\n") && start.ends_with(&format!("line {LINES}")));
        assert_eq!(more, 3);
        let (end, more) = clamp(&body, true);
        assert!(end.starts_with("line 4\n") && end.ends_with(&format!("line {}", LINES + 3)));
        assert_eq!(more, 3);
        assert_eq!(clamp("one\ntwo", true), ("one\ntwo".to_string(), 0));
    }
}
