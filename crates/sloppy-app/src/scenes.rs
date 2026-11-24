//! owner: INT (written by P0) — 04 §2.6, §7: named states for `--scene` snapshots

use crate::AppState;
use crate::ui::shell::router::start_at;

/// `(name, modify the initial state)`, as `AppSpec::scenes` takes them.
pub type Scene = (&'static str, fn(&mut AppState));

/// Each is a still of `scripts/snap.sh`. A view worth looking at after a change gets one.
pub const SCENES: &[Scene] = &[
    ("ask-open", chat_open),
    ("pr", pr_open),
    ("agents-new", agents_new),
    ("agents-session", agents_session),
    ("factory", factory),
    ("factory-states", factory_states),
    ("pr-diff", pr_diff),
    ("pr-guide", pr_guide),
    ("pr-list", pr_list),
];

/// refs-svg: with `--fixture`, the page opens on the fixture thread (`sloppy-chat`'s fake), its refs and drawing,
/// and a question with a list in it.
fn chat_open(s: &mut AppState) {
    start_at(s, "ask", "0123456789ab");
}

/// With `--fixture`, the fixture pull request (`sloppy-gh`'s fake gives it for any number): its overview, the
/// review comments and the threads they started.
fn pr_open(s: &mut AppState) {
    start_at(s, "pr", "1");
}

/// The agents page with no session picked: the composer a new one is started from.
fn agents_new(s: &mut AppState) {
    s.shell.location.route = crate::nav::Route::Agents;
    start_at(s, "session", "");
}

/// The agents page on the fixture session (`sloppy-agents`' fake): its items arrive one at a time, then it's idle,
/// so frames of its first second show a turn streaming and settling.
fn agents_session(s: &mut AppState) {
    s.shell.location.route = crate::nav::Route::Agents;
    start_at(s, "session", sloppy_agents::fake::SESSION);
}

/// The factory's overview with no flow started yet. One is a press away: `scripts/snap/factory-flow.json`.
fn factory(s: &mut AppState) {
    s.shell.location.route = crate::nav::Route::Agents;
    start_at(s, "factory", "");
}

/// The factory's cards in the states no press of the fixture reaches: working, fixing, being reviewed, stopped
/// with its error, interrupted, and ready with its checks failing.
fn factory_states(s: &mut AppState) {
    sloppy_agents::fake::show_flow_states();
    factory(s);
}

/// The fixture pull request's diff, with the review marks of its threads in the gutter.
fn pr_diff(s: &mut AppState) {
    s.shell.location.set("view", "files");
    start_at(s, "pr", "1");
}

/// The fixture pull request's guide.
fn pr_guide(s: &mut AppState) {
    s.shell.location.set("view", "guide");
    start_at(s, "pr", "1");
}

/// The open pull requests to pick one from (the fixture's three, two of them layers of a gh stack).
fn pr_list(s: &mut AppState) {
    start_at(s, "pr", "");
}

/// The storybook in the window (debug builds: ⌘⇧D, the bar along the bottom, View ▸ Playground). A story is a
/// view on a state seeded here, with no page load behind it. The scenes above aren't listed: they start a load
/// through the window's bridge, which a story's own state doesn't have.
// ponytail: one story, as the pattern; a view gets one when it's worked on. A press that writes (a reply, Resolve)
// reaches for the bridge and panics on a story's state
pub fn playground() -> rune::Playground<AppState> {
    use rune::playground::{Stage, Story};

    use crate::ui::pr::comments::{pr_of, review_comments};
    use crate::ui::pr::started::started_threads;
    rune::Playground::new()
        .scenes(|_| false)
        .story(
            Story::new(
                "Pull request/Review comments",
                pr_state,
                |s: &AppState, cx: &mut rune::Cx<AppState>| {
                    let threads = pr_of(s).map(|p| p.threads.as_slice()).unwrap_or_default();
                    let first = threads.first().map(|t| review_comments(s, cx, t));
                    stage(s, cx).children(first)
                },
            )
            .stage(Stage::Scroll),
        )
        .story(
            Story::new(
                "Pull request/Started threads",
                pr_state,
                |s: &AppState, cx: &mut rune::Cx<AppState>| {
                    let threads = pr_of(s).map(|p| p.threads.as_slice()).unwrap_or_default();
                    let ids: Vec<String> = threads.iter().map(|t| t.id.clone()).collect();
                    let none =
                        std::rc::Rc::new(|_: &mut AppState, _: &mut rune::Tx, _: &sloppy_core::types::ReviewThread| {});
                    let list = started_threads(s, cx, "story", &ids, threads, "", &[], none);
                    stage(s, cx).child(list)
                },
            )
            .stage(Stage::Scroll),
        )
}

/// What a story's view stands on: the frame started as the root view starts it, and the page's surface.
fn stage(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    crate::ui::visual::begin_frame(&s.theme, cx);
    let th = crate::ui::visual::t();
    cx.foreground(th.fg);
    rune::col().w(720.0).padding(24.0).fill(th.surface)
}

/// The fixture pull request (one comment long enough to clamp), over no files.
fn pr_state() -> AppState {
    let mut s = AppState {
        theme: crate::ui::visual::ThemeStore::with_prefs(sloppy_core::prefs()),
        ..AppState::default()
    };
    crate::ui::pr::comments::seed(&mut s, sloppy_gh::fake::pull_request(1), Default::default());
    s
}
