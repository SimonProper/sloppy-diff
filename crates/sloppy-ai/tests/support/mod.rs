//! owner: D4-WP1 — 40 §9 test harness: the stub `claude` / `codex` CLI (shared with D4-WP2's tests).
//! A `/bin/sh` script in its own temp dir. It records argv (NUL-separated), `pwd -P`, stdin, the
//! `CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD` flag and a copy of the `--output-schema` file, then
//! plays back the scripted JSON lines. Point `CLAUDE_BIN` / `CODEX_BIN` at `Stub::bin`.
#![allow(dead_code)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const SCRIPT: &str = r#"#!/bin/sh
S="$(dirname "$0")"
: > "$S/args.tmp"
schema=""
for a in "$@"; do
  printf '%s\0' "$a" >> "$S/args.tmp"
  if [ "$take" = 1 ]; then schema="$a"; fi
  if [ "$a" = "--output-schema" ]; then take=1; else take=0; fi
done
mv "$S/args.tmp" "$S/args"
pwd -P > "$S/cwd"
if [ -n "${CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD+x}" ]; then
  printf '%s' "$CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD" > "$S/extra"
fi
if [ -n "$schema" ]; then printf '%s' "$schema" > "$S/schema_path"; cat "$schema" > "$S/schema"; fi
code=0
if [ -f "$S/exit_code" ]; then code="$(cat "$S/exit_code")"; fi
touch "$S/recorded"
if [ -f "$S/quit_before_input" ]; then exit "$code"; fi
cat > "$S/input"
if [ -f "$S/hang" ]; then exec sleep 100000; fi
if [ -f "$S/events" ]; then cat "$S/events"; fi
if [ -f "$S/stderr" ]; then cat "$S/stderr" >&2; fi
exit "$code"
"#;

/// What the stub saw.
#[derive(Debug)]
pub struct Record {
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub input: String,
    /// None = the variable was unset
    pub extra_directories: Option<String>,
    pub schema_path: Option<PathBuf>,
    pub schema: Option<String>,
}

pub struct Stub {
    dir: tempfile::TempDir,
    pub bin: PathBuf,
}

impl Stub {
    pub fn new() -> Stub {
        let dir = tempfile::Builder::new().prefix("sloppy-ai-stub-").tempdir().unwrap();
        let bin = dir.path().join("agent");
        std::fs::write(&bin, SCRIPT).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        Stub { dir, bin }
    }

    /// The JSON lines to play back (objects are serialised, strings written as is).
    pub fn events(&self, lines: &[serde_json::Value]) -> &Stub {
        let text: String = lines
            .iter()
            .map(|v| match v {
                serde_json::Value::String(s) => format!("{s}\n"),
                v => format!("{v}\n"),
            })
            .collect();
        self.write("events", &text)
    }

    pub fn exit_code(&self, code: i32) -> &Stub {
        self.write("exit_code", &code.to_string())
    }

    pub fn stderr(&self, text: &str) -> &Stub {
        self.write("stderr", text)
    }

    /// Sleeps forever after reading stdin.
    pub fn hang(&self) -> &Stub {
        self.write("hang", "")
    }

    /// Exits right after recording, without reading stdin.
    pub fn quit_before_input(&self) -> &Stub {
        self.write("quit_before_input", "")
    }

    fn write(&self, name: &str, text: &str) -> &Stub {
        std::fs::write(self.dir.path().join(name), text).unwrap();
        self
    }

    /// True once the stub has started (its argv/cwd are recorded).
    pub fn recorded(&self) -> bool {
        self.dir.path().join("recorded").exists()
    }

    /// Polls until the stub has started, up to 10 s.
    pub async fn wait_recorded(&self) {
        let since = Instant::now();
        while !self.recorded() {
            assert!(since.elapsed() < Duration::from_secs(40), "the stub never started");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    pub fn record(&self) -> Record {
        let read = |name: &str| std::fs::read_to_string(self.dir.path().join(name)).ok();
        let args = read("args").expect("the stub recorded no argv");
        Record {
            args: args.split_terminator('\0').map(str::to_string).collect(),
            cwd: PathBuf::from(read("cwd").unwrap_or_default().trim_end()),
            input: read("input").unwrap_or_default(),
            extra_directories: read("extra"),
            schema_path: read("schema_path").map(PathBuf::from),
            schema: read("schema"),
        }
    }

    pub fn dir(&self) -> &Path {
        self.dir.path()
    }
}
