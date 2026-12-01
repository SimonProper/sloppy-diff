//! D5-WP7: the chat panel and lens (50 §7.2–7.9), one Headless case per state: the empty panel, the question
//! list, a conversation streaming to done, errors, the peek, the hunk excerpt, added lines and their chips,
//! the trail, the fields, and the keys. Async results are fed through `Threads::update`; the cases that ask
//! for real are `fixture_only!` (they run on fixtures, in `tests/fixtures.rs`).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use rune::{Cx, El, Tx, col, el, row};
use serde_json::{Value, json};
use sloppy_app::AppState;
use sloppy_app::bridge::Bridge;
use sloppy_app::testing::Headless;
use sloppy_app::ui::chat::stream_text;
use sloppy_app::ui::chats::threads::{Added, ChatMsg, Live, Peek, Threads, ThreadsConfig};
use sloppy_app::ui::chats::{ChatsLensOpts, SessionRow, chats_layer, chats_lens, conversation};
use sloppy_app::ui::shell::{SidebarProps, sidebar_layout};
use sloppy_chat::Answer;
use sloppy_core::prefs::Prefs;
use sloppy_core::types::{Anchor, DiffFile, Layout, Scope, Step, Thread};

/// `a.ts`: hunk h1 = ` one`, `+two`, `+three`, ` four`.
fn files() -> Arc<Vec<DiffFile>> {
    let line = |kind: &str, text: &str, old: Option<u32>, new: Option<u32>| json!({"kind": kind, "text": text, "old": old, "new": new});
    Arc::new(
        serde_json::from_value(json!([{
            "id": "a.ts", "oldPath": "a.ts", "newPath": "src/a.ts", "status": "modified", "binary": false,
            "additions": 2, "deletions": 0, "language": null,
            "hunks": [{
                "id": "h1", "header": "@@ -1,2 +1,4 @@", "section": " fn main",
                "oldStart": 1, "oldLines": 2, "newStart": 1, "newLines": 4,
                "lines": [
                    line("ctx", "one", Some(1), Some(1)),
                    line("add", "two", None, Some(2)),
                    line("add", "three", None, Some(3)),
                    line("ctx", "four", Some(2), Some(4)),
                ]
            }]
        }]))
        .unwrap(),
    )
}

fn lines_anchor() -> Value {
    json!({"hunk": "h1", "start": 1, "end": 2, "path": "src/a.ts", "label": "lines 2–3", "code": "+two\n+three"})
}

fn thread(id: &str, anchor: Value, messages: Value) -> Thread {
    serde_json::from_value(json!({
        "id": id, "anchor": anchor, "messages": messages, "createdAt": "2026-01-01T00:00:00Z"
    }))
    .unwrap()
}

fn q(text: &str, at: &str) -> Value {
    json!({"role": "user", "text": text, "createdAt": at})
}

fn a(text: &str, at: &str) -> Value {
    json!({"role": "assistant", "text": text, "createdAt": at, "model": "opus[1m]", "durationMs": 2400, "cost": 0.05})
}

fn answered(id: &str) -> Thread {
    thread(
        id,
        lines_anchor(),
        json!([
            q("Why two lines?", "2026-01-01T00:00:00Z"),
            a("Because **three** follows.", "2026-01-01T00:00:01Z")
        ]),
    )
}

fn whole(id: &str) -> Thread {
    thread(
        id,
        json!({"path": "", "label": "whole change", "code": ""}),
        json!([q("What changed?", "2026-01-02T00:00:00Z")]),
    )
}

