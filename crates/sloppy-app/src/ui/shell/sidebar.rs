//! owner: D1-WP6 — 10 §6.12 R111–R118, §7.5, §7.7: SidebarLayout, diff_width

use std::rc::Rc;
use std::time::Duration;

use rune::time::Instant;
use rune::{El, Live, Phase, Spring, SpringPair, Transition, Tx, col, el, row, text};
use sloppy_core::prefs::keys;
use sloppy_core::types::{HEADER, Layout, Width};

use super::resize::{Bind, Orientation, ResizeProps, handle, store, stored_size};
use crate::AppState;
use crate::actions::Action;
use crate::ui::diff::{Cap, page_column};
use crate::ui::visual::motion::{RAIL_CLOSE, RAIL_OPEN};
use crate::ui::visual::space::{self, EDGE};
use crate::ui::visual::{Depth, Icon, Look, Radius, Size, Variant, alpha, button, t, ty};

pub const PANEL_KEY: &str = "chat-panel-width";
pub const PANEL_DEFAULT: f32 = 440.0;

const MIN: f32 = 200.0;
const PANEL_MIN: f32 = 360.0;
/// A column's card leaves the window's `EDGE` on its outer side and `GAP - EDGE` on its inner one, where the
/// main column's `EDGE` pad makes up the `GAP` between panels.
const INSET: f32 = space::GAP;
const RAIL_CARD: f32 = 40.0;
const RAIL: f32 = RAIL_CARD + INSET;
/// The rail toggle, a `Size::Sm` icon button, `(RAIL_CARD - TOGGLE) / 2` = 8 from the rail's edges (37.png).
const TOGGLE: f32 = 24.0;
const PROBE: usize = 100;
/// D1-R118: FileDiff's chrome around the code (D3b-R22 + the card border), and the page column's caps
/// (`Cap::Narrow` / `Cap::Wide`). Change them with D3b.
const CHROME_UNIFIED: f32 = 96.0 + 12.0 + 32.0 + 14.0 + 2.0;
const CHROME_SPLIT: f32 = 2.0 * (48.0 + 12.0 + 16.0 + 14.0) + 2.0;
const COLUMN_UNIFIED: f32 = 960.0;
const COLUMN_SPLIT: f32 = 1920.0;
/// D1-R114: how long docking or folding floats the sidebar while its width eases.
const MOVING: Duration = Duration::from_millis(220);

/// One SidebarLayout's state, kept in `Shell.sidebars` by `size_key`.
pub struct SidebarState {
    pub(crate) docked: bool,
    pub(crate) folded: bool,
    pub(crate) opened: bool,
    pub(crate) moving_until: Option<Instant>,
    pub(crate) tip: Option<Tip>,
    pub(crate) tip_hidden_at: Option<Instant>,
    pub(crate) stored: Option<f32>,
    dragging: bool,
    panel_dragging: bool,
    /// the last laid-out `aside && rail`
    rail: bool,
    middle: Option<(f32, (bool, bool, bool))>,
    /// the FLIP offset (D1-R117); bound from the first build, so the first pulse already has a binding to move
    flip: Live<[f32; 2]>,
}

/// The rail tooltip (D1-R116): its text, the hovered item's element key, and when it shows.
pub(crate) struct Tip {
    pub(crate) text: String,
    pub(crate) item: String,
    pub(crate) at: Instant,
}

impl SidebarState {
    fn load(size_key: &str) -> SidebarState {
        let on = |key: &str| store().get_str(key).as_deref() == Some("true");
        SidebarState {
            docked: on(keys::SIDEBAR_DOCKED),
            folded: on(keys::SIDEBAR_FOLDED),
            stored: stored_size(size_key),
            opened: false,
            moving_until: None,
            tip: None,
            tip_hidden_at: None,
            dragging: false,
            panel_dragging: false,
            rail: false,
            middle: None,
            flip: Live::new([0.0, 0.0]),
        }
    }
}

fn state<'a>(s: &'a mut AppState, size_key: &str) -> &'a mut SidebarState {
    s.shell
        .sidebars
        .entry(size_key.to_owned())
        .or_insert_with(|| SidebarState::load(size_key))
}

