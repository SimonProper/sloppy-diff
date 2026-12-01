//! 50 §9.5 `threads.svelte.test.ts` (in-memory Prefs; `settle()` stands for `flushSync`).

use std::path::PathBuf;

use serde_json::json;
use sloppy_core::prefs::Prefs;
use sloppy_core::types::{Anchor, DiffFile, LineSpan, Scope, Thread};

use super::*;

fn store(name: &str) -> &'static Prefs {
    Box::leak(Box::new(Prefs::open(PathBuf::from(format!(
        "/nonexistent/d5_wp3/{name}/prefs.json"
    )))))
}

/// `a.ts`, `@@ -1,1 +1,2 @@`, ` one` / `+two` (built by hand: `parse_diff` is faked under `fake`).
fn files() -> Arc<Vec<DiffFile>> {
    Arc::new(
        serde_json::from_value(json!([{
            "id": "a.ts", "oldPath": "a.ts", "newPath": "a.ts", "status": "modified", "binary": false,
            "additions": 1, "deletions": 0, "language": null,
            "hunks": [{
                "id": "h1", "header": "@@ -1,1 +1,2 @@", "section": "",
                "oldStart": 1, "oldLines": 1, "newStart": 1, "newLines": 2,
                "lines": [
                    {"kind": "ctx", "text": "one", "old": 1, "new": 1},
                    {"kind": "add", "text": "two", "old": null, "new": 2}
                ]
            }]
        }]))
        .unwrap(),
    )
}

fn span(start: u32, end: u32) -> LineSpan {
    LineSpan {
        hunk: "h1".into(),
        start,
        end,
        side: None,
    }
}

fn config(threads: Vec<Thread>) -> ThreadsConfig {
    ThreadsConfig {
        repo: "r".into(),
        scope: Scope::worktree(),
        threads: Arc::new(threads),
        threads_version: 1,
        files: files(),
        ..Default::default()
    }
}

fn new(p: &'static Prefs, cfg: ThreadsConfig) -> Threads {
    let mut t = Threads::with_prefs(p);
    t.configure(cfg);
    t
}

fn draft(span: LineSpan, text: &str) -> Draft {
    Draft {
        span: Some(span),
        text: text.into(),
        ..Default::default()
    }
}

fn chat(id: &str) -> Thread {
    Thread {
        id: id.into(),
        anchor: Anchor {
            hunk: None,
            start: None,
            end: None,
            side: None,
            path: String::new(),
            label: "whole change".into(),
            code: String::new(),
        },
        messages: Vec::new(),
        created_at: String::new(),
        provider: None,
        session_id: None,
        session_cost: None,
        session_tokens: None,
        outdated: false,
        model: None,
        effort: None,
    }
}

/// 9.5 #1: what is typed and not sent comes back on the next load of the same diff, the composer open.
#[test]
fn typed_restore() {
    let p = store("typed");
    let span = span(0, 1);
    let mut first = new(p, config(Vec::new()));
    first.draft = Some(draft(span.clone(), "nit: rename"));
    first.composing = true;
    first.replies = BTreeMap::from([("t1".into(), "and then?".into()), ("t2".into(), "  ".into())]);
    // picked lines go to the panel's new chat, labelled
    first.select(span.clone(), None, false);
    first.new_chat = "why this?".into();
    first.settle();
    assert!(first.panel);
    assert_eq!(
        first.attached[""],
        vec![Added {
            anchor: Anchor {
                hunk: Some("h1".into()),
                start: Some(0),
                end: Some(1),
                side: None,
                path: "a.ts".into(),
                label: "lines 1–2".into(),
                code: String::new(),
            },
            section: None,
        }]
    );
    first.draft = Some(draft(span.clone(), "nit: rename"));
    first.composing = true;
    first.settle();

    let mut again = new(p, config(Vec::new()));
    assert_eq!(again.draft, Some(draft(span.clone(), "nit: rename")));
    assert!(again.composing);
    assert_eq!(again.replies, BTreeMap::from([("t1".into(), "and then?".into())]));
    assert_eq!(again.new_chat, "why this?");
    assert_eq!(again.attached[""][0].anchor.label, "lines 1–2");

    // golden correction (gaps/D5-WP3.md): `select` put the first draft away at its lines, so it is kept too
    assert_eq!(again.drafts, vec![draft(span.clone(), "nit: rename")]);

    // sent: nothing left to keep
    again.draft = None;
    again.replies.clear();
    again.new_chat.clear();
    again.attached.clear();
    again.settle();
    let typed: serde_json::Value = p.get("sloppy-code:chat-typed:r:worktree").unwrap();
    assert_eq!(
        typed,
        json!({"drafts": [{"span": {"hunk": "h1", "start": 0, "end": 1}, "text": "nit: rename"}]})
    );
    again.drafts.clear();
    again.settle();
    assert!(p.keys_with_prefix("").is_empty(), "{:?}", p.keys_with_prefix(""));
}

