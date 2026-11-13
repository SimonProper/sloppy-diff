//! owner: D5-WP7 — 50 §7.5: QuestionList
//! Keys under `key`: ChatHeader's, `{key}/body`, `{key}/session/{id}`, `{key}/chat/{id}`, `{key}/others`
//! (the Other diffs disclosure), `{key}/other/{scope}` (a diff's link), `{key}/other/{scope}/{id}`,
//! `{key}/other/{scope}/more`.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::f32::consts::FRAC_PI_2;
use std::rc::Rc;

use rune::{El, LoopSpec, ScrollSpec, TextStyle, Tx, col, el, row, text};
use sloppy_chat::{first_line, group_threads, short_lines};
use sloppy_core::types::{DiffMode, Elsewhere, ElsewhereAnchor, Role, Scope, Thread, time_ago};

use super::lens::{SessionRow, on_mount};
use super::threads::{ChatMsg, Status, sync};
use crate::AppState;
use crate::bridge::Bridge;
use crate::ui::chat::lines_chip::On;
use crate::ui::chat::{ChatHeader, chat_header};
use crate::ui::shell::Nav;
use crate::ui::visual::theme::Radius;
use crate::ui::visual::{t, ty};

#[derive(Default)]
pub struct QuestionList {
    pub key: String,
    /// the worktree's agent sessions, over the chats
    pub sessions: Vec<SessionRow>,
    pub on_session: Option<Rc<dyn Fn(&mut AppState, &mut Tx, &str)>>,
    /// docked: closes the panel, its button in place of the `j k` hint
    pub on_close: Option<On>,
    /// under the list: the docked panel's new chat
    pub footer: Option<El>,
}

thread_local! {
    /// the scope `other_threads` was last asked for
    static ASKED: RefCell<Option<Scope>> = const { RefCell::new(None) };
    static OPEN: Cell<bool> = const { Cell::new(false) };
    /// diffs whose chats past the first three show
    static MORE: RefCell<HashSet<String>> = RefCell::default();
}

/// "L12–15 · cart.ts", what a chat is about at a glance.
pub fn place(path: &str, label: &str) -> String {
    if path.is_empty() {
        "whole change".into()
    } else {
        format!(
            "{} · {}",
            short_lines(label),
            path.rsplit('/').next().unwrap_or_default()
        )
    }
}

/// The group labels (`SESSIONS`, `CODE CHANGED SINCE`, …).
fn label(s: &str, top: f32) -> El {
    let th = t();
    text(s.to_uppercase())
        .font(ty::EYEBROW.tracking(10.5 * 0.025))
        .color(th.faint)
        .truncate()
        .px(8.0)
        .pt(top)
        .pb(4.0)
        .help(s.to_string())
}

/// The chat row's look: a dot, a title clamped to two lines, a place under it.
fn row_look(key: String, dot: El, title: El, under: El) -> El {
    let th = t();
    row()
        .key(key)
        .role("button")
        .focusable(true)
        .w_full()
        .items_start()
        .gap(9.0)
        .radius(th.radius(Radius::Calc {
            base: Box::new(Radius::Xxl),
            minus: 8.0,
        }))
        .px(8.0)
        .py(7.0)
        .hover(th.subtle)
        .child(dot.mt(5.0))
        .child(col().min_w(0.0).shrink().child(title).child(under.mt(2.0)))
}

const TITLE: TextStyle = TextStyle::new(12.5, 400.0).lh(12.5 * 1.35);
const PLACE: TextStyle = TextStyle::new(10.5, 400.0).mono();