/// SidebarLayout's props (§6.12); `new` gives the table's defaults.
pub struct SidebarProps {
    pub sticky_top: f32,
    pub panel_top: f32,
    pub toolbar: Option<El>,
    pub layout: Layout,
    pub chars: u32,
    pub aside: Option<El>,
    /// the aside header's left end, before Fold / Keep open; not while folded into the rail
    pub header: Option<El>,
    /// the old `asideClass="overflow-y-auto"` (GuideView)
    pub aside_scrolls: bool,
    pub size_key: String,
    pub default_width: f32,
    pub rail: Option<El>,
    pub children: El,
    pub panel: Option<El>,
    /// bound `panel_width`: the value now, and where a drag writes it
    pub panel_width: Option<f32>,
    pub bind_panel_width: Option<fn(&mut AppState) -> &mut Option<f32>>,
    pub panel_key: String,
    pub on_panel_close: Option<Rc<dyn Fn(&mut AppState, &mut Tx)>>,
    /// The children land at once, so they slide to where a column that comes or goes puts them (D1-R117). Off
    /// for children that spring to their new place themselves: both at once is a jump the wrong way first.
    pub slide: bool,
}

impl SidebarProps {
    pub fn new(layout: Layout, children: El) -> SidebarProps {
        SidebarProps {
            sticky_top: HEADER,
            panel_top: HEADER,
            toolbar: None,
            layout,
            chars: 100,
            aside: None,
            header: None,
            aside_scrolls: false,
            size_key: "sidebar-width".into(),
            default_width: 272.0,
            rail: None,
            children,
            panel: None,
            panel_width: None,
            bind_panel_width: None,
            panel_key: PANEL_KEY.into(),
            on_panel_close: None,
            slide: true,
        }
    }
}

/// D1-R118, R118a: the page column's cap. `toolbar` is the view toolbar's nav, which is never `Narrow`.
pub fn column_cap(layout: Layout, width: Width, toolbar: bool) -> Cap {
    match (width, layout) {
        (Width::Full, _) => Cap::Full,
        (_, Layout::Unified) if !toolbar => Cap::Narrow,
        _ => Cap::Wide,
    }
}

/// The SidebarLayout's root key, and the prefix of its parts' (`sidebar/aside`, `sidebar/middle`, ...).
pub const ROOT: &str = "sidebar";

/// The aside's scrolling content, keyed by the view: another view's list starts at its own top.
pub fn content_key(size_key: &str) -> String {
    format!("{ROOT}/{size_key}/content")
}

/// D1-R118: `(margin_left, width)` of D3b's page column in the SidebarLayout's middle column, for what its
/// children build (FileDiff rows, the CommitCard, the overlay header, the toolbar).
/// Reads the columns' laid-out widths, so call it while the view builds.
pub fn middle_column(cap: Cap) -> (f32, f32) {
    let w = |part: &str| rune::memo::layout_size(&format!("{ROOT}/{part}")).map_or(0.0, |r| r[0]);
    // avail: the middle column less its EDGE side padding
    page_column(w("middle") - 2.0 * EDGE, w("column"), w("right"), cap)
}

/// D1-R111: `min(char_px * chars * (split ? 2 : 1) + CHROME, COLUMN)`.
pub fn diff_width(layout: Layout, chars: u32, char_px: f32) -> f32 {
    let (sides, chrome, column) = match layout {
        Layout::Unified => (1.0, CHROME_UNIFIED, COLUMN_UNIFIED),
        Layout::Split => (2.0, CHROME_SPLIT, COLUMN_SPLIT),
    };
    (char_px * chars as f32 * sides + chrome).min(column)
}

/// The width of a mono 12.5 px `0`, measured over PROBE of them (D1-R111); 7.5 when it measures nothing.
pub(crate) fn char_px() -> f32 {
    let w = rune::text::advance(&"0".repeat(PROBE), ty::CODE) / PROBE as f32;
    if w > 0.0 { w } else { 7.5 }
}

/// D1-R111 inputs.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GeoIn {
    pub total: f32,
    pub char_px: f32,
    pub layout: Layout,
    pub chars: u32,
    pub aside: bool,
    pub panel: bool,
    pub panel_width: Option<f32>,
    pub stored: Option<f32>,
    pub default_width: f32,
    pub docked: bool,
    pub folded: bool,
    pub opened: bool,
}

