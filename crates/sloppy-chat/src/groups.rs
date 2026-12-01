//! owner: D5-WP1 — 50 §6.5: group_threads, section_label, short_lines

use sloppy_core::types::{Guide, Thread, order_sections};

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    /// "current" | "outdated"
    pub key: &'static str,
    pub label: &'static str,
    pub threads: Vec<Thread>,
}

/// D5-R43.
pub fn group_threads(list: &[Thread]) -> Vec<Group> {
    let last = |t: &Thread| t.messages.last().map_or(&t.created_at, |m| &m.created_at).clone();
    let recent = |outdated: bool| {
        let mut threads: Vec<Thread> = list.iter().filter(|t| t.outdated == outdated).cloned().collect();
        threads.sort_by_key(|t| std::cmp::Reverse(last(t)));
        threads
    };
    [("current", ""), ("outdated", "Code changed since")]
        .into_iter()
        .map(|(key, label)| Group {
            key,
            label,
            threads: recent(key == "outdated"),
        })
        .filter(|g| !g.threads.is_empty())
        .collect()
}

/// `§{i+1}` of the section holding `hunk` in `order_sections(guide.sections)`.
pub fn section_label(guide: Option<&Guide>, hunk: &str) -> Option<String> {
    let i = order_sections(&guide?.sections)
        .iter()
        .position(|s| s.hunks.iter().any(|h| h == hunk))?;
    Some(format!("§{}", i + 1))
}

/// `label.replace(/^lines? /, "L")`.
pub fn short_lines(label: &str) -> String {
    match label.strip_prefix("lines ").or_else(|| label.strip_prefix("line ")) {
        Some(rest) => format!("L{rest}"),
        None => label.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use sloppy_core::types::{Anchor, Message, Role};

    use super::*;

    fn thread(id: &str, at: &[&str], outdated: bool) -> Thread {
        let message = |created_at: &str| Message {
            images: Vec::new(),
            role: Role::User,
            text: String::new(),
            refs: None,
            context: None,
            created_at: created_at.into(),
            display: None,
            suggestions: Vec::new(),
            steps: None,
            thinking_tokens: None,
            thinking_ms: None,
            cost: None,
            duration_ms: None,
            model: None,
            provider: None,
            error: None,
        };
        Thread {
            id: id.into(),
            anchor: Anchor {
                hunk: None,
                start: None,
                end: None,
                side: None,
                path: String::new(),
                label: "whole change".into(),
                code: String::new(),
            },
            messages: at.iter().map(|a| message(a)).collect(),
            created_at: at[0].into(),
            provider: None,
            session_id: None,
            session_cost: None,
            session_tokens: None,
            outdated,
            model: None,
            effort: None,
        }
    }

    // 50 §9.10
    #[test]
    fn last_asked_or_answered_first_changed_code_last() {
        let list = [
            thread("old", &["2026-01-01"], false),
            thread("answered", &["2026-01-02", "2026-01-05"], false),
            thread("changed", &["2026-01-09"], true),
            thread("asked", &["2026-01-04"], false),
        ];
        let groups = group_threads(&list);
        let got: Vec<(&str, &str, Vec<&str>)> = groups
            .iter()
            .map(|g| (g.key, g.label, g.threads.iter().map(|t| t.id.as_str()).collect()))
            .collect();
        assert_eq!(
            got,
            vec![
                ("current", "", vec!["answered", "asked", "old"]),
                ("outdated", "Code changed since", vec!["changed"]),
            ]
        );
        assert_eq!(group_threads(&[]), vec![]);
    }

    #[test]
    fn short_lines_drops_the_word() {
        assert_eq!(short_lines("lines 12–15"), "L12–15");
        assert_eq!(short_lines("line 3 (old)"), "L3 (old)");
        assert_eq!(short_lines("whole file"), "whole file");
    }
}
