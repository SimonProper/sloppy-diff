//! owner: D2-WP4 — 20 §7.7: ThemeToggle
//! The trigger, its popover (the three modes, the nested "Theme" list, "Customize…").

use std::rc::Rc;

use rune::memo::layout_size;
use rune::{Color, Cx, El, ScrollSpec, Tx, col, el, row, text};

use super::current::t;
use super::icons::{Icon, icon};
use super::primitives::button::{Look, Size, button};
use super::primitives::popover::{PopoverAlign, PopoverProps, PopoverSide, popover, popover_panel};
use super::store::{ThemeMode, ThemeSide, ThemeStore};
use super::theme::Radius;
use super::type_ as ty;
use crate::ui::diff::Lens;

/// The toggle's popovers, held in `ThemeStore::toggle`.
#[derive(Debug, Default)]
pub struct ToggleState {
    pub open: bool,
    /// the nested "Theme" list
    pub themes_open: bool,
}

fn mode_icon(m: ThemeMode) -> Icon {
    match m {
        ThemeMode::System => Icon::Monitor,
        ThemeMode::Light => Icon::Sun,
        ThemeMode::Dark => Icon::Moon,
    }
}

/// `item(active)`: a full-width row, gap 8, radius xl, px 10, py 6, 12 px; active 500 `fg`, else
/// `muted` with hover `fg` and bg `subtle`.
fn item(active: bool, glyph: Option<Icon>, label: &str) -> El {
    let t = t();
    let fg = if active { t.fg } else { t.muted };
    let mut out = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .radius(t.radius(Radius::Xl))
        .px(10.0)
        .py(6.0)
        .role("button")
        .focusable(true)
        .hover(t.subtle)
        .hover_group();
    if let Some(g) = glyph {
        out = out.child(icon(g, 14.0, fg).group_color(t.fg));
    }
    out.child(
        text(label.to_string())
            .font(rune::TextStyle {
                weight: if active { 500.0 } else { 400.0 },
                ..ty::UI
            })
            .color(fg)
            .group_color(t.fg)
            .truncate()
            .min_w(0.0)
            .shrink(),
    )
}

fn rule(top: f32, bottom: f32, color: Color) -> El {
    el().w_full().h(1.0).mt(top).mb(bottom).fill(color)
}

/// `cx` gives `system_dark` for `shown`/`pick`; `customize` navigates to /theme (D1).
pub fn theme_toggle<S: 'static>(
    s: &S,
    cx: &Cx<S>,
    store: Lens<S, ThemeStore>,
    customize: Rc<dyn Fn(&mut S, &mut Tx)>,
) -> El {
    let st = (store.0)(s);
    let dark = cx.system_dark();
    let (open, themes_open) = (st.toggle.open, st.toggle.themes_open);
    let mut p = PopoverProps::new(
        "theme-toggle",
        open,
        Rc::new(move |s: &mut S, _: &mut Tx, on: bool| {
            let tg = &mut (store.1)(s).toggle;
            tg.open = on;
            tg.themes_open &= on;
        }),
    );
    p.align = PopoverAlign::End;
    p.panel = popover_panel().w(160.0).padding(4.0);
    let mode = st.mode();
    popover(
        p,
        |_| {
            button(Look {
                size: Size::Lg,
                icon: true,
                pressed: open,
                ..Look::default()
            })
            .label("Theme")
            .help("Theme")
            .child(icon(mode_icon(mode), 14.0, t().muted))
        },
        || {
            let mut body = col().w_full();
            for (m, label) in [
                (ThemeMode::System, "System"),
                (ThemeMode::Light, "Light"),
                (ThemeMode::Dark, "Dark"),
            ] {
                body = body.child(
                    item(m == mode, Some(mode_icon(m)), label)
                        .key(format!("theme-toggle/mode-{}", label.to_lowercase()))
                        .checked(m == mode)
                        .on_press(move |s: &mut S| {
                            let st = (store.1)(s);
                            st.set_mode(m);
                            st.toggle.open = false;
                        }),
                );
            }
            body.child(rule(4.0, 4.0, t().line))
                .child(themes(st, dark, store, themes_open))
                .child(
                    item(false, Some(Icon::Palette), "Customize…")
                        .key("theme-toggle/customize")
                        .on_press_tx(move |s: &mut S, tx: &mut Tx| {
                            (store.1)(s).toggle = ToggleState::default();
                            customize(s, tx);
                        }),
                )
        },
    )
}

/// The "Theme" row and its nested list (side Left, offset 6, w 160).
fn themes<S: 'static>(st: &ThemeStore, dark: bool, store: Lens<S, ThemeStore>, open: bool) -> El {
    let t = t();
    let shown = st.find(&st.shown(dark)).map(|c| c.label).unwrap_or_default();
    let mut p = PopoverProps::new(
        "theme-toggle/themes",
        open,
        Rc::new(move |s: &mut S, _: &mut Tx, on: bool| (store.1)(s).toggle.themes_open = on),
    );
    p.side = PopoverSide::Left;
    p.offset = 6.0;
    let max_h = layout_size("root").map_or(540.0, |r| r[1] * 0.6);
    p.panel = popover_panel().w(160.0).padding(4.0);
    popover(
        p,
        |_| {
            item(open, Some(Icon::Drop), "Theme").child(
                row()
                    .grow(1.0)
                    .min_w(0.0)
                    .justify_end()
                    .child(text(shown).font(ty::UI).color(t.faint).truncate().min_w(0.0).shrink()),
            )
        },
        || {
            let mut list = col()
                .w_full()
                .max_h(max_h - 8.0)
                .scroll(ScrollSpec { stick_bottom: false });
            for (i, (side, label, items)) in st.sides().into_iter().enumerate() {
                if i > 0 {
                    list = list.child(rule(4.0, 6.0, t.line));
                }
                let glyph = if side == ThemeSide::Dark { Icon::Moon } else { Icon::Sun };
                list = list.child(
                    row()
                        .gap(6.0)
                        .items_center()
                        .px(10.0)
                        .pt(if i == 0 { 6.0 } else { 4.0 })
                        .pb(4.0)
                        .child(icon(glyph, 12.0, t.faint))
                        .child(text(label.to_uppercase()).font(ty::EYEBROW).color(t.faint)),
                );
                let picked = st.picked_for(side);
                for c in items {
                    let id = c.id.clone();
                    list = list.child(
                        item(c.id == picked, None, &c.label)
                            .key(format!("theme-toggle/theme/{}", c.id))
                            .checked(c.id == picked)
                            .on_press(move |s: &mut S| {
                                let st = (store.1)(s);
                                st.pick(&id, dark);
                                st.toggle = ToggleState::default();
                            }),
                    );
                }
            }
            list
        },
    )
}
