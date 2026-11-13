//! owner: D7-WP8 — 70 §7.9: ResolveButton

use std::collections::HashMap;
use std::path::Path;

use rune::{El, el, text};
use sloppy_core::types::ReviewThread;

use super::comments::{target, write};
use crate::AppState;
use crate::ui::visual::{Radius, t, ty};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Resolving {
    pub busy: bool,
    pub failure: String,
}

#[derive(Default)]
pub struct ResolveUi {
    /// keyed by thread id
    pub resolving: HashMap<String, Resolving>,
}

/// 70 §7.9; nothing unless the viewer may resolve the thread.
pub fn resolve_button(s: &AppState, thread: &ReviewThread) -> El {
    if !thread.can_resolve {
        return el();
    }
    let th = t();
    let st = s.pr.resolve.resolving.get(&thread.id).cloned().unwrap_or_default();
    let resolved = thread.is_resolved;
    let label = match (st.busy, resolved) {
        (true, true) => "Unresolving…",
        (true, false) => "Resolving…",
        (false, true) => "Unresolve",
        (false, false) => "Resolve",
    };
    let mut b = el()
        .key(format!("resolve/{}", thread.id))
        .role("button")
        .focusable(true)
        .label(label)
        .px(6.0)
        .radius(th.radius(Radius::Full))
        .hover_group()
        .hover(th.subtle)
        .child(
            text(label)
                .font(ty::META)
                .color(if st.failure.is_empty() { th.muted } else { th.del })
                .group_color(th.fg),
        );
    if !st.failure.is_empty() {
        b = b.help(st.failure.clone());
    }
    if st.busy {
        return b.opacity(0.5).disabled(true);
    }
    let id = thread.id.clone();
    b.on_press(move |s: &mut AppState| press(s, &id, resolved))
}

fn press(s: &mut AppState, id: &str, resolved: bool) {
    let Some((repo, number)) = target(s) else { return };
    s.pr.resolve.resolving.insert(
        id.to_string(),
        Resolving {
            busy: true,
            failure: String::new(),
        },
    );
    let b = s.shell.bridge().clone();
    let (thread, key) = (id.to_string(), id.to_string());
    write(
        &b,
        async move { sloppy_gh::set_resolved(Path::new(&repo), number, &thread, !resolved).await },
        move |s, _, r| {
            let st = s.pr.resolve.resolving.entry(key).or_default();
            st.busy = false;
            if let Err(e) = r {
                st.failure = e;
            }
        },
    );
}
