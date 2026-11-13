//! owner: D1-WP4 — 10 §3.2, D1-R63: Slow (slow.svelte.ts)

use std::time::Duration;

use rune::Tx;
use rune::time::Instant;

/// How long `busy` must hold before `current()` turns on.
const DELAY: Duration = Duration::from_millis(250);

/// Turns on only once `busy` has lasted a while, so quick loads never flash.
#[derive(Default)]
pub struct Slow {
    since: Option<Instant>,
    on: bool,
}

impl Slow {
    /// Call on every change of `busy` and from `poll` (the 250 ms wake lands there).
    pub fn update(&mut self, busy: bool, tx: &mut Tx) {
        if self.update_at(busy, Instant::now()) {
            tx.wake_after(DELAY);
        }
    }

    /// True when `busy` just went true (the caller schedules the wake).
    fn update_at(&mut self, busy: bool, now: Instant) -> bool {
        if !busy {
            self.since = None;
            self.on = false;
            return false;
        }
        let since = *self.since.get_or_insert(now);
        self.on = now.duration_since(since) >= DELAY;
        since == now
    }

    pub fn current(&self) -> bool {
        self.on
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_after_250ms_of_busy_off_at_once() {
        let t0 = Instant::now();
        let mut s = Slow::default();
        assert!(s.update_at(true, t0), "going busy schedules the wake");
        assert!(!s.current());
        assert!(!s.update_at(true, t0 + Duration::from_millis(249)));
        assert!(!s.current());
        s.update_at(true, t0 + DELAY);
        assert!(s.current());
        s.update_at(false, t0 + DELAY);
        assert!(!s.current());
        assert!(s.update_at(true, t0 + DELAY * 2), "a new busy spell starts over");
        assert!(!s.current());
    }
}
