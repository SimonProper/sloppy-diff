//! owner: D7-WP8 — 70 §7.13: StartedThreads

use std::collections::HashSet;
use std::rc::Rc;

use rune::{Cx, El, Tx, col, el, row, text};
use sloppy_core::types::{DiffFile, ReviewThread};

use super::comments::{comment, reply_field, text_button};
use super::hunk_peek::hunk_peek;
use super::resolve::resolve_button;
use crate::AppState;
use crate::ui::visual::{Radius, t, ty};

#[derive(Default)]
pub struct StartedUi {
    /// review comment ids whose started threads are all shown
    pub started_all: HashSet<String>,
}

const FIRST: usize = 5;

pub type OnJump = Rc<dyn Fn(&mut AppState, &mut Tx, &ReviewThread)>;

/// 70 §7.13: the threads review comment `owner` started (`ids`, looked up in `threads`), under it in the
/// overview. `avatar` "" is a blank circle.
#[allow(clippy::too_many_arguments)]
pub fn started_threads(
    s: &AppState,
    cx: &mut Cx<AppState>,
    owner: &str,
    ids: &[String],
    threads: &[ReviewThread],
    avatar: &str,
    files: &[DiffFile],
    on_jump: OnJump,
) -> El {
    let th = t();
    let started: Vec<&ReviewThread> = ids
        .iter()
        .filter_map(|id| threads.iter().find(|t| &t.id == id))
        .collect();
    let all = s.pr.started.started_all.contains(owner) || started.len().saturating_sub(FIRST) <= 2;
    let shown = if all { started.len() } else { FIRST };
    let mut list = col().w_full().mt(12.0).gap(8.0);
    for t in &started[..shown] {
        list = list.child(started_thread(s, cx, t, avatar, files, on_jump.clone()));
    }
    if !all {
        let owner = owner.to_string();
        let hidden = started.len() - FIRST;
        list = list.child(
            text_button(
                format!("started/{owner}/more"),
                &format!("+ {hidden} more threads"),
                ty::SMALL,
                th.faint,
            )
            .py(4.0)
            .on_press(move |s: &mut AppState| {
                s.pr.started.started_all.insert(owner.clone());
            }),
        );
    }
    list
}

fn started_thread(
    s: &AppState,
    cx: &mut Cx<AppState>,
    t: &ReviewThread,
    avatar: &str,
    files: &[DiffFile],
    on_jump: OnJump,
) -> El {
    let th = crate::ui::visual::t();
    let meta = |s: String| text(s).font(ty::META).color(th.faint);
    let mut head = row()
        .w_full()
        .gap(6.0)
        .items_center()
        .px(12.0)
        .py(6.0)
        .fill(th.subtle)
        .child(
            text(sloppy_gh::where_(t))
                .font(ty::META.mono())
                .color(th.faint)
                .truncate_head()
                .shrink()
                .min_w(0.0)
                .help(t.path.clone()),
        );
    if t.is_outdated {
        head = head.child(meta("· outdated".into()));
    }
    let jumped = t.clone();
    // shown while the thread is hovered (the wrapper takes the box's group, the button its own)
    let jump = text_button(format!("started/{}/jump", t.id), "Go to comment", ty::META, th.faint)
        .on_press_tx(move |s: &mut AppState, tx: &mut Tx| on_jump(s, tx, &jumped));
    let mut right = row()
        .gap(8.0)
        .items_center()
        .child(el().group_opacity(0.0, 1.0).child(jump));
    right = right.child(resolve_button(s, t));
    head = head.child(el().grow(1.0)).child(right);

    let n = t.comments.len();
    let shown: Vec<usize> = if n <= 5 {
        (0..n).collect()
    } else {
        vec![0, n - 2, n - 1]
    };
    let mut comments = col().w_full().fill(th.surface);
    for (k, &i) in shown.iter().enumerate() {
        if k > 0 {
            comments = comments.child(el().w_full().h(1.0).fill(th.line));
        }
        if n > 5 && k == 1 {
            comments = comments
                .child(meta(format!("{} more replies", n - 3)).py(6.0).pl(36.0))
                .child(el().w_full().h(1.0).fill(th.line));
        }
        comments = comments.child(
            el().w_full()
                .px(12.0)
                .py(10.0)
                .child(comment(s, cx, &t.comments[i], None)),
        );
    }
    let mut out = col()
        .key(format!("started/{}", t.id))
        .w_full()
        .radius(th.radius(Radius::Xl))
        .clip_rounded(th.radius(Radius::Xl))
        .hover_group()
        .child(head)
        .child(el().w_full().h(1.0).fill(th.line))
        .child(hunk_peek(t, files, 4))
        .child(comments);
    if let Some(field) = reply_field(s, cx, &t.id, Some(avatar.to_string())) {
        out = out.child(el().w_full().h(1.0).fill(th.line)).child(field);
    }
    // the border last and unfilled, over the strip's and the comments' fills, which would paint over the card's own
    out.child(
        el().key(format!("started/{}/border", t.id))
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .radius(th.radius(Radius::Xl))
            .border(1.0, th.line)
            .a11y_hidden(),
    )
}
