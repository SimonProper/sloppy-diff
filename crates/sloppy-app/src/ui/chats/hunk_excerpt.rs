//! owner: D5-WP7 — 50 §7.9: HunkExcerpt
//! The lens's middle pane: the asked lines in their hunk. Keys under `key`: `{key}/close`, `{key}/reveal`,
//! `{key}/body` (the scroll), `{key}/whole` (compact only).

use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::Arc;

use rune::{El, ScrollSpec, Tx, col, el, row, text};
use sloppy_core::types::{DiffFile, LineKind, Side, Thread, find_hunk, in_span, lines_of};
use sloppy_diff::path::display_path;

use super::lens::on_mount;
use crate::AppState;
use crate::ui::chat::lines_chip::On;
use crate::ui::diff::diff_rows;
use crate::ui::visual::primitives::depth;
use crate::ui::visual::{Depth, Look, Size, Variant, alpha, button, path_text, path_text_split, t, ty};

pub struct HunkExcerpt<'a> {
    pub key: String,
    pub thread: &'a Thread,
    pub files: &'a [DiffFile],
    /// the guide section the lines are in, "§2"
    pub section: Option<String>,
    /// just the asked lines (six at most) and a `Whole hunk ▾` button; unused, as in the old app
    pub compact: bool,
    pub on_close: On,
    pub on_reveal: On,
}

thread_local! {
    /// compact excerpts opened to their whole hunk, by thread
    static WHOLE: RefCell<HashSet<String>> = RefCell::default();
    /// the thread whose asked lines were last centred
    static CENTRED: RefCell<String> = RefCell::default();
}

const GHOST: Look = Look {
    variant: Variant::Ghost,
    size: Size::Md,
    icon: false,
    pressed: false,
};

