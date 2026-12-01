//! owner: D5-WP7 — 50 §7.2: ChatsLens
//! The docked panel (`chat-dock`) and the full-window lens (`chat-dock/lens`, a modal). Keys under them start
//! with `chat-dock/`, so D1's `typing` holds while anything in them has focus (02 §4.4).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use rune::{Cx, El, Key, KeyEvent, Tx, col, el, row};
use sloppy_chat::{group_threads, section_label};
use sloppy_core::types::{Anchor, Guide, Thread, lines_of};

use super::conversation::chat_pickers;
use super::conversation::{Conversation, conversation};
use super::hunk_excerpt::{HunkExcerpt, hunk_excerpt};
use super::question_list::{QuestionList, question_list};
use super::rows::reveal_anchor;
use super::threads::{ChatOpts, sync};
use crate::AppState;
use crate::bridge::Bridge;
use crate::ui::chat::editor::field::{ChatFieldOpts, Commands, EditorState, chat_field};
use crate::ui::chat::extension_of;
use crate::ui::chat::images::{self, Bag};
use crate::ui::chat::lines_chip::{On, OnAnchor};
use crate::ui::chat::stream_text::StreamTextState;
use crate::ui::chat::{Composer, Expand, composer};
use crate::ui::chats::added_lines;
use crate::ui::visual::primitives::shadows;
use crate::ui::visual::{Depth, t};

/// A D1-provided agent session row in the QuestionList (50 §7.5).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SessionRow {
    pub id: String,
    pub title: String,
    pub status: String,
    /// the dot class, from D1
    pub dot: String,
}

#[derive(Default)]
pub struct ChatsLensOpts {
    /// D1's right dock; false = the full-window lens (ChatsLayer)
    pub docked: bool,
    /// `diff.guide` in the Guide view (section titles and `§n`), else None
    pub guide: Option<Arc<Guide>>,
    pub sessions: Vec<SessionRow>,
    /// a session row was clicked (its id)
    pub on_session: Option<Rc<dyn Fn(&mut AppState, &mut Tx, &str)>>,
    /// "Jump to"; None = `reveal_anchor` (D1 passes `showInDiff`)
    pub on_show: Option<Rc<dyn Fn(&mut AppState, &mut Tx, &Anchor)>>,
}

// ---- the fields and answers' state (in Threads), and what the old components kept --------------------------

thread_local! {
    /// The text each field last took from, or gave to, `Threads`: a field takes its text again only when
    /// that changed outside it (`add` appending, an ask clearing it, a restore).
    static SYNCED: RefCell<HashMap<String, String>> = RefCell::default();
    /// the new chat's ask on its way: its request id
    static STARTING: Cell<Option<u64>> = const { Cell::new(None) };
    static FAILURE: RefCell<String> = RefCell::default();
    /// `\`: the questions pane hidden where there's room for it, shown over the excerpt where not
    static FLIPPED: Cell<bool> = const { Cell::new(false) };
    /// What a view shows until Threads has a field's or an answer's state (one each per thread).
    static NO_FIELD: &'static EditorState = Box::leak(Box::default());
    static NO_STREAM: &'static StreamTextState = Box::leak(Box::default());
}

/// The field `id` ("" = the new chat, a thread id, "composer") to show, holding `text`, and the element that
/// brings it up to date when `text` changed outside it (the field shows the old text for that frame).
pub(super) fn field<'a>(s: &'a AppState, id: &str, text: &str) -> (&'a EditorState, Option<El>) {
    let st = s.threads.fields.get(id);
    let synced = st.is_some() && SYNCED.with_borrow(|m| m.get(id).map(String::as_str) == Some(text));
    let update = (!synced).then(|| {
        let (id, text) = (id.to_string(), text.to_string());
        let mut h = std::hash::DefaultHasher::new();
        std::hash::Hash::hash(&text, &mut h);
        on_mount(
            format!("field-sync/{id}/{}", std::hash::Hasher::finish(&h)),
            move |s, _| {
                if SYNCED.with_borrow(|m| m.get(&id) == Some(&text)) && s.threads.fields.contains_key(&id) {
                    return;
                }
                s.threads.fields.entry(id.clone()).or_default().set_value(&text);
                SYNCED.with_borrow_mut(|m| m.insert(id.clone(), text.clone()));
            },
        )
    });
    (st.unwrap_or_else(|| NO_FIELD.with(|e| *e)), update)
}

