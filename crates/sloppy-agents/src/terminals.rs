//! owner: D8-WP6 — 80 §6.7 R73–R76: PTY shells, replay buffer, scripts

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use futures::Stream;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use indexmap::IndexMap;
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use sloppy_core::types::{Scripts, TerminalEvent, TerminalInfo};
use sloppy_core::{Error, Result};

use crate::worktrees::{check_worktree, main_checkout};

/// The replay buffer: the last million bytes (R73).
const SCROLLBACK: usize = 1_000_000;

/// A shell in a worktree and who's watching it.
struct Live {
    pid: Option<u32>,
    master: Mutex<Box<dyn MasterPty + Send>>,
    /// Its own lock: a write can block on a full PTY while the reader still needs `state`.
    writer: Mutex<Box<dyn Write + Send>>,
    state: Mutex<State>,
}

struct State {
    info: TerminalInfo,
    out: Vec<u8>,
    watchers: Vec<UnboundedSender<TerminalEvent>>,
}

/// Insertion order = oldest first.
static TERMINALS: LazyLock<Mutex<IndexMap<String, Arc<Live>>>> = LazyLock::new(Mutex::default);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// R75: checks the worktree, then the terminals in `cwd`, oldest first.
pub async fn get_terminals(repo: &str, cwd: &str) -> Result<Vec<TerminalInfo>> {
    let (_, path) = worktree(repo, cwd).await?;
    Ok(list_terminals(&path))
}

/// R75: `run` types the repo's run script into a terminal titled `Run`, else `Terminal`. `size` is the
/// columns and rows it starts at, so the shell's first prompt is drawn for the width it's shown in; (0, 0)
/// when that isn't known yet.
pub async fn new_terminal(repo: &str, cwd: &str, run: bool, size: (u16, u16)) -> Result<TerminalInfo> {
    let (main, path) = worktree(repo, cwd).await?;
    let command = if run {
        get_scripts(&main).await?.run
    } else {
        String::new()
    };
    if run && command.trim().is_empty() {
        return Err(Error::bad("This repo has no run script, see Settings"));
    }
    open_terminal(&path, &main, if run { "Run" } else { "Terminal" }, &command, size)
}

pub async fn close_terminal_in(repo: &str, cwd: &str, id: &str) -> Result<()> {
    close_terminal(id)
}

/// Synchronous, so typed order is kept. Ignored once the terminal has exited.
pub fn type_in_terminal(id: &str, data: &[u8]) -> Result<()> {
    let term = get(id)?;
    if lock(&term.state).info.exited.is_none() {
        // ponytail: a write to a shell that just died fails; node-pty dropped it too
        let _ = lock(&term.writer).write_all(data);
    }
    Ok(())
}

pub fn size_terminal(id: &str, cols: u16, rows: u16) -> Result<()> {
    let term = get(id)?;
    if lock(&term.state).info.exited.is_none() {
        let size = PtySize {
            cols: cols.max(2),
            rows: rows.max(1),
            ..PtySize::default()
        };
        let _ = lock(&term.master).resize(size);
    }
    Ok(())
}

/// R74: `Data(replay)` first, then live `Data`, and `Exit(code)` ends it. Fails with "That terminal is closed".
pub fn watch_terminal(id: &str) -> Result<impl Stream<Item = TerminalEvent> + Send + 'static + use<>> {
    let term = get(id)?;
    let (tx, rx) = unbounded();
    let mut state = lock(&term.state);
    let _ = tx.unbounded_send(TerminalEvent::Data(state.out.clone()));
    match state.info.exited {
        Some(code) => drop(tx.unbounded_send(TerminalEvent::Exit(code))),
        // dropping the stream closes `rx`; the next chunk drops the watcher
        None => state.watchers.push(tx),
    }
    Ok(rx)
}

/// R76
pub async fn get_scripts(repo: &str) -> Result<Scripts> {
    let path = scripts_path(&main_checkout(repo).await?);
    match tokio::fs::read_to_string(path).await {
        Ok(text) => Ok(serde_json::from_str(&text).map_err(|e| Error::msg(e.to_string()))?),
        Err(_) => Ok(Scripts::default()),
    }
}

/// R76: both trimmed; creates the dir.
pub async fn set_scripts(repo: &str, scripts: Scripts) -> Result<()> {
    let path = scripts_path(&main_checkout(repo).await?);
    let scripts = Scripts {
        setup: scripts.setup.trim().to_string(),
        run: scripts.run.trim().to_string(),
        checks: scripts.checks.trim().to_string(),
    };
    if let Some(dir) = path.parent() {
        tokio::fs::create_dir_all(dir).await?;
    }
    sloppy_core::json::write_json_tabs(&path, &scripts).await
}

