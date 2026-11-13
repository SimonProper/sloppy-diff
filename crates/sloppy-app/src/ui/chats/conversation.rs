//! owner: D5-WP7 — 50 §7.3–7.4: Conversation and its suggestion cards
//! Keys under `key` (the dock passes `chat-dock/<thread>`): ChatHeader's and Composer's, `{key}/body` (the
//! scroll), `{key}/turn/{i}`, `{key}/meta/{i}` (TurnMeta), `{key}/retry`, `{key}/delete`,
//! `{key}/card/{i}.{n}/{copy,jump,comment,review}`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use rune::{Cx, El, ScrollSpec, TextStyle, Tx, col, el, row, text};
use sloppy_core::types::{AgentProvider, Anchor, Effort, Message, Role, ShownSuggestion, Side, Suggestion, Thread};

use super::lens::{field, field_lens, on_mount, stream, take_focus, typed};
use super::threads::{ChatOpts, Live, Tuned};
use super::trail::{Trail, trail};
use crate::AppState;
use crate::bridge::Bridge;
use crate::ui::agents::{PickersProps, agent_pickers};
use crate::ui::chat::editor::field::{ChatFieldOpts, chat_field};
use crate::ui::chat::extension_of;
use crate::ui::chat::lines_chip::{On, OnAnchor};
use crate::ui::chat::refs::AnswerRefs;
use crate::ui::chat::stream_text::{StreamText, stream_text};
use crate::ui::chat::{
    ChatHeader, Composer, Expand, MarkdownOpts, TurnMeta, UserMessage, Working, chat_header, composer, markdown,
    model_markdown, turn_meta, user_message, worked_for, working,
};
use crate::ui::chats::added_lines;
use crate::ui::visual::{Look, Size, Variant, alpha, button, path_text, t, ty};

pub struct Conversation<'a> {
    pub key: String,
    pub thread: &'a Thread,
    /// the section or file the lines are in
    pub title: String,
    /// a second, quieter line under the title
    pub detail: String,
    /// the title shows the lines in the diff when pressed
    pub on_reveal: Option<On>,
    /// a suggestion's place or a chip shows its lines, or its file, in the diff
    pub on_jump: OnAnchor,
    pub on_back: Option<On>,
    pub expand: Option<Expand>,
    pub on_close: Option<On>,
}

/// A suggestion on its way to GitHub, sent, or turned down.
#[derive(Debug, Clone, PartialEq)]
enum Drafted {
    /// with `post`
    Sending(bool),
    Posted,
    Added,
    Failed(String),
}

#[derive(Default)]
struct Local {
    /// a follow-up (or retry) on its way, by thread: its request id
    sending: HashMap<String, u64>,
    /// the composer's error, by thread
    failure: HashMap<String, String>,
    /// the thread whose Delete is asking to be sure
    confirming: Option<String>,
    /// by `{thread}/{i}.{n}`
    drafted: HashMap<String, Drafted>,
    /// when a suggestion was copied, by the same key
    copied: HashMap<String, Instant>,
    /// messages each thread had when it was last shown
    count: HashMap<String, usize>,
    /// the question sent last while it was open, by thread; and whether it was scrolled to
    sent: HashMap<String, (usize, bool)>,
}

thread_local! {
    static LOCAL: RefCell<Local> = RefCell::default();
    /// a conversation with a live answer was shown at this time: `Working for` ticks
    static TICK: Cell<Option<Instant>> = const { Cell::new(None) };
}

const COPIED_FOR: Duration = Duration::from_millis(1200);
const TICK_EVERY: Duration = Duration::from_millis(500);

/// True when the view must run again: a live answer's clock ticked (every 500 ms), or a suggestion's
/// `Copied` turned back. The app's poll calls it (INT follow-up, as `turn_meta::poll`).
pub fn poll() -> bool {
    let ticked = TICK.get().is_some_and(|at| at.elapsed() >= TICK_EVERY);
    if ticked {
        TICK.set(None);
    }
    let copied = LOCAL.with_borrow_mut(|l| {
        let before = l.copied.len();
        l.copied.retain(|_, at| at.elapsed() < COPIED_FOR);
        l.copied.len() != before
    });
    ticked || copied
}

/// `{max(1, round(ms/1000))}s`
pub fn sec(ms: Option<f64>) -> String {
    format!("{}s", (ms.unwrap_or(0.0) / 1000.0 + 0.5).floor().max(1.0))
}

