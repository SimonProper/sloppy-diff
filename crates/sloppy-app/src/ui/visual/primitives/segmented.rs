//! owner: D2-WP3 — 20 §7.2: segmented
//! The sliding pill is measured from the last layout (`rune::memo::layout` of the items), so
//! the items need keys of their own: `seg-<hash of the labels>/<i>`. Before the first
//! measurement the active item draws its own `subtle`; the pill then mounts where it is (no
//! entrance) and only slides when it moves.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use rune::memo::layout;
use rune::{El, Key, KeyEvent, Mods, Phase, Spring, TextStyle, Transition, Tx, el, row, text};

use super::button::Size;
use crate::ui::visual::current::t;
use crate::ui::visual::space;
use crate::ui::visual::theme::Radius;
use crate::ui::visual::type_ as ty;

/// One option of a SegmentedControl or PillSelect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opt<T> {
    pub value: T,
    pub label: String,
    pub title: Option<String>,
}

/// 20 §7.2. `size`: Sm | Md | Lg; `text`: Sm | Md.
pub struct Segmented<T, S> {
    pub options: Vec<Opt<T>>,
    pub value: T,
    /// click
    pub on_change: Rc<dyn Fn(&mut S, &mut Tx, T)>,
    /// pointer-down
    pub on_press: Option<Rc<dyn Fn(&mut S, &mut Tx, T)>>,
    pub size: Size,
    pub text: Size,
    /// group a11y name
    pub label: Option<String>,
    pub ghost: bool,
    pub icon_only: bool,
    pub keep_focus: bool,
    pub before: Option<fn(&Opt<T>) -> El>,
    pub after: Option<fn(&Opt<T>) -> El>,
}

impl<T, S> Segmented<T, S> {
    /// Every other prop at its default (Md, Md, no label, not ghost, …).
    pub fn new(options: Vec<Opt<T>>, value: T, on_change: Rc<dyn Fn(&mut S, &mut Tx, T)>) -> Self {
        Segmented {
            options,
            value,
            on_change,
            on_press: None,
            size: Size::Md,
            text: Size::Md,
            label: None,
            ghost: false,
            icon_only: false,
            keep_focus: false,
            before: None,
            after: None,
        }
    }
}

impl<T: Clone + PartialEq + 'static> Segmented<T, crate::AppState> {
    /// The keys of a tab's place switch (the Agents and comparisons row, or a pull request's views):
    /// ⌃⌘L / ⌃⌘H the next and previous option, wrapping, ⌃⌘1–9 the n-th.
    pub fn place_actions(&self) -> Vec<crate::actions::Action> {
        use crate::actions::{Action, go};
        let at = self.options.iter().position(|o| o.value == self.value);
        let to = |i: usize| -> crate::actions::Run {
            let (on, v) = (self.on_change.clone(), self.options[i].value.clone());
            Rc::new(move |s, tx| on(s, tx, v.clone()))
        };
        let mut out = Vec::from(go::pair(
            (go::PLACE_NEXT, go::PLACE_PREVIOUS),
            "place",
            self.options.len(),
            at,
            to,
        ));
        out.extend(self.options.iter().take(9).enumerate().map(|(i, o)| {
            let run = to(i);
            Action::new(
                format!("place.{}", i + 1),
                format!("Go to {}", o.label),
                move |s, tx| {
                    s.shell.pane = crate::ui::shell::sidebar::Pane::Main;
                    run(s, tx)
                },
            )
            .keys(&[&format!("mod+ctrl+{}", i + 1)])
            .when(move |_| at != Some(i))
        }));
        out
    }

    /// Vim-style go-to keys, outside a field: `g` and the first letter of an option's label (`g a` Agents, `g b`
    /// Branch, `g d` Diff); Guide's is `g s`, as `gg` is the top, and To review's `g r`, as `gt` is the next tab.
    pub fn goto_actions(&self) -> Vec<crate::actions::Action> {
        use crate::actions::Action;
        let at = self.options.iter().position(|o| o.value == self.value);
        let letter = |label: &str| match label {
            "Guide" => Some('s'),
            "To review" => Some('r'),
            _ => label
                .chars()
                .next()
                .filter(char::is_ascii_alphabetic)
                .map(|c| c.to_ascii_lowercase()),
        };
        self.options
            .iter()
            .enumerate()
            .filter_map(|(i, o)| {
                let k = letter(&o.label)?;
                let (on, v) = (self.on_change.clone(), o.value.clone());
                let run = move |s: &mut crate::AppState, tx: &mut Tx| {
                    s.shell.pane = crate::ui::shell::sidebar::Pane::Main;
                    on(s, tx, v.clone())
                };
                Some(
                    Action::new(format!("goto.{k}"), format!("Go to {}", o.label), run)
                        .keys(&[&format!("g {k}")])
                        .when(move |_| at != Some(i)),
                )
            })
            .collect()
    }
}

thread_local! {
    /// upstream 14b7c33: where each labelled control's pill last sat, `[window x, width]`
    static LAST_PILL: RefCell<HashMap<String, [f32; 2]>> = RefCell::default();
    /// the window is swapping a route's page in (`remounting`)
    static REMOUNTING: Cell<bool> = const { Cell::new(false) };
}

/// The router, before it builds a page: while a page swaps in (its commits land at once), a labelled control
/// mounted on it draws its pill where the last one sat; once the swap is over it slides to its option.
pub fn remounting(on: bool) {
    REMOUNTING.set(on);
}

