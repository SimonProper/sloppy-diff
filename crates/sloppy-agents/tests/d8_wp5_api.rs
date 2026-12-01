//! owner: D8-WP5 — 80 R64, R66: the remote layer's checks, through the public API. Nothing here starts Claude Code.

use std::process::Command;

use futures::StreamExt;
use sloppy_agents::*;
use sloppy_core::types::{Effort, Mode};
use sloppy_git::testing::{ISOLATED, TestRepo};

fn repo() -> TestRepo {
    sloppy_core::init_for_tests();
    let r = TestRepo::new("sloppy-code-d8-wp5-");
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["commit", "-q", "--allow-empty", "-m", "one"],
    ] {
        let ok = Command::new("git")
            .args(["-C", r.root(), "-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .envs(ISOLATED)
            .status()
            .unwrap()
            .success();
        assert!(ok, "git {args:?}");
    }
    r
}

fn start(repo: &str, cwd: &str, text: &str) -> StartSession {
    StartSession {
        repo: repo.into(),
        cwd: Some(cwd.into()),
        text: text.into(),
        mode: Mode::Auto,
        model: "default".into(),
        effort: Effort::Default,
        base: None,
        checkout: false,
        images: vec![],
    }
}

async fn message<T: std::fmt::Debug>(r: impl Future<Output = sloppy_core::Result<T>>) -> String {
    r.await.unwrap_err().to_string()
}

#[tokio::test]
async fn starting_needs_words_and_a_worktree() {
    let r = repo();
    assert_eq!(
        message(start_session(start(r.root(), r.root(), " \n "))).await,
        "Say what to do first"
    );
    let elsewhere = format!("{}/x", r.root());
    assert_eq!(
        message(start_session(start(r.root(), &elsewhere, "go"))).await,
        format!("{elsewhere} isn't a worktree of {}", r.root())
    );
}

#[tokio::test]
async fn session_calls_check_the_id_and_the_text() {
    let r = repo();
    let (root, id) = (r.root(), "00000000-0000-4000-8000-0000000000d1");
    assert_eq!(
        message(send_message(root, id, "  ", &[], false)).await,
        "Say something first"
    );
    assert_eq!(
        message(fork_and_send_message(root, id, "", &[])).await,
        "Say something first"
    );
    assert_eq!(message(set_session_open(root, "nope", true)).await, "Not a session id");
    assert_eq!(message(change_model(root, id, "op us".into())).await, "Not a model");
    let first = follow_session(root.into(), "nope".into()).next().await.unwrap();
    assert_eq!(first.unwrap_err().to_string(), "Not a session id");
    // a well-formed id with no file is the read's error, as a bad request
    assert!(matches!(
        see_session(root, id).await,
        Err(sloppy_core::Error::BadRequest(_))
    ));
}

#[tokio::test]
#[allow(clippy::await_holding_lock)] // test_lock guards the CLAUDE_CONFIG_DIR override for the whole test
async fn opening_a_terminals_session_checks_it_is_there() {
    let r = repo();
    let config = format!("{}/.claude", r.root());
    let _lock = sloppy_core::env::test_lock();
    let _config = sloppy_core::env::override_var("CLAUDE_CONFIG_DIR", Some(&config));
    assert_eq!(
        message(open_claude_code_session(r.root(), r.root(), "nope".into())).await,
        "Not a session id"
    );
    assert_eq!(
        message(open_claude_code_session(
            r.root(),
            r.root(),
            "00000000-0000-4000-8000-0000000000d2".into()
        ))
        .await,
        "Claude Code doesn't have that session anymore"
    );
    assert!(!busy_in(r.root()));
}
