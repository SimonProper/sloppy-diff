//! owner: D8-WP9 — 80 §7.1: settings form

use std::rc::Rc;

use rune::{Cx, El, Span, TextStyle, Tx, col, rich, row, text, text_input};
use sloppy_core::types::{AgentProvider, Effort, Mode, Scripts};

use super::band::band;
use super::page::{Page, act};
use super::pickers::{PickersProps, agent_pickers};
use crate::AppState;
use crate::ui::visual::{Icon, Look, Radius, Size, Variant, button, icon, space, t, ty};

const MEDIUM: TextStyle = TextStyle {
    weight: 500.0,
    ..ty::ROW
};

/// Help text: `code` spans in mono.
fn help(md: &str) -> El {
    let t = t();
    let (mut plain, mut spans) = (String::new(), vec![]);
    for (i, part) in md.split('`').enumerate() {
        let at = plain.len();
        plain.push_str(part);
        if i % 2 == 1 {
            spans.push(Span::new(at, plain.len()).mono());
        }
    }
    rich(plain, spans).font(ty::ROW).color(t.muted).wrap()
}

/// A labelled text input over `s.agents.inputs[i]`.
fn input(i: usize, s: &AppState, name: &str, placeholder: &str, about: &str) -> El {
    let t = t();
    col()
        .w_full()
        .gap(6.0)
        .child(text(name).font(MEDIUM).color(t.fg))
        .child(
            text_input(&s.agents.inputs[i], TextStyle::new(12.0, 400.0).mono())
                .single_line()
                .key(format!("agents-page/settings/input{i}#field"))
                .label(name)
                .placeholder(placeholder, t.faint)
                .w_full()
                .py(space::centre_y(36.0, TextStyle::new(12.0, 400.0).mono()))
                .px(10.0)
                .radius(t.radius(Radius::Md))
                .border(1.0, t.line)
                .fill(t.surface)
                .on_edit(move |s: &mut AppState| &mut s.agents.inputs[i]),
        )
        .child(help(about))
}

/// A checkbox bound to one of `editing`'s flags.
fn check(key: &str, on: bool, name: &str, about: &str, flip: fn(&mut AppState)) -> El {
    let t = t();
    let mut mark = row()
        .size(14.0, 14.0)
        .mt(2.0)
        .center()
        .radius(t.radius(Radius::Xs))
        .border(1.0, if on { t.accent } else { t.line })
        .fill(if on { t.accent } else { t.surface });
    if on {
        mark = mark.child(icon(Icon::Check, 12.0, t.surface));
    }
    row()
        .key(key.to_string())
        .role("checkbox")
        .checked(on)
        .label(name)
        .focusable(true)
        .w_full()
        .items_start()
        .gap(8.0)
        .child(mark)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(text(name).font(MEDIUM).color(t.fg))
                .child(help(about)),
        )
        .on_press(flip)
}

/// Save: the settings, then this repo's scripts, then the form closes (R94).
fn save(s: &mut AppState, repo: String) {
    let Some(mut settings) = s.agents.editing.clone() else {
        return;
    };
    let [wrapper, setup, run, checks] = s.agents.inputs.clone().map(|e| e.text.clone());
    settings.wrapper = wrapper;
    let scripts = Scripts { setup, run, checks };
    act(
        s,
        async move {
            sloppy_agents::set_agent_settings(settings).await?;
            sloppy_agents::set_scripts(&repo, scripts).await
        },
        |s, _, done| {
            if done.is_some() {
                s.agents.editing = None;
                // what the next form starts from
                crate::ui::agents::refresh_queries(s, &super::page::bridge(s));
            }
        },
    );
}

