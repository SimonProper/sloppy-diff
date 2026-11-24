//! owner: D7-WP8 — 70 §7.17: ReviewNav

use std::rc::Rc;

use rune::memo::layout_size;
use rune::{Cx, El, ScrollSpec, TextStyle, Tx, col, el, row, text};
use sloppy_core::types::{DiffFile, ReviewThread};

use super::jump::jump_to_thread;
use crate::AppState;
use crate::ui::visual::{Look, PopoverAlign, PopoverProps, Radius, Size, button, popover, popover_panel, t, ty};

#[derive(Default)]
pub struct NavUi {
    pub nav_open: bool,
}

const AUTHOR: TextStyle = TextStyle::new(12.0, 500.0).lh(18.0);

/// D1 puts it in the view toolbar when `view == files` and the PR has threads.
/// `_files` is the page's diff, which a row reads afresh when pressed.
pub fn review_nav(s: &AppState, _cx: &mut Cx<AppState>, threads: &[ReviewThread], _files: &[DiffFile]) -> El {
    let th = t();
    let open = s.pr.nav.nav_open;
    let unresolved = threads.iter().filter(|t| !t.is_resolved).count();
    let mut p = PopoverProps::new(
        "review-nav",
        open,
        Rc::new(|s: &mut AppState, _: &mut Tx, open: bool| s.pr.nav.nav_open = open),
    );
    p.align = PopoverAlign::End;
    let win_h = layout_size("root").map_or(900.0, |s| s[1]);
    p.panel = popover_panel().w(416.0).padding(4.0);
    // the view toolbar's height (Lg): its segmented control's track
    let look = Look {
        pressed: open,
        size: Size::Lg,
        ..Default::default()
    };
    let total = threads.len();
    let threads = threads.to_vec();
    el().ml(12.0).child(popover(
        p,
        |_| {
            button(look)
                .help("Go to a review comment")
                .child(look.label("Comments"))
                .child(
                    text(format!("{unresolved}/{total}"))
                        .font(ty::UI.features(ty::TNUM))
                        .color(th.faint),
                )
        },
        move || {
            let th = t();
            let mut list = col()
                .w_full()
                .max_h(win_h * 0.6)
                .scroll(ScrollSpec { stick_bottom: false });
            for t in &threads {
                list = list.child(nav_row(&th, t));
            }
            list
        },
    ))
}

fn nav_row(th: &crate::ui::visual::Theme, t: &ReviewThread) -> El {
    let meta = |s: &str| text(s.to_string()).font(ty::META).color(th.faint);
    let mut line1 = row().w_full().gap(6.0).items_center().child(
        text(sloppy_gh::where_(t))
            .font(ty::META.mono())
            .color(th.faint)
            .truncate_head()
            .shrink()
            .min_w(0.0)
            .help(t.path.clone()),
    );
    if t.comments.iter().any(|c| c.pending) {
        line1 = line1.child(
            el().size(6.0, 6.0)
                .radius(3.0)
                .fill(th.accent)
                .help("Pending in your review"),
        );
    }
    if t.is_outdated {
        line1 = line1.child(meta("· outdated"));
    }
    if t.is_resolved {
        line1 = line1.child(meta("· resolved"));
    }
    line1 = line1.child(el().grow(1.0)).child(
        text(t.comments.len().to_string())
            .font(ty::META.features(ty::TNUM))
            .color(th.faint),
    );
    let mut out = col()
        .key(format!("review-nav/{}", t.id))
        .role("button")
        .focusable(true)
        .w_full()
        .gap(2.0)
        .radius(th.radius(Radius::Xl))
        .px(10.0)
        .py(6.0)
        .hover(th.subtle)
        .child(line1);
    if let Some(c) = t.comments.first() {
        // the raw markdown, on one line
        out = out.child(
            row()
                .w_full()
                .gap(4.0)
                .child(text(c.author.clone()).font(AUTHOR).color(th.fg))
                .child(
                    text(c.body.split_whitespace().collect::<Vec<_>>().join(" "))
                        .font(ty::UI)
                        .color(th.muted)
                        .truncate()
                        .shrink()
                        .min_w(0.0),
                ),
        );
    }
    if t.is_resolved {
        out = out.opacity(0.6);
    }
    let thread = t.clone();
    out.on_press_tx(move |s: &mut AppState, tx: &mut Tx| {
        s.pr.nav.nav_open = false;
        let files = s.page.diff.payload.files.clone();
        jump_to_thread(s, tx, &thread, &files);
    })
}
