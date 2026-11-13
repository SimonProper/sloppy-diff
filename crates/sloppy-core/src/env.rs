//! owner: P0 (C-WP1) — 02 §6 C-R1, C-R2, §9
//! Environment variables read at call time, with test overrides instead of `set_var`.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// name → Some(value) or None ("unset"); checked before the process env.
static OVERRIDES: LazyLock<Mutex<HashMap<String, Option<String>>>> = LazyLock::new(Mutex::default);
/// `init_for_tests`' GUIDES_DIR: under any override, so a dropped guard never removes it.
static TEST_GUIDES_DIR: OnceLock<String> = OnceLock::new();

fn overrides() -> MutexGuard<'static, HashMap<String, Option<String>>> {
    OVERRIDES.lock().unwrap_or_else(|e| e.into_inner())
}

/// The variable as it is now: a test override first, then the process env. Empty is `None` (JS `||`).
pub fn var(name: &str) -> Option<String> {
    let value = match overrides().get(name) {
        Some(over) => over.clone(),
        None if name == "GUIDES_DIR" && TEST_GUIDES_DIR.get().is_some() => TEST_GUIDES_DIR.get().cloned(),
        None => std::env::var(name).ok(),
    };
    value.filter(|v| !v.is_empty())
}

/// Restores the previous override when dropped.
#[must_use = "the override is undone when the guard drops"]
pub struct EnvGuard {
    name: String,
    previous: Option<Option<String>>,
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        let mut map = overrides();
        match self.previous.take() {
            Some(previous) => map.insert(self.name.clone(), previous),
            None => map.remove(&self.name),
        };
    }
}

/// A test override of `name`; `None` reads as unset. Hold `test_lock()` while using it.
pub fn override_var(name: &str, value: Option<&str>) -> EnvGuard {
    let previous = overrides().insert(name.to_string(), value.map(str::to_string));
    EnvGuard {
        name: name.to_string(),
        previous,
    }
}

/// Serialises tests that override the same variables.
pub fn test_lock() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// C-R1: take PATH from a login shell, so children find what the user's terminal finds.
/// Call first in `main`, while the process is still single-threaded. Any failure keeps PATH.
pub fn login_path() {
    if cfg!(windows) {
        return; // POST-V1(PV7)
    }
    if let Some(path) = shell_path() {
        // SAFETY: called at the very start of main, before any other thread exists (C-R1).
        unsafe { std::env::set_var("PATH", path) };
    }
}

fn shell_path() -> Option<String> {
    let shell = var("SHELL").unwrap_or_else(|| "/bin/zsh".into());
    let mut child = std::process::Command::new(shell)
        .args(["-ilc", r#"printf "\n%s\n" "$PATH""#])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + Duration::from_millis(5000);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut out = String::new();
    std::io::Read::read_to_string(&mut child.stdout.take()?, &mut out).ok()?;
    let last = out.trim().lines().last()?.trim().to_string();
    (!last.is_empty()).then_some(last)
}

/// Once per test binary: `guides_dir()` becomes a fresh temp dir (through a `GUIDES_DIR` override)
/// and the runtime handle exists.
pub fn init_for_tests() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("sloppy-test-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create the test GUIDES_DIR");
        let _ = TEST_GUIDES_DIR.set(dir.to_string_lossy().into_owned());
        crate::runtime::ensure_test_runtime();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_win_and_restore() {
        let _lock = test_lock();
        let before = var("CLAUDE_BIN");
        {
            let _g = override_var("CLAUDE_BIN", Some("x"));
            assert_eq!(var("CLAUDE_BIN").as_deref(), Some("x"));
            {
                let _inner = override_var("CLAUDE_BIN", None);
                assert_eq!(var("CLAUDE_BIN"), None);
            }
            assert_eq!(var("CLAUDE_BIN").as_deref(), Some("x"));
        }
        assert_eq!(var("CLAUDE_BIN"), before);
    }

    #[test]
    fn empty_reads_as_unset() {
        let _lock = test_lock();
        let _g = override_var("SLOPPY_TEST_EMPTY", Some(""));
        assert_eq!(var("SLOPPY_TEST_EMPTY"), None);
    }

    #[test]
    fn init_for_tests_points_guides_dir_at_a_temp_dir() {
        let _lock = test_lock();
        init_for_tests();
        let dir = crate::paths::guides_dir();
        assert!(dir.starts_with(std::env::temp_dir()), "{dir:?}");
        assert!(dir.is_dir());
        crate::spawn(async {});
    }
}
