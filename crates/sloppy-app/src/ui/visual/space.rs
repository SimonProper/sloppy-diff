//! The app's spacing (user, 2026-11-13): 8 from every panel to the window edge, 16 between panels, padding on
//! the 4 px scale, and where a rounded corner holds content, equal x and y padding with concentric radii.

use rune::TextStyle;

/// From every panel to the window's edge.
pub const EDGE: f32 = 8.0;
/// Between two panels (the rail and the main column, the main column and the chats panel).
pub const GAP: f32 = 16.0;
/// The padding scale's step: paddings are multiples of it.
pub const UNIT: f32 = 4.0;

/// The vertical padding that centres a single-line field's `font` in a box `h` tall. Rune draws an input's line
/// at the top of its box, so a field sized with `.h()` reads high (39.png, 41.png): pad it with this instead.
pub fn centre_y(h: f32, font: TextStyle) -> f32 {
    ((h - font.line_px()) / 2.0).max(0.0)
}

/// The radius of a corner `pad` inside one of `outer`, so the two curves share a centre.
pub fn inner_radius(outer: f32, pad: f32) -> f32 {
    (outer - pad).max(0.0)
}
