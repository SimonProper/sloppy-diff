//! The factory's overview on fixtures (`ui/agents/factory.rs`): the fake `start_flow` gives a flow whose spec is
//! written, and `approve_flow` one that's built, checked and reviewed, with the fixture session and a finding.

use serde_json::Value;
use sloppy_agents::fake::SESSION;
use sloppy_app::AppState;
use sloppy_app::bridge::Bridge;
use sloppy_app::nav::{Location, Route};
use sloppy_app::testing::Headless;
use sloppy_app::ui::shell::router::window_key;
use sloppy_app::ui::shell::{Nav, root};

fn boot(repo: &str) -> Headless<AppState> {
    sloppy_core::init_for_tests();
    sloppy_core::fixtures::enable();
    let mut h = Headless::new(AppState::default(), root, (1440.0, 900.0));
    h.rt.on_key = Some(window_key);
    let b = Bridge::for_test(h.updates());
    let p = b.clone();
    h.state_mut().shell.connect(b, || true);
    let mut h = h.with_pending(move || p.pending());
    let mut to = Location::new(Route::Agents);
    to.set("repo", repo);
    h.updates().update(move |s, tx| {
        let b = s.shell.bridge().clone();
        s.shell.navigate(to, Nav::default(), &b, tx);
    });
    settle(&mut h);
    h
}

fn settle(h: &mut Headless<AppState>) {
    for _ in 0..4 {
        h.settle();
        for _ in 0..5 {
            h.frame();
        }
    }
}

fn rect(e: &Value) -> [f64; 4] {
    let r = e["rect"].as_array().expect("a rect");
    [0, 1, 2, 3].map(|i| r[i].as_f64().unwrap())
}

#[test]
fn a_flow_is_started_approved_and_removed() {
    let mut h = boot("/factory-start");
    h.click("agents-page/factory");
    settle(&mut h);
    assert!(h.state().shell.location().has("factory"));
    // with no flow, what a flow is
    assert!(h.find_key("factory/empty").is_some());

    // long enough to truncate: what says where it is, and its actions, keep their place in the card
    let request = "Rename the worktree strip's chooser and everything that reads it ".repeat(6);
    h.type_text(&request);
    h.key("cmd+enter");
    settle(&mut h);
    assert!(h.state().agents.failure.is_empty(), "{}", h.state().agents.failure);
    assert!(h.find_key("factory/empty").is_none());
    let flows = h.state().agents.factory.flows.q.current.clone().expect("the flows");
    let key = format!("factory/flow/{}", flows[0].id);
    let inside = |h: &Headless<AppState>, parts: &[&str]| {
        let card = rect(&h.find_key(&key).expect("the flow's card"));
        assert!(card[2] <= 768.0, "the card keeps to the page column: {card:?}");
        for part in parts {
            let r = rect(&h.find_key(&format!("{key}/{part}")).unwrap_or_else(|| panic!("{part}")));
            let within = r[0] >= card[0] && r[0] + r[2] <= card[0] + card[2] && r[1] + r[3] <= card[1] + card[3];
            assert!(r[2] > 0.0 && within, "{part} {r:?} in {card:?}");
        }
    };
    let top = |h: &Headless<AppState>, part: &str| rect(&h.find_key(&format!("{key}/{part}")).expect("a part"))[1];
    // the fake's spec is written already: it's yours to approve, the request and the spec under what there is
    // to press
    assert!(h.find_text("Spec ready for your approval").is_some());
    inside(&h, &["status", "approve", "revise", "forget", "request", "spec-text"]);
    assert!(top(&h, "approve") < top(&h, "request") && top(&h, "request") < top(&h, "spec-text"));
    assert!(h.find_key(&format!("{key}/review")).is_none());
    // the fixture's spec is longer than a card shows: its end is a press away, and the card holds it
    assert!(h.find_text("No other caller").is_none());
    h.click(&format!("{key}/spec-text/whole"));
    settle(&mut h);
    assert!(h.find_text("No other caller").is_some());
    inside(&h, &["approve", "forget", "spec-text"]);
    assert!(h.find_text("Show less").is_some());

    // approved, the fake has it built, checked and reviewed at once, one finding left for you
    h.click(&format!("{key}/approve"));
    settle(&mut h);
    assert!(h.state().agents.failure.is_empty(), "{}", h.state().agents.failure);
    assert!(h.find_text("Ready for your review, 1 finding unfixed").is_some());
    assert!(h.find_text("shows as NaN").is_some());
    // a review that left a finding isn't ticked
    assert!(h.find_text("! Review").is_some() && h.find_text("✓ Checks").is_some());
    inside(&h, &["status", "open", "review", "spec", "forget", "findings"]);
    // its spec is put away now, a press away, and showing it doesn't move the button pressed
    assert!(h.find_key(&format!("{key}/spec-text")).is_none());
    let before = top(&h, "spec");
    h.click(&format!("{key}/spec"));
    settle(&mut h);
    inside(&h, &["spec-text", "findings"]);
    assert_eq!(top(&h, "spec"), before);

    h.click(&format!("{key}/open"));
    settle(&mut h);
    assert_eq!(h.state().shell.location().get("session"), Some(SESSION));
    assert!(!h.state().shell.location().has("factory"));

    h.click("agents-page/factory");
    settle(&mut h);
    h.click(&format!("{key}/forget"));
    settle(&mut h);
    assert!(h.find_key("factory/empty").is_some());
}

#[test]
fn revising_puts_the_request_back_in_the_field() {
    let mut h = boot("/factory-revise");
    h.click("agents-page/factory");
    settle(&mut h);
    h.type_text("Clamp the total");
    h.key("cmd+enter");
    settle(&mut h);
    assert_eq!(h.state().agents.factory.field.value(), "");
    let flows = h.state().agents.factory.flows.q.current.clone().expect("the flows");
    h.click(&format!("factory/flow/{}/revise", flows[0].id));
    settle(&mut h);
    assert_eq!(h.state().agents.factory.field.value().trim(), "Clamp the total");
    assert!(h.find_key("factory/empty").is_some());
}
