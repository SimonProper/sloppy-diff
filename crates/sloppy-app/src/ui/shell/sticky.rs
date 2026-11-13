//! owner: UI-fixes C — the stuck file header (and the guide's step bars and columns) over a virtual diff list
//! CSS `position: sticky; top: line` inside the file's card, which Rune's own `sticky_top` can't do here: a
//! virtual list's header row sticks only inside its own row. So each file near the top gets a copy of its header
//! over the viewport, and the viewport's `on_scroll_offset` places the copies before the frame draws: held on the
//! line once the header row passes it, pushed up by the card's last row, away otherwise. The view only picks which
//! files get a copy; a scroll runs no view and no handler, and nothing lands a frame late.

use std::cell::RefCell;
use std::collections::HashMap;

use rune::{El, Live, Transition, el};

use crate::ui::diff::Rect;

/// Where a copy waits while its header row is below the line.
const AWAY: f32 = -1.0e4;

/// A host's copies: the mounted rows and, by header row key, each copy's offset and drawn rect, which outlive view
/// runs so a copy rebuilt mid-scroll keeps its place and height.
pub struct Pins {
    /// the list's mounted rows `[start, end)`, from `on_visible_rows`
    pub mounted: Live<[f32; 2]>,
    slots: RefCell<HashMap<String, (Live<[f32; 2]>, Live<Rect>)>>,
}

impl Default for Pins {
    fn default() -> Self {
        Pins {
            mounted: Live::new([0.0, 0.0]),
            slots: RefCell::default(),
        }
    }
}

/// One copy: its header row and its card's last row (index, drawn rect), its line (points below the viewport's
/// top), and where it is and how tall.
pub struct Pin {
    head: (usize, Live<Rect>),
    end: (usize, Live<Rect>),
    line: f32,
    /// no row of its own shows it: drawn riding its header row below the line too
    follow: bool,
    /// the viewport's height, to centre it in (its line is then the least distance from the top)
    centre: Option<f32>,
    at: Live<[f32; 2]>,
    drawn: Live<Rect>,
}

impl Pins {
    /// The copy whose header row is `head` (keyed `key`), held on `line` inside the card that ends with row `end`.
    pub fn pin(&self, key: &str, head: (usize, Live<Rect>), end: (usize, Live<Rect>), line: f32) -> Pin {
        let mut slots = self.slots.borrow_mut();
        let (at, drawn) = slots
            .entry(key.to_owned())
            .or_insert_with(|| (Live::new([0.0, AWAY]), Live::new([f32::NAN; 4])))
            .clone();
        Pin {
            head,
            end,
            line,
            follow: false,
            centre: None,
            at,
            drawn,
        }
    }

    /// For `on_scroll_offset`: places `pins` for a scroll of `dy` since the rows were drawn, in a viewport whose
    /// window top is `top`.
    pub fn placer(&self, pins: Vec<Pin>, top: f32) -> impl Fn(f32) + 'static {
        let mounted = self.mounted.clone();
        move |dy| place(&pins, mounted.get(), dy, top)
    }
}

impl Pin {
    /// Drawn below the line too, riding its header row (`align-self: start` beside the rows, no copy among them).
    pub fn follow(mut self) -> Pin {
        self.follow = true;
        self
    }
    /// Held in the middle of a viewport `height` tall, at least its line from the top.
    pub fn centred(mut self, height: f32) -> Pin {
        self.centre = Some(height);
        self
    }
    /// `el` as this copy at `x`, with no entrance or exit (a copy that remounts in place when it becomes the stuck
    /// one, keyed again, also takes `instant_changes`, so nothing in it fades).
    pub fn el(&self, el: El, x: f32) -> El {
        el.absolute(x, self.line)
            .live_offset(&self.at)
            .drawn_rect_into(&self.drawn)
            .transition(Transition::none())
    }
}

/// A row's edge in viewport coords this frame: its drawn rect less the scroll since; ∓∞ off the mounted rows.
fn edge((i, rect): &(usize, Live<Rect>), mounted: [f32; 2], dy: f32, top: f32, bottom: bool) -> f32 {
    let i = *i as f32;
    if i < mounted[0] {
        return f32::NEG_INFINITY;
    }
    let r = rect.get();
    if i >= mounted[1] || r[1].is_nan() {
        return f32::INFINITY;
    }
    r[1] + if bottom { r[3] } else { 0.0 } - dy - top
}

fn place(pins: &[Pin], mounted: [f32; 2], dy: f32, top: f32) {
    for p in pins {
        let h = p.drawn.get()[3];
        // (a NaN height, not drawn yet, leaves it on its line)
        let line = p.centre.map_or(p.line, |vh| p.line.max((vh - h) / 2.0));
        let head = edge(&p.head, mounted, dy, top, false);
        let y = head.max(line).min(edge(&p.end, mounted, dy, top, true) - h);
        let shown = (head < line || p.follow) && y.is_finite();
        p.at.set([0.0, if shown { y - p.line } else { AWAY }]);
    }
}

/// The copies over the viewport, cut to it (a header pushed out goes up under its top edge). Takes no input itself.
pub fn layer(key: &str, copies: Vec<El>) -> El {
    el().key(key)
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .clip_rounded(0.0)
        .children(copies)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(i: usize, y: f32, h: f32) -> (usize, Live<Rect>) {
        (i, Live::new([0.0, y, 100.0, h]))
    }

    /// Header row at `head`, card's last row ending at `end` (viewport coords), the copy 56 tall: its offset.
    fn at(head: f32, end: f32, f: impl Fn(Pin) -> Pin) -> f32 {
        let pins = Pins::default();
        pins.mounted.set([0.0, 10.0]);
        let p = f(pins.pin("h", row(1, head, 56.0), row(5, end - 20.0, 20.0), 0.0));
        p.drawn.set([0.0, 0.0, 100.0, 56.0]);
        pins.placer(vec![p], 0.0)(0.0);
        pins.slots.borrow()["h"].0.get()[1]
    }

    #[test]
    fn held_on_the_line_and_pushed_out_by_its_card() {
        let copy = |p| p;
        assert_eq!(at(10.0, 500.0, copy), AWAY, "below the line: the row shows itself");
        assert_eq!(at(-5.0, 500.0, copy), 0.0, "past it: held on the line");
        assert_eq!(at(-400.0, 30.0, copy), -26.0, "the card's end pushes it up");
        // a header row far above (unmounted) still counts as past the line
        let pins = Pins::default();
        pins.mounted.set([3.0, 10.0]);
        let p = pins.pin("h", row(1, f32::NAN, 0.0), row(5, 300.0, 20.0), 0.0);
        pins.placer(vec![p], 0.0)(0.0);
        assert_eq!(pins.slots.borrow()["h"].0.get()[1], 0.0);
    }

    #[test]
    fn a_follower_rides_its_row_and_a_centred_one_holds_mid_viewport() {
        assert_eq!(at(10.0, 500.0, Pin::follow), 10.0, "below the line it rides its row");
        assert_eq!(at(-5.0, 500.0, Pin::follow), 0.0);
        // 56 tall in 200: held at 72
        assert_eq!(at(10.0, 500.0, |p| p.follow().centred(200.0)), 72.0);
        assert_eq!(at(100.0, 500.0, |p| p.follow().centred(200.0)), 100.0);
        assert_eq!(
            at(10.0, 100.0, |p| p.follow().centred(200.0)),
            44.0,
            "pushed up by the card's end"
        );
    }
}
