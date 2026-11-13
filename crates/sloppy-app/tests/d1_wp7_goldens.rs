//! owner: D1-WP7 — 10 §9.5 goldens: list_nav, current_index

use rune::{Key, KeyEvent, Mods};
use sloppy_app::ui::shell::{ListNav, current_index, list_nav};

/// list-nav.test.ts `press`: (moved, entered, consumed); moved is -1 when nothing moved.
fn press(key: Key, active: usize, count: usize) -> (i64, bool, bool) {
    let (mut moved, mut entered) = (-1i64, false);
    let consumed = list_nav(
        &KeyEvent {
            key,
            mods: Mods::default(),
        },
        ListNav {
            active,
            count,
            list_key: None,
            on_move: &mut |i| moved = i as i64,
            on_enter: &mut || entered = true,
        },
    );
    (moved, entered, consumed)
}

#[test]
fn list_nav_arrows_move_and_wrap() {
    assert_eq!(press(Key::Down, 0, 3).0, 1);
    assert_eq!(press(Key::Down, 2, 3).0, 0);
    assert_eq!(press(Key::Up, 0, 3).0, 2);
    let (moved, _, consumed) = press(Key::Down, 0, 0);
    assert_eq!((moved, consumed), (-1, true));
}

#[test]
fn list_nav_enter_picks_other_keys_pass() {
    let (_, entered, consumed) = press(Key::Enter, 0, 0);
    assert_eq!((entered, consumed), (true, true));
    assert_eq!(press(Key::Text("a".into()), 0, 3), (-1, false, false));
}

#[test]
fn current_index_last_scrolled_up_to_the_line() {
    assert_eq!(current_index(&[-800.0, -100.0, 110.0, 600.0], 120.0, None), 2);
    assert_eq!(current_index(&[-800.0, -100.0, 400.0, 900.0], 120.0, None), 1);
}

#[test]
fn current_index_first_until_one_reaches_the_line() {
    assert_eq!(current_index(&[300.0, 900.0], 120.0, None), 0);
}

#[test]
fn current_index_skips_missing() {
    assert_eq!(current_index(&[f32::NAN, 300.0], 120.0, None), 1);
    assert_eq!(current_index(&[f32::NAN, f32::NAN], 120.0, None), -1);
    assert_eq!(current_index(&[], 120.0, None), -1);
}

#[test]
fn current_index_at_end_prefers_the_jump_target_on_screen() {
    let tops = [-400.0, 100.0, 500.0, 700.0];
    assert_eq!(current_index(&tops, 120.0, Some((900.0, 2))), 2);
    assert_eq!(current_index(&tops, 120.0, Some((900.0, 0))), 1);
    assert_eq!(current_index(&tops, 120.0, Some((900.0, -1))), 1);
    assert_eq!(
        current_index(&[-400.0, 100.0, 500.0, 1000.0], 120.0, Some((900.0, 3))),
        1
    );
}
