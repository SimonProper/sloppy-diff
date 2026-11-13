//! owner: P0 (C-WP1) — 02 §6 C-R9 (timing.ts)
//! How long each step of a page load took, as a Server-Timing string.

use std::future::Future;
use std::sync::Mutex;
use std::time::Instant;

pub struct Timing {
    started: Instant,
    entries: Mutex<Vec<(String, f64)>>,
}

impl Default for Timing {
    fn default() -> Self {
        Timing::new()
    }
}

impl Timing {
    pub fn new() -> Timing {
        Timing {
            started: Instant::now(),
            entries: Mutex::default(),
        }
    }

    /// Records `(name, ms)` whether `work` succeeds or fails. `&self`, so steps can run concurrently.
    pub async fn measure<T>(&self, name: &str, work: impl Future<Output = T>) -> T {
        let start = Instant::now();
        let out = work.await;
        self.record(name, start.elapsed().as_secs_f64() * 1000.0);
        out
    }

    fn record(&self, name: &str, ms: f64) {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((name.to_string(), ms));
    }

    /// `name;dur=ms` per step plus `total`, joined with ", ".
    /// ponytail: `{:.1}` rounds exact ties to even where JS toFixed rounds away (02 C-R9 allows it)
    pub fn header(&self) -> String {
        let total = self.started.elapsed().as_secs_f64() * 1000.0;
        let entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        entries
            .iter()
            .map(|(name, ms)| (name.as_str(), *ms))
            .chain(std::iter::once(("total", total)))
            .map(|(name, ms)| {
                let name: String = name
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .collect();
                format!("{name};dur={ms:.1}")
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header() {
        let t = Timing::new();
        t.record("a b/c", 1.23);
        t.record("x", 2.0);
        let h = t.header();
        let re = regex::Regex::new(r"^a_b_c;dur=1\.2, x;dur=2\.0, total;dur=\d").unwrap();
        assert!(re.is_match(&h), "{h}");
    }

    #[tokio::test]
    async fn measure_records_failures_too() {
        let t = Timing::new();
        let r: Result<(), ()> = t.measure("step", async { Err(()) }).await;
        assert!(r.is_err());
        assert!(t.header().starts_with("step;dur="));
    }
}
