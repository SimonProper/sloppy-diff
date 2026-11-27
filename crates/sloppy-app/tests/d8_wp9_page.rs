//! owner: D8-WP9 — 80 §7.1, §7.5, §7.7, §8 (R81–R94, R105): the agents page on fixtures, booted through the
//! router (`tests/fixtures.rs`). The fake `follow_worktrees(repo)` is one main worktree at `repo`, branch `change`,
//! one ahead, holding the open, unread session `fake::SESSION`. Each test has its own repo path, so the
//! process-wide prefs (`agents-last-session` is keyed by cwd) don't cross between tests.

use rune::Tx;

/// The tests that read or write `agents-last-session` (one process-wide pref) run one at a time.
static LAST_SESSION: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn last_session_lock() -> std::sync::MutexGuard<'static, ()> {
    LAST_SESSION.lock().unwrap_or_else(|e| e.into_inner())
}
use sloppy_agents::fake::SESSION;
use sloppy_app::AppState;
use sloppy_app::bridge::Bridge;
use sloppy_app::nav::{Location, Route};
use sloppy_app::testing::Headless;
use sloppy_app::ui::shell::router::window_key;
use sloppy_app::ui::shell::{Nav, root};
use sloppy_core::prefs::{keys, prefs};

fn boot(repo: &str, extra: &[(&str, &str)]) -> Headless<AppState> {
    sloppy_core::init_for_tests();
    sloppy_core::fixtures::enable();
    let mut h = Headless::new(AppState::default(), root, (1440.0, 900.0));
    // main.rs's AppSpec::on_key: what a focused field passes on reaches the window
    h.rt.on_key = Some(window_key);
    let b = Bridge::for_test(h.updates());
    let p = b.clone();
    h.state_mut().shell.connect(b, || true);
    let mut h = h.with_pending(move || p.pending());
    let mut to = Location::new(Route::Agents);
    to.set("repo", repo);
    for (k, v) in extra {
        to.set(k, v);
    }
    run(&mut h, move |s, tx| {
        let b = s.shell.bridge().clone();
        s.shell.navigate(to, Nav::default(), &b, tx);
    });
    settle(&mut h);
    h
}

fn run(h: &mut Headless<AppState>, f: impl FnOnce(&mut AppState, &mut Tx) + Send + 'static) {
    h.updates().update(f);
    h.frame();
}

/// Backend work, then the effects it sets off, landed.
fn settle(h: &mut Headless<AppState>) {
    for _ in 0..4 {
        h.settle();
        for _ in 0..5 {
            h.frame();
        }
    }
}

fn texts(h: &Headless<AppState>) -> Vec<String> {
    h.rt.elements()
        .into_iter()
        .filter(|e| !e.exiting)
        .filter_map(|e| e.text)
        .collect()
}

fn has(h: &Headless<AppState>, s: &str) -> bool {
    texts(h).iter().any(|t| t.contains(s))
}

fn shown(h: &Headless<AppState>, key: &str) -> bool {
    h.rt.elements()
        .into_iter()
        .any(|e| !e.exiting && e.key.as_deref() == Some(key))
}

fn param(h: &Headless<AppState>, k: &str) -> Option<String> {
    h.state().shell.location().get(k).map(Into::into)
}

fn keyed(kind: &str, path: &str) -> String {
    format!("agents-page/{kind}:{}", path.replace('/', "\\"))
}

#[test]
fn sidebar_lists_the_worktree_and_its_session() {
    let mut h = boot("/wp9-list", &[]);
    assert!(has(&h, "change"), "{:?}", texts(&h));
    assert!(shown(&h, &format!("agents-page/row/{SESSION}")));
    assert!(has(&h, "Explain the change"));
    // R86: one ahead on a branch, so Push, with the main's own git push
    let push = keyed("sync-push", "/wp9-list");
    assert!(shown(&h, &push));
    assert!(has(&h, "Push"));
    // R85: main has no ×
    assert!(!shown(&h, &keyed("remove", "/wp9-list")));
    assert!(has(&h, "Not fetched yet"));
    assert!(has(&h, "Find a session"));
    // R82, R93: the title, and the composer with nothing else asked for
    assert_eq!(h.state().agents.title, "wp9-list · agents · sloppy code");
    assert!(has(&h, "What should the agent do?"));
    assert!(has(&h, "New session"));
    // the push runs and lets go of the tree
    h.click(&push);
    settle(&mut h);
    assert!(h.state().agents.syncing.is_empty());
    assert!(h.state().agents.failure.is_empty());
}

