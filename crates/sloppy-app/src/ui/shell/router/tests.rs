use std::cell::Cell;

use crate::testing::Headless;
use crate::ui::visual::primitives::popover::{PopoverProps, popover};
use rune::{el, text};
use sloppy_core::types::{ResolvedRange, Selection};

use super::*;

thread_local! {
    /// what the test controls' presses add up to
    static PRESSES: Cell<u32> = const { Cell::new(0) };
}

fn pressed(n: u32) {
    PRESSES.set(PRESSES.get() + n);
}

fn data(mode: DiffMode) -> PageData {
    PageData {
        repo: "/r/demo".into(),
        mode,
        inputs: Default::default(),
        change_mode: Default::default(),
        guides: Vec::new(),
        main: Some("/r/demo".into()),
        branch: None,
        default_base: None,
        branches: Vec::new(),
        commits: Vec::new(),
    }
}

fn payload(from: &str, to: &str, files_version: u64, timing: &str) -> DiffPayload {
    let mut p = ShownDiff::default().payload;
    p.selection = Some(Selection {
        from: from.into(),
        to: to.into(),
        range: Some(ResolvedRange {
            from: from.into(),
            to: to.into(),
        }),
        branch: None,
        commit: None,
        on: None,
        pr: None,
    });
    p.files_version = files_version;
    p.timing = timing.into();
    p
}

fn feed(s: &mut AppState, e: PageLoadEvent) {
    apply(s, &mut Tx::default(), vec![Ok(Some(e))]);
}

fn loc(href: &str) -> Location {
    Location::parse_href(href).unwrap()
}

fn popover_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    begin_frame(&s.theme, cx);
    let page = col().key("test-page").size(200.0, 100.0).clip_rounded(0.0).children([
        popover(
            PopoverProps::new(
                "wp4-popover",
                s.vim_keys,
                Rc::new(|s: &mut AppState, _, open| s.vim_keys = open),
            ),
            |_| el().size(40.0, 30.0).child(text("Open")),
            || el().size(240.0, 80.0).child(text("Popover body")),
        ),
        el().key("child-control")
            .size(40.0, 30.0)
            .on_press(|_: &mut AppState| pressed(1)),
    ]);
    window_root(None, page, false)
}

/// A page with a hovering row (a diff row's look: `hover` and a `hover_group`) under where the popover opens.
fn hover_under_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    begin_frame(&s.theme, cx);
    let page = col().key("test-page").w_full().h_full().children([
        popover(
            PopoverProps::new(
                "hover-pop",
                s.vim_keys,
                Rc::new(|s: &mut AppState, _, open| s.vim_keys = open),
            ),
            |_| el().size(40.0, 30.0).child(text("Open")),
            || el().size(240.0, 120.0).child(text("Popover body")),
        ),
        el().key("row")
            .w_full()
            .h(300.0)
            .hover(rune::Color::BLACK)
            .hover_group()
            .child(el().key("dots").size(10.0, 10.0).group_opacity(0.0, 1.0)),
    ]);
    window_root(None, page, false)
}

/// Item 9: the pointer on a popover above a hovering row: the row under it shows no hover (Rune lights every
/// element under the pointer, so the page turns inert while the pointer is on a popover); off it, it does.
#[test]
fn the_page_under_a_popover_takes_no_hover() {
    let mut h = Headless::new(AppState::default(), hover_under_view, (500.0, 400.0));
    h.rt.on_key = Some(window_key);
    let hover = |h: &Headless<AppState>, key: &str| {
        h.rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .map_or(0.0, |e| e.hover)
    };
    let settle = |h: &mut Headless<AppState>| {
        for _ in 0..30 {
            h.frame();
        }
    };
    h.click("hover-pop/trigger");
    settle(&mut h);
    let body =
        h.rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("hover-pop/body"))
            .unwrap()
            .rect;
    let row =
        h.rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("row"))
            .unwrap()
            .rect;
    let (x, y) = (body[0] + body[2] / 2.0, body[1] + body[3] / 2.0);
    assert!(y > row[1] && y < row[1] + row[3], "the body is over the row");
    h.rt.pointer_move(x, y);
    settle(&mut h);
    assert_eq!(hover(&h, "row"), 0.0, "the row under the popover isn't hovered");
    // off the popover, over the row: hovered
    h.rt.pointer_move(x, row[1] + row[3] - 10.0);
    settle(&mut h);
    assert!(hover(&h, "row") > 0.9, "the row hovers again");
    // closed with the pointer where it was over it: the row hovers there
    h.rt.pointer_move(x, y);
    settle(&mut h);
    h.key("escape");
    settle(&mut h);
    assert!(h.find_key("hover-pop/body").is_none());
    h.rt.pointer_move(x, y + 1.0);
    settle(&mut h);
    assert!(hover(&h, "row") > 0.9, "nothing covers it any more");
}