/// D1-R111 geometry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Geo {
    pub crowded: bool,
    pub keep_open: bool,
    pub panel_max: f32,
    pub panel_size: f32,
    pub right: f32,
    pub room: f32,
    pub narrow: bool,
    pub max: f32,
    pub width: f32,
    pub rail: bool,
    pub expanded: f32,
    pub open: bool,
    pub collapsed: bool,
    pub left: f32,
}

pub(crate) fn geometry(i: &GeoIn) -> Geo {
    let diff_min = diff_width(i.layout, i.chars, i.char_px) + 16.0;
    let crowded = i.total > 0.0 && i.total - diff_min - PANEL_MIN < MIN;
    let keep_open = i.docked && !(i.panel && crowded);
    let beside = if !i.aside {
        0.0
    } else if keep_open {
        MIN
    } else {
        RAIL
    };
    let panel_max = PANEL_MIN.max(i.total - diff_min - beside);
    let panel_size = i.panel_width.unwrap_or(PANEL_DEFAULT).max(PANEL_MIN).min(panel_max);
    let right = if i.panel { panel_size } else { 0.0 };
    let room = i.total - right;
    let narrow = i.total > 0.0 && room - diff_min < MIN;
    let max = MIN.max(room - diff_min);
    let want = i.stored.unwrap_or(i.default_width).max(MIN);
    let rail = if narrow { !keep_open } else { i.folded };
    let open = rail && i.opened;
    Geo {
        crowded,
        keep_open,
        panel_max,
        panel_size,
        right,
        room,
        narrow,
        max,
        width: want.min(max),
        rail,
        // opened over the diffs (and the panel), so only the window bounds it, not what a docked sidebar has room for
        expanded: if i.total > 0.0 { want.min(i.total - RAIL) } else { want },
        open,
        collapsed: rail && !open,
        left: if !i.aside {
            0.0
        } else if rail {
            RAIL
        } else {
            want.min(max)
        },
    }
}

/// D1-R113. `open` is the shown state the caller's view computed. Focus left inside the aside moves to
/// the rail toggle through the open aside's `focus_return` marker.
fn set_open(s: &mut AppState, size_key: &str, open: bool, next: bool) {
    if next == open {
        return;
    }
    let st = state(s, size_key);
    st.tip = None;
    st.opened = next;
}

fn hide_tip(st: &mut SidebarState) {
    if st.tip.take().is_some_and(|tip| tip.at <= Instant::now()) {
        st.tip_hidden_at = Some(Instant::now());
    }
}

/// Closes an open rail: a jump link inside the aside calls it (D1-R115), as the file rail does.
pub fn close_sidebar(s: &mut AppState, size_key: &str) {
    let st = state(s, size_key);
    st.tip = None;
    st.opened = false;
}

/// D1-R114 `dock(next)`, the "Keep open" / "Fold" button.
fn dock(
    s: &mut AppState,
    tx: &mut Tx,
    size_key: &str,
    next: bool,
    g: Geo,
    panel: bool,
    on_panel_close: &Option<Rc<dyn Fn(&mut AppState, &mut Tx)>>,
) {
    let st = state(s, size_key);
    let flag = |key: &str, on: bool| {
        if on {
            store().set_str(key, "true")
        } else {
            store().remove(key)
        }
    };
    if g.narrow {
        st.docked = next;
        flag(keys::SIDEBAR_DOCKED, next);
        if next {
            st.folded = false;
            flag(keys::SIDEBAR_FOLDED, false);
        }
    } else {
        st.folded = !next;
        flag(keys::SIDEBAR_FOLDED, !next);
    }
    st.opened = false;
    st.moving_until = Some(Instant::now() + MOVING);
    tx.wake_after(MOVING);
    if g.narrow
        && next
        && panel
        && g.crowded
        && let Some(close) = on_panel_close
    {
        close(s, tx);
    }
}

