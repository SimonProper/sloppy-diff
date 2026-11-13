//! owner: D2-WP6 — 20 §7.10: RainOrb (orb-theme: the morph orb's rain blob, 1548510)
//! A wobbling, turning sphere of dots that raindrops ripple across, in its host's text colour,
//! drawn from the first frame (no intro cloud; the morph shapes are not ported). The core is
//! pure math; the engine (rainOrbEngine) is driven by the anim thread, which draws into the
//! orb's `Pixels`. A still frame under reduced motion.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};

use rune::{Color, El, Pixels, el};

use crate::ui::visual::anim::thread;
use crate::ui::visual::current::t;

/// 20 §7.10. Defaults: size 64, not paused, 30 fps, "Working", `fg`.
#[derive(Debug, Clone, PartialEq)]
pub struct RainOrbProps {
    /// 28 (the working row) and 96 (GuideRunning) are what the app uses
    pub size: f32,
    pub paused: bool,
    /// 30 or 60
    pub fps: u32,
    pub label: String,
    /// currentColor of the host
    pub color: Color,
}

impl Default for RainOrbProps {
    fn default() -> Self {
        RainOrbProps {
            size: 64.0,
            paused: false,
            fps: 30,
            label: "Working".into(),
            color: t().fg,
        }
    }
}

// ---------------------------------------------------------------- core

pub type Vec3 = [f64; 3];

const LIFE: f64 = 2.2;
/// the old app's morph-orb defaults, blob state only (1548510 `DEFAULT_SETTINGS`)
const WOBBLE: f64 = 0.11;
const RAIN_RATE: f64 = 1.8;
const SPIN: f64 = 0.45;
const PITCH: f64 = 0.3;

#[derive(Debug, Clone, Copy)]
pub struct Drop {
    /// object space, so the ripple stays on the surface as the blob turns
    pub v: Vec3,
    pub t0: f64,
}

/// The rain blob: a wobbling, slowly turning sphere of dots that raindrops ripple across.
#[derive(Debug, Clone)]
pub struct OrbState {
    pub size: f64,
    pub points: Vec<Vec3>,
    pub drops: Vec<Drop>,
    pub next_spawn: f64,
    pub yaw: f64,
}

/// One filled dot of the old canvas: centre, side (or diameter when `round`) and `globalAlpha`,
/// in CSS px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Circle {
    pub x: f64,
    pub y: f64,
    pub s: f64,
    pub alpha: f64,
    pub round: bool,
}

pub fn fibonacci_sphere(n: usize) -> Vec<Vec3> {
    let ga = std::f64::consts::PI * (3.0 - 5f64.sqrt());
    (0..n)
        .map(|i| {
            let y = 1.0 - (2.0 * (i as f64 + 0.5)) / n as f64;
            let r = (1.0 - y * y).sqrt();
            let th = i as f64 * ga;
            [th.cos() * r, y, th.sin() * r]
        })
        .collect()
}

/// Dots per size: 180 inline (≤ 32 px), 900 up to 96 px, else 1400.
pub fn particle_count(size: f64) -> usize {
    if size <= 32.0 {
        180
    } else if size <= 96.0 {
        900
    } else {
        1400
    }
}

impl OrbState {
    pub fn new(size: f64) -> OrbState {
        OrbState {
            size,
            points: fibonacci_sphere(particle_count(size)),
            drops: Vec::new(),
            next_spawn: 0.0,
            yaw: 0.0,
        }
    }

    /// Advances to local time t (dt since the last step): spawns a drop when due, drops expired
    /// ones, turns.
    pub fn step(&mut self, t: f64, dt: f64, rng: &mut Rng) {
        if t >= self.next_spawn {
            let prev = self.drops.last().map(|d| d.v);
            let v = random_drop_point(prev, self.yaw, rng);
            self.drops.push(Drop { v, t0: t });
            self.next_spawn = t + (1.0 / RAIN_RATE) * (0.7 + 0.6 * rng.random());
        }
        self.drops.retain(|d| t - d.t0 < LIFE);
        self.yaw += SPIN * dt;
    }
}

/// A point facing the viewer, turned into object space; not within .9 rad of the last drop.
fn random_drop_point(prev: Option<Vec3>, yaw: f64, rng: &mut Rng) -> Vec3 {
    let (ca, sa, cp, sp) = (yaw.cos(), yaw.sin(), PITCH.cos(), PITCH.sin());
    let min_dot = 0.9f64.cos();
    let mut v = [0.0, 0.0, 1.0];
    for _ in 0..30 {
        let (x, y, z) = (
            rng.random() * 2.0 - 1.0,
            rng.random() * 2.0 - 1.0,
            rng.random() * 2.0 - 1.0,
        );
        let l = (x * x + y * y + z * z).sqrt();
        let l = if l == 0.0 { 1.0 } else { l };
        let (x, y, z) = (x / l, y / l, z / l);
        if z < 0.15 {
            continue;
        }
        let z1 = -y * sp + z * cp;
        v = [x * ca - z1 * sa, y * cp + z * sp, x * sa + z1 * ca];
        if prev.is_some_and(|p| v[0] * p[0] + v[1] * p[1] + v[2] * p[2] > min_dot) {
            continue;
        }
        break;
    }
    v
}