thread_local! {
    static SESSIONS: std::cell::RefCell<Vec<SessionRow>> = std::cell::RefCell::default();
    static READY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// the dock as the page mounts it: the panel of a SidebarLayout
    static IN_SIDEBAR: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    if !READY.get() {
        return el();
    }
    let b = s.shell.bridge();
    let dock = chats_lens(
        s,
        b,
        cx,
        ChatsLensOpts {
            docked: true,
            sessions: SESSIONS.with_borrow(Clone::clone),
            on_session: Some(std::rc::Rc::new(|s: &mut AppState, _: &mut Tx, id: &str| {
                s.threads.into = Some(format!("session:{id}"));
            })),
            ..Default::default()
        },
    );
    if IN_SIDEBAR.get() {
        let mut p = SidebarProps::new(Layout::Split, el().h(10.0));
        p.panel = Some(dock);
        return col().key("root").w_full().h_full().child(sidebar_layout(s, p));
    }
    col()
        .key("root")
        .w_full()
        .h_full()
        .child(
            row()
                .grow(1.0)
                .min_h(0.0)
                .child(el().grow(1.0))
                .child(col().w(440.0).h_full().min_h(0.0).child(dock)),
        )
        .child(chats_layer(s, b, cx))
}

fn poll(s: &mut AppState, clock: f64, tx: &mut Tx) -> bool {
    let a = stream_text::poll(s, clock, false, tx);
    let b = conversation::poll();
    let c = sloppy_app::ui::chat::turn_meta::poll();
    a || b || c
}

fn setup(threads: Vec<Thread>, prep: impl FnOnce(&mut Threads)) -> Headless<AppState> {
    setup_at(threads, (1400.0, 900.0), prep)
}

fn setup_at(list: Vec<Thread>, size: (f32, f32), prep: impl FnOnce(&mut Threads)) -> Headless<AppState> {
    sloppy_core::init_for_tests();
    // in `tests/fixtures.rs` only: the backend is the fakes (gaps/INT-fixtures.md)
    fixture_only! { sloppy_core::fixtures::enable(); }
    let prefs = Box::leak(Box::new(Prefs::open(PathBuf::from("/nonexistent/d5_wp7/prefs.json"))));
    let mut threads = Threads::with_prefs(prefs);
    threads.configure(ThreadsConfig {
        repo: "/r".into(),
        scope: Scope::worktree(),
        threads: Arc::new(list),
        threads_version: 1,
        files: files(),
        ..Default::default()
    });
    threads.panel = true;
    // the first settle restores what was typed (D5-R65); after it, what a case sets stays
    threads.settle();
    prep(&mut threads);
    let s = AppState {
        threads,
        ..Default::default()
    };
    READY.set(false);
    let mut h = Headless::new(s, view, size);
    let b = Bridge::for_test(h.updates());
    let p = b.clone();
    h.rt.update(move |s, _| s.shell.connect(b, || true));
    READY.set(true);
    h.rt.poll = Some(poll);
    let mut h = h.with_pending(move || p.pending());
    // presses land once the mount transitions are done
    frames(&mut h, 30);
    h
}

/// Every text in the tree, joined by newlines.
fn texts(h: &Headless<AppState>) -> String {
    h.tree()["elements"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["text"].as_str().map(str::to_string))
        .collect::<Vec<_>>()
        .join("\n")
}

fn has(h: &Headless<AppState>, s: &str) -> bool {
    texts(h).contains(s)
}

fn frames(h: &mut Headless<AppState>, n: usize) {
    for _ in 0..n {
        h.frame();
    }
}

// ---- 7.5 empty panel, question list ----------------------------------------------------------------------

#[test]
fn empty_panel_offers_the_new_chat() {
    let h = setup(vec![], |_| {});
    assert!(h.find_key("chat-dock").is_some());
    assert!(h.find_key("chat-dock/list/header").is_some());
    assert!(has(&h, "Chats"));
    assert!(has(
        &h,
        "Ask about the whole change below, or drag over line numbers or select code, then press a."
    ));
    assert!(
        h.find_key("chat-dock/list/header/close").is_some(),
        "docked: close in place of the j k hint"
    );
    assert!(
        h.find_key("chat-dock/new/composer/card").is_some(),
        "the new chat's composer"
    );
    assert!(h.find_key("agent-pickers/models").is_some(), "the pickers sit under it");
}

