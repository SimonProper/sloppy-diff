use serde_json::json;
use sloppy_core::types::{Item, Mode, Task};

use super::*;

fn session(status: SessionStatus, items: Vec<Item>) -> Session {
    Session {
        id: "00000000-0000-4000-8000-0000000000aa".into(),
        repo: std::env::temp_dir()
            .join("sloppy-d8-wp5-repo")
            .to_string_lossy()
            .into_owned(),
        cwd: "/w".into(),
        title: "t".into(),
        created_at: "2026-01-01T00:00:00.000Z".into(),
        claude_session: None,
        fork_of: None,
        synced_at: None,
        open: Some(true),
        done_at: None,
        seen_at: None,
        mode: Mode::Auto,
        model: None,
        effort: None,
        status,
        items,
        cost: 0.0,
        cost_total: None,
        context_tokens: None,
        tasks: Some(vec![]),
    }
}

fn task(subtype: &str, id: &str, more: Value) -> Value {
    let mut m = json!({"uuid": "0-0-0-0-0", "session_id": "s", "type": "system", "subtype": subtype, "task_id": id});
    m.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    m
}

fn tasks(e: &Arc<Entry>) -> Vec<Task> {
    e.lock().session.tasks.clone().unwrap_or_default()
}

// 80 §9.1 follow_task
#[test]
fn follows_subagents_from_start_to_end_leaving_shells_and_housekeeping_out() {
    sloppy_core::env::init_for_tests();
    let e = fresh(session(SessionStatus::Running, vec![]));
    let feed = |m: Value| follow_task(&e, &mut e.lock(), &m);
    feed(task(
        "task_started",
        "a",
        json!({"tool_use_id": "t1", "description": "Explore auth", "task_type": "local_agent"}),
    ));
    feed(task(
        "task_started",
        "b",
        json!({"description": "pnpm dev", "task_type": "local_bash"}),
    ));
    feed(task(
        "task_started",
        "c",
        json!({"description": "x", "task_type": "local_agent", "ambient": true}),
    ));
    feed(task(
        "task_progress",
        "a",
        json!({"description": "Explore auth", "last_tool_name": "Read",
               "usage": {"total_tokens": 1, "tool_uses": 1, "duration_ms": 1}}),
    ));
    assert_eq!(
        tasks(&e),
        [Task {
            id: "a".into(),
            tool_use_id: Some("t1".into()),
            description: "Explore auth".into(),
            background: false,
            doing: Some("Read".into()),
        }]
    );
    feed(task("task_updated", "a", json!({"patch": {"is_backgrounded": true}})));
    assert!(tasks(&e)[0].background);
    feed(task(
        "task_notification",
        "a",
        json!({"status": "completed", "output_file": "", "summary": ""}),
    ));
    assert_eq!(tasks(&e), []);
}

// 80 §9.1 follow_background
#[test]
fn takes_the_background_ones_from_claude_codes_set() {
    sloppy_core::env::init_for_tests();
    let e = fresh(session(SessionStatus::Running, vec![]));
    follow_task(
        &e,
        &mut e.lock(),
        &task(
            "task_started",
            "a",
            json!({"description": "old", "task_type": "local_agent", "is_backgrounded": true}),
        ),
    );
    follow_task(
        &e,
        &mut e.lock(),
        &task(
            "task_started",
            "f",
            json!({"description": "waited on", "task_type": "local_agent"}),
        ),
    );
    follow_background(
        &e,
        &mut e.lock(),
        &json!({"uuid": "0-0-0-0-0", "session_id": "s", "type": "system", "subtype": "background_tasks_changed",
                "tasks": [{"task_id": "b", "task_type": "local_agent", "description": "new"},
                          {"task_id": "d", "task_type": "local_bash", "description": "pnpm dev"}]}),
    );
    let shown: Vec<(String, bool)> = tasks(&e).into_iter().map(|t| (t.id, t.background)).collect();
    assert_eq!(shown, [("f".to_string(), false), ("b".to_string(), true)]);
}