/// D1-R116: a rail item with a tooltip. Callers wrap each rail item that has a `tip` (the old `data-tip`).
pub fn rail_tip(size_key: &str, item_key: &str, tip: &str, item: El) -> El {
    let (size_key, item_key, tip) = (size_key.to_owned(), item_key.to_owned(), tip.to_owned());
    let (layout_key, layout_item) = (size_key.clone(), item_key.clone());
    item.key(item_key.clone())
        .on_layout(move |s: &mut AppState, _| {
            // Includes momentum and programmatic scrolling, whose offsets do not run state handlers.
            let st = state(s, &layout_key);
            if st.tip.as_ref().is_some_and(|tip| tip.item == layout_item) {
                hide_tip(st);
            }
        })
        .on_hover_change(move |s: &mut AppState, inside, _: &mut Tx| {
            let st = state(s, &size_key);
            let now = Instant::now();
            let shown = st.tip.as_ref().is_some_and(|t| t.at <= now);
            if inside && !st.opened {
                let recent = st.tip_hidden_at.is_some_and(|at| now - at < Duration::from_millis(300));
                let at = if shown || recent {
                    now
                } else {
                    now + Duration::from_millis(400)
                };
                st.tip = Some(Tip {
                    text: tip.clone(),
                    item: item_key.clone(),
                    at,
                });
            } else if !inside && st.tip.as_ref().is_some_and(|t| t.item == item_key) {
                if shown {
                    st.tip_hidden_at = Some(now);
                }
                st.tip = None;
            }
        })
}

/// `handle` writes through its `Bind`; this only fills ResizeProps' lens, and is never called.
fn unbound(s: &mut AppState) -> &mut Option<f32> {
    &mut s.page.panel_width
}

fn shadows(e: El, depth: Depth) -> El {
    t().shadow(depth).iter().fold(e, |e, s| {
        e.box_shadow(rune::Shadow {
            x: s.x,
            y: s.y,
            blur: s.blur,
            spread: s.spread,
            color: s.color,
            inset: s.inset,
        })
    })
}

/// A rounded floating card in `sidebar` (§7.7 aside and panel cards).
fn card(e: El) -> El {
    let t = t();
    let r = t.radius(Radius::Xxl);
    shadows(
        e.radius(r).border(1.0, t.line).fill(t.sidebar).clip_rounded(r),
        Depth::Float,
    )
}

