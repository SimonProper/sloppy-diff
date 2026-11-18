//! D7-WP8: the review threads UI (70 §7.7–7.18, R59a), one Headless case per rule. Writes run only on fixtures
//! (`fixture_only!`, in `tests/fixtures.rs`): in `app.rs` nothing here reaches gh.

use std::sync::Arc;

use rune::{Cx, El, Tx, col, el};
use serde_json::{Value, json};
use sloppy_app::AppState;
use sloppy_app::bridge::Bridge;
use sloppy_app::testing::Headless;
use sloppy_app::ui::chats::ThreadsConfig;
use sloppy_app::ui::diff::select::PageFile;
use sloppy_app::ui::pr::comment_field::{FieldProps, comment_field};
use sloppy_app::ui::pr::comment_menu::confirm_dialog;
use sloppy_app::ui::pr::comments::{comment, pr_of, review_comments, seed, send_reply};
use sloppy_app::ui::pr::hunk_peek::peek_rows;
use sloppy_app::ui::pr::jump::jump_to_thread;
use sloppy_app::ui::pr::resolve::{Resolving, resolve_button};
use sloppy_app::ui::pr::started::started_threads;
use sloppy_app::ui::pr::{review_card, review_mark, review_nav, unplaced_threads};
use sloppy_core::prefs::keys;
use sloppy_core::types::{DiffFile, Layout, PrComment, ReviewThread};