pub fn question_list(s: &AppState, b: &Bridge<AppState>, p: QuestionList) -> El {
    let th = t();
    let threads = &s.threads;
    let k = |name: &str| format!("{}/{name}", p.key);
    let grouped = group_threads(&threads.list);
    let count = p.sessions.len() + threads.list.len();

    let heading = row()
        .gap(4.0)
        .items_center()
        .child(
            text(if p.sessions.is_empty() {
                "Chats"
            } else {
                "Conversations"
            })
            .font(TextStyle {
                weight: 500.0,
                ..ty::UI
            })
            .color(th.fg),
        )
        .child(text(count.to_string()).font(ty::UI.features(ty::TNUM)).color(th.faint));
    let kbd = TextStyle::new(10.5, 400.0).mono();
    let actions = if p.on_close.is_none() {
        vec![
            row()
                .gap(4.0)
                .items_center()
                .child(text("j").font(kbd).color(th.faint))
                .child(text("k").font(kbd).color(th.faint)),
        ]
    } else {
        Vec::new()
    };

    let mut body = col()
        .key(k("body"))
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .padding(8.0);
    if !p.sessions.is_empty() {
        body = body.child(label("Sessions", 4.0));
        for x in &p.sessions {
            let (id, on) = (x.id.clone(), p.on_session.clone());
            let mut r = row_look(
                k(&format!("session/{}", x.id)),
                el().size(7.0, 7.0).radius(3.5).fill(dot_color(&x.dot)),
                text(x.title.clone()).font(TITLE).color(th.fg).wrap().max_lines(2),
                text(x.status.clone()).font(ty::EYEBROW).color(th.faint).truncate(),
            );
            if let Some(on) = on {
                r = r.on_press_tx(move |s: &mut AppState, tx: &mut Tx| on(s, tx, &id));
            }
            body = body.child(r);
        }
        if !threads.list.is_empty() {
            body = body.child(label("Chats", 12.0));
        }
    }
    for (gi, g) in grouped.iter().enumerate() {
        if !g.label.is_empty() {
            body = body.child(label(g.label, if gi == 0 && p.sessions.is_empty() { 4.0 } else { 8.0 }));
        }
        for thread in &g.threads {
            body = body.child(chat_row(s, b, &k("chat"), thread));
        }
    }
    if grouped.is_empty() {
        body = body.child(
            text("Ask about the whole change below, or drag over line numbers or select code, then press a.")
                .key(k("empty"))
                .font(ty::UI)
                .color(th.faint)
                .wrap()
                .px(8.0)
                .py(24.0),
        );
    }
    body = body.children(others(s, b, &p.key));

    col()
        .key(p.key.clone())
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .child(chat_header(ChatHeader {
            key: p.key.clone(),
            children: vec![heading],
            actions,
            on_close: p.on_close,
            ..Default::default()
        }))
        .child(body)
        .children(p.footer)
}

/// D1 hands a session's dot as a colour class.
fn dot_color(class: &str) -> rune::Color {
    let th = t();
    let has = |x: &str| class.contains(x);
    if has("accent") {
        th.accent
    } else if has("del") {
        th.del
    } else if has("mod") {
        th.r#mod
    } else if has("add") {
        th.add
    } else if has("ink") {
        th.ink
    } else {
        th.faint
    }
}

fn chat_row(s: &AppState, b: &Bridge<AppState>, prefix: &str, thread: &Thread) -> El {
    let th = t();
    let threads = &s.threads;
    let open = threads.open.as_deref() == Some(thread.id.as_str());
    let dot = el().size(7.0, 7.0).radius(3.5);
    let dot = match (thread.outdated, threads.status(thread)) {
        (true, _) => dot.border(1.5, th.faint),
        (_, Status::Seen) => dot.border(1.5, th.ink_soft),
        (_, Status::Unread) => dot.fill(th.ink),
        (_, Status::Live) => dot.fill(th.ink).looping(LoopSpec::opacity(1.2, 0.0, 0.3, 1.0)),
        (_, Status::Error) => dot.fill(th.del),
    };
    let question = thread
        .messages
        .iter()
        .find(|m| m.role == Role::User)
        .map_or("", |m| m.text.as_str());
    let title = text(first_line(question))
        .font(TextStyle {
            weight: if open { 500.0 } else { 400.0 },
            ..TITLE
        })
        .color(if thread.outdated { th.muted } else { th.fg })
        .wrap()
        .max_lines(2);
    let mut r = row_look(
        format!("{prefix}/{}", thread.id),
        dot,
        title,
        text(place(&thread.anchor.path, &thread.anchor.label))
            .font(PLACE)
            .color(th.faint)
            .truncate_head(),
    );
    if open {
        r = r.fill(th.subtle);
    }
    let (b, id) = (b.clone(), thread.id.clone());
    r.on_press_tx(move |s: &mut AppState, tx: &mut Tx| {
        s.threads.open_lens(&id);
        sync(s, &b, tx);
    })
}

/// The kind of diff, as the Other diffs rows name it.
fn kind(m: DiffMode) -> &'static str {
    match m {
        DiffMode::Pr => "PR",
        DiffMode::Branch => "Branch",
        DiffMode::Commit => "Commit",
        DiffMode::Range => "Range",
        DiffMode::Worktree => "Local",
    }
}

/// The page on another diff, the rest of the url as it is.
fn go(b: &Bridge<AppState>, e: &Elsewhere, opening: Option<String>) -> impl Fn(&mut AppState, &mut Tx) + 'static {
    let (b, params) = (b.clone(), e.params.clone());
    move |s, tx| {
        if let Some(id) = &opening {
            s.threads.opening = Some(id.clone());
        }
        let mut next: Vec<(&str, Option<&str>)> = ["from", "to", "branch", "commits", "commit", "on", "pr", "view"]
            .into_iter()
            .map(|k| (k, None))
            .collect();
        next.extend(params.iter().map(|(k, v)| (k.as_str(), Some(v.as_str()))));
        s.shell.navigate_params(&next, false, Nav::default(), &b, tx);
    }
}