fn user(id: &str) -> Item {
    Item::User {
        id: id.into(),
        text: "do it".into(),
        at: "2026-01-01T00:00:00.000Z".into(),
        queued: false,
        images: vec![],
    }
}

/// Plays `events` through the pump, as a process that isn't the entry's (so it doesn't end it).
async fn play(e: &Arc<Entry>, events: Vec<Event>) {
    let (tx, rx) = mpsc::unbounded_channel();
    for ev in events {
        tx.send(ev).unwrap();
    }
    drop(tx);
    pump(e.clone(), u64::MAX, rx).await;
}

fn msgs(v: Vec<Value>) -> Vec<Event> {
    v.into_iter().map(Event::Message).collect()
}

fn result(total: f64) -> Value {
    json!({"type": "result", "subtype": "success", "duration_ms": 1200, "total_cost_usd": total})
}

fn turn_costs(e: &Arc<Entry>) -> Vec<f64> {
    e.lock()
        .session
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Turn { cost, .. } => *cost,
            _ => None,
        })
        .collect()
}

// 80 §9.6 pump (NEW)
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_streams_into_items_and_costs_add_up() {
    sloppy_core::env::init_for_tests();
    let e = fresh(session(SessionStatus::Starting, vec![user("u1")]));
    e.lock().pending.insert("u1".into());
    let delta = |t: &str| json!({"type": "stream_event", "event": {"type": "content_block_delta", "delta": {"type": "text_delta", "text": t}}});
    play(
        &e,
        msgs(vec![
            json!({"type": "system", "subtype": "init", "session_id": "c1"}),
            json!({"type": "stream_event", "user_message_uuids": ["u1"],
                   "event": {"type": "content_block_start", "content_block": {"type": "text"}}}),
            delta("Hel"),
            delta("lo"),
            json!({"type": "stream_event", "event": {"type": "content_block_stop"}}),
            json!({"type": "assistant", "message": {
                "content": [{"type": "tool_use", "id": "t1", "name": "Bash", "input": {"command": "ls"}}],
                "usage": {"input_tokens": 10, "output_tokens": 5, "cache_read_input_tokens": 100}}}),
            json!({"type": "user", "message": {"content": [
                {"type": "tool_result", "tool_use_id": "t1", "content": "a.txt", "is_error": false}]}}),
            result(0.5),
        ]),
    )
    .await;
    {
        let l = e.lock();
        assert_eq!(
            l.session.items,
            [
                user("u1"),
                Item::Text {
                    text: "Hello".into(),
                    refs: None
                },
                Item::Tool {
                    id: "t1".into(),
                    name: "Bash".into(),
                    title: "ls".into(),
                    detail: None,
                    output: Some("a.txt".into()),
                    failed: Some(false),
                    done: true,
                },
                Item::Turn {
                    duration_ms: Some(1200.0),
                    cost: Some(0.5),
                    error: None,
                },
            ]
        );
        assert_eq!(l.session.status, SessionStatus::Idle);
        assert_eq!(l.session.claude_session.as_deref(), Some("c1"));
        assert_eq!(l.session.context_tokens, Some(115));
        assert!(l.session.done_at.is_some());
    }
    // a running total: 0.75 is 0.25 more; 0.1, below what was spent, is a count started over
    play(&e, msgs(vec![result(0.75), result(0.1)])).await;
    assert_eq!(turn_costs(&e), [0.5, 0.25, 0.1]);
    let l = e.lock();
    assert!((l.session.cost - 0.85).abs() < 1e-9, "{}", l.session.cost);
    assert_eq!(l.session.cost_total, Some(0.1));
}

#[tokio::test(flavor = "multi_thread")]
async fn subagent_steps_are_skipped_and_a_failure_is_a_notice() {
    sloppy_core::env::init_for_tests();
    let e = fresh(session(SessionStatus::Running, vec![]));
    play(
        &e,
        vec![
            Event::Message(json!({"type": "assistant", "parent_tool_use_id": "t1", "message": {
                "content": [{"type": "tool_use", "id": "t2", "name": "Read", "input": {"file_path": "/w/a"}}]}})),
            Event::Message(json!({"type": "system", "subtype": "compact_boundary"})),
            Event::Failed("Claude Code process exited with code 1".into()),
        ],
    )
    .await;
    assert_eq!(
        e.lock().session.items,
        [
            Item::Notice {
                text: "Compacted the conversation".into()
            },
            Item::Notice {
                text: "Claude Code stopped: Claude Code process exited with code 1".into()
            },
        ]
    );
}

