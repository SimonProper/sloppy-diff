//! owner: D8-WP6 — 80 R74–R76 through the public API (the §9.3 goldens are inline in terminals.rs).

use std::sync::Once;
use std::time::Duration;

use futures::StreamExt;
use sloppy_agents::*;
use sloppy_core::types::{Scripts, TerminalEvent};
use sloppy_git::testing::TestRepo;

/// A repo on `main` with one commit; `$SHELL` is `/bin/sh` for the whole binary.
fn repo() -> TestRepo {
    static SH: Once = Once::new();
    SH.call_once(|| {
        sloppy_core::init_for_tests();
        std::mem::forget(sloppy_core::env::override_var("SHELL", Some("/bin/sh")));
    });
    let r = TestRepo::new("sloppy-code-d8-wp6-");
    r.git(&["init", "-q", "-b", "main"]);
    r.commit("one");
    r
}

#[tokio::test]
async fn scripts_are_trimmed_tab_json() {
    let r = repo();
    assert_eq!(get_scripts(r.root()).await.unwrap(), Scripts::default());
    let scripts = Scripts {
        setup: "  pnpm i ".into(),
        run: "\npnpm dev\n".into(),
        checks: " pnpm test ".into(),
    };
    set_scripts(r.root(), scripts).await.unwrap();
    let file = sloppy_core::paths::repo_dir(r.root()).join("worktree-scripts.json");
    assert_eq!(
        std::fs::read_to_string(file).unwrap(),
        "{\n\t\"setup\": \"pnpm i\",\n\t\"run\": \"pnpm dev\",\n\t\"checks\": \"pnpm test\"\n}"
    );
    let saved = Scripts {
        setup: "pnpm i".into(),
        run: "pnpm dev".into(),
        checks: "pnpm test".into(),
    };
    assert_eq!(get_scripts(r.root()).await.unwrap(), saved);
}

#[tokio::test]
async fn a_missing_field_reads_as_blank() {
    let r = repo();
    let dir = sloppy_core::paths::repo_dir(r.root());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("worktree-scripts.json"), r#"{"run": "make"}"#).unwrap();
    let scripts = Scripts {
        setup: String::new(),
        run: "make".into(),
        checks: String::new(),
    };
    assert_eq!(get_scripts(r.root()).await.unwrap(), scripts);
}

#[tokio::test]
async fn run_needs_a_run_script() {
    let r = repo();
    let err = new_terminal(r.root(), r.root(), true, (0, 0)).await.unwrap_err();
    assert_eq!(err.to_string(), "This repo has no run script, see Settings");
}

#[tokio::test]
async fn only_a_worktree_has_terminals() {
    let r = repo();
    let elsewhere = format!("{}/x", r.root());
    let err = get_terminals(r.root(), &elsewhere).await.unwrap_err();
    assert_eq!(err.to_string(), format!("{elsewhere} isn't a worktree of {}", r.root()));
}

#[tokio::test]
async fn a_terminal_types_runs_and_closes() {
    let r = repo();
    let scripts = Scripts {
        setup: String::new(),
        run: "echo ran-$((40 + 2))".into(),
        checks: String::new(),
    };
    set_scripts(r.root(), scripts).await.unwrap();
    let term = new_terminal(r.root(), r.root(), true, (0, 0)).await.unwrap();
    assert_eq!(
        (term.cwd.as_str(), term.title.as_str(), term.exited),
        (r.root(), "Run", None)
    );
    assert_eq!(
        get_terminals(r.root(), r.root()).await.unwrap(),
        std::slice::from_ref(&term)
    );

    let mut events = Box::pin(watch_terminal(&term.id).unwrap());
    size_terminal(&term.id, 0, 0).unwrap(); // clamped to 2×1
    type_in_terminal(&term.id, b"exit 5\r").unwrap();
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
    .expect("the shell exits");
    assert!(String::from_utf8_lossy(&out).contains("ran-42"));
    assert_eq!(exit, Some(5));
    // ignored once it has exited
    type_in_terminal(&term.id, b"x").unwrap();
    size_terminal(&term.id, 80, 24).unwrap();
    assert_eq!(get_terminals(r.root(), r.root()).await.unwrap()[0].exited, Some(5));

    close_terminal_in(r.root(), r.root(), &term.id).await.unwrap();
    assert_eq!(get_terminals(r.root(), r.root()).await.unwrap(), []);
    let closed = "That terminal is closed";
    assert_eq!(type_in_terminal(&term.id, b"x").unwrap_err().to_string(), closed);
    assert_eq!(watch_terminal(&term.id).err().unwrap().to_string(), closed);
    let err = close_terminal_in(r.root(), r.root(), &term.id).await.unwrap_err();
    assert_eq!(err.to_string(), closed);
}
