//! owner: D8-WP10 — 80 §9.4 `steps.test.ts` goldens (R78, R79, R80)

use sloppy_agents::steps::{Shown, Step, fold_steps, summarize};
use sloppy_core::types::{Item, Mode, next_mode};

fn tool(name: &str, title: &str) -> Step {
    Item::Tool {
        id: title.into(),
        name: name.into(),
        title: title.into(),
        detail: None,
        output: None,
        failed: None,
        done: true,
    }
}

fn thinking(text: &str) -> Item {
    Item::Thinking { text: text.into() }
}

#[test]
fn folds_each_run_of_tool_calls_and_thinking_leaving_text_between_them() {
    let shown = fold_steps(&[
        thinking("hm"),
        tool("Read", "a.ts"),
        Item::Text {
            text: "Found it.".into(),
            refs: None,
        },
        thinking(""),
        tool("Edit", "a.ts"),
    ]);
    let got: Vec<String> = shown
        .iter()
        .map(|s| match s {
            Shown::Steps(steps) => steps.len().to_string(),
            Shown::Item(Item::Text { .. }) => "text".into(),
            Shown::Item(other) => format!("{other:?}"),
        })
        .collect();
    assert_eq!(got, ["2", "text", "1"]);
}

#[test]
fn counts_files_once_however_often_they_were_read_or_edited() {
    let steps = [
        thinking("hm"),
        tool("Read", "a.ts"),
        tool("Read", "a.ts"),
        tool("Read", "b.ts"),
        tool("Bash", "pnpm test"),
        tool("Edit", "a.ts"),
        tool("Write", "c.ts"),
        tool("Grep", "foo"),
        tool("mcp__x__y", ""),
    ];
    assert_eq!(
        summarize(&steps),
        "Thought · read 2 files · ran 1 command · edited 2 files · 1 search · 1 other step"
    );
}

#[test]
fn cycles_as_claude_code_does_never_on_to_bypass() {
    assert_eq!(next_mode(Mode::Default), Mode::AcceptEdits);
    assert_eq!(next_mode(Mode::Plan), Mode::Default);
    assert_eq!(next_mode(Mode::BypassPermissions), Mode::Default);
}

// R79 edge cases (NEW, by inspection of steps.ts)

#[test]
fn plurals_and_the_remaining_parts() {
    let steps = [
        tool("Grep", "a"),
        tool("Glob", "b"),
        tool("WebFetch", "u"),
        tool("Agent", "x"),
        tool("Task", "y"),
        tool("TodoWrite", ""),
        tool("Bash", "ls"),
        tool("Bash", "ls"),
    ];
    assert_eq!(
        summarize(&steps),
        "Ran 2 commands · 2 searches · 1 web lookup · 2 agents · updated the todos"
    );
}

#[test]
fn nothing_left_is_empty_rather_than_a_crash() {
    assert_eq!(summarize(&[]), "");
}

#[test]
fn every_other_item_breaks_the_run() {
    let shown = fold_steps(&[
        Item::Notice { text: "n".into() },
        thinking("  "),
        tool("Read", "a.ts"),
        thinking("then"),
    ]);
    assert_eq!(
        shown,
        [
            Shown::Item(Item::Notice { text: "n".into() }),
            Shown::Steps(vec![tool("Read", "a.ts"), thinking("then")]),
        ]
    );
}
