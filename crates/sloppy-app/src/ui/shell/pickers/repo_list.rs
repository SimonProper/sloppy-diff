//! owner: D1-WP7 — 10 §6.11 R109, D1-R31, §7.9: RepoList

use std::path::{Path, PathBuf};
use std::rc::Rc;

use rune::{El, FileDialogOptions, ScrollSpec, TextEdit, TextStyle, Tx, col, el, row, text, text_input};
use sloppy_core::types::Scan;

use super::{SMALL_10_5, ago, badge, empty_note, press_enter, rule};
use crate::AppState;
use crate::bridge::{Bridge, Query};
use crate::repos::{get_repos, pick_repo, rescan_repos};
use crate::ui::shell::list_nav::{ListNav, list_nav};
use crate::ui::visual::primitives::button::disabled;
use crate::ui::visual::primitives::tip::{self, tip};
use crate::ui::visual::space;
use crate::ui::visual::theme::Radius;
use crate::ui::visual::{Icon, Look, Size, Spinner, Variant, button, icon, path_text, spinner, t, ty};

type OnPick = Rc<dyn Fn(&mut AppState, &mut Tx, String)>;

/// One RepoList's state.
#[derive(Default)]
pub struct RepoListState {
    pub(crate) scan: Query<Scan>,
    /// the filter field; `query.text` is the query
    pub(crate) query: TextEdit,
    pub(crate) active: usize,
    pub(crate) problem: String,
    pub(crate) picking: bool,
    /// set on the first layout, which starts the first `refresh()` (the old onMount)
    pub(crate) mounted: bool,
    /// `on_pick` for the folder picked in the dialog, until `pick_repo` answers
    pub(crate) pending: Option<OnPick>,
}

pub struct RepoListProps {
    pub current: String,
    pub on_pick: Rc<dyn Fn(&mut AppState, &mut Tx, String)>,
    /// list max height: 320, the error page 384
    pub height: f32,
}

/// `~` for a path under the scan's home.
pub(crate) fn short(scan: Option<&Scan>, path: &str) -> String {
    match scan.and_then(|s| path.strip_prefix(&format!("{}/", s.home))) {
        Some(rest) => format!("~/{rest}"),
        None => path.to_owned(),
    }
}

/// D1-R109: the repos matching the filter.
pub(crate) fn filtered<'a>(scan: Option<&'a Scan>, query: &str) -> Vec<&'a sloppy_core::types::FoundRepo> {
    let q = query.trim().to_lowercase();
    scan.map_or(&[][..], |s| &s.repos)
        .iter()
        .filter(|r| {
            q.is_empty()
                || format!("{} {}", r.name, short(scan, &r.path))
                    .to_lowercase()
                    .contains(&q)
        })
        .collect()
}

/// Enter with no row: a typed path opens even when the scan didn't find it (`~` expanded once
/// there is a scan).
pub(crate) fn typed_path(home: Option<&str>, query: &str) -> Option<String> {
    let typed = query.trim();
    match (typed.strip_prefix('~'), home) {
        (Some(rest), Some(home)) => Some(format!("{home}{rest}")),
        _ if typed.starts_with('/') || typed.starts_with('~') => Some(typed.to_owned()),
        _ => None,
    }
}

/// D1-R31: the dialog's start, the first existing of `parent(near)`, `near` and home.
fn dialog_start(near: &str) -> PathBuf {
    let near = Path::new(near);
    [near.parent(), Some(near)]
        .into_iter()
        .flatten()
        .find(|p| !p.as_os_str().is_empty() && p.exists())
        .map_or_else(sloppy_core::paths::home, Path::to_path_buf)
}

fn state<'a>(s: &'a mut AppState, id: &str) -> &'a mut RepoListState {
    s.shell.pickers.repo_lists.entry(id.to_owned()).or_default()
}

