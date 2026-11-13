//! owner: D7-WP8 — 70 §7.12: CommentField

use std::collections::HashMap;
use std::rc::Rc;

use futures::future::BoxFuture;
use rune::{Color, Cx, El, TextStyle, Tx, col, el, row, text};
use serde::{Deserialize, Serialize};
use sloppy_core::prefs::keys;
use sloppy_core::types::new_thread_id;

use super::avatar;
use super::comment_editor::{EditorProps, Text, comment_editor};
use super::comments::write;
use crate::AppState;
use crate::ui::chat::{ChatFieldOpts, EditorOpts, EditorState, chat_field, editor};
use crate::ui::visual::icons::icon_sw;
use crate::ui::visual::{Icon, Look, Radius, Size, Variant, button, t, ty};

/// An optimistic sent reply; the failed ones persist in pref `sloppy-diff:reply-failed:<keep>`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sent {
    pub id: String,
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<String>,
}

#[derive(Clone, Default)]
pub struct FieldState {
    pub reply: EditorState,
    pub sent: Vec<Sent>,
    /// a failed send's editor, by sent id
    pub retry: HashMap<String, Text>,
}

impl FieldState {
    /// What the prefs kept for `keep`: the typed reply and the failed sends.
    fn load(keep: &str) -> FieldState {
        let prefs = sloppy_core::prefs();
        let sent: Vec<Sent> = prefs.get(&keys::reply_failed(keep)).unwrap_or_default();
        let retry = sent.iter().map(|x| (x.id.clone(), Text::new(&x.body, false))).collect();
        FieldState {
            reply: EditorState::new(&prefs.get_str(&keys::reply(keep)).unwrap_or_default()),
            sent,
            retry,
        }
    }
}

#[derive(Default)]
pub struct FieldsUi {
    /// keyed by `keep` (the thread id, or the PR's)
    pub fields: HashMap<String, FieldState>,
}

/// Field `keep`'s state, loaded from the prefs on first use.
fn state<'a>(s: &'a mut AppState, keep: &str) -> &'a mut FieldState {
    s.pr.fields
        .fields
        .entry(keep.to_string())
        .or_insert_with(|| FieldState::load(keep))
}

fn reply_lens(keep: String) -> impl for<'a> Fn(&'a mut AppState) -> &'a mut EditorState + 'static {
    move |s| &mut state(s, &keep).reply
}

fn retry_lens(keep: String, id: String, body: String) -> impl for<'a> Fn(&'a mut AppState) -> &'a mut Text + 'static {
    move |s| {
        state(s, &keep)
            .retry
            .entry(id.clone())
            .or_insert_with(|| Text::new(&body, false))
    }
}

/// The raw reply while non-blank, else no key.
fn keep_reply(keep: &str, reply: &str) {
    let prefs = sloppy_core::prefs();
    if reply.trim().is_empty() {
        prefs.remove(&keys::reply(keep));
    } else {
        prefs.set_str(&keys::reply(keep), reply);
    }
}

/// Only the failed sends, or no key.
fn keep_sent(keep: &str, sent: &[Sent]) {
    let prefs = sloppy_core::prefs();
    let failed: Vec<&Sent> = sent.iter().filter(|x| x.failure.is_some()).collect();
    if failed.is_empty() {
        prefs.remove(&keys::reply_failed(keep));
    } else {
        prefs.set(&keys::reply_failed(keep), &failed);
    }
}

/// Sends a body: the gh write. `refresh()` follows a success by itself.
pub type Run = Rc<dyn Fn(&mut AppState, String) -> BoxFuture<'static, sloppy_core::Result<()>>>;

/// Another way to send what's typed, a quiet button beside the send one.
#[derive(Clone)]
pub struct FieldAction {
    pub label: String,
    pub title: String,
    /// the hover colour; None = fg
    pub tone: Option<Color>,
    pub run: Run,
}

pub struct FieldProps {
    pub keep: String,
    pub on_send: Run,
    pub on_review: Option<Run>,
    /// given, the field is a row among the thread's comments
    pub avatar: Option<String>,
    pub placeholder: Option<String>,
    pub action: Option<String>,
    pub hint: Option<String>,
    /// every sent item and the field are cards (rounded 2xl, line border, surface, clipped)
    pub card: bool,
    pub actions: Vec<FieldAction>,
}

impl FieldProps {
    pub fn new(keep: impl Into<String>, on_send: Run) -> FieldProps {
        FieldProps {
            keep: keep.into(),
            on_send,
            on_review: None,
            avatar: None,
            placeholder: None,
            action: None,
            hint: None,
            card: false,
            actions: Vec::new(),
        }
    }
}

/// What a send can run, captured by the handlers.
struct Runs {
    keep: String,
    on_send: Run,
    on_review: Option<Run>,
    actions: Vec<FieldAction>,
}

impl Runs {
    /// §7.12 `send`: the field is freed at once, then the item is posted.
    fn send(self: &Rc<Self>, s: &mut AppState, body: String, review: bool, action: Option<String>) {
        let fs = state(s, &self.keep);
        fs.reply.set_value("");
        keep_reply(&self.keep, "");
        let item = Sent {
            id: new_thread_id(),
            body,
            review: review.then_some(true),
            action,
            failure: None,
        };
        self.post(s, item);
    }

