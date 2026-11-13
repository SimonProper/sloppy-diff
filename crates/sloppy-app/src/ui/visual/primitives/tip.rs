//! A tooltip the app draws, kept `space::EDGE` inside the window (user, 2026-11-13: 44.png). macOS draws `El::help`
//! itself, where AppKit puts it, and that can run past the window's edge; a control near an edge takes this instead.
//! The tip shows under its control after DELAY, centred on it, flipped above when there's no room below.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use rune::memo::{layout_size, window_layout};
use rune::{El, Tx, text};

use super::depth;
use crate::ui::visual::current::t;
use crate::ui::visual::space::EDGE;
use crate::ui::visual::theme::{Depth, Radius};
use crate::ui::visual::ty;

const DELAY: Duration = Duration::from_millis(500);
/// From the control to its tip.
const GAP: f32 = 6.0;
const MAX_W: f32 = 300.0;
const PAD_X: f32 = 8.0;

/// The hovered control's key, its tip and when that shows.
struct Shown {
    key: String,
    text: String,
    at: Instant,
}

thread_local! {
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
}

/// `control` keyed `key`, with `tip` shown while the pointer rests on it.
pub fn tip<S: 'static>(control: El, key: &str, tip: &str) -> El {
    let (key, tip) = (key.to_owned(), tip.to_owned());
    control
        .key(key.clone())
        .on_hover_change(move |_: &mut S, on: bool, _: &mut Tx| {
            SHOWN.with_borrow_mut(|s| {
                if on {
                    let at = Instant::now() + DELAY;
                    *s = Some(Shown {
                        key: key.clone(),
                        text: tip.clone(),
                        at,
                    });
                } else if s.as_ref().is_some_and(|x| x.key == key) {
                    *s = None;
                }
            })
        })
}

/// A press anywhere hides the tip, as a system tooltip hides.
pub fn hide() {
    SHOWN.with_borrow_mut(|s| *s = None);
}

/// The tip's window `(left, top)` for control `at` = `[x, y, w, h]`, tip `size` and window `win` (both `(w, h)`).
pub fn place(at: [f32; 4], size: (f32, f32), win: (f32, f32)) -> (f32, f32) {
    let (w, h) = size;
    let x = (at[0] + (at[2] - w) / 2.0).min(win.0 - w - EDGE).max(EDGE);
    let below = at[1] + at[3] + GAP;
    let y = if below + h > win.1 - EDGE {
        (at[1] - GAP - h).max(EDGE)
    } else {
        below
    };
    (x, y)
}

/// The showing tip, for the window root to append after its popover layer (the root unpadded at (0, 0)).
pub fn layer() -> Option<El> {
    SHOWN.with_borrow(|shown| {
        let s = shown.as_ref()?;
        // None on the first read of a key, and for a control that's gone (the next hover replaces it)
        let at = window_layout(&s.key)?;
        let t = t();
        let key = "app-tip";
        let size = layout_size(key);
        let win = layout_size("root").map_or((f32::INFINITY, f32::INFINITY), |r| (r[0], r[1]));
        let (x, y) = size.map_or((at[0], at[1] + at[3] + GAP), |z| place(at, (z[0], z[1]), win));
        let tip = text(s.text.clone())
            .key(key)
            .role("tooltip")
            .font(ty::SMALL)
            .color(t.fg)
            // its own width: an absolute box would wrap to what's left of the window right of it, and never move left
            .w(rune::text::advance(&s.text, ty::SMALL).ceil().min(MAX_W) + 2.0 * (PAD_X + 1.0))
            .wrap()
            .px(PAD_X)
            .py(4.0)
            .radius(t.radius(Radius::Md))
            .border(1.0, t.line)
            .fill(t.surface)
            .absolute(x, y)
            .enter_delay(s.at.saturating_duration_since(Instant::now()).as_secs_f32())
            .inert()
            .raise();
        // unplaced on its first frame: see-through until measured
        Some(depth(if size.is_some() { tip } else { tip.opacity(0.0) }, Depth::Float))
    })
}
