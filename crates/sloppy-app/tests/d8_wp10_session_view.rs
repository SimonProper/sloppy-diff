//! owner: D8-WP10 — 80 §7.2–7.4 (R95–R104): SessionView, Subagent, AgentPickers and Band, one Headless test per
//! state. D8-WP5 is not merged, so every test seeds the followed session instead of streaming it; actions are
//! checked by what they do at once (`act` clears `failure` before the backend call).

use std::cell::RefCell;
use std::rc::Rc;

use rune::{Cx, El, Tx, col, el};
use sloppy_app::AppState;
use sloppy_app::bridge::Bridge;
use sloppy_app::testing::Headless;
use sloppy_app::ui::chat::images::Bag;
use sloppy_app::ui::agents::session_view::{self, SessionViewProps, session_view};
use sloppy_app::ui::agents::{PickersProps, agent_pickers};
use sloppy_core::types::{AgentProvider, Decision, Effort, Item, Mode, ModelOption, Session, SessionStatus, Task};

const REPO: &str = "/repo";
const ID: &str = "00000000-0000-4000-8000-0000000000aa";
const P: &str = "agents/00000000-0000-4000-8000-0000000000aa";

thread_local! {
    static VIEW: RefCell<Option<Rc<dyn Fn(&AppState, &mut Cx<AppState>) -> El>>> = const { RefCell::new(None) };
}

fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    s.actions.begin_frame();
    // nothing until the bridge is connected: the SessionView's marker needs it on its first layout
    let f = VIEW.with_borrow(|v| v.clone());
    let inner = match f {
        Some(f) => f(s, cx),
        None => el(),
    };
    col().w_full().h_full().child(inner)
}

fn props(docked: bool) -> SessionViewProps {
    SessionViewProps {
        repo: REPO.into(),
        id: ID.into(),
        branch: "fix-cart".into(),
        switch: None,
        review: "/?repo=/repo/wt&branch=fix-cart".into(),
        on_fork: Rc::new(|_: &mut AppState, _: &mut Tx, _: String| {}),
        docked,
        // a focusable stand-in inside the composer card, so keys can come from "in the field": the real field's
        // keys never reach El::on_key (GAP(D8-WP10-2), and ⌘. from it is the mounter's window key)
        attached: Some(
            el().key("probe#field")
                .size(40.0, 10.0)
                .focusable(true)
                .on_press(|_: &mut AppState| {}),
        ),
        attach: None,
        on_jump: Rc::new(|_: &mut AppState, _: &mut Tx, _| {}),
    }
}

fn mount(state: AppState, docked: bool) -> Headless<AppState> {
    sloppy_core::init_for_tests();
    VIEW.set(None);
    let mut h = Headless::new(state, view, (1000.0, 900.0));
    // the window's keys: the actions the view attached (⌘. undocked)
    h.rt.on_key = Some(sloppy_app::actions::dispatch);
    let b = Bridge::for_test(h.updates());
    let p = b.clone();
    h.state_mut().shell.connect(b, || true);
    VIEW.set(Some(Rc::new(move |s, cx| session_view(s, cx, props(docked)))));
    let mut h = h.with_pending(move || p.pending());
    // the marker's sync, then the scroller's measured height, each re-run the view once
    for _ in 0..3 {
        rerun(&mut h);
    }
    h
}

fn rerun(h: &mut Headless<AppState>) {
    h.updates().update(|_, _| {});
    h.frame();
}

fn models() -> Vec<ModelOption> {
    vec![
        ModelOption {
            value: "default".into(),
            label: "Default model".into(),
            title: None,
            efforts: vec![],
        },
        ModelOption {
            value: "opus".into(),
            label: "Opus".into(),
            title: None,
            efforts: vec![Effort::Low, Effort::High],
        },
    ]
}

fn session(status: SessionStatus, items: Vec<Item>) -> Session {
    Session {
        id: ID.into(),
        repo: REPO.into(),
        cwd: "/repo/wt".into(),
        title: "Fix the cart".into(),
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
        tasks: None,
    }
}

/// The state as if the view were following `x` already.
fn seeded(x: Session) -> AppState {
    let mut s = AppState::default();
    let sv = &mut s.agents.session_view;
    sv.following = Some((REPO.into(), ID.into()));
    sv.now = sloppy_core::json::now_ms();
    Bridge::<AppState>::set(&mut sv.live.q, x);
    Bridge::<AppState>::set(&mut s.agents.models, models());
    s
}

fn user(text: &str) -> Item {
    Item::User {
        id: "u1".into(),
        text: text.into(),
        at: sloppy_core::json::now_iso(),
        queued: false,
        images: vec![],
    }
}

