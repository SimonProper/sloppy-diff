//! owner: D7-WP6 — 70 §7.3: PrSkeleton, plus the pill and the PR header bits PrOverview shares

use rune::{Color, Cx, El, Span, TextStyle, col, el, rich, row, text};
use sloppy_core::types::PrSummary;

use crate::AppState;
use crate::ui::visual::current::t;
use crate::ui::visual::primitives::bone::bone;
use crate::ui::visual::theme::{Radius, alpha};
use crate::ui::visual::type_ as ty;

/// A pill's colours: border `line` and muted text, or a colour's /40 border, /10 fill and its text.
#[derive(Clone, Copy)]
pub enum Tone {
    Plain,
    Of(Color),
}

/// 70 §7.0 pill: r-sm, 1 px border, px 4, in `font` (10px/500, 10.5 in the PR header).
pub fn pill(label: &str, tone: Tone, font: TextStyle) -> El {
    let t = t();
    let p = text(label.to_owned())
        .font(font)
        .px(4.0)
        .radius(t.radius(Radius::Sm))
        .shrink();
    match tone {
        Tone::Plain => p.color(t.muted).border(1.0, t.line),
        Tone::Of(c) => p.color(c).border(1.0, alpha(c, 40.0)).fill(alpha(c, 10.0)),
    }
}

/// 70 §7.0 card: r-2xl, 1 px `line`, `surface`; clipped.
pub fn card() -> El {
    let t = t();
    let r = t.radius(Radius::Xxl);
    col().radius(r).border(1.0, t.line).fill(t.surface).clip_rounded(r)
}

/// The h1: `{title} ` then `#{n}` in 400 faint.
pub fn title(title: &str, n: u64) -> El {
    let t = t();
    let lead = format!("{title} ");
    let all = format!("{lead}#{n}");
    let end = all.len();
    rich(all, vec![Span::new(lead.len(), end).weight(400.0).color(t.faint)])
        .font(ty::PAGE_TITLE)
        .color(t.fg)
        .role("heading")
        .wrap()
}

/// Mono 11px `{base} ← {head}`, the names in fg.
pub fn branches(base: &str, head: &str) -> El {
    let t = t();
    let all = format!("{base} ← {head}");
    let arrow = base.len()..base.len() + " ← ".len();
    rich(all, vec![Span::new(arrow.start, arrow.end).color(t.faint)])
        .font(ty::META.mono())
        .color(t.fg)
}

/// The meta row under the h1: mt 8, wrap, gap 8×4, 11.5px faint.
pub fn meta_row() -> El {
    row().mt(8.0).flex_wrap().gaps(4.0, 8.0).center_y()
}

pub fn pr_skeleton(_s: &AppState, _cx: &mut Cx<AppState>, summary: Option<&PrSummary>) -> El {
    let t = t();
    let head = match summary {
        Some(p) => {
            let mut meta = meta_row();
            if p.is_draft {
                meta = meta.child(pill("Draft", Tone::Plain, ty::EYEBROW));
            }
            meta = meta
                .child(text(p.author.clone()).font(ty::SMALL).color(t.muted))
                .child(text("·").font(ty::SMALL).color(t.faint))
                .child(branches(&p.base_ref_name, &p.head_ref_name));
            col().child(title(&p.title, p.number)).child(meta)
        }
        None => col()
            .child(row().child(el().w_frac(0.66).child(bone(None, 16.0, Radius::Full))))
            .child(el().mt(12.0).child(bone(Some(256.0), 10.0, Radius::Full))),
    };
    let lines = [0.92, 0.85, 0.70, 0.88, 0.40]
        .into_iter()
        .fold(col().gap(10.0), |c, w| {
            c.child(row().child(el().w_frac(w).child(bone(None, 10.0, Radius::Full))))
        });
    let body = col()
        .padding(20.0)
        .child(head)
        .child(col().mt(24.0).max_w(768.0).w_full().child(lines));
    let foot = row()
        .h(40.0)
        .px(20.0)
        .gap(20.0)
        .center_y()
        .fill(t.subtle)
        .child(bone(Some(96.0), 10.0, Radius::Full))
        .child(bone(Some(80.0), 10.0, Radius::Full));
    col()
        .key("pr-skeleton")
        .w_full()
        .max_w(896.0)
        .self_center()
        .gap(24.0)
        .role("status")
        .label("Loading the pull request")
        .child(card().child(body).child(crate::ui::shell::pickers::rule()).child(foot))
}
