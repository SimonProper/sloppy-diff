//! owner: D1-WP2 — 10 §6.6: scan_repos, get_repos, rescan_repos, pick_repo
//! While fixtures are on the API fns come from `fake/repos.rs` (04 §4, gaps/INT-fixtures.md).
//!
//! Finds git repositories by walking the home folder (or `REPO_ROOTS`). Junk is kept out by construction:
//! a folder with a `.git` is a repo and the walk stops there, hidden and heavy folders are skipped,
//! symlinks aren't followed, depth and time are capped. Only the file system is read, never git.

use std::path::PathBuf;

use sloppy_core::Result;
use sloppy_core::types::Scan;

#[path = "fake/repos.rs"]
mod fake;

sloppy_core::io_fns! { real, fake;
    pub async fn get_repos() -> Result<Scan>;
    pub async fn pick_repo(folder: PathBuf) -> Result<String>;
    pub async fn rescan_repos() -> Result<Scan>;
    pub async fn scan_repos() -> Scan;
}

mod real {
    use std::collections::VecDeque;
    use std::path::{Component, Path, PathBuf};
    use std::sync::{Mutex, PoisonError};
    use std::time::{Duration, Instant, UNIX_EPOCH};

    use futures::FutureExt;
    use sloppy_core::cache::SharedResult;
    use sloppy_core::env::var;
    use sloppy_core::js::{is_js_space, js_trim};
    use sloppy_core::json::now_iso;
    use sloppy_core::types::{FoundRepo, Scan, repo_name};
    use sloppy_core::{Error, Result};

    const SKIP: [&str; 13] = [
        "node_modules",
        "bower_components",
        "vendor",
        "target",
        "dist",
        "build",
        "out",
        "coverage",
        "venv",
        "__pycache__",
        "site-packages",
        "Pods",
        "DerivedData",
    ];
    /// Only skipped directly under the home folder; deeper folders with these names may be projects.
    /// Desktop, Documents and Downloads are the folders macOS asks about before an app reads them: a walk into
    /// them asked on every fresh install, for repos that are seldom there. One that is there is opened with
    /// Open folder (macOS asks then), or found by naming the folder in `REPO_ROOTS`.
    const SKIP_IN_HOME: [&str; 10] = [
        "Library",
        "Applications",
        "Movies",
        "Music",
        "Pictures",
        "Public",
        "go",
        "Desktop",
        "Documents",
        "Downloads",
    ];
    const MAX_FOLDERS: u64 = 200_000;
    const BUDGET: Duration = Duration::from_secs(10);
    const CONCURRENCY: usize = 32;
    /// D1-R55: a scan takes a moment, reuse it for a while unless a rescan is asked for.
    const FRESH: Duration = Duration::from_secs(10 * 60);

    /// D1-R51–R54: a breadth-first fs walk, no git.
    pub async fn scan_repos() -> Scan {
        let started = Instant::now();
        let home = sloppy_core::paths::home();
        // `Number(REPO_SCAN_DEPTH) || 6`
        let depth = var("REPO_SCAN_DEPTH")
            .and_then(|d| js_trim(&d).parse::<f64>().ok())
            .filter(|d| *d != 0.0 && !d.is_nan())
            .unwrap_or(6.0);
        let roots = roots(&home);
        let mut found = Vec::new();
        let mut folders = 0u64;
        let mut truncated = false;

        let mut queue: VecDeque<(PathBuf, u32)> = roots.iter().map(|r| (r.clone(), 0)).collect();
        while !queue.is_empty() {
            if started.elapsed() > BUDGET || folders > MAX_FOLDERS {
                truncated = true;
                break;
            }
            let batch: Vec<_> = queue.drain(..queue.len().min(CONCURRENCY)).collect();
            folders += batch.len() as u64;
            let reads = batch.into_iter().map(|(path, level)| {
                let home = home.clone();
                tokio::task::spawn_blocking(move || read_folder(path, level, depth, &home))
            });
            for read in futures::future::join_all(reads).await {
                match read {
                    Ok(Folder::Repo(path)) => found.push(path),
                    Ok(Folder::Children(children)) => queue.extend(children),
                    Err(_) => {}
                }
            }
        }

        let mut repos = tokio::task::spawn_blocking(move || found.iter().map(|p| describe(p)).collect())
            .await
            .unwrap_or_else(|_| Vec::new());
        repos.sort_by(|a: &FoundRepo, b: &FoundRepo| {
            b.active.as_deref().unwrap_or("").cmp(a.active.as_deref().unwrap_or(""))
        });
        Scan {
            home: home.to_string_lossy().into_owned(),
            roots: roots.iter().map(|r| r.to_string_lossy().into_owned()).collect(),
            repos,
            scanned_at: now_iso(),
            ms: started.elapsed().as_millis() as u64,
            folders,
            truncated,
        }
    }

