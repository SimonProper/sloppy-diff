use rune::{Cx, col, el, row};
use sloppy_core::types::FoundRepo;

use super::*;
use crate::testing::Headless;
use crate::ui::visual::space::EDGE;

const W: f32 = 900.0;
const PATH: &str = "/Users/me/code/web/src/routes/workspace/[workspace_id]/reports/(pages)/config/csv/handler";

/// The list at the window's right edge (where 44.png's tooltip ran off), under a root that draws the app's tips.
fn view(s: &AppState, _: &mut Cx<AppState>) -> El {
    s.actions.begin_frame();
    if s.shell.pickers.repo_lists.is_empty() {
        // before `start` connects the bridge
        return el();
    }
    let props = RepoListProps {
        current: String::new(),
        on_pick: Rc::new(|_, _, _| {}),
        height: 320.0,
    };
    let dialog = col()
        .key("dialog")
        .w(400.0)
        .child(repo_list(s, s.shell.bridge(), "t", props));
    col()
        .key("root")
        .w_full()
        .h_full()
        .child(row().w_full().pr(EDGE).child(el().grow(1.0)).child(dialog))
        .children(tip::layer())
}

fn start() -> Headless<AppState> {
    sloppy_core::init_for_tests();
    let repo = FoundRepo {
        path: PATH.into(),
        name: "handler".into(),
        branch: None,
        active: None,
        remote: None,
    };
    let mut st = RepoListState {
        mounted: true,
        ..RepoListState::default()
    };
    st.scan.current = Some(Scan {
        home: "/Users/me".into(),
        roots: vec!["/Users/me".into()],
        repos: vec![repo],
        scanned_at: String::new(),
        ms: 0,
        folders: 0,
        truncated: false,
    });
    let mut s = AppState::default();
    s.shell.pickers.repo_lists.insert("t".into(), st);
    let mut h = Headless::new(AppState::default(), view, (W, 600.0));
    let b = Bridge::for_test(h.updates());
    h.rt.update(move |st, _| {
        *st = s;
        st.shell.connect(b, || true);
    });
    for _ in 0..4 {
        h.frame();
    }
    h
}

fn rect(h: &Headless<AppState>, key: &str) -> [f32; 4] {
    h.rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("no {key}"))
        .rect
}

/// 45.png: a path too long for its row is cut from the start, so it ends inside the row and its file name shows.
#[test]
fn a_long_repo_path_ends_inside_its_row() {
    let h = start();
    let row = rect(&h, "repo-list/t/list/0");
    let shown = "~/code/web/src/routes/workspace/[workspace_id]/reports/(pages)/config/csv/handler";
    let els = h.rt.elements();
    let path = els.iter().find(|e| e.text.as_deref() == Some(shown)).expect("the path");
    assert!(
        path.rect[0] + path.rect[2] <= row[0] + row[2] + 0.5,
        "{:?} past {row:?}",
        path.rect
    );
    // cut (its tooltip only shows then), keeping at least "…handler"
    assert_eq!(path.help.as_deref(), Some(shown));
    assert!(
        path.rect[2] >= rune::text::advance("…handler", SMALL_10_5.mono()),
        "{:?}",
        path.rect
    );
}

/// 44.png: Choose folder… sits as far from the bottom edge as from the right, and the footer text starts that far in.
#[test]
fn the_footer_insets_match() {
    let h = start();
    let d = rect(&h, "dialog");
    let c = rect(&h, "repo-list/t/choose");
    let els = h.rt.elements();
    let found = els
        .iter()
        .find(|e| e.text.as_deref().is_some_and(|t| t.starts_with("1 found in")))
        .expect("the footer text");
    let right = d[0] + d[2] - (c[0] + c[2]);
    let bottom = d[1] + d[3] - (c[1] + c[3]);
    assert!((right - bottom).abs() < 0.5, "right {right} bottom {bottom}");
    assert!(
        (found.rect[0] - d[0] - right).abs() < 0.5,
        "text at {} right {right}",
        found.rect[0] - d[0]
    );
}

/// 44.png: the button's tooltip stays EDGE inside the window.
#[test]
fn the_folder_tip_stays_inside_the_window() {
    let mut h = start();
    let c = rect(&h, "repo-list/t/choose");
    h.rt.pointer_move(c[0] + c[2] / 2.0, c[1] + c[3] / 2.0);
    for _ in 0..4 {
        h.frame();
    }
    let tip = rect(&h, "app-tip");
    assert!(tip[0] + tip[2] <= W - EDGE + 0.5, "{tip:?}");
    assert!(tip[0] >= EDGE && tip[1] + tip[3] <= 600.0 - EDGE, "{tip:?}");
}
