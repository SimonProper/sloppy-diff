//! owner: D7-WP8 — 70 §7.7 Comment, §7.11 ReviewComments; the helpers the review views share

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::Path;
use std::rc::Rc;

use futures::FutureExt;
use rune::{Color, Cx, El, TextStyle, Tx, col, el, row, text};
use sloppy_core::js::locale_date_string;
use sloppy_core::json::now_ms;
use sloppy_core::types::{DiffFile, PrComment, PullRequest, ReviewState, ReviewThread, Suggestion, time_ago};

use super::comment_editor::{EditorProps, Text, comment_editor};
use super::comment_field::{FieldProps, Run, comment_field};
use super::comment_menu::comment_menu;
use super::fresh::refresh;
use super::resolve::resolve_button;
use super::{avatar, gh_markdown};
use crate::AppState;
use crate::bridge::Bridge;
use crate::ui::visual::{Radius, alpha, t, ty};

/// A comment open in its editor.
#[derive(Clone)]
pub struct Editing {
    pub text: Text,
    pub failure: Option<String>,
}

/// Keyed by comment id.
#[derive(Default)]
pub struct CommentsUi {
    pub editing: HashMap<String, Editing>,
    /// the saved text, shown until GitHub's rendering arrives
    pub saving: HashMap<String, String>,
    pub expanded: HashSet<String>,
}

// ---- shared by the review views --------------------------------------------------------------------

/// The pull request on screen.
pub fn pr_of(s: &AppState) -> Option<&PullRequest> {
    s.page.diff.payload.selection.as_ref()?.pr.as_ref()
}

/// Tests and the playground's stories: the page shows `pr` over `files`.
pub fn seed(s: &mut AppState, pr: PullRequest, files: std::sync::Arc<Vec<DiffFile>>) {
    let mut payload = sloppy_core::types::DiffPayload::no_diff(None);
    payload.files = files;
    payload.selection = Some(sloppy_core::types::Selection {
        from: String::new(),
        to: String::new(),
        range: None,
        branch: None,
        commit: None,
        on: None,
        pr: Some(pr),
    });
    s.page.diff.payload = payload;
}

/// The diff on screen.
pub fn files_of(s: &AppState) -> &[DiffFile] {
    &s.page.diff.payload.files
}

/// The repo and number writes go to (D5's review target).
pub(super) fn target(s: &AppState) -> Option<(String, u64)> {
    s.threads.review().map(|r| (r.repo, r.number))
}

/// 70 §7.0 pill: `rounded r-sm, border 1px, px 4, font 10px/500`.
pub(super) fn pill(label: &str, border: Color, fill: Color, color: Color) -> El {
    text(label.to_string())
        .font(ty::TINY)
        .color(color)
        .px(4.0)
        .radius(t().radius(Radius::Sm))
        .border(1.0, border)
        .fill(fill)
}

/// A quiet text button: `color`, hover `fg`.
pub(super) fn text_button(key: String, label: &str, font: TextStyle, color: Color) -> El {
    text(label.to_string())
        .key(key)
        .font(font)
        .color(color)
        .hover_group()
        .group_color(t().fg)
        .role("button")
        .focusable(true)
}

/// A write (R60): `fut` on the backend, then on success `refresh()` awaited, then `done` with the error text if
/// any, so busy states end as the change shows.
pub fn write(
    b: &Bridge<AppState>,
    fut: impl Future<Output = sloppy_core::Result<()>> + Send + 'static,
    done: impl FnOnce(&mut AppState, &mut Tx, Result<(), String>) + Send + 'static,
) {
    let b2 = b.clone();
    b.command(fut, move |s, tx, r| match r {
        Ok(()) => {
            let reload = refresh(s, &b2);
            b2.command(reload.map(|_| Ok(())), move |s, tx, _: sloppy_core::Result<()>| {
                done(s, tx, Ok(()))
            });
        }
        Err(e) => done(s, tx, Err(e.to_string())),
    });
}

/// §7.11 `send_reply`: the reply on the thread, posted or added to your review (D5's `comment` target).
pub fn send_reply(thread: &str, post: bool) -> Run {
    let thread = thread.to_string();
    Rc::new(move |s: &mut AppState, body: String| {
        let review = s.threads.review();
        let thread = thread.clone();
        async move {
            let r = review.ok_or_else(|| sloppy_core::Error::bad("Comments go on a pull request"))?;
            let reply = Suggestion::Reply { thread, body };
            sloppy_gh::comment_on_review(Path::new(&r.repo), r.number, &r.pr, &r.commit, reply, post).await?;
            Ok(())
        }
        .boxed()
    })
}