/// ≈ 200 ms ease-out (the pill) and the 200 ms colour change: Rune takes only springs per element.
const SLIDE: Spring = Spring::smooth(0.2, 0.0);

pub fn segmented<T: Copy + Eq + 'static, S: 'static>(p: Segmented<T, S>) -> El {
    let t = t();
    // the pill sits a UNIT inside the track all round (38.png: 1–2 px read as touching its border); both are
    // fully round, so the radii nest
    let h = match p.size {
        Size::Xs | Size::Sm => 20.0,
        Size::Md => 24.0,
        Size::Lg => 28.0,
    };
    let pad = space::UNIT;
    let (px, font) = match p.text {
        _ if p.icon_only => (6.0, ty::UI),
        Size::Xs | Size::Sm => (8.0, ty::SMALL),
        Size::Md | Size::Lg => (10.0, ty::UI),
    };
    let medium = TextStyle { weight: 500.0, ..font };
    let id = auto_id(p.label.as_deref(), &p.options);
    let key = |i: usize| format!("{id}/{i}");
    let active = p.options.iter().position(|o| o.value == p.value);
    // the pill: the active item's left edge inside the root's padding box, and its width. A labelled control
    // mounted again on another page starts it where it last sat (upstream 14b7c33), in its own layer under the
    // labels, so it slides from there with the rest of its moves.
    let pill = active
        .and_then(|i| Some((layout(&key(0))?, layout(&key(i))?)))
        .map(|(first, on)| {
            let mut at = [on[0], on[2]];
            if let Some(l) = p.label.as_deref() {
                LAST_PILL.with_borrow_mut(|last| match last.get(l) {
                    Some(sat) if REMOUNTING.get() => at = *sat,
                    _ => drop(last.insert(l.to_owned(), at)),
                });
            }
            (at[0] - first[0] + pad, at[1])
        });
    let r = t.radius(Radius::Full);

    let items = p.options.iter().enumerate().map(|(i, o)| {
        let (v, on) = (o.value, Some(i) == active);
        let color = if on { t.fg } else { t.muted };
        let mut item = row()
            .key(key(i))
            .role("button")
            .focusable(true)
            .checked(on)
            .h(h)
            .px(px)
            .center()
            .gap(6.0)
            .radius(r)
            .hover_group()
            .motion(SLIDE);
        let tip = o.title.clone().or_else(|| p.icon_only.then(|| o.label.clone()));
        if let Some(tip) = tip {
            item = item.help(tip);
        }
        if on && pill.is_none() {
            item = item.fill(t.subtle);
        }
        if let Some(before) = p.before {
            item = item.child(before(o));
        }
        if p.icon_only {
            item = item.label(o.label.clone());
        } else {
            // the invisible medium copy holds the width, so picking never shifts the others
            item = item.child(
                el().equal_columns(1)
                    .child(
                        text(o.label.clone())
                            .font(medium)
                            .opacity(0.0)
                            .grid_cell(0)
                            .a11y_hidden(),
                    )
                    .child(
                        text(o.label.clone())
                            .font(if on { medium } else { font })
                            .color(color)
                            .group_color(t.fg)
                            .grid_cell(0),
                    ),
            );
            if let Some(after) = p.after {
                item = item.child(after(o));
            }
        }
        let (on_change, on_enter) = (p.on_change.clone(), p.on_change.clone());
        item = item
            .on_press_tx(move |s: &mut S, tx: &mut Tx| on_change(s, tx, v))
            // Rune presses a focused button on Space only; Return goes to the default button
            .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                let enter = ev.key == Key::Enter && ev.mods == Mods::default();
                if enter {
                    on_enter(s, tx, v);
                }
                enter
            });
        if p.keep_focus {
            // Rune lets a focusable element take focus on press whatever it preserves, so a
            // keep_focus option leaves the Tab order (the old app's buttons stayed in it)
            item = item.focusable(false).preserve_focus_on_press(true);
        }
        if let Some(on_press) = p.on_press.clone() {
            item = item.on_drag(move |s: &mut S, d: &mut rune::Drag, tx: &mut Tx| {
                if d.phase == Phase::Down {
                    on_press(s, tx, v);
                }
            });
        }
        item
    });

    let mut root = row().role("group").padding(pad).radius(r);
    if !p.ghost {
        root = root.border(1.0, t.line).fill(t.surface);
    }
    if let Some((x, w)) = pill {
        root = root.child(
            el().key(format!("{id}/pill"))
                .absolute(x, pad)
                .size(w, h)
                .radius(r)
                .fill(t.subtle)
                .motion(SLIDE)
                .transition(Transition::none())
                .a11y_hidden(),
        );
    }
    if let Some(l) = p.label {
        root = root.label(l);
    }
    root.children(items.collect::<Vec<_>>())
}

/// A key prefix stable across view runs: the hash of the group label and the option labels.
// ponytail: two identical controls (same label and options) in one window share keys, so one
// pill reads the other's layout. A view can re-run within one commit, so no per-run counter can
// tell them apart; give `Segmented` a key prop if that ever bites.
fn auto_id<T>(label: Option<&str>, options: &[Opt<T>]) -> String {
    let mut h = DefaultHasher::new();
    label.hash(&mut h);
    options.iter().for_each(|o| o.label.hash(&mut h));
    format!("seg-{:x}", h.finish())
}