#[test]
fn closing_the_empty_panel() {
    let mut h = setup(vec![], |_| {});
    h.click("chat-dock/list/header/close");
    assert!(!h.state().threads.panel);
}

#[test]
fn question_list_groups_and_opens_chats() {
    let mut old = answered("t0");
    old.outdated = true;
    let mut h = setup(vec![answered("t1"), whole("t2"), old], |_| {});
    assert!(has(&h, "Chats"));
    assert!(texts(&h).lines().any(|l| l == "3"), "the count");
    assert!(has(&h, "CODE CHANGED SINCE"));
    assert!(has(&h, "L2–3 · a.ts"));
    assert!(has(&h, "whole change"));
    assert!(has(&h, "What changed?"));
    // newest first: t2 (asked on the 2nd) before t1
    let tree = h.tree();
    let keys: Vec<&str> = tree["elements"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["key"].as_str())
        .filter(|k| k.starts_with("chat-dock/list/chat/"))
        .collect();
    assert_eq!(
        keys,
        [
            "chat-dock/list/chat/t2",
            "chat-dock/list/chat/t1",
            "chat-dock/list/chat/t0"
        ]
    );

    h.click("chat-dock/list/chat/t1");
    assert_eq!(h.state().threads.open.as_deref(), Some("t1"));
    assert!(h.find_key("chat-dock/t1/header").is_some(), "the conversation");
    assert!(has(&h, "src/a.ts"), "titled by its path");
    assert!(has(&h, "lines 2–3"), "the detail");
    h.click("chat-dock/t1/header/back");
    assert_eq!(h.state().threads.open, None);
    assert!(h.find_key("chat-dock/list/header").is_some());
}

#[test]
fn sessions_head_the_list() {
    SESSIONS.set(vec![SessionRow {
        id: "s1".into(),
        title: "Fix the cart".into(),
        status: "Working".into(),
        dot: "bg-accent".into(),
    }]);
    let mut h = setup(vec![answered("t1")], |_| {});
    assert!(has(&h, "Conversations"));
    assert!(has(&h, "SESSIONS"));
    assert!(has(&h, "CHATS"));
    assert!(has(&h, "Fix the cart"));
    h.click("chat-dock/list/session/s1");
    assert_eq!(h.state().threads.into.as_deref(), Some("session:s1"));
    SESSIONS.set(Vec::new());
}

// ---- 7.3 conversation: streaming → done, errors ----------------------------------------------------------

fn answer(text: &str, steps: Vec<Step>, thread: Option<Thread>) -> Answer {
    Answer {
        status: "Starting Claude".into(),
        steps,
        text: text.into(),
        thinking_tokens: 0,
        thread,
        error: None,
    }
}

fn send(h: &mut Headless<AppState>, msg: ChatMsg) {
    h.rt.update(move |s: &mut AppState, tx: &mut Tx| {
        let b = s.shell.bridge().clone();
        s.threads.update(&b, msg, tx);
    });
    h.frame();
}