/// §7.11 / §7.13: the reply field of a thread, when the page can reply.
pub(super) fn reply_field(s: &AppState, cx: &mut Cx<AppState>, thread: &str, avatar: Option<String>) -> Option<El> {
    let reply = s.threads.replying()?;
    let mut p = FieldProps::new(thread, send_reply(thread, !reply.pending));
    p.on_review = (!reply.pending).then(|| send_reply(thread, false));
    p.avatar = avatar;
    Some(comment_field(s, cx, p))
}

// ---- Comment ------------------------------------------------------------------------------------------

const AUTHOR: TextStyle = TextStyle::new(12.0, 500.0).lh(18.0);
const BODY: TextStyle = TextStyle::new(12.5, 400.0).lh(12.5 * ty::LEADING_RELAXED);
const CLAMP: f32 = 240.0;

/// 70 §7.7. `threads`: how many review threads the comment started (overview).
pub fn comment(s: &AppState, cx: &mut Cx<AppState>, c: &PrComment, threads: Option<usize>) -> El {
    comment_with(s, cx, c, threads, None)
}

/// [`comment`], with `trailing` at the right end of its header, before the menu.
pub(super) fn comment_with(
    s: &AppState,
    cx: &mut Cx<AppState>,
    c: &PrComment,
    threads: Option<usize>,
    trailing: Option<El>,
) -> El {
    let th = t();
    let ui = &s.pr.comments;
    let editing = ui.editing.get(&c.id);
    let saving = ui.saving.get(&c.id);
    let mut head = row()
        .w_full()
        .items_center()
        .gap(6.0)
        .child(avatar(s, cx, &c.avatar, 20.0).mr(2.0))
        .child(text(c.author.clone()).font(AUTHOR).color(th.fg));
    if c.pending {
        head = head.child(pill("Pending", th.line, th.subtle, th.fg).help("In your pending review, not posted yet"));
    }
    head = head.children(match c.review {
        Some(ReviewState::Approved) => Some(pill("Approved", alpha(th.add, 40.0), alpha(th.add, 10.0), th.add)),
        Some(ReviewState::ChangesRequested) => Some(pill(
            "Changes requested",
            alpha(th.del, 40.0),
            alpha(th.del, 10.0),
            th.del,
        )),
        Some(ReviewState::Dismissed) => Some(pill("Dismissed", th.line, Color::TRANSPARENT, th.muted)),
        _ => None,
    });
    let meta = |s: String| text(s).font(ty::SMALL).color(th.faint);
    if let Some(n) = threads.filter(|n| *n > 0) {
        let threads = format!("{n} {}", if n == 1 { "thread" } else { "threads" });
        head = head
            .child(meta("·".into()))
            .child(text(threads).font(ty::SMALL.features(ty::TNUM)).color(th.faint))
            .child(meta("·".into()));
    }
    // "now ago" under a minute, as the source says
    let url = c.url.clone();
    head = head.child(
        meta(format!("{} ago", time_ago(&c.created_at, now_ms())))
            .key(format!("cm/{}/time", c.id))
            .role("link")
            .help(locale_date_string(&c.created_at))
            .on_press_tx(move |_: &mut AppState, tx: &mut Tx| {
                let _ = tx.open_url(&url);
            }),
    );
    let menu = (c.editable.is_some() || c.deletable.is_some()) && editing.is_none() && saving.is_none();
    if menu || trailing.is_some() {
        head = head.child(el().grow(1.0)).children(trailing);
    }
    if menu {
        head = head.child(comment_menu(s, c));
    }
    let mut out = col().key(format!("cm/{}", c.id)).w_full().hover_group().child(head);
    if let Some(e) = editing {
        let id = c.id.clone();
        let lens: Rc<dyn for<'a> Fn(&'a mut AppState) -> &'a mut Text> = Rc::new(editing_lens(id));
        let (save_c, close_id) = (c.clone(), c.id.clone());
        let mut p = EditorProps::new(
            format!("cm/{}/editor", c.id),
            Rc::new(move |s: &mut AppState, _: &mut Tx, body: String| save(s, &save_c, body)),
            Rc::new(move |s: &mut AppState, _: &mut Tx| {
                s.pr.comments.editing.remove(&close_id);
            }),
        );
        p.failure = e.failure.clone();
        out = out.child(el().w_full().pl(28.0).mt(2.0).child(comment_editor(&e.text, lens, p)));
    } else if let Some(saved) = saving {
        out = out.child(text(saved.clone()).font(BODY).color(th.muted).wrap().pl(28.0).mt(2.0));
    } else if !c.body_md.is_empty() {
        out = out.children(clamped(s, cx, c));
    }
    out
}

