//! owner: D1-WP7 — 10 §6.14 R124–R126: ScrollSpy, current_index, reveal_in_list

use std::ops::Range;

use rune::Tx;
use sloppy_core::types::HEADER;

/// D1-R125: which id is being read. The host (files page, GuideView) feeds it the ids'
/// window tops from its layout reads, at most once per frame.
pub struct ScrollSpy {
    ids: Vec<String>,
    /// window coordinates; default HEADER + 72
    line: f32,
    current: Option<String>,
}

impl Default for ScrollSpy {
    fn default() -> Self {
        ScrollSpy {
            ids: Vec::new(),
            line: HEADER + 72.0,
            current: None,
        }
    }
}

impl ScrollSpy {
    /// A spy reading at `line` (the page uses HEADER + 88).
    pub fn with_line(line: f32) -> ScrollSpy {
        ScrollSpy {
            line,
            ..ScrollSpy::default()
        }
    }

    pub fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }

    pub fn ids(&self) -> &[String] {
        &self.ids
    }

    pub fn set_ids(&mut self, ids: Vec<String>) {
        self.ids = ids;
    }

    /// Recompute from each id's window top (`tops[i]` for `ids[i]`; NaN = not there, see
    /// [`virtual_top`]). `at_end`: the viewport's height when it shows the content's end
    /// (`scroll_y + viewport_h >= content_h - 2`). `jumped`: the last id jumped to.
    /// Returns whether `current` changed.
    pub fn update(&mut self, tops: &[f32], at_end: Option<f32>, jumped: Option<&str>) -> bool {
        let target = || {
            jumped
                .and_then(|j| self.ids.iter().position(|id| id == j))
                .map_or(-1, |i| i as i32)
        };
        let i = current_index(tops, self.line, at_end.map(|h| (h, target())));
        let next = usize::try_from(i).ok().and_then(|i| self.ids.get(i)).cloned();
        let changed = next != self.current;
        self.current = next;
        changed
    }
}

/// D1-R125 tops in a virtual list: a header row before the mounted rows is −∞, one after
/// them +∞, a mounted one its window top.
pub fn virtual_top(row: usize, mounted: Range<usize>, top: impl FnOnce() -> f32) -> f32 {
    if row < mounted.start {
        f32::NEG_INFINITY
    } else if row >= mounted.end {
        f32::INFINITY
    } else {
        top()
    }
}

/// D1-R124: the last `i` with `tops[i] <= line`, with the at-end rule.
pub fn current_index(tops: &[f32], line: f32, end: Option<(f32, i32)>) -> i32 {
    // NaN <= line is false, so missing elements never match
    let index = tops
        .iter()
        .rposition(|&t| t <= line)
        .or_else(|| tops.iter().position(|t| !t.is_nan()));
    let Some(index) = index else { return -1 };
    match end {
        Some((height, target))
            if usize::try_from(target).is_ok_and(|t| t > index && tops.get(t).is_some_and(|&top| top < height)) =>
        {
            target
        }
        _ => index as i32,
    }
}

/// D1-R126 (scroll-spy.ts `reveal`): scroll only the list so the row is visible, just far
/// enough. Rune reveals with the list's own `.scroll_margin(..)` at both edges, so the list
/// that needs `top_inset` clear sets `.scroll_margin(top_inset)` itself (GAP(D1-WP7-3)).
pub fn reveal_in_list(list_key: &str, row_key: &str, top_inset: f32, tx: &mut Tx) {
    let _ = top_inset;
    tx.scroll_into_view_in(list_key, row_key);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spy_follows_tops_and_the_jump_at_the_end() {
        let mut spy = ScrollSpy::with_line(120.0);
        spy.set_ids(["a", "b", "c", "d"].map(String::from).to_vec());
        assert!(spy.update(&[-400.0, 100.0, 500.0, 700.0], None, None));
        assert_eq!(spy.current(), Some("b"));
        assert!(!spy.update(&[-400.0, 100.0, 500.0, 700.0], Some(900.0), Some("a")));
        assert!(spy.update(&[-400.0, 100.0, 500.0, 700.0], Some(900.0), Some("c")));
        assert_eq!(spy.current(), Some("c"));
        spy.update(&[], None, None);
        assert_eq!(spy.current(), None);
    }

    #[test]
    fn virtual_tops_are_infinite_outside_the_mounted_rows() {
        let tops: Vec<f32> = [0, 5, 9].map(|r| virtual_top(r, 3..8, || 42.0)).to_vec();
        assert_eq!(tops, [f32::NEG_INFINITY, 42.0, f32::INFINITY]);
        // a file far above still counts as scrolled past the line
        assert_eq!(current_index(&tops, 164.0, None), 1);
    }
}