#[test]
fn an_answer_streams_then_settles() {
    let mut h = setup(vec![whole("t2")], |t| {
        t.open = Some("t2".into());
        t.live.insert(
            "t2".into(),
            Live {
                answer: answer("", vec![], None),
                started_at: Instant::now(),
            },
        );
    });
    assert!(has(&h, "What changed?"));
    assert!(has(&h, "Working for 1s"), "the working line while nothing's written");
    assert!(has(&h, "Starting Claude"), "its activity: the status");

    let full = "The change renames the helper and updates every caller of it, so nothing else moves.";
    let reading = vec![Step::Tool {
        text: "Reading src/a.ts".into(),
        detail: None,
    }];
    send(
        &mut h,
        ChatMsg::Answer {
            id: "t2".into(),
            answer: answer("", reading.clone(), None),
        },
    );
    assert!(has(&h, "Reading src/a.ts"), "the trail, open while it works");
    send(
        &mut h,
        ChatMsg::Answer {
            id: "t2".into(),
            answer: answer(full, reading.clone(), None),
        },
    );
    // the text grows over frames
    let mut sizes = Vec::new();
    for _ in 0..240 {
        h.frame();
        let n = texts(&h).len();
        if sizes.last() != Some(&n) {
            sizes.push(n);
        }
    }
    assert!(sizes.len() >= 3, "text grew over at least three frames: {sizes:?}");
    assert!(has(&h, "Writing"));
    assert!(
        has(&h, "so nothing else"),
        "a streaming answer holds back its last word"
    );
    assert!(!has(&h, "Copy"), "no meta line while live");

    // done: the saved thread, then the follow ends
    let mut saved = whole("t2");
    let mut done = a(full, "2026-01-02T00:00:05Z");
    done["steps"] = json!([{"type": "tool", "text": "Reading src/a.ts"}]);
    saved.messages.push(serde_json::from_value(done).unwrap());
    send(
        &mut h,
        ChatMsg::Answer {
            id: "t2".into(),
            answer: answer(full, reading, Some(saved)),
        },
    );
    send(
        &mut h,
        ChatMsg::FollowEnded {
            id: "t2".into(),
            result: Ok(()),
        },
    );
    frames(&mut h, 60);
    assert!(h.state().threads.live.is_empty());
    assert!(has(&h, "nothing else moves."));
    assert!(has(&h, "opus · 2s · $0.050"), "the meta line once settled");
    assert!(h.find_key("chat-dock/t2/meta/1/copy").is_some());
    assert!(has(&h, "read 1 file"), "the folded trail's summary");
    assert!(
        h.find_key("chat-dock/t2/delete").is_some(),
        "Delete beside the first answer"
    );
    assert!(has(&h, "$0.050"), "spent");
}

#[test]
fn failed_stopped_and_lost_answers() {
    let failed = thread(
        "t3",
        lines_anchor(),
        json!([q("Why?", "2026-01-01T00:00:00Z"), {"role": "assistant", "text": "", "createdAt": "2026-01-01T00:00:01Z", "error": "boom"}]),
    );
    let mut h = setup(vec![failed], |t| t.open = Some("t3".into()));
    assert!(has(&h, "Couldn't answer: boom"));
    assert!(h.find_key("chat-dock/t3/retry").is_some());
    assert!(has(&h, "Retry"));

    let stopped = thread(
        "t4",
        lines_anchor(),
        json!([q("Why?", "2026-01-01T00:00:00Z"), {"role": "assistant", "text": "", "createdAt": "2026-01-01T00:00:01Z", "error": "Cancelled", "durationMs": 3000}]),
    );
    h = setup(vec![stopped], |t| t.open = Some("t4".into()));
    assert!(has(&h, "Stopped after 3s"));
    assert!(has(&h, "Ask again"));
    assert!(!has(&h, "Couldn't answer"));

    h = setup(vec![whole("t5")], |t| {
        t.open = Some("t5".into());
        t.lost.insert("t5".into(), true);
    });
    assert!(has(&h, "This answer was interrupted"));
    assert!(h.find_key("chat-dock/t5/retry").is_some());
}

#[test]
fn delete_asks_to_be_sure() {
    let mut h = setup(vec![answered("t1")], |t| t.open = Some("t1".into()));
    frames(&mut h, 30);
    assert!(has(&h, "Delete"));
    h.click("chat-dock/t1/delete");
    assert!(has(&h, "Delete question"));
}

// ---- 7.8 peek --------------------------------------------------------------------------------------------

#[test]
fn peek_shows_the_gist_beside_its_dot() {
    let mut h = setup(vec![answered("t1")], |t| {
        t.panel = false;
        t.peek = Some(Peek {
            id: "t1".into(),
            x: 900.0,
            y: 300.0,
        });
    });
    let peek = h.find_key("chat-peek").expect("the peek");
    assert_eq!(peek["role"], "tooltip");
    let [x, y, w, _] = serde_json::from_value::<[f32; 4]>(peek["rect"].clone()).unwrap();
    assert_eq!((x + w, y), (890.0, 294.0), "to the left of the dot");
    assert!(has(&h, "Why two lines?"));
    assert!(has(&h, "Because three follows."), "markdown's marks left out");
    assert!(has(&h, "lines 2–3 · click to open"));

    // the panel open on that thread shows it already
    h.rt.update(|s: &mut AppState, _: &mut Tx| {
        s.threads.panel = true;
        s.threads.open = Some("t1".into());
    });
    frames(&mut h, 30);
    assert!(h.find_key("chat-peek").is_none());
}

