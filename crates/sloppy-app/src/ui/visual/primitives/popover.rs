//! owner: D2-WP3 — 20 §7.4 D2-R35–R38: popover
//! Placement (D2-R36) is computed by hand from layout reads (SP-POP: `El::anchored` flips where
//! D2-R36 clamps): the trigger's window rect (`window_layout`, so it follows scrolling, plus
//! the `stuck()` clamp inside an [`PopoverStack::in_sticky`] band), the body's size
//! (`layout_size`) and the window's (`layout_size("root")`, D1's root key). The body is
//! `.absolute(x, y).instant_changes()`, see-through until measured.
//!
//! The body is drawn in the root's overlay layer: the window root appends
//! [`PopoverStack::layer`] as its last children, so a body escapes its trigger's clips, and
//! raised (`.raise()`, after every raised page layer in tree order) it paints and takes input
//! above everything and stays usable above a modal. Until a root has mounted the layer the body
//! is drawn beside its trigger instead (`.raise()`), still clipped by its ancestors.
//!
//! [`PopoverStack`] is rebuilt from the view: each `popover()` call records itself while open
//! and forgets itself (and the popovers opened inside it) while closed, so the stack follows
//! the state when `open` changes from outside.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use rune::memo::{layout, layout_size, window_layout};
use rune::{El, Transition, Tx, el};

use super::depth;
use crate::ui::visual::current::t;
use crate::ui::visual::theme::{Depth, Radius};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PopoverAlign {
    #[default]
    Start,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PopoverSide {
    #[default]
    Bottom,
    Left,
    /// over the trigger, under it when there's no room above (a field's menu, its row under the text)
    Top,
}

/// 20 §7.4. `panel` is the body's container (e.g. `popover_panel().w(160.0)`); the body goes inside it.
pub struct PopoverProps<S> {
    pub key: String,
    pub open: bool,
    pub set_open: Rc<dyn Fn(&mut S, &mut Tx, bool)>,
    pub align: PopoverAlign,
    /// 8
    pub offset: f32,
    pub side: PopoverSide,
    pub panel: El,
    /// a trigger drawn elsewhere, found by this key (a ReviewCard's bubble, in a virtual row that doesn't build
    /// again to place a body): the popover builds no trigger of its own and places its body against that one
    pub anchor: Option<String>,
    /// the body as wide as its trigger (a field's menu, as wide as the box around the field)
    pub match_width: bool,
    /// for a popover that opens from a field and leaves it focused (its `@` menu): the page under the body isn't
    /// made inert while the pointer's on it ([`covers_hover`]), as inert drops the focus inside it. What's under
    /// it may light on hover through it
    pub keeps_focus: bool,
}

impl<S> PopoverProps<S> {
    /// align Start, offset 8, side Bottom, panel `popover_panel()`.
    pub fn new(key: impl Into<String>, open: bool, set_open: Rc<dyn Fn(&mut S, &mut Tx, bool)>) -> Self {
        PopoverProps {
            key: key.into(),
            open,
            set_open,
            align: PopoverAlign::Start,
            offset: 8.0,
            side: PopoverSide::Bottom,
            panel: popover_panel(),
            anchor: None,
            match_width: false,
            keeps_focus: false,
        }
    }
}

/// What the caller spreads onto its trigger button. `popover` keys the trigger `id` itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerProps {
    pub id: String,
    pub expanded: bool,
}

/// Window margin of D2-R36.
const MARGIN: f32 = 8.0;

/// D2-R36: the body's window `(left, top)` for trigger `btn` = `[x, y, w, h]`, body `size`
/// and window `win` (both `(w, h)`).
pub fn place(
    btn: [f32; 4],
    size: (f32, f32),
    win: (f32, f32),
    side: PopoverSide,
    align: PopoverAlign,
    offset: f32,
) -> (f32, f32) {
    let (left, top, right, bottom) = (btn[0], btn[1], btn[0] + btn[2], btn[1] + btn[3]);
    let (w, h) = size;
    let m = MARGIN;
    match side {
        PopoverSide::Left => (m.max(left - offset - w), m.max(top.min(win.1 - h - m))),
        PopoverSide::Bottom | PopoverSide::Top => {
            let (below, above) = (bottom + offset, top - offset - h);
            let y = match side {
                PopoverSide::Bottom if below + h > win.1 - m && above > m => above,
                PopoverSide::Top if above < m && below + h <= win.1 - m => below,
                PopoverSide::Top => m.max(above),
                _ => below,
            };
            let x = if align == PopoverAlign::End { right - w } else { left };
            (m.max(x.min(win.0 - w - m)), y)
        }
    }
}

