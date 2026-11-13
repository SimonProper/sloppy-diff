//! owner: D5-WP6 — 50 §7.10: TurnMeta
//! The row is keyed `key`, its Copy button `{key}/copy`. When each `Copied` began is kept here per
//! `key` (gap D5-WP0-7); the app's poll calls [`poll`] so the label turns back (GAP(D5-WP6-2)).

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use rune::{El, Tx, row, text};

use crate::AppState;
use crate::ui::visual::t;
use crate::ui::visual::type_ as ty;

#[derive(Default)]
pub struct TurnMeta {
    /// unique per instance: `Copied` is shown for 1200 ms under it
    pub key: String,
    /// empty parts are dropped, the rest joined ` · `
    pub parts: Vec<String>,
    pub error: Option<String>,
    /// Some = a `Copy` button copying it
    pub copy: Option<String>,
    pub children: Vec<El>,
}

const COPIED_FOR: Duration = Duration::from_millis(1200);

thread_local! {
    static COPIED: RefCell<HashMap<String, Instant>> = RefCell::new(HashMap::new());
}

pub fn turn_meta(p: TurnMeta) -> El {
    let t = t();
    let font = ty::META.features(ty::TNUM);
    let mut out = row()
        .key(p.key.clone())
        .mt(10.0)
        .h(16.0)
        .gap(8.0)
        .items_center()
        .min_w(0.0);
    if let Some(error) = p.error {
        out = out.child(
            text(error.clone())
                .key(format!("{}/error", p.key))
                .font(font)
                .color(t.del)
                .truncate()
                .min_w(0.0)
                .shrink()
                .help(error),
        );
    }
    let parts: Vec<&str> = p.parts.iter().map(String::as_str).filter(|s| !s.is_empty()).collect();
    if !parts.is_empty() {
        out = out.child(text(parts.join(" · ")).font(font).color(t.faint));
    }
    if let Some(copy) = p.copy {
        let copied = COPIED.with_borrow(|c| c.get(&p.key).is_some_and(|at| at.elapsed() < COPIED_FOR));
        let key = p.key.clone();
        out = out.child(
            row()
                .key(format!("{}/copy", p.key))
                .role("button")
                .focusable(true)
                .hover_group()
                .child(
                    text(if copied { "Copied" } else { "Copy" })
                        .font(font)
                        .color(t.faint)
                        .group_color(t.fg),
                )
                .on_press_tx(move |s: &mut AppState, tx: &mut Tx| {
                    tx.copy(copy.clone());
                    // I9 / D5-R89: a copy outside the diff is never a code reference
                    s.diff.clear_last_copy();
                    COPIED.with_borrow_mut(|c| c.insert(key.clone(), Instant::now()));
                    tx.wake_after(COPIED_FOR);
                }),
        );
    }
    out.children(p.children)
}

/// True when a `Copied` label is due back to `Copy` (the app's poll re-runs the view).
pub fn poll() -> bool {
    COPIED.with_borrow_mut(|c| {
        let before = c.len();
        c.retain(|_, at| at.elapsed() < COPIED_FOR);
        c.len() != before
    })
}