/// refresh(force): `get_repos`, or `rescan_repos` when forced.
fn refresh(s: &mut AppState, b: &Bridge<AppState>, id: &str, force: bool) {
    let st = state(s, id);
    st.scan.loading = true;
    st.problem.clear();
    let id = id.to_owned();
    b.command(
        async move { if force { rescan_repos().await } else { get_repos().await } },
        move |s, _, r| {
            let st = state(s, &id);
            match r {
                Ok(scan) => Bridge::<AppState>::set(&mut st.scan, scan),
                Err(e) => {
                    st.problem = e.to_string();
                    st.scan.loading = false;
                }
            }
        },
    );
}

/// Choose folder: the native dialog, then `pick_repo` (D1-R31).
fn choose_folder(s: &mut AppState, tx: &mut Tx, b: &Bridge<AppState>, id: &str, current: &str, on_pick: &OnPick) {
    let st = state(s, id);
    st.picking = true;
    st.problem.clear();
    let options = FileDialogOptions {
        title: "Choose a git repository".into(),
        directory: Some(dialog_start(current)),
        ..FileDialogOptions::default()
    };
    // POST-V1(PV4): the Linux portal may ignore `directory` (03 §F R20)
    let (b, id, on_pick) = (b.clone(), id.to_owned(), on_pick.clone());
    tx.open_folder(options, move |s: &mut AppState, answer, _: &mut Tx| {
        let st = state(s, &id);
        match answer {
            Ok(Some(folder)) => {
                st.pending = Some(on_pick);
                b.command(pick_repo(folder), move |s, tx, r| {
                    let st = state(s, &id);
                    st.picking = false;
                    let pending = st.pending.take();
                    match r {
                        Ok(repo) => {
                            if let Some(on_pick) = pending {
                                on_pick(s, tx, repo);
                            }
                        }
                        Err(e) => st.problem = e.to_string(),
                    }
                });
            }
            Ok(None) => st.picking = false,
            Err(e) => {
                st.picking = false;
                st.problem = e.to_string();
            }
        }
    });
}

/// The footer's padding on every side (44.png).
pub(crate) const FOOTER_INSET: f32 = 8.0;