fn scripts_path(main: &str) -> PathBuf {
    sloppy_core::paths::repo_dir(main).join("worktree-scripts.json")
}

async fn worktree(repo: &str, cwd: &str) -> Result<(String, String)> {
    let main = main_checkout(repo).await?;
    let path = check_worktree(&main, cwd).await?;
    Ok((main, path))
}

fn get(id: &str) -> Result<Arc<Live>> {
    lock(&TERMINALS)
        .get(id)
        .cloned()
        .ok_or_else(|| Error::bad("That terminal is closed"))
}

/// R73: a login shell in `cwd`, `command` typed into it. D8-WP5 opens Setup terminals with it.
pub(crate) fn open_terminal(
    cwd: &str,
    repo: &str,
    title: &str,
    command: &str,
    size: (u16, u16),
) -> Result<TerminalInfo> {
    let shell = sloppy_core::env::var("SHELL").unwrap_or_else(|| "/bin/zsh".into());
    open_in(&shell, std::env::vars_os(), cwd, repo, title, command, size)
}

/// The terminal the app was started in hands down its variables; a shell that saw them would set
/// itself up for that terminal (or report to herdr as that pane).
fn outside(key: &OsString) -> bool {
    const INSIDE: [&str; 8] = [
        "TERM_PROGRAM",
        "TERMINFO",
        "GHOSTTY_",
        "HERDR_",
        "TMUX",
        "ITERM_",
        "KITTY_",
        "WEZTERM_",
    ];
    let key = key.to_string_lossy();
    !INSIDE.iter().any(|p| key.starts_with(p))
}

fn open_in(
    shell: &str,
    env: impl IntoIterator<Item = (OsString, OsString)>,
    cwd: &str,
    repo: &str,
    title: &str,
    command: &str,
    (cols, rows): (u16, u16),
) -> Result<TerminalInfo> {
    let failed = |e: &dyn std::fmt::Display| Error::msg(e.to_string());
    let pair = native_pty_system()
        .openpty(PtySize {
            rows: if rows == 0 { 24 } else { rows },
            cols: if cols == 0 { 80 } else { cols.max(2) },
            ..PtySize::default()
        })
        .map_err(|e| failed(&e))?;
    let mut cmd = CommandBuilder::new(shell);
    cmd.arg("-l");
    cmd.cwd(cwd);
    cmd.env_clear();
    for (k, v) in env.into_iter().filter(|(k, _)| outside(k)) {
        cmd.env(k, v);
    }
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    cmd.env("SLOPPY_ROOT", repo);
    cmd.env("SLOPPY_WORKTREE", cwd);
    let mut child = pair.slave.spawn_command(cmd).map_err(|e| failed(&e))?;
    drop(pair.slave); // or the reader never sees EOF
    let mut reader = pair.master.try_clone_reader().map_err(|e| failed(&e))?;
    let writer = pair.master.take_writer().map_err(|e| failed(&e))?;

    let info = TerminalInfo {
        id: uuid::Uuid::new_v4().to_string(),
        cwd: cwd.into(),
        title: title.into(),
        exited: None,
    };
    let term = Arc::new(Live {
        pid: child.process_id(),
        master: Mutex::new(pair.master),
        writer: Mutex::new(writer),
        state: Mutex::new(State {
            info: info.clone(),
            out: Vec::new(),
            watchers: Vec::new(),
        }),
    });
    lock(&TERMINALS).insert(info.id.clone(), term.clone());
    // typed as if by hand: ^C leaves the shell, ↑ has it again
    let command = command.trim();
    if !command.is_empty() {
        let _ = lock(&term.writer).write_all(format!("{command}\r").as_bytes());
    }

    let (done, read_all) = std::sync::mpsc::channel::<()>();
    let reading = term.clone();
    std::thread::spawn(move || {
        let mut buf = [0u8; 16 * 1024];
        while let Ok(n @ 1..) = reader.read(&mut buf) {
            let mut state = lock(&reading.state);
            state.out.extend_from_slice(&buf[..n]);
            keep_last(&mut state.out, SCROLLBACK);
            state
                .watchers
                .retain(|w| w.unbounded_send(TerminalEvent::Data(buf[..n].to_vec())).is_ok());
        }
        drop(done);
    });
    std::thread::spawn(move || {
        // a signal reads as 0, as node-pty's exitCode did
        let code = child
            .wait()
            .map_or(0, |s| if s.signal().is_some() { 0 } else { s.exit_code() as i32 });
        // ponytail: the last output can trail the exit; wait for EOF, but not on a background job
        // that keeps the PTY open
        let _ = read_all.recv_timeout(Duration::from_millis(500));
        let mut state = lock(&term.state);
        state.info.exited = Some(code);
        for w in std::mem::take(&mut state.watchers) {
            let _ = w.unbounded_send(TerminalEvent::Exit(code));
        }
    });
    Ok(info)
}

