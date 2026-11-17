//! owner: D5-WP7 — 50 §7.10: Trail (chat)
//! What the agent did on the way to an answer, as a Steps disclosure keyed `key`.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use rune::{El, ScrollSpec, Tx, col, text};
use sloppy_core::types::Step;

use crate::AppState;
use crate::ui::chat::{StepKind, StepProps, Steps, step, steps};
use crate::ui::visual::{t, ty};

#[derive(Default)]
pub struct Trail<'a> {
    /// unique per answer
    pub key: String,
    pub steps: &'a [Step],
    /// the answer is still being written and has no text yet
    pub working: bool,
    pub thinking_ms: Option<f64>,
    pub thinking_tokens: u64,
    pub prefer_open: bool,
    /// an answer is being written in this conversation (`Steps::live`)
    pub live: bool,
}

thread_local! {
    // ponytail: never pruned; one key per detail ever opened
    static OPEN: RefCell<HashSet<String>> = RefCell::default();
}

/// "Thought for 6s · read 3 files · 2 searches · static analysis", or `Working`.
pub fn summary(steps: &[Step], thinking_ms: Option<f64>, thinking_tokens: u64) -> String {
    let plain = |s: &&Step| matches!(s, Step::Tool { detail: None, .. });
    let reads = steps
        .iter()
        .filter(plain)
        .filter(|s| matches!(s, Step::Tool { text, .. } if text.starts_with("Reading")))
        .count();
    let searches = steps.iter().filter(plain).count() - reads;
    let thought = thinking_tokens > 0 || steps.iter().any(|s| matches!(s, Step::Thinking { .. }));
    let mut parts = Vec::new();
    if thought {
        parts.push(match thinking_ms.filter(|ms| *ms != 0.0) {
            // Math.round
            Some(ms) => format!("Thought for {}s", (ms / 1000.0 + 0.5).floor().max(1.0)),
            None => "Thought".into(),
        });
    }
    if reads > 0 {
        parts.push(format!("read {reads} {}", if reads == 1 { "file" } else { "files" }));
    }
    if searches > 0 {
        parts.push(format!(
            "{searches} {}",
            if searches == 1 { "search" } else { "searches" }
        ));
    }
    if steps.iter().any(|s| matches!(s, Step::Tool { detail: Some(_), .. })) {
        parts.push("static analysis".into());
    }
    if parts.is_empty() {
        "Working".into()
    } else {
        parts.join(" · ")
    }
}

/// None when there's nothing to show: no steps and no thinking tokens.
pub fn trail(p: Trail) -> Option<El> {
    if p.steps.is_empty() && p.thinking_tokens == 0 {
        return None;
    }
    let th = t();
    let last = p.steps.len().saturating_sub(1);
    let plain = |key: String, kind, text: &String, latest| {
        step(StepProps {
            key,
            kind,
            text: text.clone(),
            latest,
            ..Default::default()
        })
    };
    let children: Vec<El> = if p.steps.is_empty() {
        vec![
            text(format!(
                "About {} thinking tokens. No reasoning summary was provided.",
                p.thinking_tokens
            ))
            .font(ty::UI)
            .color(th.faint)
            .wrap(),
        ]
    } else {
        p.steps
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let latest = p.working && i == last;
                match s {
                    // what it found, e.g. the language server's answers
                    Step::Tool {
                        text: what,
                        detail: Some(found),
                    } if !latest => {
                        let key = format!("{}/{i}", p.key);
                        let open = OPEN.with_borrow(|o| o.contains(&key));
                        let pre = col()
                            .max_h(288.0)
                            .scroll(ScrollSpec { stick_bottom: false })
                            .radius(6.0)
                            .fill(th.subtle)
                            .px(8.0)
                            .py(6.0)
                            .child(text(found.clone()).font(ty::META.lh(11.0 * 1.5)).color(th.fg).wrap());
                        step(StepProps {
                            live: p.live,
                            key: key.clone(),
                            kind: StepKind::Tool,
                            text: what.clone(),
                            detail: Some(pre),
                            open,
                            on_toggle: Some(Rc::new(move |_: &mut AppState, _: &mut Tx| {
                                OPEN.with_borrow_mut(|o| {
                                    if !o.remove(&key) {
                                        o.insert(key.clone());
                                    }
                                })
                            })),
                            ..Default::default()
                        })
                    }
                    Step::Thinking { text } => plain(String::new(), StepKind::Thinking, text, latest),
                    Step::Text { text } => plain(String::new(), StepKind::Text, text, latest),
                    // keyed as it is with what it found: the same line when it finishes
                    Step::Tool { text, .. } => plain(format!("{}/{i}", p.key), StepKind::Tool, text, latest),
                }
            })
            .collect()
    };
    Some(steps(Steps {
        key: p.key,
        summary: summary(p.steps, p.thinking_ms, p.thinking_tokens),
        working: p.working,
        prefer_open: p.prefer_open,
        live: p.live,
        children,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(text: &str, detail: Option<&str>) -> Step {
        Step::Tool {
            text: text.into(),
            detail: detail.map(Into::into),
        }
    }

    #[test]
    fn summaries() {
        assert_eq!(summary(&[], None, 0), "Working");
        assert_eq!(summary(&[], None, 12), "Thought");
        assert_eq!(summary(&[], Some(6400.0), 12), "Thought for 6s");
        assert_eq!(summary(&[], Some(200.0), 12), "Thought for 1s");
        let steps = [
            Step::Thinking { text: "hm".into() },
            tool("Reading a.ts", None),
            tool("Reading b.ts", None),
            tool("Reading c.ts", None),
            tool("Searching foo", None),
            tool("Looking for bar", None),
            tool("References", Some("a.ts:1")),
        ];
        assert_eq!(
            summary(&steps, Some(6000.0), 0),
            "Thought for 6s · read 3 files · 2 searches · static analysis"
        );
        assert_eq!(
            summary(&[tool("Reading a.ts", None), tool("Searching x", None)], None, 0),
            "read 1 file · 1 search"
        );
    }
}