/// 9.5 #2: picked lines go to the open chat, or with `fresh` to a new one, what was typed to its field.
#[test]
fn picked_lines_go_to_the_open_chat_or_fresh() {
    let p = store("picked");
    let mut t = new(p, config(vec![chat("t1")]));
    let span = span(1, 1);
    t.open_lens("t1");
    t.add(AddOpts {
        span: Some(span.clone()),
        text: "why?".into(),
        ..Default::default()
    });
    t.add(AddOpts {
        span: Some(span.clone()),
        text: "and this".into(),
        ..Default::default()
    });
    assert_eq!(t.attached["t1"].len(), 1);
    assert_eq!(t.attached["t1"][0].anchor.label, "line 2");
    assert_eq!(t.replies["t1"], "why?\nand this");
    assert_eq!(t.adding(), &t.attached["t1"][..]);

    t.select(span, None, true);
    assert_eq!(t.open, None);
    assert_eq!(t.attached[""][0].anchor.label, "line 2");
    assert_eq!(t.attached["t1"].len(), 1);
}

/// 9.5 #3: each PR comment stays at its own lines when others are picked, and comes back after a reload.
#[test]
fn pr_comment_drafts() {
    let p = store("drafts");
    let cfg = || ThreadsConfig {
        from: "a".into(),
        to: "b".into(),
        pr: Some(1),
        pr_id: Some("P".into()),
        ..config(Vec::new())
    };
    let (first, second) = (span(0, 0), span(1, 1));
    let mut t = new(p, cfg());
    t.set_intent(Intent::Comment);
    t.select(first.clone(), None, false);
    t.draft.as_mut().unwrap().text = "about one".into();
    t.select(second.clone(), None, false);
    assert_eq!(t.draft, Some(draft(second, "")));
    assert_eq!(t.drafts, vec![draft(first.clone(), "about one")]);

    // opened again from its mark, the one open goes to its lines, empty ones aren't kept
    let d = t.drafts[0].clone();
    t.reopen(&d);
    assert_eq!(t.draft, Some(draft(first.clone(), "about one")));
    assert_eq!(t.drafts, vec![]);
    t.draft.as_mut().unwrap().text = "about one, more".into();
    t.put_away();
    t.settle();

    let again = new(p, cfg());
    assert_eq!(again.drafts, vec![draft(first, "about one, more")]);
}

fn msg(role: Role, error: Option<&str>) -> Message {
    Message {
        images: Vec::new(),
        role,
        text: String::new(),
        refs: None,
        context: None,
        created_at: String::new(),
        display: None,
        suggestions: Vec::new(),
        steps: None,
        thinking_tokens: None,
        thinking_ms: None,
        cost: None,
        duration_ms: None,
        model: None,
        provider: None,
        error: error.map(str::to_string),
    }
}

/// R50–R52: in_, get, status, mark_seen (+ its pref).
#[test]
fn status_and_seen() {
    let p = store("status");
    let mut on = chat("on");
    on.anchor.hunk = Some("h1".into());
    on.messages = vec![msg(Role::User, None), msg(Role::Assistant, None)];
    let mut old = on.clone();
    old.id = "old".into();
    old.outdated = true;
    let mut t = new(p, config(vec![on.clone(), old]));
    assert_eq!(t.in_(&["h1"]).iter().map(|t| &t.id).collect::<Vec<_>>(), ["on"]);
    assert!(t.in_(&["h2"]).is_empty());
    assert_eq!(t.get(None), None);
    assert_eq!(t.status(&on), Status::Unread);
    t.mark_seen("on");
    assert_eq!(t.status(&on), Status::Seen);
    assert_eq!(
        p.get::<HashMap<String, u32>>("sloppy-code:chat-seen:r:worktree")
            .unwrap()["on"],
        1
    );
    // seen is read back per (repo, scope)
    assert_eq!(new(p, config(vec![on.clone()])).status(&on), Status::Seen);

    on.messages.push(msg(Role::Assistant, Some("Cancelled")));
    assert_eq!(t.status(&on), Status::Seen, "a stopped answer isn't an error");
    on.messages.push(msg(Role::Assistant, Some("boom")));
    assert_eq!(t.status(&on), Status::Error);
    on.messages.pop();
    t.lost.insert("on".into(), true);
    assert_eq!(t.status(&on), Status::Error);
    t.live.insert(
        "on".into(),
        Live {
            answer: sloppy_chat::start_answer(),
            started_at: Instant::now(),
        },
    );
    assert_eq!(t.status(&on), Status::Live);
    assert_eq!(t.running(), 1);
}