fn tool(id: &str, name: &str, title: &str, done: bool) -> Item {
    Item::Tool {
        id: id.into(),
        name: name.into(),
        title: title.into(),
        detail: None,
        output: None,
        failed: None,
        done,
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

/// Shown and not playing its exit.
fn shown(h: &Headless<AppState>, key: &str) -> bool {
    h.rt.elements()
        .into_iter()
        .any(|e| !e.exiting && e.key.as_deref() == Some(key))
}

/// Lets transitions land.
fn frames(h: &mut Headless<AppState>) {
    for _ in 0..30 {
        h.frame();
    }
}

fn labelled(h: &Headless<AppState>, label: &str) -> bool {
    h.rt.elements()
        .into_iter()
        .any(|e| !e.exiting && e.label.as_deref() == Some(label))
}

fn click_text(h: &mut Headless<AppState>, s: &str) {
    let e =
        h.rt.elements()
            .into_iter()
            .find(|e| !e.exiting && e.text.as_deref() == Some(s))
            .unwrap_or_else(|| panic!("no text {s:?} in {:?}", texts(h)));
    let [x, y, w, hh] = e.rect;
    h.rt.pointer_down(x + w / 2.0, y + hh / 2.0);
    h.rt.pointer_up(x + w / 2.0, y + hh / 2.0);
    h.frame();
}

fn set_failure(h: &mut Headless<AppState>, f: &str) {
    h.state_mut().agents.session_view.failure = f.into();
}

fn failure(h: &Headless<AppState>) -> String {
    h.state().agents.session_view.failure.clone()
}

// R95, R102: the band while loading, then with the session
#[test]
fn band_loading_then_loaded() {
    let mut s = AppState::default();
    s.agents.drafts.insert(ID.into(), "half typed".into());
    let h = mount(s, false);
    assert!(shown(&h, "band"));
    assert!(has(&h, "fix-cart"), "the branch");
    // the fake's first session can land while mounting; the real (stub) stream never does
    if h.state().agents.session_view.live.q.current.is_none() {
        assert!(has(&h, "…"), "the title while loading");
        assert!(!shown(&h, &format!("{P}/review")));
    }
    // the marker started following, the field holds the draft
    assert_eq!(h.state().agents.session_view.following, Some((REPO.into(), ID.into())));
    assert_eq!(h.state().agents.session_view.field.value(), "half typed");

    let mut h2 = mount(seeded(session(SessionStatus::Idle, vec![])), false);
    assert!(has(&h2, "Fix the cart"));
    assert!(h2.find_key(&format!("{P}/review")).is_some());
    h2.frame();
    drop(h);
}

// R96, R99, R101: an empty session — the field, the pickers, nothing working
#[test]
fn empty_session() {
    let h = mount(seeded(session(SessionStatus::Idle, vec![])), false);
    assert!(shown(&h, &format!("{P}#field")), "the field (D5-WP9's)");
    assert!(shown(&h, "agents/composer/card"));
    assert!(!has(&h, "Working for"));
    assert!(labelled(&h, "Permission mode, ⇧⇥ to switch"));
    assert!(has(&h, "Auto"));
    assert!(has(&h, "Default model"));
    assert!(!labelled(&h, "Effort"), "the default model takes no levels");
}

// Docked: no band, every key under chat-dock/ (02 §4.4)
#[test]
fn docked_has_no_band() {
    let h = mount(seeded(session(SessionStatus::Idle, vec![user("hi")])), true);
    assert!(!shown(&h, "band"));
    assert!(shown(&h, &format!("chat-dock/{P}")));
    assert!(shown(&h, "chat-dock/agents/composer"));
    assert!(!has(&h, "Review changes"));
}

// R98, R99: steps stream in while running, the working row says what it's on
#[test]
fn streaming_steps() {
    let items = vec![
        user("Explain the change"),
        Item::Thinking {
            text: "Reading the cart first.".into(),
        },
        tool("t1", "Read", "src/cart.ts", false),
    ];
    let mut h = mount(seeded(session(SessionStatus::Running, items.clone())), false);
    assert!(has(&h, "Thought · read 1 file"), "{:?}", texts(&h));
    assert!(has(&h, "src/cart.ts"), "a working run starts open");
    assert!(has(&h, "Working for"));
    assert!(has(&h, "· Read src/cart.ts"));

    let mut more = items;
    more[2] = tool("t1", "Read", "src/cart.ts", true);
    more.push(Item::Text {
        text: "The cart now totals with `format`.".into(),
        refs: None,
    });
    Bridge::<AppState>::set(
        &mut h.state_mut().agents.session_view.live.q,
        session(SessionStatus::Running, more.clone()),
    );
    rerun(&mut h);
    assert!(has(&h, "· Writing"));

    more.push(Item::Turn {
        duration_ms: Some(2400.0),
        cost: Some(0.0125),
        error: None,
    });
    Bridge::<AppState>::set(
        &mut h.state_mut().agents.session_view.live.q,
        session(SessionStatus::Idle, more),
    );
    rerun(&mut h);
    assert!(!has(&h, "Working for"));
    assert!(has(&h, "2s · $0.013"));
    assert!(shown(&h, &format!("{P}/meta/4/copy")));
}

// R100: the permission prompt, approve and deny
#[test]
fn permission_prompt() {
    let ask = Item::Approval {
        id: "a1".into(),
        tool: "Bash".into(),
        title: "pnpm test".into(),
        detail: None,
        plan: None,
        decision: None,
    };
    let mut h = mount(
        seeded(session(SessionStatus::Running, vec![user("go"), ask.clone()])),
        false,
    );
    assert!(has(&h, "Allow Bash?"));
    assert!(has(&h, "pnpm test"));
    assert!(has(&h, "Waiting for you"));
    for name in ["allow", "always", "deny"] {
        assert!(shown(&h, &format!("{P}/approval/a1/{name}")));
    }
    set_failure(&mut h, "old");
    h.click(&format!("{P}/approval/a1/allow"));
    assert_ne!(failure(&h), "old", "answer_approval was asked");
    set_failure(&mut h, "old");
    h.click(&format!("{P}/approval/a1/deny"));
    assert_ne!(failure(&h), "old");

    let mut decided = ask.clone();
    if let Item::Approval { decision, .. } = &mut decided {
        *decision = Some(Decision::Always);
    }
    Bridge::<AppState>::set(
        &mut h.state_mut().agents.session_view.live.q,
        session(SessionStatus::Running, vec![user("go"), decided]),
    );
    rerun(&mut h);
    assert!(has(&h, "Always allowed"));
    assert!(!shown(&h, &format!("{P}/approval/a1/allow")));

    Bridge::<AppState>::set(
        &mut h.state_mut().agents.session_view.live.q,
        session(SessionStatus::Closed, vec![user("go"), ask]),
    );
    rerun(&mut h);
    assert!(has(&h, "The session ended before this was answered"));

    let plan = Item::Approval {
        id: "a2".into(),
        tool: "ExitPlanMode".into(),
        title: String::new(),
        detail: None,
        plan: Some("1. Fix it".into()),
        decision: None,
    };
    Bridge::<AppState>::set(
        &mut h.state_mut().agents.session_view.live.q,
        session(SessionStatus::Running, vec![user("go"), plan]),
    );
    rerun(&mut h);
    assert!(has(&h, "Start on this plan?"));
    assert!(has(&h, "Start"));
    assert!(has(&h, "Keep planning"));
    assert!(!shown(&h, &format!("{P}/approval/a2/always")));
}

// R99, R103: an Agent step opens onto its subagent's conversation and closes again
#[test]
fn subagent_expanded_and_collapsed() {
    let mut agent = tool("t9", "Agent", "Audit", true);
    if let Item::Tool { detail, .. } = &mut agent {
        *detail = Some("Look for other callers".into());
    }
    let mut h = mount(seeded(session(SessionStatus::Idle, vec![user("go"), agent])), false);
    assert!(has(&h, "1 agent"));
    assert!(!has(&h, "Agent Audit"), "a finished run starts folded");
    h.click(&format!("{P}/steps/0.0"));
    frames(&mut h);
    click_text(&mut h, "Agent Audit");
    assert!(h.state().agents.session_view.open_steps.contains("t9"));
    assert!(has(&h, "Look for other callers"));
    h.settle();
    if sloppy_core::fixtures::enabled() {
        assert!(has(&h, "Nothing else uses"), "the fake subagent's text");
    }
    h.state_mut().agents.session_view.subagents.insert("t9".into(), None);
    rerun(&mut h);
    assert!(has(&h, "No conversation of its own to show"));
    h.state_mut().agents.session_view.subagents.insert(
        "t9".into(),
        Some(vec![
            user("prompt"),
            tool("n1", "Grep", "callers", true),
            Item::Text {
                text: "No other callers.".into(),
                refs: None,
            },
            Item::Notice {
                text: "Compacted".into(),
            },
        ]),
    );
    rerun(&mut h);
    assert!(shown(&h, "subagent/t9"));
    assert!(has(&h, "1 search"), "its steps through the parent's renderer");
    assert!(has(&h, "No other callers."));
    assert!(has(&h, "Compacted"));
    assert!(!has(&h, "prompt"), "the prompt is the step's own");

    frames(&mut h);
    click_text(&mut h, "Agent Audit");
    frames(&mut h);
    let sv = &h.state().agents.session_view;
    assert!(sv.open_steps.is_empty() && sv.subagents.is_empty());
    assert!(!shown(&h, "subagent/t9"));
}

// R104: the mode, model and effort pickers
#[test]
fn pickers_mode_model_effort() {
    let mut x = session(SessionStatus::Idle, vec![]);
    x.model = Some("opus".into());
    x.effort = Some(Effort::High);
    let h = mount(seeded(x.clone()), false);
    assert!(labelled(&h, "Permission mode, ⇧⇥ to switch"));
    assert!(labelled(&h, "Model") && labelled(&h, "Effort"));
    assert!(has(&h, "Opus") && has(&h, "High"));

    // a model Claude Code no longer offers stays a choice
    x.model = Some("sonnet-old".into());
    let h = mount(seeded(x), false);
    assert!(has(&h, "sonnet-old"));
    assert!(!labelled(&h, "Effort"));

    let opts = agent_pickers_options();
    assert_eq!(opts.0, ["sonnet-old", "Default model", "Opus"]);
    assert_eq!(opts.1, ["Default effort", "Low", "Medium", "High"]);
}

fn agent_pickers_options() -> (Vec<String>, Vec<String>) {
    use sloppy_app::ui::agents::pickers::{effort_options, model_options};
    let m = model_options(&models(), "sonnet-old")
        .into_iter()
        .map(|o| o.label)
        .collect();
    let e = effort_options(&[Effort::Low, Effort::High], Effort::Medium)
        .into_iter()
        .map(|o| o.label)
        .collect();
    (m, e)
}

// R104: Codex is asked as it's set up; no mode picker without `on_mode` (D5's)
#[test]
fn pickers_codex() {
    sloppy_core::init_for_tests();
    VIEW.set(Some(Rc::new(|s, cx| {
        agent_pickers(
            s,
            cx,
            PickersProps {
                repo: REPO.into(),
                mode: None,
                model: "default".into(),
                effort: Effort::Default,
                on_mode: None,
                on_model: Rc::new(|_: &mut AppState, _: &mut Tx, _| {}),
                on_effort: Rc::new(|_: &mut AppState, _: &mut Tx, _| {}),
                shortcut: false,
                provider: AgentProvider::Codex,
            },
        )
    })));
    let h = Headless::new(AppState::default(), view, (600.0, 200.0));
    assert!(has(&h, "Codex"));
    assert!(!labelled(&h, "Model") && !labelled(&h, "Permission mode"));
}

// R101: ⇧⇥ in the field cycles the mode; a plain ⇥ doesn't
#[test]
fn shift_tab_cycles_the_mode() {
    let mut h = mount(seeded(session(SessionStatus::Idle, vec![])), false);
    h.click("probe#field");
    set_failure(&mut h, "old");
    h.key("shift+tab");
    assert_ne!(failure(&h), "old", "change_mode(next_mode(Auto)) was asked");
    // its answer lands first, or it would overwrite the marker below
    h.settle();
    h.click("probe#field");
    set_failure(&mut h, "old");
    h.key("tab");
    assert_eq!(failure(&h), "old");
}

// R102: ⌘. stops the turn while running, only then
#[test]
fn cmd_dot_stops_while_running() {
    let mut h = mount(seeded(session(SessionStatus::Idle, vec![user("go")])), false);
    h.click("probe#field");
    set_failure(&mut h, "old");
    h.key("cmd+.");
    assert_eq!(failure(&h), "old", "idle: nothing to stop");

    let mut h = mount(seeded(session(SessionStatus::Running, vec![user("go")])), false);
    h.click("probe#field");
    set_failure(&mut h, "old");
    h.key("cmd+.");
    assert_ne!(failure(&h), "old", "stop_turn was asked");
}

// R98: subagents left in the background, one and several
#[test]
fn background_agents() {
    let task = |id: &str, d: &str| Task {
        id: id.into(),
        tool_use_id: Some(format!("tool-{id}")),
        description: d.into(),
        background: true,
        doing: Some("grep".into()),
    };
    let mut x = session(SessionStatus::Idle, vec![user("go")]);
    x.tasks = Some(vec![task("k1", "Audit")]);
    let mut h = mount(seeded(x.clone()), false);
    assert!(has(&h, "An agent in the background"));
    assert!(has(&h, "· Audit: grep"));
    assert!(shown(&h, &format!("{P}/stop/k1")));
    h.click(&format!("{P}/stop/k1"));
    assert!(h.state().agents.session_view.stopping.contains("k1"));

    x.tasks = Some(vec![task("k1", "Audit"), task("k2", "Docs")]);
    let h = mount(seeded(x), false);
    assert!(has(&h, "2 agents in the background"));
    assert!(has(&h, "Docs: grep"));
    assert!(shown(&h, &format!("{P}/stop/k2")));
}

// R97, R101: the busy banner, then "It's closed, send" echoes the message at once
#[test]
fn busy_banner_and_send() {
    let mut s = seeded(session(SessionStatus::Idle, vec![]));
    s.agents.session_view.busy = Some(150_000);
    s.agents.drafts.insert(ID.into(), "  hello agent  ".into());
    let mut h = mount(s, false);
    assert!(has(
        &h,
        "This session was used in another Claude Code 3 min ago and may still be open there."
    ));
    assert!(has(&h, "Fork and send") && has(&h, "It's closed, send"));
    h.click(&format!("{P}/busy/force"));
    let sv = &h.state().agents.session_view;
    assert!(sv.sending);
    assert_eq!(sv.outgoing.as_deref(), Some("hello agent"));
    assert!(!h.state().agents.drafts.contains_key(ID));
    assert!(has(&h, "hello agent"), "the optimistic echo");
    assert!(has(&h, "Working for"));
    h.settle();
    assert!(!h.state().agents.session_view.sending);

    h.state_mut().agents.session_view.busy = Some(1000);
    rerun(&mut h);
    assert!(has(&h, "less than a minute"));
    h.click(&format!("{P}/busy/cancel"));
    assert_eq!(h.state().agents.session_view.busy, None);
}

// R101: queued messages wait above the field, not in the transcript
#[test]
fn queued_messages() {
    let queued = Item::User {
        id: "u2".into(),
        text: "and the tests".into(),
        at: String::new(),
        queued: true,
        images: vec![],
    };
    let h = mount(seeded(session(SessionStatus::Running, vec![user("go"), queued])), false);
    assert!(shown(&h, &format!("{P}/queued")));
    assert!(has(&h, "Queued") && has(&h, "and the tests"));
}

// R97: the echo is given up after 10 s
#[test]
fn outgoing_times_out() {
    let mut s = seeded(session(SessionStatus::Idle, vec![]));
    s.agents.session_view.outgoing = Some("lost".into());
    s.agents.session_view.sent_at = sloppy_core::json::now_ms() - 11_000.0;
    let mut h = mount(s, false);
    assert!(session_view::poll(h.state_mut()));
    assert_eq!(h.state().agents.session_view.outgoing, None);
}

/// Another session in the same view: the composer's card and its pickers are the elements they were, whole on
/// every frame (nothing leaves, nothing fades in), and what's the session's own is new.
#[test]
fn another_session_keeps_the_composer_and_its_pickers() {
    const OTHER: &str = "00000000-0000-4000-8000-0000000000bb";
    let mut h = mount(seeded(session(SessionStatus::Idle, vec![user("hello")])), false);
    frames(&mut h);
    let whole = |h: &Headless<AppState>, pick: &dyn Fn(&rune::ElementInfo) -> bool, what: &str| {
        let found: Vec<_> = h.rt.elements().into_iter().filter(|e| pick(e)).collect();
        assert_eq!(found.len(), 1, "{what}: {} of them", found.len());
        assert!(
            !found[0].exiting && found[0].opacity > 0.99,
            "{what} is entering or leaving: {} exiting {} opacity {}",
            found[0].path,
            found[0].exiting,
            found[0].opacity
        );
    };
    let card = |e: &rune::ElementInfo| e.key.as_deref() == Some("agents/composer/card");
    let model = |e: &rune::ElementInfo| e.label.as_deref() == Some("Model");
    whole(&h, &card, "the card");
    whole(&h, &model, "the model picker");
    assert!(shown(&h, P), "the first session's scroller");
    VIEW.set(Some(Rc::new(|s, cx| {
        let p = SessionViewProps {
            id: OTHER.into(),
            ..props(false)
        };
        session_view(s, cx, p)
    })));
    for _ in 0..12 {
        rerun(&mut h);
        whole(&h, &card, "the card");
        whole(&h, &model, "the model picker");
    }
    assert!(shown(&h, &format!("agents/{OTHER}")), "the other session's scroller");
    assert!(!shown(&h, P), "the first session's is gone");
}

/// A message sent while the session's shown comes in at the foot of what scrolls, the transcript following
/// its end: on the page above the field that floats there, docked at the scroller's own foot.
#[test]
fn a_message_sent_comes_in_at_the_foot() {
    let long = (0..80).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n\n");
    let answer = Item::Text { text: long, refs: None };
    for (docked, prefix) in [(false, P.to_string()), (true, format!("chat-dock/{P}"))] {
        let before = session(SessionStatus::Idle, vec![user("hello"), answer.clone()]);
        let mut h = mount(seeded(before), docked);
        frames(&mut h);
        let rect = |h: &Headless<AppState>, key: &str| {
            let found = h.rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key));
            found.unwrap_or_else(|| panic!("{key} isn't shown")).rect
        };
        let after = session(
            SessionStatus::Running,
            vec![user("hello"), answer.clone(), user("and now?")],
        );
        Bridge::<AppState>::set(&mut h.state_mut().agents.session_view.live.q, after);
        for _ in 0..3 {
            rerun(&mut h);
        }
        frames(&mut h);
        let (view, turn) = (rect(&h, &prefix), rect(&h, &format!("{prefix}/turn/1")));
        // the column's 24 under the turn, and on the page the room kept for the field
        let room = if docked {
            0.0
        } else {
            rect(&h, &format!("{prefix}/foot-room"))[3]
        };
        let under = view[1] + view[3] - (turn[1] + turn[3]);
        assert!(
            (under - 24.0 - room).abs() < 1.0,
            "docked {docked}: {under} under the turn, room {room}"
        );
        assert!(turn[3] < 200.0, "docked {docked}: the turn is {} tall", turn[3]);
    }
}

