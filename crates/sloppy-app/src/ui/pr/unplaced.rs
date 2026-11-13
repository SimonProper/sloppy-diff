//! owner: D7-WP8 — 70 §7.14: UnplacedThreads

use rune::{Cx, El, col, el, row, text};
use sloppy_core::types::ReviewThread;

use super::comments::review_comments;
use super::hunk_peek::hunk_peek;
use super::resolve::resolve_button;
use crate::AppState;
use crate::ui::visual::{Radius, alpha, t, ty};

/// Under a file's hunks in D3b's FileDiff: the threads its shown lines can't hold.
pub fn unplaced_threads(s: &AppState, cx: &mut Cx<AppState>, threads: &[ReviewThread]) -> El {
    let th = t();
    let r = th.radius(Radius::Xxl);
    let mut out = col()
        .w_full()
        .gap(12.0)
        .fill(alpha(th.subtle, 50.0))
        .px(16.0)
        .py(12.0)
        .child(el().pin(Some(0.0), Some(0.0), Some(0.0), None).h(1.0).fill(th.line));
    for t in threads {
        let where_ = if t.file {
            "On the whole file"
        } else if t.is_outdated {
            "Outdated, the code changed since"
        } else {
            "On lines this diff doesn’t show"
        };
        let mut head = row()
            .w_full()
            .gap(8.0)
            .items_center()
            .px(12.0)
            .py(6.0)
            .child(el().size(6.0, 6.0).radius(3.0).fill(th.ink_soft))
            .child(text(where_).font(ty::META).color(th.faint));
        if t.is_resolved {
            head = head.child(text("· resolved").font(ty::META).color(th.faint));
        }
        head = head.child(el().grow(1.0)).child(resolve_button(s, t));
        out = out.child(
            col()
                .key(format!("unplaced/{}", t.id))
                .w_full()
                .radius(r)
                .border(1.0, th.line)
                .fill(th.surface)
                .clip_rounded(r)
                .child(head)
                .child(el().w_full().h(1.0).fill(th.line))
                // GitHub's hunk only: the diff here doesn't hold these lines
                .child(hunk_peek(t, &[], 6))
                .child(el().w_full().padding(12.0).child(review_comments(s, cx, t))),
        );
    }
    out
}
