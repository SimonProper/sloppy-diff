use super::*;

// ---------------------------------------------------------------------------------------------
// Actions

pub(super) fn go(s: &mut AppState, tx: &mut Tx, next: &[(&str, Option<&str>)], reset: bool, opts: Nav) {
    let b = s.shell.bridge().clone();
    s.shell.navigate_params(next, reset, opts, &b, tx);
}

pub(super) fn go_to(s: &mut AppState, tx: &mut Tx, to: Location, opts: Nav) {
    let b = s.shell.bridge().clone();
    s.shell.navigate(to, opts, &b, tx);
}

pub(super) const NO_SCROLL: Nav = Nav {
    replace: false,
    no_scroll: true,
};

pub(super) type Params = Vec<(&'static str, Option<String>)>;

/// D1-R76 `commit_params(sha)`.
pub(super) fn commit_params(s: &AppState, sha: &str) -> Params {
    let lane = s.page.diff.payload.lane.as_ref().map(|l| l.name.clone());
    let on = lane.or_else(|| {
        s.shell
            .page_data()
            .map(|d| d.inputs.on.clone())
            .filter(|o| !o.is_empty())
    });
    vec![("commit", Some(sha.to_string())), ("on", on)]
}

pub(super) fn borrowed(p: &Params) -> Vec<(&str, Option<&str>)> {
    p.iter().map(|(k, v)| (*k, v.as_deref())).collect()
}

pub(super) fn go_commit(s: &mut AppState, tx: &mut Tx, sha: &str) {
    let next = commit_params(s, sha);
    go(s, tx, &borrowed(&next), false, Nav::default());
}

/// D1-R66.
pub(crate) fn switch_view(
    s: &mut AppState,
    tx: &mut Tx,
    to: View,
    then: Option<Box<dyn FnOnce(&mut AppState, &mut Tx)>>,
) {
    let Some((view, default_view)) = derive(s).map(|d| (d.view, d.default_view)) else {
        return;
    };
    s.page.scrolled.insert(view, files_host::scroll_y(s));
    // R137 / D3b-R55: a view switch changes the page's FileDiffs
    s.diff.find.sources_version += 1;
    // R125: the spy reads file ids in the Files view only (the files host sets them again)
    if to != View::Files {
        s.page.reading.set_ids(Vec::new());
    }
    let after = match then {
        Some(f) => AfterSwitch::Then(f),
        None => AfterSwitch::Restore(s.page.scrolled.get(&to).copied().unwrap_or(0.0)),
    };
    s.page.after_switch = Some((to, after));
    let v = (to != default_view).then(|| view_name(to));
    go(s, tx, &[("view", v)], false, NO_SCROLL);
}

pub(super) fn reveal_span(s: &mut AppState, tx: &mut Tx, span: &LineSpan) {
    let b = s.shell.bridge().clone();
    crate::ui::chats::reveal(s, &b, tx, span);
}

pub(super) fn reveal_anchor(s: &mut AppState, tx: &mut Tx, a: &Anchor) {
    let b = s.shell.bridge().clone();
    crate::ui::chats::reveal_anchor(s, &b, tx, a);
}

/// D1-R67 `jump_to_hunk`.
pub(crate) fn jump_to_hunk(s: &mut AppState, tx: &mut Tx, id: &str) {
    let files = s.page.diff.payload.files.clone();
    let Some((_, hunk)) = find_hunk(&files, id) else {
        return;
    };
    let span = LineSpan {
        hunk: id.to_string(),
        start: 0,
        end: hunk.lines.len().saturating_sub(1) as u32,
        side: None,
    };
    switch_view(
        s,
        tx,
        View::Files,
        Some(Box::new(move |s, tx| reveal_span(s, tx, &span))),
    );
}

/// D1-R67 `show_in_diff`.
pub(super) fn show_in_diff(s: &mut AppState, tx: &mut Tx, a: &Anchor) {
    match derive(s).map(|d| d.view) {
        Some(View::Files | View::Guide) => reveal_anchor(s, tx, a),
        Some(_) => {
            let a = a.clone();
            switch_view(
                s,
                tx,
                View::Files,
                Some(Box::new(move |s, tx| reveal_anchor(s, tx, &a))),
            );
        }
        None => {}
    }
}

/// D1-R81 `tab`.
pub(super) fn tab_of(mode: DiffMode) -> Tab {
    match mode {
        DiffMode::Pr => Tab::Pr,
        DiffMode::Branch | DiffMode::Commit => Tab::Branch,
        DiffMode::Range => Tab::Range,
        DiffMode::Worktree => Tab::Worktree,
    }
}

/// D1-R82.
pub(crate) fn set_mode(s: &mut AppState, tx: &mut Tx, m: Tab) {
    let Some(d) = derive(s) else { return };
    if m == tab_of(d.mode) {
        return;
    }
    let (main, repo) = (d.main.to_string(), d.data.repo.clone());
    let (own_pr, suggested) = (d.own_pr(), suggested_branch(d.data));
    let range = d.range.map(|r| (r.from.clone(), r.to.clone()));
    match m {
        Tab::Agents => go_to(s, tx, agents_location(&main, &repo, None), Nav::default()),
        Tab::Branch => go(
            s,
            tx,
            &[("branch", Some(&suggested)), ("view", None)],
            true,
            Nav::default(),
        ),
        Tab::Pr if own_pr.is_some() => {
            let n = own_pr.map(|n| n.to_string());
            go(s, tx, &[("pr", n.as_deref()), ("view", None)], true, Nav::default())
        }
        Tab::Range => {
            let (from, to) = range.unwrap_or_else(|| ("HEAD~1".into(), "HEAD".into()));
            let next = [("from", Some(from.as_str())), ("to", Some(to.as_str())), ("view", None)];
            go(s, tx, &next, true, Nav::default())
        }
        _ => go(s, tx, &[("view", None)], true, Nav::default()),
    }
}

/// D1-R83: the value is always written explicitly in the URL.
pub(super) fn set_changes(s: &mut AppState, tx: &mut Tx, m: ChangeMode) {
    let v = match m {
        ChangeMode::Lines => "lines",
        ChangeMode::Tokens => "tokens",
    };
    prefs().set_str(keys::CHANGES, v);
    go(s, tx, &[("changes", Some(v))], false, NO_SCROLL);
}

/// D1-R84 `open_guide(start, stop)`.
pub(super) fn open_guide(s: &mut AppState, tx: &mut Tx, start: &str, stop: &str) {
    let here = derive(s)
        .and_then(|d| d.range)
        .is_some_and(|r| same_sha(&r.from, start) && same_sha(&r.to, stop));
    if here {
        // the old invalidateAll: force = false, through D1-R61's "again"
        go(s, tx, &[("view", Some("guide"))], false, Nav::default());
        let b = s.shell.bridge().clone();
        drop(invalidate_all(s, &b));
    } else {
        let next = [("from", Some(start)), ("to", Some(stop)), ("view", Some("guide"))];
        go(s, tx, &next, true, Nav::default());
    }
}

pub(super) fn on_range() -> OnRange {
    Arc::new(open_guide)
}

/// D1-R85 `guide_here()`.
pub(super) fn guide_here(s: &mut AppState, _: &mut Tx) {
    let range = derive(s).is_some_and(|d| d.range.is_some());
    s.page.dialog = Some(if range {
        GuideDialogMode::OnScreen
    } else {
        GuideDialogMode::Pick
    });
}

/// D1-R80.
pub(crate) fn pick_commits(s: &mut AppState, tx: &mut Tx, first: Option<String>, last: Option<String>) {
    let Some(side) = derive(s).and_then(|d| d.sidebar()) else {
        return;
    };
    let name = Some(side.name.as_str());
    match (first.as_deref(), last.as_deref()) {
        (Some(f), Some(l)) if f == l => go(
            s,
            tx,
            &[("commit", Some(f)), ("on", name), ("view", None)],
            true,
            Nav::default(),
        ),
        (Some(f), Some(l)) if !side.whole => {
            let index = |sha: &str| side.commits.iter().position(|c| c.sha == sha);
            let (a, b) = if index(f) <= index(l) { (f, l) } else { (l, f) };
            let from = format!("{a}^");
            go(
                s,
                tx,
                &[("from", Some(&from)), ("to", Some(b)), ("view", None)],
                true,
                Nav::default(),
            );
        }
        (Some(f), Some(l)) => {
            let commits = format!("{f}..{l}");
            go(
                s,
                tx,
                &[("branch", name), ("commits", Some(&commits)), ("view", None)],
                true,
                Nav::default(),
            );
        }
        _ => go(s, tx, &[("branch", name), ("view", None)], true, Nav::default()),
    }
}

/// D1-R73: a PR (`Ok`) or a branch there already is (`Err`) into a worktree of its own, then to it.
pub(super) fn check_out(s: &mut AppState, what: Result<u64, String>) {
    let Some(main) = derive(s).map(|d| d.main.to_string()) else {
        return;
    };
    let at = s.shell.location().to_href();
    s.page.checking_out = true;
    s.page.checkout_failure = None;
    let b = s.shell.bridge().clone();
    let (repo, pr) = (main.clone(), what.clone().ok());
    b.command(
        async move {
            match what {
                Ok(n) => sloppy_agents::checkout_pr(&repo, n).await,
                Err(branch) => sloppy_agents::checkout_branch(&repo, &branch).await,
            }
        },
        move |s: &mut AppState, tx, r| {
            match r {
                Ok(path) => {
                    if let Some(n) = pr {
                        super::super::places::checked_out(&main, n, &path);
                    }
                    if s.shell.location().to_href() == at {
                        go(s, tx, &[("repo", Some(&path))], false, Nav::default());
                    }
                }
                Err(e) => s.page.checkout_failure = Some((at, e.to_string())),
            }
            s.page.checking_out = false;
        },
    );
}

/// D1-R71 `follow(id)`: re-read the pref, set this repo's session, write it back.
pub(super) fn follow_session(s: &mut AppState, id: &str) {
    let Some(repo) = s.shell.page_data().map(|d| d.repo.clone()) else {
        return;
    };
    let mut last: HashMap<String, String> = prefs().get(keys::AGENTS_LAST_SESSION).unwrap_or_default();
    last.insert(repo, id.to_string());
    prefs().set(keys::AGENTS_LAST_SESSION, &last);
    s.page.last_sessions = last;
}

pub(super) fn agents_location(main: &str, cwd: &str, session: Option<&str>) -> Location {
    let mut to = Location::new(Route::Agents);
    to.set("repo", main);
    to.set("cwd", cwd);
    if let Some(id) = session {
        to.set("session", id);
    }
    to
}
