//! owner: P0 (C-WP1) — 02 §6 C-R8 (log.ts)
//! One line per step to stdout, so what runs behind a spinner can be followed.

use std::future::Future;
use std::time::Instant;

use crate::{Error, Result};

/// `{HH:MM:SS} [{scope}] {message cut to 300 chars + …}`.
pub fn log(scope: &str, message: &str) {
    println!(
        "{}",
        line(&chrono::Local::now().format("%H:%M:%S").to_string(), scope, message)
    );
}

fn line(time: &str, scope: &str, message: &str) -> String {
    match message.char_indices().nth(300) {
        Some((cut, _)) => format!("{time} [{scope}] {}…", &message[..cut]),
        None => format!("{time} [{scope}] {message}"),
    }
}

/// Awaits `work`, then logs `{what} ({ms}ms)` or `{what} failed ({ms}ms): {first line of the error}`.
pub async fn logged<T>(scope: &str, what: &str, work: impl Future<Output = Result<T>>) -> Result<T> {
    let since = Instant::now();
    let result = work.await;
    let ms = (since.elapsed().as_secs_f64() * 1000.0).round();
    match &result {
        Ok(_) => log(scope, &format!("{what} ({ms}ms)")),
        Err(e) => {
            // Node logged error.message, whose first line for a child is `Command failed: …`
            let reason = match e {
                Error::Process(p) => p.message(),
                e => e.to_string(),
            };
            log(
                scope,
                &format!("{what} failed ({ms}ms): {}", reason.lines().next().unwrap_or("")),
            );
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_messages_are_cut() {
        let message = "x".repeat(301);
        assert_eq!(
            line("12:00:00", "git", &message),
            format!("12:00:00 [git] {}…", "x".repeat(300))
        );
        assert_eq!(line("12:00:00", "git", "short"), "12:00:00 [git] short");
        let exactly = "é".repeat(300);
        assert_eq!(line("t", "s", &exactly), format!("t [s] {exactly}"));
    }

    #[tokio::test]
    async fn logged_passes_the_result_through() {
        assert_eq!(logged("t", "ok", async { Ok(3) }).await.unwrap(), 3);
        assert!(
            logged::<()>("t", "bad", async { Err(Error::msg("a\nb")) })
                .await
                .is_err()
        );
    }
}