    /// §7.12 `post`.
    fn post(self: &Rc<Self>, s: &mut AppState, item: Sent) {
        let keep = self.keep.clone();
        let run = match &item.action {
            Some(label) => self.actions.iter().find(|a| &a.label == label).map(|a| a.run.clone()),
            None if item.review == Some(true) && self.on_review.is_some() => self.on_review.clone(),
            None => Some(self.on_send.clone()),
        };
        let fs = state(s, &keep);
        match fs.sent.iter_mut().find(|x| x.id == item.id) {
            Some(x) => *x = item.clone(),
            None => fs.sent.push(item.clone()),
        }
        let Some(run) = run else {
            let label = item.action.clone().unwrap_or_default();
            failed(s, &keep, &item, format!("{label} isn't offered here any more"));
            return;
        };
        keep_sent(&keep, &state(s, &keep).sent);
        let fut = run(s, item.body.clone());
        let b = s.shell.bridge().clone();
        write(&b, fut, move |s, _, r| match r {
            Ok(()) => {
                let fs = state(s, &keep);
                fs.sent.retain(|x| x.id != item.id);
                fs.retry.remove(&item.id);
                keep_sent(&keep, &fs.sent);
            }
            Err(e) => failed(s, &keep, &item, e),
        });
    }
}

fn failed(s: &mut AppState, keep: &str, item: &Sent, failure: String) {
    let fs = state(s, keep);
    if let Some(x) = fs.sent.iter_mut().find(|x| x.id == item.id) {
        x.failure = Some(failure);
    }
    fs.retry.insert(item.id.clone(), Text::new(&item.body, false));
    keep_sent(keep, &fs.sent);
}

const SENT_FONT: TextStyle = TextStyle::new(12.0, 400.0).lh(20.0);

