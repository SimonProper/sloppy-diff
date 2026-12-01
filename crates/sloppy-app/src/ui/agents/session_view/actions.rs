use super::*;

// ---------------------------------------------------------------------------------------------
// Actions (R97, R100, R101)

pub(super) fn following(s: &AppState) -> Option<(String, String)> {
    s.agents.session_view.following.clone()
}

pub(super) fn bridge(s: &AppState) -> Bridge<AppState> {
    s.shell.bridge().clone()
}

/// Runs `work`; its error shows in `failure`.
pub(super) fn act(s: &mut AppState, work: impl Future<Output = Result<()>> + Send + 'static) {
    s.agents.session_view.failure.clear();
    bridge(s).command(work, |s, _, r| {
        if let Err(e) = r {
            s.agents.session_view.failure = e.to_string();
        }
    });
}

/// `drafts[id] = text`, and the field too while it shows that session.
pub(super) fn set_draft(s: &mut AppState, id: &str, text: &str) {
    if text.is_empty() {
        s.agents.drafts.remove(id);
    } else {
        s.agents.drafts.insert(id.to_string(), text.to_string());
    }
    let sv = &mut s.agents.session_view;
    if sv.following.as_ref().is_some_and(|(_, i)| i == id) {
        sv.field.set_value(text);
    }
}

pub(super) fn draft(s: &AppState, id: &str) -> String {
    s.agents.drafts.get(id).cloned().unwrap_or_default()
}

pub(super) fn is_running(s: &AppState) -> bool {
    let sv = &s.agents.session_view;
    sv.live
        .q
        .current
        .as_ref()
        .is_some_and(|x| matches!(x.status, SessionStatus::Running | SessionStatus::Starting))
}

/// R97 `send(text, force)`, with the field's images
pub fn send(s: &mut AppState, text: String, force: bool) {
    let Some((repo, id)) = following(s) else { return };
    let running = is_running(s);
    let images = s.images.take(&Bag::Agent(id.clone()));
    let sv = &mut s.agents.session_view;
    sv.sending = true;
    // a new turn's message shows straight away, one queued mid-turn goes above the field
    if !running {
        sv.outgoing = Some(text.clone());
        sv.outgoing_images = images.clone();
        sv.now = now_ms();
        sv.sent_at = sv.now;
    }
    sv.failure.clear();
    set_draft(s, &id, "");
    let (r, i, t, im) = (repo, id.clone(), text.clone(), images.clone());
    bridge(s).command(
        async move { sloppy_agents::send_message(&r, &i, &t, &im, force).await },
        move |s, _, r| {
            let failed = match r {
                Ok(sent) => {
                    s.agents.session_view.busy = sent.busy;
                    sent.busy.is_some()
                }
                Err(e) => {
                    s.agents.session_view.failure = e.to_string();
                    true
                }
            };
            if failed {
                set_draft(s, &id, &text);
                s.images.put_back(&Bag::Agent(id.clone()), images);
                s.agents.session_view.outgoing = None;
            }
            s.agents.session_view.sending = false;
        },
    );
}

/// R97 `fork()`: sends the draft in a copy of the session instead.
pub(super) fn fork(s: &mut AppState, on_fork: On<String>) {
    let Some((repo, id)) = following(s) else { return };
    let text = draft(s, &id).trim().to_string();
    let images = s.images.of(&Bag::Agent(id.clone())).to_vec();
    let sv = &mut s.agents.session_view;
    sv.sending = true;
    sv.failure.clear();
    sv.on_fork = Some(on_fork);
    let i = id.clone();
    bridge(s).command(
        async move { sloppy_agents::fork_and_send_message(&repo, &i, &text, &images).await },
        move |s, tx, r| {
            match r {
                Ok(copy) => {
                    s.agents.session_view.busy = None;
                    set_draft(s, &id, "");
                    s.images.take(&Bag::Agent(id.clone()));
                    if let Some(on_fork) = s.agents.session_view.on_fork.take() {
                        on_fork(s, tx, copy);
                    }
                }
                Err(e) => s.agents.session_view.failure = e.to_string(),
            }
            s.agents.session_view.sending = false;
        },
    );
}

pub(super) fn stop(s: &mut AppState) {
    let Some((repo, id)) = following(s) else { return };
    act(s, async move { sloppy_agents::stop_turn(&repo, &id).await });
}

pub(super) fn stop_task(s: &mut AppState, task: String) {
    let Some((repo, id)) = following(s) else { return };
    let sv = &mut s.agents.session_view;
    sv.stopping.insert(task.clone());
    sv.failure.clear();
    let t = task.clone();
    bridge(s).command(
        async move { sloppy_agents::stop_agent(&repo, &id, &t).await },
        move |s, _, r| {
            if let Err(e) = r {
                let sv = &mut s.agents.session_view;
                sv.failure = e.to_string();
                sv.stopping.remove(&task);
            }
        },
    );
}

pub(super) fn answer(s: &mut AppState, approval: String, decision: Decision) {
    let Some((repo, id)) = following(s) else { return };
    act(s, async move {
        sloppy_agents::answer_approval(&repo, &id, &approval, decision).await
    });
}

