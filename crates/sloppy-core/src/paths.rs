//! owner: P0 (C-WP1) — 02 §8.1, C-R4, C-R5, S2
//! Where things live on disk. Every fn reads the env at call time.

use std::path::{Path, PathBuf};

use crate::env::var;

pub fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_default()
}

/// `GUIDES_DIR` resolved against the cwd, else the packaged Electron userData folder.
pub fn guides_dir() -> PathBuf {
    match var("GUIDES_DIR") {
        // ponytail: joined, not normalised like Node's path.resolve; `..` segments stay as written
        Some(dir) => std::env::current_dir().unwrap_or_default().join(dir),
        None => config_dir().join("sloppy-code").join("guides"),
    }
}

/// Per repo root (the worktree toplevel): guides, threads, sessions/, analysis/, clangd/.
pub fn repo_dir(root: &str) -> PathBuf {
    guides_dir().join(path_slug(root))
}

/// Images pasted into an agent's field, kept for the messages they're sent with.
pub fn images_dir() -> PathBuf {
    guides_dir().join("images")
}

pub fn settings_dir() -> PathBuf {
    home().join(".sloppy-code")
}

pub fn agent_settings_path() -> PathBuf {
    settings_dir().join("agent-settings.json")
}

pub fn worktrees_dir() -> PathBuf {
    var("WORKTREES_DIR").map_or_else(|| settings_dir().join("worktrees"), PathBuf::from)
}

pub fn claude_projects_dir() -> PathBuf {
    var("CLAUDE_CONFIG_DIR")
        .map_or_else(|| home().join(".claude"), PathBuf::from)
        .join("projects")
}

pub fn prefs_path() -> PathBuf {
    config_dir().join("sloppy-code").join("prefs.json")
}

/// The bundled resources (D6 uses `lsp/node_modules` inside it).
pub fn resources_dir() -> PathBuf {
    if let Some(dir) = var("SLOPPY_RESOURCES") {
        return PathBuf::from(dir);
    }
    if cfg!(debug_assertions) {
        return PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources");
    }
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(PathBuf::from))
        .unwrap_or_default();
    release_resources(&exe_dir)
}

fn release_resources(exe_dir: &Path) -> PathBuf {
    if exe_dir.ends_with("Contents/MacOS") {
        return exe_dir.join("../Resources");
    }
    exe_dir.join("resources")
}

fn config_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| home().join(".config"))
}

/// C-R4: every UTF-16 code unit that isn't ASCII alphanumeric becomes `-`, so a non-BMP char
/// becomes `--` (S2, on-disk compatibility).
pub fn path_slug(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else {
            out.extend(std::iter::repeat_n('-', c.len_utf16()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs() {
        assert_eq!(path_slug("/Users/me/x.y"), "-Users-me-x-y");
        assert_eq!(path_slug("/a/😀b"), "-a---b");
        assert_eq!(path_slug("é"), "-");
    }

    #[test]
    fn env_overrides_paths() {
        let _lock = crate::env::test_lock();
        let _g = crate::env::override_var("GUIDES_DIR", Some("/g"));
        let _w = crate::env::override_var("WORKTREES_DIR", Some("/w"));
        let _c = crate::env::override_var("CLAUDE_CONFIG_DIR", Some("/c"));
        assert_eq!(repo_dir("/r/x"), PathBuf::from("/g/-r-x"));
        assert_eq!(worktrees_dir(), PathBuf::from("/w"));
        assert_eq!(claude_projects_dir(), PathBuf::from("/c/projects"));
    }

    #[test]
    fn app_bundle_resources_are_contents_resources() {
        let r = release_resources(Path::new("/Applications/sloppy-code.app/Contents/MacOS"));
        assert!(r.ends_with("Contents/MacOS/../Resources"));
        assert_eq!(
            release_resources(Path::new("/opt/bin")),
            PathBuf::from("/opt/bin/resources")
        );
    }

    #[test]
    fn debug_resources_are_the_workspace_folder() {
        let _lock = crate::env::test_lock();
        let _r = crate::env::override_var("SLOPPY_RESOURCES", None);
        assert!(resources_dir().ends_with("../../resources"));
    }
}
