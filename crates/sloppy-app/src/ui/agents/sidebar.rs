//! owner: D8-WP9 — 80 §7.1: worktree list, sync buttons, conflict box
//! As upstream 1548510: the actions are pull alone, or rebase and push side by side (1247e34, fe588b8); they show
//! on their own row's hover (075e79f), stay for the worktree you're in and while one runs; every session is a dot
//! (a69ee6e), the working one pulsing in `fg` (ef7f250); a click on a worktree starts a new session (6e88700).

use rune::{Color, Cx, El, Span, TextStyle, Tx, col, el, rich, row, text};
use sloppy_core::json::now_ms;
use sloppy_core::types::{SessionSummary, WorktreeStatus};

use super::page::{Page, act, close, label, new_session, open, set_task, show};
use crate::AppState;
use crate::ui::shell::places::signal;
use crate::ui::visual::motion::PULSE;
use crate::ui::visual::{Icon, Look, Radius, Size, Spinner, Variant, alpha, button, icon, spinner, t, ty};

mod rules;

pub use rules::*;

/// An element key for a path: Rune reads a `/` in a key as a key path.
pub fn keyed(kind: &str, path: &str) -> String {
    format!("agents-page/{kind}:{}", path.replace('/', "\\"))
}

/// R87 `resolve(t)` as upstream 0172838: into the field of the session shown when it's this worktree's, else a
/// new session's there.
fn resolve(s: &mut AppState, tx: &mut Tx, repo: &str, t: &WorktreeStatus) {
    let text = resolution(t);
    let shown = s.shell.location().get("session").map(str::to_string);
    let session = t
        .tree
        .sessions
        .iter()
        .find(|x| Some(&x.id) == shown.as_ref() && !x.claude);
    match session {
        Some(x) => {
            let id = x.id.clone();
            s.agents.drafts.insert(id.clone(), text.clone());
            let sv = &mut s.agents.session_view;
            if sv.following.as_ref().is_some_and(|(_, i)| *i == id) {
                sv.field.set_value(&text);
            }
            open(s, tx, repo, &[("cwd", &t.tree.path), ("session", &id)]);
        }
        None => {
            set_task(s, &text);
            new_session(s, tx, repo, &t.tree.path);
        }
    }
}

fn sync(s: &mut AppState, repo: &str, path: &str, k: Kind) {
    s.agents.syncing.insert(path.to_string());
    let (r, p) = (repo.to_string(), path.to_string());
    let done = path.to_string();
    let then = move |s: &mut AppState, _: &mut Tx, _: Option<()>| {
        s.agents.syncing.remove(&done);
    };
    match k {
        Kind::Pull => act(
            s,
            async move { sloppy_agents::pull_worktree(&r, &p).await.map(drop) },
            then,
        ),
        Kind::Push => act(s, async move { sloppy_agents::push_worktree(&r, &p).await }, then),
        Kind::Rebase => act(
            s,
            async move { sloppy_agents::rebase_worktree(&r, &p).await.map(drop) },
            then,
        ),
    }
}

/// A signal's colour (places.ts SIGNALS as of a69ee6e / ef7f250).
fn tint(class: &str) -> Color {
    let t = t();
    match class {
        "bg-mod" => t.r#mod,
        "bg-del" => t.del,
        "bg-muted/50" => alpha(t.muted, 50.0),
        c if c.contains("animate-pulse") => t.fg,
        _ => t.accent,
    }
}

/// The session's dot, `px` wide.
pub fn dot(x: &SessionSummary, px: f32) -> El {
    let sig = signal(x);
    let d = el().size(px, px).radius(px / 2.0).fill(tint(sig.class_token));
    if sig.class_token.contains("animate-pulse") {
        d.looping(PULSE)
    } else {
        d
    }
}

/// `f` on press, or dimmed and inert: Rune's `disabled` alone still presses.
fn press(e: El, off: bool, f: impl Fn(&mut AppState) + 'static) -> El {
    if off {
        e.disabled(true).opacity(0.5)
    } else {
        e.on_press(f)
    }
}

fn hovered(s: &AppState, key: &str) -> bool {
    s.agents.hovered.as_deref() == Some(key)
}

/// `e` keyed `key`, keeping `AgentsUi.hovered` while the pointer is on it.
fn track(e: El, key: String) -> El {
    let k = key.clone();
    e.key(key).on_hover_change(move |s: &mut AppState, on, _: &mut Tx| {
        if on {
            s.agents.hovered = Some(k.clone());
        } else if s.agents.hovered.as_deref() == Some(k.as_str()) {
            s.agents.hovered = None;
        }
    })
}

