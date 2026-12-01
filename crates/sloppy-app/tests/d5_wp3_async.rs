//! D5-WP3: the async half of `Threads` (D5-R59–R64) over the fake ask/gh backends: ask → follow → saved,
//! resume, remove, comment. The real backends are D5-WP2's / D7-WP3's, so this runs on fixtures (`tests/fixtures.rs`).

use std::path::PathBuf;
use std::sync::Arc;

use sloppy_app::AppState;
use sloppy_app::bridge::Bridge;
use sloppy_app::testing::Headless;
use sloppy_app::ui::chats::threads::{ChatOpts, Threads, ThreadsConfig};
use sloppy_core::prefs::Prefs;
use sloppy_core::types::{Role, Scope, Suggestion};

fn setup(cfg: ThreadsConfig) -> (Headless<AppState>, Bridge<AppState>) {
    sloppy_core::init_for_tests();
    sloppy_core::fixtures::enable();
    let prefs = Box::leak(Box::new(Prefs::open(PathBuf::from(
        "/nonexistent/d5_wp3_async/prefs.json",
    ))));
    let mut threads = Threads::with_prefs(prefs);
    threads.configure(cfg);
    let s = AppState {
        threads,
        ..Default::default()
    };
    let h = Headless::new(s, |_, _| rune::el(), (100.0, 100.0));
    let b = Bridge::for_test(h.updates());
    let p = b.clone();
    (h.with_pending(move || p.pending()), b)
}

fn config() -> ThreadsConfig {
    ThreadsConfig {
        repo: "/r".into(),
        scope: Scope::worktree(),
        threads_version: 1,
        ..Default::default()
    }
}

#[test]
fn chat_follows_the_answer_until_saved() {
    let (mut h, b) = setup(config());
    let t = &mut h.state_mut().threads;
    t.new_chat = "why?".into();
    let req = t.ask(&b, "why?", Vec::new(), None, ChatOpts::default());
    h.settle();
    let t = &h.state().threads;
    let id = t.asked[&req].clone().unwrap();
    assert_eq!(t.new_chat, "", "a new chat's field is cleared once asked");
    assert!(t.live.is_empty(), "the follow ended");
    let saved = t.get(Some(&id)).unwrap();
    assert_eq!(saved.messages.last().unwrap().role, Role::Assistant);
    assert_eq!(saved.messages.last().unwrap().text, "The change renames the helper.");
    assert!(h.state().diff.version > 0, "the diff viewer was told");
}

#[test]
fn resume_follows_unanswered_threads_and_remove_drops_them() {
    let mut cfg = config();
    // the fake's saved thread ends with the answer; drop it so it waits on one
    let (mut h, b) = setup(cfg.clone());
    let mut t = futures::executor::block_on(sloppy_chat::load_threads("/r", &Scope::worktree()));
    t[0].messages.pop();
    let id = t[0].id.clone();
    cfg.threads = Arc::new(t);
    cfg.threads_version = 2;
    let threads = &mut h.state_mut().threads;
    threads.configure(cfg);
    threads.resume(&b);
    assert_eq!(threads.running(), 1);
    h.settle();
    let threads = &h.state().threads;
    assert_eq!(threads.running(), 0);
    assert_eq!(threads.get(Some(&id)).unwrap().messages.len(), 2);

    h.state_mut().threads.remove(&b, &id);
    h.settle();
    let threads = &h.state().threads;
    assert_eq!(threads.removed[&id], Ok(()));
    assert!(threads.get(Some(&id)).is_none());
}

#[test]
fn comments_need_a_pull_request() {
    let reply = Suggestion::Reply {
        thread: "c1".into(),
        body: "ok".into(),
    };
    let (mut h, b) = setup(config());
    h.state_mut().threads.comment(&b, "k", reply.clone(), false);
    assert_eq!(
        h.state().threads.commented["k"],
        Err("Comments go on a pull request".to_string())
    );

    let (mut h, b) = setup(ThreadsConfig {
        pr: Some(1),
        pr_id: Some("P".into()),
        ..config()
    });
    h.state_mut().threads.comment(&b, "k", reply, true);
    h.settle();
    assert_eq!(h.state().threads.commented["k"], Ok(sloppy_gh::Added::Added));
}