/// A turn as it streams, step by step: (what happened, the session then).
fn story() -> Vec<(&'static str, Session)> {
    let think = |t: &str| Item::Thinking { text: t.into() };
    let say = |t: &str| Item::Text {
        text: t.into(),
        refs: None,
    };
    let done = |id: &str, name: &str, title: &str, out: &str| {
        let mut t = tool(id, name, title, true);
        if let Item::Tool { output, .. } = &mut t {
            *output = Some(out.into());
        }
        t
    };
    let run = |items: Vec<Item>| session(SessionStatus::Running, items);
    let u = || user("go");
    let (t1, t1d) = (
        || tool("t1", "Read", "src/a.ts", false),
        || done("t1", "Read", "src/a.ts", "const a = 1;"),
    );
    let (t2, t2d) = (
        || tool("t2", "Bash", "cargo test", false),
        || done("t2", "Bash", "cargo test", "ok"),
    );
    let (t3, t3d) = (
        || tool("t3", "Bash", "cargo clippy", false),
        || done("t3", "Bash", "cargo clippy", "ok"),
    );
    let th = "Let me look at the cart first, then the totals.";
    let part = "The cart adds the clip twice. ";
    let whole = "The cart adds the clip twice. It should add it once, in `src/a.ts`. ";
    vec![
        ("sent", run(vec![u()])),
        ("a thought starts", run(vec![u(), think("")])),
        ("the thought is written", run(vec![u(), think("Let me look")])),
        ("the thought is whole", run(vec![u(), think(th)])),
        ("a tool starts", run(vec![u(), think(th), t1()])),
        ("the tool is done", run(vec![u(), think(th), t1d()])),
        ("an empty thought", run(vec![u(), think(th), t1d(), think("")])),
        (
            "a second tool starts",
            run(vec![u(), think(th), t1d(), think(""), t2()]),
        ),
        (
            "the second tool is done",
            run(vec![u(), think(th), t1d(), think(""), t2d()]),
        ),
        (
            "a third starts",
            run(vec![u(), think(th), t1d(), think(""), t2d(), t3()]),
        ),
        (
            "the third is done",
            run(vec![u(), think(th), t1d(), think(""), t2d(), t3d()]),
        ),
        (
            "text starts",
            run(vec![u(), think(th), t1d(), think(""), t2d(), t3d(), say("")]),
        ),
        (
            "text is written",
            run(vec![u(), think(th), t1d(), think(""), t2d(), t3d(), say(part)]),
        ),
        (
            "text is whole",
            run(vec![u(), think(th), t1d(), think(""), t2d(), t3d(), say(whole)]),
        ),
        (
            "the turn ends",
            session(
                SessionStatus::Idle,
                vec![
                    u(),
                    think(th),
                    t1d(),
                    think(""),
                    t2d(),
                    t3d(),
                    say(whole),
                    Item::Turn {
                        duration_ms: Some(4000.0),
                        cost: None,
                        error: None,
                    },
                ],
            ),
        ),
    ]
}

