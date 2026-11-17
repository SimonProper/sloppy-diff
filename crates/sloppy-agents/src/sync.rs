//! owner: D8-WP3 — 80 §6.5 R53–R63: status, sync_of, fetch, pull/rebase/push/abort

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::Duration;

use futures::FutureExt;
use futures::future::{BoxFuture, Shared};
use sloppy_core::js::js_trim;
use sloppy_core::json::now_ms;
use sloppy_core::process::{Cmd, Output};
use sloppy_core::types::{FetchState, Operation, PullOutcome, RebaseOutcome, Sync};
use sloppy_core::{Error, Result, log};

use crate::worktrees::{check_worktree, main_checkout, remove_worktree};

// ---- the runner (R53)

/// git with nobody at a terminal: it fails rather than asking for a password, and takes a
/// commit message as it is rather than opening an editor. Stdout and stderr.
pub(crate) async fn told(cwd: &str, args: &[&str]) -> Result<Output> {
    Cmd::new("git")
        .args(["-C", cwd])
        .args(args)
        .display_args(args.iter().map(|a| a.to_string()).collect())
        .timeout(Duration::from_secs(60))
        .max_output(16 * 1024 * 1024)
        .env("GIT_TERMINAL_PROMPT", "0")
        // a status read doesn't refresh the index, which is watched: each read would be a change
        .env("GIT_OPTIONAL_LOCKS", "0")
        // its messages in English, an autostash's conflict is told by them
        .env("LC_ALL", "C")
        .env("GIT_EDITOR", "true")
        .env(
            "GIT_SSH_COMMAND",
            std::env::var("GIT_SSH_COMMAND").unwrap_or_else(|_| "ssh -o BatchMode=yes".into()),
        )
        .output()
        .await
        .map_err(|e| match e {
            // C-R19: the -C dir goes on the error
            Error::Process(mut p) => {
                p.cwd = Some(PathBuf::from(cwd));
                Error::Process(p)
            }
            other => other,
        })
}

pub(crate) async fn run(cwd: &str, args: &[&str]) -> Result<String> {
    Ok(told(cwd, args).await?.stdout)
}