#[test]
fn a_row_shows_its_session_and_closing_goes_back() {
    let _last = last_session_lock();
    let mut h = boot("/wp9-row", &[]);
    h.click(&format!("agents-page/row/{SESSION}"));
    settle(&mut h);
    assert_eq!(param(&h, "session").as_deref(), Some(SESSION));
    assert_eq!(param(&h, "cwd").as_deref(), Some("/wp9-row"));
    assert!(shown(&h, &format!("agents/{SESSION}")), "SessionView mounted");
    // R83: remembered for the cwd
    let last: std::collections::HashMap<String, String> = prefs().get(keys::AGENTS_LAST_SESSION).unwrap();
    assert_eq!(last.get("/wp9-row").map(String::as_str), Some(SESSION));
    // idle: closes without asking, back to the composer
    // the × is there only under the pointer
    let row = format!("agents-page/row/{SESSION}/hover");
    let (x, y) = h.rt.find(&row).expect("the session row");
    h.rt.pointer_move(x, y);
    h.frame();
    h.click(&format!("agents-page/row/{SESSION}/close"));
    settle(&mut h);
    assert!(h.state().agents.closing.is_none());
    assert_eq!(param(&h, "session"), None);
    assert!(has(&h, "What should the agent do?"));
}

/// The navigation every page shares, from the composer: Escape leaves the field (vim's normal mode), ⌃⌘J
/// opens the sidebar's session and ⌃⌘L the next place, run by id as the Go menu runs them (a key equivalent
/// reaches the app before the focused field could take ⌃⌘L as a caret move).
#[test]
fn escape_leaves_the_composer_and_the_go_keys_move_on() {
    use sloppy_app::actions::{go, run_id};
    let _last = last_session_lock();
    let mut h = boot("/wp9-go", &[("new", "")]);
    h.key("cmd+n");
    settle(&mut h);
    let focused = |h: &mut Headless<AppState>| {
        let tree = h.tree();
        tree["elements"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["focused"] == true)
            .and_then(|e| e["key"].as_str().map(String::from))
    };
    let typing = focused(&mut h);
    assert!(typing.as_deref().is_some_and(|k| k.ends_with("#field")), "{typing:?}");
    h.key("escape");
    assert_eq!(focused(&mut h), None);
    // vim's i: back into the field
    h.key("i");
    h.frame();
    assert_eq!(focused(&mut h), typing, "i focuses the composer again");
    h.key("escape");
    assert_eq!(param(&h, "session"), None);
    run(&mut h, |s, tx| assert!(run_id(s, tx, go::ITEM_NEXT)));
    settle(&mut h);
    assert_eq!(param(&h, "session").as_deref(), Some(SESSION));
    // one session: nowhere else to go
    run(&mut h, |s, tx| assert!(!run_id(s, tx, go::ITEM_NEXT)));
    run(&mut h, |s, tx| assert!(run_id(s, tx, go::PLACE_NEXT)));
    let loc = h
        .state()
        .shell
        .navigating_to()
        .cloned()
        .unwrap_or_else(|| h.state().shell.location().clone());
    assert_eq!(
        (loc.route, loc.get("repo"), loc.get("from")),
        (Route::Diff, Some("/wp9-go"), None)
    );
}

#[test]
fn the_last_session_is_restored_on_arriving() {
    let _last = last_session_lock();
    sloppy_core::init_for_tests();
    // merge, don't replace: other tests' cwds live in the same pref
    let mut map: std::collections::HashMap<String, String> = prefs().get(keys::AGENTS_LAST_SESSION).unwrap_or_default();
    map.insert("/wp9-restore".to_string(), SESSION.to_string());
    prefs().set(keys::AGENTS_LAST_SESSION, &map);
    let h = boot("/wp9-restore", &[]);
    assert_eq!(param(&h, "session").as_deref(), Some(SESSION));
    // not with `new`
    let h = boot("/wp9-restore", &[("new", "")]);
    assert_eq!(param(&h, "session"), None);
}