/// A turn as it streams settles in place: nothing that stays is taken out and put back (it would fade out and
/// in) or dips, the run of steps stays open from its first step to its last, across the empty thoughts between
/// its tools, and folds once, when the answer starts.
#[test]
fn a_streaming_turn_settles_in_place() {
    let story = story();
    let mut h = mount(seeded(story[0].1.clone()), false);
    for _ in 0..30 {
        h.frame();
    }
    for (what, x) in story.into_iter().skip(1) {
        let before: Vec<String> = texts(&h);
        Bridge::<AppState>::set(&mut h.state_mut().agents.session_view.live.q, x);
        rerun(&mut h);
        let mut left: Vec<String> = Vec::new();
        for n in 0..40 {
            let now = texts(&h);
            for e in h.rt.elements() {
                // the working row's activity flies out and in as it changes, in its own place
                let Some(t) = e.text.filter(|t| !t.is_empty() && !t.starts_with('·')) else {
                    continue;
                };
                if e.exiting {
                    assert!(!now.contains(&t), "{what}, frame {n}: {t:?} was taken out and put back");
                    if !left.contains(&t) {
                        left.push(t);
                    }
                } else if before.contains(&t) {
                    assert!(e.opacity > 0.99, "{what}, frame {n}: {t:?} is at {}", e.opacity);
                }
            }
            h.frame();
        }
        let steps_left = left.iter().any(|t| t == "Bash cargo test");
        match what {
            "text is written" => assert!(steps_left, "the run folds as the answer starts: {left:?}"),
            "the turn ends" => assert_eq!(left.len(), 1, "the working row gives way to the turn's line: {left:?}"),
            _ => assert!(left.is_empty(), "{what}: {left:?} left"),
        }
    }
}