#[test]
fn peek_of_a_live_and_an_unanswered_thread() {
    let h = setup(vec![whole("t2")], |t| {
        t.panel = false;
        t.peek = Some(Peek {
            id: "t2".into(),
            x: 900.0,
            y: 300.0,
        });
    });
    assert!(has(&h, "No answer yet"));
    let h = setup(vec![whole("t2")], |t| {
        t.panel = false;
        t.peek = Some(Peek {
            id: "t2".into(),
            x: 900.0,
            y: 300.0,
        });
        t.live.insert(
            "t2".into(),
            Live {
                answer: answer("", vec![], None),
                started_at: Instant::now(),
            },
        );
    });
    assert!(has(&h, "Starting Claude…"));
}

// ---- 7.2 lens + 7.9 hunk excerpt -------------------------------------------------------------------------

#[test]
fn the_lens_shows_the_asked_lines_in_their_hunk() {
    let mut h = setup(vec![answered("t1")], |t| {
        t.open = Some("t1".into());
        t.expanded = true;
    });
    assert!(h.find_key("chat-dock").is_none(), "the dock gives way to the lens");
    assert!(h.find_key("chat-dock/lens").is_some());
    assert!(
        h.find_key("chat-dock/lens/list/header").is_some(),
        "the questions pane (wide)"
    );
    assert!(has(&h, "Diff"));
    assert!(has(&h, " · lines 2–3"));
    assert!(has(&h, "@@ -1,2 +1,4 @@"));
    assert!(has(&h, "fn main"), "the hunk's section, trimmed");
    assert!(has(&h, "Show in diff ↗"));
    assert!(has(&h, "three"), "the hunk's rows");
    assert!(h.find_key("asked").is_some(), "the first asked row");
    assert!(
        h.find_key("chat-dock/lens/t1/header").is_some(),
        "the conversation pane"
    );

    h.click("chat-dock/lens/excerpt/close");
    assert!(!h.state().threads.expanded);
    assert!(h.find_key("chat-dock/t1/header").is_some(), "back in the dock");
}

#[test]
fn excerpts_of_changed_and_whole_questions() {
    let mut old = answered("t1");
    old.outdated = true;
    let h = setup(vec![old], |t| {
        t.open = Some("t1".into());
        t.expanded = true;
    });
    assert!(has(
        &h,
        "These lines have changed since you asked. Showing them as they were."
    ));
    assert!(has(&h, "+two\n+three"));
    assert!(!has(&h, "Show in diff ↗"));

    let h = setup(vec![whole("t2")], |t| {
        t.open = Some("t2".into());
        t.expanded = true;
    });
    assert!(has(&h, "A question about the whole change."));
    assert!(has(&h, "Whole change"));

    let file = thread(
        "t6",
        json!({"path": "src/a.ts", "label": "whole file", "code": ""}),
        json!([q("Is it safe?", "2026-01-01T00:00:00Z")]),
    );
    let h = setup(vec![file], |t| {
        t.open = Some("t6".into());
        t.expanded = true;
    });
    assert!(has(&h, "A question about the whole of "));
}

#[test]
fn a_narrow_lens_hides_the_list_until_flipped() {
    let mut h = setup_at(vec![answered("t1"), whole("t2")], (1000.0, 800.0), |t| {
        t.open = Some("t1".into());
        t.expanded = true;
    });
    assert!(h.find_key("chat-dock/lens/list/header").is_none());
    h.key("tab");
    h.key("\\");
    assert!(h.find_key("chat-dock/lens/list/header").is_some(), "over the excerpt");
}

