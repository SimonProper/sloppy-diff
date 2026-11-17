use std::cell::Cell;
use std::sync::{Mutex, MutexGuard};

use rune::Cx;

use super::*;
use crate::testing::Headless;

const KEY: &str = "test-sidebar";
static LOCK: Mutex<()> = Mutex::new(());
thread_local! {
    static PANEL: Cell<bool> = const { Cell::new(false) };
    static ASIDE: Cell<bool> = const { Cell::new(true) };
}

fn view(s: &AppState, _: &mut Cx<AppState>) -> El {
    s.actions.begin_frame();
    let column = format!("{:?}", middle_column(Cap::Narrow));
    let mut p = SidebarProps::new(Layout::Unified, text(column).key("body"));
    p.size_key = KEY.into();
    p.toolbar = Some(text("bar").key("bar"));
    p.aside = Some(
        col()
            .child(text("aside").key("aside-body"))
            .child(el().key("test#field").size(80.0, 24.0).focusable(true))
            .child(el().key("chat-dock/test").size(80.0, 24.0).focusable(true))
            .child(el().key("aside-button").size(80.0, 24.0).focusable(true)),
    );
    if !ASIDE.get() {
        p.aside = None;
    }
    p.rail = Some(rail_tip(KEY, "rail-item", "src/a.rs", el().size(20.0, 20.0)));
    if PANEL.get() {
        p.panel = Some(text("panel").key("panel-body"));
        p.panel_width = s.page.panel_width;
        p.bind_panel_width = Some(|s| &mut s.page.panel_width);
        p.on_panel_close = Some(Rc::new(|_, _| PANEL.set(false)));
    }
    sidebar_layout(s, p)
}

fn start(width: f32, panel: bool) -> (MutexGuard<'static, ()>, Headless<AppState>) {
    let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for k in [keys::SIDEBAR_DOCKED, keys::SIDEBAR_FOLDED, KEY, PANEL_KEY] {
        store().remove(k);
    }
    PANEL.set(panel);
    ASIDE.set(true);
    let mut h = Headless::new(AppState::default(), view, (width, 800.0));
    h.rt.on_key = Some(crate::actions::dispatch);
    settle(&mut h);
    (guard, h)
}

/// Lands every spring, so rects are the layout's.
fn settle(h: &mut Headless<AppState>) {
    for _ in 0..3 {
        h.rt.settle_all();
        h.frame();
    }
}

/// Where an element is drawn now, and where layout puts it.
fn rect_now(h: &Headless<AppState>, key: &str) -> ([f32; 4], [f32; 4]) {
    let e =
        h.rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap();
    (e.rect, e.target)
}

fn rect(h: &Headless<AppState>, key: &str) -> Option<[f32; 4]> {
    h.rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .map(|e| e.target)
}

/// A part's element key: the frame's are the same in every view, the scrolling content is the view's.
fn part(key: &str) -> String {
    if key == "content" {
        super::content_key(KEY)
    } else {
        format!("{}/{key}", super::ROOT)
    }
}

fn width(h: &Headless<AppState>, key: &str) -> f32 {
    rect(h, &part(key)).unwrap_or_else(|| panic!("no {key}"))[2]
}

fn has(h: &Headless<AppState>, key: &str) -> bool {
    rect(h, &part(key)).is_some()
}

fn click(h: &mut Headless<AppState>, key: &str) {
    h.click(&part(key));
    settle(h);
}

fn sb(h: &Headless<AppState>) -> &SidebarState {
    &h.state().shell.sidebars[KEY]
}