/// The rendered body, clamped to 240 px unless expanded, and its Show more/less button when long.
fn clamped(s: &AppState, cx: &mut Cx<AppState>, c: &PrComment) -> Vec<El> {
    let th = t();
    let content_key = format!("cm/{}/md", c.id);
    let expanded = s.pr.comments.expanded.contains(&c.id);
    // measured each run, so images that load and grow it count
    let long = cx.layout_size(&content_key).is_some_and(|[_, h]| h > CLAMP + 1.0);
    let content = col()
        .key(content_key)
        .w_full()
        .child(gh_markdown(s, cx, &c.body_md, 12.5));
    // one tree clamped and expanded, only the cap and the fade coming and going: the content somewhere else in it
    // would be built again, and flicker. A column: a row would stretch the content to the cap, and it would never
    // measure as long
    let mut clip = col().w_full().clip_rounded(0.0).child(content);
    if !expanded {
        clip = clip.max_h(CLAMP);
        if long {
            // the old mask: the bottom 30 % fades into the card
            clip = clip.child(
                el().pin(Some(0.0), None, Some(0.0), Some(0.0))
                    .h(CLAMP * 0.3)
                    .gradient(Color::TRANSPARENT, th.surface)
                    .a11y_hidden(),
            );
        }
    }
    let body = col().w_full().pl(28.0).mt(2.0).child(clip);
    let mut out = vec![body];
    if long {
        let id = c.id.clone();
        out.push(
            text_button(
                format!("cm/{}/more", c.id),
                if expanded { "Show less" } else { "Show more" },
                ty::SMALL,
                th.faint,
            )
            .pl(28.0)
            .on_press(move |s: &mut AppState| {
                let ex = &mut s.pr.comments.expanded;
                if !ex.remove(&id) {
                    ex.insert(id.clone());
                }
            }),
        );
    }
    out
}

fn editing_lens(id: String) -> impl for<'a> Fn(&'a mut AppState) -> &'a mut Text + 'static {
    // a handler left over from a closed editor gets a blank one rather than a panic
    move |s| {
        let blank = || Editing {
            text: Text::new("", false),
            failure: None,
        };
        &mut s.pr.comments.editing.entry(id.clone()).or_insert_with(blank).text
    }
}

/// §7.7 `save(body)`.
fn save(s: &mut AppState, c: &PrComment, body: String) {
    let id = c.id.clone();
    s.pr.comments.editing.remove(&id);
    let Some(kind) = c.editable else { return };
    if body == c.body.trim() {
        return;
    }
    let Some((repo, number)) = target(s) else { return };
    s.pr.comments.saving.insert(id.clone(), body.clone());
    let b = s.shell.bridge().clone();
    let (gh_id, sent) = (id.clone(), body.clone());
    write(
        &b,
        async move { sloppy_gh::update_comment(Path::new(&repo), number, &gh_id, kind, &sent).await },
        move |s, _, r| {
            if let Err(failure) = r {
                let editing = Editing {
                    text: Text::new(&body, true),
                    failure: Some(failure),
                };
                s.pr.comments.editing.insert(id.clone(), editing);
            }
            s.pr.comments.saving.remove(&id);
        },
    );
}

/// Opens comment `c`'s editor on its markdown.
pub(super) fn edit(s: &mut AppState, c: &PrComment) {
    let editing = Editing {
        text: Text::new(&c.body, true),
        failure: None,
    };
    s.pr.comments.editing.insert(c.id.clone(), editing);
}

// ---- ReviewComments ------------------------------------------------------------------------------------

/// The thread's comments, one under the other. `resolve`: its resolve button in the first one's header, beside
/// the menu.
pub(super) fn comment_list(s: &AppState, cx: &mut Cx<AppState>, thread: &ReviewThread, resolve: bool) -> El {
    let mut list = col().w_full().gap(12.0);
    for (i, c) in thread.comments.iter().enumerate() {
        let trailing = (resolve && i == 0).then(|| resolve_button(s, thread));
        list = list.child(comment_with(s, cx, c, None, trailing));
    }
    list
}

/// 70 §7.11: the thread's comments, then its reply field when the page can reply.
pub fn review_comments(s: &AppState, cx: &mut Cx<AppState>, thread: &ReviewThread) -> El {
    let list = comment_list(s, cx, thread, false);
    match reply_field(s, cx, &thread.id, None) {
        Some(field) => col().w_full().child(list).child(field.mt(12.0)),
        None => list,
    }
}