/// `window_layout` ignores sticky shifts: clamp a rect held by `sticky_top(top)` /
/// `sticky_left(left)` inside the scroller whose unscrolled rect is `port` (SP-POP).
pub fn stuck(mut m: [f32; 4], port: [f32; 4], top: Option<f32>, left: Option<f32>) -> [f32; 4] {
    if let Some(t) = top {
        m[1] = m[1].max(port[1] + t);
    }
    if let Some(l) = left {
        m[0] = m[0].max(port[0] + l);
    }
    m
}

pub fn popover<S: 'static>(
    p: PopoverProps<S>,
    trigger: impl FnOnce(TriggerProps) -> El,
    body: impl FnOnce() -> El,
) -> El {
    let (open, set_open) = (p.open, p.set_open);
    let trigger_id = p.anchor.clone().unwrap_or_else(|| format!("{}/trigger", p.key));
    let ancestors = BUILDING.with(|b| b.borrow().clone());
    let parent = ancestors.last().cloned();
    let toggle = set_open.clone();
    let trigger = trigger(TriggerProps {
        id: trigger_id.clone(),
        expanded: open,
    })
    .key(trigger_id.clone())
    .expanded(open)
    .on_press_tx(move |s: &mut S, tx: &mut Tx| {
        if !open {
            // opening closes every open popover that is not an ancestor
            PopoverStack::close_where(s, tx, |o| !ancestors.contains(&o.key));
        }
        toggle(s, tx, !open)
    });
    let root = match p.anchor {
        Some(_) => el().key(p.key.clone()),
        None => el().key(p.key.clone()).child(trigger),
    };
    if !open {
        forget(&p.key);
        return root;
    }

    BUILDING.with(|b| b.borrow_mut().push(p.key.clone()));
    let content = body();
    BUILDING.with(|b| b.borrow_mut().pop());

    let body_key = format!("{}/body", p.key);
    let sticky = STICKY.with(|s| s.borrow().last().cloned());
    let btn = window_layout(&trigger_id).map(|m| {
        match sticky.and_then(|(port, top, left)| Some((layout(&port)?, top, left))) {
            Some((port, top, left)) => stuck(m, port, top, left),
            None => m,
        }
    });
    let win = layout_size("root").map_or((f32::INFINITY, f32::INFINITY), |s| (s[0], s[1]));
    let size = layout_size(&body_key);
    let at = btn
        .zip(size)
        .map(|(m, s)| place(m, (s[0], s[1]), win, p.side, p.align, p.offset));
    let body_rect = at.zip(size).map_or([0.0; 4], |((x, y), s)| [x, y, s[0], s[1]]);
    record(Open {
        key: p.key.clone(),
        parent,
        trigger: btn.unwrap_or([0.0; 4]),
        body: body_rect,
        set_open: Rc::new(set_open),
    });

    let (x, y) = at.unwrap_or_default();
    let panel = match btn.filter(|_| p.match_width) {
        Some(b) => p.panel.w(b[2]),
        None => p.panel,
    };
    let panel = match p.keeps_focus {
        true => panel,
        false => covers_hover::<S>(panel, &body_key),
    };
    let panel = panel
        .key(body_key)
        .role("dialog")
        .focus_return(trigger_id.clone())
        .instant_changes()
        // opens and closes at once, as the old popover did
        .transition(Transition::none())
        .child(content);
    // unplaced: see-through on its first frame, its children can still take focus
    let panel = if at.is_some() { panel } else { panel.opacity(0.0) };
    if LAYER_MOUNTED.get() {
        let panel = panel.absolute(x, y).raise();
        LAYER.with(|l| {
            let mut l = l.borrow_mut();
            match l.iter_mut().find(|e| e.0 == p.key) {
                Some(e) => (e.1, e.2) = (trigger_id, panel),
                None => l.push((p.key.clone(), trigger_id, panel)),
            }
        });
        root
    } else {
        let o = window_layout(&p.key).unwrap_or([0.0; 4]);
        root.child(panel.absolute(x - o[0], y - o[1]).raise())
    }
}

