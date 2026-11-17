//! owner: D8-WP4 — 80 §6.6 R70–R72: follow_worktrees, the snapshot, auto pull

use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::{FutureExt, Stream};
use sloppy_core::Result;
use sloppy_core::types::{WorktreeSnapshot, WorktreeStatus};

use crate::sessions::{self, list_sessions};
use crate::settings::load_settings;
use crate::sync::{base_ref, fetch_if_due, fetch_state, pull, strip_remote, sync_of};
use crate::watch::{Watchers, changes, listen};
use crate::worktrees::{list_worktrees, main_checkout};

/// what's left after a burst of changes before it's read again, a rebase rewriting many files
const SETTLE_MS: u64 = 300;
/// how often the remote is fetched while someone looks: nothing tells of it moving on
const FETCH_EVERY_MS: u64 = 60_000;

fn busy_in(cwd: &str) -> bool {
    sessions::busy_in(cwd)
}

async fn auto_pull_on() -> bool {
    load_settings().await.auto_pull
}

/// The repo's worktrees, where each stands and the agent sessions in each, and its last fetch.
async fn snapshot(main: &str) -> Result<WorktreeSnapshot> {
    let trees = list_worktrees(main).await?;
    let paths: Vec<String> = trees.iter().map(|t| t.path.clone()).collect();
    let (sessions, base) = futures::join!(list_sessions(main, &paths), base_ref(main));
    let stats = futures::future::join_all(
        trees
            .iter()
            .map(|t| sync_of(&t.path, if t.main { None } else { base.as_deref() })),
    )
    .await;
    let worktrees = trees
        .into_iter()
        .zip(stats)
        .map(|(mut tree, sync)| {
            tree.sessions = sessions.iter().filter(|s| s.cwd == tree.path).cloned().collect();
            WorktreeStatus { tree, sync }
        })
        .collect();
    Ok(WorktreeSnapshot {
        changes: paths.iter().map(|p| (p.clone(), changes(p))).collect(),
        worktrees,
        base,
        fetch: fetch_state(main),
    })
}

/// R71: after a fetch, with the setting on: the main checkout pulled when it's on the default branch,
/// clean, with nothing of its own and nobody working in it, t3code's rule.
async fn auto_pull(now: &WorktreeSnapshot) {
    if !auto_pull_on().await {
        return;
    }
    let Some(tree) = now.worktrees.iter().map(|t| &t.tree).find(|t| t.main) else {
        return;
    };
    let Some(base) = now.base.as_deref() else { return };
    if tree.branch.as_deref() != Some(strip_remote(base)) {
        return;
    }
    let sync = sync_of(&tree.path, None).await;
    if sync.behind.unwrap_or(0) == 0
        || sync.ahead.unwrap_or(0) > 0
        || sync.dirty
        || sync.conflicts.is_some()
        || busy_in(&tree.path)
    {
        return;
    }
    let _ = pull(&tree.path).await;
}

/// Stops the minute's fetches when the stream is dropped.
struct Aborting(tokio::task::JoinHandle<()>);

impl Drop for Aborting {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// R70: a snapshot at once, then one per settled change (300 ms); `fetch` also fetches every minute.
pub fn follow_worktrees(repo: String, fetch: bool) -> impl Stream<Item = Result<WorktreeSnapshot>> + Send + 'static {
    async_stream::stream! {
        let main = match main_checkout(&repo).await {
            Ok(main) => main,
            Err(e) => {
                yield Err(e);
                return;
            }
        };
        let mut dirty = listen(&main);
        let mut now = match snapshot(&main).await {
            Ok(now) => now,
            Err(e) => {
                yield Err(e);
                return;
            }
        };
        // what the auto pull reads when a fetch is done: the latest, not the one it started from
        let latest = Arc::new(Mutex::new(now.clone()));
        let _fetching = fetch.then(|| {
            let (main, latest) = (main.clone(), latest.clone());
            Aborting(sloppy_core::spawn(async move {
                // the first tick is at once
                let mut every = tokio::time::interval(Duration::from_millis(FETCH_EVERY_MS));
                loop {
                    every.tick().await;
                    let latest = latest.clone();
                    let then = async move {
                        let now = latest.lock().unwrap_or_else(|e| e.into_inner()).clone();
                        auto_pull(&now).await;
                    };
                    fetch_if_due(&main, Some(then.boxed()));
                }
            }))
        });
        let mut watchers = Watchers::new(&main);
        loop {
            let paths: Vec<String> = now.worktrees.iter().map(|t| t.tree.path.clone()).collect();
            yield Ok(now);
            // after the yield: a stream's start is slow (system-wide, ~1.5 s), the first snapshot mustn't wait on it
            watchers.follow(&paths).await;
            if dirty.changed().await.is_err() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(SETTLE_MS)).await;
            dirty.borrow_and_update();
            now = match snapshot(&main).await {
                Ok(now) => now,
                Err(e) => {
                    yield Err(e);
                    return;
                }
            };
            *latest.lock().unwrap_or_else(|e| e.into_inner()) = now.clone();
        }
    }
}
