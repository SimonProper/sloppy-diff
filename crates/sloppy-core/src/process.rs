//! owner: C-WP5 — 02 §11, C-R18, C-R19
//! Every child process: `Cmd::output()` for git/gh/osascript, `Cmd::spawn()` for long-lived CLIs.
//! macOS only (U2); the `Killer` / exit watcher have no other-OS branch. POST-V1(PV7)

use std::ffi::{OsStr, OsString};
use std::future::Future;
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::{ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::FutureExt;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::{ChildStderr, ChildStdin};

use crate::{Error, Failure, ProcessError, Result};

pub struct Cmd {
    program: OsString,
    args: Vec<OsString>,
    display_args: Option<Vec<String>>,
    cwd: Option<PathBuf>,
    env: Vec<(OsString, Option<OsString>)>,
    stdin: Option<Vec<u8>>,
    timeout: Option<Duration>,
    max_output: usize,
    kill_on_drop: bool,
    log: Option<(&'static str, String)>,
}

impl Cmd {
    pub fn new(program: impl AsRef<OsStr>) -> Cmd {
        Cmd {
            program: program.as_ref().to_owned(),
            args: Vec::new(),
            display_args: None,
            cwd: None,
            env: Vec::new(),
            stdin: None,
            timeout: None,
            max_output: 1024 * 1024,
            kill_on_drop: true,
            log: None,
        }
    }
    pub fn arg(mut self, a: impl AsRef<OsStr>) -> Cmd {
        self.args.push(a.as_ref().to_owned());
        self
    }
    pub fn args<I, A>(mut self, it: I) -> Cmd
    where
        I: IntoIterator<Item = A>,
        A: AsRef<OsStr>,
    {
        self.args.extend(it.into_iter().map(|a| a.as_ref().to_owned()));
        self
    }
    /// Recorded in ProcessError: `args` = what the caller asked for (git: without -C), `argv` = everything spawned.
    pub fn display_args(mut self, args: Vec<String>) -> Cmd {
        self.display_args = Some(args);
        self
    }
    /// Spawn cwd; default: inherit.
    pub fn cwd(mut self, dir: impl Into<PathBuf>) -> Cmd {
        self.cwd = Some(dir.into());
        self
    }
    /// Over the inherited env (no overrides = the plain env).
    pub fn env(mut self, k: impl AsRef<OsStr>, v: impl AsRef<OsStr>) -> Cmd {
        self.env.push((k.as_ref().to_owned(), Some(v.as_ref().to_owned())));
        self
    }
    pub fn env_remove(mut self, k: impl AsRef<OsStr>) -> Cmd {
        self.env.push((k.as_ref().to_owned(), None));
        self
    }
    /// Written by a task, then closed; default Stdio::null().
    pub fn stdin(mut self, bytes: impl Into<Vec<u8>>) -> Cmd {
        self.stdin = Some(bytes.into());
        self
    }
    /// Default: none. `output()` only.
    pub fn timeout(mut self, d: Duration) -> Cmd {
        self.timeout = Some(d);
        self
    }
    /// Stdout cap; default 1 MiB (Node maxBuffer). `output()` only.
    pub fn max_output(mut self, bytes: usize) -> Cmd {
        self.max_output = bytes;
        self
    }
    /// Default true.
    pub fn kill_on_drop(mut self, on: bool) -> Cmd {
        self.kill_on_drop = on;
        self
    }
    /// C-R8 `logged()`. `output()` only.
    pub fn logged(mut self, scope: &'static str, what: String) -> Cmd {
        self.log = Some((scope, what));
        self
    }

    fn command(&self, stdin: Stdio) -> tokio::process::Command {
        let mut c = tokio::process::Command::new(&self.program);
        c.args(&self.args)
            .stdin(stdin)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(self.kill_on_drop);
        if let Some(dir) = &self.cwd {
            c.current_dir(dir);
        }
        for (k, v) in &self.env {
            match v {
                Some(v) => c.env(k, v),
                None => c.env_remove(k),
            };
        }
        c
    }

    fn failed(&self, failure: Failure, code: Option<i32>, stdout: String, stderr: String) -> Error {
        let argv: Vec<String> = self.args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
        Error::Process(ProcessError {
            program: self.program.to_string_lossy().into_owned(),
            args: self.display_args.clone().unwrap_or_else(|| argv.clone()),
            argv,
            cwd: self.cwd.clone(),
            code,
            failure,
            stdout,
            stderr,
        })
    }

    /// Ok only on exit 0.
    pub async fn output(self) -> Result<Output> {
        match self.log.clone() {
            Some((scope, what)) => crate::logged(scope, &what, self.run()).await,
            None => self.run().await,
        }
    }

    async fn run(mut self) -> Result<Output> {
        let stdin = if self.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        };
        let mut child = match self.command(stdin).spawn() {
            Ok(child) => child,
            Err(e) => return Err(self.failed(Failure::Spawn(e.kind()), None, String::new(), String::new())),
        };
        let input = child.stdin.take().zip(self.stdin.take());
        let (stdout, stderr) = (child.stdout.take().expect("piped"), child.stderr.take().expect("piped"));
        let max = self.max_output;

        let work = async {
            let out = async {
                let mut buf = Vec::new();
                stdout.take(max as u64 + 1).read_to_end(&mut buf).await?;
                if buf.len() > max {
                    let _ = child.start_kill();
                }
                Ok::<_, std::io::Error>(buf)
            };
            let (_, out, err) = tokio::join!(write_stdin(input), out, read_all(stderr));
            let status = child.wait().await;
            (out, err, status)
        };
        let done = match self.timeout {
            Some(d) => tokio::time::timeout(d, work).await.ok(),
            None => Some(work.await),
        };
        let Some((out, err, status)) = done else {
            let _ = child.start_kill();
            return Err(self.failed(
                Failure::TimedOut(self.timeout.unwrap_or_default()),
                None,
                String::new(),
                String::new(),
            ));
        };
        let (out, err, status) = (out?, err?, status?);
        if out.len() > max {
            return Err(self.failed(Failure::MaxBuffer, None, String::new(), lossy(err)));
        }
        let (stdout, stderr) = (lossy(out), lossy(err));
        match status.code() {
            Some(0) => Ok(Output { stdout, stderr }),
            Some(code) => Err(self.failed(Failure::Exit, Some(code), stdout, stderr)),
            None => Err(self.failed(Failure::Signal, None, stdout, stderr)),
        }
    }

    /// stdin/stdout/stderr piped. With `.stdin(bytes)` a task writes them and closes stdin; otherwise
    /// `child.stdin` is the caller's. The caller may drop `child` (after taking its pipes): `exited` and
    /// `killer` do not need it.
    pub fn spawn(mut self) -> Result<Spawned> {
        let mut child = match self.command(Stdio::piped()).spawn() {
            Ok(child) => child,
            Err(e) => return Err(self.failed(Failure::Spawn(e.kind()), None, String::new(), String::new())),
        };
        if let Some(bytes) = self.stdin.take() {
            crate::spawn(write_stdin(child.stdin.take().map(|w| (w, bytes))));
        }
        let pid = child.id();
        let inner = Arc::new(KillerInner {
            pid,
            exited: AtomicBool::new(false),
            killed: AtomicBool::new(false),
        });
        let (tx, rx) = tokio::sync::oneshot::channel();
        // Registered before `child` leaves this fn, so nobody can have reaped it yet.
        let watch = pid.map(|pid| (pid, exit::attach(pid)));
        let flag = inner.clone();
        std::thread::Builder::new()
            .name("sloppy-exit".into())
            .spawn(move || {
                let code = watch.and_then(|(pid, kq)| exit::wait(pid, kq));
                flag.exited.store(true, Ordering::SeqCst);
                let _ = tx.send(code);
            })
            .map_err(Error::from)?;
        Ok(Spawned {
            child,
            killer: Killer(inner),
            exited: Exited::new(rx.map(|r| r.ok().flatten())),
        })
    }
}

/// Stdin by its own future, so a large input never deadlocks against stdout; every write error is
/// ignored (the exit reports the failure). Dropping the handle closes stdin.
async fn write_stdin(input: Option<(ChildStdin, Vec<u8>)>) {
    if let Some((mut w, bytes)) = input {
        let _ = w.write_all(&bytes).await;
    }
}

async fn read_all(mut r: impl AsyncRead + Unpin) -> std::io::Result<Vec<u8>> {
    let mut buf = Vec::new();
    r.read_to_end(&mut buf).await?;
    Ok(buf)
}

fn lossy(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

/// The exit code without reaping: kqueue `NOTE_EXIT | NOTE_EXITSTATUS` fires at exit whoever reaps,
/// so the caller's `Child` (or tokio's orphan reaper) still owns the zombie.
mod exit {
    use super::*;

    /// A kqueue watching `pid`, or None when the attach failed (the child is already exiting).
    pub(super) fn attach(pid: u32) -> Option<i32> {
        // SAFETY: plain syscalls on a zeroed kevent we own.
        unsafe {
            let kq = libc::kqueue();
            if kq < 0 {
                return None;
            }
            let mut ev: libc::kevent = std::mem::zeroed();
            ev.ident = pid as libc::uintptr_t;
            ev.filter = libc::EVFILT_PROC;
            ev.flags = libc::EV_ADD | libc::EV_ONESHOT;
            ev.fflags = libc::NOTE_EXIT | libc::NOTE_EXITSTATUS;
            if libc::kevent(kq, &ev, 1, std::ptr::null_mut(), 0, std::ptr::null()) < 0 {
                libc::close(kq);
                return None;
            }
            Some(kq)
        }
    }

    /// Blocks until `pid` exits: its code, None for a signal.
    pub(super) fn wait(pid: u32, kq: Option<i32>) -> Option<i32> {
        let Some(kq) = kq else { return wait_zombie(pid) };
        // SAFETY: kq is ours; the out-event is zeroed and sized 1.
        let status = unsafe {
            let mut out: libc::kevent = std::mem::zeroed();
            let n = loop {
                let n = libc::kevent(kq, std::ptr::null(), 0, &mut out, 1, std::ptr::null());
                if n >= 0 || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
                    break n;
                }
            };
            libc::close(kq);
            (n == 1 && out.flags & libc::EV_ERROR == 0).then_some(out.data as i32)
        };
        ExitStatus::from_raw(status?).code()
    }

    /// Attach failed because the child is already exiting: wait for the zombie without reaping it
    /// (`WNOWAIT`). It is still unreaped because `spawn` has not handed the `Child` out yet.
    fn wait_zombie(pid: u32) -> Option<i32> {
        // SAFETY: waitid fills the zeroed siginfo_t.
        unsafe {
            let mut info: libc::siginfo_t = std::mem::zeroed();
            loop {
                if libc::waitid(libc::P_PID, pid, &mut info, libc::WEXITED | libc::WNOWAIT) == 0 {
                    break;
                }
                if std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
                    return None;
                }
            }
            (info.si_code == libc::CLD_EXITED).then_some(info.si_status)
        }
    }
}