/// R53 prefs, read back on the next store.
#[test]
fn picks_are_remembered() {
    let p = store("picks");
    let mut t = new(p, config(Vec::new()));
    assert_eq!(
        (t.model.as_str(), t.effort, t.trail_open, t.intent),
        ("default", Effort::Default, false, Intent::Ask)
    );
    t.pick_new(Some("opus".into()), Some(Effort::High));
    t.toggle_trail();
    t.set_intent(Intent::Comment);
    let t = new(p, config(Vec::new()));
    assert_eq!(
        (t.model.as_str(), t.effort, t.trail_open, t.intent),
        ("opus", Effort::High, true, Intent::Comment)
    );
}

/// R58, R60 (list kept until threads_version changes), R67, R68, R70.
#[test]
fn derived_effects() {
    let p = store("derived");
    let mut t = new(p, config(vec![chat("t1")]));
    t.opening = Some("t2".into());
    t.settle();
    assert_eq!(t.open, None, "not loaded yet");
    t.configure(ThreadsConfig {
        threads_version: 2,
        ..config(vec![chat("t1"), chat("t2")])
    });
    assert_eq!(
        (t.open.as_deref(), t.opening.as_deref(), t.panel),
        (Some("t2"), None, true)
    );

    // the same version keeps the list (a chat started since stays)
    t.upsert(chat("t3"));
    t.configure(ThreadsConfig {
        threads_version: 2,
        ..config(vec![chat("t1")])
    });
    assert_eq!(t.list.len(), 3);
    // a new load without the open chat: back to the list
    t.expanded = true;
    t.configure(ThreadsConfig {
        threads_version: 3,
        ..config(vec![chat("t1")])
    });
    assert_eq!((t.open.as_deref(), t.expanded), (None, false));

    t.show();
    assert!(t.panel);
    t.close();
    assert!(!t.panel);

    // R70: a draft on lines no longer in the diff goes
    t.draft = Some(draft(
        LineSpan {
            hunk: "gone".into(),
            ..span(0, 0)
        },
        "x",
    ));
    t.settle();
    assert_eq!(t.draft, None);
}

/// R54/R56: a whole file to comment on floats under its button; without a review it goes to the chat.
#[test]
fn select_whole() {
    let p = store("whole");
    let mut t = new(p, config(Vec::new()));
    t.select_whole("a.ts", Some("s1".into()), Some("chat-a.ts".into()));
    assert_eq!(t.attached[""][0].anchor.label, "whole file");
    assert_eq!(t.attached[""][0].section.as_deref(), Some("s1"));
    assert!(t.focus_field);
    assert_eq!(t.review(), None);
    assert_eq!(t.replying(), None);

    t.configure(ThreadsConfig {
        pr: Some(7),
        pr_id: Some("P".into()),
        to: "b".into(),
        pending: true,
        ..config(Vec::new())
    });
    t.set_intent(Intent::Comment);
    t.select_whole("a.ts", None, Some("chat-a.ts".into()));
    let d = t.draft.clone().unwrap();
    assert_eq!(
        (d.path.as_deref(), d.at.as_deref(), t.composing),
        (Some("a.ts"), Some("chat-a.ts"), true)
    );
    let r = t.replying().unwrap();
    assert!(r.pending);
    assert_eq!(
        (r.target.number, r.target.pr.as_str(), r.target.commit.as_str()),
        (7, "P", "b")
    );
}