    /// `cached_scan(false)`, shared for 10 min (D1-R55).
    pub async fn get_repos() -> Result<Scan> {
        cached_scan(false).await
    }

    /// `cached_scan(true)`; the caller `Bridge::set()`s the get_repos slot.
    pub async fn rescan_repos() -> Result<Scan> {
        cached_scan(true).await
    }

    /// `repo_root(folder)`; the dialog runs in the UI (D1-R31). A folder inside a repo opens the whole repo.
    pub async fn pick_repo(folder: PathBuf) -> Result<String> {
        sloppy_git::repo_root(&folder.to_string_lossy())
            .await
            .map_err(|_| Error::bad(format!("{} is not inside a git repository", folder.display())))
    }

    /// The kept scan and when it started.
    static STORE: Mutex<Option<(Instant, SharedResult<Scan>)>> = Mutex::new(None);

    fn store() -> std::sync::MutexGuard<'static, Option<(Instant, SharedResult<Scan>)>> {
        STORE.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn cached_scan(refresh: bool) -> SharedResult<Scan> {
        let mut store_now = store();
        if !refresh
            && let Some((at, scan)) = store_now.as_ref()
            && at.elapsed() < FRESH
        {
            return scan.clone();
        }
        let at = Instant::now();
        // spawned, so the scan finishes (and is kept) even if the asking view goes away
        let task = sloppy_core::spawn(scan_repos());
        let scan = async move {
            task.await.map_err(|e| {
                // a failed scan isn't kept; `at` tells this store from a newer one
                let mut s = store();
                if s.as_ref().is_some_and(|(kept, _)| *kept == at) {
                    *s = None;
                }
                Error::msg(e.to_string())
            })
        }
        .boxed()
        .shared();
        *store_now = Some((at, scan.clone()));
        scan
    }

    /// `REPO_ROOTS` split on `:`, else the home folder; each resolved (D1-R51).
    fn roots(home: &Path) -> Vec<PathBuf> {
        let cwd = std::env::current_dir().unwrap_or_default();
        let configured: Vec<PathBuf> = var("REPO_ROOTS")
            .map(|r| {
                r.split(':')
                    .filter(|s| !s.is_empty())
                    .map(|s| resolve(&cwd, Path::new(s)))
                    .collect()
            })
            .unwrap_or_default();
        if configured.is_empty() {
            vec![resolve(&cwd, home)]
        } else {
            configured
        }
    }

    /// Node's `path.resolve(base, p)`: absolute and lexically normalised, symlinks untouched.
    fn resolve(base: &Path, p: &Path) -> PathBuf {
        let mut out = base.to_path_buf();
        for c in p.components() {
            match c {
                Component::ParentDir => {
                    out.pop();
                }
                Component::CurDir => {}
                c => out.push(c),
            }
        }
        out
    }

    enum Folder {
        Repo(PathBuf),
        Children(Vec<(PathBuf, u32)>),
    }