pub fn hunk_excerpt(p: HunkExcerpt) -> El {
    let th = t();
    let k = |name: &str| format!("{}/{name}", p.key);
    let anchor = &p.thread.anchor;
    let lines = lines_of(anchor);
    let found = lines.as_ref().and_then(|l| find_hunk(p.files, &l.hunk));

    let close = p.on_close.clone();
    let mut header = row().px(12.0).gap(10.0).items_center().child(
        button(GHOST)
            .key(k("close"))
            .child(GHOST.icon(crate::ui::visual::Icon::ArrowLeft, 14.0))
            .child(GHOST.label("Diff"))
            .child(text("esc").font(ty::EYEBROW.mono()).color(th.faint))
            .on_press_tx(move |s: &mut AppState, tx: &mut Tx| close(s, tx)),
    );
    header = if anchor.path.is_empty() {
        header.child(text("Whole change").font(ty::UI).color(th.fg).truncate().min_w(0.0))
    } else {
        let mono = ty::UI.mono();
        header.child(
            row()
                .min_w(0.0)
                .shrink()
                .help(anchor.path.clone())
                .child(
                    path_text_split(&anchor.path, th.muted, mono.weight)
                        .font(mono)
                        .color(th.fg),
                )
                .child(
                    text(format!(" · {}", anchor.label))
                        .font(mono)
                        .color(th.faint)
                        .truncate(),
                ),
        )
    };
    if let Some(section) = &p.section {
        header = header.child(
            el().radius(6.0)
                .fill(th.subtle)
                .px(6.0)
                .py(2.0)
                .child(text(section.clone()).font(ty::EYEBROW.mono()).color(th.muted)),
        );
    }
    header = header.child(el().grow(1.0));
    if !p.thread.outdated && !anchor.path.is_empty() {
        let reveal = p.on_reveal.clone();
        header = header.child(
            button(GHOST)
                .key(k("reveal"))
                .child(GHOST.label("Show in diff ↗"))
                .on_press_tx(move |s: &mut AppState, tx: &mut Tx| reveal(s, tx)),
        );
    }

    let body_key = k("body");
    let mut body = col()
        .key(body_key.clone())
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .padding(16.0);
    let note = |s: String| text(s).font(ty::UI.lh(12.0 * ty::LEADING_SNUG)).color(th.muted).wrap();
    body = match (&lines, found) {
        (None, _) if anchor.path.is_empty() => body.child(note("A question about the whole change.".into())),
        (None, _) => body.child(
            row()
                .flex_wrap()
                .child(note("A question about the whole of ".into()))
                .child(text(anchor.path.clone()).font(ty::UI.mono()).color(th.fg))
                .child(note(".".into())),
        ),
        (Some(_), Some((file, hunk))) if !p.thread.outdated => {
            let span = lines.clone().unwrap_or_else(|| unreachable!());
            let whole = !p.compact || WHOLE.with_borrow(|w| w.contains(&p.thread.id));
            let all: Vec<(Arc<_>, usize)> = hunk.lines.iter().cloned().map(Arc::new).zip(0..).collect();
            let start = span.start as usize;
            let shown = if whole {
                &all[..]
            } else {
                &all[start.min(all.len())..(span.end as usize + 1).min(start + 6).min(all.len())]
            };
            let side = anchor.side;
            let mut strip = row().h(28.0).fill(th.subtle).pl(116.0).items_center().child(
                text(format!(
                    "@@ -{},{} +{},{} @@",
                    hunk.old_start, hunk.old_lines, hunk.new_start, hunk.new_lines
                ))
                .font(ty::SMALL.mono())
                .color(alpha(th.accent, 80.0)),
            );
            if !hunk.section.is_empty() {
                strip = strip.child(
                    text(hunk.section.trim().to_string())
                        .font(ty::SMALL.mono())
                        .color(th.muted)
                        .truncate()
                        .pl(12.0),
                );
            }
            let mut card = col()
                .radius(12.0)
                .border(1.0, th.line)
                .fill(th.surface)
                .clip_rounded(12.0)
                .child(
                    row()
                        .h(35.0)
                        .px(12.0)
                        .items_center()
                        .child(path_text(display_path(file)).font(ty::UI.mono()).color(th.muted)),
                )
                .child(hr())
                .child(strip)
                .child(diff_rows::<AppState>(
                    shown,
                    |i, line| in_span(&span, i as u32, line, None),
                    move |line| {
                        (side == Some(Side::Old) && line.kind == LineKind::Add)
                            || (side == Some(Side::New) && line.kind == LineKind::Del)
                    },
                    anchor.start.map(|s| s as usize),
                ));
            if !whole && hunk.lines.len() > shown.len() {
                let id = p.thread.id.clone();
                card = card.child(hr()).child(
                    row()
                        .key(k("whole"))
                        .role("button")
                        .focusable(true)
                        .w_full()
                        .py(6.0)
                        .justify_center()
                        .hover_group()
                        .child(text("Whole hunk ▾").font(ty::SMALL).color(th.muted).group_color(th.fg))
                        .on_press(move |_: &mut AppState| {
                            WHOLE.with_borrow_mut(|w| w.insert(id.clone()));
                        }),
                );
            }
            // the asked lines in the middle of the pane whenever another question opens
            let (id, scope) = (p.thread.id.clone(), body_key.clone());
            body.child(card).child(on_mount(format!("centre/{id}"), move |_, tx| {
                if CENTRED.with_borrow(|c| *c != id) {
                    CENTRED.set(id.clone());
                    tx.scroll_center_in_instant(scope.clone(), "asked");
                }
            }))
        }
        _ => body
            .child(
                row()
                    .mb(12.0)
                    .radius(th.radius * 1.25)
                    .fill(alpha(th.r#mod, 10.0))
                    .px(12.0)
                    .py(10.0)
                    .child(
                        text("These lines have changed since you asked. Showing them as they were.")
                            .font(ty::UI.lh(12.0 * ty::LEADING_SNUG))
                            .color(th.r#mod)
                            .wrap(),
                    ),
            )
            .child(
                col()
                    .radius(12.0)
                    .border(1.0, th.line)
                    .fill(th.surface)
                    .px(12.0)
                    .py(10.0)
                    .child(text(anchor.code.clone()).font(ty::CODE).color(th.fg).wrap()),
            ),
    };

    col()
        .key(p.key.clone())
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .child(depth(col().child(header.h(43.0)).child(hr()), Depth::Strip))
        .child(body)
}

/// A 1 px `line` rule (Rune borders go all the way round).
pub(crate) fn hr() -> El {
    el().h(1.0).w_full().fill(t().line).a11y_hidden()
}