pub fn repo_list(s: &AppState, b: &Bridge<AppState>, id: &str, p: RepoListProps) -> El {
    let t = t();
    let fallback = RepoListState::default();
    let st = s.shell.pickers.repo_lists.get(id).unwrap_or(&fallback);
    let key = format!("repo-list/{id}");
    let list_key = format!("{key}/list");
    let scan = st.scan.current.as_ref();
    let repos = filtered(scan, &st.query.text);
    let paths: Rc<Vec<String>> = Rc::new(repos.iter().map(|r| r.path.clone()).collect());

    let field = {
        let (id, list_key, on_pick, home) = (
            id.to_owned(),
            list_key.clone(),
            p.on_pick.clone(),
            scan.map(|s| s.home.clone()),
        );
        let (edit_id, change_id) = (id.clone(), id.clone());
        text_input(&st.query, ty::ROW)
            .single_line()
            .key(format!("{key}/filter#field"))
            .label("Repository")
            .role("combobox")
            .placeholder("Filter repositories, or type a path", t.faint)
            .py(space::centre_y(28.0, ty::ROW))
            .px(2.0)
            .grow(1.0)
            .min_w(0.0)
            .on_edit(move |s: &mut AppState| &mut state(s, &edit_id).query)
            .on_input_change(move |s: &mut AppState, _: &mut Tx| state(s, &change_id).active = 0)
            .on_input_key(move |s: &mut AppState, ev, tx| {
                let st = state(s, &id);
                let (mut moved, mut entered) = (None, false);
                let used = list_nav(
                    ev,
                    ListNav {
                        active: st.active,
                        count: paths.len(),
                        list_key: Some(&list_key),
                        on_move: &mut |i| moved = Some(i),
                        on_enter: &mut || entered = true,
                    },
                );
                if let Some(i) = moved {
                    st.active = i;
                    tx.scroll_into_view_in(list_key.clone(), format!("{list_key}/{i}"));
                }
                if entered {
                    let pick = paths
                        .get(st.active)
                        .cloned()
                        .or_else(|| typed_path(home.as_deref(), &st.query.text));
                    if let Some(path) = pick {
                        on_pick(s, tx, path);
                    }
                }
                used
            })
    };
    let header = row()
        .padding(8.0)
        .gap(8.0)
        .center_y()
        .child(icon(Icon::Search, 14.0, t.faint).ml(4.0))
        .child(field);

    let mut list = col()
        .key(list_key.clone())
        .role("listbox")
        .label("Repositories")
        .max_h(p.height)
        .scroll(ScrollSpec { stick_bottom: false })
        .padding(4.0);
    // scanning from the start, so the first paint says it is looking, not that nothing was found
    if scan.is_none() && (st.scan.loading || !st.mounted) {
        list = list.child(
            row()
                .w_full()
                .py(32.0)
                .px(12.0)
                .center()
                .gap(8.0)
                .child(spinner(Spinner::Accent, 12.0))
                .child(text("Looking for git repositories…").font(ty::UI).color(t.muted)),
        );
    } else if repos.is_empty() {
        let q = st.query.text.trim();
        list = list.child(empty_note(if q.starts_with('/') || q.starts_with('~') {
            press_enter("open", q)
        } else if !q.is_empty() {
            text("No repository matches").font(ty::UI).color(t.muted)
        } else {
            text("No git repositories found").font(ty::UI).color(t.muted)
        }));
    }
    for (i, repo) in repos.iter().enumerate() {
        let selected = repo.path == p.current;
        let mut name = row().gap(6.0).center_y().child(
            text(repo.name.clone())
                .font(TextStyle {
                    weight: 500.0,
                    ..ty::ROW
                })
                .color(t.fg)
                .truncate()
                .min_w(0.0),
        );
        if let Some(branch) = &repo.branch {
            name = name.child(badge(branch));
        }
        let mut r = row()
            .key(format!("{list_key}/{i}"))
            .role("option")
            .checked(selected)
            .w_full()
            .center_y()
            .gap(10.0)
            .px(10.0)
            .py(6.0)
            .radius(t.radius(Radius::Xl))
            .help(repo.remote.clone().unwrap_or_else(|| repo.path.clone()))
            .child(icon(Icon::Folder, 14.0, if selected { t.accent } else { t.faint }))
            .child(
                col().grow(1.0).min_w(0.0).child(name).child(
                    path_text(&short(scan, &repo.path))
                        .font(SMALL_10_5.mono())
                        .color(t.faint),
                ),
            )
            .child(
                text(repo.active.as_deref().map_or_else(|| "no commits".to_owned(), ago))
                    .font(ty::META.features(ty::TNUM))
                    .color(t.faint),
            );
        if selected {
            r = r.child(icon(Icon::Check, 14.0, t.accent));
        }
        if i == st.active {
            r = r.fill(t.subtle);
        }
        let (hover_id, path, on_pick) = (id.to_owned(), repo.path.clone(), p.on_pick.clone());
        list = list.child(
            r.on_hover(move |s: &mut AppState| state(s, &hover_id).active = i)
                .on_press_tx(move |s: &mut AppState, tx: &mut Tx| on_pick(s, tx, path.clone())),
        );
    }

    let mut out = col().key(key.clone()).w_full().child(header).child(rule()).child(list);
    if !st.problem.is_empty() {
        out = out.child(
            row()
                .items_start()
                .gap(6.0)
                .px(12.0)
                .pb(8.0)
                .child(el().size(6.0, 6.0).mt(6.0).radius(3.0).fill(t.del))
                .child(text(st.problem.clone()).font(ty::UI).color(t.del).min_w(0.0)),
        );
    }

    // the button's gap to the bottom edge is its gap to the right edge, and the text starts as far in (44.png)
    let mut footer = row().padding(FOOTER_INSET).gap(8.0).center_y();
    if let Some(scan) = scan {
        let roots = scan
            .roots
            .iter()
            .map(|r| short(Some(scan), r))
            .collect::<Vec<_>>()
            .join(", ");
        let found = format!(
            "{} found in {roots}{}",
            scan.repos.len(),
            if scan.truncated { " (stopped early)" } else { "" }
        );
        let scanning = st.scan.loading;
        let rescan = text(if scanning { "Scanning…" } else { "Rescan" })
            .font(ty::META)
            .color(t.muted)
            .key(format!("{key}/rescan"))
            .role("button");
        let rescan = if scanning {
            rescan.disabled(true).opacity(0.5)
        } else {
            let (b, id) = (b.clone(), id.to_owned());
            rescan
                .hover_group()
                .group_color(t.accent)
                .on_press_tx(move |s: &mut AppState, _: &mut Tx| refresh(s, &b, &id, true))
        };
        footer = footer
            .child(
                text(found)
                    .font(ty::META)
                    .color(t.faint)
                    .truncate()
                    .min_w(0.0)
                    .help(format!("Scanned {roots}")),
            )
            .child(rescan);
    }
    let look = Look {
        variant: Variant::Ghost,
        size: Size::Xs,
        ..Look::default()
    };
    let mut choose = tip::<AppState>(
        button(look),
        &format!("{key}/choose"),
        "Open your system's folder dialog",
    );
    choose = if st.picking {
        choose
            .child(spinner(Spinner::Accent, 12.0))
            .child(look.label("Waiting for the dialog…"))
    } else {
        let (b, id, current, on_pick) = (b.clone(), id.to_owned(), p.current.clone(), p.on_pick.clone());
        choose
            .child(look.label("Choose folder…"))
            .on_press_tx(move |s: &mut AppState, tx: &mut Tx| {
                tip::hide();
                choose_folder(s, tx, &b, &id, &current, &on_pick)
            })
    };
    footer = footer.child(el().grow(1.0)).child(disabled(choose, st.picking));

    let (b, mount_id) = (b.clone(), id.to_owned());
    out.child(rule())
        .child(footer)
        // the old onMount: the first layout starts the scan and focuses the filter
        .on_layout_tx(move |s: &mut AppState, _, tx: &mut Tx| {
            let st = state(s, &mount_id);
            if st.mounted {
                tx.live_only();
                return;
            }
            st.mounted = true;
            st.query.focused = true;
            refresh(s, &b, &mount_id, false);
        })
}