/// The standard panel look (D2-R38): radius 2xl, 1 px `line`, bg `surface`, shadow `float`.
/// The caller adds padding: 4 for menus, 12 for forms.
pub fn popover_panel() -> El {
    let t = t();
    depth(
        el().radius(t.radius(Radius::Xxl)).border(1.0, t.line).fill(t.surface),
        Depth::Float,
    )
}

/// One open popover, as its last view run placed it (window px).
struct Open {
    key: String,
    parent: Option<String>,
    trigger: [f32; 4],
    body: [f32; 4],
    /// `Rc<dyn Fn(&mut S, &mut Tx, bool)>` for the window's `S`
    set_open: Rc<dyn Any>,
}

thread_local! {
    /// Open popovers, outermost first.
    static STACK: RefCell<Vec<Open>> = const { RefCell::new(Vec::new()) };
    /// The popovers whose bodies are being built, outermost first.
    static BUILDING: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// The open bodies for the root's overlay layer, by popover key (with its trigger's), outermost first. Kept
    /// across view runs, so a popover inside a reused `memo` keeps its body.
    static LAYER: RefCell<Vec<(String, String, El)>> = const { RefCell::new(Vec::new()) };
    static LAYER_MOUNTED: Cell<bool> = const { Cell::new(false) };
    /// `in_sticky` scopes: (scroller key, sticky top, sticky left).
    static STICKY: RefCell<Vec<(String, Option<f32>, Option<f32>)>> = const { RefCell::new(Vec::new()) };
}

fn record(o: Open) {
    STACK.with(|s| {
        let mut s = s.borrow_mut();
        match s.iter_mut().find(|e| e.key == o.key) {
            Some(e) => *e = o,
            None => s.push(o),
        }
    });
}

/// Drops `key` and every popover opened inside it.
fn forget(key: &str) {
    STACK.with(|s| {
        let mut s = s.borrow_mut();
        let mut gone = vec![key.to_owned()];
        // outermost first, so one pass catches every descendant
        s.retain(|e| {
            let drop = e.key == key || e.parent.as_ref().is_some_and(|p| gone.contains(p));
            if drop {
                gone.push(e.key.clone());
            }
            !drop
        });
        LAYER.with(|l| l.borrow_mut().retain(|e| !gone.contains(&e.0)));
    });
}

fn contains(r: [f32; 4], x: f32, y: f32) -> bool {
    x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
}

thread_local! {
    /// The raised layers the pointer is on (their keys), from their `on_hover_change`.
    static OVER: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// `el` keyed `key`, a raised layer that isn't a Rune modal (a popover's body, the ReviewCard): while the pointer
/// is on it, [`pointer_over`] says so, for what's drawn under it to turn `inert`. Rune lights the hover of every
/// element under the pointer, covered or not (GAP(ui-round-hover)); inert ones it leaves alone.
pub fn covers_hover<S: 'static>(el: El, key: &str) -> El {
    let k = key.to_owned();
    el.on_hover_change(move |_: &mut S, on: bool, _: &mut Tx| {
        OVER.with_borrow_mut(|o| {
            o.retain(|x| *x != k);
            if on {
                o.push(k.clone());
            }
        })
    })
}

/// Whether the pointer is on a layer keyed as `pick` says that's still laid out (one closed under the pointer
/// never reports leaving).
pub fn pointer_over(pick: impl Fn(&str) -> bool) -> bool {
    OVER.with_borrow_mut(|o| {
        o.retain(|k| layout(k).is_some());
        o.iter().any(|k| pick(k))
    })
}

/// The process-wide stack of open popovers (D2-R37). D1 routes Escape and pointer-down here first.
pub struct PopoverStack;