pub(super) fn change_mode(s: &mut AppState, mode: Mode) {
    let Some((repo, id)) = following(s) else { return };
    act(s, async move { sloppy_agents::change_mode(&repo, &id, mode).await });
}

/// ⇧⇥ in the field (R101): the next mode after the session's.
pub(super) fn cycle_mode(s: &mut AppState) -> bool {
    let Some(mode) = s.agents.session_view.live.q.current.as_ref().map(|x| x.mode) else {
        return false;
    };
    change_mode(s, next_mode(mode));
    true
}

/// Opens or closes a tool step; an Agent/Task one follows its subagent while open (R99, R103).
pub(super) fn open_step(s: &mut AppState, tool: &str, agent: bool) {
    let sv = &mut s.agents.session_view;
    if sv.open_steps.remove(tool) {
        // closed, it stops following the subagent
        sv.subagent_feeds.remove(tool);
        sv.subagents.remove(tool);
        return;
    }
    sv.open_steps.insert(tool.to_string());
    if !agent {
        return;
    }
    let Some((repo, id)) = sv.following.clone() else { return };
    let tid = tool.to_string();
    let handle = bridge(s).every(
        move |_| {
            let key = tid.clone();
            sloppy_agents::follow_subagent(repo, id, tid)
                .map(move |r| Ok((key.clone(), r.ok())))
                .boxed()
        },
        land_subagent,
    );
    s.agents.session_view.subagent_feeds.insert(tool.to_string(), handle);
}

pub(super) type SubagentItem = (String, Option<Option<Vec<Item>>>);

pub(super) fn land_subagent(s: &mut AppState, _: &mut Tx, items: Vec<Result<SubagentItem>>) {
    let sv = &mut s.agents.session_view;
    for (tool, items) in items.into_iter().flatten() {
        // a failed read leaves "Reading its conversation…", as the old live query did
        if let Some(items) = items
            && sv.subagent_feeds.contains_key(&tool)
        {
            sv.subagents.insert(tool, items);
        }
    }
}

/// R96: subscribes to `follow_session(repo, id)` unless the slot already does; a new session resets the state.
pub(super) fn follow(s: &mut AppState, repo: &str, id: &str) -> bool {
    let want = (repo.to_string(), id.to_string());
    if s.agents.session_view.following.as_ref() == Some(&want) {
        return false;
    }
    s.agents.session_view = SessionViewState {
        following: Some(want),
        field: EditorState::new(&draft(s, id)),
        now: now_ms(),
        pickers: s.agents.session_view.pickers.take(),
        ..SessionViewState::default()
    };
    let (repo, id) = (repo.to_string(), id.to_string());
    bridge(s).live(
        s,
        |s| &mut s.agents.session_view.live,
        move |_| sloppy_agents::follow_session(repo, id).boxed(),
    );
    true
}

/// The old `$effect`s (R96–R98), run from the feed marker's layout.
pub(super) fn sync(s: &mut AppState, tx: &mut Tx, repo: &str, id: &str) {
    let mut changed = follow(s, repo, id);
    let shown = s.shell.visible();
    let sv = &mut s.agents.session_view;
    let session = sv.live.q.current.as_ref();
    if sv.opened.is_none()
        && let Some(x) = session
    {
        sv.opened = Some(x.items.len());
        changed = true;
    }
    let pickers = session.map(|x| (x.mode, x.model.clone(), x.effort));
    if pickers.is_some() && pickers != sv.pickers {
        sv.pickers = pickers;
    }
    // a turn that ended while it's on screen was seen
    if let Some(x) = session.filter(|_| shown) {
        let done = x.done_at.unwrap_or(0.0);
        if done > x.seen_at.unwrap_or(0.0) && done != sv.seen_done {
            sv.seen_done = done;
            let (r, i) = (repo.to_string(), id.to_string());
            bridge(s).command(async move { sloppy_agents::see_session(&r, &i).await }, |_, _, _| {});
        }
    }
    // the server's copy of the outgoing message is in once the turn is under way
    if is_running(s) && s.agents.session_view.outgoing.is_some() {
        s.agents.session_view.outgoing = None;
        changed = true;
    }
    if derive(&s.agents.session_view, repo, id).working {
        tx.wake_after(Duration::from_secs(1));
    }
    if !changed {
        tx.live_only();
    }
}

/// `router::poll`'s share: the 1 s clock while working, and the outgoing echo given up after 10 s.
pub fn poll(s: &mut AppState) -> bool {
    let sv = &mut s.agents.session_view;
    let Some((repo, id)) = sv.following.clone() else {
        return false;
    };
    let now = now_ms();
    let mut changed = false;
    if sv.outgoing.is_some() && now - sv.sent_at >= 10_000.0 {
        sv.outgoing = None;
        changed = true;
    }
    if derive(sv, &repo, &id).working && now - sv.now >= 1000.0 {
        sv.now = now;
        changed = true;
    }
    changed
}

/// R102 ⌘. (Meta only) while running: stops the turn. The docked view's own `on_key`; on the agents page it's
/// the `session.stop` action.
pub fn session_key(s: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let dot = matches!(&ev.key, Key::Command('.')) || matches!(&ev.key, Key::Text(t) if t == ".");
    if !(dot && ev.mods.logo && is_running(s)) {
        return false;
    }
    stop(s);
    true
}