/// Three columns: aside | main | panel (D1-R111..R118).
pub fn sidebar_layout(s: &AppState, p: SidebarProps) -> El {
    let key = p.size_key.clone();
    // the frame's elements are keyed alike whichever view mounts it, so Rune keeps them from one view to the
    // next (the rail isn't put up again); `size_key` names the state and the stored width, not the elements
    let root = ROOT.to_string();
    let loaded;
    let st = match s.shell.sidebars.get(&key) {
        Some(st) => st,
        None => {
            loaded = SidebarState::load(&key);
            &loaded
        }
    };
    let total = rune::memo::layout_size(&root).map_or(0.0, |r| r[0]);
    // the terminals expanded: the panel's card reaches over the main column, which stays as it is under it
    // (every page's panel is the terminals while they're shown)
    let wide = s.agents.terminal && s.agents.terminal_wide && p.panel.is_some();
    let g = geometry(&GeoIn {
        total,
        char_px: char_px(),
        layout: p.layout,
        chars: p.chars,
        aside: p.aside.is_some(),
        panel: p.panel.is_some(),
        panel_width: p.panel_width,
        stored: st.stored,
        default_width: p.default_width,
        docked: st.docked,
        folded: st.folded,
        opened: st.opened,
    });
    let now = Instant::now();
    let moving = st.moving_until.is_some_and(|at| now < at);
    let floating = g.rail || moving;
    let has_panel = p.panel.is_some();
    let t = t();

    // D1-R117: layout lands immediately; only translation animates, and only on presence/rail changes.
    let opening = (p.panel.is_some(), p.aside.is_some(), g.rail);
    let cap = column_cap(p.layout, s.page.width, false);
    // where the page column starts in the root, in a middle column `w` wide
    let column_x = move |w: f32| g.left + page_column(w - 2.0 * EDGE, g.left, g.right, cap).0;
    // Pulsed while the view builds, from the geometry the frame is about to lay out: from `on_layout` the shift
    // came a frame late, after one frame drawn at the new place.
    if p.slide
        && total > 0.0
        && let Some((was, before)) = st.middle
        && before != opening
        && !st.dragging
        && !st.panel_dragging
    {
        let x = column_x(total - g.left - g.right);
        if (was - x).abs() >= 1.0 {
            st.flip.pulse([was - x, 0.0], [0.0, 0.0], Duration::ZERO);
        }
    }
    let k = key.clone();
    let mut middle = col()
        .key(format!("{root}/middle"))
        .grow(1.0)
        .shrink()
        .h_full()
        .motion(Spring::NONE)
        .on_layout(move |s: &mut AppState, r| {
            let st = state(s, &k);
            st.middle = Some((column_x(r[2]), opening));
            st.rail = opening.1 && g.rail;
        });
    // jumps to the shift, then returns on a spring of the 200 ms curve's length (Live bindings take springs)
    middle = middle.live_offset(st.flip.smooth(Spring::NONE).rest(Spring::smooth(0.2, 0.0)));
    let band = p.sticky_top - p.panel_top;
    let toolbar = p.toolbar.is_some();
    if let Some(bar) = p.toolbar {
        // raised: over the body that is drawn after it
        let bar = col().key(format!("{root}/toolbar")).w_full().h(band).child(bar);
        // not over the terminals where they reach over the column
        middle = middle.child(if wide { bar } else { bar.raise() });
    }
    middle = middle.child(p.children);
    if wide {
        // the page fades out under the terminals as they reach over it, and back in as they go: left there,
        // it showed in the gaps around their card
        let fade = Spring::smooth(0.2, 0.0);
        middle = middle.child(
            el().key(format!("{root}/under"))
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .fill(t.canvas)
                .transition(Transition::opacity().springs(SpringPair::new(fade, fade))),
        );
    }
    if toolbar {
        // what scrolls under the bar fades into it
        middle = middle.child(
            el().pin(Some(0.0), Some(band), Some(0.0), None)
                .h(16.0)
                .gradient(t.canvas, alpha(t.canvas, 0.0))
                .inert(),
        );
    }

    let mut layout = row()
        .key(root.clone())
        .w_full()
        .h_full()
        .child(
            el().key(format!("{root}/column"))
                .w(g.left)
                .h_full()
                .motion(Spring::NONE),
        )
        .child(middle)
        .child(right_column(
            &root,
            &p.panel_key,
            p.panel,
            p.panel_width,
            p.bind_panel_width,
            (
                key.clone(),
                st.panel_dragging,
                wide.then_some(total - g.left - 2.0 * EDGE),
            ),
            g,
        ));

    if let Some(aside) = p.aside {
        if g.open {
            // D1-R115: a press outside the open rail closes it and goes nowhere else
            let k = key.clone();
            layout = layout.child(
                el().key(format!("{root}/away"))
                    .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .on_drag(move |s: &mut AppState, d, tx: &mut Tx| {
                        if d.phase == Phase::Down {
                            tx.motion_curve(RAIL_CLOSE);
                            set_open(s, &k, true, false);
                        }
                    }),
            );
        }
        let help = match (g.rail, g.narrow, has_panel && g.crowded) {
            (true, true, true) => "Keep the sidebar open, closing the question panel",
            (true, true, false) => "Keep the sidebar open, long lines wrap",
            (true, false, _) => "Keep the sidebar open",
            (false, ..) => "Fold into a rail",
        };
        let mut header = row()
            .key(format!("{root}/header"))
            .h(44.0)
            .w_full()
            .items_center()
            .justify_between()
            .gap(8.0)
            .pl(4.0)
            .pr(8.0)
            .child(p.header.filter(|_| !g.collapsed).unwrap_or_else(el));
        if g.rail {
            header = header.pb(5.0);
        }
        header = shadows(header, Depth::Strip);
        if !g.collapsed {
            let (k, close) = (key.clone(), p.on_panel_close.clone());
            let next = g.rail;
            let look = Look {
                variant: Variant::Ghost,
                size: Size::Sm,
                ..Look::default()
            };
            header = header.child(
                button(look)
                    .key(format!("{root}/dock"))
                    .help(help)
                    .child(look.icon(if g.rail { Icon::SidebarKeep } else { Icon::SidebarFold }, 14.0))
                    .child(look.label(if g.rail { "Keep open" } else { "Fold" }))
                    .on_press_tx(move |s: &mut AppState, tx: &mut Tx| dock(s, tx, &k, next, g, has_panel, &close)),
            );
        }
        let mut content = col().key(content_key(&key)).grow(1.0).min_h(0.0).w_full().child(aside);
        if p.aside_scrolls {
            content = content.scroll(rune::ScrollSpec { stick_bottom: false });
        }
        if g.collapsed {
            // hidden, still laid out
            content = content.opacity(0.0).inert();
        }
        let mut inner = col()
            .h_full()
            .min_h(0.0)
            .child(header)
            .child(el().h(1.0).w_full().fill(t.line))
            .child(content);
        if g.open {
            // D1-R113: removed when the rail closes, it hands focus left inside to the toggle
            inner = inner.child(
                el().absolute(0.0, 0.0)
                    .size(0.0, 0.0)
                    .focus_return(format!("{root}/toggle")),
            );
        }
        inner = if floating {
            inner.w(g.expanded - INSET)
        } else {
            inner.w_full()
        };

        let width = if g.rail {
            if g.open { g.expanded } else { RAIL }
        } else {
            g.width
        } - INSET;
        // The toggle eases the width on RAIL_OPEN / RAIL_CLOSE (`tx.motion_curve`). A dock also changes the
        // columns, which must not animate, so it rides this spring of the curve's length.
        let mut aside_card = card(col().key(format!("{root}/aside")))
            .pin(Some(EDGE), Some(EDGE), None, Some(EDGE))
            .w(width)
            .motion(Spring::smooth(if g.open || moving { 0.2 } else { 0.14 }, 0.0))
            .child(inner);
        if g.rail {
            let k = key.clone();
            let open = g.open;
            let look = Look {
                variant: Variant::Ghost,
                size: Size::Sm,
                icon: true,
                ..Look::default()
            };
            // named by its action, whose shortcut it shows; a press eases where the key doesn't
            let [action, _] = rail_actions(&key, true, g.open);
            let hint = action.hint().unwrap_or_default();
            // as far from the card's top as from its sides, its radius concentric with the card's
            let pad = (RAIL_CARD - TOGGLE) / 2.0;
            debug_assert_eq!(space::inner_radius(t.radius(Radius::Xxl), pad), TOGGLE / 2.0);
            let toggle = button(look)
                .absolute(pad, pad)
                .label(action.label.clone())
                .shortcut_hint(action.aria_keys().unwrap_or_default())
                .expanded(g.open)
                .child(look.icon(Icon::Sidebar, 14.0))
                .on_press_tx(move |s: &mut AppState, tx: &mut Tx| {
                    tx.motion_curve(if open { RAIL_CLOSE } else { RAIL_OPEN });
                    set_open(s, &k, open, !open)
                });
            aside_card = aside_card.child(rail_tip(
                &key,
                &format!("{root}/toggle"),
                &format!("Open the sidebar · {hint}"),
                toggle,
            ));
        }
        if let (true, Some(rail)) = (g.collapsed, p.rail) {
            let k = key.clone();
            let card_r = t.radius(Radius::Xxl);
            aside_card = aside_card.child(
                col()
                    .key(format!("{root}/rail"))
                    // the first item as far below the toggle as the toggle is from the rail's top (37.png), over the
                    // folded aside's header rule
                    // inside the card's border, which is drawn in its box and would be painted over
                    .pin(Some(1.0), Some(RAIL_CARD), Some(1.0), Some(1.0))
                    .corners([0.0, 0.0, card_r - 1.0, card_r - 1.0])
                    .fill(t.sidebar)
                    .items_center()
                    .gap(6.0)
                    .pb(16.0)
                    .scroll(rune::ScrollSpec { stick_bottom: false })
                    .on_wheel(move |s: &mut AppState, _, _| {
                        hide_tip(state(s, &k));
                        false // still let Rune scroll the rail
                    })
                    .child(rail),
            );
        }
        if in_sidebar(s) {
            // the keyboard is in it (⌃h): a ring over its edge, unfilled and last, so nothing in it paints over it
            aside_card = aside_card.child(
                el().key(format!("{root}/focus"))
                    .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .radius(t.radius(Radius::Xxl))
                    .border(1.0, t.accent)
                    .inert(),
            );
        }
        s.actions.attach(pane_actions(&key, g.rail));
        ASIDE.set(true);
        // a rail opens over the middle, whose toolbar is raised: raised after it, it's over that too
        layout = layout.child(if g.rail { aside_card.raise() } else { aside_card });

        if !g.rail {
            // the sidebar's edge, grabbable the whole height of the page
            let k = key.clone();
            let mut props = ResizeProps::new(&format!("{root}/column"), "Resize the sidebar", st.stored, unbound);
            props.orientation = Orientation::Vertical;
            props.line = false;
            props.min = MIN;
            props.max = Some(g.max);
            props.dragging = st.dragging;
            let drag_key = key.clone();
            let (max, default) = (g.max, p.default_width);
            let bind = Bind {
                // squeezed below the user's width, a size the room clamps doesn't replace it
                size: Rc::new(move |s, v| {
                    let st = state(s, &k);
                    let want = st.stored.unwrap_or(default).max(MIN);
                    // (the clamp rounds)
                    if !v.is_some_and(|v| v > max - 1.0 && want > v) {
                        st.stored = v;
                    }
                }),
                dragging: Rc::new(move |s, v| state(s, &drag_key).dragging = v),
            };
            layout = layout.child(handle(&key, props, bind).pin(
                Some(g.width - INSET + EDGE - 1.0),
                Some(0.0),
                None,
                Some(0.0),
            ));
        }

        if let (true, Some(tip)) = (g.collapsed, &st.tip) {
            let centre = rune::memo::window_layout(&tip.item).map(|r| r[1] + r[3] / 2.0);
            let top = rune::memo::window_layout(&root).map_or(0.0, |r| r[1]);
            // centred on the item: half the tip's own height, about 12 before its first layout
            let half = rune::memo::layout_size(&format!("{root}/tip")).map_or(12.0, |r| r[1] / 2.0);
            if let Some(y) = centre {
                let tip_el = text(tip.text.clone())
                    .key(format!("{root}/tip"))
                    .role("tooltip")
                    .font(ty::SMALL)
                    .color(t.fg)
                    .truncate()
                    .max_w(320.0)
                    .px(8.0)
                    .py(4.0)
                    .radius(t.radius(Radius::Md))
                    .border(1.0, t.line)
                    .fill(t.surface)
                    .absolute(EDGE + RAIL_CARD + 6.0, y - top - half)
                    .enter_delay(tip.at.saturating_duration_since(now).as_secs_f32())
                    .inert();
                layout = layout.child(shadows(tip_el, Depth::Float));
            }
        }
    } else {
        // no aside: its column stays an empty cell
    }

    s.actions.attach(rail_actions(&key, opening.1 && g.rail, g.open));
    layout
}

