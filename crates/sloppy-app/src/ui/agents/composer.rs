//! owner: D8-WP9 — 80 §7.1: new-session composer

use std::rc::Rc;

use rune::{Cx, El, Key, KeyEvent, TextStyle, Tx, col, row, text};
use sloppy_agents::StartSession;
use sloppy_agents::branch::slug_of;
use sloppy_core::types::{AgentProvider, BranchKind, Effort, Mode, cycles_mode, next_mode};

use super::band::band;
use super::page::{Page, act, label, open};
use super::pickers::{PickersProps, agent_pickers};
use crate::AppState;
use crate::ui::chat::composer;
use crate::ui::chat::editor::field::{ChatFieldOpts, Commands, Frame, chat_field};
use crate::ui::chat::images::{self, Bag};
use crate::ui::shell::{RefPickerProps, RefTab, ref_pill_picker};
use crate::ui::visual::primitives::depth;
use crate::ui::visual::{Depth, Opt, PillSelect, Spinner, pill_select, spinner, t, ty};

/// `target`: a worktree's path, `new` for a worktree on a branch of its own, or `checkout` for one on a
/// branch there already is (R93).
pub fn target(s: &AppState, p: &Page) -> String {
    match &s.agents.where_ {
        Some((at, v)) if *at == p.href => v.clone(),
        _ if p.fresh => "new".into(),
        _ => p.cwd.clone(),
    }
}

/// The overrides, else the settings, else `auto` / `default` / `default`.
fn picked(s: &AppState) -> (Mode, String, Effort) {
    let a = &s.agents;
    let set = a.settings.current.as_ref();
    (
        a.mode.or(set.map(|x| x.mode)).unwrap_or(Mode::Auto),
        a.model
            .clone()
            .or(set.map(|x| x.model.clone()))
            .unwrap_or_else(|| "default".into()),
        a.effort.or(set.map(|x| x.effort)).unwrap_or_default(),
    )
}

/// `start(text)` (R93), with the field's images.
fn start(s: &mut AppState, repo: String, target: String, base: String, text: String) {
    s.agents.starting = true;
    let (mode, model, effort) = picked(s);
    let sent = s.images.take(&Bag::Agent(String::new()));
    let checkout = target == "checkout";
    let fresh = checkout || target == "new";
    let start = StartSession {
        repo: repo.clone(),
        cwd: (!fresh).then_some(target),
        text,
        mode,
        model,
        effort,
        base: fresh.then_some(base),
        checkout,
        images: sent.clone(),
    };
    act(
        s,
        async move { sloppy_agents::start_session(start).await },
        move |s, tx, started| {
            s.agents.starting = false;
            if started.is_none() {
                s.images.put_back(&Bag::Agent(String::new()), sent);
            }
            if let Some(x) = started {
                super::page::set_task(s, "");
                s.agents.where_ = None;
                open(s, tx, &repo, &[("cwd", &x.cwd), ("session", &x.id)]);
            }
        },
    );
}