fn headless(t: Threads) -> (crate::testing::Headless<AppState>, Bridge<AppState>) {
    let s = AppState {
        threads: t,
        ..Default::default()
    };
    let h = crate::testing::Headless::new(s, |_, _| rune::el(), (100.0, 100.0));
    let b = Bridge::for_test(h.updates());
    let pending = b.clone();
    (h.with_pending(move || pending.pending()), b)
}

/// R55: session targeting wins over fresh/open, and invalid selections do nothing.
#[test]
fn session_target_and_invalid_picks() {
    let mut t = new(store("session"), config(vec![chat("t1")]));
    t.open_lens("t1");
    t.into = Some("session:s1".into());
    t.cursor = Some(Cursor {
        hunk: "h1".into(),
        head: 0,
        anchor: 0,
        side: None,
    });
    t.peek = Some(Peek {
        id: "t1".into(),
        x: 1.0,
        y: 2.0,
    });
    t.draft = Some(draft(span(0, 0), "keep me"));
    t.add(AddOpts {
        span: Some(span(0, 1)),
        fresh: true,
        text: "  why?  ".into(),
        ..Default::default()
    });
    assert_eq!(t.open.as_deref(), Some("t1"));
    assert_eq!(t.adding(), t.attached["session:s1"]);
    assert_eq!(t.replies["session:s1"], "why?");
    assert!(t.cursor.is_none() && t.peek.is_none() && t.draft.is_none());
    assert_eq!(t.drafts[0].text, "keep me");
    assert!(t.panel && t.focus_field);
    let before = t.attached.clone();
    t.add(AddOpts::default());
    t.add(AddOpts {
        span: Some(LineSpan {
            hunk: "gone".into(),
            ..span(0, 0)
        }),
        ..Default::default()
    });
    assert_eq!(t.attached, before);
}

/// R56/R57: about ignores text/placement metadata; replacing a kept draft does not duplicate it.
#[test]
fn compose_same_about_and_replace_kept() {
    let mut t = new(store("same-about"), config(Vec::new()));
    t.compose(draft(span(0, 0), ""));
    t.draft.as_mut().unwrap().text = "first".into();
    t.compose(Draft {
        section: Some("next".into()),
        ..draft(span(0, 0), "discard")
    });
    assert_eq!(t.draft.as_ref().unwrap().text, "first");
    assert_eq!(t.draft.as_ref().unwrap().section.as_deref(), Some("next"));
    t.drafts.push(draft(span(0, 0), "older"));
    t.put_away();
    assert_eq!(t.drafts.len(), 1);
    assert_eq!(t.drafts[0].text, "first");
    t.compose(draft(span(1, 1), ""));
    t.put_away();
    assert_eq!(t.drafts.len(), 1, "blank drafts are discarded");
}

/// R59: new chat uses the first attachment as its anchor and sends the remainder as context.
#[test]
fn chat_request_new_followup_and_retry() {
    let mut t = new(store("request"), config(vec![chat("t1")]));
    t.pick_new(Some("opus".into()), Some(Effort::High));
    let whole = t.chat_request("all?", None, ChatOpts { retry: false });
    assert_eq!(whole.repo, "r");
    assert_eq!(whole.question.text, "all?");
    assert_eq!(whole.question.model.as_deref(), Some("opus"));
    assert_eq!(whole.question.effort, Some(Effort::High));
    assert!(whole.question.span.is_none() && whole.question.path.is_none());
    assert!(whole.question.context.is_none());
    t.add(AddOpts {
        span: Some(span(0, 1)),
        section: Some("s1".into()),
        ..Default::default()
    });
    t.add(AddOpts {
        path: Some("b.ts".into()),
        ..Default::default()
    });
    let q = t.chat_request("lines", None, ChatOpts { retry: false }).question;
    assert_eq!(q.span, Some(span(0, 1)));
    assert_eq!(q.section.as_deref(), Some("s1"));
    assert_eq!(q.context, Some(vec![ContextRef::Path { path: "b.ts".into() }]));
    t.attached.insert("t1".into(), t.attached[""].clone());
    t.tuned.insert(
        "t1".into(),
        Tuned {
            model: Some("sonnet".into()),
            effort: None,
        },
    );
    let q = t.chat_request("follow", Some("t1"), ChatOpts::default()).question;
    assert_eq!(q.model.as_deref(), Some("sonnet"));
    assert_eq!(q.effort, None, "new-chat effort must not leak into a follow-up");
    assert_eq!(q.thread.as_deref(), Some("t1"));
    assert_eq!(q.retry, Some(false));
    assert_eq!(
        q.context,
        Some(vec![
            ContextRef::Span(span(0, 1)),
            ContextRef::Path { path: "b.ts".into() }
        ])
    );
    let q = t.chat_request("", Some("t1"), ChatOpts { retry: true }).question;
    assert_eq!(q.retry, Some(true));
    assert!(q.context.is_none());
    t.attached.get_mut("").unwrap().remove(0);
    assert_eq!(
        t.chat_request("file?", None, ChatOpts::default())
            .question
            .path
            .as_deref(),
        Some("b.ts")
    );
}