/// `<$0.001`, `$0.012`, `$1.25`
pub fn money(usd: f64) -> String {
    if usd < 0.001 {
        "<$0.001".into()
    } else if usd < 0.1 {
        format!("${usd:.3}")
    } else {
        format!("${usd:.2}")
    }
}

/// `950`, `1.2k`, `12k`
pub fn tokens(n: u64) -> String {
    match n {
        0..1000 => n.to_string(),
        1000..10_000 => format!("{:.1}k", n as f64 / 1000.0),
        _ => format!("{:.0}k", n as f64 / 1000.0),
    }
}

/// Where a suggested comment goes, labelled like a thread's lines.
fn where_(s: &Suggestion) -> String {
    match s {
        Suggestion::Reply { .. } => "reply to a review thread".into(),
        Suggestion::Review { line: None, .. } => "whole file".into(),
        Suggestion::Review {
            line: Some(line),
            start_line,
            side,
            ..
        } => {
            let lines = match start_line {
                Some(start) => format!("lines {start}–{line}"),
                None => format!("line {line}"),
            };
            if *side == Side::Old {
                format!("{lines}, old side")
            } else {
                lines
            }
        }
    }
}

/// A suggestion to paste into an agent: where it's about, as `path:12-14`, above it.
fn copy_text(s: &Suggestion) -> String {
    match s {
        Suggestion::Reply { body, .. } => body.clone(),
        Suggestion::Review {
            path,
            line,
            start_line,
            side,
            body,
        } => {
            let at = match (line, start_line) {
                (None, _) => String::new(),
                (Some(l), Some(s)) => format!(":{s}-{l}"),
                (Some(l), None) => format!(":{l}"),
            };
            let old = if *side == Side::Old { " (old side)" } else { "" };
            format!("{path}{at}{old}\n\n{body}")
        }
    }
}

/// The meta line of an answer: model (without a trailing `[…]`), time, cost.
fn meta(m: &Message) -> Vec<String> {
    let model = m.model.as_deref().map(|x| match (x.ends_with(']'), x.find('[')) {
        (true, Some(at)) => x[..at].to_string(),
        _ => x.to_string(),
    });
    vec![
        model.unwrap_or_default(),
        m.duration_ms.map(|ms| sec(Some(ms))).unwrap_or_default(),
        m.cost.map(money).unwrap_or_default(),
    ]
}

const LINK: TextStyle = ty::META;

/// A text button in the meta lines: `faint`, `fg` under the pointer.
fn text_button(key: String, label: &str, color: rune::Color, on: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    let th = t();
    row()
        .key(key)
        .role("button")
        .focusable(true)
        .hover_group()
        .child(text(label).font(LINK).color(color).group_color(th.fg))
        .on_press_tx(on)
}

/// Model and effort for the next question: a chat's own (`tuned`), or the new chat's remembered pick.
pub(super) fn chat_pickers(s: &AppState, cx: &mut Cx<AppState>, thread: Option<&str>) -> El {
    let th = &s.threads;
    let tuned = thread.and_then(|id| th.tuned.get(id));
    let model = tuned.and_then(|t| t.model.clone()).unwrap_or_else(|| th.model.clone());
    let effort = tuned.and_then(|t| t.effort).unwrap_or(th.effort);
    let id = thread.map(str::to_string);
    let tune = move |s: &mut AppState, f: &dyn Fn(&mut Tuned)| match &id {
        Some(id) => f(s.threads.tuned.entry(id.clone()).or_default()),
        None => {
            let mut t = Tuned::default();
            f(&mut t);
            s.threads.pick_new(t.model, t.effort);
        }
    };
    let tune = Rc::new(tune);
    let (t1, t2) = (tune.clone(), tune);
    agent_pickers(
        s,
        cx,
        PickersProps {
            repo: th.config.repo.clone(),
            mode: None,
            model,
            effort,
            on_mode: None,
            on_model: Rc::new(move |s: &mut AppState, _: &mut Tx, m: String| t1(s, &|t| t.model = Some(m.clone()))),
            on_effort: Rc::new(move |s: &mut AppState, _: &mut Tx, e: Effort| t2(s, &|t| t.effort = Some(e))),
            shortcut: false,
            provider: AgentProvider::Claude,
        },
    )
}