#[test]
fn docked_folds_into_a_rail_that_opens_and_closes() {
    let (_g, mut h) = start(1600.0, false);
    // docked: the column is the sidebar's width, the card INSET narrower, the edge grabbable
    assert_eq!(width(&h, "column"), 272.0);
    assert_eq!(width(&h, "aside"), 272.0 - INSET);
    assert!(rect(&h, &format!("resize/{KEY}")).is_some());
    assert!(!has(&h, "toggle") && !has(&h, "rail"));
    assert!(rect(&h, "aside-body").is_some() && rect(&h, "bar").is_some());
    // D1-R118: page_column(1600 − 272 − 16, 272, 0, Narrow)
    assert_eq!(h.find_key("body").unwrap()["text"], "(128.0, 960.0)");

    // Fold: a rail, remembered
    click(&mut h, "dock");
    assert_eq!(store().get_str(keys::SIDEBAR_FOLDED).as_deref(), Some("true"));
    assert_eq!(width(&h, "column"), RAIL);
    assert_eq!(width(&h, "aside"), 40.0);
    assert!(has(&h, "toggle") && has(&h, "rail") && !has(&h, "dock"));
    assert!(rect(&h, &format!("resize/{KEY}")).is_none());
    let content =
        h.rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("sidebar/test-sidebar/content"));
    assert!(
        content.is_some_and(|c| c.inert),
        "collapsed content is hidden but laid out"
    );

    // the toggle opens it over the diffs at its full width; a press outside closes it
    click(&mut h, "toggle");
    assert!(sb(&h).opened);
    assert_eq!(width(&h, "aside"), 272.0 - INSET);
    assert_eq!(width(&h, "column"), RAIL);
    assert!(has(&h, "away") && has(&h, "dock") && !has(&h, "rail"));
    click(&mut h, "away");
    assert!(!sb(&h).opened && !has(&h, "away"));

    // keys while focus is inside: s toggles, Escape closes
    click(&mut h, "toggle");
    click(&mut h, "toggle");
    h.key("s");
    assert!(sb(&h).opened);
    h.key("escape");
    assert!(!sb(&h).opened);
    h.key("s");
    h.key("cmd+s");
    assert!(sb(&h).opened, "⌘S is not the rail's");
    // a dialog's layer over the page
    drop(h.state().actions.push_layer());
    h.key("s");
    assert!(sb(&h).opened, "under a dialog");
    // the dialog gone with the next view pass
    h.rt.invalidate();
    h.frame();
    h.key("s");
    assert!(!sb(&h).opened);

    // Keep open, with room: unfolded again, and it eases while it moves
    click(&mut h, "toggle");
    click(&mut h, "dock");
    assert!(!sb(&h).folded && !sb(&h).opened && sb(&h).moving_until.is_some());
    assert_eq!(store().get_str(keys::SIDEBAR_FOLDED), None);
    assert_eq!(width(&h, "column"), 272.0);
}

#[test]
fn narrow_window_rails_until_kept_open() {
    // diff_min ≈ 906 + 16 at 7.5 px a char: 1000 leaves no room for a 200 sidebar
    let (_g, mut h) = start(1000.0, false);
    assert_eq!(width(&h, "column"), RAIL);
    click(&mut h, "toggle");
    click(&mut h, "dock");
    assert_eq!(store().get_str(keys::SIDEBAR_DOCKED).as_deref(), Some("true"));
    assert!(sb(&h).docked);
    assert_eq!(width(&h, "column"), 200.0);
    // Fold while narrow undocks (once the dock has stopped moving, which floats it at full width, clipped)
    h.state_mut().shell.sidebars.get_mut(KEY).unwrap().moving_until = None;
    settle(&mut h);
    click(&mut h, "dock");
    assert_eq!(store().get_str(keys::SIDEBAR_DOCKED), None);
    assert_eq!(width(&h, "column"), RAIL);
}

/// Item 14a (24.png): opened from the rail, the sidebar is the user's width, whatever a docked sidebar would
/// have room for beside the panel (it floats over both).
#[test]
fn the_open_rail_is_the_users_width() {
    let (_g, mut h) = start(1000.0, true);
    h.state_mut().shell.sidebars.get_mut(KEY).unwrap().stored = Some(600.0);
    settle(&mut h);
    assert_eq!(width(&h, "column"), RAIL);
    click(&mut h, "toggle");
    assert_eq!(
        width(&h, "aside"),
        600.0 - INSET,
        "600 less the insets, not 1000 − 360 − RAIL"
    );
}