/// R59: only successful sends clear input; retries keep newly added context.
#[test]
fn asked_success_clears_the_matching_input_only() {
    let mut t = new(store("asked"), config(vec![chat("t1")]));
    t.add(AddOpts {
        path: Some("a.ts".into()),
        ..Default::default()
    });
    t.attached.insert("t1".into(), t.attached[""].clone());
    t.replies.insert("t1".into(), "follow".into());
    t.tuned.insert("t1".into(), Tuned::default());
    t.lost.insert("t1".into(), true);
    t.new_chat = "new".into();
    assert_eq!(t.asked_success(chat("t1"), Some("t1"), true), "t1");
    assert!(!t.replies.contains_key("t1") && !t.tuned.contains_key("t1") && !t.lost.contains_key("t1"));
    assert_eq!(t.attached["t1"].len(), 1);
    assert_eq!(t.new_chat, "new");
    t.asked_success(chat("t1"), Some("t1"), false);
    assert!(!t.attached.contains_key("t1"));
    t.asked_success(chat("t2"), None, false);
    assert!(t.new_chat.is_empty() && !t.attached.contains_key(""));
    assert_eq!(t.list.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["t1", "t2"]);
}

/// R60/R62/R63/R64: async failures, successful removal, and no-review errors reach their callers.
#[test]
fn message_failures_and_removal() {
    let mut waiting = chat("t1");
    waiting.messages.push(msg(Role::User, None));
    let mut t = new(store("messages"), config(vec![waiting]));
    t.replies.insert("t1".into(), "unsent".into());
    t.new_chat = "unsent new".into();
    t.open = Some("t1".into());
    t.expanded = true;
    let (mut h, b) = headless(t);
    let b2 = b.clone();
    h.updates().update(move |s, tx| {
        let t = &mut s.threads;
        t.requests.insert(1, (Some("t1".into()), false));
        t.update(
            &b2,
            ChatMsg::Asked {
                req: 1,
                result: Err("can't ask".into()),
            },
            tx,
        );
        assert_eq!(t.asked[&1], Err("can't ask".into()));
        assert_eq!(t.replies["t1"], "unsent");
        assert_eq!(t.new_chat, "unsent new");
        t.update(
            &b2,
            ChatMsg::FollowEnded {
                id: "t1".into(),
                result: Err(FollowError::Other("boom".into())),
            },
            tx,
        );
        let failed = t.get(Some("t1")).unwrap();
        assert_eq!(failed.messages.len(), 2);
        assert_eq!(failed.messages[1].error.as_deref(), Some("boom"));
        assert!(failed.messages[1].text.is_empty());
        assert!(failed.messages[1].created_at.ends_with('Z'));
        t.fail("t1", "duplicate".into());
        t.fail("missing", "ignored".into());
        assert_eq!(t.list[0].messages.len(), 2);
        t.update(
            &b2,
            ChatMsg::Removed {
                id: "t1".into(),
                result: Err("can't delete".into()),
            },
            tx,
        );
        assert_eq!(t.list.len(), 1);
        assert_eq!(t.open.as_deref(), Some("t1"));
        t.update(
            &b2,
            ChatMsg::Removed {
                id: "t1".into(),
                result: Ok(()),
            },
            tx,
        );
        assert!(t.list.is_empty() && !t.replies.contains_key("t1") && !t.attached.contains_key("t1"));
        assert!(t.open.is_none() && !t.expanded);
        t.comment(
            &b2,
            "card",
            Suggestion::Reply {
                thread: "rv1".into(),
                body: "body".into(),
            },
            false,
        );
        assert_eq!(t.commented["card"], Err("Comments go on a pull request".into()));
    });
    h.frame();
}