#[test]
fn root_popover_layer_escapes_clips_and_routes_escape_and_blank_down() {
    let mut h = Headless::new(AppState::default(), popover_view, (500.0, 400.0));
    h.rt.on_key = Some(window_key); // AppSpec's hook also covers keys with nothing focused.
    h.click("wp4-popover/trigger");
    for _ in 0..3 {
        h.frame();
    }
    let tree = h.tree();
    let elements = tree["elements"].as_array().unwrap();
    let root = h.find_key("root").unwrap();
    assert_eq!(root["rect"], serde_json::json!([0.0, 0.0, 500.0, 400.0]));
    let page = h.find_key("test-page").unwrap();
    let body = h
        .find_key("wp4-popover/body")
        .expect("body is mounted in the root layer");
    assert!(
        !body["path"]
            .as_str()
            .unwrap()
            .starts_with(page["path"].as_str().unwrap())
    );
    let child = elements.iter().position(|e| e["key"] == "child-control").unwrap();
    let overlay = elements.iter().position(|e| e["key"] == "wp4-popover/body").unwrap();
    assert!(overlay > child, "overlay follows the complete page subtree");
    h.key("escape");
    assert!(!h.state().vim_keys);
    assert!(h.find_key("wp4-popover/body").is_none());
    h.click("wp4-popover/trigger");
    h.frame();
    h.rt.pointer_down(450.0, 350.0);
    h.frame();
    assert!(!h.state().vim_keys, "blank-space dismissal happens on Down, before Up");
    h.rt.pointer_up(450.0, 350.0);
    h.frame();
    h.click("child-control");
    assert_eq!(PRESSES.get(), 1, "root drag does not steal child presses");
}

/// A raised page layer (`page::banded`'s sticky band) under where the popover body and a dialog card show.
fn raised_band() -> El {
    el().key("band")
        .absolute(0.0, 40.0)
        .size(500.0, 260.0)
        .fill(rune::Color::BLACK)
        .raise()
        .on_press(|_: &mut AppState| pressed(100))
}

fn layered_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    begin_frame(&s.theme, cx);
    let page = col().key("test-page").w_full().h_full().children([
        raised_band(),
        popover(
            PopoverProps::new(
                "wp4-popover",
                s.vim_keys,
                Rc::new(|s: &mut AppState, _, open| s.vim_keys = open),
            ),
            |_| el().size(40.0, 30.0).child(text("Open")),
            || {
                el().key("body-hit")
                    .size(240.0, 80.0)
                    .on_press(|_: &mut AppState| pressed(1))
            },
        ),
    ]);
    window_root(None, page, false)
}

fn dialog_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    begin_frame(&s.theme, cx);
    let card = el().size(200.0, 100.0).child(
        el().key("card-hit")
            .w_full()
            .h_full()
            .on_press(|_: &mut AppState| pressed(1)),
    );
    let page = col()
        .key("test-page")
        .w_full()
        .h_full()
        .child(raised_band())
        .children(crate::ui::agents::page::dialog(
            "test-dialog",
            None,
            200.0,
            card,
            |_| {},
        ));
    window_root(None, page, false)
}