impl PopoverStack {
    /// Escape: closes the topmost open popover. True when one closed (the key is consumed).
    pub fn escape<S: 'static>(s: &mut S, tx: &mut Tx) -> bool {
        let top = STACK.with(|st| st.borrow().last().map(|o| o.key.clone()));
        match top {
            Some(top) => Self::close_where(s, tx, |o| o.key == top) > 0,
            None => false,
        }
    }

    /// Pointer-down at window point (x, y): light dismiss. Never swallows the event.
    /// The deepest popover whose body or trigger holds the point stays with its ancestors;
    /// every popover above it closes (all of them when none holds the point).
    pub fn pointer_down<S: 'static>(s: &mut S, tx: &mut Tx, x: f32, y: f32) {
        let keep = STACK.with(|st| {
            let st = st.borrow();
            st.iter()
                .rposition(|o| contains(o.body, x, y) || contains(o.trigger, x, y))
                .map_or(0, |i| i + 1)
        });
        let above: Vec<String> = STACK.with(|st| st.borrow()[keep..].iter().map(|o| o.key.clone()).collect());
        Self::close_where(s, tx, |o| above.contains(&o.key));
    }

    /// Whether an open popover's trigger lies inside `region` ([x, y, w, h] in window px), e.g. the title bar.
    pub fn any_open_in(region: [f32; 4]) -> bool {
        STACK.with(|st| {
            st.borrow().iter().any(|o| {
                contains(
                    region,
                    o.trigger[0] + o.trigger[2] / 2.0,
                    o.trigger[1] + o.trigger[3] / 2.0,
                )
            })
        })
    }

    /// Whether any popover is open.
    pub fn is_open() -> bool {
        STACK.with(|st| !st.borrow().is_empty())
    }

    /// The bodies of the open popovers, for the window root to append as its **last** children
    /// (after any modal, so they stay usable above it). Mounting it once switches every later
    /// popover body into this layer. The root must sit at the window's origin, unpadded, so
    /// `.absolute(x, y)` is window px.
    ///
    /// Only bodies whose trigger this window laid out are returned: the stack is per thread,
    /// shared by every window.
    // ponytail: windows are told apart by trigger keys; two windows with the same popover key
    // open at once would share a body. Tag entries with a window id if that ever happens.
    pub fn layer() -> Vec<El> {
        LAYER_MOUNTED.set(true);
        LAYER.with(|l| {
            l.borrow()
                .iter()
                .filter(|(_, trigger, _)| layout(trigger).is_some())
                .map(|(_, _, body)| body.clone())
                .collect()
        })
    }

    /// Builds `f` with the popover triggers inside it held by `sticky_top(top)` /
    /// `sticky_left(left)` inside the scroller keyed `scroller`: their bodies follow the stuck
    /// trigger rather than its scrolled-away place (SP-POP `stuck()`).
    pub fn in_sticky<R>(scroller: &str, top: Option<f32>, left: Option<f32>, f: impl FnOnce() -> R) -> R {
        STICKY.with(|s| s.borrow_mut().push((scroller.to_owned(), top, left)));
        let r = f();
        STICKY.with(|s| s.borrow_mut().pop());
        r
    }

    /// Closes (calls `set_open(false)` on, and forgets) every open popover `pick` chooses that
    /// belongs to this state type. Returns how many closed.
    fn close_where<S: 'static>(s: &mut S, tx: &mut Tx, pick: impl Fn(&Open) -> bool) -> usize {
        let doomed: Vec<(String, Rc<dyn Any>)> = STACK.with(|st| {
            st.borrow()
                .iter()
                .filter(|o| pick(o) && o.set_open.is::<Rc<dyn Fn(&mut S, &mut Tx, bool)>>())
                .map(|o| (o.key.clone(), o.set_open.clone()))
                .collect()
        });
        // innermost first, so a parent's close never runs before its child's
        for (key, f) in doomed.iter().rev() {
            forget(key);
            if let Some(f) = f.downcast_ref::<Rc<dyn Fn(&mut S, &mut Tx, bool)>>() {
                f(s, tx, false);
            }
        }
        doomed.len()
    }
}