/// R60/R61: ordered stream items preserve start time, upsert done, then release the live handle.
#[test]
fn follow_stream_and_resume_selection() {
    sloppy_core::env::init_for_tests();
    let mut pending = chat("t1");
    pending.messages.push(msg(Role::User, None));
    let mut lost = pending.clone();
    lost.id = "lost".into();
    let mut t = new(store("follow"), config(vec![pending.clone(), lost, chat("empty")]));
    t.lost.insert("lost".into(), true);
    assert_eq!(t.resumable(), ["t1"]);
    let (mut h, b) = headless(t);
    let mut done = pending;
    done.messages.push(msg(Role::Assistant, None));
    let mut answer = sloppy_chat::start_answer();
    answer.text = "answer".into();
    answer.thread = Some(done.clone());
    h.state_mut()
        .threads
        .follow_with(&b, "t1", move || Ok(futures::stream::iter([answer]).boxed()));
    let started = h.state().threads.live["t1"].started_at;
    assert!(h.state().threads.resumable().is_empty());
    h.settle();
    assert_eq!(h.state().threads.list[0], done);
    assert!(h.state().threads.live.is_empty() && h.state().threads.follows.is_empty());
    assert_eq!(h.state().threads.status(&done), Status::Unread);
    // Inject another live item to verify that updates retain its original start time.
    h.state_mut().threads.live.insert(
        "t1".into(),
        Live {
            answer: sloppy_chat::start_answer(),
            started_at: started,
        },
    );
    let b2 = b.clone();
    h.updates().update(move |s, tx| {
        s.threads.update(
            &b2,
            ChatMsg::Answer {
                id: "t1".into(),
                answer: sloppy_chat::start_answer(),
            },
            tx,
        )
    });
    h.frame();
    assert_eq!(h.state().threads.live["t1"].started_at, started);
    h.state_mut()
        .threads
        .follow_with(&b, "t1", || Err(Error::NotFound("gone".into())));
    h.settle();
    assert!(h.state().threads.lost["t1"]);
    assert!(h.state().threads.live.is_empty());
    assert_eq!(
        h.state().threads.list[0].messages.len(),
        2,
        "NotFound never appends an error"
    );
}

/// R65/R66: per-diff restore overwrites inputs, re-reads seen, trims only the saved new-chat text.
#[test]
fn switching_scope_restores_and_filters_typed() {
    let p = store("scopes");
    let mut t = new(p, config(Vec::new()));
    t.new_chat = "  first  ".into();
    t.replies.insert("t1".into(), "  reply  ".into());
    t.attached.insert("empty".into(), Vec::new());
    t.settle();
    assert_eq!(t.new_chat, "  first  ");
    let value: serde_json::Value = p.get(&keys::chat_typed("r", "worktree")).unwrap();
    assert_eq!(value, json!({"newChat": "first", "replies": {"t1": "  reply  "}}));
    let scope = sloppy_core::types::branch_scope("other");
    p.set(&keys::chat_seen("r", scope.as_str()), &HashMap::from([("t2", 3)]));
    t.configure(ThreadsConfig {
        scope,
        threads_version: 2,
        ..config(Vec::new())
    });
    assert!(t.new_chat.is_empty() && t.replies.is_empty() && t.attached.is_empty());
    assert_eq!(t.seen["t2"], 3);
    t.configure(ThreadsConfig {
        threads_version: 3,
        ..config(Vec::new())
    });
    assert_eq!(t.new_chat, "first");
    assert_eq!(t.replies["t1"], "  reply  ");
    assert!(t.seen.is_empty());
}

/// R69: restoration is consumed once; no navigation is needed when the current URL already matches.
#[test]
fn restored_chat_opens_panel_and_chat() {
    for id in ["", "t1"] {
        let (mut h, b) = headless(new(store(&format!("route-{id}")), config(vec![chat("t1")])));
        h.state_mut().shell.restored_chat = Some(id.into());
        h.state_mut().shell.location.set("ask", id);
        let b2 = b.clone();
        h.updates().update(move |s, tx| sync(s, &b2, tx));
        h.frame();
        assert!(h.state().threads.panel);
        assert_eq!(h.state().threads.open.as_deref(), (!id.is_empty()).then_some(id));
        assert!(h.state_mut().shell.restored_chat().is_none());
        h.state_mut().threads.close();
        // Avoid invoking D1's not-yet-implemented navigation: this is its already-applied URL.
        h.state_mut().shell.location.delete("ask");
        h.updates().update(move |s, tx| sync(s, &b, tx));
        h.frame();
        assert_eq!(h.state().threads.chat_param, Some(None));
    }
}