/// A run of steps pressed at the end of a transcript stays under the pointer as it opens and as it closes, docked
/// and on the agents page: what scrolls follows its end, and without the hold the line pressed moved by what it
/// opened (and, with room for the floating field under the transcript, jumped by what it closed and slid back).
#[test]
fn a_run_pressed_at_the_transcripts_end_stays_put() {
    let long: String = (0..60).map(|i| format!("Paragraph {i} of the answer.\n\n")).collect();
    let say = |text: &str| Item::Text {
        text: text.into(),
        refs: None,
    };
    let items = vec![
        user("go"),
        say(&long),
        tool("t1", "Bash", "cargo test", true),
        tool("t2", "Bash", "cargo clippy", true),
        tool("t3", "Bash", "cargo fmt", true),
        say("Done with it."),
        Item::Turn {
            duration_ms: Some(4000.0),
            cost: None,
            error: None,
        },
    ];
    for docked in [true, false] {
        let mut h = mount(seeded(session(SessionStatus::Idle, items.clone())), docked);
        for _ in 0..60 {
            h.frame();
        }
        let key = if docked {
            format!("chat-dock/{P}/steps/0.0")
        } else {
            format!("{P}/steps/0.0")
        };
        let top = |h: &Headless<AppState>| {
            let all = h.rt.elements();
            let at = |e: &rune::ElementInfo| e.rect[1];
            let toggle = all.iter().find(|e| e.key.as_deref() == Some(key.as_str())).map(at);
            let under = all.iter().find(|e| e.text.as_deref() == Some("Done with it.")).map(at);
            (toggle.expect("the run's line"), under.expect("the text under it"))
        };
        let (toggle, closed) = top(&h);
        for (pressed, opens) in [("opened", true), ("closed", false)] {
            let before = top(&h).1;
            h.click(&key);
            for n in 0..90 {
                h.frame();
                let (now, under) = top(&h);
                assert_eq!(now, toggle, "docked {docked}, {pressed}, frame {n}");
                // what's under it moves the one way, never past where it started or will end
                let (lo, hi) = if opens { (before, f32::MAX) } else { (closed, before) };
                assert!(
                    under >= lo - 0.5 && under <= hi + 0.5,
                    "docked {docked}, {pressed}, frame {n}: {under}"
                );
            }
        }
        assert!((top(&h).1 - closed).abs() < 0.5, "docked {docked}: closed again");
    }
}

