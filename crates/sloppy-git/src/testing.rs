//! owner: P0 (final owner D3a-WP1) — 30 §9.1 test support (testing/fixture.ts, git.test.ts `graph()`)
//! Throwaway repos for every crate's tests: `sloppy-git = { features = ["testing"] }`.

use std::path::Path;
use std::process::Command;

use tempfile::TempDir;

/// git without the user's global or system config.
pub const ISOLATED: [(&str, &str); 2] = [("GIT_CONFIG_GLOBAL", "/dev/null"), ("GIT_CONFIG_NOSYSTEM", "1")];

/// One commit on `main`, one on `change`; every file exercises one thing the change modes tell apart.
pub const BEFORE: &[(&str, &str)] = &[
    ("src/cart.ts", include_str!("../assets/fixture/before/src/cart.ts")),
    ("src/format.ts", include_str!("../assets/fixture/before/src/format.ts")),
    ("src/label.ts", include_str!("../assets/fixture/before/src/label.ts")),
    ("NOTES.txt", include_str!("../assets/fixture/before/NOTES.txt")),
    ("src/util.ts", include_str!("../assets/fixture/before/src/util.ts")),
];

pub const AFTER: &[(&str, &str)] = &[
    ("src/cart.ts", include_str!("../assets/fixture/after/src/cart.ts")),
    ("src/format.ts", include_str!("../assets/fixture/after/src/format.ts")),
    ("src/label.ts", include_str!("../assets/fixture/after/src/label.ts")),
    ("NOTES.txt", include_str!("../assets/fixture/after/NOTES.txt")),
    ("src/util.ts", include_str!("../assets/fixture/after/src/util.ts")),
];

/// `git <config…> <args>` in `root` with ISOLATED (plus `env`); trimmed stdout, panics on failure.
fn run(root: &str, config: &[&str], args: &[&str], env: &[(&str, &str)]) -> String {
    let out = Command::new("git")
        .args(config.iter().flat_map(|c| ["-c", c]))
        .args(args)
        .current_dir(root)
        .envs(ISOLATED)
        .envs(env.iter().copied())
        .output()
        .unwrap_or_else(|e| panic!("git {args:?}: {e}"));
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn temp_root(prefix: &str) -> (TempDir, String) {
    let dir = tempfile::Builder::new()
        .prefix(prefix)
        .tempdir()
        .expect("create a temp dir");
    // the realpath step: on macOS /var is /private/var, which repo_root returns
    let root = dir
        .path()
        .canonicalize()
        .expect("canonicalize the temp dir")
        .to_string_lossy()
        .into_owned();
    (dir, root)
}

/// A temp repo, removed on drop.
pub struct TestRepo {
    _dir: TempDir,
    root: String,
}

const TEST_USER: [&str; 2] = ["user.name=t", "user.email=t@t"];

impl TestRepo {
    /// An empty folder (no `git init`), canonicalised.
    pub fn new(prefix: &str) -> TestRepo {
        let (dir, root) = temp_root(prefix);
        TestRepo { _dir: dir, root }
    }

    pub fn root(&self) -> &str {
        &self.root
    }

    /// `git -c user.name=t -c user.email=t@t <args>`; trimmed stdout.
    pub fn git(&self, args: &[&str]) -> String {
        run(&self.root, &TEST_USER, args, &[])
    }

    /// `git` as of `seconds` since the epoch, which is what its reflogs record.
    pub fn at(&self, seconds: u64, args: &[&str]) -> String {
        run(
            &self.root,
            &TEST_USER,
            args,
            &[("GIT_COMMITTER_DATE", &format!("@{seconds} +0000"))],
        )
    }

    pub fn commit(&self, msg: &str) -> String {
        self.git(&["commit", "-q", "--allow-empty", "-m", msg])
    }

    /// `rev-parse --short=12 --verify <rev>^{commit}`, as `resolve_commit` does.
    pub async fn sha(&self, rev: &str) -> String {
        self.git(&["rev-parse", "--short=12", "--verify", &format!("{rev}^{{commit}}")])
    }

    /// ```text
    /// main ── m1 ── m2 ── merge(done) ── m3
    ///          │  └─ sibling ─ s1    │
    ///          ├─ feature ─ f1 ── f2 │
    ///          │           └─ stacked ─ k1
    ///          └─ done ─ d1 ─────────┘
    /// ```
    pub fn graph() -> TestRepo {
        let r = TestRepo::new("sloppy-code-git-");
        r.git(&["init", "-q", "-b", "main"]);
        r.commit("m1");
        r.git(&["tag", "m1"]);
        r.git(&["checkout", "-q", "-b", "feature"]);
        r.commit("f1");
        r.git(&["tag", "f1"]);
        r.commit("f2");
        r.git(&["checkout", "-q", "-b", "stacked", "f1"]);
        r.commit("k1");
        r.git(&["checkout", "-q", "-b", "done", "main"]);
        r.commit("d1");
        r.git(&["checkout", "-q", "main"]);
        r.commit("m2");
        r.git(&["tag", "m2"]);
        r.git(&["checkout", "-q", "-b", "sibling"]);
        r.commit("s1");
        r.git(&["checkout", "-q", "main"]);
        r.git(&["merge", "-q", "--no-ff", "-m", "merge done", "done"]);
        r.commit("m3");
        r
    }
}

/// `createFixture()`: BEFORE on `main`, AFTER on `change`, checked out on `change`.
pub struct Fixture {
    _dir: TempDir,
    root: String,
}

const SMOKE_USER: [&str; 3] = ["user.name=smoke", "user.email=smoke@test", "commit.gpgsign=false"];

impl Fixture {
    /// Panics when setup fails; the temp dir is removed as the panic unwinds.
    pub fn create() -> Fixture {
        let (dir, root) = temp_root("sloppy-code-smoke-");
        let f = Fixture { _dir: dir, root };
        f.git(&["init", "-q", "-b", "main"]);
        f.write_all(BEFORE);
        f.commit("before");
        f.git(&["checkout", "-q", "-b", "change"]);
        f.write_all(AFTER);
        f.commit("after");
        f
    }

    pub fn root(&self) -> &str {
        &self.root
    }

    /// Writes a file in the working tree, creating its folders.
    pub fn write(&self, path: &str, content: &str) {
        let target = Path::new(&self.root).join(path);
        std::fs::create_dir_all(target.parent().expect("a file path")).expect("create the file's folder");
        std::fs::write(target, content).expect("write the file");
    }

    /// Commits everything in the working tree on the current branch.
    pub fn commit(&self, msg: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", msg]);
    }

    fn write_all(&self, files: &[(&str, &str)]) {
        for (path, content) in files {
            self.write(path, content);
        }
    }

    fn git(&self, args: &[&str]) -> String {
        run(&self.root, &SMOKE_USER, args, &[])
    }
}
