//! owner: D8-WP10 — 80 §7.4: Band

use rune::{El, col, el, row};

use crate::ui::visual::{alpha, t};

/// R95: the sticky 44-high bar under the header, holding `children` in a 768 page column.
/// It sticks to the top of the scroll viewport around it (the header sits above that viewport in Rune), and
/// draws above what scrolls under it; below it a pointer-transparent 16 px fade from `canvas`.
pub fn band(children: Vec<El>) -> El {
    let t = t();
    col()
        .key("band")
        .w_full()
        .h(44.0)
        .sticky_top(0.0)
        .child(
            row().w_full().h_full().px(8.0).fill(t.canvas).justify_center().child(
                row()
                    .w_full()
                    .max_w(768.0)
                    .h_full()
                    .min_w(0.0)
                    .items_center()
                    .gap(8.0)
                    .children(children),
            ),
        )
        .child(
            el().pin(Some(0.0), Some(44.0), Some(0.0), None)
                .h(16.0)
                .gradient(t.canvas, alpha(t.canvas, 0.0))
                .a11y_hidden(),
        )
}
