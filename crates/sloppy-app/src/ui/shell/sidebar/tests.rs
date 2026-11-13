use super::*;

fn input(total: f32) -> GeoIn {
    GeoIn {
        total,
        char_px: 7.5,
        layout: Layout::Unified,
        chars: 100,
        aside: true,
        panel: false,
        panel_width: None,
        stored: None,
        default_width: 272.0,
        docked: false,
        folded: false,
        opened: false,
    }
}

#[test]
fn caps() {
    assert_eq!(column_cap(Layout::Unified, Width::Max, false), Cap::Narrow);
    assert_eq!(column_cap(Layout::Split, Width::Max, false), Cap::Wide);
    assert_eq!(column_cap(Layout::Unified, Width::Max, true), Cap::Wide);
    assert_eq!(column_cap(Layout::Unified, Width::Full, true), Cap::Full);
    assert_eq!(column_cap(Layout::Split, Width::Full, false), Cap::Full);
}

#[test]
fn diff_width_caps_at_the_column() {
    assert_eq!(diff_width(Layout::Unified, 100, 7.5), 750.0 + 156.0);
    assert_eq!(diff_width(Layout::Split, 100, 7.5), 1500.0 + 182.0);
    assert_eq!(diff_width(Layout::Unified, 200, 7.5), 960.0);
    assert_eq!(diff_width(Layout::Split, 200, 7.5), 1920.0);
}

#[test]
fn wide_window_keeps_the_sidebar() {
    // diff_min = 906 + 16 = 922
    let g = geometry(&input(1600.0));
    assert!(!g.narrow && !g.rail && !g.crowded);
    assert_eq!((g.left, g.width, g.max, g.right), (272.0, 272.0, 678.0, 0.0));
    assert_eq!(g.expanded, 272.0);
}

#[test]
fn narrow_window_folds_into_the_rail() {
    let g = geometry(&input(1000.0));
    assert!(g.narrow && g.rail && g.collapsed && !g.open);
    assert_eq!((g.left, g.width, g.expanded), (RAIL, 200.0, 272.0));
    let open = geometry(&GeoIn {
        opened: true,
        ..input(1000.0)
    });
    assert!(open.open && !open.collapsed);
    // docked keeps it open against the diff's width
    let docked = geometry(&GeoIn {
        docked: true,
        ..input(1000.0)
    });
    assert!(docked.keep_open && !docked.rail);
    assert_eq!(docked.left, 200.0);
}

#[test]
fn folded_by_hand_with_room() {
    let g = geometry(&GeoIn {
        folded: true,
        ..input(1600.0)
    });
    assert!(g.rail && !g.narrow);
    assert_eq!(g.left, RAIL);
}

#[test]
fn panel_takes_room_and_crowds_the_dock() {
    // crowded: 1400 - 922 - 360 = 118 < 200
    let i = GeoIn {
        panel: true,
        docked: true,
        ..input(1400.0)
    };
    let g = geometry(&i);
    assert!(g.crowded && !g.keep_open && g.rail);
    let max = 1400.0 - 922.0 - RAIL;
    assert_eq!(g.panel_max, max);
    assert_eq!((g.panel_size, g.right, g.room), (max, max, 1400.0 - max));
    // the bound width clamps to [360, panel_max]
    assert_eq!(
        geometry(&GeoIn {
            panel_width: Some(100.0),
            ..i
        })
        .panel_size,
        360.0
    );
    assert_eq!(
        geometry(&GeoIn {
            panel_width: Some(2000.0),
            ..i
        })
        .panel_size,
        max
    );
}

#[test]
fn stored_width_clamps_between_min_and_max() {
    assert_eq!(
        geometry(&GeoIn {
            stored: Some(50.0),
            ..input(1600.0)
        })
        .width,
        200.0
    );
    assert_eq!(
        geometry(&GeoIn {
            stored: Some(900.0),
            ..input(1600.0)
        })
        .width,
        678.0
    );
    let none = geometry(&GeoIn {
        aside: false,
        ..input(1600.0)
    });
    assert_eq!(none.left, 0.0);
    // before the first layout nothing is narrow
    let zero = geometry(&input(0.0));
    assert!(!zero.narrow && !zero.crowded && !zero.rail);
}
