//! owner: INT — the page on fixtures (gaps/INT-fixtures.md): the fake `load_page` (moved from `fake/page.rs`), and
//! `router::fixture_cases` (10 §9.6 Reload and the load driver, crate-private state, so they live in router.rs).

use futures::StreamExt;
use sloppy_app::nav::{DiffRequest, PageLoadEvent};
use sloppy_app::ui::shell::router::fixture_cases as cases;

#[tokio::test]
async fn page_diff_fresh() {
    sloppy_core::fixtures::enable();
    let req = DiffRequest {
        repo: "/fake".into(),
        inputs: Default::default(),
        mode: sloppy_core::types::DiffMode::Range,
        change_mode: Default::default(),
        force: true,
    };
    let events: Vec<_> = sloppy_app::page::load_page(req).map(|e| e.unwrap()).collect().await;
    assert_eq!(events.len(), 3);
    assert!(matches!(events[0], PageLoadEvent::Page(_)));
    let PageLoadEvent::Diff(d) = &events[1] else {
        panic!("the second event is Diff")
    };
    assert!(!d.files.is_empty());
    assert!(matches!(events[2], PageLoadEvent::Fresh(_)));
}

#[test]
fn invalidate_never_pends_and_resolves_on_the_new_diff() {
    cases::invalidate_never_pends_and_resolves_on_the_new_diff();
}

#[test]
fn a_working_tree_change_reloads_its_diff_and_once_more_for_one_meanwhile() {
    cases::a_working_tree_change_reloads_its_diff_and_once_more_for_one_meanwhile();
}

#[test]
fn a_navigation_in_between_resolves_it() {
    cases::a_navigation_in_between_resolves_it();
}

#[test]
fn a_view_or_chat_change_loads_nothing() {
    cases::a_view_or_chat_change_loads_nothing();
}

#[test]
fn reload_restores_chat_once() {
    cases::reload_restores_chat_once();
}

#[test]
fn theme_and_back() {
    cases::theme_and_back();
}