/// Which part of the page the keyboard is in, as vim's windows: the page's plain keys (`j`, `k`) act on it. In
/// the terminal every key without ⌘ is the shell's (`router::window_key` hands them on).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pane {
    #[default]
    Main,
    Sidebar,
    Terminal,
}

fn in_sidebar(s: &AppState) -> bool {
    s.shell.pane == Pane::Sidebar
}

thread_local! {
    /// the last view pass drew a sidebar: without one the keyboard goes back to the page (`router::poll`)
    static ASIDE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A view pass starts: no sidebar drawn yet.
pub(crate) fn begin_frame() {
    ASIDE.set(false);
}

/// Whether the last view pass drew a sidebar.
pub(crate) fn drawn() -> bool {
    ASIDE.get()
}

fn rail_opened(s: &AppState, size_key: &str) -> bool {
    s.shell.sidebars.get(size_key).is_some_and(|st| st.opened)
}

/// Vim's window keys over the sidebar: `⌃h` into it (a folded one opens), `⌃l`, `l`, `↵` or Escape back to the
/// page (closing it again). In it `j` / `k` and the arrows go to the item below or above (a session, a file),
/// as ⌃⌘J / ⌃⌘K do from anywhere.
fn pane_actions(size_key: &str, rail: bool) -> Vec<Action> {
    use crate::actions::{go, run_id};
    let k = size_key.to_owned();
    let into = Action::new("pane.sidebar", "Go to the sidebar", move |s, tx| {
        s.shell.pane = Pane::Sidebar;
        if rail && !rail_opened(s, &k) {
            tx.instant();
            set_open(s, &k, false, true);
        }
    })
    .keys(&["ctrl+h"])
    // ⌃H deletes in a field (macOS's Emacs keys): Escape leaves the field first
    .allow_in_inputs(false)
    .when(|s| !in_sidebar(s));
    let k = size_key.to_owned();
    let back = Action::new("pane.main", "Back to the page", move |s, tx| {
        s.shell.pane = Pane::Main;
        if rail && rail_opened(s, &k) {
            tx.instant();
            set_open(s, &k, true, false);
        }
    })
    .keys(&["ctrl+l", "l", "enter", "escape"])
    .allow_in_inputs(false)
    .when(in_sidebar);
    let step = |id: &'static str, label: &str, keys: &[&str], to: &'static str| {
        Action::new(id, label, move |s, tx| _ = run_id(s, tx, to))
            .keys(keys)
            .when(in_sidebar)
    };
    vec![
        into,
        back,
        step("pane.next", "Next in the sidebar", &["j", "down"], go::ITEM_NEXT),
        step(
            "pane.previous",
            "Previous in the sidebar",
            &["k", "up"],
            go::ITEM_PREVIOUS,
        ),
    ]
}

/// D1-R112: `s` opens and closes the rail, Escape closes it; keyboard changes don't animate.
fn rail_actions(size_key: &str, rail: bool, open: bool) -> [Action; 2] {
    let opened = |key: &str| {
        let key = key.to_owned();
        move |s: &AppState| s.shell.sidebars.get(&key).is_some_and(|st| st.opened)
    };
    let (k, is_open) = (size_key.to_owned(), opened(size_key));
    let toggle = Action::new(
        "sidebar.toggle",
        if open { "Close the sidebar" } else { "Open the sidebar" },
        move |s, tx| {
            let open = is_open(s);
            tx.instant();
            set_open(s, &k, open, !open);
        },
    )
    .keys(&["s"])
    .when(move |_| rail);
    let (k, is_open) = (size_key.to_owned(), opened(size_key));
    let close = Action::new("sidebar.close", "Close the sidebar", move |s, tx| {
        tx.instant();
        set_open(s, &k, true, false);
    })
    .keys(&["escape"])
    .when(move |s| rail && is_open(s));
    [toggle, close]
}

/// §7.7 right panel column: the panel card, sliding in over its column, resized from its left edge.
fn right_column(
    root: &str,
    panel_key: &str,
    panel: Option<El>,
    panel_width: Option<f32>,
    bind: Option<fn(&mut AppState) -> &mut Option<f32>>,
    // the sidebar's key, whether the panel is being dragged, and the card's width where it reaches over the
    // main column
    sidebar: (String, bool, Option<f32>),
    g: Geo,
) -> El {
    let (size_key, dragging, wide) = sidebar;
    let column_key = format!("{root}/right");
    let mut column = el().key(column_key.clone()).w(g.right).h_full().motion(Spring::NONE);
    if let Some(panel) = panel {
        let mut props = ResizeProps::new(&column_key, "Resize the question panel", panel_width, unbound);
        props.orientation = Orientation::Vertical;
        props.reverse = true;
        props.line = false;
        props.min = PANEL_MIN;
        props.max = Some(g.panel_max);
        props.dragging = dragging;
        let bind = Bind {
            size: Rc::new(move |s, v| {
                if let Some(b) = bind {
                    *b(s) = v;
                }
            }),
            dragging: Rc::new(move |s, v| state(s, &size_key).panel_dragging = v),
        };
        // no resizing while it reaches over
        let grip = wide
            .is_none()
            .then(|| handle(panel_key, props, bind).pin(Some(0.0), Some(0.0), None, Some(0.0)));
        let mut card_col = col()
            .key(format!("{root}/panel"))
            .pin(None, Some(EDGE), Some(EDGE), Some(EDGE))
            .w(wide.unwrap_or(g.panel_size - INSET));
        if !dragging {
            // on the card's own spring, so its left edge reaches over and back while its right one stays: on
            // another, the two ran apart and the card moved as it grew. A drag lands at once (the column's)
            card_col = card_col.motion(rune_motion::motion::DEFAULT);
        }
        column = column.child(
            card_col
                // 200 ms quintOut, as a spring of that length (transitions take springs)
                .transition(
                    Transition::offset(g.panel_size - INSET + 2.0 * EDGE, 0.0)
                        .springs(SpringPair::new(Spring::smooth(0.2, 0.0), Spring::smooth(0.2, 0.0))),
                )
                // the column's Spring::NONE is inherited: what changes inside the panel springs again, as anywhere
                .child(
                    card(col().grow(1.0).min_h(0.0).w_full())
                        .motion(rune_motion::motion::DEFAULT)
                        .child(panel),
                )
                .children(grip),
        );
    }
    column
}

#[cfg(test)]
mod tests;

/// Headless UI states (§7.7): docked, folded rail, open rail, narrow, panel, resizing, tooltips.
#[cfg(test)]
mod ui_tests;
