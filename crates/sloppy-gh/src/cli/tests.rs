use std::sync::{Arc, Mutex};

use sloppy_core::{Failure, ProcessError};

use super::*;

fn failed(failure: Failure, stderr: &str) -> Error {
    Error::Process(ProcessError {
        program: "gh".into(),
        args: vec!["pr".into(), "list".into()],
        argv: vec!["pr".into(), "list".into()],
        cwd: None,
        code: Some(1),
        failure,
        stdout: String::new(),
        stderr: stderr.into(),
    })
}

#[test]
fn check_pr_number_takes_a_positive_whole_number() {
    assert_eq!(check_pr_number("42").unwrap(), 42);
    assert_eq!(check_pr_number("9999999999").unwrap(), 9_999_999_999);
    for bad in [
        "0",
        "-1",
        "1.5",
        "01",
        "",
        "1;rm",
        "--help",
        "99999999999",
        "+1",
        " 1",
        "١",
    ] {
        let e = check_pr_number(bad).unwrap_err();
        assert_eq!(e.to_string(), format!("Invalid pull request number: {bad}"));
    }
}

#[tokio::test]
async fn gh_runs_in_root_with_its_input() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    stub::set("/stub/gh-input", move |c| {
        log.lock().unwrap().push(c.clone());
        Ok("out\n".into())
    });
    assert_eq!(gh("/stub/gh-input", &["api", "x"], Some("{}")).await.unwrap(), "out\n");
    let calls = seen.lock().unwrap().clone();
    assert_eq!(
        calls,
        [Call {
            program: "gh",
            root: "/stub/gh-input".into(),
            args: vec!["api".into(), "x".into()],
            input: Some("{}".into()),
        }]
    );
}

#[tokio::test]
async fn gh_missing_and_failing() {
    stub::set("/stub/gh-missing", |_| {
        Err(failed(Failure::Spawn(std::io::ErrorKind::NotFound), ""))
    });
    assert_eq!(
        gh("/stub/gh-missing", &["pr", "list"], None)
            .await
            .unwrap_err()
            .to_string(),
        NEED_GH
    );
    stub::set("/stub/gh-auth", |_| {
        Err(failed(
            Failure::Exit,
            "To get started with GitHub CLI, please run:  gh auth login\n",
        ))
    });
    assert_eq!(
        gh("/stub/gh-auth", &["pr", "list"], None)
            .await
            .unwrap_err()
            .to_string(),
        "To get started with GitHub CLI, please run:  gh auth login"
    );
    stub::set("/stub/gh-silent", |_| Err(failed(Failure::Exit, "")));
    assert_eq!(
        gh("/stub/gh-silent", &["pr", "list"], None)
            .await
            .unwrap_err()
            .to_string(),
        "Command failed: gh pr list"
    );
}

#[tokio::test]
async fn git_fetch_uses_ghs_login() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    stub::set("/stub/fetch", move |c| {
        log.lock().unwrap().push(c.args.clone());
        Ok(String::new())
    });
    git_fetch("/stub/fetch", &["--quiet", "u", "refs/pull/1/head"])
        .await
        .unwrap();
    assert_eq!(
        seen.lock().unwrap()[0],
        [
            "-C",
            "/stub/fetch",
            "-c",
            "credential.helper=",
            "-c",
            "credential.helper=!gh auth git-credential",
            "fetch",
            "--quiet",
            "u",
            "refs/pull/1/head"
        ]
    );
}