pub(super) fn field_lens(id: &str) -> impl for<'a> Fn(&'a mut AppState) -> &'a mut EditorState + 'static {
    let id = id.to_string();
    move |s| s.threads.fields.entry(id.clone()).or_default()
}

/// What the field `id` typed, now its chat's text too.
pub(super) fn typed(id: &str, text: &str) {
    SYNCED.with_borrow_mut(|m| m.insert(id.to_string(), text.to_string()));
}

/// D5-R55 step 9 and `r`: the field of chat `id` takes the focus.
pub(super) fn focus(s: &mut AppState, id: &str) {
    s.threads.fields.entry(id.to_string()).or_default().focus();
}

/// The StreamText of answer `key`, and the element that gives it its state in Threads when it has none yet
/// (until then it shows as a fresh mount would).
pub(super) fn stream<'a>(s: &'a AppState, key: &str) -> (&'a StreamTextState, StreamLens, Option<El>) {
    let k = key.to_string();
    let lens: StreamLens = Rc::new(move |s: &mut AppState| s.threads.streams.entry(k.clone()).or_default());
    match s.threads.streams.get(key) {
        Some(st) => (st, lens, None),
        None => {
            let l = lens.clone();
            let mount = on_mount(format!("stream-state/{key}"), move |s, _| {
                l(s);
            });
            (NO_STREAM.with(|e| *e), lens, Some(mount))
        }
    }
}

pub(super) type StreamLens = Rc<dyn for<'b> Fn(&'b mut AppState) -> &'b mut StreamTextState>;

/// A 0×0 element that runs `f` after its first layout (and again when it moves): how a view starts what it
/// can't do itself. `f` must do its work once.
pub(super) fn on_mount(key: String, f: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    el().key(key)
        .absolute(0.0, 0.0)
        .size(0.0, 0.0)
        .on_layout_tx(move |s: &mut AppState, _, tx: &mut Tx| f(s, tx))
}

/// Mounted where a field is shown: it takes the focus Threads asked for (D5-R55 step 9).
pub(super) fn take_focus(s: &AppState, id: &str) -> Option<El> {
    let id = id.to_string();
    s.threads.focus_field.then(|| {
        on_mount(format!("take-focus/{id}"), move |s, _| {
            if std::mem::take(&mut s.threads.focus_field) {
                focus(s, &id);
            }
        })
    })
}

// ---- the lens -----------------------------------------------------------------------------------------

pub fn chats_lens(s: &AppState, b: &Bridge<AppState>, cx: &mut Cx<AppState>, o: ChatsLensOpts) -> El {
    let th = &s.threads;
    let thread = th.get(th.open.as_deref());
    if o.docked && !th.expanded {
        return dock(s, b, cx, o, thread);
    }
    match thread {
        Some(t) if !o.docked && th.expanded => lens(s, b, cx, o, t),
        _ => el(),
    }
}

/// What a chat is labelled by: (§n, its guide section's title).
fn place(guide: Option<&Guide>, t: &Thread) -> (Option<String>, Option<String>) {
    let Some(lines) = lines_of(&t.anchor) else {
        return (None, None);
    };
    let part = guide.and_then(|g| g.sections.iter().find(|s| s.hunks.contains(&lines.hunk)));
    (section_label(guide, &lines.hunk), part.map(|p| p.title.clone()))
}