/// Item 14b: docked and squeezed, the sidebar is min(the user's width, the room); a drag the room clamps
/// leaves the user's width alone, a drag inside it sets it.
#[test]
fn a_squeezed_sidebar_keeps_the_users_width() {
    // 1200 − diff_min (≈ 922) leaves 278
    let (_g, mut h) = start(1200.0, false);
    h.state_mut().shell.sidebars.get_mut(KEY).unwrap().stored = Some(400.0);
    settle(&mut h);
    let squeezed = width(&h, "column");
    assert!(squeezed < 300.0, "{squeezed}");
    let drag = |h: &mut Headless<AppState>, dx: f32| {
        let (x, y) = h.rt.find(&format!("resize/{KEY}")).expect("edge");
        h.rt.pointer_down(x, y);
        h.frame();
        h.rt.pointer_move(x + dx, y);
        h.frame();
        h.rt.pointer_up(x + dx, y);
        settle(h);
    };
    drag(&mut h, 60.0);
    assert_eq!(sb(&h).stored, Some(400.0));
    assert_eq!(stored_size(KEY), Some(400.0));
    assert_eq!(width(&h, "column"), squeezed);
    drag(&mut h, -30.0);
    let narrower = (squeezed - 30.0).round();
    assert_eq!(sb(&h).stored, Some(narrower));
    assert_eq!(width(&h, "column"), narrower);
}

#[test]
fn keeping_it_open_closes_a_crowding_panel() {
    // 1400: 1400 − diff_min − 360 < 200, so the panel folds the docked sidebar for as long as it's open
    let (_g, mut h) = start(1400.0, true);
    let diff_min = diff_width(Layout::Unified, 100, char_px()) + 16.0;
    assert_eq!(width(&h, "right"), 1400.0 - diff_min - RAIL, "panel_max");
    assert!(rect(&h, "panel-body").is_some());
    assert_eq!(width(&h, "column"), RAIL);
    click(&mut h, "toggle");
    click(&mut h, "dock");
    assert!(!PANEL.get(), "on_panel_close ran");
    settle(&mut h);
    assert_eq!(width(&h, "right"), 0.0);
    // with the panel gone there's room again
    assert_eq!(width(&h, "column"), 272.0);
}

#[test]
fn handles_resize_by_key_and_drag_and_persist() {
    let (_g, mut h) = start(1800.0, true);
    assert_eq!(width(&h, "right"), PANEL_DEFAULT);
    // the panel's handle: reverse, so Left widens it
    h.click(&format!("resize/{PANEL_KEY}"));
    h.key("left");
    settle(&mut h);
    assert_eq!(h.state().page.panel_width, Some(456.0));
    assert_eq!(store().get_str(PANEL_KEY).as_deref(), Some("456"));
    assert_eq!(width(&h, "right"), 456.0);
    h.key("shift+right");
    assert_eq!(h.state().page.panel_width, Some(392.0));
    h.key("home");
    assert_eq!(h.state().page.panel_width, Some(PANEL_MIN));
    h.key("escape");
    assert_eq!(h.state().page.panel_width, None);
    assert_eq!(store().get_str(PANEL_KEY), None);

    // dragging the sidebar's edge 50 px right, persisted once on release
    let (x, y) = h.rt.find(&format!("resize/{KEY}")).expect("edge");
    h.rt.pointer_down(x, y);
    h.frame();
    h.rt.pointer_move(x + 25.0, y);
    h.frame();
    assert_eq!(sb(&h).stored, Some(297.0));
    assert_eq!(stored_size(KEY), None, "not while dragging");
    h.rt.pointer_move(x + 50.0, y);
    h.frame();
    h.rt.pointer_up(x + 50.0, y);
    settle(&mut h);
    assert_eq!(sb(&h).stored, Some(322.0));
    assert_eq!(stored_size(KEY), Some(322.0));
    assert_eq!(width(&h, "column"), 322.0);
    let middle = rect_now(&h, "sidebar/middle");
    assert_eq!(middle.0, middle.1, "dragging an edge does not trigger FLIP");
}