/// `run`, any failure read as "".
pub(crate) async fn quiet(cwd: &str, args: &[&str]) -> String {
    run(cwd, args).await.unwrap_or_default()
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---- where a worktree stands

struct Status {
    upstream: Option<String>,
    /// (ahead, behind)
    ab: Option<(u32, u32)>,
    dirty: bool,
    unmerged: Vec<String>,
}

/// R54: porcelain v2 in one spawn, NUL separated so a path is never quoted.
async fn status_of(path: &str) -> Status {
    let out = quiet(path, &["status", "--porcelain=v2", "--branch", "-z"]).await;
    let mut status = Status {
        upstream: None,
        ab: None,
        dirty: false,
        unmerged: vec![],
    };
    let mut records = out.split('\0').filter(|r| !r.is_empty());
    while let Some(record) = records.next() {
        if let Some(upstream) = record.strip_prefix("# branch.upstream ") {
            status.upstream = Some(upstream.to_string());
        } else if let Some(ab) = record.strip_prefix("# branch.ab ") {
            let mut n = ab
                .split(' ')
                .map(|n| n.parse::<i64>().map_or(0, |n| n.unsigned_abs() as u32));
            status.ab = Some((n.next().unwrap_or(0), n.next().unwrap_or(0)));
        } else if !record.starts_with('#') {
            status.dirty = true;
            if record.starts_with('u') {
                // `u XY sub m1 m2 m3 mW h1 h2 h3 path`
                status
                    .unmerged
                    .push(record.split(' ').skip(10).collect::<Vec<_>>().join(" "));
            } else if record.starts_with('2') {
                // a rename's record is followed by the path it had
                records.next();
            }
        }
    }
    status
}

/// `(\d+) <word>` in `git diff --shortstat`'s line, else 0.
fn count_of(short: &str, word: &str) -> u32 {
    short
        .match_indices(&format!(" {word}"))
        .find_map(|(i, _)| {
            let before = &short[..i];
            let digits = before.len() - before.trim_end_matches(|c: char| c.is_ascii_digit()).len();
            before[i - digits..].parse().ok()
        })
        .unwrap_or(0)
}

/// R55: how far from its upstream and from the base, what's uncommitted, and an operation it's stopped in.
pub(crate) async fn sync_of(path: &str, base: Option<&str>) -> Sync {
    let on_base = async {
        match base {
            Some(base) => {
                quiet(
                    path,
                    &["rev-list", "--left-right", "--count", &format!("{base}...HEAD")],
                )
                .await
            }
            None => String::new(),
        }
    };
    let (status, on_base, short, operation) = futures::join!(
        status_of(path),
        on_base,
        quiet(path, &["diff", "--shortstat", "HEAD"]),
        operation_in(path)
    );
    // a branch made off origin/main often tracks it: then its upstream is the base, counted once
    let up = if base.is_some() && status.upstream.as_deref() == base {
        None
    } else {
        status.ab
    };
    let from_base = Some(js_trim(&on_base)).filter(|t| !t.is_empty()).map(|t| {
        let mut n = t.split_whitespace().map(|n| n.parse::<u32>().unwrap_or(0));
        (n.next().unwrap_or(0), n.next().unwrap_or(0))
    });
    let unmerged = status.unmerged;
    // an autostash's conflict is only known from the pull or rebase that made it, until it's resolved
    if unmerged.is_empty() {
        lock(&STASHED).remove(path);
    }
    let stash_conflict = operation.is_none() && !unmerged.is_empty() && lock(&STASHED).contains(path);
    let base = base.filter(|_| from_base.is_some());
    Sync {
        ahead: up.map(|u| u.0),
        behind: up.map(|u| u.1),
        base: base.map(str::to_string),
        behind_base: base.and(from_base).map(|f| f.0),
        ahead_base: base.and(from_base).map(|f| f.1),
        added: count_of(&short, "insertion"),
        removed: count_of(&short, "deletion"),
        dirty: status.dirty,
        operation,
        stash_conflict,
        conflicts: (operation.is_some() || !unmerged.is_empty()).then_some(unmerged),
    }
}

const MARKS: [(&str, Operation); 5] = [
    ("rebase-merge", Operation::Rebase),
    ("rebase-apply", Operation::Rebase),
    ("MERGE_HEAD", Operation::Merge),
    ("CHERRY_PICK_HEAD", Operation::CherryPick),
    ("REVERT_HEAD", Operation::Revert),
];

/// R56: the operation git is stopped in, from the files it keeps while it is.
async fn operation_in(path: &str) -> Option<Operation> {
    let mut args = vec!["rev-parse"];
    for (mark, _) in MARKS {
        args.extend(["--git-path", mark]);
    }
    let out = quiet(path, &args).await;
    let lines: Vec<&str> = out.split('\n').collect();
    MARKS.iter().enumerate().find_map(|(i, (_, op))| {
        let p = js_trim(lines.get(i)?);
        // --git-path is relative to the worktree
        (!p.is_empty() && Path::new(path).join(p).exists()).then_some(*op)
    })
}

/// R57: the remote's default branch, `origin/main`, what worktrees start from and rebase onto.
pub(crate) async fn base_ref(main: &str) -> Option<String> {
    let head = quiet(
        main,
        &["symbolic-ref", "--quiet", "--short", "refs/remotes/origin/HEAD"],
    )
    .await;
    if !js_trim(&head).is_empty() {
        return Some(js_trim(&head).to_string());
    }
    for r in ["origin/main", "origin/master"] {
        if !js_trim(&quiet(main, &["rev-parse", "--verify", "--quiet", r]).await).is_empty() {
            return Some(r.to_string());
        }
    }
    None
}

/// `origin/main` → `main`: JS `replace(/^[^/]+\//, '')`.
pub(crate) fn strip_remote(base: &str) -> &str {
    match base.find('/') {
        Some(i) if i > 0 => &base[i + 1..],
        _ => base,
    }
}

// ---- fetching, once for all of a repo's worktrees (R58)

const EVERY_MS: f64 = 60_000.0;
const MOST_MS: f64 = 900_000.0;

#[derive(Default)]
struct Fetching {
    at: Option<f64>,
    error: Option<String>,
    running: Option<Shared<BoxFuture<'static, ()>>>,
    /// not before then, after a failure
    next: f64,
    failures: u32,
}

static FETCHES: LazyLock<Mutex<HashMap<String, Fetching>>> = LazyLock::new(Mutex::default);

/// worktrees whose pull or rebase left an autostash in conflict, by path
static STASHED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);

pub(crate) fn fetch_state(main: &str) -> FetchState {
    let fetches = lock(&FETCHES);
    let state = fetches.get(main);
    FetchState {
        at: state.and_then(|s| s.at),
        error: state.and_then(|s| s.error.clone()),
        fetching: state.is_some_and(|s| s.running.is_some()),
    }
}

