//! owner: D2-WP6 — 20 §7.10–7.11 states, Headless: running, paused, colour change, reduced
//! motion, unmounted and idle for RainOrb. One test: the anim state is process-wide, and the thread stays off (`manual`),
//! so frames are driven by `tick_at`.

use rune::{Color, Cx, El, col};
use serde_json::Value;
use sloppy_app::testing::Headless;
use sloppy_app::ui::visual::anim::thread::{self, tick_at};
use sloppy_app::ui::visual::*;

#[derive(Default)]
struct St {
    orb: bool,
    paused: bool,
    color: Option<Color>,
}

fn view(s: &St, cx: &mut Cx<St>) -> El {
    // what the root view does once per frame (GAP D2-WP6-1)
    anim::set_reduced_motion(cx.is_reduced_motion());
    let mut root = col();
    if s.orb {
        let mut p = RainOrbProps {
            size: 20.0,
            paused: s.paused,
            ..Default::default()
        };
        if let Some(c) = s.color {
            p.color = c;
        }
        root = root.child(rain_orb(p).key("orb"));
    }
    root.w(400.0)
}

fn orb() -> Option<(f64, u32, bool)> {
    thread::with(|a| a.orbs.orbs.first().map(|(_, o)| (o.t, o.renders, o.opts.reduced)))
}

/// A state change, as an event handler makes it (the view runs again).
fn set(h: &mut Headless<St>, f: impl FnOnce(&mut St) + Send + 'static) {
    h.updates().update(move |s, _| f(s));
    h.frame();
}

/// Rune keeps a removed element for its exit fade (~0.3 s), and the mount token with it.
fn settle_exit(h: &mut Headless<St>) {
    for _ in 0..60 {
        h.frame();
    }
}

fn rect(h: &Headless<St>, key: &str) -> [f32; 4] {
    let e: Value = h.find_key(key).unwrap_or_else(|| panic!("no {key}"));
    let r: Vec<f32> = e["rect"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap() as f32)
        .collect();
    [r[0], r[1], r[2], r[3]]
}

#[test]
fn animation_states() {
    thread::manual();
    let mut h = Headless::new(St::default(), view, (400.0, 600.0));

    // idle: nothing mounted, the loop sleeps
    assert!(!tick_at(0.0));
    assert!(orb().is_none());

    // running: an img labelled "Working", 20×20, advancing on its own clock
    set(&mut h, |s| s.orb = true);
    let e = h.find_key("orb").unwrap();
    assert_eq!(
        (e["role"].as_str(), e["label"].as_str()),
        (Some("img"), Some("Working"))
    );
    assert_eq!(&rect(&h, "orb")[2..], &[20.0, 20.0]);
    assert_eq!(orb().unwrap(), (0.0, 1, false), "added: rendered once");
    assert!(tick_at(1000.0));
    assert!(tick_at(1040.0));
    let (t, renders, _) = orb().unwrap();
    assert!((t - 0.04).abs() < 1e-9 && renders == 2, "{t} {renders}");
    thread::with(|a| assert_eq!(a.orbs.orbs[0].1.pixels.size(), (40, 40), "dpr 2"));

    // the view re-running keeps the same orb
    set(&mut h, |s| {
        s.color = Some(Color {
            r: 1.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        })
    });
    let (t2, renders, _) = orb().unwrap();
    assert_eq!(t2, t, "same orb after a re-run");
    assert_eq!(renders, 3, "a colour change re-renders once");

    // paused: frozen on its frame, the loop stops
    set(&mut h, |s| s.paused = true);
    assert!(!tick_at(2000.0));
    assert_eq!(orb().unwrap().0, t);
    set(&mut h, |s| s.paused = false);
    assert!(tick_at(2100.0));

    // reduced motion: the still frame, drawn once; nothing animates
    h.rt.set_system_reduced_motion(true);
    h.frame();
    let (t, renders, reduced) = orb().unwrap();
    assert!(reduced);
    assert!(!tick_at(3000.0) && !tick_at(3100.0));
    assert_eq!(orb().unwrap(), (t, renders, true));
    h.rt.set_system_reduced_motion(false);
    h.frame();
    assert_eq!(orb().unwrap().1, renders + 1, "leaving reduced motion re-renders");

    // unmounted: dropped at the next frame of the thread
    set(&mut h, |s| s.orb = false);
    settle_exit(&mut h);
    assert!(!tick_at(4000.0));
    assert!(orb().is_none(), "unmounted orb is dropped");
}

#[test]
fn orb_draws() {
    use sloppy_app::ui::visual::anim::rain_orb::{OrbState, draw_static, raster as orb_raster};
    let t = Theme::light();
    let orb = orb_raster(&draw_static(&OrbState::new(28.0)), 28.0, 56, t.fg);
    assert_eq!(orb.len(), 56 * 56 * 4);
    assert!(orb.chunks(4).any(|p| p[3] > 150) && orb.chunks(4).any(|p| p[3] == 0));
}
