//! owner: P0 (C-WP1) — 02 §6 C-R1, C-R2, §9
//! Environment variables read at call time, with test overrides instead of `set_var`.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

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

/// C-R1: take the environment from a login shell, so children find and see what the user's terminal
/// does (PATH, and XDG_CONFIG_HOME for a wrapper that reads its config). An app opened from the Dock
/// has launchd's variables only. Call first in `main`, while the process is still single-threaded.
/// Any failure keeps the environment.
pub fn login_env() {
    if cfg!(windows) {
        return; // POST-V1(PV7)
    }
    for (k, v) in shell_env().unwrap_or_default() {
        // SAFETY: called at the very start of main, before any other thread exists (C-R1).
        unsafe { std::env::set_var(k, v) };
    }
}

const ENV_START: &str = "\n__sloppy_env__\n";
const ENV_END: &str = "__sloppy_end__";

fn shell_env() -> Option<Vec<(String, String)>> {
    let shell = var("SHELL").unwrap_or_else(|| "/bin/zsh".into());
    let mut child = std::process::Command::new(shell)
        .args([
            "-ilc",
            r#"printf "\n__sloppy_env__\n"; /usr/bin/env -0; printf __sloppy_end__"#,
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    // read while it runs (an environment can be more than a pipe holds), up to the end marker: a
    // background job an rc file starts can hold the pipe open after the shell is gone
    let mut stdout = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut out, mut buf) = (Vec::new(), [0u8; 4096]);
        while let Ok(n) = std::io::Read::read(&mut stdout, &mut buf) {
            out.extend_from_slice(&buf[..n]);
            if n == 0 || String::from_utf8_lossy(&out).contains(ENV_END) {
                break;
            }
        }
        let _ = tx.send(String::from_utf8_lossy(&out).into_owned());
    });
    let out = rx.recv_timeout(Duration::from_millis(5000)).ok();
    let _ = child.kill();
    let _ = child.wait();
    parse_env(&out?)
}

/// What the shell printed between the markers, without the variables that are the shell's own.
fn parse_env(out: &str) -> Option<Vec<(String, String)>> {
    let body = &out[out.rfind(ENV_START)? + ENV_START.len()..];
    let body = &body[..body.rfind(ENV_END)?];
    Some(
        body.split('\0')
            .filter_map(|kv| kv.split_once('='))
            .filter(|(k, _)| !k.is_empty() && !["PWD", "OLDPWD", "SHLVL", "_"].contains(k))
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
    )
}

/// `init_for_tests` ran: what would reach outside the app (opening a file in another one) doesn't.
pub fn testing() -> bool {
    TEST_GUIDES_DIR.get().is_some()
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

    // an rc file's noise before the marker is dropped, a value keeps its newline and its `=`,
    // and the shell's own variables stay the app's
    #[test]
    fn login_env_is_what_the_shell_printed_between_the_markers() {
        let out = "motd\nA=noise\n__sloppy_env__\nXDG_CONFIG_HOME=/u/cfg\0M=a\nb=c\0PWD=/\0SHLVL=2\0_=/usr/bin/env\0__sloppy_end__bye";
        let want = [("XDG_CONFIG_HOME", "/u/cfg"), ("M", "a\nb=c")].map(|(k, v)| (k.to_string(), v.to_string()));
        assert_eq!(parse_env(out).unwrap(), want);
        assert_eq!(parse_env("no markers"), None);
    }

    #[test]
    fn the_login_shell_hands_over_its_environment() {
        let _lock = test_lock();
        let _g = override_var("SHELL", Some("/bin/sh"));
        let env = shell_env().unwrap();
        assert!(env.iter().any(|(k, v)| k == "PATH" && !v.is_empty()));
    }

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
