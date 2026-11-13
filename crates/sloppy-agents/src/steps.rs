//! owner: D8-WP10 — 80 §6.9–6.10 R78–R80: fold_steps, summarize

use std::collections::HashSet;

use sloppy_core::types::Item;

/// Only `Item::Tool` and `Item::Thinking`.
pub type Step = Item;

/// A transcript entry as shown: an item, or a run of steps.
#[derive(Debug, Clone, PartialEq)]
pub enum Shown {
    Item(Item),
    Steps(Vec<Step>),
}

/// R78
pub fn fold_steps(items: &[Item]) -> Vec<Shown> {
    let mut out: Vec<Shown> = Vec::new();
    for item in items {
        match item {
            Item::Thinking { text } if text.trim().is_empty() => {}
            Item::Tool { .. } | Item::Thinking { .. } => match out.last_mut() {
                Some(Shown::Steps(steps)) => steps.push(item.clone()),
                _ => out.push(Shown::Steps(vec![item.clone()])),
            },
            _ => out.push(Shown::Item(item.clone())),
        }
    }
    out
}

const KNOWN: [&str; 11] = [
    "Read",
    "Edit",
    "Write",
    "Bash",
    "Grep",
    "Glob",
    "WebFetch",
    "WebSearch",
    "Agent",
    "Task",
    "TodoWrite",
];

fn counted(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// R79: "Thought · read 6 files · ran 3 commands · edited 2 files"; `""` when nothing is left.
pub fn summarize(steps: &[Step]) -> String {
    let tools: Vec<(&str, &str)> = steps
        .iter()
        .filter_map(|s| match s {
            Item::Tool { name, title, .. } => Some((name.as_str(), title.as_str())),
            _ => None,
        })
        .collect();
    let named = |names: &[&str]| tools.iter().filter(|(n, _)| names.contains(n)).count();
    let files = |names: &[&str]| {
        tools
            .iter()
            .filter(|(n, _)| names.contains(n))
            .map(|(_, t)| *t)
            .collect::<HashSet<_>>()
            .len()
    };
    let (read, ran, edited) = (files(&["Read"]), named(&["Bash"]), files(&["Edit", "Write"]));
    let (searches, lookups, agents) = (
        named(&["Grep", "Glob"]),
        named(&["WebFetch", "WebSearch"]),
        named(&["Agent", "Task"]),
    );
    let other = tools.iter().filter(|(n, _)| !KNOWN.contains(n)).count();
    let parts = [
        steps
            .iter()
            .any(|s| matches!(s, Item::Thinking { .. }))
            .then(|| "thought".to_string()),
        (read > 0).then(|| format!("read {}", counted(read, "file", "files"))),
        (ran > 0).then(|| format!("ran {}", counted(ran, "command", "commands"))),
        (edited > 0).then(|| format!("edited {}", counted(edited, "file", "files"))),
        (searches > 0).then(|| counted(searches, "search", "searches")),
        (lookups > 0).then(|| counted(lookups, "web lookup", "web lookups")),
        (agents > 0).then(|| counted(agents, "agent", "agents")),
        (named(&["TodoWrite"]) > 0).then(|| "updated the todos".to_string()),
        (other > 0).then(|| counted(other, "other step", "other steps")),
    ];
    let text = parts.into_iter().flatten().collect::<Vec<_>>().join(" · ");
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}