pub struct Output {
    pub stdout: String,
    pub stderr: String,
}

pub struct Spawned {
    pub child: tokio::process::Child,
    pub killer: Killer,
    pub exited: Exited,
}

/// kill(): SIGTERM once (unix), a no-op after exit. `Default` is a Killer with no process (a spawn
/// that failed, D4-R12).
#[derive(Clone, Default)]
pub struct Killer(Arc<KillerInner>);

#[derive(Default)]
struct KillerInner {
    pid: Option<u32>,
    exited: std::sync::atomic::AtomicBool,
    killed: std::sync::atomic::AtomicBool,
}

impl Killer {
    pub fn kill(&self) {
        let i = &self.0;
        let Some(pid) = i.pid else { return };
        if i.exited.load(Ordering::SeqCst) || i.killed.swap(true, Ordering::SeqCst) {
            return;
        }
        // ponytail: the exited flag is set a few µs after the exit, so a pid reaped and recycled
        // inside that window could be signalled; check the kqueue here if that ever matters.
        // SAFETY: kill(2) with a pid we spawned.
        unsafe {
            libc::kill(pid as libc::pid_t, libc::SIGTERM);
        }
    }
}

/// wait() -> exit code; None = could not start or killed by a signal.
#[derive(Clone)]
pub struct Exited(futures::future::Shared<futures::future::BoxFuture<'static, Option<i32>>>);

impl Exited {
    /// Any exit future, e.g. `async { None }` for a spawn that failed (D4-R12), or D4's waiter that
    /// runs the Codex cleanup before publishing the code.
    pub fn new(code: impl Future<Output = Option<i32>> + Send + 'static) -> Exited {
        Exited(code.boxed().shared())
    }

    pub async fn wait(&self) -> Option<i32> {
        self.0.clone().await
    }
}

/// The last `keep` chars of a child's stderr; optionally logs each chunk.
#[derive(Clone)]
pub struct StderrTail {
    text: Arc<Mutex<String>>,
    /// true once the pipe hit EOF; a child-less `Default` starts closed (gap D4-WP1-2)
    done: Arc<tokio::sync::watch::Sender<bool>>,
}

impl Default for StderrTail {
    fn default() -> Self {
        StderrTail {
            text: Arc::default(),
            done: Arc::new(tokio::sync::watch::channel(true).0),
        }
    }
}

impl StderrTail {
    pub fn capture(mut stderr: ChildStderr, keep: usize, log: Option<&'static str>) -> StderrTail {
        let tail = StderrTail {
            text: Arc::default(),
            done: Arc::new(tokio::sync::watch::channel(false).0),
        };
        let out = tail.text.clone();
        let done = tail.done.clone();
        crate::spawn(async move {
            let mut buf = [0u8; 8192];
            let mut pending = Vec::new(); // a UTF-8 char split across reads
            while let Ok(n @ 1..) = stderr.read(&mut buf).await {
                pending.extend_from_slice(&buf[..n]);
                let whole = match std::str::from_utf8(&pending) {
                    Ok(_) => pending.len(),
                    Err(e) if e.error_len().is_none() => e.valid_up_to(),
                    Err(_) => pending.len(),
                };
                let chunk = String::from_utf8_lossy(&pending[..whole]).into_owned();
                pending.drain(..whole);
                if let Some(scope) = log
                    && !chunk.trim().is_empty()
                {
                    crate::log(scope, chunk.trim());
                }
                let mut s = out.lock().unwrap();
                s.push_str(&chunk);
                let extra = s.chars().count().saturating_sub(keep);
                if extra > 0 {
                    let cut = s.char_indices().nth(extra).map_or(s.len(), |(i, _)| i);
                    s.drain(..cut);
                }
            }
            done.send_replace(true);
        });
        tail
    }
    pub fn get(&self) -> String {
        self.text.lock().unwrap().clone()
    }
    /// Resolves once stderr reached EOF (Node's `close` waits for this; `Exited` may come first).
    pub async fn closed(&self) {
        let mut rx = self.done.subscribe();
        let _ = rx.wait_for(|d| *d).await;
    }
}
