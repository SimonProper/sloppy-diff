//! owner: D3b-WP1 — 31 R23: page_column

/// The page-column width cap (R23).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cap {
    /// 960
    Narrow,
    /// 1920
    Wide,
    Full,
}

/// R23 (D1-R133): `(margin_left, width)` of the page column inside `avail`, between panels `left` and `right`.
/// layout.css `.page-column`; `clamp` is CSS's, so its min wins when min > max.
pub fn page_column(avail: f32, left: f32, right: f32, cap: Cap) -> (/*margin_left*/ f32, /*width*/ f32) {
    let free = match cap {
        Cap::Narrow => (avail - 960.0).max(0.0),
        Cap::Wide => (avail - 1920.0).max(0.0),
        Cap::Full => 0.0,
    };
    let slack = free.min((2.0 * free - 64.0).max(0.0));
    let gutter = (slack / 2.0).min(128.0);
    let margin = ((slack + right - left) / 2.0).min(slack - gutter).max(gutter);
    (margin, avail - slack)
}
