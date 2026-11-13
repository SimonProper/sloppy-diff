use super::*;

// ---- streams (R43, R44)

/// R43: the session now, then again on each change, a burst within 50 ms sent as one.
pub(crate) fn watch_session(main: String, id: String) -> impl Stream<Item = Result<Session>> + Send + 'static {
    async_stream::stream! {
        let entry = match live(&main, &id).await {
            Ok(e) => e,
            Err(e) => {
                yield Err(e);
                return;
            }
        };
        // opened again: what a terminal wrote meanwhile
        if let Err(e) = catch_up(&entry).await {
            yield Err(e);
            return;
        }
        let mut changes = entry.changed.subscribe();
        let mut dirty = true;
        loop {
            if !dirty && changes.changed().await.is_err() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
            changes.mark_unchanged();
            dirty = false;
            let session = entry.lock().session.clone();
            yield Ok(session);
        }
    }
}

/// R44: a subagent's conversation by the Agent call that started it, read again as its file grows.
/// `None` until Claude Code has written one, or when there's none to find.
pub(crate) fn watch_subagent(
    main: String,
    id: String,
    tool_use_id: String,
) -> impl Stream<Item = Result<Option<Vec<Item>>>> + Send + 'static {
    async_stream::stream! {
        let entry = match live(&main, &id).await {
            Ok(e) => e,
            Err(e) => {
                yield Err(e);
                return;
            }
        };
        let (claude, cwd) = {
            let l = entry.lock();
            (l.session.claude_session.clone(), l.session.cwd.clone())
        };
        let file = match claude {
            Some(c) => transcript::transcript_file(&c, &cwd).await,
            None => None,
        };
        let Some(file) = file else {
            yield Ok(None);
            return;
        };
        let dir = transcript::subagents_dir(&file);
        let (poke, mut poked) = mpsc::unbounded_channel();
        // the folder comes with the session's first subagent: till then a change to the session
        // is the cue to look again
        let mut watcher = watch_dir(&dir, &poke);
        let mut changes = entry.changed.subscribe();
        let mut path: Option<PathBuf> = None;
        // what it read last, -2 for nothing yet: told once there's no file, again once there is
        let mut size: i64 = -2;
        let mut dirty = true;
        loop {
            if !dirty {
                tokio::select! {
                    _ = poked.recv() => {}
                    _ = changes.changed(), if watcher.is_none() => {}
                }
                if watcher.is_none() {
                    watcher = watch_dir(&dir, &poke);
                }
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
            while poked.try_recv().is_ok() {}
            changes.mark_unchanged();
            dirty = false;
            if path.is_none() {
                path = transcript::subagent_file(&dir, &tool_use_id).await;
            }
            let now = match &path {
                Some(p) => tokio::fs::metadata(p).await.map_or(-1, |m| m.len() as i64),
                None => -1,
            };
            if now == size {
                continue;
            }
            size = now;
            let items = match &path {
                Some(p) if now >= 0 => Some(transcript::subagent_items(p, &cwd).await),
                _ => None,
            };
            yield Ok(items);
        }
    }
}

/// Any event in `dir` pokes; None when it can't be watched (yet).
pub(super) fn watch_dir(dir: &Path, poke: &mpsc::UnboundedSender<()>) -> Option<notify::RecommendedWatcher> {
    use notify::Watcher;
    let poke = poke.clone();
    let mut watcher = notify::recommended_watcher(move |_: notify::Result<notify::Event>| {
        let _ = poke.send(());
    })
    .ok()?;
    watcher.watch(dir, notify::RecursiveMode::NonRecursive).ok()?;
    Some(watcher)
}
