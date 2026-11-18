//! owner: D7-WP6 — 70 §7.2–7.3: PrList and PrSkeleton (Headless).

use std::rc::Rc;

use rune::{Cx, El};
use sloppy_app::AppState;
use sloppy_app::bridge::Bridge;
use sloppy_app::nav::{Location, Route};
use sloppy_app::testing::Headless;
use sloppy_app::ui::pr::{ListSel, PrListProps, pr_list, pr_skeleton};
use sloppy_core::types::{MyReview, PrSummary, PrView, ReviewDecision};

fn summary(number: u64, title: &str, author: &str) -> PrSummary {
    PrSummary {
        number,
        title: title.into(),
        author: author.into(),
        head_ref_name: format!("feat-{number}"),
        base_ref_name: "main".into(),
        is_draft: false,
        updated_at: "2026-11-01T10:00:00Z".into(),
        review_decision: None,
        mine: false,
        requested: false,
        reviewed: None,
        stack: None,
    }
}

fn prs() -> Vec<PrSummary> {
    let mut a = summary(7, "Fix the cart", "ada");
    a.requested = true;
    a.review_decision = Some(ReviewDecision::Approved);
    let mut b = summary(12, "Draft idea", "me");
    b.mine = true;
    b.is_draft = true;
    let mut c = summary(30, "Rename things", "bob");
    c.reviewed = Some(MyReview::ChangesRequested);
    vec![a, b, c]
}

thread_local! {
    static LIST: std::cell::RefCell<Option<Option<Vec<PrSummary>>>> = const { std::cell::RefCell::new(None) };
    static COMPACT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static WIDTH: std::cell::Cell<f32> = const { std::cell::Cell::new(900.0) };
    static TREE: std::cell::RefCell<String> = std::cell::RefCell::new("wt-12".into());
}

fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    LIST.with_borrow(|l| {
        let prs = l.as_ref().map(|o| o.as_deref());
        let compact = COMPACT.get();
        let props = PrListProps {
            prs,
            href: Rc::new(|n| {
                let mut l = Location::new(Route::Diff);
                l.set("repo", "/nowhere");
                l.set("pr", &n.to_string());
                l
            }),
            compact,
            sticky_top: 0.0,
            current: Some(30),
            worktree: Rc::new(|n| (n == 12).then(|| TREE.with_borrow(Clone::clone))),
        };
        let which = if compact { ListSel::Sidebar } else { ListSel::Main };
        rune::row().child(rune::col().w(WIDTH.get()).h(800.0).child(pr_list(s, cx, which, props)))
    })
}

fn boot(list: Option<Option<Vec<PrSummary>>>, compact: bool) -> Headless<AppState> {
    sloppy_core::init_for_tests();
    LIST.set(list);
    COMPACT.set(compact);
    let mut h = Headless::new(AppState::default(), view, (1000.0, 900.0));
    let b = Bridge::for_test(h.updates());
    h.state_mut().shell.connect(b, || true);
    h.frame();
    h
}

