//! owner: refs-svg — upstream 29b2e3d `savedRefs` in server/agents.ts

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use sloppy_core::types::{Item, Session};

/// 29b2e3d: a text block once it's all in, with the lines its refs point at as the files in the session's
/// worktree read now, to find them again once the session has moved them. Files outside it are left out.
// ponytail: read under the store's lock, as the old pump awaited them; a few files of an answer at most
pub(crate) fn saved_refs(open: Option<usize>, session: &mut Session) {
    if let Some(item) = open.and_then(|o| session.items.get_mut(o)) {
        save_item_refs(item, Path::new(&session.cwd));
    }
}

fn save_item_refs(item: &mut Item, cwd: &Path) {
    let Item::Text { text, refs } = item else {
        return;
    };
    let mut files: HashMap<PathBuf, Option<Vec<String>>> = HashMap::new();
    *refs = sloppy_chat::save_refs(text, |r| {
        let path = cwd.join(&r.path);
        let inside = path.starts_with(cwd) && !path.components().any(|c| c == std::path::Component::ParentDir);
        if !inside || path == cwd {
            return None;
        }
        let lines = files.entry(path.clone()).or_insert_with(|| {
            std::fs::read_to_string(&path)
                .ok()
                .map(|t| t.split('\n').map(str::to_string).collect())
        });
        let start = (r.start as usize).saturating_sub(1);
        lines
            .as_ref()
            .map(|l| l[start.min(l.len())..(r.end as usize).clamp(start.min(l.len()), l.len())].to_vec())
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    // 29b2e3d: a session's answer keeps its refs' lines as its worktree had them, nothing outside it
    #[test]
    fn a_text_block_saves_its_refs_lines_from_the_worktree() {
        let dir = std::env::temp_dir().join(format!("sloppy-refs-svg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.ts"), "one\ntwo\nthree\n").unwrap();
        let text = "See a.ts:2-3, ../x.ts:1 and /etc/hosts.ts:1".to_string();
        let mut item = Item::Text { text, refs: None };
        save_item_refs(&mut item, &dir);
        let _ = std::fs::remove_dir_all(&dir);
        let Item::Text { refs, .. } = &item else { unreachable!() };
        assert_eq!(refs, &Some([("a.ts:2-3".to_string(), "two\nthree".to_string())].into()));
    }
}
