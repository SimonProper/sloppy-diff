//! owner: P0 (C-WP1) — 02 §6 C-R6, C-R7
//! The one error type every crate returns, and the child-process failure it wraps.

use std::path::PathBuf;
use std::time::Duration;

/// One type for every backend failure. `Clone`, so `Shared` futures can hand it out.
#[derive(Debug, Clone, thiserror::Error)]
pub enum Error {
    /// old 400: validation, `Invalid revision: …`, `Invalid path: …`, not a repo
    #[error("{0}")]
    BadRequest(String),
    /// old 404: no job for this range/thread, `<path> isn't there anymore`
    #[error("{0}")]
    NotFound(String),
    #[error("{0} is the default branch and has nothing unpushed, pick a range instead")]
    NoUnpushedCommits(String),
    /// a child failed: git, gh, claude, codex, LSP, …
    #[error("{0}")]
    Process(ProcessError),
    #[error("Cancelled")]
    Cancelled,
    /// anything else (old 500: the real message)
    #[error("{0}")]
    Other(String),
}

/// D3a's name for a failed git run (S19).
pub type GitError = ProcessError;

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    pub fn msg(m: impl Into<String>) -> Error {
        Error::Other(m.into())
    }
    pub fn bad(m: impl Into<String>) -> Error {
        Error::BadRequest(m.into())
    }
    pub fn not_found(m: impl Into<String>) -> Error {
        Error::NotFound(m.into())
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        Error::Other(e.to_string())
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Error {
        Error::Other(e.to_string())
    }
}

impl From<ProcessError> for Error {
    fn from(e: ProcessError) -> Error {
        Error::Process(e)
    }
}

/// `errorMessage`: what the UI shows for an error. Kept as a name for D3a's callers.
pub fn error_message(e: &Error) -> String {
    e.to_string()
}

#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    Spawn(std::io::ErrorKind),
    Exit,
    Signal,
    TimedOut(Duration),
    MaxBuffer,
}

#[derive(Debug, Clone)]
pub struct ProcessError {
    pub program: String,
    /// as the caller passed them (git: without "-C <cwd>")
    pub args: Vec<String>,
    /// everything spawned after the program (git: "-C", cwd, args…)
    pub argv: Vec<String>,
    /// git: the -C dir; others: the spawn cwd
    pub cwd: Option<PathBuf>,
    /// exit code; None = spawn failure, signal, timeout, max buffer
    pub code: Option<i32>,
    pub failure: Failure,
    pub stdout: String,
    pub stderr: String,
}

impl ProcessError {
    /// The program is missing (gh, zenity, …).
    pub fn not_found(&self) -> bool {
        self.failure == Failure::Spawn(std::io::ErrorKind::NotFound)
    }

    /// Node's `error.message` for the same failure.
    pub fn message(&self) -> String {
        let command = || {
            std::iter::once(self.program.as_str())
                .chain(self.argv.iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join(" ")
        };
        match &self.failure {
            Failure::Exit | Failure::Signal if self.stderr.is_empty() => format!("Command failed: {}", command()),
            Failure::Exit | Failure::Signal => format!("Command failed: {}\n{}", command(), self.stderr),
            Failure::Spawn(std::io::ErrorKind::NotFound) => format!("spawn {} ENOENT", self.program),
            Failure::Spawn(kind) => format!("spawn {} {}", self.program, std::io::Error::from(*kind)),
            Failure::TimedOut(d) => format!("Command failed: {} (timed out after {}s)", command(), d.as_secs_f64()),
            Failure::MaxBuffer => "stdout maxBuffer length exceeded".to_string(),
        }
    }
}

/// The `errorMessage` rule: git's own words when it said any, else the first line of `message()`.
impl std::fmt::Display for ProcessError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let stderr = self.stderr.trim();
        if !stderr.is_empty() {
            return f.write_str(stderr.strip_prefix("fatal: ").unwrap_or(stderr));
        }
        f.write_str(self.message().lines().next().unwrap_or(""))
    }
}

impl std::error::Error for ProcessError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn failed(program: &str, argv: &[&str], failure: Failure, stderr: &str) -> ProcessError {
        ProcessError {
            program: program.into(),
            args: argv.iter().map(|s| s.to_string()).collect(),
            argv: argv.iter().map(|s| s.to_string()).collect(),
            cwd: None,
            code: None,
            failure,
            stdout: String::new(),
            stderr: stderr.into(),
        }
    }

    #[test]
    fn fatal_prefix_is_dropped() {
        let e = failed(
            "git",
            &[],
            Failure::Exit,
            "fatal: cannot change to '/x': No such file or directory\n",
        );
        assert_eq!(e.to_string(), "cannot change to '/x': No such file or directory");
    }

    #[test]
    fn only_a_leading_fatal_is_dropped() {
        let e = failed("git", &[], Failure::Exit, "error: a\nfatal: b");
        assert_eq!(e.to_string(), "error: a\nfatal: b");
    }

    #[test]
    fn empty_stderr_shows_the_command() {
        let mut e = failed("git", &["-C", "/r", "status"], Failure::Exit, "");
        e.code = Some(128);
        assert_eq!(e.to_string(), "Command failed: git -C /r status");
    }

    #[test]
    fn missing_program() {
        let e = failed("gh", &["pr"], Failure::Spawn(std::io::ErrorKind::NotFound), "");
        assert_eq!(e.to_string(), "spawn gh ENOENT");
        assert!(e.not_found());
    }

    #[test]
    fn message_keeps_stderr_on_a_new_line() {
        let e = failed("git", &["-C", "/r", "x"], Failure::Exit, "boom");
        assert_eq!(e.message(), "Command failed: git -C /r x\nboom");
        let e = failed("git", &["log"], Failure::TimedOut(Duration::from_secs(60)), "");
        assert_eq!(e.message(), "Command failed: git log (timed out after 60s)");
        assert_eq!(
            failed("git", &[], Failure::MaxBuffer, "").message(),
            "stdout maxBuffer length exceeded"
        );
    }

    #[test]
    fn no_unpushed_commits() {
        assert_eq!(
            Error::NoUnpushedCommits("main".into()).to_string(),
            "main is the default branch and has nothing unpushed, pick a range instead"
        );
    }

    #[test]
    fn process_errors_display_through_error() {
        let e: Error = failed("gh", &[], Failure::Spawn(std::io::ErrorKind::NotFound), "").into();
        assert_eq!(error_message(&e), "spawn gh ENOENT");
    }
}
