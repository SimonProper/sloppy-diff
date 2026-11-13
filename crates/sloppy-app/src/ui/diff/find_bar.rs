//! owner: D3b-WP6 — 31 R50, R53–R59: FindBar

use rune::{Align, El, Key, KeyEvent, LiveRegion, Tx, edit_access, el, row, text, text_input};

use super::find;
use super::view_state::{DiffViewState, Lens};
use crate::AppState;
use crate::actions::Action;
use crate::ui::visual::primitives::button::disabled;
use crate::ui::visual::primitives::depth;
use crate::ui::visual::{Depth, Icon, Look, Radius, Size, Variant, button, t, ty};

/// The find field's key (02 §4.4: text fields end with `#field`).
pub const FIELD: &str = "find#field";

/// The in-app find bar (31 §7), drawn while find is open; its window keys are the page's `find_actions`.
/// The slot (keyed `find`) is pinned to the right edge of its parent, 8 px below the 44 px view toolbar the host
/// puts it in (out of flow, so the host adds it to the toolbar's page column).
/// GAP(D3b-WP6-2): `s` is new (the frozen signature can't read the state); house style `(s, .., props)`.
pub fn find_bar<S: 'static>(s: &S, state: Lens<S, DiffViewState>) -> El {
    let (get, get_mut) = state;
    let f = &get(s).find;
    // the bar comes and goes at once, as the old `{#if}` did (no exit fade)
    let slot = el()
        .key("find")
        .instant_changes()
        .pin(None, Some(52.0), Some(0.0), None);
    if !f.open {
        return slot;
    }
    let t = t();
    let n = f.matches.len();
    // R59
    let count = match (f.query.is_empty(), n) {
        (true, _) => String::new(),
        (false, 0) => "No results".to_owned(),
        (false, n) => format!("{} of {n}", f.at.map_or(0, |a| a + 1)),
    };
    let look = Look {
        variant: Variant::Ghost,
        size: Size::Sm,
        icon: true,
        pressed: false,
    };
    let nav = |key: &str, label: &str, tip: &str, glyph: Icon, by: isize| {
        let b = button(look)
            .key(key)
            .label(label)
            .help(tip)
            .on_press_tx(move |s: &mut S, tx: &mut Tx| find::step(get_mut(s), by, tx))
            .child(look.icon(glyph, 14.0));
        disabled(b, n == 0)
    };
    let bar = depth(
        row()
            .key("find-bar")
            .h(36.0)
            .center_y()
            .gap(2.0)
            .pl(14.0)
            .pr(4.0)
            .radius(t.radius(Radius::Full))
            .border(1.0, t.line)
            .fill(t.surface),
        Depth::Float,
    )
    .child(
        text_input(&f.edit, ty::ROW)
            .single_line()
            .key(FIELD)
            .label("Find in the diffs")
            .placeholder("Find in the diffs", t.faint)
            .color(t.fg)
            .w(208.0)
            .on_edit(edit_access(move |s: &mut S| &mut get_mut(s).find.edit))
            .on_input_change(move |s: &mut S, tx: &mut Tx| {
                let st = get_mut(s);
                if st.find.edit.text != st.find.query {
                    st.find.query = st.find.edit.text.clone();
                    find::refresh(st, tx);
                }
            })
            .on_input_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| field_key(get_mut(s), ev, tx)),
    )
    .child(
        text(count)
            .key("find/count")
            .font(ty::META.features(ty::TNUM))
            .color(t.faint)
            .min_w(64.0)
            .align(Align::End)
            .mr(4.0)
            .live_region(LiveRegion::Polite),
    )
    .child(nav(
        "find/prev",
        "Previous match",
        "Previous match  ⇧↵",
        Icon::ChevronUp,
        -1,
    ))
    .child(nav("find/next", "Next match", "Next match  ↵", Icon::ChevronDown, 1))
    .child(
        button(look)
            .key("find/close")
            .label("Close")
            .help("Close  esc")
            .on_press(move |s: &mut S| find::close(get_mut(s)))
            .child(look.icon(Icon::Close, 14.0)),
    );
    slot.child(bar)
}

/// R58 in the field: ↵ / ⇧↵ step, Esc closes (consumed, so nothing else on the page closes for it).
fn field_key(st: &mut DiffViewState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if st.find.edit.preedit.is_some() {
        return false;
    }
    match ev.key {
        Key::Enter => find::step(st, if ev.mods.shift { -1 } else { 1 }, tx),
        Key::Escape => {
            find::close(st);
            st.find.edit.focused = false;
        }
        _ => return false,
    }
    true
}

/// R58 ⌘F / Ctrl+F: the bar opens, its field focused with the query selected.
pub fn open(st: &mut DiffViewState, tx: &mut Tx) {
    let edit = &mut st.find.edit;
    edit.focused = true;
    edit.set_selection(0, edit.text.len());
    if !st.find.open {
        st.find.open = true;
        find::refresh(st, tx);
    }
}

/// R58's window keys on the page: ⌘F or Ctrl+F opens (a second one in the field is the platform's, U6); ⌘G / ⇧⌘G
/// (or Ctrl) step while the bar is open.
pub fn find_actions() -> [Action; 3] {
    let open_bar = |s: &AppState| s.diff.find.open;
    [
        Action::new("find.open", "Find in the diffs", |s, tx| open(&mut s.diff, tx))
            .keys(&["mod+f", "ctrl+f"])
            .when(|s| !s.diff.find.edit.focused),
        Action::new("find.next", "Next match", |s, tx| find::step(&mut s.diff, 1, tx))
            .keys(&["mod+g", "ctrl+g"])
            .when(open_bar),
        Action::new("find.previous", "Previous match", |s, tx| {
            find::step(&mut s.diff, -1, tx)
        })
        .keys(&["mod+shift+g", "ctrl+shift+g"])
        .when(open_bar),
    ]
}