/// While the agent's working, a run pressed at the transcript's end isn't held: the transcript keeps following
/// its end, where what's written comes in, and the run's line gives way instead.
#[test]
fn a_run_pressed_while_working_leaves_the_end_followed() {
    let long: String = (0..60).map(|i| format!("Paragraph {i} of the answer.\n\n")).collect();
    let items = vec![
        user("go"),
        Item::Text { text: long, refs: None },
        tool("t1", "Bash", "cargo test", true),
        tool("t2", "Bash", "cargo clippy", true),
        Item::Text {
            text: "Now the rest of it.".into(),
            refs: None,
        },
    ];
    let mut h = mount(seeded(session(SessionStatus::Running, items)), true);
    for _ in 0..240 {
        h.frame();
    }
    let key = format!("chat-dock/{P}/steps/0.0");
    let top = |h: &Headless<AppState>, key: &str| {
        let all = h.rt.elements();
        all.iter()
            .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
            .map(|e| e.rect[1])
    };
    let (run, end) = (top(&h, &key).unwrap(), top(&h, "working").unwrap());
    h.click(&key);
    for n in 0..90 {
        h.frame();
        assert_eq!(top(&h, "working"), Some(end), "frame {n}: the end stays where it is");
        if n == 0 {
            let at = top(&h, &key).unwrap();
            assert!(
                at < run && at > run - 20.0,
                "the run's line eases up, it doesn't jump: {run} to {at}"
            );
        }
    }
    assert!(
        top(&h, &key).unwrap() < run - 20.0,
        "the run's line moved up by what it opened"
    );
}