/// 70 §7.12.
pub fn comment_field(s: &AppState, cx: &mut Cx<AppState>, p: FieldProps) -> El {
    let th = t();
    let loaded;
    let fs = match s.pr.fields.fields.get(&p.keep) {
        Some(fs) => fs,
        None => {
            // ponytail: an untouched field reads its prefs each run; it's stored on its first change
            loaded = FieldState::load(&p.keep);
            &loaded
        }
    };
    let reviewable = p.on_review.is_some();
    let placeholder = p.placeholder.clone().unwrap_or_else(|| {
        if p.avatar.is_some() {
            "Leave a reply…"
        } else {
            "Reply"
        }
        .into()
    });
    let action = p
        .action
        .clone()
        .unwrap_or_else(|| if reviewable { "Reply" } else { "Add to your review" }.into());
    let hint = p.hint.clone().unwrap_or_else(|| {
        if reviewable {
            "⌘↵ to reply"
        } else {
            "⌘↵ to add to your review"
        }
        .into()
    });
    let typed = !fs.reply.value().trim().is_empty();
    let (keep, card, with_avatar) = (p.keep.clone(), p.card, p.avatar.clone());
    let runs = Rc::new(Runs {
        keep: keep.clone(),
        on_send: p.on_send,
        on_review: p.on_review,
        actions: p.actions,
    });
    let card_style = |e: El| {
        if card {
            e.radius(th.radius(Radius::Xxl))
                .border(1.0, th.line)
                .fill(th.surface)
                .clip_rounded(th.radius(Radius::Xxl))
        } else {
            e
        }
    };

    // the sent list, above the field
    let mut items = Vec::new();
    for item in &fs.sent {
        let mut r = row()
            .key(format!("cf/{keep}/sent/{}", item.id))
            .w_full()
            .items_start()
            .gap(8.0);
        r = match (&with_avatar, card) {
            (None, _) => r.mb(12.0),
            (Some(_), true) => r.px(14.0).py(12.0),
            (Some(_), false) => r.px(12.0).py(8.0),
        };
        if let Some(src) = &with_avatar {
            r = r.child(avatar(s, cx, src, 16.0).mt(2.0));
        }
        let body = match &item.failure {
            Some(f) => {
                let fallback;
                let st = match fs.retry.get(&item.id) {
                    Some(st) => st,
                    None => {
                        fallback = Text::new(&item.body, false);
                        &fallback
                    }
                };
                let lens = Rc::new(retry_lens(keep.clone(), item.id.clone(), item.body.clone()));
                let (retry, retry_item) = (runs.clone(), item.clone());
                let (dk, did) = (keep.clone(), item.id.clone());
                let mut ep = EditorProps::new(
                    format!("cf/{keep}/retry/{}", item.id),
                    Rc::new(move |s: &mut AppState, _: &mut Tx, body: String| {
                        let item = Sent {
                            body,
                            failure: None,
                            ..retry_item.clone()
                        };
                        retry.post(s, item);
                    }),
                    Rc::new(move |s: &mut AppState, _: &mut Tx| {
                        let fs = state(s, &dk);
                        fs.sent.retain(|x| x.id != did);
                        fs.retry.remove(&did);
                        keep_sent(&dk, &fs.sent);
                    }),
                );
                ep.failure = Some(format!("Not sent: {f}"));
                ep.action = "Retry".into();
                ep.cancel = "Discard".into();
                comment_editor(st, lens, ep)
            }
            None => {
                let mut c = col().grow(1.0).min_w(0.0);
                if !item.body.is_empty() {
                    c = c.child(text(item.body.clone()).font(SENT_FONT).color(th.muted).wrap());
                }
                let busy = match &item.action {
                    Some(a) => format!("{a}…"),
                    None => "Sending…".into(),
                };
                c.child(text(busy).font(ty::META).color(th.faint))
            }
        };
        items.push(card_style(r.child(el().grow(1.0).min_w(0.0).child(body))));
    }

    let start = |runs: &Rc<Runs>| {
        let look = Look {
            variant: Variant::Ghost,
            size: Size::Xs,
            ..Default::default()
        };
        let (runs, k) = (runs.clone(), keep.clone());
        button(look)
            .key(format!("cf/{keep}/start"))
            .self_end()
            .help("Adds it to a new pending review, only you see it until you finish the review")
            .child(look.label("Start a review"))
            .on_press(move |s: &mut AppState| {
                let body = state(s, &k).reply.value().trim().to_string();
                runs.send(s, body, true, None);
            })
    };
    let lens = reply_lens(keep.clone());
    let change_keep = keep.clone();
    let on_change: Rc<dyn Fn(&mut AppState, &mut Tx, String)> =
        Rc::new(move |_: &mut AppState, _: &mut Tx, v: String| keep_reply(&change_keep, &v));
    let send: Rc<dyn Fn(&mut AppState, &mut Tx, String)> = {
        let runs = runs.clone();
        Rc::new(move |s: &mut AppState, _: &mut Tx, v: String| {
            let v = v.trim().to_string();
            if !v.is_empty() {
                runs.send(s, v, false, None);
            }
        })
    };

    let field = match &with_avatar {
        None => chat_field(
            &fs.reply,
            lens,
            ChatFieldOpts {
                key: format!("cf/{keep}"),
                placeholder,
                hints: [String::new(), hint],
                action: Some(action),
                people: true,
                trailing: (reviewable && typed).then(|| start(&runs)),
                on_send: Some(send),
                on_change: Some(on_change),
                ..Default::default()
            },
        ),
        Some(src) => {
            let mut r = row()
                .w_full()
                .items_start()
                .gap(8.0)
                .px(12.0)
                .py(8.0)
                .child(avatar(s, cx, src, 16.0).mt(2.0))
                // GAP(D7-WP8-3): D5's editor fixes 13.5/22 px and a 480 px cap (spec: 12/20, min(50 %, 480))
                .child(el().grow(1.0).min_w(0.0).child(editor(
                    &fs.reply,
                    lens,
                    EditorOpts {
                        key: format!("cf/{keep}"),
                        placeholder,
                        people: true,
                        on_send: Some(send.clone()),
                        on_change: Some(on_change),
                        ..Default::default()
                    },
                )));
            if reviewable && typed {
                r = r.child(start(&runs));
            }
            for a in &runs.actions {
                let (runs2, k, label) = (runs.clone(), keep.clone(), a.label.clone());
                r = r.child(
                    el().key(format!("cf/{keep}/action/{}", a.label))
                        .role("button")
                        .focusable(true)
                        .label(a.label.clone())
                        .help(a.title.clone())
                        .self_end()
                        .px(8.0)
                        .radius(th.radius(Radius::Full))
                        .hover_group()
                        .hover(th.subtle)
                        .child(
                            text(a.label.clone())
                                .font(ty::META.lh(20.0))
                                .color(th.muted)
                                .group_color(a.tone.unwrap_or(th.fg)),
                        )
                        // actions work when empty too
                        .on_press(move |s: &mut AppState| {
                            let body = state(s, &k).reply.value().trim().to_string();
                            runs2.send(s, body, false, Some(label.clone()));
                        }),
                );
            }
            let send_key = keep.clone();
            let mut b = el()
                .key(format!("cf/{keep}/send"))
                .role("button")
                .label(action.clone())
                .help(format!("{action}  ⌘↵"))
                .self_end()
                .size(20.0, 20.0)
                .radius(10.0)
                .center()
                .fill(if typed { th.ink } else { th.subtle })
                .child(icon_sw(
                    Icon::ArrowUp,
                    10.0,
                    if typed { th.surface } else { th.muted },
                    2.0,
                ));
            b = if typed {
                b.focusable(true).on_press_tx(move |s: &mut AppState, tx: &mut Tx| {
                    let v = state(s, &send_key).reply.value();
                    send(s, tx, v);
                })
            } else {
                b.disabled(true).inert()
            };
            r.child(b)
        }
    };

    match (&with_avatar, card) {
        (_, true) => col().w_full().gap(12.0).children(items).child(card_style(field)),
        (Some(_), false) => {
            let mut c = col().w_full();
            for item in items {
                c = c.child(item).child(el().w_full().h(1.0).fill(th.line));
            }
            c.child(field)
        }
        (None, false) => col().w_full().children(items).child(field),
    }
}
