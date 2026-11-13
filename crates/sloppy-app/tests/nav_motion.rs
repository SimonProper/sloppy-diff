//! Agents ⇄ Diff swaps the page at once: the mode bar and the left rail's frame show no enter motion, and the
//! mode bar's pill slides from where it last sat (upstream 14b7c33). UI-fixes 2026-11-12, nav motion.

use std::time::Duration;

use rune::{ElementInfo, Tx};
use sloppy_app::AppState;
use sloppy_app::bridge::Bridge;
use sloppy_app::nav::{Location, Route};
use sloppy_app::testing::Headless;
use sloppy_app::ui::shell::{Nav, root};

const REPO: &str = "/nav-motion";

fn go(h: &mut Headless<AppState>, route: Route) {
    let mut to = Location::new(route);
    to.set("repo", REPO);
    h.updates().update(move |s: &mut AppState, tx: &mut Tx| {
        let b = s.shell.bridge().clone();
        s.shell.navigate(to, Nav::default(), &b, tx);
    });
}

fn live(h: &Headless<AppState>, pick: impl Fn(&str, &str) -> bool) -> Vec<ElementInfo> {
    h.rt.elements()
        .into_iter()
        .filter(|e| !e.exiting && e.key.as_deref().is_some_and(|k| pick(k, &e.path)))
        .collect()
}

/// The mode bar's options and pill.
fn mode_bar(h: &Headless<AppState>) -> Vec<ElementInfo> {
    live(h, |k, path| {
        k.starts_with("seg-") && (path.contains("/page-mode-bar/") || path.contains("/agents-page/bar/"))
    })
}

fn pill_x(h: &Headless<AppState>) -> Option<f32> {
    mode_bar(h)
        .iter()
        .find(|e| e.key.as_deref().is_some_and(|k| k.ends_with("/pill")))
        .map(|e| e.rect[0])
}

/// The left rail's frame: SidebarLayout's root, its aside and the resize divider.
fn rail(h: &Headless<AppState>) -> Vec<(String, [f32; 4])> {
    live(h, |k, _| {
        (k.starts_with("sidebar/") && (k.ends_with("-width") || k.ends_with("/aside"))) || k.starts_with("resize/")
    })
    .into_iter()
    .map(|e| {
        let still = e.opacity == 1.0 && e.scale == 1.0 && !e.moving;
        assert!(
            still,
            "the rail's frame moves: {} {} {} {}",
            e.path, e.opacity, e.scale, e.moving
        );
        (e.path, e.rect)
    })
    .collect()
}

/// The mode bar's check on one frame: nothing in it fades or scales in.
fn mode_bar_still(h: &Headless<AppState>, what: &str, i: usize) {
    for e in mode_bar(h) {
        let still = e.opacity == 1.0 && e.scale == 1.0;
        assert!(
            still,
            "{what}, frame {i}: the mode bar enters: {} {}",
            e.path, e.opacity
        );
    }
}

