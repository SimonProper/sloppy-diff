//! owner: D7-WP8 — 70 §7.9: ResolveButton

use std::collections::HashMap;
use std::path::Path;

use rune::{El, el, row, text};
use sloppy_core::types::ReviewThread;

use super::comments::{target, write};
use crate::AppState;
use crate::ui::visual::icons::icon_sw;
use crate::ui::visual::{Icon, Radius, alpha, t, ty};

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

/// 70 §7.9: Resolve on an open thread, and on a resolved one a green Resolved pill with a tick, which unresolves
/// it when pressed. Only the pill, and nothing to press, unless the viewer may resolve the thread.
pub fn resolve_button(s: &AppState, thread: &ReviewThread) -> El {
    let resolved = thread.is_resolved;
    if !thread.can_resolve && !resolved {
        return el();
    }
    let th = t();
    let st = s.pr.resolve.resolving.get(&thread.id).cloned().unwrap_or_default();
    // what a press does, for a reader; the pill itself says Resolved
    let label = match (st.busy, resolved) {
        (true, true) => "Unresolving…",
        (true, false) => "Resolving…",
        (false, true) => "Unresolve",
        (false, false) => "Resolve",
    };
    let pill = resolved && !st.busy;
    let color = match (st.failure.is_empty(), pill) {
        (false, _) => th.del,
        (true, true) => th.add,
        (true, false) => th.muted,
    };
    let mut b = row()
        .key(format!("resolve/{}", thread.id))
        .label(label)
        .px(6.0)
        .gap(4.0)
        .items_center()
        .radius(th.radius(Radius::Full));
    let mut words = text(if pill { "Resolved" } else { label }).font(ty::META).color(color);
    if pill {
        // the guide's Reviewed pill, smaller
        b = b
            .border(1.0, alpha(th.add, 40.0))
            .fill(alpha(th.add, 10.0))
            .child(icon_sw(Icon::Check, 10.0, color, 2.0));
    } else {
        b = b.hover_group().hover(th.subtle);
        words = words.group_color(th.fg);
    }
    b = b.child(words);
    if !thread.can_resolve {
        return b;
    }
    b = b.role("button").focusable(true);
    if !st.failure.is_empty() {
        b = b.help(st.failure.clone());
    } else if pill {
        b = b.help("Unresolve");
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
