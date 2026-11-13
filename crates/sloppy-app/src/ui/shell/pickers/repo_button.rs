//! owner: D1-WP7 — 10 §6.11 R110, §7.9: RepoButton

use std::rc::Rc;

use rune::{El, TextStyle, Tx, text};
use sloppy_core::types::repo_name;

use super::repo_list::{RepoListProps, repo_list};
use crate::AppState;
use crate::bridge::Bridge;
use crate::nav::{Location, Route};
use crate::ui::shell::router::Nav;
use crate::ui::visual::theme::Radius;
use crate::ui::visual::{Icon, Look, PopoverProps, Size, button, icon, popover, popover_panel, t, ty};

/// The RepoList id inside the popover.
const LIST: &str = "repo-button";

/// The mode bar's repo trigger + RepoList popover; picking navigates to `Location { repo: path }`.
pub fn repo_button(s: &AppState, b: &Bridge<AppState>, main: &str) -> El {
    let t = t();
    let open = s.shell.pickers.repo_button_open;
    let set_open: Rc<dyn Fn(&mut AppState, &mut Tx, bool)> = Rc::new(|s, _, open| {
        s.shell.pickers.repo_button_open = open;
        // a closed list forgets its filter; the next open mounts (and scans) again
        s.shell.pickers.repo_lists.remove(LIST);
    });
    let mut props = PopoverProps::new("repo-button", open, set_open);
    props.panel = popover_panel().w(512.0).clip_rounded(t.radius(Radius::Xxl));
    let look = Look {
        size: Size::Lg,
        pressed: open,
        ..Look::default()
    };
    let trigger = |_| {
        button(look)
            .max_w(176.0)
            .help(main.to_owned())
            .child(icon(Icon::Folder, 14.0, t.faint))
            .child(
                text(repo_name(main).to_owned())
                    .font(TextStyle {
                        weight: 500.0,
                        ..ty::ROW
                    })
                    .color(t.fg)
                    .truncate()
                    .min_w(0.0),
            )
    };
    let (repo, nav_b) = (main.to_owned(), b.clone());
    let on_pick: Rc<dyn Fn(&mut AppState, &mut Tx, String)> = Rc::new(move |s, tx, path| {
        s.shell.pickers.repo_button_open = false;
        s.shell.pickers.repo_lists.remove(LIST);
        // a new repo starts from a clean comparison
        if path != repo {
            let mut to = Location::new(Route::Diff);
            to.set("repo", &path);
            s.shell.navigate(to, Nav::default(), &nav_b, tx);
        }
    });
    popover(props, trigger, || {
        repo_list(
            s,
            b,
            LIST,
            RepoListProps {
                current: main.to_owned(),
                on_pick,
                height: 320.0,
            },
        )
    })
}
