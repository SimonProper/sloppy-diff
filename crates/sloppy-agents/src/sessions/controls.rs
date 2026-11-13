use super::*;

// ---- controls (R34, R35)

/// R34: opening marks it seen, closing stops its Claude Code. Nothing is deleted.
pub(crate) async fn set_open(main: &str, id: &str, open: bool) -> Result<()> {
    let entry = live(main, id).await?;
    {
        let mut l = entry.lock();
        l.session.open = Some(open);
        if open {
            l.session.seen_at = Some(now_ms());
        } else {
            stop(&entry, &mut l);
        }
        changed(&entry, &mut l);
    }
    save(&entry).await
}

/// R34: no `changed`; the caller notifies.
pub(crate) async fn mark_seen(main: &str, id: &str) -> Result<()> {
    let entry = live(main, id).await?;
    entry.lock().session.seen_at = Some(now_ms());
    save(&entry).await
}

pub(super) async fn process(main: &str, id: &str) -> Result<(Arc<Entry>, Option<ClaudeProcess>)> {
    let entry = live(main, id).await?;
    let process = entry.lock().process.clone();
    Ok((entry, process))
}

pub(crate) async fn interrupt(main: &str, id: &str) -> Result<()> {
    if let (_, Some(p)) = process(main, id).await? {
        p.interrupt().await?;
    }
    Ok(())
}

pub(crate) async fn stop_task(main: &str, id: &str, task_id: &str) -> Result<()> {
    let (entry, p) = process(main, id).await?;
    let known = entry.lock().session.tasks.iter().flatten().any(|t| t.id == task_id);
    if !known {
        return Err(Error::msg("No such agent running"));
    }
    if let Some(p) = p {
        p.stop_task(task_id).await?;
    }
    Ok(())
}

/// R35's set_mode / set_model / set_effort: `set` on the session, `ask` of a running process.
pub(super) async fn switch<F: Future<Output = Result<()>>>(
    main: &str,
    id: &str,
    set: impl FnOnce(&mut Session),
    ask: impl FnOnce(ClaudeProcess) -> F,
) -> Result<()> {
    let entry = live(main, id).await?;
    let p = {
        let mut l = entry.lock();
        set(&mut l.session);
        l.process.clone()
    };
    if let Some(p) = p {
        ask(p).await?;
    }
    changed(&entry, &mut entry.lock());
    save(&entry).await
}

pub(crate) async fn set_mode(main: &str, id: &str, mode: Mode) -> Result<()> {
    switch(
        main,
        id,
        |s| s.mode = mode,
        |p| async move { p.set_permission_mode(mode).await },
    )
    .await
}

pub(crate) async fn set_model(main: &str, id: &str, model: String) -> Result<()> {
    let ask = (model != "default").then(|| model.clone());
    switch(
        main,
        id,
        |s| s.model = Some(model),
        |p| async move { p.set_model(ask.as_deref()).await },
    )
    .await
}

pub(crate) async fn set_effort(main: &str, id: &str, effort: Effort) -> Result<()> {
    switch(
        main,
        id,
        |s| s.effort = Some(effort),
        |p| async move { p.apply_flag_settings(effort).await },
    )
    .await
}

pub(crate) async fn decide(main: &str, id: &str, approval: &str, decision: Decision) -> Result<()> {
    let entry = live(main, id).await?;
    let answer = entry.lock().approvals.remove(approval);
    let answer = answer.ok_or_else(|| Error::msg("That request was already answered"))?;
    let _ = answer.send(decision);
    Ok(())
}

// ---- models (R30)

/// R30: asked of Claude Code once per app run; a failure isn't kept.
pub(crate) async fn list_models(main: &str) -> Result<Vec<ModelOption>> {
    let asking = lock(&MODELS)
        .get_or_insert_with(|| probe(main.to_string()).boxed().shared())
        .clone();
    let models = asking.await;
    if models.is_err() {
        *lock(&MODELS) = None;
    }
    models
}

pub(super) async fn probe(main: String) -> Result<Vec<ModelOption>> {
    let settings = load_settings().await;
    let (p, _events) = ClaudeProcess::spawn(Spawn {
        settings: &settings,
        cwd: &main,
        repo: &main,
        kind: Kind::Models,
    });
    let init = p.initialize().await;
    p.close();
    Ok(model_options(init?))
}

/// R30
pub(super) fn model_options(init: InitResponse) -> Vec<ModelOption> {
    init.models
        .into_iter()
        .map(|m| ModelOption {
            // "Default (recommended)" says which it is in its description: "Opus 5.5 · Best for …"
            label: if m.value == "default" {
                format!("Default · {}", m.description.split(" · ").next().unwrap_or(""))
            } else {
                m.display_name
            },
            efforts: match (m.supports_effort, m.supported_effort_levels) {
                // GAP-2 ruling (D8-WP1): levels this build doesn't know are dropped
                (true, Some(levels)) => levels.iter().filter_map(|e| check_effort(e).ok()).collect(),
                _ => vec![],
            },
            title: Some(m.description),
            value: m.value,
        })
        .collect()
}