/// R71: `threads_changed()` once per change of list, drafts or adding(); not for statuses.
#[test]
fn sync_tells_the_diff_once() {
    let p = store("sync");
    let (mut h, b) = headless(new(p, config(vec![chat("t1")])));
    let run = |h: &mut crate::testing::Headless<AppState>, f: fn(&mut Threads, &Bridge<AppState>, &mut Tx)| {
        let b = b.clone();
        h.updates().update(move |s, tx| {
            f(&mut s.threads, &b, tx);
            sync(s, &b, tx);
        });
        h.frame();
        h.state().diff.version
    };
    let v0 = run(&mut h, |_, _, _| {});
    assert_eq!(run(&mut h, |_, _, _| {}), v0, "nothing changed");
    // (not through `add`: it opens the panel, and `?ask` navigation is D1-WP4's)
    let v1 = run(&mut h, |t, _, _| {
        let anchor = chat("x").anchor;
        t.attached.insert("".into(), vec![Added { anchor, section: None }]);
    });
    assert_eq!(v1, v0 + 1, "adding() grew");
    let v2 = run(&mut h, |t, _, _| {
        t.attached.insert("".into(), Vec::new());
    });
    assert_eq!(v2, v1 + 1, "adding() emptied");
    let v3 = run(&mut h, |t, b, tx| {
        let answer = sloppy_chat::start_answer();
        t.update(
            b,
            ChatMsg::Answer {
                id: "t1".into(),
                answer,
            },
            tx,
        );
    });
    assert_eq!(v3, v2, "a live answer is a status change");
    let v4 = run(&mut h, |t, b, tx| {
        let mut answer = sloppy_chat::start_answer();
        answer.thread = Some(chat("t1"));
        t.update(
            b,
            ChatMsg::Answer {
                id: "t1".into(),
                answer,
            },
            tx,
        );
    });
    assert_eq!(v4, v3 + 1, "the saved thread replaced");
    let v5 = run(&mut h, |t, _, _| {
        t.draft = Some(draft(span(1, 1), "x"));
        t.put_away();
    });
    assert_eq!(v5, v4 + 1, "a draft put away");
    let v6 = run(&mut h, |t, _, _| {
        t.drafts[0].text = "a taller draft".into();
        t.drafts[0].at = Some("chat-a.ts".into());
        t.drafts[0].section = Some("s2".into());
    });
    assert_eq!(v6, v5 + 1, "draft edits coalesce into one notification");
    let v7 = run(&mut h, |t, _, _| {
        let anchor = chat("x").anchor;
        t.attached.insert(
            "session:s1".into(),
            vec![Added {
                anchor,
                section: Some("s1".into()),
            }],
        );
    });
    assert_eq!(v7, v6, "hidden attachment does not alter adding()");
    let v8 = run(&mut h, |t, _, _| t.into = Some("session:s1".into()));
    assert_eq!(v8, v7 + 1, "D1 changing into switches the visible added rows");
    let v9 = run(&mut h, |t, _, _| {
        t.attached.get_mut("session:s1").unwrap()[0].section = Some("s2".into())
    });
    assert_eq!(v9, v8 + 1, "attachment metadata changes its guide context");
    let v10 = run(&mut h, |t, _, _| {
        t.lost.insert("t1".into(), true);
        t.seen.insert("t1".into(), 5);
        t.replies.insert("t1".into(), "typing".into());
    });
    assert_eq!(v10, v9, "status and input-only writes do not rebuild diff rows");
    let v11 = run(&mut h, |t, _, _| {
        t.into = None;
        t.open = Some("t1".into());
    });
    assert_eq!(v11, v10 + 1, "opening another chat changes adding()");
    assert_eq!(run(&mut h, |_, _, _| {}), v11, "notified once");
    let v12 = run(&mut h, |t, _, _| t.draft = Some(draft(span(0, 0), "")));
    assert_eq!(v12, v11 + 1, "a comment opened on lines");
    let v13 = run(&mut h, |t, _, _| t.draft.as_mut().unwrap().text.push_str("typing"));
    assert_eq!(v13, v12, "typing in the composer does not rebuild diff rows");
}