/// `src/a.ts`: hunk h1 = ` one`, `+two`, `+three`, ` four` (new lines 1–4).
fn files() -> Arc<Vec<DiffFile>> {
    let line = |kind: &str, text: &str, old: Option<u32>, new: Option<u32>| json!({"kind": kind, "text": text, "old": old, "new": new});
    Arc::new(
        serde_json::from_value(json!([{
            "id": "a.ts", "oldPath": "src/a.ts", "newPath": "src/a.ts", "status": "modified", "binary": false,
            "additions": 2, "deletions": 0, "language": null,
            "hunks": [{
                "id": "h1", "header": "@@ -1,2 +1,4 @@", "section": "",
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

fn c(id: &str, body: &str, extra: Value) -> Value {
    let mut v = json!({
        "id": id, "author": "ada", "avatar": "", "body": body, "createdAt": "2020-01-01T00:00:00Z",
        "url": "https://github.com/o/r/pull/1#c", "pending": false, "bodyMd": body,
    });
    v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    v
}

fn thread(id: &str, line: Option<u32>, comments: Vec<Value>, extra: Value) -> ReviewThread {
    let mut v = json!({
        "id": id, "path": "src/a.ts", "file": false, "line": line, "startLine": null, "side": "new",
        "isResolved": false, "isOutdated": false, "canResolve": true,
        "diffHunk": "@@ -1,1 +1,2 @@\n one\n+gh", "comments": comments,
    });
    v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    serde_json::from_value(v).unwrap()
}

fn two() -> Vec<ReviewThread> {
    vec![
        thread(
            "T1",
            Some(3),
            vec![
                c("C1", "first", json!({"editable": "thread", "deletable": "thread"})),
                c("C2", "second", json!({"pending": true})),
            ],
            json!({}),
        ),
        thread(
            "T2",
            None,
            vec![c("C3", "on the file", json!({}))],
            json!({"file": true, "isResolved": true}),
        ),
    ]
}

fn setup(threads: Vec<ReviewThread>, view: fn(&AppState, &mut Cx<AppState>) -> El) -> Headless<AppState> {
    sloppy_core::init_for_tests();
    fixture_only! { sloppy_core::fixtures::enable(); }
    let mut s = AppState::default();
    let mut pr = sloppy_gh::to_pull_request(sloppy_gh::fake::RAW.clone());
    pr.threads = threads;
    seed(&mut s, pr, files());
    s.threads.configure(ThreadsConfig {
        repo: "/r".into(),
        to: "abc".into(),
        pr: Some(1),
        pr_id: Some("P".into()),
        ..Default::default()
    });
    let mut h = Headless::new(s, view, (1000.0, 2000.0));
    // the window's keys (Escape closes the card, a popover)
    h.rt.on_key = Some(sloppy_app::ui::shell::router::window_key);
    let b = Bridge::for_test(h.updates());
    h.state_mut().shell.connect(b.clone(), || true);
    h.with_pending(move || b.pending())
}

fn root(child: El) -> El {
    col().key("root").w_full().h_full().child(child)
}

/// Opens comment `id`'s menu: the body is placed on the frame after it's measured.
fn open_menu(h: &mut Headless<AppState>, id: &str) {
    // the trigger shows while the comment is hovered
    let (x, y) = h.rt.find(&format!("cm/{id}/menu/trigger")).unwrap();
    h.rt.pointer_move(x, y);
    h.frame();
    h.click(&format!("cm/{id}/menu/trigger"));
    h.frame();
}

/// Past a modal's fade in (it takes no input until then).
fn fade(h: &mut Headless<AppState>) {
    for _ in 0..40 {
        h.frame();
    }
}

/// `f` on the state, then a frame that shows it.
fn change(h: &mut Headless<AppState>, f: impl FnOnce(&mut AppState) + Send + 'static) {
    h.updates().update(move |s, _| f(s));
    h.frame();
}

fn first_thread(s: &AppState) -> ReviewThread {
    pr_of(s).unwrap().threads[0].clone()
}

fn comments_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let t = first_thread(s);
    root(review_comments(s, cx, &t))
        .child(review_card(s, cx))
        .children(confirm_dialog(s).into_iter().flatten())
}

#[test]
fn comment_header_pills_and_threads() {
    fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
        let pc: PrComment =
            serde_json::from_value(c("C9", "hi", json!({"pending": true, "review": "APPROVED"}))).unwrap();
        root(comment(s, cx, &pc, Some(2)))
    }
    let h = setup(two(), view);
    for want in ["ada", "Pending", "Approved", "2 threads", "y ago", "hi"] {
        assert!(h.find_text(want).is_some(), "{want}");
    }
    assert!(
        h.find_key("cm/C9/menu/trigger").is_none(),
        "no menu without edit or delete"
    );
}

#[test]
fn edit_opens_the_editor_and_an_unchanged_save_writes_nothing() {
    let mut h = setup(two(), comments_view);
    open_menu(&mut h, "C1");
    h.click("cm/C1/edit");
    assert!(h.state().pr.comments.editing.contains_key("C1"));
    assert!(h.state().pr.menu.menu_open.is_none());
    assert!(h.find_key("cm/C1/editor#field").is_some());
    assert!(h.find_text("⌘↵ to save, esc to cancel").is_some());
    h.click("cm/C1/editor/save");
    assert!(h.state().pr.comments.editing.is_empty());
    assert!(h.state().pr.comments.saving.is_empty(), "the same text isn't saved");
}

#[test]
fn deleting_a_posted_comment_asks_first() {
    let mut h = setup(two(), comments_view);
    open_menu(&mut h, "C1");
    h.click("cm/C1/delete");
    assert!(h.state().pr.menu.confirm.is_some());
    assert!(h.find_text("Delete this comment? This can't be undone.").is_some());
    fade(&mut h);
    // in the middle of the window, over a backdrop that covers it
    let rect = |k: &str| -> Vec<f64> {
        let r = h.find_key(k).unwrap()["rect"].clone();
        (0..4).map(|i| r[i].as_f64().unwrap()).collect()
    };
    let c = rect("cm-confirm");
    assert!(
        (c[0] + c[2] / 2.0 - 500.0).abs() < 1.0 && (c[1] + c[3] / 2.0 - 1000.0).abs() < 1.0,
        "{c:?}"
    );
    assert_eq!(rect("cm-confirm/backdrop"), [0.0, 0.0, 1000.0, 2000.0]);
    h.click("cm-confirm/cancel");
    assert!(h.state().pr.menu.confirm.is_none());
    assert!(h.state().pr.menu.deleting.is_empty(), "nothing deleted");
}

#[test]
fn resolve_button_labels() {
    fn view(s: &AppState, _: &mut Cx<AppState>) -> El {
        let p = pr_of(s).unwrap();
        root(
            col()
                .child(resolve_button(s, &p.threads[0]))
                .child(resolve_button(s, &p.threads[1])),
        )
    }
    let mut h = setup(two(), view);
    assert!(h.find_text("Resolve").is_some());
    // resolved: a pill that says so, and unresolves when pressed
    assert!(h.find_text("Resolved").is_some());
    assert_eq!(h.find_key("resolve/T2").unwrap()["label"], "Unresolve");
    change(&mut h, |s| {
        let busy = Resolving {
            busy: true,
            failure: String::new(),
        };
        s.pr.resolve.resolving.insert("T1".into(), busy);
    });
    assert!(h.find_text("Resolving…").is_some());
    let mut t = two();
    t[0].can_resolve = false;
    t[1].can_resolve = false;
    let h = setup(t, view);
    assert!(h.find_key("resolve/T1").is_none(), "only when the viewer may resolve");
    // a resolved thread still says so, with nothing to press
    assert_ne!(h.find_key("resolve/T2").unwrap()["role"], "button");
}

#[test]
fn hunk_peek_rows() {
    let t = two();
    let f = files();
    // from the diff on screen: the last lines up to the thread's
    let rows: Vec<(String, usize)> = peek_rows(&t[0], &f, 2)
        .iter()
        .map(|(l, i)| (l.text.clone(), *i))
        .collect();
    assert_eq!(rows, [("two".to_string(), 1), ("three".to_string(), 2)]);
    // else GitHub's hunk, indexed from 0
    let rows: Vec<(String, usize)> = peek_rows(&t[0], &[], 6)
        .iter()
        .map(|(l, i)| (l.text.clone(), *i))
        .collect();
    assert_eq!(rows, [("one".to_string(), 0), ("gh".to_string(), 1)]);
    assert!(peek_rows(&t[1], &f, 6).is_empty(), "a file thread has no rows");
    let mut bare = t[0].clone();
    bare.diff_hunk = " one\n+gh".into();
    assert!(peek_rows(&bare, &[], 6).is_empty(), "no @@ header parses to nothing");
}

fn many(n: usize) -> Vec<ReviewThread> {
    (0..n)
        .map(|i| {
            thread(
                &format!("S{i}"),
                Some(3),
                vec![c(&format!("SC{i}"), "x", json!({}))],
                json!({}),
            )
        })
        .collect()
}

fn started_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let p = pr_of(s).unwrap();
    let ids: Vec<String> = p.threads.iter().map(|t| t.id.clone()).collect();
    root(started_threads(
        s,
        cx,
        "OWNER",
        &ids,
        &p.threads,
        "",
        &[],
        std::rc::Rc::new(|_: &mut AppState, _: &mut Tx, _: &ReviewThread| {}),
    ))
}

#[test]
fn started_threads_show_five_then_the_rest() {
    let mut h = setup(many(8), started_view);
    assert!(h.find_key("started/S4").is_some());
    assert!(h.find_key("started/S5").is_none());
    assert!(h.find_text("+ 3 more threads").is_some());
    h.click("started/OWNER/more");
    assert!(h.find_key("started/S7").is_some());
    // two hidden at most: all of them
    let h = setup(many(7), started_view);
    assert!(h.find_key("started/S6").is_some());
    assert!(h.find_text("more threads").is_none());
}

#[test]
fn unplaced_threads_say_why() {
    fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
        let mut t = pr_of(s).unwrap().threads.clone();
        t[0].is_outdated = true;
        root(unplaced_threads(s, cx, &t))
    }
    let h = setup(two(), view);
    assert!(h.find_text("Outdated, the code changed since").is_some());
    assert!(h.find_text("On the whole file").is_some());
    assert!(h.find_text("Resolved").is_some());
}

#[test]
fn a_reply_persists_and_a_failed_send_can_be_discarded() {
    fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
        let field =
            |keep: &str, cx: &mut Cx<AppState>| comment_field(s, cx, FieldProps::new(keep, send_reply("T1", true)));
        root(col().child(field("K1", cx)).child(field("K2", cx)))
    }
    let prefs = sloppy_core::prefs();
    prefs.remove(&keys::reply("K1"));
    // a failed send kept from before shows its editor
    prefs.set(
        &keys::reply_failed("K2"),
        &json!([{"id": "x1", "body": "lost", "failure": "boom"}]),
    );
    let mut h = setup(two(), view);
    h.click("cf/K1#field");
    h.type_text("hi");
    assert_eq!(prefs.get_str(&keys::reply("K1")).as_deref(), Some("hi"));
    assert!(h.find_text("Not sent: boom").is_some());
    h.click("cf/K2/retry/x1/cancel");
    assert!(prefs.get::<Value>(&keys::reply_failed("K2")).is_none(), "discarded");
    assert!(h.state().pr.fields.fields["K2"].sent.is_empty());
}

fn mark_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    s.actions.begin_frame();
    let p = pr_of(s).unwrap();
    let f = files();
    let placed = sloppy_gh::place_threads(&f[0], &f[0].hunks, &p.threads, Layout::Unified);
    let open =
        s.pr.card
            .card
            .as_ref()
            .map(|c| c.thread_ids.clone())
            .unwrap_or_default();
    let mut out = col().key("root").w_full().h_full();
    for (k, m) in &placed.marks {
        out = out.child(
            el().key(format!("row/{k}"))
                .w(40.0)
                .h(20.0)
                .child(review_mark(s, cx, m, &open)),
        );
    }
    out.child(review_card(s, cx))
}

#[test]
fn the_count_bubble_opens_the_card() {
    let mut h = setup(two(), mark_view);
    if sloppy_core::fixtures::enabled() {
        return; // the fake place_threads marks nothing
    }
    let bubble = h.find_key("rv:T1").expect("a bubble on the thread's last line");
    assert_eq!(bubble["label"], "2 comments on GitHub, some pending in your review");
    h.click("rv:T1");
    let card = h.state().pr.card.card.clone().unwrap();
    assert_eq!(
        (card.thread_ids, card.anchor.as_str()),
        (vec!["T1".to_string()], "rv:T1")
    );
    h.frame();
    h.frame();
    let marker = h.find_key("rv:T1").unwrap()["rect"].clone();
    let rect = h.find_key("review-card").unwrap()["rect"].clone();
    let bottom = marker[1].as_f64().unwrap() + marker[3].as_f64().unwrap();
    assert!(
        (rect[1].as_f64().unwrap() - (bottom + 6.0)).abs() < 1.0,
        "{rect} under {marker}"
    );
    assert!(h.find_text("first").is_some());
    h.key("escape");
    assert!(h.state().pr.card.card.is_none(), "Esc closes it");
}

#[test]
fn review_nav_counts_and_jumps() {
    fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
        let p = pr_of(s).unwrap();
        root(review_nav(s, cx, &p.threads, &[]))
    }
    let mut h = setup(two(), view);
    assert!(h.find_text("1/2").is_some(), "unresolved/total");
    h.click("review-nav/trigger");
    assert!(h.state().pr.nav.nav_open);
    assert!(h.find_text("a.ts:3").is_some());
    h.click("review-nav/T2");
    assert!(!h.state().pr.nav.nav_open);
}

#[test]
fn jump_opens_the_card_of_its_mark() {
    let mut h = setup(two(), |_, _| root(el()));
    if sloppy_core::fixtures::enabled() {
        return; // the fake place_threads marks nothing
    }
    h.state_mut().diff.page = vec![PageFile {
        key: "a.ts".into(),
        files: files(),
        index: 0,
        files_version: 1,
        only: None,
        layout: Layout::Unified,
        jump: 0.0,
        column: 800.0,
        section: None,
        reviewed: false,
        remember: None,
        expanded: true,
    }];
    let t = first_thread(h.state());
    h.updates()
        .update(move |s: &mut AppState, tx: &mut Tx| jump_to_thread(s, tx, &t, &files()));
    h.frame();
    let card = h.state().pr.card.card.clone().unwrap();
    assert_eq!(card.anchor, "rv:T1");
    // a file thread has no mark: no card
    h.state_mut().pr.card.card = None;
    let file = pr_of(h.state()).unwrap().threads[1].clone();
    h.updates()
        .update(move |s: &mut AppState, tx: &mut Tx| jump_to_thread(s, tx, &file, &files()));
    h.frame();
    assert!(h.state().pr.card.card.is_none());
}

fixture_only! {
    #[test]
    fn a_sent_reply_shows_until_it_lands() {
        fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
            root(comment_field(s, cx, FieldProps::new("F1", send_reply("T1", true))))
        }
        let mut h = setup(two(), view);
        h.click("cf/F1#field");
        h.type_text("lgtm");
        h.key("cmd+enter");
        assert!(h.find_text("Sending…").is_some());
        assert_eq!(h.state().pr.fields.fields["F1"].reply.value().trim(), "", "the field is freed at once");
        h.settle();
        assert!(h.state().pr.fields.fields["F1"].sent.is_empty(), "gone once it landed");
    }

    #[test]
    fn save_and_resolve_and_delete_write_then_clear() {
        let mut h = setup(two(), comments_view);
        open_menu(&mut h, "C1");
        h.click("cm/C1/edit");
        h.type_text("!");
        h.click("cm/C1/editor/save");
        assert_eq!(h.state().pr.comments.saving.get("C1").map(|s| s.trim_end_matches('!')), Some("first"));
        h.settle();
        assert!(h.state().pr.comments.saving.is_empty());
        assert!(h.state().pr.comments.editing.is_empty(), "saved, so no editor");
        open_menu(&mut h, "C1");
        h.click("cm/C1/delete");
        fade(&mut h);
        h.click("cm-confirm/ok");
        assert!(h.state().pr.menu.deleting["C1"].busy);
        h.settle();
        assert!(!h.state().pr.menu.deleting["C1"].busy);
    }
}