/// In the store under its own id (the store is shared by every test in this binary).
fn stored(id: &str, s: Session) -> Arc<Entry> {
    insert(Session { id: id.into(), ..s })
}

async fn until<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    // a fresh script's first exec can take seconds under a sandbox that vets new executables
    let deadline = std::time::Instant::now() + Duration::from_secs(40);
    loop {
        if let Some(t) = f() {
            return t;
        }
        assert!(std::time::Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

// R40, R35 decide
#[tokio::test(flavor = "multi_thread")]
async fn an_approval_waits_for_its_decision_and_a_cancel_denies() {
    sloppy_core::env::init_for_tests();
    let id = "00000000-0000-4000-8000-0000000000b1";
    let e = stored(id, session(SessionStatus::Running, vec![]));
    let ask = |tool: &str, input: Value| {
        let (answer, answered) = oneshot::channel();
        let cancelled = tokio_util::sync::CancellationToken::new();
        approve(
            &e,
            Approval {
                tool_name: tool.into(),
                input,
                suggestions: None,
                cancelled: cancelled.clone(),
                answer,
            },
        );
        let item = match e.lock().session.items.last() {
            Some(Item::Approval { id, .. }) => id.clone(),
            other => panic!("{other:?}"),
        };
        (item, answered, cancelled)
    };
    let (plan, answered, _) = ask("ExitPlanMode", json!({"plan": "1. do it"}));
    assert!(matches!(e.lock().session.items.last(),
        Some(Item::Approval { plan: Some(p), decision: None, .. }) if p == "1. do it"));
    assert!(waiting(&e.lock().session));
    decide("/unused", id, &plan, Decision::Always).await.unwrap();
    assert_eq!(answered.await.unwrap(), Decision::Always);
    assert_eq!(
        decide("/unused", id, &plan, Decision::Allow)
            .await
            .unwrap_err()
            .to_string(),
        "That request was already answered"
    );

    let (bash, answered, cancelled) = ask("Bash", json!({"command": "ls"}));
    cancelled.cancel();
    assert_eq!(answered.await.unwrap(), Decision::Deny);
    let decisions: Vec<Option<Decision>> = e
        .lock()
        .session
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Approval { id, decision, .. } if [&plan, &bash].contains(&id) => Some(*decision),
            _ => None,
        })
        .collect();
    assert_eq!(decisions, [Some(Decision::Always), Some(Decision::Deny)]);
    assert!(!waiting(&e.lock().session));
}

