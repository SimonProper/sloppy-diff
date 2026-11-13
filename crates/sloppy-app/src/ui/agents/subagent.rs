//! owner: D8-WP10 — 80 §7.3: Subagent
//! The stream is started and stopped by SessionView when the Agent step opens and closes (`open_step`);
//! this view reads what landed in `s.agents.session_view.subagents[tool_use_id]`.

use rune::{Cx, El, col, text};
use sloppy_agents::steps::{Shown, Step, fold_steps};
use sloppy_core::types::Item;

use crate::AppState;
use crate::ui::chat::{MarkdownOpts, markdown, model_markdown};
use crate::ui::visual::{alpha, t, ty};

/// R103: the conversation of an Agent/Task tool; `steps` is the parent's renderer, so nested agents open the same way.
pub fn subagent(
    s: &AppState,
    cx: &mut Cx<AppState>,
    repo: &str,
    id: &str,
    tool_use_id: &str,
    steps: fn(&AppState, &mut Cx<AppState>, &[Step]) -> El,
) -> El {
    let t = t();
    let note = |s: &str| col().px(10.0).child(text(s).font(ty::UI).color(t.faint).wrap());
    let items = match s.agents.session_view.subagents.get(tool_use_id) {
        None => return note("Reading its conversation…"),
        Some(None) => return note("No conversation of its own to show"),
        Some(Some(items)) => items,
    };
    // the prompt is the step's already
    let items: Vec<Item> = items
        .iter()
        .filter(|i| !matches!(i, Item::User { .. }))
        .cloned()
        .collect();
    let shown = fold_steps(&items);
    if shown.is_empty() {
        return col();
    }
    let entries = shown.into_iter().filter_map(|item| match item {
        Shown::Steps(list) => Some(steps(s, cx, &list)),
        Shown::Item(Item::Text { text, .. }) if !text.trim().is_empty() => Some(markdown(
            &model_markdown(&text),
            MarkdownOpts {
                selectable: true,
                base_size: Some(12.5),
                ..Default::default()
            },
        )),
        Shown::Item(Item::Notice { text: n }) => Some(
            col()
                .w_full()
                .items_center()
                .child(text(n).font(ty::META).color(t.muted).wrap()),
        ),
        Shown::Item(_) => None,
    });
    // top and bottom `line` borders: Rune borders are all-round, so 1 px rules
    let rule = || col().w_full().h(1.0).fill(t.line).a11y_hidden();
    col()
        .key(format!("subagent/{tool_use_id}"))
        .w_full()
        .child(rule())
        .child(
            col()
                .w_full()
                .fill(alpha(t.canvas, 50.0))
                .px(10.0)
                .py(8.0)
                .gap(6.0)
                .children(entries),
        )
        .child(rule())
}