/// R74: the worktree's terminals, oldest first.
pub(crate) fn list_terminals(cwd: &str) -> Vec<TerminalInfo> {
    lock(&TERMINALS)
        .values()
        .map(|t| lock(&t.state).info.clone())
        .filter(|t| t.cwd == cwd)
        .collect()
}

/// R74: hangs up on the shell, which takes what it runs with it.
pub(crate) fn close_terminal(id: &str) -> Result<()> {
    let term = get(id)?;
    if lock(&term.state).info.exited.is_none()
        && let Some(pid) = term.pid
    {
        // SAFETY: plain kill(2) on our own child's pid.
        unsafe { libc::kill(pid as libc::pid_t, libc::SIGHUP) };
    }
    lock(&TERMINALS).shift_remove(id);
    Ok(())
}

/// Keeps the last `cap` bytes, cut forward to a UTF-8 char boundary.
fn keep_last(out: &mut Vec<u8>, cap: usize) {
    if out.len() > cap {
        let mut start = out.len() - cap;
        while out.get(start).is_some_and(|b| b & 0xC0 == 0x80) {
            start += 1;
        }
        out.drain(..start);
    }
}

/// 80 §9.3, inline: `open_terminal` and friends are crate-private. The shell is `/bin/sh`.
#[cfg(test)]
mod tests {

    use futures::StreamExt;

    use super::*;

    /// Everything a watcher gets until the stream ends.
    async fn watched(id: &str) -> (String, Option<i32>) {
        let mut events = Box::pin(watch_terminal(id).unwrap());
        let (mut out, mut exit) = (Vec::new(), None);
        tokio::time::timeout(Duration::from_secs(20), async {
            while let Some(event) = events.next().await {
                match event {
                    TerminalEvent::Data(d) => out.extend(d),
                    TerminalEvent::Exit(code) => exit = Some(code),
                }
            }
        })
        .await
        .expect("the stream ends");
        (String::from_utf8_lossy(&out).into_owned(), exit)
    }

    fn sh(cwd: &str, title: &str, command: &str, extra: &[(&str, &str)]) -> TerminalInfo {
        let env = std::env::vars_os().chain(extra.iter().map(|(k, v)| (OsString::from(k), OsString::from(v))));
        open_in("/bin/sh", env, cwd, "/repo", title, command, (0, 0)).unwrap()
    }

    #[tokio::test]
    async fn runs_the_command_replays_it_late_and_closes() {
        let cwd = std::env::current_dir().unwrap().to_string_lossy().into_owned();
        let term = sh(&cwd, "Run", r#"echo "$SLOPPY_ROOT"; exit 3"#, &[]);
        assert_eq!(watched(&term.id).await.1, Some(3));
        let (replay, exit) = watched(&term.id).await;
        assert!(replay.contains("/repo"), "{replay:?}");
        assert_eq!(exit, Some(3));
        let info = TerminalInfo {
            id: term.id.clone(),
            cwd: cwd.clone(),
            title: "Run".into(),
            exited: Some(3),
        };
        assert_eq!(list_terminals(&cwd), [info]);
        close_terminal(&term.id).unwrap();
        assert_eq!(list_terminals(&cwd), []);
    }

    #[tokio::test]
    async fn does_not_see_the_outer_terminal() {
        let cwd = std::env::temp_dir().to_string_lossy().into_owned();
        let command = r#"echo "[$HERDR_PANE_ID|$TERM_PROGRAM|$TERM]"; exit"#;
        let term = sh(
            &cwd,
            "Terminal",
            command,
            &[("HERDR_PANE_ID", "p1"), ("TERM_PROGRAM", "ghostty")],
        );
        let (out, _) = watched(&term.id).await;
        close_terminal(&term.id).unwrap();
        assert!(out.contains("[||xterm-256color]"), "{out:?}");
    }

    #[test]
    fn keeps_the_last_bytes_from_a_char_boundary() {
        let mut out = "aé€x".as_bytes().to_vec(); // a, é (2), € (3), x
        keep_last(&mut out, 4);
        assert_eq!(out, "€x".as_bytes());
        let mut out = b"abc".to_vec();
        keep_last(&mut out, 4);
        assert_eq!(out, b"abc");
    }

    #[test]
    fn closed_terminals_say_so() {
        let closed = "That terminal is closed";
        assert_eq!(type_in_terminal("nope", b"x").unwrap_err().to_string(), closed);
        assert_eq!(size_terminal("nope", 80, 24).unwrap_err().to_string(), closed);
        assert_eq!(watch_terminal("nope").err().unwrap().to_string(), closed);
        assert_eq!(close_terminal("nope").unwrap_err().to_string(), closed);
    }
}