#[test]
fn rail_items_show_a_tip() {
    let (_g, mut h) = start(1000.0, false);
    // the rail's fill stays inside the card's 1 px border, drawn in the card's box
    let card = rect(&h, "sidebar/aside").expect("the card");
    let rail = rect(&h, "sidebar/rail").expect("the rail");
    assert_eq!((rail[0], rail[2]), (card[0] + 1.0, card[2] - 2.0));
    assert_eq!(rail[1] + rail[3], card[1] + card[3] - 1.0);
    let (x, y) = h.rt.find("rail-item").expect("rail item");
    h.rt.pointer_move(x, y);
    h.frame();
    let tip = sb(&h).tip.as_ref().expect("tip");
    assert_eq!((tip.text.as_str(), tip.item.as_str()), ("src/a.rs", "rail-item"));
    assert!(tip.at > Instant::now(), "the first tip waits 400 ms");
    h.frame();
    let shown = rect(&h, "sidebar/tip").expect("tip element");
    assert_eq!(shown[0], EDGE + RAIL_CARD + 6.0);
    // Wheel input hides the pending tip and still reaches the scroll viewport.
    h.rt.wheel_xy(x, y, 0.0, -40.0);
    h.frame();
    assert!(sb(&h).tip.is_none());
    h.rt.pointer_move(x + 400.0, y);
    h.frame();
    assert!(sb(&h).tip.is_none());
    // opening the rail hides tips
    click(&mut h, "toggle");
    assert!(sb(&h).tip.is_none());
}

#[test]
fn stored_size_reads_positive_numbers() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for (raw, want) in [
        ("300", Some(300.0)),
        (" 12.5 ", Some(12.5)),
        ("\u{feff}300\u{feff}", Some(300.0)),
        ("0x100", Some(256.0)),
        ("0o100", Some(64.0)),
        ("0b100", Some(4.0)),
        ("inf", None),
        ("0", None),
        ("-4", None),
        ("abc", None),
        ("", None),
    ] {
        store().set_str("test-size", raw);
        assert_eq!(stored_size("test-size"), want, "{raw:?}");
    }
    store().set("test-size", &250);
    assert_eq!(stored_size("test-size"), Some(250.0));
    store().remove("test-size");
    assert_eq!(stored_size("test-size"), None);
}

#[test]
fn typing_keys_and_click_away_do_not_leak() {
    let (_g, mut h) = start(1000.0, false);
    click(&mut h, "toggle");
    for key in ["test#field", "chat-dock/test"] {
        h.click(key);
        h.key("s");
        h.key("escape");
        assert!(sb(&h).opened, "{key} owns typing keys");
    }
    let (x, y) = h.rt.find("sidebar/away").unwrap();
    h.rt.pointer_down(x, y);
    h.frame();
    assert!(!sb(&h).opened, "click-away acts on down, before release");
    h.rt.pointer_up(x, y);
    settle(&mut h);
    click(&mut h, "toggle");
    assert!(sb(&h).opened, "the next click is not swallowed");
    close_sidebar(h.state_mut(), KEY);
    h.rt.update(|_, tx| tx.instant());
    settle(&mut h);
    assert!(!has(&h, "away"), "jump links can close the rail");
}

fn focused(h: &Headless<AppState>, key: &str) -> bool {
    h.rt.elements()
        .into_iter()
        .any(|e| e.key.as_deref() == Some(key) && e.focused)
}

#[test]
fn closing_hands_focus_to_the_toggle_and_window_keys_reach_the_rail() {
    let (_g, mut h) = start(1000.0, false);
    // nothing focused: the window's key handler runs the rail's action
    let key = |c: &str| rune::KeyEvent {
        key: rune::Key::Text(c.into()),
        mods: rune::Mods::default(),
    };
    let s_key = key("s");
    h.rt.update(move |s, tx| assert!(crate::actions::dispatch(s, &s_key, tx)));
    settle(&mut h);
    assert!(sb(&h).opened);
    let x_key = key("x");
    h.rt.update(move |s, tx| assert!(!crate::actions::dispatch(s, &x_key, tx)));
    // D1-R113: Escape from a control inside the aside closes it, and focus moves to the toggle
    h.click("aside-button");
    assert!(focused(&h, "aside-button"));
    h.key("escape");
    settle(&mut h);
    assert!(!sb(&h).opened);
    assert!(focused(&h, "sidebar/toggle"));
}