// ---- 7.9 added lines, lines chip -------------------------------------------------------------------------

fn added() -> Added {
    Added {
        anchor: serde_json::from_value::<Anchor>(lines_anchor()).unwrap(),
        section: None,
    }
}

#[test]
fn added_lines_show_as_chips_and_come_out_again() {
    let mut h = setup(vec![], |t| {
        t.attached.insert(String::new(), vec![added()]);
    });
    assert!(has(&h, "L2–3 a.ts"));
    let chip = h.find_key("added//0/jump").unwrap();
    assert_eq!(chip["role"], "button");
    let remove = h.find_key("added//0/remove").unwrap();
    assert_eq!(remove["label"], "Remove lines 2–3 of src/a.ts");
    h.click("added//0/remove");
    frames(&mut h, 30);
    assert!(h.state().threads.attached.get("").is_none_or(Vec::is_empty));
    assert!(h.find_key("added//0").is_none());
}

#[test]
fn a_chip_shows_its_lines() {
    let mut h = setup(vec![answered("t1")], |t| {
        t.open = Some("t1".into());
        t.attached.insert("t1".into(), vec![added()]);
    });
    // the default "Jump to" reveals the anchor; with no diff mounted it only leaves the lens
    h.rt.update(|s: &mut AppState, _: &mut Tx| s.threads.expanded = true);
    h.frame();
    h.rt.update(|s: &mut AppState, _: &mut Tx| s.threads.expanded = false);
    h.frame();
    h.click("added/t1/0/jump");
    assert!(!h.state().threads.expanded);
    assert!(h.find_key("added/t1/0").is_some(), "the follow-up's chips");
}

// ---- 7.10 trail ------------------------------------------------------------------------------------------

#[test]
fn trails_fold_by_preference() {
    let mut t1 = answered("t1");
    t1.messages[1] = serde_json::from_value(json!({
        "role": "assistant", "text": "Yes.", "createdAt": "2026-01-01T00:00:01Z", "thinkingMs": 6000,
        "steps": [{"type": "thinking", "text": "Let me look."}, {"type": "tool", "text": "Reading src/a.ts"}]
    }))
    .unwrap();
    let mut t2 = whole("t2");
    t2.messages.push(
        serde_json::from_value(
            json!({"role": "assistant", "text": "No.", "createdAt": "2026-01-02T00:00:01Z", "thinkingTokens": 12}),
        )
        .unwrap(),
    );
    let mut h = setup(vec![t1, t2], |t| t.open = Some("t1".into()));
    frames(&mut h, 30);
    assert!(has(&h, "Thought for 6s · read 1 file"));
    assert!(!has(&h, "Let me look."), "folded");
    h.click("chat-dock/t1/trail/1");
    assert!(has(&h, "Let me look."));

    let mut h = setup(vec![], |_| {});
    h.rt.update(|s: &mut AppState, _: &mut Tx| {
        let mut t2 = whole("t2");
        t2.messages.push(
            serde_json::from_value(
                json!({"role": "assistant", "text": "No.", "createdAt": "2026-01-02T00:00:01Z", "thinkingTokens": 12}),
            )
            .unwrap(),
        );
        let cfg = ThreadsConfig {
            threads: Arc::new(vec![t2]),
            threads_version: 2,
            ..s.threads.config.clone()
        };
        s.threads.configure(cfg);
        s.threads.open = Some("t2".into());
        s.threads.trail_open = true;
    });
    frames(&mut h, 30);
    assert!(has(&h, "Thought"));
    assert!(has(&h, "About 12 thinking tokens. No reasoning summary was provided."));
}

// ---- keys ------------------------------------------------------------------------------------------------