pub fn conversation(s: &AppState, b: &Bridge<AppState>, cx: &mut Cx<AppState>, p: Conversation) -> El {
    let th = t();
    let threads = &s.threads;
    let thread = p.thread;
    let id = thread.id.clone();
    let k = |name: &str| format!("{}/{name}", p.key);
    let live = threads.live.get(&id);
    let lost = threads.lost.get(&id).copied().unwrap_or(false);
    let first_answer = thread.messages.iter().position(|m| m.role == Role::Assistant);
    let ends_on_question = thread.messages.last().is_some_and(|m| m.role == Role::User);
    let n = thread.messages.len();
    if live.is_some() {
        // `Working for` ticks while this is shown (see `poll`)
        TICK.set(Some(TICK.get().unwrap_or_else(Instant::now)));
    }

    // a question sent here goes to the top, its answer growing under it
    let sent = LOCAL.with_borrow_mut(|l| {
        let before = *l.count.entry(id.clone()).or_insert(n);
        if n > before && ends_on_question {
            l.sent.insert(id.clone(), (n - 1, false));
        }
        l.count.insert(id.clone(), n);
        l.sent.get(&id).copied()
    });

    // the answer being written, in the place its message will take
    let mut items: Vec<(&Message, Option<&Live>)> = thread.messages.iter().map(|m| (m, None)).collect();
    let pending;
    if let Some(l) = live.filter(|_| ends_on_question) {
        pending = Message {
            role: Role::Assistant,
            text: l.answer.text.clone(),
            refs: None,
            context: None,
            created_at: String::new(),
            display: None,
            suggestions: Vec::new(),
            steps: None,
            thinking_tokens: None,
            thinking_ms: None,
            cost: None,
            duration_ms: None,
            model: None,
            provider: None,
            error: None,
        };
        items.push((&pending, Some(l)));
    }
    // questions and the answers to them, by the index of their first message
    let mut turns: Vec<(usize, Vec<usize>)> = Vec::new();
    for (i, (m, _)) in items.iter().enumerate() {
        if m.role == Role::User || turns.is_empty() {
            turns.push((i, Vec::new()));
        }
        turns.last_mut().unwrap().1.push(i);
    }

    let body_key = k("body");
    let retry = {
        let (b, id) = (b.clone(), id.clone());
        move |s: &mut AppState, _: &mut Tx| {
            LOCAL.with_borrow_mut(|l| l.failure.remove(&id));
            let req = s.threads.retry(&b, &id);
            LOCAL.with_borrow_mut(|l| l.sending.insert(id.clone(), req));
        }
    };
    let deleting = || -> El {
        let confirming = LOCAL.with_borrow(|l| l.confirming.as_deref() == Some(id.as_str()));
        if confirming {
            let (b, id) = (b.clone(), id.clone());
            row()
                .key(k("delete"))
                .role("button")
                .focusable(true)
                .radius(th.radius(crate::ui::visual::Radius::Full))
                .px(8.0)
                .fill(alpha(th.del, 10.0))
                .hover(alpha(th.del, 15.0))
                .child(
                    text("Delete question")
                        .font(TextStyle { weight: 500.0, ..LINK })
                        .color(th.del),
                )
                .on_press(move |s: &mut AppState| {
                    LOCAL.with_borrow_mut(|l| l.confirming = None);
                    s.threads.remove(&b, &id);
                })
        } else {
            let id = id.clone();
            text_button(k("delete"), "Delete", th.faint, move |_, _| {
                LOCAL.with_borrow_mut(|l| l.confirming = Some(id.clone()));
            })
            .hover_group()
        }
    };

    let mut inner = col().w_full().max_w(768.0);
    let viewport = rune::memo::layout_size(&body_key).map_or(0.0, |[_, h]| h);
    let last_turn = turns.len().saturating_sub(1);
    for (ti, (start, members)) in turns.iter().enumerate() {
        let mut turn = col().key(k(&format!("turn/{start}"))).w_full();
        if ti == last_turn && sent.is_some_and(|(at, _)| at == *start) {
            turn = turn.min_h((viewport - 16.0 - 24.0).max(0.0));
        }
        for &i in members {
            let (m, item_live) = items[i];
            let last = i + 1 == n;
            if m.role == Role::User {
                turn = turn.child(user_message(UserMessage {
                    text: m.text.clone(),
                    context: m.context.clone().unwrap_or_default(),
                    on_jump: Some(p.on_jump.clone()),
                    first: i == 0,
                }));
                continue;
            }
            let mut answer = col().w_full().mt(14.0);
            let steps = item_live.map_or_else(|| m.steps.as_deref().unwrap_or_default(), |l| &l.answer.steps[..]);
            answer = answer.children(trail(Trail {
                key: k(&format!("trail/{i}")),
                steps,
                working: item_live.is_some_and(|l| l.answer.text.is_empty()),
                thinking_ms: m.thinking_ms,
                thinking_tokens: m.thinking_tokens.unwrap_or(0),
                prefer_open: threads.trail_open,
            }));
            if let Some(error) = &m.error {
                // a stopped or failed turn's line, a session's too
                let stopped = error == "Cancelled";
                let mut children = Vec::new();
                if last && live.is_none() {
                    children.push(text_button(
                        k("retry"),
                        if stopped { "Ask again" } else { "Retry" },
                        th.faint,
                        retry.clone(),
                    ));
                }
                if Some(i) == first_answer {
                    children.push(deleting());
                }
                answer = answer.child(turn_meta(TurnMeta {
                    key: k(&format!("meta/{i}")),
                    parts: vec![if stopped {
                        format!("Stopped after {}", sec(m.duration_ms))
                    } else {
                        String::new()
                    }],
                    error: (!stopped).then(|| format!("Couldn't answer: {error}")),
                    copy: None,
                    children,
                }));
            } else {
                let props = StreamText {
                    text: m.text.clone(),
                    streaming: item_live.is_some(),
                    display: m.display.clone(),
                    fresh: false,
                    refs: Some(
                        AnswerRefs::new(s, format!("{id}/{i}"), m.refs.clone(), threads.config.files.clone())
                            .source(threads.config.repo.clone(), threads.config.to.clone())
                            .on_jump(Some(p.on_jump.clone())),
                    ),
                };
                let (st, lens, mount) = stream(s, &format!("{id}/{i}"));
                let settled = st.settled(&props);
                answer = answer.child(stream_text(st, move |s| lens(s), props)).children(mount);
                if settled {
                    if !m.suggestions.is_empty() {
                        answer = answer.child(cards(s, b, &k(""), &id, i, &m.suggestions, &p.on_jump));
                    }
                    answer = answer.child(turn_meta(TurnMeta {
                        key: k(&format!("meta/{i}")),
                        parts: meta(m),
                        error: None,
                        copy: Some(m.text.clone()),
                        children: (Some(i) == first_answer).then(deleting).into_iter().collect(),
                    }));
                } else if let Some(l) = item_live {
                    let a = &l.answer;
                    let activity = if !a.text.is_empty() {
                        "Writing".to_string()
                    } else {
                        match a.steps.last() {
                            Some(sloppy_core::types::Step::Tool { text, .. }) => text.clone(),
                            Some(sloppy_core::types::Step::Thinking { .. }) => "Thinking".into(),
                            _ => a.status.clone(),
                        }
                    };
                    answer = answer.child(working(Working {
                        label: format!("Working for {}", worked_for(l.started_at.elapsed().as_millis() as u64)),
                        activity: Some(activity),
                        children: Vec::new(),
                    }));
                } else {
                    answer = answer.child(el().mt(10.0).h(16.0));
                }
            }
            turn = turn.child(answer);
        }
        inner = inner.child(turn);
    }
    if live.is_none() && lost && ends_on_question {
        inner = inner.child(turn_meta(TurnMeta {
            key: k("lost"),
            parts: vec!["This answer was interrupted".into()],
            children: vec![text_button(k("retry"), "Ask again", th.faint, retry.clone())],
            ..Default::default()
        }));
    }
    if let Some((at, false)) = sent {
        let (turn, id) = (k(&format!("turn/{at}")), id.clone());
        inner = inner.child(on_mount(format!("{turn}/sent"), move |_, tx| {
            let first = LOCAL.with_borrow_mut(|l| match l.sent.get_mut(&id) {
                Some((_, scrolled @ false)) => {
                    *scrolled = true;
                    true
                }
                _ => false,
            });
            if first {
                tx.scroll_key_to(turn.clone(), 16.0);
            }
        }));
    }

    let body = col()
        .key(body_key)
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: true })
        .px(12.0)
        .pt(16.0)
        .pb(24.0)
        .child(row().w_full().justify_center().child(inner));

    // what the follow-up's ask came back with: an error shows in the composer
    let (sending, failure) = LOCAL.with_borrow(|l| (l.sending.get(&id).copied(), l.failure.get(&id).cloned()));
    let took = sending.filter(|req| threads.asked.contains_key(req)).map(|req| {
        let id = id.clone();
        on_mount(k(&format!("took/{req}")), move |s, _| {
            let Some(result) = s.threads.asked.remove(&req) else {
                return;
            };
            LOCAL.with_borrow_mut(|l| {
                l.sending.remove(&id);
                if let Err(e) = result {
                    l.failure.insert(id.clone(), e);
                }
            });
        })
    });
    let removed = threads.removed.contains_key(&id).then(|| {
        let id = id.clone();
        on_mount(k("removed"), move |s, _| {
            if let Some(Err(e)) = s.threads.removed.remove(&id) {
                LOCAL.with_borrow_mut(|l| l.failure.insert(id.clone(), e));
            }
        })
    });
    // an answer is read once it's on screen, the marker's dot goes hollow
    let seen = (live.is_none() && threads.status(thread) == super::threads::Status::Unread).then(|| {
        let id = id.clone();
        on_mount(k(&format!("seen/{n}")), move |s, _| s.threads.mark_seen(&id))
    });

    let cost: f64 = thread.messages.iter().filter_map(|m| m.cost).sum();
    let spent = [
        thread
            .session_tokens
            .filter(|n| *n > 0)
            .map(|n| format!("{} tokens", tokens(n)))
            .unwrap_or_default(),
        if cost > 0.0 { money(cost) } else { String::new() },
    ]
    .into_iter()
    .filter(|x| !x.is_empty())
    .collect::<Vec<_>>()
    .join(" · ");
    let reply = threads.replies.get(&id).map_or("", String::as_str);
    let on_stop: Option<On> = live.map(|_| {
        let id = id.clone();
        Rc::new(move |s: &mut AppState, _: &mut Tx| s.threads.cancel(&id)) as On
    });
    let send = {
        let (b, id) = (b.clone(), id.clone());
        move |s: &mut AppState, _: &mut Tx, text: String| {
            LOCAL.with_borrow_mut(|l| l.failure.remove(&id));
            let req = s.threads.ask(&b, &text, Some(&id), ChatOpts::default());
            LOCAL.with_borrow_mut(|l| l.sending.insert(id.clone(), req));
        }
    };
    let field_id = id.clone();
    let (st, sync_field) = field(s, &id, reply);
    let field = chat_field(
        st,
        field_lens(&id),
        ChatFieldOpts {
            key: p.key.clone(),
            placeholder: "Follow up".into(),
            hints: [String::new(), "⌘↵ to send".into()],
            language: Some(extension_of(&thread.anchor.path)),
            busy: sending.is_some() || live.is_some(),
            bare: true,
            on_send: Some(Rc::new(send)),
            on_stop,
            on_change: Some(Rc::new(move |s: &mut AppState, _: &mut Tx, text: String| {
                typed(&field_id, &text);
                s.threads.replies.insert(field_id.clone(), text);
                s.threads.settle();
            })),
            ..Default::default()
        },
    );
    let adding = threads.attached.get(&id).is_some_and(|a| !a.is_empty());
    let below = chat_pickers(s, cx, Some(&id));
    let foot = composer(Composer {
        key: p.key.clone(),
        children: vec![field],
        above: adding.then(|| added_lines(threads, &id, p.on_jump.clone())),
        below: Some(below),
        spent: (!spent.is_empty()).then_some(spent),
        error: failure,
        ..Default::default()
    });

    col()
        .key(p.key.clone())
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .child(chat_header(ChatHeader {
            key: p.key.clone(),
            title: p.title,
            detail: p.detail,
            on_reveal: p.on_reveal,
            reveal_title: "Show these lines in the diff".into(),
            on_back: p.on_back,
            on_close: p.on_close,
            expand: p.expand,
            ..Default::default()
        }))
        .child(body)
        .child(foot)
        .children(took)
        .children(sync_field)
        .children(removed)
        .children(seen)
        .children(take_focus(s, &id))
}