/// "Jump to": out of the lens, then the lines or file shown in the diff.
fn jump(b: &Bridge<AppState>, on_show: Option<OnAnchor>) -> OnAnchor {
    let b = b.clone();
    Rc::new(move |s, tx, a| {
        s.threads.expanded = false;
        match &on_show {
            Some(show) => show(s, tx, a),
            None => reveal_anchor(s, &b, tx, a),
        }
    })
}

fn dock(s: &AppState, b: &Bridge<AppState>, cx: &mut Cx<AppState>, o: ChatsLensOpts, thread: Option<&Thread>) -> El {
    let th = &s.threads;
    let on_jump = jump(b, o.on_show.clone());
    let close: On = {
        let b = b.clone();
        Rc::new(move |s, tx| {
            s.threads.close();
            sync(s, &b, tx);
        })
    };
    let body = match thread {
        Some(t) => {
            let (section, part) = place(o.guide.as_deref(), t);
            let a = &t.anchor;
            let heading = part.unwrap_or_else(|| {
                if a.path.is_empty() {
                    "Whole change".into()
                } else {
                    a.path.clone()
                }
            });
            let detail = [section.unwrap_or_default(), a.label.clone()]
                .into_iter()
                .filter(|x| !x.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            let on_reveal: Option<On> = (!t.outdated && !a.path.is_empty()).then(|| {
                let (jump, a) = (on_jump.clone(), a.clone());
                Rc::new(move |s: &mut AppState, tx: &mut Tx| jump(s, tx, &a)) as On
            });
            let back: On = {
                let b = b.clone();
                Rc::new(move |s, tx| {
                    s.threads.back();
                    sync(s, &b, tx);
                })
            };
            conversation(
                s,
                b,
                cx,
                Conversation {
                    key: format!("chat-dock/{}", t.id),
                    thread: t,
                    title: heading,
                    detail,
                    on_reveal,
                    on_jump: on_jump.clone(),
                    on_back: Some(back),
                    expand: Some(Expand {
                        title: "Every chat, with the lines beside it  e".into(),
                        on: Some(Rc::new(|s: &mut AppState, _: &mut Tx| s.threads.expanded = true)),
                        href: None,
                    }),
                    on_close: Some(close),
                },
            )
        }
        None => question_list(
            s,
            b,
            QuestionList {
                key: "chat-dock/list".into(),
                sessions: o.sessions,
                on_session: o.on_session,
                on_close: Some(close),
                footer: Some(new_chat(s, b, cx, on_jump)),
            },
        ),
    };
    let b = b.clone();
    col()
        .key("chat-dock")
        .label("Agent")
        .grow(1.0)
        .w_full()
        .h_full()
        .min_h(0.0)
        .min_w(0.0)
        .child(body)
        .on_key(move |s: &mut AppState, ev: &KeyEvent, tx: &mut Tx| keys(s, &b, ev, tx))
        .children(th.open.is_none().then(|| take_focus(s, "")).flatten())
}

/// The docked list's new chat: about the lines added to it, or the whole change (50 §7.2).
fn new_chat(s: &AppState, b: &Bridge<AppState>, cx: &mut Cx<AppState>, on_jump: OnAnchor) -> El {
    let th = &s.threads;
    let adding = th.attached.get("").map_or(&[][..], Vec::as_slice);
    let starting = STARTING.get();
    let start = {
        let b = b.clone();
        Rc::new(move |s: &mut AppState, text: &str| {
            FAILURE.take();
            let images = s.images.of(&Bag::Chat(String::new())).to_vec();
            STARTING.set(Some(s.threads.ask(&b, text, images, None, ChatOpts { retry: false })));
        })
    };
    let send = start.clone();
    let bag = Bag::Chat(String::new());
    let (st, sync_field) = field(s, "", &th.new_chat);
    let field = chat_field(
        st,
        field_lens(""),
        ChatFieldOpts {
            key: "chat-dock/new".into(),
            placeholder: if adding.is_empty() {
                "Ask about the whole change"
            } else {
                "Ask about these"
            }
            .into(),
            hints: [String::new(), "⌘↵ to ask".into()],
            commands: Commands::Skills,
            frame: Some(composer::frame("chat-dock/new")),
            language: adding.first().map(|a| extension_of(&a.anchor.path)),
            busy: starting.is_some(),
            autofocus: true,
            bare: true,
            on_send: Some(Rc::new(move |s: &mut AppState, _: &mut Tx, text: String| {
                send(s, &text)
            })),
            on_change: Some(Rc::new(|s: &mut AppState, _: &mut Tx, text: String| {
                typed("", &text);
                s.threads.new_chat = text;
                s.threads.settle();
            })),
            below: Some(chat_pickers(s, cx, None)),
            on_paste: Some(images::on_paste(bag.clone())),
            attached: !s.images.of(&bag).is_empty(),
            trailing: Some(images::add_button("chat-dock/new", bag.clone())),
            ..Default::default()
        },
    );
    // the ask's outcome: the new chat opens, or why it couldn't
    let took = starting.filter(|req| th.asked.contains_key(req)).map(|req| {
        let b = b.clone();
        on_mount(format!("chat-dock/new/took/{req}"), move |s, tx| {
            let Some(result) = s.threads.asked.remove(&req) else {
                return;
            };
            STARTING.set(None);
            match result {
                Ok(id) => s.threads.open_lens(&id),
                Err(e) => FAILURE.set(e),
            }
            sync(s, &b, tx);
        })
    });
    let error = FAILURE.with_borrow(|f| (!f.is_empty()).then(|| f.clone()));
    col()
        .w_full()
        .children(took)
        .children(sync_field)
        .child(composer(Composer {
            key: "chat-dock/new".into(),
            children: vec![field],
            above: match (
                (!adding.is_empty()).then(|| added_lines(th, "", on_jump)),
                images::strip(s, "chat-dock/new", &bag),
            ) {
                (Some(lines), Some(images)) => Some(col().child(lines).child(images)),
                (lines, images) => lines.or(images),
            },
            error: error.or_else(|| s.images.failure(&bag)),
            drop: Some((bag.clone(), s.images.over.as_ref() == Some(&bag))),
            ..Default::default()
        }))
}

/// The keys of the dock and the lens (50 §7.2).
fn keys(s: &mut AppState, b: &Bridge<AppState>, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let in_field = tx.focused().is_some_and(|k| k.ends_with("#field"));
    let lens = s.threads.expanded;
    // docked, esc leaves a field being typed in first, then the panel. The lens's modal has its own
    if ev.key == Key::Escape && !lens {
        if in_field {
            tx.blur();
        } else {
            s.threads.close();
            sync(s, b, tx);
        }
        return true;
    }
    let Some(id) = s.threads.get(s.threads.open.as_deref()).map(|t| t.id.clone()) else {
        return false;
    };
    let m = ev.mods;
    let dot = matches!(&ev.key, Key::Command('.')) || matches!(&ev.key, Key::Text(t) if t == ".");
    if dot && (m.cmd || m.ctrl) {
        s.threads.cancel(&id);
        return true;
    }
    if m.cmd || m.ctrl || m.alt || m.logo || in_field {
        return false;
    }
    let Key::Text(k) = &ev.key else { return false };
    match k.as_str() {
        "j" | "k" if lens => {
            let order: Vec<String> = group_threads(&s.threads.list)
                .into_iter()
                .flat_map(|g| g.threads)
                .map(|t| t.id)
                .collect();
            let at = order.iter().position(|t| *t == id);
            let next = match (at, k == "j") {
                (Some(i), true) => order.get(i + 1),
                (Some(i), false) => i.checked_sub(1).and_then(|i| order.get(i)),
                _ => None,
            };
            if let Some(next) = next.cloned() {
                s.threads.open_lens(&next);
                sync(s, b, tx);
            }
        }
        "r" => focus(s, &id),
        "t" => s.threads.toggle_trail(),
        "e" => s.threads.expanded = !lens,
        "\\" => FLIPPED.set(!FLIPPED.get()),
        _ => return false,
    }
    true
}

/// The full-window lens: questions | the asked lines | the conversation (50 §7.2).
fn lens(s: &AppState, b: &Bridge<AppState>, cx: &mut Cx<AppState>, o: ChatsLensOpts, thread: &Thread) -> El {
    // a modal, a layer of its own: the page's shortcuts are off under it
    let _layer = s.actions.push_layer();
    let th = t();
    let [w, h] = rune::memo::layout_size("root").unwrap_or([1440.0, 900.0]);
    let (narrow, single, flipped) = (w <= 1100.0, w <= 800.0, FLIPPED.get());
    let (section, part) = place(o.guide.as_deref(), thread);
    let a = &thread.anchor;
    let title = match (&section, part) {
        (Some(n), Some(title)) => format!("{n} {title}"),
        (None, Some(title)) => title,
        _ if a.path.is_empty() => "Whole change".into(),
        _ => a.path.clone(),
    };
    let on_jump = jump(b, o.on_show.clone());
    let reveal: On = {
        let (jump, a) = (on_jump.clone(), a.clone());
        Rc::new(move |s, tx| jump(s, tx, &a))
    };
    let list = || {
        question_list(
            s,
            b,
            QuestionList {
                key: "chat-dock/lens/list".into(),
                ..Default::default()
            },
        )
    };
    let excerpt = hunk_excerpt(HunkExcerpt {
        key: "chat-dock/lens/excerpt".into(),
        thread,
        files: &s.threads.config.files,
        section,
        compact: false,
        on_close: Rc::new(|s: &mut AppState, _: &mut Tx| s.threads.expanded = false),
        on_reveal: reveal,
    });
    let chat = conversation(
        s,
        b,
        cx,
        Conversation {
            key: format!("chat-dock/lens/{}", thread.id),
            thread,
            title,
            detail: String::new(),
            on_reveal: None,
            on_jump,
            on_back: None,
            expand: None,
            on_close: None,
        },
    );
    let vline = || el().w(1.0).fill(th.line).a11y_hidden();
    let pane = |e: El| col().min_w(0.0).min_h(0.0).child(e);
    let shell = if single {
        // the excerpt over the conversation, which gets a top border instead
        col()
            .grow(1.0)
            .min_h(0.0)
            .child(pane(excerpt).h((h - 48.0) * 0.4))
            .child(el().h(1.0).w_full().fill(th.line))
            .child(pane(chat).grow(1.0))
    } else {
        let conv_w = if narrow {
            (w * 0.5).clamp(400.0, 640.0)
        } else {
            (w * 0.45).clamp(440.0, 680.0)
        };
        let mut r = row().grow(1.0).min_h(0.0).items_stretch();
        if !narrow && !flipped {
            r = r.child(pane(list()).w(248.0)).child(vline());
        }
        r.child(pane(excerpt).grow(1.0))
            .child(vline())
            .child(pane(chat).w(conv_w))
    };
    let mut out = col()
        .key("chat-dock/lens")
        .label("Questions to AI")
        .pin(Some(0.0), Some(48.0), Some(0.0), Some(0.0))
        // a modal layer: above every raised page layer, below the popover layer
        .raise()
        .fill(th.canvas)
        .child(el().h(1.0).w_full().fill(th.line))
        .child(shell);
    if narrow && flipped {
        out = out.child(
            shadows(col().w(272.0).fill(th.canvas).child(list()), th.shadow(Depth::Float)).pin(
                Some(0.0),
                Some(1.0),
                None,
                Some(0.0),
            ),
        );
    }
    let b = b.clone();
    out.on_key(move |s: &mut AppState, ev: &KeyEvent, tx: &mut Tx| keys(s, &b, ev, tx))
        .modal(false, |s: &mut AppState| s.threads.expanded = false)
}