#[test]
fn a_long_comment_is_clamped_and_shows_more() {
    let body = (0..40)
        .map(|i| format!("paragraph {i}"))
        .collect::<Vec<_>>()
        .join("\n\n");
    let mut h = setup(
        vec![thread("L", Some(3), vec![c("LC", &body, json!({}))], json!({}))],
        started_view,
    );
    h.frame();
    h.frame();
    assert!(h.find_text("Show more").is_some(), "a long comment can be expanded");
    // the border is drawn over the card's fills, the card's whole size
    let rect = |h: &Headless<AppState>, k: &str| h.find_key(k).unwrap()["rect"].clone();
    assert_eq!(rect(&h, "started/L/border"), rect(&h, "started/L"));
    let clamped = h.find_key("started/L").unwrap()["rect"][3].as_f64().unwrap();
    let path = |h: &Headless<AppState>| h.find_key("cm/LC/md").unwrap()["path"].clone();
    let before = path(&h);
    h.click("cm/LC/more");
    h.frame();
    h.frame();
    // the same element expanded, not a new one built in its place (which flickers)
    assert_eq!(path(&h), before);
    assert!(h.find_text("Show less").is_some());
    assert!(h.find_key("started/L").unwrap()["rect"][3].as_f64().unwrap() > clamped + 200.0);
}