/// Diff, then Agents, Diff and Agents again (its data in hand by then), running `check` on each of the 60 frames
/// after every switch while the fixture feeds answer. Returns the pill's x before the last switch, one frame
/// after it, and at rest.
fn switches(check: impl Fn(&Headless<AppState>, &str, usize, &mut Option<Vec<(String, [f32; 4])>>)) -> [f32; 3] {
    sloppy_core::init_for_tests();
    sloppy_core::fixtures::enable();
    let mut h = Headless::new(AppState::default(), root, (1440.0, 900.0));
    h.rt.poll = Some(sloppy_app::ui::shell::router::poll);
    let b = Bridge::for_test(h.updates());
    let p = b.clone();
    h.state_mut().shell.connect(b, || true);
    let mut h = h.with_pending(move || p.pending());
    go(&mut h, Route::Diff);
    h.settle();
    for _ in 0..180 {
        h.frame();
    }
    let hold = |h: &mut Headless<AppState>, what: &str| {
        let mut seen = None;
        for i in 0..60 {
            h.frame();
            check(h, what, i, &mut seen);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(
            !mode_bar(h).is_empty() && !rail(h).is_empty(),
            "{what}: the page wasn't built"
        );
    };
    go(&mut h, Route::Agents);
    hold(&mut h, "to Agents");
    go(&mut h, Route::Diff);
    hold(&mut h, "back to Diff");
    let from = pill_x(&h).expect("Diff's pill");
    go(&mut h, Route::Agents);
    h.frame();
    let start = pill_x(&h).expect("Agents' pill");
    hold(&mut h, "to Agents again");
    [from, start, pill_x(&h).unwrap()]
}

/// (1) The mode bar doesn't enter, and its pill slides from where it last sat (upstream 14b7c33).
#[test]
fn switching_routes_keeps_the_mode_bar_and_slides_its_pill() {
    let [from, start, to] = switches(|h, what, i, _| mode_bar_still(h, what, i));
    // one frame in, it's still near where it sat (a remount without the slide starts at `to`)
    let near = (start - from).abs() < (from - to).abs() / 4.0;
    assert!(
        from != to && near,
        "the pill didn't slide from {from} (started at {start}, to {to})"
    );
}

/// (2) The left rail's frame holds still: only its contents swap.
#[test]
fn switching_routes_keeps_the_rail_frame_still() {
    switches(|h, what, i, seen| {
        let now = rail(h);
        if !now.is_empty() {
            assert_eq!(
                *seen.get_or_insert_with(|| now.clone()),
                now,
                "{what}, frame {i}: the rail's frame moved"
            );
        }
    });
}

/// (3) The real app (its own poll, the fixture, Rune's trace): over Diff → Agents → Diff → Agents, the mode bar's pill
/// never flies over the window (a `matched` flight is a `travel` track, drawn above everything), and each page's
/// pill starts where the last one sat and slides to its option in the control's own layer, under the labels.
#[test]
fn the_pill_slides_under_the_labels() {
    let dir = std::env::temp_dir().join(format!("sloppy-pill-z-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (script, trace) = (dir.join("script.json"), dir.join("trace.jsonl"));
    // the mode bar's Agents and Uncommitted options
    let taps = r#"[{"t":10,"type":"tap","x":48,"y":70},{"t":12,"type":"tap","x":127,"y":70},{"t":14,"type":"tap","x":48,"y":70}]"#;
    std::fs::write(&script, taps).unwrap();
    let ran = std::process::Command::new(env!("CARGO_BIN_EXE_sloppy-diff"))
        .args([
            "--fixture",
            "--trace-all",
            "--start",
            "9.9",
            "--frames",
            "330",
            "--size",
            "1440x900",
        ])
        .arg("--script")
        .arg(&script)
        .arg("--trace")
        .arg(&trace)
        .env("HOME", &dir)
        .env("RUNE_GPU_BACKEND", "wgpu")
        .env_remove("REPO")
        .output()
        .unwrap();
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    // the mode bar's pill ids (one per page; a page's pill keeps its id when mounted again)
    let mut ids = Vec::new();
    // the pill's drawn x frame by frame from the first switch on, one run per page it's on
    let mut runs: Vec<(u64, Vec<f64>)> = Vec::new();
    for line in std::fs::read_to_string(&trace).unwrap().lines() {
        let v: serde_json::Value = serde_json::from_str(line).unwrap();
        for m in v["m"].as_array().into_iter().flatten() {
            let name = m["nm"].as_str().unwrap_or_default();
            if name.ends_with("/pill") && (name.contains("/page-mode-bar/") || name.contains("/agents-page/bar/")) {
                ids.push(m["id"].as_u64().unwrap());
            }
        }
        for tk in v["tk"].as_array().into_iter().flatten() {
            let pill = tk[0].as_u64().is_some_and(|id| ids.contains(&id));
            assert!(
                !(pill && tk[1] == "travel"),
                "t={}: the pill flies over the window",
                v["t"]
            );
        }
        if v["t"].as_f64().unwrap_or(0.0) < 9900.0 {
            continue;
        }
        for e in v["e"].as_array().into_iter().flatten() {
            let Some(id) = e[0].as_u64().filter(|id| ids.contains(id)) else {
                continue;
            };
            let x = e[1].as_f64().unwrap();
            match runs.last_mut() {
                Some((at, xs)) if *at == id => xs.push(x),
                _ => runs.push((id, vec![x])),
            }
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
    // each page's pill starts where the last page's sat and slides to its own option
    assert!(runs.len() >= 3, "{runs:?}");
    for pair in runs.windows(2) {
        let (sat, now) = (*pair[0].1.last().unwrap(), &pair[1].1);
        let (start, end) = (now[0], *now.last().unwrap());
        let slid = (start - sat).abs() < 1.0 && (end - sat).abs() > 20.0 && now.len() > 5;
        assert!(slid, "from {sat}: {now:?}");
    }
}