#[test]
fn keyboard_and_reduced_motion_snap_the_rail() {
    let (_g, mut h) = start(1000.0, false);
    click(&mut h, "toggle");
    click(&mut h, "toggle");
    h.key("s");
    let aside =
        h.rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("sidebar/aside"))
            .unwrap();
    assert_eq!(aside.rect, aside.target, "keyboard opens without travel");
    h.rt.set_system_reduced_motion(true);
    click(&mut h, "toggle");
    h.click("sidebar/toggle");
    let aside =
        h.rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("sidebar/aside"))
            .unwrap();
    assert_eq!(aside.rect, aside.target, "Reduce Motion suppresses travel");
}

#[test]
fn panel_presence_flip_never_animates_column_width() {
    for reduced in [false, true] {
        let (_g, mut h) = start(1800.0, false);
        h.rt.set_system_reduced_motion(reduced);
        let find = |h: &Headless<AppState>| {
            h.rt.elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some("sidebar/middle"))
                .unwrap()
        };
        let wide = find(&h).target[2];
        h.rt.update(|_, _| PANEL.set(true));
        let mut landed = false;
        for _ in 0..4 {
            h.frame();
            let m = find(&h);
            // the first frame at the new width is already shifted back: a frame drawn at the new x, then the
            // shift, was a jump there and back
            if !reduced && !landed && m.target[2] != wide {
                landed = true;
                assert_ne!(m.rect[0], m.target[0], "the slide starts in the frame the column lands");
            }
        }
        assert!(reduced || landed);
        let middle = find(&h);
        assert_eq!(middle.rect[2], middle.target[2], "width lands immediately");
        if reduced {
            assert_eq!(middle.rect[0], middle.target[0], "Reduce Motion suppresses FLIP");
        } else {
            assert_ne!(
                middle.rect[0], middle.target[0],
                "the page column slides back from its old x"
            );
        }
    }
}

#[test]
fn no_aside_leaves_an_empty_column_and_keeps_the_panel() {
    let (_g, mut h) = start(1800.0, true);
    h.rt.update(|_, _| ASIDE.set(false));
    settle(&mut h);
    assert_eq!(width(&h, "column"), 0.0);
    assert_eq!(width(&h, "right"), PANEL_DEFAULT);
    assert!(!has(&h, "aside") && !has(&h, "toggle"));
    assert!(rect(&h, "body").is_some() && rect(&h, "panel-body").is_some());
}

/// ui-spacing (32–34.png): the cards sit `EDGE` from the window and, with the main column's `EDGE` pad, `GAP`
/// from what's beside them; the rail toggle is as far from the rail's top as from its sides.
#[test]
fn the_cards_keep_the_edge_and_the_gap() {
    let at = |h: &Headless<AppState>, k: &str| rect(h, &part(k)).unwrap();
    {
        let (_g, h) = start(2400.0, true);
        let (aside, middle, panel) = (at(&h, "aside"), at(&h, "middle"), at(&h, "panel"));
        assert_eq!(
            (aside[0], aside[1], 800.0 - aside[1] - aside[3]),
            (EDGE, EDGE, EDGE),
            "{aside:?}"
        );
        assert_eq!(2400.0 - panel[0] - panel[2], EDGE, "{panel:?}");
        assert_eq!(
            middle[0] + EDGE - (aside[0] + aside[2]),
            space::GAP,
            "aside to the content"
        );
        assert_eq!(
            panel[0] - (middle[0] + middle[2] - EDGE),
            space::GAP,
            "the content to the panel"
        );
    }
    let (_g, mut h) = start(1600.0, false);
    click(&mut h, "dock");
    let (rail, toggle) = (at(&h, "aside"), at(&h, "toggle"));
    let left = toggle[0] - rail[0];
    assert_eq!(
        at(&h, "middle")[0] + EDGE - (rail[0] + rail[2]),
        space::GAP,
        "the rail to the content"
    );
    assert_eq!(
        (toggle[1] - rail[1], rail[0] + rail[2] - toggle[0] - toggle[2]),
        (left, left)
    );
    assert_eq!(
        space::inner_radius(t().radius(Radius::Xxl), left),
        toggle[2] / 2.0,
        "concentric"
    );
}