// R31, R36, R39 against the fake CLI: the process starts, its turn comes in, stopping ends it
#[tokio::test(flavor = "multi_thread")]
async fn a_process_runs_a_turn_and_stopping_ends_it() {
    use std::os::unix::fs::PermissionsExt;
    sloppy_core::env::init_for_tests();
    let dir = std::env::temp_dir().join(format!("sloppy-d8-wp5-fake-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let dir = dir.canonicalize().unwrap();
    let bin = dir.join("claude");
    std::fs::write(&bin, include_str!("../../tests/support/fake_claude.sh")).unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    let events = [
        json!({"type": "system", "subtype": "init", "session_id": "c9"}),
        json!({"type": "result", "subtype": "error_during_execution", "duration_ms": 5, "total_cost_usd": 0.2}),
    ];
    let lines: String = events.iter().map(|v| format!("{v}\n")).collect();
    std::fs::write(dir.join("events"), lines).unwrap();
    let cwd = dir.to_string_lossy().into_owned();
    let queued = Item::User {
        id: "u1".into(),
        text: "go on".into(),
        at: "2026-01-01T00:00:00.000Z".into(),
        queued: true,
        images: vec![],
    };
    let e = stored(
        "00000000-0000-4000-8000-0000000000b2",
        Session {
            cwd: cwd.clone(),
            ..session(SessionStatus::Closed, vec![queued])
        },
    );
    {
        let _lock = sloppy_core::env::test_lock();
        let _bin = sloppy_core::env::override_var("CLAUDE_BIN", bin.to_str());
        let settings = AgentSettings {
            sandbox: false,
            ..AgentSettings::default()
        };
        start(&e, &mut e.lock(), &settings);
    }
    assert!(busy_in(&cwd));
    until("the turn", || {
        let l = e.lock();
        l.session
            .items
            .iter()
            .any(|i| matches!(i, Item::Turn { .. }))
            .then_some(())
    })
    .await;
    {
        let l = e.lock();
        assert_eq!(l.session.claude_session.as_deref(), Some("c9"));
        assert!(
            matches!(&l.session.items[1], Item::Turn { error: Some(s), cost: Some(c), .. }
            if s == "Stopped" && (*c - 0.2).abs() < 1e-9)
        );
        // the queued message went to the process and wasn't taken up: still running, on the watchdog
        assert_eq!(l.session.status, SessionStatus::Running);
        assert!(l.pending.contains("u1"));
    }
    let input = until("both lines", || {
        let text = std::fs::read_to_string(dir.join("input")).ok()?;
        (text.lines().count() >= 2).then_some(text)
    })
    .await;
    let lines: Vec<&str> = input.lines().collect();
    assert!(lines[0].contains(r#""subtype":"initialize""#), "{input}");
    assert!(lines[1].contains(r#""uuid":"u1""#), "{input}");

    stop(&e, &mut e.lock());
    {
        let l = e.lock();
        assert_eq!(l.session.status, SessionStatus::Closed);
        assert!(l.process.is_none() && l.pending.is_empty());
    }
    assert!(!busy_in(&cwd));
    until("stdin to close", || dir.join("eof").exists().then_some(())).await;
    let _ = std::fs::remove_dir_all(&dir);
}

// R43
#[tokio::test(flavor = "multi_thread")]
async fn following_a_session_sends_it_now_then_on_change() {
    use futures::StreamExt;
    sloppy_core::env::init_for_tests();
    let id = "00000000-0000-4000-8000-0000000000b3";
    let e = stored(id, session(SessionStatus::Closed, vec![]));
    let mut follow = Box::pin(watch_session("/unused".into(), id.into()));
    let first = tokio::time::timeout(Duration::from_secs(5), follow.next())
        .await
        .unwrap();
    assert_eq!(first.unwrap().unwrap().title, "t");
    {
        let mut l = e.lock();
        l.session.title = "renamed".into();
        changed(&e, &mut l);
    }
    let second = tokio::time::timeout(Duration::from_secs(5), follow.next())
        .await
        .unwrap();
    assert_eq!(second.unwrap().unwrap().title, "renamed");
}

// R26
#[tokio::test(flavor = "multi_thread")]
#[allow(clippy::await_holding_lock)] // test_lock guards the CLAUDE_CONFIG_DIR override for the whole test
async fn sessions_list_newest_first_from_memory_over_disk() {
    sloppy_core::env::init_for_tests();
    let main = std::env::temp_dir()
        .join(format!("sloppy-d8-wp5-list-{}", std::process::id()))
        .to_string_lossy()
        .into_owned();
    let claude = std::env::temp_dir().join(format!("sloppy-d8-wp5-claude-{}", std::process::id()));
    let _lock = sloppy_core::env::test_lock();
    let _config = sloppy_core::env::override_var("CLAUDE_CONFIG_DIR", claude.to_str());
    let (a, b) = (
        "00000000-0000-4000-8000-0000000000c1",
        "00000000-0000-4000-8000-0000000000c2",
    );
    let approval = Item::Approval {
        id: "p".into(),
        tool: "Bash".into(),
        title: "ls".into(),
        detail: None,
        plan: None,
        decision: None,
    };
    let failed = Item::Turn {
        duration_ms: None,
        cost: None,
        error: Some("Stopped".into()),
    };
    let older = Session {
        id: a.into(),
        repo: main.clone(),
        synced_at: Some(1000.0),
        done_at: Some(5.0),
        ..session(SessionStatus::Idle, vec![approval, failed])
    };
    let newer = Session {
        id: b.into(),
        repo: main.clone(),
        open: Some(false),
        ..session(SessionStatus::Running, vec![])
    };
    for s in [&older, &newer] {
        save(&fresh(s.clone())).await.unwrap();
    }
    let listed = list_sessions(&main, &["/w".into()]).await;
    let shown: Vec<(&str, SessionStatus, bool, bool, bool, bool)> = listed
        .iter()
        .map(|s| (s.id.as_str(), s.status, s.waiting, s.failed, s.unread, s.open))
        .collect();
    // read from disk: closed, so nothing is waiting
    assert_eq!(
        shown,
        [
            (b, SessionStatus::Closed, false, false, false, false),
            (a, SessionStatus::Closed, false, true, true, true),
        ]
    );
    assert_eq!(listed[0].updated_at, 1_767_225_600_000.0);
    // in memory, idle with a subagent at work: running, and its approval waits
    let e = stored(a, older);
    e.lock().session.tasks = Some(vec![Task {
        id: "t".into(),
        tool_use_id: None,
        description: "d".into(),
        background: true,
        doing: None,
    }]);
    let listed = list_sessions(&main, &[]).await;
    assert_eq!((listed[1].status, listed[1].waiting), (SessionStatus::Running, true));
    let _ = std::fs::remove_dir_all(sessions_dir(&main));
}

#[test]
fn commands_of_the_terminal_ui_and_of_the_pickers_are_not_offered() {
    let c = |name: &str| SlashCommand {
        name: name.into(),
        ..SlashCommand::default()
    };
    let all = ["compact", "model", "__remote-workflow", "my:skill", "clear", "config"].map(c);
    assert_eq!(offered(all.to_vec()), [c("compact"), c("my:skill")]);
}

// R30, D8-WP1 GAP-2
#[test]
fn models_name_the_default_and_keep_the_efforts_this_build_knows() {
    let init: InitResponse = serde_json::from_value(json!({"models": [
        {"value": "default", "displayName": "Default (recommended)", "description": "Opus 5.5 · Best for most work",
         "supportsEffort": true, "supportedEffortLevels": ["low", "high", "ultra"]},
        {"value": "haiku", "displayName": "Haiku", "description": "Fast", "supportedEffortLevels": ["low"]},
    ]}))
    .unwrap();
    assert_eq!(
        model_options(init),
        [
            ModelOption {
                value: "default".into(),
                label: "Default · Opus 5.5".into(),
                title: Some("Opus 5.5 · Best for most work".into()),
                efforts: vec![Effort::Low, Effort::High],
            },
            ModelOption {
                value: "haiku".into(),
                label: "Haiku".into(),
                title: Some("Fast".into()),
                efforts: vec![],
            },
        ]
    );
}

#[test]
fn session_ids_and_dates() {
    assert!(check_session_id("0a1b2c3d-0000-4000-8000-00000000abcd").is_ok());
    for bad in [
        "x",
        "0A1B2C3D-0000-4000-8000-00000000ABCD",
        "0a1b2c3d-0000-4000-8000-00000000abcde",
    ] {
        assert_eq!(check_session_id(bad).unwrap_err().to_string(), "Not a session id");
    }
    assert_eq!(iso(0), "1970-01-01T00:00:00.000Z");
    assert_eq!(iso(1_767_225_600_000), "2026-01-01T00:00:00.000Z");
    assert_eq!(iso(1_709_210_096_789), "2024-02-29T12:34:56.789Z");
    for ms in [0, 1_709_210_096_789, 1_767_225_600_000, 951_782_400_001] {
        assert_eq!(date_ms(&iso(ms)), ms as f64);
    }
    assert!(date_ms("yesterday").is_nan());
}