#[test]
fn dock_keys() {
    let mut h = setup(vec![answered("t1"), whole("t2")], |t| t.open = Some("t1".into()));
    h.key("tab");
    assert!(
        h.tree()["elements"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["focused"] == true && e["key"].as_str().is_some_and(|k| k.starts_with("chat-dock/"))),
        "focus inside the dock"
    );
    h.key("t");
    assert!(h.state().threads.trail_open);
    h.key("j");
    assert_eq!(
        h.state().threads.open.as_deref(),
        Some("t1"),
        "j and k step only in the lens"
    );
    h.key("e");
    assert!(h.state().threads.expanded, "e: the lens");
    assert!(h.find_key("chat-dock/lens").is_some());
}

#[test]
fn esc_closes_the_dock() {
    let mut h = setup(vec![answered("t1")], |t| t.open = Some("t1".into()));
    h.key("tab");
    h.key("escape");
    assert!(!h.state().threads.panel);
}

#[test]
fn lens_keys() {
    let mut h = setup(vec![answered("t1"), whole("t2")], |t| {
        t.open = Some("t2".into());
        t.expanded = true;
    });
    h.key("tab");
    h.key("j");
    assert_eq!(
        h.state().threads.open.as_deref(),
        Some("t1"),
        "j: the next chat, newest first"
    );
    h.key("j");
    assert_eq!(h.state().threads.open.as_deref(), Some("t1"), "the last stays");
    h.key("k");
    assert_eq!(h.state().threads.open.as_deref(), Some("t2"));
    h.key("cmd+.");
    h.key("escape");
    assert!(!h.state().threads.expanded, "esc: back to the panel");
    assert!(h.state().threads.panel);
}

// ---- the fields (D5-WP9's ChatField) ------------------------------------------------------------------------