fn asym(d: f64) -> f64 {
    let s = if d > 0.0 { 0.12 } else { 0.3 };
    (-(d * d) / (2.0 * s * s)).exp()
}

/// The frame at local time t, as the dots the old canvas filled, in order.
pub fn draw(st: &OrbState, t: f64) -> Vec<Circle> {
    let size = st.size;
    let (ca, sa, cp, sp) = (st.yaw.cos(), st.yaw.sin(), PITCH.cos(), PITCH.sin());
    let (sc, c) = (size * 0.29, size / 2.0);
    let round = size >= 100.0;
    let dot = (0.7 + size / 400.0) * if round { 1.0 } else { 1.25 };
    let mut out = Vec::new();
    for &[x, y, z] in &st.points {
        // live: the blob's wobble and the ripples
        let wv = (3.0 * x + 1.7 * t).sin() * (2.0 * y - 1.3 * t).cos() + 0.64 * (4.0 * z + 2.0 * y - 2.1 * t).sin();
        let e = (0.5 + wv / 2.2).clamp(0.0, 1.0);
        let mut i = 0.0;
        for d in &st.drops {
            let age = t - d.t0;
            if !(0.0..LIFE).contains(&age) {
                continue;
            }
            let cos = (x * d.v[0] + y * d.v[1] + z * d.v[2]).clamp(-1.0, 1.0);
            i += asym(cos.acos() - (age * 1.4 - 0.1)) * (1.0 - age / LIFE);
        }
        let i: f64 = i.min(1.0);
        let s = 0.95 * (1.0 + WOBBLE * wv) * (1.0 + 0.06 * i);
        let b0 = 0.12 + 0.33 * e;
        let bri = b0 + (1.0 - b0) * i;
        let grow = (0.8 + 0.4 * e) * (1.0 + 0.5 * i);
        // project: yaw, then pitch, then a camera at 5
        let (x0, y0, z0) = (x * s, y * s, z * s);
        let px = x0 * ca + z0 * sa;
        let z1 = -x0 * sa + z0 * ca;
        let py = y0 * cp - z1 * sp;
        let pz = y0 * sp + z1 * cp;
        let k = 5.0 / (5.0 - pz);
        let near = ((pz + 1.3) / 2.6).clamp(0.0, 1.0);
        let a = bri * (0.45 + 0.55 * near);
        if a < 0.02 {
            continue;
        }
        out.push(Circle {
            x: c + px * k * sc,
            y: c - py * k * sc,
            s: dot * k * grow,
            alpha: a.min(1.0),
            round,
        });
    }
    out
}

/// The still frame for reduced motion: the blob at T = 1.3, no ripples, turned 0.6 rad.
pub fn draw_static(st: &OrbState) -> Vec<Circle> {
    let still = OrbState {
        drops: Vec::new(),
        yaw: 0.6,
        ..st.clone()
    };
    draw(&still, 1.3)
}

/// Fills `circles` (CSS px) into a `px`×`px` straight-alpha RGBA buffer in one colour, composited
/// source-over: a square's coverage is its overlap with the pixel, a disc's clamp(r − d + .5, 0, 1).
pub fn raster(circles: &[Circle], size: f64, px: u32, color: Color) -> Vec<u8> {
    let k = px as f64 / size;
    let mut a = vec![0f32; (px * px) as usize];
    for c in circles {
        let (cx, cy, r) = (c.x * k, c.y * k, c.s * k / 2.0);
        let (x0, x1) = (
            ((cx - r - 1.0).floor().max(0.0)) as u32,
            ((cx + r + 1.0).ceil() as u32).min(px),
        );
        let (y0, y1) = (
            ((cy - r - 1.0).floor().max(0.0)) as u32,
            ((cy + r + 1.0).ceil() as u32).min(px),
        );
        let span = |p: f64, m: f64| ((p + 1.0).min(m + r) - p.max(m - r)).clamp(0.0, 1.0);
        for y in y0..y1 {
            for x in x0..x1 {
                let (fx, fy) = (x as f64, y as f64);
                let cov = if c.round {
                    let d = ((fx + 0.5 - cx).powi(2) + (fy + 0.5 - cy).powi(2)).sqrt();
                    (r - d + 0.5).clamp(0.0, 1.0)
                } else {
                    span(fx, cx) * span(fy, cy)
                };
                let src = (cov * c.alpha) as f32;
                let dst = &mut a[(y * px + x) as usize];
                *dst = src + *dst * (1.0 - src);
            }
        }
    }
    let enc = |v: f32| (rune::color::srgb_encode(v) * 255.0).round() as u8;
    let (r, g, b) = (enc(color.r), enc(color.g), enc(color.b));
    a.iter()
        .flat_map(|&v| [r, g, b, (v * color.a * 255.0).round() as u8])
        .collect()
}