/// UI-fixes C.A: a raised page layer (the band's toolbar and fade) must not draw or take presses over a popover
/// body or a dialog.
#[test]
fn popovers_and_dialogs_sit_above_raised_page_layers() {
    let mut h = Headless::new(AppState::default(), layered_view, (500.0, 400.0));
    h.click("wp4-popover/trigger");
    for _ in 0..3 {
        h.frame();
    }
    assert!(h.state().vim_keys);
    // `element_at` is paint order: what draws on top there
    let top = |h: &Headless<AppState>, key: &str| {
        let [x, y, w, hh] = rect_of(h, key);
        h.rt.element_at(x + w / 2.0, y + hh / 2.0)
            .and_then(|p| p.key().map(str::to_owned))
    };
    assert_eq!(
        top(&h, "body-hit").as_deref(),
        Some("body-hit"),
        "the popover body draws over the band"
    );
    h.click("body-hit");
    assert_eq!(PRESSES.get(), 1, "the popover body over the band takes the press");

    let mut h = Headless::new(AppState::default(), dialog_view, (500.0, 400.0));
    h.frame();
    assert_eq!(
        top(&h, "card-hit").as_deref(),
        Some("card-hit"),
        "the dialog draws over the band"
    );
}

fn rect_of(h: &Headless<AppState>, key: &str) -> [f32; 4] {
    let r = &h.find_key(key).unwrap()["rect"];
    std::array::from_fn(|i| r[i].as_f64().unwrap() as f32)
}

#[test]
fn every_route_uses_the_window_origin_root() {
    for route in [Route::Diff, Route::Agents, Route::Theme] {
        let mut s = AppState::default();
        s.shell.location = Location::new(route);
        let h = Headless::new(s, root, (500.0, 400.0));
        assert_eq!(
            h.find_key("root").unwrap()["rect"],
            serde_json::json!([0.0, 0.0, 500.0, 400.0])
        );
    }
}

#[test]
fn first_load_is_pending_until_its_diff() {
    let mut s = AppState::default();
    feed(&mut s, PageLoadEvent::Page(data(DiffMode::Range)));
    assert!(s.page.pending && !s.page.ready);
    feed(&mut s, PageLoadEvent::Diff(payload("a", "b", 1, "t1")));
    assert!(!s.page.pending && s.page.ready);
    assert_eq!(s.page.diff.mode, DiffMode::Range);
    assert_eq!(s.page.threads_version, 1);
}

#[test]
fn reload_done_resolves_successfully_if_the_stream_ends_or_fails_without_diff() {
    for end in [Ok(None), Err(sloppy_core::Error::Other("stream interrupted".into()))] {
        let mut s = AppState::default();
        s.page.pending = true;
        let (done, rx) = oneshot::channel();
        s.shell.waiters.push(done);
        apply(&mut s, &mut Tx::default(), vec![end]);
        assert_eq!(rx.now_or_never(), Some(Ok(())), "completion is not cancellation");
        assert!(!s.page.pending);
    }
}

/// D1-R61 "again": the same location (a tab switch in between) shows no pending state, and same()
/// keeps the shown files and version when the range is unchanged; Fresh keeps the Diff's timing.
#[test]
fn again_keeps_files_and_never_pends() {
    let mut s = AppState::default();
    feed(&mut s, PageLoadEvent::Page(data(DiffMode::Range)));
    feed(&mut s, PageLoadEvent::Diff(payload("a", "b", 1, "t1")));
    s.shell.location = loc("/?view=guide&ask=x");
    feed(&mut s, PageLoadEvent::Page(data(DiffMode::Range)));
    assert!(!s.page.pending);
    feed(&mut s, PageLoadEvent::Diff(payload("a", "b", 2, "t2")));
    assert_eq!(s.page.diff.payload.files_version, 1, "same range: files kept");
    assert_eq!(s.page.diff.payload.timing, "t2");
    feed(&mut s, PageLoadEvent::Fresh(payload("a", "c", 3, "")));
    assert_eq!(s.page.diff.payload.files_version, 3, "new range: files taken");
    assert_eq!(s.page.diff.payload.timing, "t2", "Fresh keeps the Diff's timing");
    assert_eq!(s.page.threads_version, 3);
}