fn focused(h: &Headless<AppState>) -> Option<String> {
    h.tree()["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["focused"] == true)
        .and_then(|e| e["key"].as_str().map(str::to_string))
}

#[test]
fn the_new_chat_field_writes_new_chat() {
    let mut h = setup(vec![], |_| {});
    assert_eq!(h.find_key("chat-field/send").expect("the send button")["label"], "Ask");
    h.click("chat-dock/new#field");
    h.type_text("why?");
    assert_eq!(h.state().threads.new_chat, "why?");
    assert!(has(&h, "⌘↵ to ask"), "the typed hint");
    // esc leaves the field first, the panel stays
    h.key("escape");
    assert!(h.state().threads.panel);
    assert_ne!(focused(&h).as_deref(), Some("chat-dock/new#field"));
}

#[test]
fn a_field_takes_text_set_elsewhere_and_the_asked_focus() {
    let mut h = setup(vec![], |_| {});
    h.rt.update(|s: &mut AppState, _: &mut Tx| {
        s.threads.new_chat = "from the diff".into();
        s.threads.focus_field = true;
    });
    frames(&mut h, 5);
    assert!(has(&h, "from the diff"));
    assert!(!h.state().threads.focus_field, "taken");
    assert_eq!(focused(&h).as_deref(), Some("chat-dock/new#field"));
    assert_eq!(h.state().threads.fields[""].value(), "from the diff");
}

#[test]
fn a_follow_up_writes_its_reply_and_stops_while_live() {
    let mut h = setup(vec![answered("t1")], |t| t.open = Some("t1".into()));
    h.click("chat-dock/t1#field");
    h.type_text("and then?");
    assert_eq!(h.state().threads.replies["t1"], "and then?");
    assert!(has(&h, "⌘↵ to send"));
    h.rt.update(|s: &mut AppState, _: &mut Tx| {
        s.threads.live.insert(
            "t1".into(),
            Live {
                answer: answer("", vec![], None),
                started_at: Instant::now(),
            },
        );
    });
    frames(&mut h, 2);
    assert_eq!(h.find_key("chat-field/send").unwrap()["label"], "Stop");
    assert!(has(&h, "⌘. to stop"));
}

fixture_only! {
    #[test]
    fn asking_from_the_new_chat_opens_it() {
        let mut h = setup(vec![], |_| {});
        h.click("chat-dock/new#field");
        h.type_text("why?");
        h.key("cmd+enter");
        h.settle();
        frames(&mut h, 5);
        let open = h.state().threads.open.clone().expect("the new chat opens");
        assert!(h.find_key(&format!("chat-dock/{open}/header")).is_some());
        assert_eq!(h.state().threads.new_chat, "");
    }
}

/// UI report 12–14 (the composer "yanks"): the first lines added to the empty new-chat composer, docked in the
/// page's SidebarLayout. The card grows to its new height, its top sliding up (it sits at the dock's foot); the
/// placeholder changes in place, never both drawn (one ghosting behind the other); the pickers and the send
/// button hold still, and nothing in the card is drawn twice.
#[test]
fn the_first_added_lines_grow_the_composer_in_place() {
    // each test has its own thread, so its own flag
    IN_SIDEBAR.set(true);
    let mut h = setup(vec![], |_| {});
    let at = |h: &Headless<AppState>| {
        let drawn: Vec<_> = h.rt.elements().into_iter().filter(|e| e.opacity > 0.02).collect();
        let shown = |s: &str| {
            drawn
                .iter()
                .any(|e| e.text.as_deref() == Some(s) || e.label.as_deref() == Some(s))
        };
        let y = |key: &str| -> Vec<f32> {
            drawn
                .iter()
                .filter(|e| e.key.as_deref() == Some(key) && e.path.contains("/chat-dock/new/"))
                .map(|e| e.rect[1])
                .collect()
        };
        let both = shown("Ask about the whole change") && shown("Ask about these");
        let parts = [
            y("chat-dock/new/composer/card"),
            y("agent-pickers/models"),
            y("chat-field/send"),
        ];
        (both, parts)
    };
    let (_, before) = at(&h);
    assert!(before.iter().all(|ys| ys.len() == 1), "the empty composer: {before:?}");
    h.rt.update(|s: &mut AppState, _: &mut Tx| {
        s.threads.attached.insert(String::new(), vec![added()]);
    });
    let mut ys = before;
    for i in 0..60 {
        h.frame();
        let (both, now) = at(&h);
        assert!(!both, "frame {i}: both placeholders drawn");
        for (n, v) in now.iter().enumerate() {
            assert_eq!(v.len(), 1, "frame {i}: card part {n} drawn once: {now:?}");
            ys[n].push(v[0]);
        }
    }
    // one way (up, or not at all), no frame taking more than a third of the way
    let smooth = |ys: &[f32], what: &str, up: bool| {
        let travel = ys[0] - ys.last().unwrap();
        assert!(!up || travel > 8.0, "{what} moves up: {ys:?}");
        for w in ys.windows(2) {
            assert!(w[1] <= w[0] + 0.01, "{what} moves one way: {ys:?}");
            assert!(
                w[0] - w[1] <= (travel / 3.0).max(0.01),
                "{what} slides, no jump: {ys:?}"
            );
        }
    };
    smooth(&ys[0], "the card's top", true);
    smooth(&ys[1], "the pickers", false);
    smooth(&ys[2], "the send button", false);
}

fixture_only! {
    /// A screenshot pasted into the new chat goes with its question, nothing typed: once asked it shows over the
    /// question, and the field's images are gone.
    #[test]
    fn a_new_chat_asks_with_its_images() {
        let mut h = setup(vec![], |_| {});
        h.click("chat-dock/new#field");
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image::RgbaImage::new(40, 30))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let shot = rune::clipboard::ClipboardImage::from_png(png.into_inner()).unwrap();
        h.rt.paste_content(rune::ClipboardContent::new("").with_image(shot));
        h.frame();
        h.settle();
        frames(&mut h, 10);
        let bag = sloppy_app::ui::chat::images::Bag::Chat(String::new());
        assert_eq!(h.state().images.of(&bag).len(), 1);
        assert!(h.find_key("chat-dock/new/images").is_some(), "over the field");
        h.key("cmd+enter");
        h.settle();
        frames(&mut h, 10);
        assert!(h.state().images.of(&bag).is_empty(), "asked with it");
        assert!(h.find_key("user-message/images").is_some(), "over the question");
    }
}
