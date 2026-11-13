//! owner: D3b-WP7 — 31 R68: DiffSkeleton

use rune::{El, col, el, row};
use sloppy_core::types::{HEADER, Layout};

use crate::AppState;
use crate::ui::shell::sidebar::{SidebarProps, sidebar_layout};
use crate::ui::visual::space;
use crate::ui::visual::theme::Radius;
use crate::ui::visual::{alpha, bone, t};

/// Fixed shapes, so it reads as code and doesn't jump between renders: each file's path bone
/// width, and its lines' widths in percent (negative = removed).
const FILES: [(f32, &[i32]); 3] = [
    (192.0, &[62, 48, -75, -30, 54, 68, 40, 22, 58]),
    (256.0, &[45, 70, 36, -60, 28, 52]),
    (160.0, &[55, 34, 66, 47, -72, 25, 50, 38]),
];
const LIST: [f32; 6] = [128.0, 160.0, 112.0, 144.0, 176.0, 96.0];

/// A 1 px `line` rule along the bottom edge.
fn bottom_rule() -> El {
    el().pin(Some(0.0), None, Some(0.0), Some(0.0)).h(1.0).fill(t().line)
}

/// The loading skeleton (R68), inside D1's SidebarLayout. Rune has no aria-busy: the status role and
/// its label carry it.
pub fn diff_skeleton(
    s: &AppState,
    layout: Layout,
    sticky_top: Option<f32>,
    panel_top: Option<f32>,
    toolbar: Option<El>,
) -> El {
    let th = t();
    let aside = col()
        .gap(10.0)
        .px(16.0)
        .pt(16.0)
        .child(bone(Some(48.0), 10.0, Radius::Full))
        .children(LIST.map(|w| {
            row()
                .h(20.0)
                .items_center()
                .gap(8.0)
                .child(bone(Some(14.0), 14.0, Radius::Sm))
                .child(bone(Some(w), 10.0, Radius::Full))
        }));
    let rail = col()
        .items_center()
        .gap(6.0)
        .children(LIST.map(|_| bone(Some(16.0), 16.0, Radius::Sm)));

    // where the changes bar sits
    let bar = row()
        .h(44.0)
        .items_center()
        .gap(8.0)
        .px(space::EDGE)
        .child(bone(Some(160.0), 24.0, Radius::Lg))
        .child(el().grow(1.0))
        .child(bone(Some(96.0), 24.0, Radius::Lg))
        .child(bottom_rule());
    let r = th.radius(Radius::Xxl);
    let cards = FILES.iter().enumerate().map(|(i, (path, lines))| {
        let header = row()
            .h(40.0)
            .items_center()
            .gap(10.0)
            .px(12.0)
            .child(bone(Some(14.0), 14.0, Radius::Sm))
            .child(bone(Some(*path), 12.0, Radius::Full))
            .child(bottom_rule());
        let body = col().py(4.0).children(lines.iter().enumerate().map(|(j, &w)| {
            let mut line = row()
                .key(format!("diff-skeleton/file/{i}/line/{j}"))
                .h(20.0)
                .items_center();
            if w < 0 {
                line = line.fill(alpha(th.del, 6.0));
            } else if j % 4 == 1 {
                line = line.fill(alpha(th.add, 6.0));
            }
            line.child(
                row()
                    .w(96.0)
                    .justify_end()
                    .gap(12.0)
                    .pr(16.0)
                    .child(bone(Some(16.0), 8.0, Radius::Full))
                    .child(bone(Some(16.0), 8.0, Radius::Full)),
            )
            .child(
                row()
                    .grow(1.0)
                    .min_w(0.0)
                    .child(bone(None, 10.0, Radius::Full).w_frac(w.unsigned_abs() as f32 * 0.8 / 100.0)),
            )
        }));
        col()
            .key(format!("diff-skeleton/file/{i}"))
            .radius(r)
            .clip_rounded(r)
            .border(1.0, th.line)
            .fill(th.surface)
            .child(header)
            .child(body)
    });
    let main = col()
        .min_w(0.0)
        .child(bar)
        .child(col().gap(16.0).px(space::EDGE).pt(16.0).pb(96.0).children(cards));

    // SidebarLayout's own defaults when unset (10 §6.12)
    let props = SidebarProps {
        sticky_top: sticky_top.unwrap_or(HEADER),
        panel_top: panel_top.unwrap_or(HEADER),
        toolbar,
        aside: Some(aside),
        rail: Some(rail),
        ..SidebarProps::new(layout, main)
    };
    el().key("diff-skeleton")
        .role("status")
        .label("Loading the diff")
        .w_full()
        .child(sidebar_layout(s, props))
}