#[test]
fn the_palette_finds_and_opens() {
    let mut h = boot("/wp9-palette", &[]);
    h.key("cmd+o");
    settle(&mut h);
    assert!(h.state().agents.finding);
    assert!(shown(&h, "agents-page/palette"));
    // the session, then a new session in the worktree
    assert!(shown(&h, "agents-page/palette/list/0"));
    assert!(shown(&h, "agents-page/palette/list/1"));
    assert!(has(&h, "↑↓ to pick"));
    // ↓ wraps round, ↑ back
    h.key("down");
    assert_eq!(h.state().agents.picked, 1);
    h.key("down");
    assert_eq!(h.state().agents.picked, 0);
    h.key("ctrl+p");
    assert_eq!(h.state().agents.picked, 1);
    h.type_text("zzzq");
    settle(&mut h);
    assert!(has(&h, "No session matches"), "{:?}", texts(&h));
    for _ in 0..4 {
        h.key("backspace");
    }
    h.type_text("expl");
    settle(&mut h);
    assert_eq!(h.state().agents.picked, 0);
    assert!(!shown(&h, "agents-page/palette/list/1"), "only the session matches");
    h.key("enter");
    settle(&mut h);
    assert!(!h.state().agents.finding);
    assert_eq!(param(&h, "session").as_deref(), Some(SESSION));
    // ⌘O toggles
    h.key("cmd+o");
    h.key("cmd+o");
    assert!(!h.state().agents.finding);
    // ⌘K is the window's command palette, which lists the finder with its key; ⌘K again closes it
    h.key("cmd+k");
    settle(&mut h);
    assert!(shown(&h, "palette#field") && !h.state().agents.finding);
    assert!(has(&h, "Find a session"), "{:?}", texts(&h));
    h.key("cmd+k");
    settle(&mut h);
    assert!(!shown(&h, "palette#field"));
}

#[test]
fn a_new_session_starts_from_the_composer() {
    let mut h = boot("/wp9-start", &[("new", "")]);
    // R93: a worktree of its own, off the main branch
    assert!(has(&h, "off"), "{:?}", texts(&h));
    run(&mut h, |s, _| sloppy_app::ui::agents::page::set_task(s, "Fix the cart"));
    h.frame();
    assert!(has(&h, "fix-the-cart"), "{:?}", texts(&h));
    // a branch there already is, in a worktree of its own: none picked yet, and no branch named after the task
    let at = h.state().shell.location().to_href();
    run(&mut h, |s, _| s.agents.where_ = Some((at, "checkout".into())));
    h.frame();
    assert!(has(&h, "on") && has(&h, "pick a branch"), "{:?}", texts(&h));
    assert!(!has(&h, "fix-the-cart"));
    // ⌘N: the composer for the cwd, focused again
    let asked = h.state().agents.asked;
    h.key("cmd+n");
    settle(&mut h);
    assert_eq!(h.state().agents.asked, asked + 1);
    assert_eq!(param(&h, "new"), None);
    assert!(!has(&h, "off"), "the cwd, not a new worktree");
    h.key("cmd+enter");
    settle(&mut h);
    assert!(h.state().agents.failure.is_empty(), "{}", h.state().agents.failure);
    assert_eq!(param(&h, "session").as_deref(), Some(SESSION));
    assert!(h.state().agents.task.is_empty());
    assert!(!h.state().agents.starting);
}

#[test]
fn settings_save_and_close() {
    let mut h = boot("/wp9-settings", &[]);
    h.click("agents-page/settings");
    settle(&mut h);
    assert!(h.state().agents.editing.is_some());
    assert!(has(&h, "Agent settings"));
    assert!(has(&h, "Run Claude Code inside"));
    assert!(has(&h, "Claude Code's own sandbox"));
    assert!(h.state().agents.editing.as_ref().unwrap().sandbox);
    h.click("agents-page/settings/sandbox");
    assert!(!h.state().agents.editing.as_ref().unwrap().sandbox);
    run(&mut h, |s, _| s.agents.inputs[1].text = "pnpm install".into());
    h.click("agents-page/settings/save");
    settle(&mut h);
    assert!(h.state().agents.failure.is_empty());
    assert!(h.state().agents.editing.is_none());
    assert!(has(&h, "What should the agent do?"));
    // the button toggles the form
    h.click("agents-page/settings");
    h.click("agents-page/settings");
    assert!(h.state().agents.editing.is_none());
}

#[test]
fn a_mode_tab_goes_to_the_diff() {
    let mut h = boot("/wp9-tabs", &[]);
    assert!(has(&h, "Uncommitted"));
    let e =
        h.rt.elements()
            .into_iter()
            .find(|e| !e.exiting && e.text.as_deref() == Some("Range"))
            .expect("the Range tab");
    let [x, y, w, hh] = e.rect;
    h.rt.pointer_down(x + w / 2.0, y + hh / 2.0);
    h.rt.pointer_up(x + w / 2.0, y + hh / 2.0);
    h.frame();
    let loc = h
        .state()
        .shell
        .navigating_to()
        .cloned()
        .unwrap_or_else(|| h.state().shell.location().clone());
    assert_eq!(loc.route, Route::Diff);
    assert_eq!(loc.get("repo"), Some("/wp9-tabs"));
    assert_eq!(loc.get("from"), Some("HEAD~1"));
    assert_eq!(loc.get("to"), Some("HEAD"));
}

