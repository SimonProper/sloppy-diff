//! owner: D2-WP3 — 20 §7.1: button
//! Rune has no inherited text colour, so a button's label and icon take their colours from the
//! look: build them with [`Look::label`] / [`Look::icon`]. The button is a hover group, so they
//! turn `fg` (or `del`) under the pointer through `group_color`. Hover and press are paint-only
//! and instant (no transitions, as in the old app). The hover border is an overlay child pinned
//! over the border box that shows only while hovered.

use rune::{Color, El, TextStyle, Tx, el, row, text};

use super::depth;
use super::spinner::{Spinner, spinner};
use crate::AppState;
use crate::actions::Action;
use crate::ui::visual::current::t;
use crate::ui::visual::icons::{self, Icon};
use crate::ui::visual::theme::{Depth, Radius, alpha};
use crate::ui::visual::type_ as ty;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Variant {
    #[default]
    Outline,
    Danger,
    Solid,
    Tint,
    Ghost,
}

/// Button sizes; SegmentedControl uses Sm/Md/Lg of the same enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Size {
    Xs,
    Sm,
    #[default]
    Md,
    Lg,
}

/// Default: `Outline, Md, icon false, pressed false`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Look {
    pub variant: Variant,
    pub size: Size,
    pub icon: bool,
    pub pressed: bool,
}

impl Look {
    /// The text colour at rest (`pressed` included).
    pub fn fg(&self) -> Color {
        let t = t();
        match self.variant {
            Variant::Outline | Variant::Ghost if self.pressed => t.fg,
            Variant::Outline | Variant::Danger | Variant::Ghost => t.muted,
            Variant::Solid => t.surface,
            Variant::Tint => t.accent,
        }
    }

    /// The text colour while hovered.
    fn hover_fg(&self) -> Color {
        let t = t();
        match self.variant {
            Variant::Outline | Variant::Ghost => t.fg,
            Variant::Danger => t.del,
            Variant::Solid => t.surface,
            Variant::Tint => t.accent,
        }
    }

    /// The label's text style: xs 11, sm 11.5, md/lg 12 px; weight 500 for solid and tint.
    pub fn font(&self) -> TextStyle {
        let base = match self.size {
            Size::Xs => ty::META,
            Size::Sm => ty::SMALL,
            Size::Md | Size::Lg => ty::UI,
        };
        match self.variant {
            Variant::Solid | Variant::Tint => TextStyle { weight: 500.0, ..base },
            _ => base,
        }
    }

    /// A label in this look's font and colours.
    pub fn label(&self, s: impl Into<String>) -> El {
        text(s).font(self.font()).color(self.fg()).group_color(self.hover_fg())
    }

    /// An icon in this look's colours.
    pub fn icon(&self, name: Icon, px: f32) -> El {
        icons::icon(name, px, self.fg()).group_color(self.hover_fg())
    }

    /// [`Look::icon`] at a heavier `weight` (upstream `<Icon weight>`), which keeps a small one legible.
    pub fn icon_sw(&self, name: Icon, px: f32, weight: f32) -> El {
        icons::icon_sw(name, px, self.fg(), weight).group_color(self.hover_fg())
    }
}

/// A button that's an action's control (upstream `<Button action>`): a press runs it, its label names the button,
/// its description and shortcut make the tooltip, its `when` turns it off and while it's busy it spins. Building it
/// attaches the action, so its key works while the button is on screen and not after. Without `children` it
/// shows the action's icon, and its label unless `look.icon`.
pub fn action_button(s: &AppState, look: Look, action: Action, children: Vec<El>) -> El {
    s.actions.attach([action.clone()]);
    let mut b = button(look).label(action.label.clone()).help(action.tooltip(s));
    if let Some(keys) = action.aria_keys() {
        b = b.shortcut_hint(keys);
    }
    if !children.is_empty() {
        b = b.children(children);
    } else {
        if action.busy {
            b = b.child(spinner(Spinner::Current, 12.0));
        } else if let Some(i) = action.icon {
            b = b.child(look.icon(i, 14.0));
        }
        if !look.icon {
            b = b.child(look.label(action.label.clone()));
        }
    }
    let off = !action.available(s);
    disabled(
        b.on_press_tx(move |s: &mut AppState, tx: &mut Tx| {
            action.run(s, tx);
        }),
        off,
    )
}

/// A <button>: focusable, role button, disabled via `.disabled()` (see [`disabled`]).
pub fn button(look: Look) -> El {
    button_look(look, row()).role("button").focusable(true)
}

/// buttonClass(): the same look on a link / summary.
pub fn button_look(look: Look, el: El) -> El {
    let t = t();
    let (h, px) = match look.size {
        Size::Xs => (20.0, 8.0),
        Size::Sm => (24.0, 10.0),
        Size::Md => (28.0, 12.0),
        Size::Lg => (32.0, 14.0),
    };
    let r = t.radius(Radius::Full);
    let el = el
        .h(h)
        .center()
        .gap(6.0)
        .radius(r)
        .hover_group()
        .focus_ring(2.0, 1.0, t.accent);
    let el = if look.icon { el.w(h) } else { el.px(px) };
    match look.variant {
        Variant::Outline => {
            let border = if look.pressed { t.muted } else { t.line };
            depth(el.border(1.0, border).fill(t.control), Depth::Raised).child(hover_border(r, t.muted))
        }
        Variant::Danger => {
            depth(el.border(1.0, t.line).fill(t.control), Depth::Raised).child(hover_border(r, alpha(t.del, 50.0)))
        }
        // opacity 0.9 over the page ≈ a 10% wash of the canvas over the fill
        Variant::Solid => depth(el.fill(t.accent), Depth::Raised).hover(alpha(t.canvas, 10.0)),
        // 15% over 10%: a further 5.6%
        Variant::Tint => el.fill(alpha(t.accent, 10.0)).hover(alpha(t.accent, 5.6)),
        Variant::Ghost if look.pressed => el.fill(t.subtle),
        Variant::Ghost => el.hover(t.subtle),
    }
}

/// The 1 px border in `c` over the button's own, shown while it is hovered. The mouse-held
/// `pressed` shadow has no paint-only equivalent in Rune and is not drawn.
pub(crate) fn hover_border(r: f32, c: Color) -> El {
    el().pin(Some(-1.0), Some(-1.0), Some(-1.0), Some(-1.0))
        .radius(r)
        .border(1.0, c)
        .group_opacity(0.0, 1.0)
        .a11y_hidden()
}

/// A disabled button (or any control): opacity 0.4 and out of the focus order.
/// Rune's paint-only hover can't be removed afterwards, so the hover styles still show (G-new).
pub fn disabled(el: El, disabled: bool) -> El {
    if disabled { el.disabled(true).opacity(0.4) } else { el }
}