#[test]
fn a_navigation_swaps_the_location_on_page_and_holds_the_view() {
    let mut s = AppState::default();
    feed(&mut s, PageLoadEvent::Page(data(DiffMode::Range)));
    feed(&mut s, PageLoadEvent::Diff(payload("a", "b", 1, "")));
    s.shell.location = loc("/?view=guide");
    s.shell.navigating_to = Some(loc("/?to=x&view=files"));
    feed(&mut s, PageLoadEvent::Page(data(DiffMode::Range)));
    assert_eq!(s.shell.location(), &loc("/?to=x&view=files"));
    assert!(!s.shell.navigation_pending());
    assert!(s.page.pending);
    assert_eq!(s.page.held, View::Guide);
}

#[test]
fn url_starts_from_the_navigation_in_flight() {
    let mut shell = Shell {
        location: loc("/?repo=r&from=a&to=b&view=guide&ask=t"),
        ..Default::default()
    };
    assert_eq!(
        shell.url(&[("from", None)], false),
        loc("/?repo=r&to=b&view=guide&ask=t")
    );
    assert_eq!(
        shell.url(&[("branch", Some("x"))], true),
        loc("/?repo=r&view=guide&ask=t&branch=x")
    );
    shell.navigating_to = Some(loc("/?repo=r&commit=c"));
    assert_eq!(
        shell.url(&[("view", Some("files"))], false),
        loc("/?repo=r&commit=c&view=files")
    );
}

/// GAP(D1-WP3-2) ruling: a Redirect keeps view, changes and ask; the Redirect's own keys win.
#[test]
fn redirect_lays_over_the_current_location() {
    sloppy_core::init_for_tests();
    let h = crate::testing::Headless::new(AppState::default(), root, (400.0, 300.0));
    let mut s = AppState::default();
    s.shell.connect(Bridge::for_test(h.updates()), || true);
    s.shell.navigating_to = Some(loc("/?repo=r&branch=main&commits=a..b&view=guide&changes=lines&ask=t"));
    let to = loc("/?repo=r&commit=c1&on=main");
    feed(&mut s, PageLoadEvent::Redirect(to));
    assert_eq!(
        s.shell.navigating_to(),
        Some(&loc("/?repo=r&view=guide&changes=lines&ask=t&commit=c1&on=main"))
    );
}

#[test]
fn url_view_maps_old_and_pr_only_values() {
    assert_eq!(url_view(&loc("/?view=explainer"), DiffMode::Range), View::Files);
    assert_eq!(url_view(&loc("/?view=overview"), DiffMode::Range), View::Files);
    assert_eq!(url_view(&loc("/"), DiffMode::Pr), View::Overview);
    assert_eq!(url_view(&loc("/?view=guide"), DiffMode::Pr), View::Guide);
    // the dropped map view
    assert_eq!(url_view(&loc("/?view=map"), DiffMode::Range), View::Files);
    assert_eq!(url_view(&loc("/?view=map"), DiffMode::Pr), View::Files);
}

/// Where the app is is stored once it's there, and the next open starts from it; /theme and a place still loading
/// aren't stored.
#[test]
fn the_last_location_is_kept_for_the_next_open() {
    sloppy_core::init_for_tests();
    let at = "/agents?repo=%2Fr%2Fdemo&session=abc";
    let mut s = AppState::default();
    s.shell.location = Location::parse_href(at).unwrap();
    keep_location(&s);
    s.shell.location = Location::new(Route::Theme);
    keep_location(&s);
    s.shell.location = Location::default();
    s.shell.navigating_to = Some(Location::parse_href("/?repo=%2Fr%2Fother").unwrap());
    keep_location(&s);
    let mut next = AppState::default();
    restore_location(&mut next);
    assert_eq!(next.shell.location.to_href(), at);
}