/// The answer's suggested comments (50 §7.4).
fn cards(
    s: &AppState,
    b: &Bridge<AppState>,
    prefix: &str,
    id: &str,
    i: usize,
    list: &[ShownSuggestion],
    on_jump: &OnAnchor,
) -> El {
    let th = t();
    let review = s.threads.review();
    let meta = ty::META.features(ty::TNUM);
    col()
        .mt(12.0)
        .gap(8.0)
        .children(list.iter().enumerate().map(|(n, shown)| {
            let sug = &shown.suggestion;
            let key = format!("{id}/{i}.{n}");
            let ck = |name: &str| format!("{prefix}card/{i}.{n}/{name}");
            let (drafted, copied) = LOCAL.with_borrow(|l| {
                (
                    l.drafted.get(&key).cloned(),
                    l.copied.get(&key).is_some_and(|at| at.elapsed() < COPIED_FOR),
                )
            });
            let mut top = row()
                .gap(8.0)
                .items_center()
                .child(text(format!("#{}", n + 1)).font(meta).color(th.faint));
            let place = |path: &str| {
                row()
                    .gap(8.0)
                    .min_w(0.0)
                    .shrink()
                    .items_center()
                    .child(path_text(path).font(TextStyle { weight: 500.0, ..meta }).color(th.fg))
                    .child(text(where_(sug)).font(meta).color(th.faint))
            };
            top = match sug {
                Suggestion::Review { path, .. } => {
                    let anchor = Anchor {
                        path: path.clone(),
                        label: where_(sug),
                        code: String::new(),
                        hunk: shown.span.as_ref().map(|x| x.hunk.clone()),
                        start: shown.span.as_ref().map(|x| x.start),
                        end: shown.span.as_ref().map(|x| x.end),
                        side: shown.span.as_ref().and_then(|x| x.side),
                    };
                    let jump = on_jump.clone();
                    top.child(
                        place(path)
                            .key(ck("jump"))
                            .role("button")
                            .focusable(true)
                            .ml(-4.0)
                            .px(4.0)
                            .radius(6.0)
                            .hover(th.subtle)
                            .help(format!("Show {path} in the diff"))
                            .on_press_tx(move |s: &mut AppState, tx: &mut Tx| jump(s, tx, &anchor)),
                    )
                }
                Suggestion::Reply { .. } => top.child(text(where_(sug)).font(meta).color(th.faint)),
            };
            let body = shown.display.as_deref().unwrap_or(match sug {
                Suggestion::Review { body, .. } | Suggestion::Reply { body, .. } => body,
            });
            let copy = {
                let (text, key) = (copy_text(sug), key.clone());
                move |s: &mut AppState, tx: &mut Tx| {
                    tx.copy(text.clone());
                    // I9 / D5-R89: a copy outside the diff is never a code reference
                    s.diff.clear_last_copy();
                    LOCAL.with_borrow_mut(|l| l.copied.insert(key.clone(), Instant::now()));
                    tx.wake_after(COPIED_FOR);
                }
            };
            let mut actions = row()
                .mt(8.0)
                .flex_wrap()
                .gap(12.0)
                .items_center()
                .child(text_button(
                    ck("copy"),
                    if copied { "Copied" } else { "Copy" },
                    th.faint,
                    copy,
                ))
                .child(el().grow(1.0));
            if let Some(r) = &review {
                let mut state = row()
                    .h(24.0)
                    .gap(12.0)
                    .items_center()
                    .live_region(rune::LiveRegion::Polite);
                state = match &drafted {
                    Some(Drafted::Sending(_)) => state.child(text("Sending…").font(meta).color(th.faint)),
                    Some(Drafted::Posted) => state.child(text("Posted").font(meta).color(th.muted)),
                    Some(Drafted::Added) => state.child(
                        row()
                            .gap(6.0)
                            .items_center()
                            .child(el().size(6.0, 6.0).radius(3.0).fill(th.accent))
                            .child(text("In your review").font(meta).color(th.muted)),
                    ),
                    None | Some(Drafted::Failed(_)) => {
                        let draft = |post: bool| {
                            let (b, key, sug) = (b.clone(), key.clone(), sug.clone());
                            move |s: &mut AppState, _: &mut Tx| {
                                let sending = LOCAL.with_borrow_mut(|l| {
                                    let busy = matches!(
                                        l.drafted.get(&key),
                                        Some(Drafted::Sending(_) | Drafted::Posted | Drafted::Added)
                                    );
                                    if !busy {
                                        l.drafted.insert(key.clone(), Drafted::Sending(post));
                                    }
                                    !busy
                                });
                                if sending {
                                    s.threads.comment(&b, &key, sug.clone(), post);
                                }
                            }
                        };
                        if !r.pending {
                            state = state.child(
                                text_button(ck("comment"), "Comment", th.faint, draft(true))
                                    .help("Posts it on GitHub now"),
                            );
                        }
                        let look = Look {
                            variant: Variant::Outline,
                            size: Size::Sm,
                            ..Look::default()
                        };
                        let start = draft(false);
                        state.child(
                            button(look)
                                .key(ck("review"))
                                .help("Adds it to your pending review, only you see it until you finish the review")
                                .child(look.label(if r.pending { "Add to review" } else { "Start a review" }))
                                .on_press_tx(start),
                        )
                    }
                };
                actions = actions.child(state);
            }
            // what GitHub said
            let sent = match drafted {
                Some(Drafted::Sending(post)) if s.threads.commented.contains_key(&key) => Some(post),
                _ => None,
            };
            let took = sent.map(|post| {
                let key = key.clone();
                on_mount(ck("took"), move |s, _| {
                    let Some(result) = s.threads.commented.remove(&key) else {
                        return;
                    };
                    LOCAL.with_borrow_mut(|l| {
                        l.drafted.insert(
                            key.clone(),
                            match result {
                                Ok(_) if post => Drafted::Posted,
                                Ok(_) => Drafted::Added,
                                Err(e) => Drafted::Failed(e),
                            },
                        )
                    });
                })
            });
            let mut card = col()
                .radius(th.radius * 1.25)
                .border(1.0, th.line)
                .px(12.0)
                .pt(8.0)
                .pb(10.0)
                .child(top)
                .child(col().mt(6.0).child(markdown(
                    &model_markdown(body),
                    MarkdownOpts {
                        highlight: true,
                        selectable: true,
                        base_size: Some(13.0),
                        ..Default::default()
                    },
                )))
                .child(actions)
                .children(took);
            if let Some(Drafted::Failed(e)) = drafted {
                card = card.child(text(e).font(meta).color(th.del).mt(6.0).wrap());
            }
            card
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(sec(None), "1s");
        assert_eq!(sec(Some(400.0)), "1s");
        assert_eq!(sec(Some(1500.0)), "2s");
        assert_eq!(sec(Some(12_400.0)), "12s");
        assert_eq!(money(0.0004), "<$0.001");
        assert_eq!(money(0.0123), "$0.012");
        assert_eq!(money(0.25), "$0.25");
        assert_eq!(money(1.5), "$1.50");
        assert_eq!(tokens(950), "950");
        assert_eq!(tokens(1234), "1.2k");
        assert_eq!(tokens(12_345), "12k");
    }

    #[test]
    fn places_and_copies() {
        let review = |line, start_line, side| Suggestion::Review {
            path: "src/a.ts".into(),
            side,
            line,
            start_line,
            body: "Rename it.".into(),
        };
        assert_eq!(where_(&review(None, None, Side::New)), "whole file");
        assert_eq!(where_(&review(Some(4), None, Side::New)), "line 4");
        assert_eq!(where_(&review(Some(6), Some(4), Side::Old)), "lines 4–6, old side");
        let reply = Suggestion::Reply {
            thread: "T".into(),
            body: "Done.".into(),
        };
        assert_eq!(where_(&reply), "reply to a review thread");
        assert_eq!(copy_text(&reply), "Done.");
        assert_eq!(copy_text(&review(None, None, Side::New)), "src/a.ts\n\nRename it.");
        assert_eq!(
            copy_text(&review(Some(6), Some(4), Side::Old)),
            "src/a.ts:4-6 (old side)\n\nRename it."
        );
        let m = |model: &str| Message {
            model: Some(model.into()),
            duration_ms: Some(2400.0),
            cost: Some(0.05),
            ..serde_json::from_str(r#"{"role":"assistant","text":"","createdAt":""}"#).unwrap()
        };
        assert_eq!(meta(&m("opus[1m]")), ["opus", "2s", "$0.050"]);
        assert_eq!(meta(&m("sonnet")), ["sonnet", "2s", "$0.050"]);
    }
}