fn round(key: String, px: f32) -> El {
    row()
        .key(key)
        .role("button")
        .focusable(true)
        .size(px, px)
        .center()
        .radius(px / 2.0)
}

/// R85–R87: the worktrees, their sessions, sync buttons, conflict boxes and the footer.
pub fn sidebar(s: &AppState, _cx: &mut Cx<AppState>, p: &Page) -> El {
    let t = t();
    let mut list = col()
        .key("agents-page/trees")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(8.0);
    if p.snapshot.is_none() {
        list = list.child(match p.error {
            Some(e) => text(format!("Couldn't list the worktrees: {e}"))
                .font(ty::UI)
                .color(t.del)
                .wrap()
                .px(8.0)
                .py(12.0),
            None => text("Reading the worktrees…")
                .font(ty::UI)
                .color(t.muted)
                .px(8.0)
                .py(12.0),
        });
    }
    let now = now_ms();
    for tree in &p.trees {
        list = list.child(group(s, p, tree, now));
    }
    col()
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec { stick_bottom: false })
                .child(list),
        )
        .child(footer(p, now))
}

fn group(s: &AppState, p: &Page, tr: &WorktreeStatus, now: f64) -> El {
    let t = t();
    let path = tr.tree.path.clone();
    let name = label(tr);
    let x = &tr.sync;
    let here = path == p.cwd && p.session.is_none() && s.agents.editing.is_none();

    let tip = std::iter::once(path.clone())
        .chain(standing(tr))
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let mut main = col().key(keyed("open", &path)).grow(1.0).min_w(0.0).child(
        text(name.clone())
            .font(TextStyle::new(12.5, 400.0).mono().lh(20.0))
            .color(if tr.tree.main { t.fg } else { t.muted })
            .truncate(),
    );
    let counts = [x.ahead, x.behind, x.behind_base].iter().any(|n| n.unwrap_or(0) > 0) || x.added > 0 || x.removed > 0;
    if counts {
        let mono = TextStyle::new(11.0, 400.0).mono().lh(16.0);
        let mut line = row().gap(6.0).min_w(0.0);
        if let Some(a) = x.ahead.filter(|n| *n > 0) {
            line = line.child(text(format!("↑{a}")).font(mono).color(t.muted));
        }
        if let Some(b) = x.behind.filter(|n| *n > 0) {
            line = line.child(text(format!("↓{b}")).font(mono).color(t.muted));
        }
        if let Some(n) = x.behind_base.filter(|n| *n > 0) {
            let base = x.base.clone().unwrap_or_default();
            let short = base.split_once('/').map_or(base.as_str(), |(_, b)| b).to_string();
            line = line.child(
                text(format!("↓{n} {short}"))
                    .font(mono)
                    .color(t.r#mod)
                    .truncate()
                    .min_w(0.0)
                    .help(format!("{n} behind {base}")),
            );
        }
        if x.added > 0 || x.removed > 0 {
            line = line.child(
                text(format!("+{} \u{2212}{}", x.added, x.removed))
                    .font(mono.features(ty::TNUM))
                    .color(t.muted),
            );
        }
        main = main.child(line);
    }
    let (repo, p_) = (p.repo.clone(), path.clone());
    let pick = move |s: &mut AppState, tx: &mut Tx| new_session(s, tx, &repo, &p_);

    // its actions, shown on its own row's hover, for the worktree you're in, and while one runs
    let mut top = row();
    let (repo, p_) = (p.repo.clone(), path.clone());
    top = top.child(
        round(keyed("new", &path), 20.0)
            .help(if path == p.cwd {
                format!("New session in {name}  ⌘N")
            } else {
                format!("New session in {name}")
            })
            .label(format!("New session in {name}"))
            .hover(t.canvas)
            .hover_group()
            .child(icon(Icon::Plus, 14.0, t.muted).group_color(t.fg))
            .on_press_tx(move |s: &mut AppState, tx: &mut Tx| new_session(s, tx, &repo, &p_)),
    );
    let working = busy(tr);
    if !tr.tree.main {
        let gone = tr.clone();
        let remove = round(keyed("remove", &path), 20.0)
            .help(if working {
                BUSY.to_string()
            } else {
                format!("Remove {name}")
            })
            .label(format!("Remove {name}"))
            .hover(t.canvas)
            .hover_group()
            .child(icon(Icon::Close, 12.0, t.muted).group_color(t.del));
        top = top.child(press(remove, working, move |s| s.agents.removing = Some(gone.clone())));
    }
    let syncing = s.agents.syncing.contains(&path);
    let mut kinds = row().gap(4.0);
    for k in actions(tr) {
        let (repo, p_) = (p.repo.clone(), path.clone());
        let mut b = row()
            .key(keyed(&format!("sync-{k:?}").to_lowercase(), &path))
            .role("button")
            .focusable(true)
            .h(16.0)
            .px(6.0)
            .gap(4.0)
            .items_center()
            .radius(t.radius(Radius::Full))
            .border(1.0, t.line)
            .hover_group()
            .help(action_title(tr, k));
        if syncing {
            // ponytail: `syncing` holds paths only, so every action of the tree spins while one runs
            b = b.child(spinner(Spinner::Current, 8.0));
        }
        b = b.child(
            text(action_label(tr, k))
                .font(TextStyle::new(10.5, 400.0).lh(10.5))
                .color(t.muted)
                .group_color(t.fg),
        );
        kinds = kinds.child(press(b, working || syncing, move |s| sync(s, &repo, &p_, k)));
    }
    // mounted only while shown, so nothing invisible can be pressed (no grow-and-fade, 7ab64f4)
    let head_key = keyed("tree", &path);
    let shown = syncing || path == p.cwd || hovered(s, &head_key);
    let acts = shown.then(|| col().items_end().child(top).child(kinds));

    // the whole card is the button, padding included: where it shows the press, a release picks it (its own
    // buttons take theirs first)
    let mut head = track(row(), head_key)
        .role("button")
        .focusable(true)
        .label(name.clone())
        .help(tip)
        .on_press_tx(pick)
        .w_full()
        .gap(4.0)
        .radius(t.radius(Radius::Lg))
        .py(4.0)
        .pr(4.0)
        .pl(8.0)
        .hover(t.subtle)
        .hover_group()
        .child(main)
        .children(acts);
    if here {
        head = head.fill(t.subtle);
    }
    let mut out = col().w_full().mb(6.0).child(head);

    if let Some(conflicts) = &x.conflicts {
        let op = x.operation;
        let look = Look {
            size: Size::Xs,
            variant: Variant::Solid,
            ..Look::default()
        };
        let (repo, gone) = (p.repo.clone(), tr.clone());
        let ask = button(look)
            .key(keyed("conflict-chat", &path))
            .help(if working {
                BUSY
            } else {
                "Puts what to ask in its field, for you to read and send"
            })
            .child(look.label("Ask the agent"));
        let ask = if working {
            ask.disabled(true).opacity(0.5)
        } else {
            ask.on_press_tx(move |s: &mut AppState, tx: &mut Tx| resolve(s, tx, &repo, &gone))
        };
        let mut buttons = row().mt(4.0).gap(6.0).child(ask);
        if let Some(op) = op {
            let look = Look {
                size: Size::Xs,
                ..Look::default()
            };
            let (repo, p_) = (p.repo.clone(), path.clone());
            let abort = button(look)
                .key(keyed("conflict-abort", &path))
                .help(if working {
                    BUSY.to_string()
                } else {
                    format!("git {} --abort, back to before it", op_name(op))
                })
                .child(look.label("Abort"));
            buttons = buttons.child(press(abort, working, move |s| {
                let (r, c) = (repo.clone(), p_.clone());
                act(
                    s,
                    async move { sloppy_agents::abort_worktree(&r, &c).await },
                    |_, _, _| {},
                );
            }));
        }
        out = out.child(
            col()
                .key(keyed("conflict", &path))
                .mx(8.0)
                .mb(4.0)
                .radius(t.radius(Radius::Lg))
                .border(1.0, alpha(t.r#mod, 40.0))
                .fill(alpha(t.r#mod, 8.0))
                .px(8.0)
                .py(6.0)
                .child(
                    text(conflicted(tr))
                        .font(TextStyle::new(11.5, 400.0))
                        .color(t.fg)
                        .wrap()
                        .help(conflicts.join("\n")),
                )
                .child(buttons),
        );
    }

    for x in tr.tree.sessions.iter().filter(|x| x.open) {
        out = out.child(session_row(s, p, x, now));
    }
    out
}

fn session_row(s: &AppState, p: &Page, x: &SessionSummary, now: f64) -> El {
    let t = t();
    let row_key = format!("agents-page/row/{}/hover", x.id);
    let over = hovered(s, &row_key);
    let current = p.session.as_deref() == Some(x.id.as_str());
    let sig = signal(x);
    let lit = current || x.waiting || x.unread;
    let (repo, y) = (p.repo.clone(), x.clone());
    let main = row()
        .key(format!("agents-page/row/{}", x.id))
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .pl(16.0)
        .gap(8.0)
        .items_center()
        .child(row().size(12.0, 12.0).center().child(dot(x, 6.0)).a11y_hidden())
        .child(
            text(x.title.clone())
                .font(ty::UI)
                .color(if lit { t.fg } else { t.muted })
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        .children((!over).then(|| {
            text(age(now, x.updated_at))
                .font(TextStyle::new(10.5, 400.0).features(ty::TNUM))
                .color(t.muted)
        }));
    let pick = move |s: &mut AppState, tx: &mut Tx| show(s, tx, &repo, &y);
    let (repo, y) = (p.repo.clone(), x.clone());
    let shut = round(format!("agents-page/row/{}/close", x.id), 20.0)
        .help("Close, ⌘O finds it again")
        .label(format!("Close {}", x.title))
        .hover(t.canvas)
        .child(icon(Icon::Close, 12.0, t.muted))
        .on_press_tx(move |s: &mut AppState, tx: &mut Tx| close(s, tx, &repo, &y));
    // the whole row is the button, as the worktree card (its × takes its own press)
    let mut out = track(row(), row_key)
        .role("button")
        .focusable(true)
        .help(format!("{}\n{}", x.title, sig.title))
        .label(format!("{}: {}", sig.title, x.title))
        .on_press_tx(pick)
        .w_full()
        .h(28.0)
        .gap(8.0)
        .pr(4.0)
        .items_center()
        .radius(t.radius(Radius::Md))
        .hover(t.subtle)
        .hover_group()
        .child(main)
        .children(over.then_some(shut));
    if current {
        out = out.fill(t.subtle);
    }
    out
}

fn footer(p: &Page, now: f64) -> El {
    let t = t();
    let fetch = p.snapshot.map(|x| &x.fetch);
    let fetching = fetch.is_some_and(|f| f.fetching);
    let error = fetch.and_then(|f| f.error.clone());
    let look = Look {
        size: Size::Sm,
        ..Look::default()
    };
    let (repo, cwd) = (p.repo.clone(), p.cwd.clone());
    let new_tree = button(look)
        .key("agents-page/new-worktree")
        .w_full()
        .justify_center()
        .child(look.label("New worktree"))
        .on_press_tx(move |s: &mut AppState, tx: &mut Tx| open(s, tx, &repo, &[("cwd", &cwd), ("new", "")]));
    let said = if fetching {
        "Fetching…".to_string()
    } else if let Some(at) = fetch.and_then(|f| f.at) {
        format!("Fetched {} ago", age(now, at))
    } else {
        "Not fetched yet".to_string()
    };
    let mut left = row().gap(6.0).items_center();
    if error.is_some() {
        left = left.child(el().size(6.0, 6.0).radius(3.0).fill(t.del).a11y_hidden());
    }
    left = left.child(text(said).font(ty::SMALL).color(t.muted).group_color(t.fg));
    let mut spin = icon(Icon::Refresh, 12.0, t.muted).group_color(t.fg);
    if fetching {
        spin = spin.looping(rune_motion::LoopSpec::rotation(1.0));
    }
    let repo = p.repo.clone();
    let fetch_row = press(
        footer_row("agents-page/fetch")
            .help(error.map_or_else(|| "Fetch now".to_string(), |e| format!("The last fetch failed: {e}")))
            .child(left)
            .child(spin),
        fetching,
        move |s| {
            let r = repo.clone();
            act(s, async move { sloppy_agents::fetch_repo(&r).await }, |_, _, _| {});
        },
    );
    let find = footer_row("agents-page/find")
        .child(text("Find a session").font(ty::SMALL).color(t.muted).group_color(t.fg))
        .child(text("⌘O").font(ty::SMALL).color(t.faint))
        .on_press(|s: &mut AppState| {
            s.agents.finding = true;
            s.agents.query = rune::TextEdit::default();
            s.agents.query.focused = true;
            s.agents.picked = 0;
        });
    col()
        .key("agents-page/footer")
        .w_full()
        .child(el().w_full().h(1.0).fill(t.line).a11y_hidden())
        .child(
            col()
                .w_full()
                .padding(8.0)
                .gap(4.0)
                .child(new_tree)
                .child(fetch_row)
                .child(find),
        )
}

fn footer_row(key: &str) -> El {
    let t = t();
    row()
        .key(key.to_string())
        .role("button")
        .focusable(true)
        .w_full()
        .h(28.0)
        .px(8.0)
        .items_center()
        .justify_between()
        .radius(t.radius(Radius::Md))
        .hover(t.subtle)
        .hover_group()
}

/// R91: the folded sidebar.
pub fn rail(_s: &AppState, _cx: &mut Cx<AppState>, p: &Page) -> El {
    let t = t();
    let mut out = col().key("agents-page/rail").items_center().gap(4.0);
    let mut first = true;
    for tr in &p.trees {
        let opened: Vec<&SessionSummary> = tr.tree.sessions.iter().filter(|x| x.open).collect();
        if opened.is_empty() {
            continue;
        }
        if !first {
            out = out.child(el().w(20.0).h(1.0).fill(t.line).a11y_hidden());
        }
        first = false;
        let name = label(tr);
        for x in opened {
            let sig = signal(x);
            let current = p.session.as_deref() == Some(x.id.as_str());
            let (repo, y) = (p.repo.clone(), x.clone());
            let mut b = round(format!("agents-page/rail/{}", x.id), 28.0)
                .label(format!("{}, {name}: {}", x.title, sig.title))
                .help(format!("{} · {name} · {}", x.title, sig.title))
                .hover(t.subtle)
                .child(dot(x, 8.0))
                .on_press_tx(move |s: &mut AppState, tx: &mut Tx| show(s, tx, &repo, &y));
            if current {
                b = b.fill(t.subtle);
            }
            out = out.child(b);
        }
    }
    out
}

/// R90: removing a worktree, its folder and branch.
pub fn remove_dialog(p: &Page, tr: &WorktreeStatus) -> [El; 2] {
    let t = t();
    let name = label(tr);
    let mut warn = vec![];
    let n = unpushed(tr);
    if n > 0 {
        warn.push(if n == 1 {
            format!("{n} commit isn't pushed and will be lost.")
        } else {
            format!("{n} commits aren't pushed and will be lost.")
        });
    }
    if tr.sync.dirty {
        warn.push("Its uncommitted changes are lost.".into());
    }
    let lead = "The worktree's folder and its branch are deleted.";
    let body = std::iter::once(lead.to_string())
        .chain(warn)
        .collect::<Vec<_>>()
        .join(" ");
    let spans = vec![Span::new(lead.len(), body.len()).color(t.del)];
    let title = format!("Remove {name}?");
    let title_spans = vec![Span::new("Remove ".len(), "Remove ".len() + name.len()).mono()];
    let (repo, gone) = (p.repo.clone(), tr.clone());
    let main = p.trees.iter().find(|x| x.tree.main).map(|x| x.tree.path.clone());
    let look = Look::default();
    let danger = Look {
        variant: Variant::Danger,
        ..look
    };
    let card = col()
        .padding(16.0)
        .child(rich(title, title_spans).font(ty::DIALOG_TITLE).color(t.fg).wrap())
        .child(rich(body, spans).font(ty::ROW).color(t.muted).wrap().mt(6.0))
        .child(
            row()
                .mt(16.0)
                .justify_end()
                .gap(8.0)
                .child(
                    button(look)
                        .key("agents-page/removing/cancel")
                        .child(look.label("Cancel"))
                        .on_press(|s: &mut AppState| s.agents.removing = None),
                )
                .child(
                    button(danger)
                        .key("agents-page/removing/ok")
                        .child(danger.label("Remove"))
                        .on_press_tx(move |s: &mut AppState, tx: &mut Tx| {
                            s.agents.removing = None;
                            let (r, c, force) = (repo.clone(), gone.tree.path.clone(), gone.sync.dirty);
                            let (repo, cwd, main) = (repo.clone(), c.clone(), main.clone());
                            let _ = tx;
                            act(
                                s,
                                async move { sloppy_agents::delete_worktree(&r, &c, force).await },
                                move |s, tx, done| {
                                    let here = s.shell.location().get("cwd") == Some(cwd.as_str());
                                    if let (Some(()), true, Some(main)) = (done, here, main) {
                                        open(s, tx, &repo, &[("cwd", &main)]);
                                    }
                                },
                            );
                        }),
                ),
        );
    crate::ui::visual::primitives::dialog("agents-page/removing", None, 384.0, card, |s| s.agents.removing = None)
}