/// Chats about the repo's other diffs, so a renamed branch or a rebase never loses one.
fn others(s: &AppState, b: &Bridge<AppState>, prefix: &str) -> Option<El> {
    let th = t();
    let (repo, scope) = s.threads.where_();
    let k = |name: &str| format!("{prefix}/{name}");
    let have = s.threads.elsewhere.as_ref().filter(|(at, _)| at == scope);
    if have.is_none() && ASKED.with_borrow(|a| a.as_ref() != Some(scope)) {
        // re-fetched when (repo, scope) changes
        let (b, repo, scope) = (b.clone(), repo.to_string(), scope.clone());
        return Some(on_mount(k("others/fetch"), move |_, _| {
            if ASKED.with_borrow(|a| a.as_ref() == Some(&scope)) {
                return;
            }
            ASKED.set(Some(scope.clone()));
            let (b2, repo, scope) = (b.clone(), repo.clone(), scope.clone());
            let at = scope.clone();
            b.command(
                async move { sloppy_chat::other_threads(&repo, at.as_str()).await },
                move |s, tx, r| {
                    let result = r.map_err(|e| e.to_string());
                    s.threads.update(&b2, ChatMsg::Elsewhere { scope, result }, tx);
                },
            );
        }));
    }
    let list = match have {
        Some((_, Ok(list))) if !list.is_empty() => list,
        _ => return None,
    };
    let open = OPEN.get();
    let total: usize = list.iter().map(|e| e.threads.len()).sum();
    let mut out = col().mt(12.0).child(el().h(1.0).w_full().fill(th.line)).child(
        row()
            .key(k("others"))
            .role("button")
            .focusable(true)
            .expanded(open)
            .mt(4.0)
            .px(8.0)
            .py(8.0)
            .gap(6.0)
            .items_center()
            .child(
                text("›")
                    .font(ty::UI)
                    .color(th.faint)
                    .rotate(if open { FRAC_PI_2 } else { 0.0 }),
            )
            .child(
                text("Other diffs")
                    .font(TextStyle {
                        weight: 500.0,
                        ..ty::UI
                    })
                    .color(th.fg),
            )
            .child(text(total.to_string()).font(ty::UI.features(ty::TNUM)).color(th.faint))
            .on_press(|_: &mut AppState| OPEN.set(!OPEN.get())),
    );
    if !open {
        return Some(out);
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_millis() as f64);
    for (ei, e) in list.iter().enumerate() {
        let sk = k(&format!("other/{}", e.scope.as_str()));
        let more = MORE.with_borrow(|m| m.contains(e.scope.as_str()));
        let at = e.threads.first().map_or("", |x| x.at.as_str());
        let mut group = col().mt(if ei == 0 { 4.0 } else { 12.0 }).child(
            row()
                .key(sk.clone())
                .role("link")
                .focusable(true)
                .gap(8.0)
                .items_center()
                .radius(8.0)
                .px(8.0)
                .py(4.0)
                .hover(th.subtle)
                .help(e.label.clone())
                .child(
                    text(e.label.clone())
                        .font(TextStyle { weight: 500.0, ..TITLE })
                        .color(th.fg)
                        .truncate()
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(
                    text(format!("{} · {}", kind(e.kind), time_ago(at, now)))
                        .font(TextStyle::new(10.5, 400.0).features(ty::TNUM))
                        .color(th.faint),
                )
                .on_press_tx(go(b, e, None)),
        );
        let shown = if more { e.threads.len() } else { e.threads.len().min(3) };
        for x in &e.threads[..shown] {
            let ElsewhereAnchor { path, label } = &x.anchor;
            group = group.child(
                col()
                    .key(format!("{sk}/{}", x.id))
                    .role("link")
                    .focusable(true)
                    .radius(8.0)
                    .py(5.0)
                    .pr(8.0)
                    .pl(24.0)
                    .hover(th.subtle)
                    .child(text(x.question.clone()).font(TITLE).color(th.muted).truncate())
                    .child(
                        text(place(path, label))
                            .font(PLACE)
                            .color(th.faint)
                            .truncate_head()
                            .mt(2.0),
                    )
                    .on_press_tx(go(b, e, Some(x.id.clone()))),
            );
        }
        if e.threads.len() > 3 && !more {
            let scope = e.scope.as_str().to_string();
            group = group.child(
                row()
                    .key(format!("{sk}/more"))
                    .role("button")
                    .focusable(true)
                    .py(4.0)
                    .pr(8.0)
                    .pl(24.0)
                    .hover_group()
                    .child(
                        text(format!("{} more", e.threads.len() - 3))
                            .font(ty::META)
                            .color(th.faint)
                            .group_color(th.muted),
                    )
                    .on_press(move |_: &mut AppState| {
                        MORE.with_borrow_mut(|m| m.insert(scope.clone()));
                    }),
            );
        }
        out = out.child(group);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::place;

    #[test]
    fn places() {
        assert_eq!(place("src/cart.ts", "lines 12–15"), "L12–15 · cart.ts");
        assert_eq!(place("src/cart.ts", "whole file"), "whole file · cart.ts");
        assert_eq!(place("", "whole change"), "whole change");
    }
}
