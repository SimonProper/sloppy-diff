//! owner: D3b-WP7 — 31 R60–R61: ChangesToolbar, LayoutToggle
#![allow(clippy::type_complexity)] // the 31 §3 `Rc<dyn Fn(&mut S, ..)>` callback shapes (gaps/D3b-WP0.md 4)

use std::rc::Rc;

use rune::{El, Tx, col, row, text};
use sloppy_core::prefs::{keys, prefs};
use sloppy_core::types::{ChangeMode, ChangeSummary, Layout, Width};

use super::view_state::Lens;
use crate::AppState;
use crate::ui::visual::{
    Icon, Look, Opt, PopoverAlign, PopoverProps, Segmented, Size, button, icon, popover, popover_panel, segmented, t,
    ty,
};

fn opt<T>(value: T, label: &str, title: impl Into<String>) -> Opt<T> {
    Opt {
        value,
        label: label.into(),
        title: Some(title.into()),
    }
}

/// The "View" menu (R61). `on_layout` and `on_width` persist the pref themselves (R60); the host only
/// stores the value. Concrete over AppState for `vim_keys` (INT ruling on gaps/D3b-WP7.md 1–2).
#[allow(clippy::too_many_arguments)]
pub fn changes_toolbar(
    s: &AppState,
    mode: ChangeMode,
    summary: Option<&ChangeSummary>,
    on_mode: Rc<dyn Fn(&mut AppState, ChangeMode)>,
    layout: Layout,
    on_layout: Rc<dyn Fn(&mut AppState, Layout)>,
    width: Width,
    on_width: Rc<dyn Fn(&mut AppState, Width)>,
    open: Lens<AppState, bool>,
) -> El {
    let is_open = *(open.0)(s);
    let set_open: Rc<dyn Fn(&mut AppState, &mut Tx, bool)> =
        Rc::new(move |s: &mut AppState, _: &mut Tx, v| *(open.1)(s) = v);
    let p = PopoverProps {
        align: PopoverAlign::End,
        panel: popover_panel().padding(12.0),
        ..PopoverProps::new("changes-toolbar", is_open, set_open)
    };
    let tokens = match summary.map_or(0, |s| s.formatting_only) {
        0 => "Highlight the changed tokens inside lines, and find reformatted code".to_owned(),
        n => format!("Highlight the changed tokens inside lines, and find reformatted code. {n} formatting only"),
    };
    let vim = s.vim_keys;
    let wrap = s.diff.wrap;

    let trigger = |_| {
        // the view toolbar's height (Lg): its segmented control's track
        let look = Look {
            pressed: is_open,
            size: Size::Lg,
            ..Look::default()
        };
        button(look)
            .child(look.icon(Icon::Sliders, 14.0))
            .child(look.label("View"))
    };
    let body = move || {
        let widths = Segmented {
            label: Some("Width".into()),
            ..Segmented::new(
                vec![
                    opt(Width::Max, "Max", "Centred, as wide as a 100-column line"),
                    opt(Width::Full, "Full", "As wide as the window"),
                ],
                width,
                Rc::new(move |s: &mut AppState, _: &mut Tx, w| {
                    prefs().set(keys::WIDTH, &w);
                    on_width(s, w);
                }),
            )
        };
        let modes = Segmented {
            label: Some("Changes".into()),
            ..Segmented::new(
                vec![
                    opt(ChangeMode::Lines, "Lines", "Whole lines, as git reports them"),
                    opt(ChangeMode::Tokens, "Tokens", tokens),
                ],
                mode,
                Rc::new(move |s: &mut AppState, _: &mut Tx, m| on_mode(s, m)),
            )
        };
        let wraps = Segmented {
            label: Some("Long lines".into()),
            ..Segmented::new(
                vec![
                    opt(false, "Scroll", "A long line runs on, the diff scrolls sideways"),
                    opt(true, "Wrap", "A long line wraps at the column. Split always wraps"),
                ],
                wrap,
                Rc::new(|s: &mut AppState, tx: &mut Tx, on| choose_wrap(s, tx, on)),
            )
        };
        let vims = Segmented {
            label: Some("Keys".into()),
            ..Segmented::new(
                vec![
                    opt(false, "Off", "Text fields type as usual"),
                    opt(
                        true,
                        "Vim",
                        "Vim's normal mode in text fields, Esc to it. j and k move by the line on screen",
                    ),
                ],
                vim,
                Rc::new(|s: &mut AppState, _: &mut Tx, on| choose_vim(s, on)),
            )
        };
        let muted = t().muted;
        // 42.png: labels in a column on the left, the switches flush with the panel's right inset
        let entry = |label: &str, control: El| {
            row()
                .w_full()
                .items_center()
                .gap(16.0)
                .child(text(label).font(ty::SMALL).color(muted).grow(1.0))
                .child(control)
        };
        col()
            .gap(8.0)
            .child(entry("Layout", layout_toggle(layout, on_layout)))
            .child(entry("Width", segmented(widths)))
            .child(entry("Long lines", segmented(wraps)))
            .child(entry("Changes", segmented(modes)))
            .child(entry("Keys", segmented(vims)))
    };
    popover(p, trigger, body)
}

/// The `wrap` pref, `true` or absent; the rows are built again (`version`, R74). At once: animated, the list
/// travelled between the widest line's width and the column's, the diff drawn off its place on the way.
fn choose_wrap(s: &mut AppState, tx: &mut Tx, on: bool) {
    tx.instant();
    s.diff.wrap = on;
    s.diff.version += 1;
    if on {
        prefs().set(keys::WRAP, &true);
    } else {
        prefs().remove(keys::WRAP);
    }
}

/// Old `chooseVim`: app-state `vim_keys`, and the `vim` pref `true` or absent (02 §4.4, §8.3).
fn choose_vim(s: &mut AppState, on: bool) {
    s.vim_keys = on;
    if on {
        prefs().set(keys::VIM, &true);
    } else {
        prefs().remove(keys::VIM);
    }
}

/// R60: Unified | Split, each with its icon; choosing stores the `layout` pref, then tells the host.
pub fn layout_toggle<S: 'static>(layout: Layout, on_layout: Rc<dyn Fn(&mut S, Layout)>) -> El {
    let options = vec![
        opt(Layout::Unified, "Unified", "Old and new lines in one column"),
        opt(Layout::Split, "Split", "Old on the left, new on the right"),
    ];
    segmented(Segmented {
        label: Some("Layout".into()),
        before: Some(|o: &Opt<Layout>| {
            let th = t();
            let name = match o.value {
                Layout::Unified => Icon::Unified,
                Layout::Split => Icon::Split,
            };
            icon(name, 14.0, th.muted).group_color(th.fg)
        }),
        ..Segmented::new(
            options,
            layout,
            Rc::new(move |s: &mut S, _: &mut Tx, l| {
                prefs().set(keys::LAYOUT, &l);
                on_layout(s, l);
            }),
        )
    })
}
