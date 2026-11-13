//! owner: D3b-WP7 — 31 R67: DiffRows
//! Lines drawn as the diff draws them (R69 colours via `rows::paint`, R15 spans via `rows::code`), out
//! of it: unified, wrapping, no interaction.

use std::sync::Arc;

use rune::{El, col, el, rich, row};
use sloppy_core::types::DiffLine;

use super::rows::{GUTTER, Paint, SLOT, St, bar, code, number, paint};
use crate::ui::visual::{t, ty};

/// Minimal wrapping excerpt rows (R67); the first asked row is keyed "asked".
pub fn diff_rows<S: 'static>(
    rows: &[(Arc<DiffLine>, usize)],
    asked: impl Fn(usize, &DiffLine) -> bool,
    dimmed: impl Fn(&DiffLine) -> bool,
    first: Option<usize>,
) -> El {
    let th = t();
    col().w_full().children(rows.iter().map(|(line, index)| {
        let on = asked(*index, line);
        let st = St {
            picked: on,
            ..St::default()
        };
        let mut p = paint(&th, line, st);
        if line.reformatted {
            // DiffRows has no quiet style: a reformatted line keeps its kind's gutter, bar and full code
            let plain = DiffLine {
                reformatted: false,
                ..(**line).clone()
            };
            p = Paint {
                row: p.row,
                ..paint(&th, &plain, st)
            };
        }
        let mut gutter = row()
            .w(GUTTER)
            .fill(p.gutter)
            .items_start()
            .child(number(line.old, p.number))
            .child(number(line.new, p.number))
            .child(el().w(1.0).h_full().absolute(GUTTER - 1.0, 0.0).fill(th.line));
        if let Some((c, dashed)) = p.bar {
            gutter = gutter.child(bar(GUTTER, c, dashed));
        }
        let c = code(&th, line, true, &[]);
        let mut slot = el().w(SLOT);
        if on {
            slot = slot.child(el().w(2.0).h_full().absolute(SLOT - 6.0 - 2.0, 0.0).fill(th.ink_mark));
        }
        let mut r = row()
            .w_full()
            .fill(p.row)
            .items_stretch()
            .child(gutter)
            .child(
                rich(c.text, c.spans)
                    .font(ty::CODE)
                    .color(th.fg)
                    .pl(12.0)
                    .pr(16.0)
                    .wrap_anywhere()
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0),
            )
            .child(slot);
        if on && first == Some(*index) {
            r = r.key("asked");
        }
        if dimmed(line) {
            r = r.opacity(0.38);
        }
        r
    }))
}