/// R93
pub fn new_session(s: &AppState, cx: &mut Cx<AppState>, p: &Page) -> El {
    let t = t();
    let a = &s.agents;
    let target = target(s, p);
    let fresh = target == "new";
    let checkout = target == "checkout";
    let main_branch = p.main_branch();
    // off the main branch unless another is picked; to check out, one has to be
    let base = match (&a.base, checkout) {
        (Some(b), _) => b.clone(),
        (None, true) => String::new(),
        (None, false) => main_branch,
    };
    let task = a.task.trim();

    let mut places: Vec<Opt<String>> = p
        .trees
        .iter()
        .map(|x| Opt {
            value: x.tree.path.clone(),
            label: label(x),
            title: Some(x.tree.path.clone()),
        })
        .collect();
    places.push(Opt {
        value: "new".into(),
        label: "New worktree".into(),
        title: Some("A worktree of its own, its branch named after what you ask".into()),
    });
    places.push(Opt {
        value: "checkout".into(),
        label: "Existing branch".into(),
        title: Some("A worktree of its own on a branch there already is, local or a remote's".into()),
    });
    let at = p.href.clone();
    let mut place = row()
        .key("agents-page/where")
        .gap(6.0)
        .items_center()
        .min_w(0.0)
        .child(text("In").font(ty::UI).color(t.muted))
        .child(pill_select(PillSelect {
            options: places,
            value: target.clone(),
            on_change: Rc::new(move |s: &mut AppState, _: &mut Tx, v: String| s.agents.where_ = Some((at.clone(), v))),
            label: "Where the agent works".into(),
            disabled: false,
        }));
    if fresh || checkout {
        // a branch a worktree is on can't be on another
        let taken = |name: &str| p.trees.iter().any(|x| x.tree.branch.as_deref() == Some(name));
        let branches = a.branches.current.iter().flatten().filter(|b| match b.kind {
            _ if !checkout => true,
            BranchKind::Remote => !taken(b.name.split_once('/').map_or(b.name.as_str(), |(_, n)| n)),
            _ => !taken(&b.name),
        });
        place = place.child(ref_pill_picker(
            s,
            "agents-base",
            RefPickerProps {
                label: if checkout { "on" } else { "off" }.into(),
                compact: true,
                value: base.clone(),
                fallback: "pick a branch".into(),
                branches: branches.cloned().collect(),
                commits: Vec::new(),
                more: Vec::new(),
                more_label: String::new(),
                prs: Vec::new(),
                only: Some(vec![RefTab::Branches]),
                placeholder: "Filter branches, local and the remotes'".into(),
                on_select: Rc::new(|s: &mut AppState, _: &mut Tx, v: String| s.agents.base = Some(v)),
            },
        ));
    }
    if fresh && !task.is_empty() {
        place = place.child(
            row()
                .min_w(0.0)
                .shrink()
                .gap(4.0)
                .child(text("as").font(ty::UI).color(t.muted))
                .child(
                    text(slug_of(task))
                        .font(ty::UI.mono())
                        .color(t.fg)
                        .truncate()
                        .min_w(0.0),
                ),
        );
    }

    let (mode, model, effort) = picked(s);
    let pickers = agent_pickers(
        s,
        cx,
        PickersProps {
            repo: p.repo.clone(),
            mode: Some(mode),
            model,
            effort,
            on_mode: Some(Rc::new(|s: &mut AppState, _: &mut Tx, m: Mode| s.agents.mode = Some(m))),
            on_model: Rc::new(|s: &mut AppState, _: &mut Tx, m: String| s.agents.model = Some(m)),
            on_effort: Rc::new(|s: &mut AppState, _: &mut Tx, e: Effort| s.agents.effort = Some(e)),
            shortcut: true,
            provider: AgentProvider::Claude,
        },
    );
    let repo = p.repo.clone();
    let tgt = target.clone();
    let bag = Bag::Agent(String::new());
    let field = chat_field(
        &a.field,
        |s: &mut AppState| &mut s.agents.field,
        ChatFieldOpts {
            key: format!("agents-page/composer/{}", a.asked),
            placeholder: if fresh {
                "Describe the change, its branch is named after it".into()
            } else {
                "Describe the change".into()
            },
            hints: [String::new(), "⌘↵ to start".into()],
            busy: a.starting,
            action: Some("Start".into()),
            // not while j / k step through the sidebar (⌃h): a focused field would take the next j
            autofocus: s.shell.pane == crate::ui::shell::sidebar::Pane::Main,
            commands: Commands::All,
            frame: Some(Frame {
                key: "agents-page/composer".into(),
                radius: composer::RADIUS,
            }),
            bare: true,
            on_send: Some(Rc::new(move |s: &mut AppState, _: &mut Tx, text: String| {
                start(s, repo.clone(), tgt.clone(), base.clone(), text)
            })),
            on_change: Some(Rc::new(|s: &mut AppState, _: &mut Tx, text: String| {
                s.agents.task = text
            })),
            on_shift_tab: Some(Rc::new(|s: &mut AppState, _: &mut Tx| {
                s.agents.mode = Some(next_mode(picked(s).0));
                true
            })),
            below: Some(pickers),
            on_paste: Some(images::on_paste(bag.clone())),
            attached: !s.images.of(&bag).is_empty(),
            trailing: Some(images::add_button("agents-page/composer", bag.clone())),
            ..ChatFieldOpts::default()
        },
    );
    // ⇧⇥ in its text cycles the mode (the field's `on_shift_tab`); from a non-text control, the card's `on_key`
    let card = depth(
        col()
            .key("agents-page/composer")
            .w_full()
            .radius(composer::RADIUS)
            .border(1.0, t.line)
            .fill(t.surface)
            // the text, the send button and the pickers' pills all sit `INSET` in, their radii concentric with it
            .padding(composer::INSET)
            .on_key(|s: &mut AppState, ev: &KeyEvent, tx: &mut Tx| {
                let in_field = tx.focused().is_some_and(|k| k.ends_with("#field"));
                if !cycles_mode(ev.key == Key::Tab, ev.mods.shift, false, in_field) {
                    return false;
                }
                s.agents.mode = Some(next_mode(picked(s).0));
                true
            })
            .children(images::strip(s, "agents-page/composer", &bag))
            .child(field),
        Depth::Float,
    );
    let card = images::drop_target(card, bag.clone(), s.images.over.as_ref() == Some(&bag));
    let failed = s.images.failure(&bag).map(|e| text(e).font(ty::UI).color(t.del).wrap());

    let mut column = col()
        .w_full()
        .max_w(672.0)
        .min_h(cx.layout_size("agents-page").map_or(0.0, |r| (r[1] - 192.0).max(0.0)))
        .justify_center()
        .gap(12.0)
        .px(12.0)
        .pb(96.0)
        .child(
            text("What should the agent do?")
                .font(TextStyle::new(15.0, 500.0))
                .color(t.fg),
        )
        .child(place)
        .child(card)
        .children(failed);
    if a.starting {
        let said = if fresh {
            format!(
                "Fetching, creating the worktree {} and starting Claude Code…",
                slug_of(task)
            )
        } else {
            "Starting Claude Code…".into()
        };
        column = column.child(
            row()
                .key("agents-page/starting")
                .px(4.0)
                .gap(8.0)
                .items_center()
                .live_region(rune::LiveRegion::Polite)
                .child(spinner(Spinner::Current, 12.0))
                .child(text(said).font(ty::UI).color(t.muted)),
        );
    }
    col()
        .w_full()
        .child(band(vec![text("New session").font(ty::TITLE_S).color(t.fg)]))
        .child(row().w_full().justify_center().child(column))
}
