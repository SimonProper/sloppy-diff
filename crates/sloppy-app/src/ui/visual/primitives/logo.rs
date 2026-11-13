//! owner: D2-WP3 — 20 §7.1–7.6: logo

use rune::{El, el};

use crate::ui::visual::current::t;

/// 24×24 `logo` icon in `fg`, 4 px right margin; role img, "sloppy diff".
pub fn logo() -> El {
    el().role("img")
        .label("sloppy diff")
        .mr(4.0)
        .child(crate::ui::visual::icons::logo(24.0, t().fg))
}