    /// One folder of the walk (D1-R52). An unreadable folder yields what was read before the failure.
    fn read_folder(path: PathBuf, level: u32, depth: f64, home: &Path) -> Folder {
        let mut children = Vec::new();
        let Ok(entries) = std::fs::read_dir(&path) else {
            return Folder::Children(children);
        };
        let in_home = path == home;
        let mut is_repo = false;
        for entry in entries {
            let Ok(entry) = entry else {
                return Folder::Children(children);
            };
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name == ".git" {
                // a .git file is a linked worktree's (or a submodule's): not a project of its own, nor walked into;
                // nor is a .git folder without a HEAD (a checkout left half made)
                if !entry.file_type().is_ok_and(|t| t.is_dir()) || !entry.path().join("HEAD").is_file() {
                    return Folder::Children(Vec::new());
                }
                is_repo = true;
                continue;
            }
            // the entry's own type: a symlink to a folder is not a folder
            let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
            if !is_dir || name.starts_with('.') {
                continue;
            }
            if SKIP.contains(&&*name) || (in_home && SKIP_IN_HOME.contains(&&*name)) {
                continue;
            }
            if f64::from(level + 1) <= depth {
                children.push((entry.path(), level + 1));
            }
        }
        if is_repo {
            Folder::Repo(path)
        } else {
            Folder::Children(children)
        }
    }

    fn read(path: &Path) -> Option<String> {
        std::fs::read(path)
            .ok()
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    }

    /// D1-R53: name, branch, last activity and remote, read straight from the .git folder.
    fn describe(path: &Path) -> FoundRepo {
        let git_dir = path.join(".git");
        let head = read(&git_dir.join("HEAD")).unwrap_or_default();
        let branch = line_after(&head, "ref: refs/heads/").map(|b| js_trim(b).to_string());
        let newest = ["logs/HEAD", "index", "HEAD", "FETCH_HEAD"]
            .iter()
            .filter_map(|f| {
                let modified = std::fs::metadata(git_dir.join(f)).ok()?.modified().ok()?;
                Some(modified.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64)
            })
            .max()
            .unwrap_or(0);
        let config = read(&git_dir.join("config")).unwrap_or_default();
        let path = path.to_string_lossy().into_owned();
        FoundRepo {
            name: repo_name(&path).to_string(),
            path,
            branch,
            active: (newest > 0).then(|| iso_from_ms(newest)),
            remote: origin_url(&config),
        }
    }

