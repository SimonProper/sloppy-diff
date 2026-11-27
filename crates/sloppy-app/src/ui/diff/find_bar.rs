//! owner: D3b-WP6 — 31 R50, R53–R59: FindBar

use rune::{Align, El, Key, KeyEvent, LiveRegion, Spring, Transition, Tx, edit_access, el, row, text, text_input};

use super::find;
use super::view_state::{DiffViewState, Lens};
use crate::AppState;
use crate::actions::Action;
use crate::ui::visual::primitives::button::disabled;
use crate::ui::visual::primitives::depth;
use crate::ui::visual::{Depth, Icon, Look, Radius, Size, Variant, button, icon, space, t, ty};

/// The find field's key (02 §4.4: text fields end with `#field`).
pub const FIELD: &str = "find#field";

/// The in-app find bar (31 §7), in the view toolbar's row before View: a round search button that widens into the
/// field while find is open. One pill for both, so it eases between them; its window keys are the page's
/// `find_actions`.
/// GAP(D3b-WP6-2): `s` is new (the frozen signature can't read the state); house style `(s, .., props)`.
pub fn find_bar<S: 'static>(s: &S, state: Lens<S, DiffViewState>) -> El {
    let (get, get_mut) = state;
    let f = &get(s).find;
    let t = t();
    let r = t.radius(Radius::Full);
    let glyph = icon(Icon::Search, 14.0, t.muted);
    // clipped: what it holds open shows only as it widens (laid out at once at the full width)
    let pill = row()
        .key("find")
        .h(PILL)
        .radius(r)
        .border(1.0, t.line)
        .fill(t.control)
        .clip_rounded(r)
        .hover_group()
        .motion(Spring::smooth(0.2, 0.0));
    // the muted border while hovered, as a button's: over its own (`hover_border` sits 1 out, which the clip cuts),
    // last, and inert so a press goes to the field and buttons under it
    let hover = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .radius(r)
        .border(1.0, t.muted)
        .group_opacity(0.0, 1.0)
        .inert()
        .a11y_hidden();
    if !f.open {
        let pill = depth(pill.w(PILL).center(), Depth::Raised)
            .role("button")
            .focusable(true)
            .focus_ring(2.0, 1.0, t.accent)
            .label("Find in the diffs")
            .help("Find in the diffs  ⌘F")
            .on_press_tx(move |s: &mut S, tx: &mut Tx| open(get_mut(s), tx))
            .child(glyph)
            .child(hover);
        return pill;
    }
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
    // squeezed by a narrow toolbar, the field gives way, down to 96 (`MIN`)
    let bar = row()
        .key("find-bar")
        // comes and goes at once, as the old `{#if}` did (no fade); the pill eases around it
        .transition(Transition::none())
        .w_full()
        .h_full()
        .center_y()
        .gap(2.0)
        // the buttons a UNIT inside the border all round, as a segmented control's items
        .pr(space::UNIT)
        .child(el().w(PILL).h_full().center().child(glyph))
        .child(
            text_input(&f.edit, ty::ROW)
                .single_line()
                .key(FIELD)
                .label("Find in the diffs")
                .placeholder("Find in the diffs", t.faint)
                .color(t.fg)
                .grow(1.0)
                .min_w(96.0)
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
                .min_w(56.0)
                .align(Align::End)
                .mr(2.0)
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
    depth(pill.w(OPEN).shrink().min_w(MIN), Depth::Raised)
        .child(bar)
        .child(hover)
}

/// The pill's height, and its width closed: the view toolbar's buttons' (Lg) and its segmented control's track,
/// the 24 pt buttons a UNIT inside.
const PILL: f32 = 24.0 + 2.0 * space::UNIT;
/// Its width open: the glyph, a 190 pt field, the count and three buttons.
const OPEN: f32 = 360.0;
/// Its narrowest open: the field at 96 (glyph 32, count 56 + 2, buttons 3 × 24, gaps 5 × 2, end 4).
const MIN: f32 = 272.0;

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
/// (or Ctrl) step while the bar is open. Vim's `/`, `n` and `N` do the same outside a field.
pub fn find_actions() -> [Action; 3] {
    let open_bar = |s: &AppState| s.diff.find.open;
    [
        Action::new("find.open", "Find in the diffs", |s, tx| open(&mut s.diff, tx))
            .keys(&["mod+f", "ctrl+f", "/"])
            .when(|s| !s.diff.find.edit.focused),
        Action::new("find.next", "Next match", |s, tx| find::step(&mut s.diff, 1, tx))
            .keys(&["mod+g", "ctrl+g", "n"])
            .when(open_bar),
        Action::new("find.previous", "Previous match", |s, tx| {
            find::step(&mut s.diff, -1, tx)
        })
        .keys(&["mod+shift+g", "ctrl+shift+g", "shift+n"])
        .when(open_bar),
    ]
}
