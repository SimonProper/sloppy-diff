//! owner: D8-WP4 — 80 §6.6 R68–R70: notify/listen bus, Watchers

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use sloppy_core::js::js_trim;
use tokio::sync::watch;

use crate::sync::run;

/// Something about a repo's worktrees changed, for whoever follows them: a session's state, a
/// fetch, git in one of them, a file. Told by the main checkout's path.
static LISTENERS: LazyLock<Mutex<HashMap<String, watch::Sender<u64>>>> = LazyLock::new(Mutex::default);

fn sender(main: &str) -> watch::Sender<u64> {
    let mut listeners = LISTENERS.lock().unwrap_or_else(|e| e.into_inner());
    listeners
        .entry(main.to_string())
        .or_insert_with(|| watch::channel(0).0)
        .clone()
}

/// R68: bump `main`'s change counter. The UI calls it on window focus (R72).
pub fn notify(main: &str) {
    sender(main).send_modify(|n| *n = n.wrapping_add(1));
}

/// R68: something about `main`'s worktrees changed since the receiver last looked.
pub(crate) fn listen(main: &str) -> watch::Receiver<u64> {
    sender(main).subscribe()
}

/// How many changes the watcher has told of in each worktree, by its path. A snapshot carries them
/// (`WorktreeSnapshot::changes`): an edit that swaps one line for another leaves the rest of it equal.
static CHANGES: LazyLock<Mutex<HashMap<String, u64>>> = LazyLock::new(Mutex::default);

pub(crate) fn changes(path: &str) -> u64 {
    let changes = CHANGES.lock().unwrap_or_else(|e| e.into_inner());
    changes.get(path).copied().unwrap_or(0)
}

fn count<'a>(paths: impl Iterator<Item = &'a String>) {
    let mut changes = CHANGES.lock().unwrap_or_else(|e| e.into_inner());
    for path in paths {
        *changes.entry(path.clone()).or_default() += 1;
    }
}

/// folders a change in is the build's or the packages', never the work
const IGNORED: [&str; 8] = [
    ".git",
    ".guides",
    "node_modules",
    ".svelte-kit",
    "build",
    "dist",
    ".next",
    "target",
];

/// `(^|/)(\.git|…|target)(/|$)` on the path relative to the worktree.
fn ignored(relative: &Path) -> bool {
    relative
        .components()
        .any(|c| matches!(c, Component::Normal(n) if IGNORED.iter().any(|i| n == *i)))
}

/// A folder watched: a git folder (`deep`: its subfolders too) or a worktree's `files`.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Watched {
    /// the real path: events come with it (/var is /private/var on macOS)
    dir: PathBuf,
    deep: bool,
    files: bool,
}

impl Watched {
    fn new(dir: &Path, deep: bool, files: bool) -> Watched {
        let dir = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        Watched { dir, deep, files }
    }

    fn tells(&self, path: &Path) -> bool {
        let Ok(relative) = path.strip_prefix(&self.dir) else {
            return false;
        };
        if self.files {
            !ignored(relative)
        } else {
            self.deep || relative.components().count() <= 1
        }
    }
}

/// R69: watches the worktrees for changes and tells the repo's listeners: each one's git folder,
/// where a commit, a checkout, staging, a rebase or a merge shows, the folder they share, where a
/// fetch and new worktrees show, and the files, for an edit made anywhere. Dropped, it stops.
pub(crate) struct Watchers {
    main: String,
    watching: HashMap<String, Vec<Watched>>,
    /// ponytail: one FSEvents stream for them all, restarted when the worktrees change: a stream
    /// can take a second or more to start, and starts one at a time. Per worktree if that gap matters.
    watcher: Option<RecommendedWatcher>,
}

impl Watchers {
    pub(crate) fn new(main: &str) -> Watchers {
        Watchers {
            main: main.to_string(),
            watching: HashMap::new(),
            watcher: None,
        }
    }

    /// Watches these worktrees, and stops watching the ones no longer among them.
    pub(crate) async fn follow(&mut self, paths: &[String]) {
        let before = self.watching.len();
        self.watching.retain(|path, _| paths.contains(path));
        let mut changed = self.watching.len() != before;
        for path in paths {
            if self.watching.contains_key(path) {
                continue;
            }
            let (git_dir, common) = futures::join!(
                run(path, &["rev-parse", "--absolute-git-dir"]),
                run(path, &["rev-parse", "--path-format=absolute", "--git-common-dir"])
            );
            let trimmed = |r: sloppy_core::Result<String>| r.map(|p| js_trim(&p).to_string()).unwrap_or_default();
            let (git_dir, common) = (trimmed(git_dir), trimmed(common));
            let mut watched = vec![];
            if !git_dir.is_empty() {
                watched.push(Watched::new(Path::new(&git_dir), false, false));
            }
            // a worktree's git folder is inside the shared one, the main checkout's is the shared one
            if !common.is_empty() && common != git_dir {
                watched.push(Watched::new(Path::new(&common), false, false));
            }
            if !common.is_empty() {
                // POST-V1(PV8): not deep on Linux
                watched.push(Watched::new(&Path::new(&common).join("refs"), true, false));
            }
            // POST-V1(PV8): not on Linux, where every folder would be watched on its own
            watched.push(Watched::new(Path::new(path), true, true));
            self.watching.insert(path.clone(), watched);
            changed = true;
        }
        if !changed {
            return;
        }
        let (old, main, watching) = (self.watcher.take(), self.main.clone(), self.watching.clone());
        let restarted = old.is_some();
        // off the runtime: a stream's start (and stop) blocks
        self.watcher = tokio::task::spawn_blocking(move || {
            drop(old);
            watcher(main, watching)
        })
        .await
        .ok()
        .flatten();
        // whatever changed while no stream ran (and, first time, since the snapshot was read)
        if restarted {
            count(self.watching.keys());
        }
        notify(&self.main);
    }
}