/// R94: edits `s.agents.editing` and `editing_scripts`.
pub fn settings_form(s: &AppState, cx: &mut Cx<AppState>, p: &Page) -> El {
    let t = t();
    let Some(e) = &s.agents.editing else { return col() };
    let pickers = agent_pickers(
        s,
        cx,
        PickersProps {
            repo: p.repo.clone(),
            mode: Some(e.mode),
            model: e.model.clone(),
            effort: e.effort,
            on_mode: Some(Rc::new(|s: &mut AppState, _: &mut Tx, m: Mode| {
                if let Some(e) = &mut s.agents.editing {
                    e.mode = m;
                }
            })),
            on_model: Rc::new(|s: &mut AppState, _: &mut Tx, m: String| {
                if let Some(e) = &mut s.agents.editing {
                    e.model = m;
                }
            }),
            on_effort: Rc::new(|s: &mut AppState, _: &mut Tx, x: Effort| {
                if let Some(e) = &mut s.agents.editing {
                    e.effort = x;
                }
            }),
            shortcut: false,
            provider: AgentProvider::Claude,
        },
    );
    let solid = Look {
        variant: Variant::Solid,
        size: Size::Md,
        ..Look::default()
    };
    let plain = Look::default();
    let repo = p.repo.clone();
    let form = col()
        .key("agents-page/settings")
        .w_full()
        .max_w(576.0)
        .gap(16.0)
        .px(12.0)
        .pt(16.0)
        .pb(96.0)
        .child(input(
            0,
            s,
            "Run Claude Code inside",
            "nono run --allow {worktree} --allow {repo} --",
            "A command put before `claude`, like a sandbox. `{worktree}` is the session's worktree, `{repo}` the \
             main checkout, whose `.git` a worktree's git needs. Empty runs `claude` as it is.",
        ))
        .child(check(
            "agents-page/settings/sandbox",
            e.sandbox,
            "Claude Code's own sandbox",
            "Its commands run in Seatbelt on macOS, bubblewrap on Linux. Turn it off when the command above is a \
             sandbox already, one can't always run inside another.",
            |s| {
                if let Some(e) = &mut s.agents.editing {
                    e.sandbox = !e.sandbox;
                }
            },
        ))
        .child(check(
            "agents-page/settings/auto-pull",
            e.auto_pull,
            "Pull the main checkout after each fetch",
            "Only fast-forwarding, and only when it's on the default branch, has nothing uncommitted or of its own, \
             and no agent is working in it.",
            |s| {
                if let Some(e) = &mut s.agents.editing {
                    e.auto_pull = !e.auto_pull;
                }
            },
        ))
        .child(input(
            1,
            s,
            "Set up a new worktree with",
            "pnpm install",
            "This repo's. Typed into a Setup terminal in each worktree the app makes, while the agent starts. \
             `$SLOPPY_ROOT` is the main checkout, to copy an `.env` from.",
        ))
        .child(input(
            2,
            s,
            "Run with",
            "pnpm dev",
            "This repo's. The terminal panel's Run button types it into a terminal of its own, Stop closes it.",
        ))
        .child(input(
            3,
            s,
            "Check a flow's build with",
            "pnpm test && pnpm lint",
            "This repo's. The factory runs it in a flow's worktree once its build is done: a failure goes back to \
             the builder with what it printed, before anything is reviewed. Empty skips the checks.",
        ))
        .child(
            col()
                .gap(6.0)
                .items_start()
                .child(text("New sessions start in").font(MEDIUM).color(t.fg))
                .child(pickers),
        )
        .child(help(
            "Running sessions pick up changes after their current turn. New sessions start with these; mode, model \
             and effort can then be changed in each.",
        ))
        .child(
            row()
                .gap(8.0)
                .child(
                    button(solid)
                        .key("agents-page/settings/save")
                        .child(solid.label("Save"))
                        .on_press(move |s: &mut AppState| save(s, repo.clone())),
                )
                .child(
                    button(plain)
                        .key("agents-page/settings/cancel")
                        .child(plain.label("Cancel"))
                        .on_press(|s: &mut AppState| s.agents.editing = None),
                ),
        );
    col()
        .w_full()
        .child(band(vec![text("Agent settings").font(ty::TITLE_S).color(t.fg)]))
        .child(row().w_full().justify_center().child(form))
}