/// R106, as a tenant of the right-hand panel: ⌘J shows the worktree's terminals there and hides them again;
/// output longer than the panel stays inside it, under the header.
#[test]
fn cmd_j_shows_the_worktrees_terminal_in_the_panel() {
    let mut h = boot("/fx/terminal", &[("session", SESSION)]);
    assert!(h.find_key("terminal-panel").is_none());
    h.key("cmd+j");
    settle(&mut h);
    let rect = |h: &Headless<AppState>, key: &str| -> [f64; 4] {
        let r = &h.find_key(key).unwrap_or_else(|| panic!("no {key}"))["rect"];
        [0, 1, 2, 3].map(|i| r[i].as_f64().unwrap())
    };
    assert!(has(&h, "Terminal"), "its tab");
    assert!(has(&h, "$"), "the shell's prompt");
    assert!(has(&h, "Explain the change"), "the session is still beside it");

    h.click("terminal");
    for i in 0..200 {
        sloppy_agents::type_in_terminal(sloppy_agents::fake::TERMINAL, format!("line {i}\r\n").as_bytes()).unwrap();
    }
    settle(&mut h);
    assert!(has(&h, "line 199") && !has(&h, "line 0\u{20}"), "scrolled to the end");
    let (panel, header, grid) = (
        rect(&h, "terminal-panel"),
        rect(&h, "terminal-panel/header"),
        rect(&h, "terminal/grid"),
    );
    assert_eq!(header[1], panel[1], "the header stays at the panel's top");
    assert!(grid[1] >= header[1] + header[3], "the grid starts under it: {grid:?}");
    assert!(
        grid[1] + grid[3] <= panel[1] + panel[3] + 0.5,
        "and ends inside the panel: {grid:?} in {panel:?}"
    );
    assert!(grid[3] > 300.0, "as tall as the panel leaves it: {grid:?}");

    h.key("cmd+j");
    settle(&mut h);
    assert!(
        h.find_key("terminal-panel").is_none(),
        "⌘J from inside the terminal hides it"
    );
    h.key("cmd+j");
    settle(&mut h);
    assert!(has(&h, "line 199"), "shown again, the shell's output is replayed");

    // a second terminal takes the first one's place and starts
    h.click("terminal-panel/new");
    settle(&mut h);
    assert!(!has(&h, "line 199"), "the new terminal's own screen");
    assert!(has(&h, "$"), "with its shell's prompt");
    h.click(&format!("terminal-panel/tab/{}", sloppy_agents::fake::TERMINAL));
    settle(&mut h);
    assert!(has(&h, "$"), "back on the first, it's drawn again");

    // expanded, the same panel reaches over the session, under its header still, and goes back beside it
    sloppy_agents::type_in_terminal(sloppy_agents::fake::TERMINAL, b"make check\r\n").unwrap();
    settle(&mut h);
    let beside = rect(&h, "terminal/grid");
    h.click("terminal-panel/wide");
    settle(&mut h);
    let (panel, header, grid) = (
        rect(&h, "terminal-panel"),
        rect(&h, "terminal-panel/header"),
        rect(&h, "terminal/grid"),
    );
    let session = rect(&h, "agents-page/session");
    assert!(
        panel[0] <= session[0] + 16.0,
        "over the session, which stays under it: {panel:?} over {session:?}"
    );
    assert!(has(&h, "make check"), "the same shell's screen");
    assert!(grid[2] > beside[2] + 200.0, "wider: {grid:?}, where {beside:?}");
    assert_eq!(header[1], panel[1], "the header stays at the panel's top");
    assert!(
        grid[1] + grid[3] <= panel[1] + panel[3] + 0.5,
        "the grid ends inside it: {grid:?} in {panel:?}"
    );
    h.click("terminal-panel/wide");
    settle(&mut h);
    assert!(
        rect(&h, "terminal-panel")[0] > session[0] + 200.0,
        "beside the session again"
    );
    assert_eq!(rect(&h, "terminal/grid")[2], beside[2]);
}