#[cfg(test)]
mod ui_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use sloppy_core::types::FoundRepo;

    fn scan() -> Scan {
        let repo = |path: &str, name: &str| FoundRepo {
            path: path.into(),
            name: name.into(),
            branch: None,
            active: None,
            remote: None,
        };
        Scan {
            home: "/Users/me".into(),
            roots: vec!["/Users/me".into()],
            repos: vec![repo("/Users/me/code/alpha", "alpha"), repo("/srv/beta", "beta")],
            scanned_at: String::new(),
            ms: 0,
            folders: 0,
            truncated: false,
        }
    }

    #[test]
    fn short_filter_and_typed_paths() {
        let s = scan();
        assert_eq!(short(Some(&s), "/Users/me/code/alpha"), "~/code/alpha");
        assert_eq!(short(Some(&s), "/Users/meow"), "/Users/meow");
        assert_eq!(short(None, "/Users/me/x"), "/Users/me/x");
        assert_eq!(filtered(Some(&s), " ~/CODE ").len(), 1);
        assert_eq!(filtered(Some(&s), "").len(), 2);
        assert!(filtered(None, "").is_empty());
        assert_eq!(typed_path(Some("/Users/me"), " ~/x "), Some("/Users/me/x".into()));
        assert_eq!(typed_path(None, "~/x"), Some("~/x".into()));
        assert_eq!(typed_path(Some("/Users/me"), "/abs"), Some("/abs".into()));
        assert_eq!(typed_path(Some("/Users/me"), "rel"), None);
    }
}