/// Tells `main`'s listeners of any change but a read in what's watched. None when nothing can be
/// watched (gone, or more than the system will watch): focus still reads it again.
fn watcher(main: String, watching: HashMap<String, Vec<Watched>>) -> Option<RecommendedWatcher> {
    let all: HashSet<Watched> = watching.values().flatten().cloned().collect();
    let tell = move |event: notify::Result<Event>| {
        // a watch error is swallowed, as above
        let Ok(event) = event else { return };
        // our own reads (git status) never tell
        if matches!(event.kind, EventKind::Access(_)) {
            return;
        }
        // the worktrees it's a change in: the folder they share is every one's
        let mut told = watching
            .iter()
            .filter(|(_, rules)| event.paths.iter().any(|p| rules.iter().any(|w| w.tells(p))))
            .map(|(path, _)| path)
            .peekable();
        if told.peek().is_some() {
            count(told);
            notify(&main);
        }
    };
    let mut w = notify::recommended_watcher(tell).ok()?;
    let mut paths = w.paths_mut();
    for watched in &all {
        let mode = if watched.deep {
            RecursiveMode::Recursive
        } else {
            RecursiveMode::NonRecursive
        };
        // a folder that's gone is left out
        let _ = paths.add(&watched.dir, mode);
    }
    paths.commit().ok()?;
    Some(w)
}

/// 80 §9.2 (`watch.test.ts`), macOS: every case of it.
#[cfg(test)]
mod tests {
    use std::time::Duration;

    use sloppy_git::testing::TestRepo;
    use tokio::time::{sleep, timeout};

    use super::*;
    use crate::sync::sync_of;

    /// A repo on `main` with `a.txt` committed, its listener, and Watchers following it.
    async fn followed() -> (TestRepo, watch::Receiver<u64>, Watchers) {
        let r = TestRepo::new("sloppy-code-watch-test-");
        r.git(&["init", "-q", "-b", "main"]);
        std::fs::write(format!("{}/a.txt", r.root()), "one\n").unwrap();
        r.git(&["add", "."]);
        r.git(&["commit", "-qm", "first"]);
        let told = listen(r.root());
        let mut watchers = Watchers::new(r.root());
        watchers.follow(&[r.root().to_string()]).await;
        (r, told, watchers)
    }

    /// Told of it within a moment (150 ms quiet first). FS events can be slow: up to 10 s.
    async fn tells(told: &mut watch::Receiver<u64>, change: impl FnOnce()) -> bool {
        sleep(Duration::from_millis(150)).await;
        told.borrow_and_update();
        change();
        timeout(Duration::from_secs(10), told.changed()).await.is_ok()
    }

    /// Not told of it within 1 s, once what came before has settled (no event for 500 ms).
    async fn keeps_quiet(told: &mut watch::Receiver<u64>, change: impl FnOnce()) -> bool {
        for _ in 0..20 {
            told.borrow_and_update();
            if timeout(Duration::from_millis(500), told.changed()).await.is_err() {
                break;
            }
        }
        told.borrow_and_update();
        change();
        timeout(Duration::from_secs(1), told.changed()).await.is_err()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn tells_of_an_edit_staging_a_commit_and_a_new_branch() {
        let (r, mut told, _w) = followed().await;
        let a = format!("{}/a.txt", r.root());
        // POST-V1(PV8): the edit is not told on Linux
        let before = changes(r.root());
        assert!(tells(&mut told, || std::fs::write(&a, "two\n").unwrap()).await, "edit");
        assert!(changes(r.root()) > before, "the edit counted");
        assert!(tells(&mut told, || drop(r.git(&["add", "a.txt"]))).await, "add");
        assert!(
            tells(&mut told, || drop(r.git(&["commit", "-qm", "second"]))).await,
            "commit"
        );
        assert!(tells(&mut told, || drop(r.git(&["branch", "other"]))).await, "branch");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn doesnt_tell_of_its_own_reading() {
        let (r, mut told, _w) = followed().await;
        std::fs::write(format!("{}/a.txt", r.root()), "three\n").unwrap();
        sleep(Duration::from_millis(300)).await;
        let root = r.root().to_string();
        let (tx, rx) = tokio::sync::oneshot::channel();
        let read = || {
            tokio::spawn(async move { tx.send(sync_of(&root, None).await.dirty) });
        };
        assert!(keeps_quiet(&mut told, read).await, "sync_of told");
        assert_eq!(rx.await, Ok(true), "the read ran");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn doesnt_tell_of_packages_or_the_build() {
        // POST-V1(PV8): on Linux the files aren't watched at all
        let (r, mut told, _w) = followed().await;
        std::fs::create_dir_all(format!("{}/node_modules", r.root())).unwrap();
        let x = format!("{}/node_modules/x.js", r.root());
        assert!(keeps_quiet(&mut told, || std::fs::write(&x, "1").unwrap()).await);
    }
}
