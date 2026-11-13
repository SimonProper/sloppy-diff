//! owner: D2-WP6 — 20 §9.7 (NEW goldens). Re-run against the old app under Node; see
//! gaps/D2-WP6.md and gaps/orb-theme.md.

use sloppy_app::ui::visual::anim::rain_orb::{Circle, Engine, OrbOpts, OrbState, draw_static};

fn near(a: f64, b: f64, eps: f64) -> bool {
    (a - b).abs() <= eps
}

fn sums(c: &[Circle]) -> [f64; 3] {
    let sum = |f: fn(&Circle) -> f64| c.iter().map(f).sum::<f64>();
    [sum(|c| c.alpha), sum(|c| c.x), sum(|c| c.s)]
}

// ---------------------------------------------------------------- RainOrb static frames
// The rain blob's still frame, re-run under Node from the blob path of 1548510's orbMorph.ts
// (`drawStatic`: T = 1.3, yaw .6, no drops).

#[test]
fn orb_static_28() {
    let c = draw_static(&OrbState::new(28.0));
    assert_eq!(c.len(), 180);
    let [a, x, s] = sums(&c);
    assert!(near(a, 38.5077, 5e-4) && near(x, 2522.4964, 5e-3) && near(s, 177.7352, 5e-4));
    assert!(near(c[0].x, 14.7115, 5e-4) && near(c[0].y, 6.0758, 5e-4) && !c[0].round);
}

#[test]
fn orb_static_96() {
    let c = draw_static(&OrbState::new(96.0));
    assert_eq!(c.len(), 900);
    let [a, x, s] = sums(&c);
    assert!(near(a, 192.4918, 5e-4) && near(x, 43235.8367, 5e-3) && near(s, 1084.7768, 5e-4));
    assert!(near(c[0].alpha, 0.2517, 5e-4) && near(c[0].s, 1.2965, 5e-4));
}

#[test]
fn orb_ripples_brighten_and_it_turns() {
    use sloppy_app::ui::visual::anim::rain_orb::{Rng, draw};
    let mut st = OrbState::new(28.0);
    let mut rng = Rng::new(7);
    st.step(0.0, 0.0, &mut rng);
    assert_eq!(st.drops.len(), 1, "a drop from the first frame");
    let dry = sums(&draw(
        &OrbState {
            drops: vec![],
            ..st.clone()
        },
        0.5,
    ))[0];
    assert!(sums(&draw(&st, 0.5))[0] > dry + 1.0, "the ripple lights dots");
    st.step(1.0, 1.0, &mut rng);
    assert!(near(st.yaw, 0.45, 1e-12), "spins .45 rad/s");
}

// ---------------------------------------------------------------- RainOrb engine

fn opts(active: bool) -> OrbOpts {
    OrbOpts {
        size: 20.0,
        dpr: 1.0,
        fps: 30,
        color: rune::Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        },
        reduced: false,
        active,
    }
}

#[test]
fn engine_renders_at_the_fps_threshold() {
    let mut e = Engine::default();
    e.add(1, opts(true));
    assert_eq!(e.get(1).unwrap().renders, 1, "add renders once");
    for now in [0.0, 16.0] {
        assert!(e.tick(now));
        assert_eq!(e.get(1).unwrap().renders, 1, "no render at {now}");
    }
    e.tick(33.0); // 33 ≥ 1000/30 − 2
    assert_eq!(e.get(1).unwrap().renders, 2);
    assert!(near(e.get(1).unwrap().t, 0.033, 1e-12));
}

#[test]
fn engine_clamps_a_hitch() {
    let mut e = Engine::default();
    e.add(1, opts(true));
    e.tick(1000.0);
    e.tick(1500.0);
    assert!(near(e.get(1).unwrap().t, 0.1, 1e-12));
}

#[test]
fn engine_inactive_orbs_stand_still() {
    let mut e = Engine::default();
    e.add(1, opts(false));
    assert!(!e.tick(0.0), "nothing animates: the loop dies");
    assert!(!e.tick(100.0));
    let o = e.get(1).unwrap();
    assert_eq!((o.t, o.renders), (0.0, 1));
}
