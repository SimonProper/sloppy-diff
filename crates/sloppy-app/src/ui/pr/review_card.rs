//! owner: D7-WP8 — 70 §7.16 ReviewCard, §7.18 review marks

use std::rc::Rc;

use rune::memo::layout_size;
use rune::{Color, Cx, El, ScrollSpec, TextStyle, Tx, col, el, row, text};
use sloppy_core::types::ReviewThread;
use sloppy_gh::ReviewMark;

use super::comment_menu::confirm_dialog;
use super::comments::{comment_list, pr_of, reply_field};
use crate::AppState;
use crate::ui::visual::primitives::popover::{PopoverProps, popover, popover_panel};
use crate::ui::visual::{alpha, t, ty};

/// The open card (70 §7.16): threads are looked up afresh by id from `pr.threads`. It's the shared `popover()`
/// of the bubble keyed `anchor`: placed under it (above when there's no room), closed by Esc or a press outside
/// through the PopoverStack, and its body covers hover, in every host that draws the marks.
#[derive(Debug, Clone, PartialEq)]
pub struct ReviewCardState {
    pub thread_ids: Vec<String>,
    /// `rv:<first id>`, the bubble it hangs from
    pub anchor: String,
}

#[derive(Default)]
pub struct CardUi {
    pub card: Option<ReviewCardState>,
}

/// Opens the card on a mark's bubble threads, as pressing the bubble does.
pub fn open_card(s: &mut AppState, threads: &[ReviewThread]) {
    let Some(first) = threads.first() else { return };
    s.pr.card.card = Some(ReviewCardState {
        thread_ids: threads.iter().map(|t| t.id.clone()).collect(),
        anchor: format!("rv:{}", first.id),
    });
}

const COUNT: TextStyle = TextStyle::new(9.5, 600.0).lh(14.0).features(ty::TNUM).tracking(-0.095);

/// The gutter bar and count bubble of one row (D3b FileDiff); `open_ids` = the ids in `PrUi.card`.
pub fn review_mark(_s: &AppState, _cx: &mut Cx<AppState>, mark: &ReviewMark, open_ids: &[String]) -> El {
    let th = t();
    let mut out = el().w(24.0).h_full();
    if mark.ids.iter().any(|id| open_ids.contains(id)) {
        let top = if mark.first { 4.0 } else { 0.0 };
        let bottom = if mark.last { 4.0 } else { 0.0 };
        out = out.child(
            el().pin(Some(3.0), Some(top), None, Some(bottom))
                .w(1.0)
                .fill(th.ink_mark_seen)
                .a11y_hidden(),
        );
    }
    let Some(first) = mark.threads.first() else { return out };
    let n: usize = mark.threads.iter().map(|t| t.comments.len()).sum();
    let pending = mark.threads.iter().flat_map(|t| &t.comments).any(|c| c.pending);
    let resolved = mark.threads.iter().all(|t| t.is_resolved);
    let open = mark.threads.iter().any(|t| open_ids.contains(&t.id));
    let label = format!(
        "{n} {} on GitHub{}",
        if n == 1 { "comment" } else { "comments" },
        if pending { ", some pending in your review" } else { "" }
    );
    let (fill, color) = if open {
        (alpha(th.fg, 18.0), th.fg)
    } else if resolved {
        (Color::TRANSPARENT, th.faint)
    } else {
        (alpha(th.fg, 10.0), th.muted)
    };
    let mut bubble = row()
        .key(format!("rv:{}", first.id))
        .role("button")
        .focusable(true)
        .label(label.clone())
        .help(label)
        .absolute(4.0, 3.0)
        .min_w(15.0)
        .h(14.0)
        .px(4.0)
        .center()
        .corners([5.0, 5.0, 5.0, 1.5])
        .fill(fill)
        .hover_group()
        .hover(alpha(th.fg, 18.0))
        .press_scale(0.94)
        .child(
            text(if n > 9 { "9+".into() } else { n.to_string() })
                .font(COUNT)
                .color(color)
                .group_color(th.fg),
        );
    if resolved && !open {
        bubble = bubble.border(1.0, alpha(th.fg, 14.0));
    }
    if pending {
        bubble = bubble.child(
            el().pin(None, Some(-2.0), Some(-2.0), None)
                .size(5.0, 5.0)
                .radius(2.5)
                .fill(th.ink)
                .border(1.5, th.surface)
                .a11y_hidden(),
        );
    }
    let threads = mark.threads.clone();
    out.child(bubble.on_press(move |s: &mut AppState| open_card(s, &threads)))
}

/// The open card, rendered once at app level (where the view runs again to place it): the shared `popover()`
/// anchored to its bubble, so placed under it (above without room), closed by Esc or a press outside through the
/// PopoverStack, and covering hover, whichever host drew the bubble. Also the comment delete confirmation.
pub fn review_card(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let mut out = el();
    if let Some(card) = &s.pr.card.card {
        let win = layout_size("root").map_or((1440.0, 900.0), |s| (s[0], s[1]));
        let set_open: Rc<dyn Fn(&mut AppState, &mut Tx, bool)> = Rc::new(|s, _, open| {
            if !open {
                s.pr.card.card = None;
            }
        });
        let mut p = PopoverProps::new("review-card-popover", true, set_open);
        p.anchor = Some(card.anchor.clone());
        p.offset = 6.0;
        p.panel = popover_panel()
            .w(576f32.min(win.0 - 16.0))
            // the body fills it and no more: the comments scroll inside, see `card_body`
            .max_h(560f32.min(win.1 - 16.0));
        out = popover(p, |_| el(), || card_body(s, cx, card));
    }
    if let Some(dialog) = confirm_dialog(s) {
        out = out.child(
            el().key("review-layer")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .raise()
                .children(dialog),
        );
    }
    out
}

/// The open card's threads, each its comments (the resolve button in the first one's header) and reply field. As
/// tall as the panel at most: the comments give way and scroll, the reply field stays in sight.
// ponytail: several long threads in one card share the height, each scrolling in its part; a scroll of the whole
// card past some count of threads if that gets cramped
fn card_body(s: &AppState, cx: &mut Cx<AppState>, card: &ReviewCardState) -> El {
    let th = t();
    let mut content = col().key("review-card").w_full().min_h(0.0).padding(12.0);
    let threads = pr_of(s).map(|p| p.threads.as_slice()).unwrap_or_default();
    for (i, id) in card.thread_ids.iter().enumerate() {
        let Some(thread) = threads.iter().find(|t| &t.id == id) else {
            continue;
        };
        let mut one = col().key(format!("card/{id}")).w_full().shrink().min_h(0.0);
        if i > 0 {
            one = one
                .mt(12.0)
                .pt(12.0)
                .child(el().pin(Some(0.0), Some(0.0), Some(0.0), None).h(1.0).fill(th.line));
        }
        one = one.child(
            comment_list(s, cx, thread, true)
                .key(format!("card/{id}/comments"))
                .shrink()
                .min_h(0.0)
                .scroll(ScrollSpec { stick_bottom: false }),
        );
        if let Some(field) = reply_field(s, cx, &thread.id, None) {
            one = one.child(field.mt(12.0));
        }
        content = content.child(one);
    }
    content
}