fn rect(h: &Headless<AppState>, key: &str) -> [f32; 4] {
    let r = &h.find_key(key).unwrap_or_else(|| panic!("no {key}"))["rect"];
    std::array::from_fn(|i| r[i].as_f64().unwrap() as f32)
}

/// A screenshot on the clipboard, `w`×`h`.
fn screenshot(w: u32, h: u32) -> rune::ClipboardContent {
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image::RgbaImage::new(w, h))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let image = rune::clipboard::ClipboardImage::from_png(png.into_inner()).unwrap();
    rune::ClipboardContent::new("").with_image(image)
}

/// A pasted image waits over the field, kept as a file, until sent with the message; enough of them wrap, and the
/// field stays under them, in the card.
#[test]
fn pasted_images_wait_over_the_field_and_go_with_the_message() {
    let mut h = mount(seeded(session(SessionStatus::Idle, vec![user("hello")])), false);
    let field = format!("{P}#field");
    // a press doesn't reach the field here (GAP(D8-WP10-2)): it's focused as its state asks
    let focus = |h: &mut Headless<AppState>| {
        h.rt.update(|s: &mut AppState, _: &mut Tx| s.agents.session_view.field.focus());
        frames(h);
    };
    focus(&mut h);
    for _ in 0..20 {
        h.rt.paste_content(screenshot(40, 30));
        h.frame();
    }
    // kept off the UI thread; the room over the field opens as they come
    h.settle();
    frames(&mut h);
    let bag = Bag::Agent(ID.into());
    let images = h.state().images.of(&bag).to_vec();
    assert_eq!(images.len(), 20);
    assert!(images.iter().all(|p| std::path::Path::new(p).is_file()));
    assert!(!h.state().agents.drafts.contains_key(ID), "nothing pasted as text");

    let name = |p: &str| std::path::Path::new(p).file_name().unwrap().to_string_lossy().into_owned();
    let (first, last) = (&images[0], &images[19]);
    let card = rect(&h, "agents/composer/card");
    let [_, top, _, _] = rect(&h, &format!("{P}/images/{}", name(first)));
    let [_, low, _, low_h] = rect(&h, &format!("{P}/images/{}", name(last)));
    let [_, f_y, _, f_h] = rect(&h, &field);
    assert!(low > top, "twenty wrap onto another row");
    assert!(f_y >= low + low_h, "the field under the images");
    assert!(card[1] <= top && f_y + f_h <= card[1] + card[3], "all in the card");

    // its × takes one away, file and all
    h.click(&format!("{P}/images/{}/remove", name(first)));
    let left = h.state().images.of(&bag).to_vec();
    assert_eq!(left.len(), 19);
    assert!(!left.contains(first) && !std::path::Path::new(first).exists());
    assert!(!shown(&h, &format!("{P}/images/{}", name(first))));

    focus(&mut h);
    h.type_text("what's this");
    h.key("cmd+enter");
    let sv = &h.state().agents.session_view;
    assert_eq!(sv.outgoing.as_deref(), Some("what's this"));
    assert_eq!(sv.outgoing_images, left);
    assert!(h.state().images.of(&bag).is_empty(), "the field's images went with it");
    assert!(shown(&h, "user-message/images"), "over the message sent");
    assert!(!shown(&h, &format!("{P}/images")));
}

