//! owner: D2-WP6 — 20 §7.10: render thread → Pixels
//! One std thread owns every RainOrb and draws them into `Pixels` (which wakes only the windows
//! showing them). It sleeps while nothing animates and wakes on any change. Shared by every
//! window. An orb lives while an element holds its mount token, so leaving the view stops and
//! drops it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, LazyLock, Mutex, MutexGuard, Once};
use std::time::{Duration, Instant};

use super::rain_orb::Engine;

/// Everything the thread animates.
#[derive(Default)]
pub struct Anim {
    pub orbs: Engine,
    /// The OS's reduced-motion setting (see `set_reduced_motion`).
    pub reduced: bool,
    /// Something changed since the thread last looked.
    pending: bool,
}

impl Anim {
    /// One frame at `now` ms: drops what left the view, steps the rest. Returns whether to go on.
    fn frame(&mut self, now: f64) -> bool {
        self.orbs.orbs.retain(|(_, o)| o.mounted());
        self.orbs.tick(now)
    }
}

static ANIM: LazyLock<(Mutex<Anim>, Condvar)> = LazyLock::new(Default::default);
static MANUAL: AtomicBool = AtomicBool::new(false);
static START: Once = Once::new();

fn lock() -> MutexGuard<'static, Anim> {
    ANIM.0.lock().unwrap_or_else(|e| e.into_inner())
}

/// Runs `f` on the shared state and wakes the thread (started on first use).
pub fn with<R>(f: impl FnOnce(&mut Anim) -> R) -> R {
    let mut g = lock();
    let r = f(&mut g);
    g.pending = true;
    drop(g);
    ANIM.1.notify_one();
    if !MANUAL.load(Ordering::Relaxed) {
        START.call_once(|| {
            std::thread::Builder::new()
                .name("sloppy-anim".into())
                .spawn(run)
                .expect("spawn the anim thread");
        });
    }
    r
}

/// Follows the OS setting (`motion::reduced_motion(cx)`): orbs show their still frame. GAP(D2-WP6-1): the root view calls this once per frame.
pub fn set_reduced_motion(on: bool) {
    with(|a| {
        if a.reduced != on {
            a.reduced = on;
            let keys: Vec<u64> = a.orbs.orbs.iter().map(|(k, _)| *k).collect();
            for k in keys {
                a.orbs.update(k, |o| o.reduced = on);
            }
        }
    })
}

/// Tests: never start the thread; drive frames with `tick_at`. Call before anything mounts.
pub fn manual() {
    MANUAL.store(true, Ordering::Relaxed);
}

/// One frame at `now` ms (what the thread does each wake); whether anything still animates.
pub fn tick_at(now: f64) -> bool {
    lock().frame(now)
}

fn run() {
    let t0 = Instant::now();
    loop {
        let busy = {
            let mut g = lock();
            g.pending = false;
            g.frame(t0.elapsed().as_secs_f64() * 1000.0)
        };
        if busy {
            std::thread::sleep(Duration::from_millis(16));
        } else {
            let mut g = lock();
            while !g.pending {
                g = ANIM.1.wait(g).unwrap_or_else(|e| e.into_inner());
            }
        }
    }
}
