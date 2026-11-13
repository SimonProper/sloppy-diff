//! owner: D2-WP3 — 20 §7.6: change_bar

use rune::{El, el, row};

use crate::ui::visual::current::t;

/// One block of the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Block {
    Add,
    Del,
    None,
}

/// The five blocks: `added` Add, then Del up to `filled`, then None (rounding half up).
pub fn blocks(additions: u32, deletions: u32) -> [Block; 5] {
    let total = additions as u64 + deletions as u64;
    let filled = total.min(5);
    let added = if total == 0 {
        0
    } else {
        (filled * additions as u64 * 2 + total) / (2 * total)
    };
    std::array::from_fn(|i| match i as u64 {
        i if i < added => Block::Add,
        i if i < filled => Block::Del,
        _ => Block::None,
    })
}

/// Five 7×7 blocks in `add`, `del` and `line`.
pub fn change_bar(additions: u32, deletions: u32) -> El {
    let t = t();
    row()
        .gap(1.0)
        .a11y_hidden()
        .children(blocks(additions, deletions).map(|b| {
            let c = match b {
                Block::Add => t.add,
                Block::Del => t.del,
                Block::None => t.line,
            };
            el().size(7.0, 7.0).radius(2.0).fill(c)
        }))
}
