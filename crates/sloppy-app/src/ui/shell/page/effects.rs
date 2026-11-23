use super::*;

// ---------------------------------------------------------------------------------------------
// Sync: the old `$effect`s, run from a marker's first layout (a view can't mutate the state)

/// D1-R59 and the stored sizes; once per window.
pub(super) fn read_prefs(page: &mut PageState) {
    let p = prefs();
    page.layout = p.get(keys::LAYOUT).unwrap_or_default();
    page.width = p.get(keys::WIDTH).unwrap_or_default();
    page.pr_view = p.get(keys::PRS).unwrap_or_default();
    page.last_sessions = p.get(keys::AGENTS_LAST_SESSION).unwrap_or_default();
    page.commits_height = stored_size(keys::SIDEBAR_COMMITS_HEIGHT);
    page.panel_width = stored_size(keys::CHAT_PANEL_WIDTH);
    page.prefs_read = true;
}

/// What a sync depends on: a new value re-keys the marker, so its `on_layout` runs again.
pub(super) fn sync_key(s: &AppState, d: &Derived) -> u64 {
    let mut h = DefaultHasher::new();
    let page = &s.page;
    let steps = d.steps();
    (
        page.threads_version,
        s.shell.location().to_href(),
        s.shell.navigating_to().map(Location::to_href),
    )
        .hash(&mut h);
    (
        page.pending,
        page.prefs_read,
        page.after_switch.is_some(),
        &page.jump,
        d.view,
    )
        .hash(&mut h);
    (
        s.threads.open.is_some(),
        s.threads.panel,
        d.dock > 0.0,
        s.guide.job.running,
    )
        .hash(&mut h);
    (d.docking().map(|x| &x.id), steps.older, steps.newer).hash(&mut h);
    h.finish()
}

pub(crate) fn sync(s: &mut AppState, tx: &mut Tx) {
    if !s.page.prefs_read {
        read_prefs(&mut s.page);
        s.diff.wrap = prefs().get(keys::WRAP).unwrap_or_default();
    }
    let b = s.shell.bridge().clone();
    let Some(d) = derive(s) else { return };
    // D1-R87
    let cfg = (s.page.configured != Some(s.page.threads_version)).then(|| ThreadsConfig {
        repo: d.data.repo.clone(),
        from: d
            .range
            .map(|r| r.from.clone())
            .or(d.diff.selection.as_ref().map(|x| x.from.clone()))
            .unwrap_or_default(),
        to: d.range.map(|r| r.to.clone()).unwrap_or_default(),
        scope: d.diff.scope.clone().unwrap_or_else(sloppy_core::types::Scope::worktree),
        threads: Arc::new(d.diff.threads.clone()),
        threads_version: s.page.threads_version,
        files: d.diff.files.clone(),
        pr: d.pr.map(|p| p.number),
        branch: d.branch_sel.filter(|b| b.first.is_none()).map(|b| b.info.name.clone()),
        pr_id: d.pr.map(|p| p.id.clone()),
        pending: d.pr.is_some_and(|p| p.pending_review_id.is_some()),
        avatar: d.pr.map(|p| p.viewer_avatar.clone()).unwrap_or_default(),
    });
    // D1-R89
    let mentions = sloppy_chat::Mentionable {
        files: d.files().iter().map(|f| f.new_path.clone()).collect(),
        people: d.pr.map(sloppy_chat::people_on).unwrap_or_default(),
    };
    let (asking, dock, view, pending) = (d.asking, d.dock, d.view, s.page.pending);
    let docking = d.docking().map(|x| format!("session:{}", x.id));
    let seen = d.diff.prs.as_deref().or(prs(s).flatten()).map(<[PrSummary]>::to_vec);
    let (repo, main) = (d.data.repo.clone(), d.main.to_string());
    let resume_guide = (view == View::Guide && d.diff.guide.is_none() && !s.guide.job.running)
        .then_some(d.range)
        .flatten()
        .map(|r| (r.from.clone(), r.to.clone()));
    let pr_moves = match d.place() {
        Place::Pr { number, .. } if repo == main => d.worktree_of(number).map(|t| t.tree.path.clone()),
        _ => None,
    }
    .filter(|p| *p != main);
    let prefetch = (d.mode == DiffMode::Commit)
        .then(|| d.steps())
        .map(|st| (st.older, st.newer));

    if let Some(cfg) = cfg {
        s.page.configured = Some(cfg.threads_version);
        s.threads.configure(cfg);
        if asking {
            s.threads.resume(&b);
        }
    }
    s.threads.mentionable = mentions;
    // D1-R71
    let open = s.threads.open.is_some();
    if open && !s.page.was_open {
        s.page.in_session = false;
    }
    s.page.was_open = open;
    s.threads.into = docking;
    sync_threads(s, &b, tx);
    // D1-R88
    if dock == 0.0 {
        s.page.split_anyway = false;
    }
    // D1-R74
    if let Some(list) = seen.filter(|_| !pending) {
        s.page.seen_prs = Some((repo.clone(), list));
    }
    // D1-R66 step 4
    if !pending && s.page.after_switch.as_ref().is_some_and(|(to, _)| *to == view) {
        match s.page.after_switch.take().map(|(_, a)| a) {
            // R132: the horizontal offset is kept
            Some(AfterSwitch::Restore(y)) => tx.scroll_to_y(files_host::VIEWPORT, y),
            Some(AfterSwitch::Then(f)) => f(s, tx),
            None => {}
        }
    }
    if let Some(id) = s.page.jump.take() {
        jump_to_hunk(s, tx, &id);
    }
    // D1-R72
    if let Some(path) = pr_moves {
        let replace = Nav {
            replace: true,
            no_scroll: false,
        };
        go(s, tx, &[("repo", Some(&path))], false, replace);
    }
    // D1-R86
    if let Some((from, to)) = resume_guide {
        resume_running_guide(s, &repo, from, to);
    }
    // D1-R77
    if let Some(next) = prefetch
        && next != s.page.prefetched
    {
        s.page.prefetched = next.clone();
        for sha in [next.0, next.1].into_iter().flatten() {
            let to = s.shell.url(&borrowed(&commit_params(s, &sha)), false);
            let req = DiffRequest::from_location(&to, prefs(), false);
            // warms `remember` and the diff LRU; the events are dropped (02 open question 7)
            let warm = async move {
                crate::page::load_page(req).for_each(|_| async {}).await;
                Ok(())
            };
            b.command(warm, |_: &mut AppState, _, _| {});
        }
    }
}

/// D1-R86: follow a guide that is still being written for this range.
pub(super) fn resume_running_guide(s: &mut AppState, repo: &str, from: String, to: String) {
    let key = format!("{repo}\0{from}..{to}");
    if s.page.asked_running == key {
        return;
    }
    s.page.asked_running = key;
    let b = s.shell.bridge().clone();
    let range = sloppy_ai::GuideRange {
        repo: repo.to_string(),
        start: from.clone(),
        stop: to.clone(),
    };
    let repo = repo.to_string();
    b.command(
        async move { sloppy_ai::get_range(&repo, &from, &to).await },
        move |s: &mut AppState, _, r| {
            // errors are ignored
            let Ok(info) = r else { return };
            if info.running && !s.guide.job.running {
                let b = s.shell.bridge().clone();
                let ondone = open_if_still(s, &b, on_range());
                s.guide.job.follow(&b, range, info.commits.len(), ondone);
            }
        },
    );
}