#[test]
fn a_long_comment_in_the_card_expands_and_the_card_scrolls() {
    let body = (0..40)
        .map(|i| format!("paragraph {i}"))
        .collect::<Vec<_>>()
        .join("\n\n");
    let mut h = setup(
        vec![thread("T1", Some(3), vec![c("LC", &body, json!({}))], json!({}))],
        mark_view,
    );
    if sloppy_core::fixtures::enabled() {
        return; // the fake place_threads marks nothing
    }
    h.click("rv:T1");
    for _ in 0..4 {
        h.frame();
    }
    h.click("cm/LC/more");
    h.frame();
    h.frame();
    let rect = |h: &Headless<AppState>, k: &str| -> Vec<f64> {
        let r = h.find_key(k).unwrap_or_else(|| panic!("no {k}"))["rect"].clone();
        (0..4).map(|i| r[i].as_f64().unwrap()).collect()
    };
    // the card as tall as its panel lets it be, the reply field inside it, the comments scrolling between
    let (card, field) = (rect(&h, "review-card"), rect(&h, "cf/T1#field"));
    // Resolve on the first comment's header row
    let (resolve, time) = (rect(&h, "resolve/T1"), rect(&h, "cm/LC/time"));
    assert!(
        (resolve[1] + resolve[3] / 2.0 - time[1] - time[3] / 2.0).abs() < 1.0,
        "{resolve:?} {time:?}"
    );
    assert_eq!(card[3], 560.0, "{card:?}");
    assert!(
        field[1] + field[3] < card[1] + card[3],
        "the reply field in sight: {field:?} in {card:?}"
    );
    let body = rect(&h, "cm/LC/md");
    h.scroll("card/T1/comments", -200.0);
    h.frame();
    assert!(rect(&h, "cm/LC/md")[1] < body[1] - 100.0, "the comments scroll");
    assert_eq!(rect(&h, "cf/T1#field"), field, "the reply field stays");
}
