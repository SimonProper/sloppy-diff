//! owner: C-WP5 — 02 §12 `process` (tests with real children)

use std::time::{Duration, Instant};

use sloppy_core::process::{Cmd, Exited, Killer, StderrTail};
use sloppy_core::{Error, Failure, ProcessError};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};

fn process_err(r: sloppy_core::Result<sloppy_core::process::Output>) -> ProcessError {
    match r {
        Err(Error::Process(p)) => p,
        Err(e) => panic!("not a process error: {e}"),
        Ok(o) => panic!("succeeded: {:?}", o.stdout),
    }
}

fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 only checks the pid.
    unsafe { libc::kill(pid, 0) == 0 }
}

#[tokio::test]
async fn exit_keeps_stdout_and_shows_stderr() {
    let e = process_err(
        Cmd::new("sh")
            .args(["-c", "echo out; echo err >&2; exit 3"])
            .output()
            .await,
    );
    assert_eq!(e.failure, Failure::Exit);
    assert_eq!(e.code, Some(3));
    assert_eq!(e.stdout, "out\n");
    assert_eq!(e.to_string(), "err");
    assert_eq!(e.argv, ["-c", "echo out; echo err >&2; exit 3"]);
}

#[tokio::test]
async fn timeout_kills() {
    let since = Instant::now();
    let e = process_err(
        Cmd::new("sleep")
            .arg("5")
            .timeout(Duration::from_millis(100))
            .output()
            .await,
    );
    assert_eq!(e.failure, Failure::TimedOut(Duration::from_millis(100)));
    assert!(since.elapsed() < Duration::from_secs(2));
}

#[tokio::test]
async fn max_buffer() {
    let e = process_err(Cmd::new("head").args(["-c", "2097152", "/dev/zero"]).output().await);
    assert_eq!(e.failure, Failure::MaxBuffer);
    assert_eq!(e.message(), "stdout maxBuffer length exceeded");
    // exactly at the cap is fine
    let out = Cmd::new("head")
        .args(["-c", "1048576", "/dev/zero"])
        .output()
        .await
        .unwrap();
    assert_eq!(out.stdout.len(), 1 << 20);
}

#[tokio::test]
async fn big_stdin_does_not_deadlock() {
    let input = vec![b'x'; 8 << 20];
    let out = tokio::time::timeout(
        Duration::from_secs(20),
        Cmd::new("cat").stdin(input).max_output(16 << 20).output(),
    )
    .await
    .expect("deadlocked")
    .unwrap();
    assert_eq!(out.stdout.len(), 8 << 20);
}

#[tokio::test]
async fn dropping_output_kills_the_child() {
    let dir = std::env::temp_dir().join(format!("sloppy-c-wp5-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("pid");
    let script = format!("echo $$ > '{}'; exec sleep 30", file.display());
    let run = Cmd::new("sh").args(["-c", &script]).output();
    assert!(tokio::time::timeout(Duration::from_millis(500), run).await.is_err());
    let pid: i32 = std::fs::read_to_string(&file).unwrap().trim().parse().unwrap();
    let since = Instant::now();
    while alive(pid) {
        assert!(since.elapsed() < Duration::from_secs(1), "pid {pid} still there");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn killer_sends_one_sigterm() {
    let mut s = Cmd::new("sh")
        .args(["-c", "trap 'echo term' TERM; echo ready; while :; do sleep 0.05; done"])
        .spawn()
        .unwrap();
    let mut out = BufReader::new(s.child.stdout.take().unwrap());
    let mut line = String::new();
    out.read_line(&mut line).await.unwrap();
    assert_eq!(line, "ready\n");
    s.killer.kill();
    s.killer.clone().kill();
    tokio::time::sleep(Duration::from_millis(500)).await;
    s.child.start_kill().unwrap();
    let mut rest = String::new();
    out.read_to_string(&mut rest).await.unwrap();
    assert_eq!(rest, "term\n");
    assert_eq!(s.exited.wait().await, None); // SIGKILL: a signal, no code
    s.killer.kill(); // after exit: a no-op
}

#[tokio::test]
async fn exited_reports_the_code_after_the_child_is_dropped() {
    let s = Cmd::new("sh")
        .args(["-c", "exit 7"])
        .kill_on_drop(false)
        .spawn()
        .unwrap();
    drop(s.child);
    let exited = s.exited.clone();
    assert_eq!(exited.wait().await, Some(7));
    assert_eq!(s.exited.wait().await, Some(7));
    s.killer.kill();
}

#[tokio::test]
async fn sigterm_ends_a_spawned_child() {
    let mut s = Cmd::new("sleep").arg("30").spawn().unwrap();
    s.killer.kill();
    assert_eq!(s.exited.wait().await, None);
    assert!(s.child.wait().await.unwrap().code().is_none());
}

#[tokio::test]
async fn spawn_writes_stdin_and_tails_stderr() {
    let mut s = Cmd::new("sh")
        .args(["-c", "cat; printf 'héllo wörld' >&2"])
        .stdin("in")
        .spawn()
        .unwrap();
    let tail = StderrTail::capture(s.child.stderr.take().unwrap(), 5, None);
    let mut out = String::new();
    s.child.stdout.take().unwrap().read_to_string(&mut out).await.unwrap();
    assert_eq!(out, "in");
    assert_eq!(s.exited.wait().await, Some(0));
    let since = Instant::now();
    while tail.get() != "wörld" {
        assert!(since.elapsed() < Duration::from_secs(1), "tail {:?}", tail.get());
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn missing_program() {
    let e = Cmd::new("sloppy-no-such-program").spawn().err().unwrap();
    assert!(matches!(&e, Error::Process(p) if p.not_found()));
    assert_eq!(e.to_string(), "spawn sloppy-no-such-program ENOENT");
    let e = process_err(Cmd::new("sloppy-no-such-program").output().await);
    assert!(e.not_found());
}

#[tokio::test]
async fn cwd_env_and_display_args() {
    let out = Cmd::new("sh")
        .args(["-c", "pwd; echo \"$SLOPPY_A-$HOME\""])
        .cwd("/")
        .env("SLOPPY_A", "a")
        .env_remove("HOME")
        .output()
        .await
        .unwrap();
    assert_eq!(out.stdout, "/\na-\n");
    let e = process_err(
        Cmd::new("git")
            .args(["-C", "/nonexistent-sloppy", "status"])
            .display_args(vec!["status".into()])
            .output()
            .await,
    );
    assert_eq!(e.args, ["status"]);
    assert_eq!(e.argv, ["-C", "/nonexistent-sloppy", "status"]);
    assert_eq!(
        e.to_string(),
        "cannot change to '/nonexistent-sloppy': No such file or directory"
    );
}

#[tokio::test]
async fn logged_output_passes_through() {
    let out = Cmd::new("echo")
        .arg("hi")
        .logged("test", "echo hi".into())
        .output()
        .await
        .unwrap();
    assert_eq!(out.stdout, "hi\n");
}

#[tokio::test]
async fn stand_ins_for_a_failed_spawn() {
    Killer::default().kill();
    assert_eq!(Exited::new(async { None }).wait().await, None);
    assert_eq!(StderrTail::default().get(), "");
}