/// A message sent with images shows them over it.
#[test]
fn a_message_shows_its_images() {
    let mut with = user("look");
    if let Item::User { images, .. } = &mut with {
        *images = vec!["/nowhere/a.png".into()];
    }
    let h = mount(seeded(session(SessionStatus::Idle, vec![with])), false);
    assert!(shown(&h, "user-message/images"));
    assert!(has(&h, "look"));
}

/// A PNG file to drop or pick.
fn png_file(name: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("sloppy-drop-{}-{name}", std::process::id()));
    image::DynamicImage::ImageRgba8(image::RgbaImage::new(30, 20)).save(&path).unwrap();
    path
}

/// Image files dropped on the card, or picked with its button, wait over the field; a file of another kind isn't
/// taken. Images alone send, and a press on one opens it.
#[test]
fn images_dropped_or_picked_send_alone() {
    let mut h = mount(seeded(session(SessionStatus::Idle, vec![user("hello")])), false);
    let bag = Bag::Agent(ID.into());
    let [x, y, w, hh] = rect(&h, "agents/composer/card");
    let notes = std::env::temp_dir().join("notes.pdf");
    h.rt.drop_files(vec![png_file("a.png"), notes], Some((x + w / 2.0, y + hh / 2.0)));
    h.frame();
    h.settle();
    assert_eq!(h.state().images.of(&bag).len(), 1, "the PDF isn't taken");

    h.click(&format!("{P}/add-image"));
    let (kind, options) = h.rt.file_dialog().expect("the picker");
    assert_eq!(kind, rune::FileDialogKind::Open);
    assert!(options.filters.iter().any(|(_, ext)| ext.contains(&"png".to_string())));
    h.rt.resolve_file_dialog(Some(png_file("b.png"))).unwrap();
    h.frame();
    h.settle();
    frames(&mut h);
    let images = h.state().images.of(&bag).to_vec();
    assert_eq!(images.len(), 2);

    let name = std::path::Path::new(&images[0]).file_name().unwrap().to_string_lossy().into_owned();
    h.click(&format!("{P}/images/{name}/open"));
    assert_eq!(h.state().images.opened.as_deref(), Some(images[0].as_str()));

    // nothing typed: ⌘↵ sends them
    h.rt.update(|s: &mut AppState, _: &mut Tx| s.agents.session_view.field.focus());
    frames(&mut h);
    h.key("cmd+enter");
    let sv = &h.state().agents.session_view;
    assert_eq!(sv.outgoing.as_deref(), Some(""));
    assert_eq!(sv.outgoing_images, images);
}
