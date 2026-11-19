use super::*;

// 80 §9.1 wrapper_args
#[test]
fn wrapper_fills_in_worktree_and_repo_keeping_quoted_words_together() {
    assert_eq!(
        wrapper_args(r#"nono run --allow {worktree} --allow "{repo}/a b" --"#, "/w", "/r"),
        ["nono", "run", "--allow", "/w", "--allow", "/r/a b", "--"]
    );
    assert!(wrapper_args("  ", "/w", "/r").is_empty());
}

#[test]
fn wrapper_words_follow_the_js_regex() {
    // an unclosed quote is a plain word; a closed one ends the word; one pair is stripped
    assert_eq!(wrapper_args(r#""a b" "c d'"#, "", ""), ["a b", r#""c"#, "d'"]);
    assert_eq!(wrapper_args(r#""x"y 'z' a"b"#, "", ""), ["x", "y", "z", r#"a"b"#]);
    assert_eq!(wrapper_args("\"a\nb\" ''", "", ""), ["\"a\nb\"", ""]);
    assert_eq!(wrapper_args("{repo}{worktree}", "{repo}", "R"), ["RR"]);
}

// 80 §9.6: the argv for a session with effort high, model opus, resume X, mode plan and sandbox on
// (the same case runs through the fake CLI in process.rs)
#[test]
fn session_args_match_r3() {
    let kind = Kind::Session {
        mode: Mode::Plan,
        model: Some("opus".into()),
        effort: Some(Effort::High),
        resume: Some("X".into()),
        fork: false,
    };
    assert_eq!(
        cli_args(&kind, true),
        [
            "--output-format",
            "stream-json",
            "--verbose",
            "--input-format",
            "stream-json",
            "--effort=high",
            "--model=opus",
            "--permission-prompt-tool=stdio",
            "--resume=X",
            "--disallowedTools=AskUserQuestion",
            "--setting-sources=user,project,local",
            "--permission-mode=plan",
            "--allow-dangerously-skip-permissions",
            "--include-partial-messages",
            "--settings",
            r#"{"sandbox":{"enabled":true,"autoAllowBashIfSandboxed":true,"failIfUnavailable":true}}"#,
        ]
    );
}

#[test]
fn defaults_are_left_out_and_a_fork_says_so() {
    let kind = Kind::Session {
        mode: Mode::AcceptEdits,
        model: Some("default".into()),
        effort: Some(Effort::Default),
        resume: Some("P".into()),
        fork: true,
    };
    assert_eq!(
        cli_args(&kind, false),
        [
            "--output-format",
            "stream-json",
            "--verbose",
            "--input-format",
            "stream-json",
            "--permission-prompt-tool=stdio",
            "--resume=P",
            "--disallowedTools=AskUserQuestion",
            "--setting-sources=user,project,local",
            "--permission-mode=acceptEdits",
            "--allow-dangerously-skip-permissions",
            "--include-partial-messages",
            "--fork-session",
        ]
    );
}

#[test]
fn the_models_probe_args() {
    assert_eq!(
        cli_args(&Kind::Models, true),
        [
            "--output-format",
            "stream-json",
            "--verbose",
            "--input-format",
            "stream-json",
            "--setting-sources=user,project,local",
            "--settings",
            SANDBOX,
        ]
    );
}

#[test]
fn kind_of_a_session_resumes_or_forks() {
    let mut s: Session = serde_json::from_value(serde_json::json!({
        "id": "00000000-0000-4000-8000-000000000001", "repo": "/r", "cwd": "/r", "title": "t",
        "createdAt": "2026-01-01T00:00:00.000Z", "mode": "auto", "status": "closed", "items": [], "cost": 0,
        "claudeSession": "C", "forkOf": "P"
    }))
    .unwrap();
    let resume = |k: Kind| match k {
        Kind::Session { resume, fork, .. } => (resume, fork),
        Kind::Models => unreachable!(),
    };
    assert_eq!(resume(Kind::session(&s)), (Some("C".into()), false));
    s.claude_session = None;
    assert_eq!(resume(Kind::session(&s)), (Some("P".into()), true));
    s.fork_of = None;
    assert_eq!(resume(Kind::session(&s)), (None, false));
}

#[test]
fn argv_puts_the_wrapper_before_bin() {
    let _lock = sloppy_core::env::test_lock();
    let bin_set = sloppy_core::env::override_var("CLAUDE_BIN", Some("/opt/claude"));
    let settings = AgentSettings {
        wrapper: "nono run --allow {worktree} --".into(),
        sandbox: false,
        ..AgentSettings::default()
    };
    let (argv, shown) = argv(&settings, "/w", "/r", &Kind::Models);
    assert_eq!(argv[..shown], ["nono", "run", "--allow", "/w", "--", "/opt/claude"]);
    assert_eq!(argv[shown..], cli_args(&Kind::Models, false)[..]);
    drop(bin_set);
    let _unset = sloppy_core::env::override_var("CLAUDE_BIN", None);
    assert_eq!(bin(), "claude");
}

#[test]
fn env_follows_r2() {
    let vars = |v: &[(&str, &str)]| -> Vec<(String, String)> {
        v.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    };
    assert_eq!(
        env_changes(&vars(&[("CLAUDE_CODE_ENTRYPOINT", ""), ("DEBUG", "x")])),
        [
            ("CLAUDE_AGENT_SDK_CLIENT_APP", Some("sloppy-code")),
            ("CLAUDE_CODE_ENTRYPOINT", Some("sdk-ts")),
            ("CLAUDE_AGENT_SDK_VERSION", Some("0.3.318")),
            ("CLAUDE_CODE_SDK_READS_SESSION_STATE", Some("1")),
            ("NODE_OPTIONS", None),
            ("DEBUG", None),
        ]
    );
    assert_eq!(
        env_changes(&vars(&[
            ("CLAUDE_CODE_ENTRYPOINT", "cli"),
            ("CLAUDE_AGENT_SDK_VERSION", "1"),
            ("claude_code_sdk_reads_session_state", "0"),
            ("DEBUG_CLAUDE_AGENT_SDK", " Yes "),
        ])),
        [
            ("CLAUDE_AGENT_SDK_CLIENT_APP", Some("sloppy-code")),
            ("NODE_OPTIONS", None),
            ("DEBUG", Some("1")),
        ]
    );
}
