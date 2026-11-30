//! owner: D2-WP3 — 20 §7.3: pill_select
//! A native select drawn as a pill: pressing it (or Alt+↓) opens `tx.popup_menu` with one item
//! per option, the current one checked. The menu is anchored to a pinned child keyed
//! `pill-<hash>/anchor`, so the caller's own `.key()` stays free.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use rune::{El, Key, KeyEvent, PopupMenu, Tx, el, row, text};

use super::button::hover_border;
pub use super::segmented::Opt;
use crate::ui::visual::current::t;
use crate::ui::visual::icons::{Icon, icon};
use crate::ui::visual::theme::Radius;
use crate::ui::visual::type_ as ty;

/// 20 §7.3. `label` is the a11y name and tooltip.
pub struct PillSelect<T, S> {
    pub options: Vec<Opt<T>>,
    pub value: T,
    pub on_change: Rc<dyn Fn(&mut S, &mut Tx, T)>,
    pub label: String,
    pub disabled: bool,
}

pub fn pill_select<T: Clone + Eq + 'static, S: 'static>(p: PillSelect<T, S>) -> El {
    let t = t();
    let current = p.options.iter().position(|o| o.value == p.value);
    let shown = current.map(|i| p.options[i].label.clone()).unwrap_or_default();
    let tip = match current.and_then(|i| p.options[i].title.as_deref()) {
        Some(title) => format!("{}: {title}", p.label),
        None => p.label.clone(),
    };
    let mut h = DefaultHasher::new();
    p.label.hash(&mut h);
    p.options.iter().for_each(|o| o.label.hash(&mut h));
    let anchor = format!("pill-{:x}/anchor", h.finish());
    let r = t.radius(Radius::Full);

    let pill = row()
        .role("button")
        .label(p.label.clone())
        .help(tip)
        .h(24.0)
        .max_w(160.0)
        .items_center()
        .pl(10.0)
        .pr(24.0)
        .radius(r)
        .border(1.0, t.line)
        .fill(t.control)
        .child(
            el().key(anchor.clone())
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .a11y_hidden(),
        )
        .child(text(shown).font(ty::SMALL).color(t.muted).group_color(t.fg).truncate())
        // a square slot as tall as the pill, so the chevron sits as far from its right as from its top and bottom
        // at whatever height a caller gives the pill (its `pr` is that height)
        .child(
            el().pin(None, Some(0.0), Some(0.0), Some(0.0))
                .aspect_ratio(1.0)
                .center()
                .a11y_hidden()
                .child(icon(Icon::ChevronDown, 12.0, t.muted)),
        );
    if p.disabled {
        return pill.disabled(true).opacity(0.5);
    }

    let menu: Rc<dyn Fn(&mut Tx)> = {
        let options = Rc::new(p.options);
        let on_change = p.on_change;
        Rc::new(move |tx: &mut Tx| {
            let items = options
                .iter()
                .enumerate()
                .map(|(i, o)| (i.to_string(), o.label.clone()));
            let selected = current.map(|i| i.to_string()).unwrap_or_default();
            let (options, on_change) = (options.clone(), on_change.clone());
            tx.popup_menu(
                PopupMenu::picker(items, &selected),
                anchor.as_str(),
                move |s: &mut S, picked: Option<&str>, tx: &mut Tx| {
                    if let Some(o) = picked
                        .and_then(|id| id.parse::<usize>().ok())
                        .and_then(|i| options.get(i))
                    {
                        on_change(s, tx, o.value.clone());
                    }
                },
            );
        })
    };
    // POST-V1(PV6): off macOS/Windows popup_menu answers None at once; draw a menu of our own in a `popover()` there (no kit Menu: 20 §10).
    let on_key = menu.clone();
    pill.focusable(true)
        .hover_group()
        .child(hover_border(r, t.muted))
        .focus_ring(1.0, -1.0, t.accent)
        .on_press_tx(move |_: &mut S, tx: &mut Tx| menu(tx))
        .on_key(move |_: &mut S, ev: &KeyEvent, tx: &mut Tx| {
            let open = ev.key == Key::Down && ev.mods.alt;
            if open {
                on_key(tx);
            }
            open
        })
}