    /// `/^{prefix}(.+)$/m` group 1.
    fn line_after<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
        text.split(['\n', '\r'])
            .find_map(|l| l.strip_prefix(prefix).filter(|rest| !rest.is_empty()))
    }

    /// `/\[remote "origin"\][^[]*?url\s*=\s*(.+)/` group 1, trimmed.
    fn origin_url(config: &str) -> Option<String> {
        const HEADER: &str = "[remote \"origin\"]";
        config.match_indices(HEADER).find_map(|(i, _)| {
            let rest = &config[i + HEADER.len()..];
            let section = rest.find('[').unwrap_or(rest.len());
            rest.match_indices("url")
                .take_while(|(j, _)| *j <= section)
                .find_map(|(j, _)| {
                    let value = rest[j + 3..].trim_start_matches(is_js_space).strip_prefix('=')?;
                    let line = value.trim_start_matches(is_js_space).split(['\n', '\r']).next()?;
                    (!line.is_empty()).then(|| js_trim(line).to_string())
                })
        })
    }

    /// JS `new Date(ms).toISOString()` for ms ≥ 0.
    // ponytail: civil-from-days by hand because sloppy-app has no chrono dep; years 0000–9999 only.
    fn iso_from_ms(ms: u64) -> String {
        let (secs, millis) = (ms / 1000, ms % 1000);
        let (days, rem) = ((secs / 86_400) as i64, secs % 86_400);
        let z = days + 719_468;
        let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = yoe + era * 400 + i64::from(m <= 2);
        let (h, min, s) = (rem / 3600, rem / 60 % 60, rem % 60);
        format!("{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:{s:02}.{millis:03}Z")
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn iso_like_js() {
            assert_eq!(iso_from_ms(1), "1970-01-01T00:00:00.001Z");
            assert_eq!(iso_from_ms(951_782_400_000), "2000-02-29T00:00:00.000Z");
            assert_eq!(iso_from_ms(4_102_444_799_999), "2099-12-31T23:59:59.999Z");
        }

        /// The folders macOS asks about are left alone under the home folder, and walked anywhere deeper.
        #[test]
        fn the_walk_stays_out_of_the_folders_macos_asks_about() {
            let home = std::env::temp_dir().join(format!("sloppy-scan-{}", std::process::id()));
            for d in ["Documents", "Downloads", "Desktop", "code/Documents"] {
                std::fs::create_dir_all(home.join(d)).unwrap();
            }
            let names = |path: PathBuf| match read_folder(path, 0, 6.0, &home) {
                Folder::Children(c) => c.into_iter().map(|(p, _)| p.file_name().unwrap().to_owned()).collect(),
                Folder::Repo(_) => Vec::new(),
            };
            assert_eq!(names(home.clone()), ["code"]);
            assert_eq!(names(home.join("code")), ["Documents"]);
            std::fs::remove_dir_all(&home).unwrap();
        }

        /// A checkout with a .git folder is a project; a linked worktree, whose .git is a file, isn't, nor a HEADless .git.
        #[test]
        fn worktrees_are_not_projects() {
            let home = std::env::temp_dir().join(format!("sloppy-scan-wt-{}", std::process::id()));
            std::fs::create_dir_all(home.join("app/.git")).unwrap();
            std::fs::write(home.join("app/.git/HEAD"), "ref: refs/heads/main\n").unwrap();
            std::fs::create_dir_all(home.join("broken/.git/info")).unwrap();
            std::fs::create_dir_all(home.join("app-wt/src")).unwrap();
            std::fs::write(home.join("app-wt/.git"), "gitdir: ../app/.git/worktrees/app-wt\n").unwrap();
            assert!(matches!(read_folder(home.join("app"), 1, 6.0, &home), Folder::Repo(_)));
            assert!(matches!(read_folder(home.join("app-wt"), 1, 6.0, &home), Folder::Children(c) if c.is_empty()));
            assert!(matches!(read_folder(home.join("broken"), 1, 6.0, &home), Folder::Children(c) if c.is_empty()));
            std::fs::remove_dir_all(&home).unwrap();
        }

        #[test]
        fn origin_like_the_regex() {
            let url = |c: &str| origin_url(c);
            assert_eq!(
                url("[remote \"origin\"]\n\turl = git@x:a/b.git\n"),
                Some("git@x:a/b.git".into())
            );
            assert_eq!(
                url("[remote \"origin\"]\n\tfetch = +r\n\turl=https://x \n"),
                Some("https://x".into())
            );
            assert_eq!(url("[remote \"origin\"]\n[branch \"main\"]\n\turl = no\n"), None);
            assert_eq!(url("[remote \"up\"]\n\turl = no\n"), None);
            assert_eq!(url(""), None);
        }

        #[test]
        fn resolves_like_node() {
            let base = Path::new("/a/b");
            assert_eq!(resolve(base, Path::new("c/../d/./")), PathBuf::from("/a/b/d"));
            assert_eq!(resolve(base, Path::new("/x/y/")), PathBuf::from("/x/y"));
        }

        #[tokio::test]
        #[allow(clippy::await_holding_lock, reason = "test_lock serialises the env overrides")]
        async fn scans_are_shared_until_a_rescan() {
            let _lock = sloppy_core::env::test_lock();
            let dir = std::env::temp_dir().join(format!("sloppy-code-cached-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let _roots = sloppy_core::env::override_var("REPO_ROOTS", dir.to_str());
            let a = get_repos().await.unwrap();
            assert!(get_repos().await.unwrap() == a);
            tokio::time::sleep(Duration::from_millis(5)).await;
            let c = rescan_repos().await.unwrap();
            assert_ne!(c.scanned_at, a.scanned_at);
            assert!(get_repos().await.unwrap() == c);
            std::fs::remove_dir_all(dir).unwrap();
        }
    }
}