/// Fetches now, or joins the fetch that's running (then `then` is dropped). Never fails: what went
/// wrong is kept for `fetch_state`. Runs whether or not the result is awaited.
pub(crate) fn fetch_now(main: &str, then: Option<BoxFuture<'static, ()>>) -> Shared<BoxFuture<'static, ()>> {
    let mut fetches = lock(&FETCHES);
    let state = fetches.entry(main.to_string()).or_default();
    if let Some(running) = &state.running {
        return running.clone();
    }
    let main = main.to_string();
    let task = sloppy_core::spawn(async move {
        let done = run(&main, &["fetch", "--quiet", "--no-tags", "--no-auto-gc", "--prune"]).await;
        let then = {
            let mut fetches = lock(&FETCHES);
            let state = fetches.entry(main.clone()).or_default();
            match done {
                Ok(_) => {
                    let at = now_ms();
                    state.at = Some(at);
                    state.error = None;
                    state.failures = 0;
                    state.next = at + EVERY_MS;
                    then
                }
                Err(e) => {
                    let said = match &e {
                        Error::Process(p) if !p.stderr.is_empty() => p.stderr.clone(),
                        Error::Process(p) => p.message(),
                        e => e.to_string(),
                    };
                    let error = js_trim(&said).split('\n').next().unwrap_or("").to_string();
                    state.failures += 1;
                    state.next = now_ms() + (EVERY_MS * 2f64.powi(state.failures as i32)).min(MOST_MS);
                    log("git", &format!("fetch in {main} failed: {error}"));
                    state.error = Some(error);
                    None
                }
            }
        };
        if let Some(then) = then {
            then.await;
        }
        lock(&FETCHES).entry(main.clone()).or_default().running = None;
        notify(&main);
    });
    let running = async move {
        let _ = task.await;
    }
    .boxed()
    .shared();
    state.running = Some(running.clone());
    running
}

/// Fetches when it's time to, without waiting on it.
pub(crate) fn fetch_if_due(main: &str, then: Option<BoxFuture<'static, ()>>) {
    let due = lock(&FETCHES)
        .get(main)
        .is_none_or(|s| s.running.is_none() && now_ms() >= s.next);
    if due {
        drop(fetch_now(main, then));
    }
}

// ---- what can be done about it

/// Where an autostash didn't go back cleanly git leaves conflict markers and keeps the stash,
/// and says so only on stderr.
async fn stashed_back(path: &str, said: &Output) -> Option<Vec<String>> {
    if !said.stderr.contains("Applying autostash resulted in conflicts") {
        return None;
    }
    lock(&STASHED).insert(path.to_string());
    Some(status_of(path).await.unmerged)
}

/// R59: up to its upstream, only by fast-forwarding.
pub(crate) async fn pull(path: &str) -> Result<PullOutcome> {
    let said = told(path, &["merge", "--ff-only", "--autostash", "@{upstream}"]).await?;
    Ok(PullOutcome {
        stash_conflicts: stashed_back(path, &said).await,
    })
}

/// R60: stopped on conflicts, they're left for the agent or an abort.
pub(crate) async fn rebase(path: &str, base: &str) -> Result<RebaseOutcome> {
    match told(path, &["rebase", "--autostash", "--quiet", base]).await {
        Ok(said) => Ok(RebaseOutcome {
            conflicts: None,
            stash_conflicts: stashed_back(path, &said).await,
        }),
        Err(e) => {
            let unmerged = status_of(path).await.unmerged;
            if unmerged.is_empty() {
                return Err(e);
            }
            Ok(RebaseOutcome {
                conflicts: Some(unmerged),
                stash_conflicts: None,
            })
        }
    }
}

/// R61
pub(crate) async fn abort_operation(path: &str) -> Result<()> {
    let Some(op) = operation_in(path).await else {
        return Err(Error::bad("Nothing is in progress to abort"));
    };
    let op = match op {
        Operation::Rebase => "rebase",
        Operation::Merge => "merge",
        Operation::CherryPick => "cherry-pick",
        Operation::Revert => "revert",
    };
    run(path, &[op, "--abort"]).await?;
    Ok(())
}

/// R62: to its upstream, or the first time to one of its name on origin. Forced with a lease
/// after a rebase, never the default branch.
pub(crate) async fn push(path: &str, base: Option<&str>) -> Result<()> {
    let branch = quiet(path, &["symbolic-ref", "--quiet", "--short", "HEAD"]).await;
    let branch = js_trim(&branch);
    if branch.is_empty() {
        return Err(Error::bad("A detached HEAD has no branch to push"));
    }
    let upstream = quiet(path, &["rev-parse", "--abbrev-ref", "@{upstream}"]).await;
    let upstream = js_trim(&upstream);
    let mut args = vec!["push", "--quiet"];
    if base.is_some_and(|b| branch != strip_remote(b)) {
        args.extend(["--force-with-lease", "--force-if-includes"]);
    }
    // a branch made off origin/main may track it: its own is made then
    if upstream.is_empty() || Some(upstream) == base {
        args.extend(["--set-upstream", "origin", "HEAD"]);
    }
    run(path, &args).await?;
    Ok(())
}

/// Onto a branch there already is, in place: a remote's as the local branch git makes to track it. What's
/// uncommitted comes along, or git refuses and says which files are in the way.
pub(crate) async fn switch(path: &str, branch: &str) -> Result<()> {
    let exists = async |r: String| run(path, &["rev-parse", "--verify", "--quiet", &r]).await.is_ok();
    let local = if exists(format!("refs/heads/{branch}")).await {
        branch
    } else if exists(format!("refs/remotes/{branch}")).await {
        strip_remote(branch)
    } else {
        return Err(Error::bad(format!("{branch} isn't a branch")));
    };
    run(path, &["switch", "--quiet", local]).await?;
    Ok(())
}

// ---- the commands (R63)

pub(crate) fn notify(main: &str) {
    crate::watch::notify(main);
}

/// The main checkout and the worktree, when git may act in it: not while an agent works there.
async fn idle(repo: &str, cwd: &str) -> Result<(String, String)> {
    let main = main_checkout(repo).await?;
    let path = check_worktree(&main, cwd).await?;
    if crate::api::busy_in(&path) {
        return Err(Error::bad(
            "An agent is working in this worktree, wait for its turn to end",
        ));
    }
    Ok((main, path))
}

/// R63: `fetch_now(main)`.
pub async fn fetch_repo(repo: &str) -> Result<()> {
    // the stream reads it again once it's done, a fetch tells of itself
    fetch_now(&main_checkout(repo).await?, None).await;
    Ok(())
}

/// R63: `pull(idle)` → notify.
pub async fn pull_worktree(repo: &str, cwd: &str) -> Result<PullOutcome> {
    let (main, path) = idle(repo, cwd).await?;
    let done = pull(&path).await?;
    notify(&main);
    Ok(done)
}

/// R63: `idle`, `base_ref`, then `rebase` → notify.
pub async fn rebase_worktree(repo: &str, cwd: &str) -> Result<RebaseOutcome> {
    let (main, path) = idle(repo, cwd).await?;
    let Some(base) = base_ref(&main).await else {
        return Err(Error::bad("There is no origin/main to rebase onto"));
    };
    let done = rebase(&path, &base).await?;
    notify(&main);
    Ok(done)
}

/// R63: `push(idle, base_ref)` → notify.
pub async fn push_worktree(repo: &str, cwd: &str) -> Result<()> {
    let (main, path) = idle(repo, cwd).await?;
    push(&path, base_ref(&main).await.as_deref()).await?;
    notify(&main);
    Ok(())
}

/// `switch(idle)` → notify.
pub async fn switch_worktree(repo: &str, cwd: &str, branch: &str) -> Result<()> {
    let (main, path) = idle(repo, cwd).await?;
    switch(&path, branch).await?;
    notify(&main);
    Ok(())
}

/// R63: `idle`, close the path's terminals, then `remove_worktree(force)` → notify.
pub async fn delete_worktree(repo: &str, cwd: &str, force: bool) -> Result<()> {
    let (main, path) = idle(repo, cwd).await?;
    // first: a dev server running in one writes into the folder as it's deleted
    close_terminals(&main, &path).await;
    remove_worktree(repo, &path, force).await?;
    notify(&main);
    Ok(())
}

/// A deleted worktree's terminals close first (D8-WP6).
async fn close_terminals(main: &str, path: &str) {
    for t in crate::terminals::get_terminals(main, path).await.unwrap_or_default() {
        let _ = crate::terminals::close_terminal_in(main, path, &t.id).await;
    }
}

/// R63: `abort_operation(idle)` → notify.
pub async fn abort_worktree(repo: &str, cwd: &str) -> Result<()> {
    let (main, path) = idle(repo, cwd).await?;
    abort_operation(&path).await?;
    notify(&main);
    Ok(())
}

/// 80 §9.1 "Worktree" and "Push".
#[cfg(test)]
mod tests;