static SEED: AtomicU64 = AtomicU64::new(0x2545_f491);

/// `Math.random` stand-in (xorshift64*).
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed | 1)
    }

    pub fn random(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11) as f64 / (1u64 << 53) as f64
    }
}

// ---------------------------------------------------------------- engine

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrbOpts {
    /// CSS px
    pub size: f32,
    /// capped at 2
    pub dpr: f32,
    pub fps: u32,
    pub color: Color,
    /// reduced motion
    pub reduced: bool,
    /// false when unmounted or paused
    pub active: bool,
}

pub struct Orb {
    pub state: OrbState,
    pub opts: OrbOpts,
    /// local clock, only advances while animating
    pub t: f64,
    pub renders: u32,
    pub pixels: Pixels,
    rng: Rng,
    mount: Weak<()>,
}

impl Orb {
    fn animating(&self) -> bool {
        self.opts.active && !self.opts.reduced
    }

    fn render(&mut self) {
        let circles = if self.opts.reduced {
            draw_static(&self.state)
        } else {
            draw(&self.state, self.t)
        };
        let px = (self.opts.size * self.opts.dpr).round() as u32;
        self.pixels
            .set(px, px, raster(&circles, self.state.size, px, self.opts.color));
        self.renders += 1;
    }

    pub fn mounted(&self) -> bool {
        self.mount.strong_count() > 0
    }
}

/// One loop for every orb (rainOrbEngine), keyed by `u64`.
#[derive(Default)]
pub struct Engine {
    pub orbs: Vec<(u64, Orb)>,
    last: Option<f64>,
}

impl Engine {
    /// Creates the state, `step(0)`, renders once.
    pub fn add(&mut self, key: u64, opts: OrbOpts) -> &mut Orb {
        self.remove(key);
        let mut orb = Orb {
            state: OrbState::new(opts.size as f64),
            opts,
            t: 0.0,
            renders: 0,
            pixels: Pixels::new(),
            rng: Rng::new(key ^ SEED.fetch_add(0x9e37_79b9_7f4a_7c15, Ordering::Relaxed)),
            mount: Weak::new(),
        };
        orb.state.step(0.0, 0.0, &mut orb.rng);
        orb.render();
        self.orbs.push((key, orb));
        &mut self.orbs.last_mut().unwrap().1
    }

    pub fn get(&self, key: u64) -> Option<&Orb> {
        self.orbs.iter().find(|(k, _)| *k == key).map(|(_, o)| o)
    }

    /// Re-renders once when `color` or `reduced` changed, even while inactive.
    pub fn update(&mut self, key: u64, patch: impl FnOnce(&mut OrbOpts)) {
        let Some((_, o)) = self.orbs.iter_mut().find(|(k, _)| *k == key) else {
            return;
        };
        let was = o.opts;
        patch(&mut o.opts);
        if o.opts.color != was.color || o.opts.reduced != was.reduced {
            o.render();
        }
    }

    pub fn remove(&mut self, key: u64) {
        self.orbs.retain(|(k, _)| *k != key);
    }

    /// One frame at `now` ms; whether the loop goes on.
    pub fn tick(&mut self, now: f64) -> bool {
        let Some(fps) = self
            .orbs
            .iter()
            .filter(|(_, o)| o.animating())
            .map(|(_, o)| o.opts.fps)
            .max()
        else {
            self.last = None; // nothing to animate, let the loop die
            return false;
        };
        let last = *self.last.get_or_insert(now);
        let elapsed = now - last;
        if elapsed >= 1000.0 / fps as f64 - 2.0 {
            let dt = (elapsed / 1000.0).min(0.1); // a long hitch doesn't skip ripples
            self.last = Some(now);
            for (_, o) in self.orbs.iter_mut().filter(|(_, o)| o.animating()) {
                o.t += dt;
                o.state.step(o.t, dt, &mut o.rng);
                o.render();
            }
        }
        true
    }
}

/// Orbs with the same size and rate share one animation.
fn key(size: f32, fps: u32) -> u64 {
    (size.to_bits() as u64) << 32 | fps as u64
}

pub fn rain_orb(p: RainOrbProps) -> El {
    let k = key(p.size, p.fps);
    let (pixels, token) = thread::with(|a| {
        let opts = OrbOpts {
            size: p.size,
            dpr: 2.0,
            fps: p.fps,
            color: p.color,
            reduced: a.reduced,
            active: !p.paused,
        };
        let token = match a.orbs.get(k).and_then(|o| o.mount.upgrade()) {
            Some(token) => {
                a.orbs.update(k, |o| *o = opts);
                token
            }
            None => {
                let token = Arc::new(());
                a.orbs.add(k, opts).mount = Arc::downgrade(&token);
                token
            }
        };
        (a.orbs.get(k).unwrap().pixels.clone(), token)
    });
    el().size(p.size, p.size)
        .role("img")
        .label(p.label)
        .pixels(&pixels)
        .on_hover_change_any(move |_, tx| {
            let _keep = &token; // the orb animates while any element holds it
            tx.live_only();
        })
}