fn press_text(h: &mut Headless<AppState>, label: &str) {
    let tree = h.tree();
    let e = tree["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["text"] == label)
        .cloned()
        .expect(label);
    let r: Vec<f32> = (0..4).map(|i| e["rect"][i].as_f64().unwrap() as f32).collect();
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    h.rt.pointer_down(x, y);
    h.rt.pointer_up(x, y);
    h.frame();
}

/// An update, then two frames: the second view pass sees it.
fn set(h: &mut Headless<AppState>, f: impl FnOnce(&mut AppState) + Send + 'static) {
    h.rt.update(move |s, _| f(s));
    h.frame();
    h.frame();
}

fn has(h: &Headless<AppState>, t: &str) -> bool {
    h.find_text(t).is_some()
}

#[test]
fn loading_failed_and_empty() {
    let h = boot(None, false);
    assert!(has(&h, "Loading pull requests…"));
    let h = boot(Some(None), false);
    let tree = h.tree().to_string();
    assert!(
        tree.contains("Couldn't list pull requests. They need gh, signed in with gh auth login"),
        "{tree}"
    );
    let h = boot(Some(Some(vec![])), false);
    assert!(has(&h, "No open pull requests"));
}

#[test]
fn rows_views_filter_and_keys() {
    let mut h = boot(Some(Some(prs())), false);
    for t in [
        "#7",
        "Fix the cart",
        "approved",
        "draft",
        "your review",
        "you requested changes",
        "⎇ wt-12",
    ] {
        assert!(has(&h, t), "{t}");
    }
    // the main filter takes the focus on mount
    h.frame();
    assert_eq!(h.find_key("pr-list/0/filter#field").unwrap()["focused"], true);
    // To review: only the requested one; the pick is written to the pref
    set(&mut h, |s| s.pr.list.lists[0].view = PrView::Review);
    assert!(has(&h, "Fix the cart") && !has(&h, "Draft idea"));
    set(&mut h, |s| s.pr.list.lists[0].view = PrView::Mine);
    assert!(has(&h, "Draft idea") && !has(&h, "Fix the cart"));
    set(&mut h, |s| s.pr.list.lists[0].view = PrView::All);
    // filtering by branch, then nothing matches
    h.type_text("feat-30");
    h.frame();
    assert!(has(&h, "Rename things") && !has(&h, "Fix the cart"));
    h.type_text("zzz");
    h.frame();
    assert!(has(&h, "No pull requests match"));
    // clear, then ↓ ↓ ↓ wraps to the first, ↵ opens it
    h.rt.update(|s, _| s.pr.list.lists[0].query = Default::default());
    set(&mut h, |s| s.pr.list.lists[0].query.focused = true);
    h.key("down");
    assert_eq!(h.state().pr.list.lists[0].active, 1);
    h.key("down");
    h.key("down");
    assert_eq!(h.state().pr.list.lists[0].active, 0);
    h.key("up");
    assert_eq!(h.state().pr.list.lists[0].active, 2);
    h.key("enter");
    assert_eq!(
        h.state().shell.navigating_to().map(|l| l.param("pr").to_string()),
        Some("30".into())
    );
}

#[test]
fn compact_marks_current_and_shows_time() {
    let h = boot(Some(Some(prs())), true);
    assert!(has(&h, "Filter pull requests") || h.tree().to_string().contains("Filter pull requests"));
    assert!(has(&h, "ada · ") && h.find_key("pr-list/1/rows/2").is_some());
    // the right column is full mode only
    assert!(!has(&h, "your review"));
}

#[test]
fn view_pick_writes_the_pref_for_main_only() {
    let mut h = boot(Some(Some(prs())), false);
    press_text(&mut h, "To review");
    assert_eq!(h.state().pr.list.lists[0].view, PrView::Review);
    assert_eq!(sloppy_core::prefs().get::<PrView>("prs"), Some(PrView::Review));
}

fn skel(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let p = summary(7, "Fix the cart", "ada");
    rune::col()
        .w(900.0)
        .child(pr_skeleton(s, cx, Some(&p)))
        .child(pr_skeleton(s, cx, None))
}

#[test]
fn skeleton_with_and_without_a_summary() {
    sloppy_core::init_for_tests();
    let h = Headless::new(AppState::default(), skel, (1000.0, 900.0));
    assert!(has(&h, "Fix the cart #7"));
    assert!(has(&h, "main ← feat-7"));
    assert_eq!(h.find_key("pr-skeleton").unwrap()["label"], "Loading the pull request");
}

/// User nit (16.png): in the sidebar list every row's title starts at one x, one with a leading space or a long
/// one too, and each four-digit number's column starts at the filter's left edge (the old `w-[5ch] shrink-0`).
#[test]
fn compact_rows_line_up_with_the_filter() {
    let long = "Bug: drop filter values that are no longer there after a reload of the whole page";
    let list = vec![
        summary(2743, " Fix calcFaces assert from bad edge splits", "noj"),
        summary(2740, "Intgrn distribution module slots", "nrin-bit"),
        summary(2734, long, "skog"),
    ];
    let h = boot(Some(Some(list)), true);
    let els = h.rt.elements();
    let x_of = |pick: &dyn Fn(&str) -> bool| -> Vec<f32> {
        els.iter()
            .filter(|e| e.text.as_deref().is_some_and(pick))
            .map(|e| e.rect[0])
            .collect()
    };
    let titles = x_of(&|t| t.starts_with("Fix calcFaces") || t.starts_with("Intgrn") || t.starts_with("Bug: drop"));
    assert_eq!(titles.len(), 3, "trimmed: {titles:?}");
    assert!(titles.iter().all(|x| (x - titles[0]).abs() < 0.5), "one x: {titles:?}");
    let numbers = x_of(&|t| ["#2743", "#2740", "#2734"].contains(&t));
    // the filter's box: the search field around the input (ui-design, 43.png)
    let input = els
        .iter()
        .find(|e| e.key.as_deref() == Some("pr-list/1/filter#field"))
        .unwrap();
    let frame = input.path.rsplit_once("/pr-list/1/filter#field").unwrap().0;
    let filter = els.iter().find(|e| e.path == frame).unwrap().rect;
    for x in numbers {
        assert!(
            (x - filter[0]).abs() < 1.0,
            "the number column at the filter's edge: {x} vs {}",
            filter[0]
        );
    }
}

/// Item 13 (23.png): a compact row with a draft pill and a worktree chip, in the 340 px sidebar. The pill keeps its
/// width and sits 6 px after the title, the chip (at most 160 px) 12 px after the title's column.
#[test]
fn a_compact_row_keeps_its_pill_and_chip_apart() {
    let mut p = summary(
        12,
        "Loads page: a redesign of the whole loads page and its filters",
        "me",
    );
    p.is_draft = true;
    WIDTH.set(340.0);
    TREE.set("feat/sidebar-redesign-with-a-long-name".into());
    let h = boot(Some(Some(vec![p])), true);
    WIDTH.set(900.0);
    TREE.set("wt-12".into());
    let els = h.rt.elements();
    let at = |pick: &dyn Fn(&str) -> bool| {
        els.iter()
            .find(|e| e.text.as_deref().is_some_and(pick))
            .unwrap_or_else(|| panic!("{:?}", els.iter().filter_map(|e| e.text.clone()).collect::<Vec<_>>()))
    };
    let title = at(&|t| t.starts_with("Loads page"));
    let pill = at(&|t| t == "draft");
    let chip = at(&|t| t.starts_with("⎇"));
    let col = els
        .iter()
        .find(|e| e.path.ends_with("rows/0/#1"))
        .expect("the title column")
        .rect;
    let (end, pill_end) = (title.rect[0] + title.rect[2], pill.rect[0] + pill.rect[2]);
    assert!(pill.rect[2] > 28.0, "the pill keeps its width: {:?}", pill.rect);
    assert!(
        (pill.rect[0] - end - 6.0).abs() < 0.5,
        "6 px after the title: {:?} {:?}",
        title.rect,
        pill.rect
    );
    assert!(
        pill_end <= col[0] + col[2] + 0.5,
        "the pill inside its column: {:?} {col:?}",
        pill.rect
    );
    assert!(
        (chip.rect[0] - (col[0] + col[2]) - 12.0).abs() < 0.5,
        "12 px after the column: {col:?} {:?}",
        chip.rect
    );
    assert!(
        chip.rect[2] <= 160.0 && chip.rect[0] + chip.rect[2] <= 340.0,
        "{:?}",
        chip.rect
    );
}

/// A layer of a gh stack says so on its row, and `stack` in the filter finds the stacked ones.
#[test]
fn a_stacked_row_has_its_layer_and_filters() {
    use sloppy_core::types::{PrState, Stack, StackLayer};
    let mut list = prs();
    let layer = |number| StackLayer {
        number,
        head_ref_name: format!("feat-{number}"),
        state: PrState::Open,
        is_draft: false,
    };
    let stack = Stack {
        number: 4,
        base_ref_name: "main".into(),
        layers: vec![layer(7), layer(30)],
    };
    list[0].stack = Some(stack.clone());
    list[2].stack = Some(stack);
    let mut h = boot(Some(Some(list.clone())), false);
    assert!(has(&h, "stack 1/2") && has(&h, "stack 2/2"));
    let shown = sloppy_app::ui::pr::list::shown(&list, PrView::All, " Stack ");
    assert_eq!(shown.iter().map(|p| p.number).collect::<Vec<_>>(), [7, 30]);
    // compact, in the sidebar: the chip is still there beside the title
    COMPACT.set(true);
    WIDTH.set(340.0);
    h.frame();
    h.frame();
    assert!(has(&h, "stack 1/2"));
    WIDTH.set(900.0);
}
