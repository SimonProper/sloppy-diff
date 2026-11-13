//! owner: D5-WP1 — 50 §6.5: Answer, start_answer, apply_chat_event, straight_answer

use std::sync::LazyLock;

use regex::Regex;
use sloppy_core::js::js_trim;
use sloppy_core::types::{ChatEvent, Step, Thread};

/// answer.ts Answer: the folded stream state, and the item type of `follow_answer`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Answer {
    pub status: String,
    pub steps: Vec<Step>,
    pub text: String,
    pub thinking_tokens: u64,
    pub thread: Option<Thread>,
    pub error: Option<String>,
}

/// `{status: "Starting Claude", steps: [], text: "", thinking_tokens: 0}` (D5-R36).
pub fn start_answer() -> Answer {
    Answer {
        status: "Starting Claude".into(),
        ..Answer::default()
    }
}

/// D5-R36.
pub fn apply_chat_event(answer: &mut Answer, event: &ChatEvent) {
    // text before a thought or a tool call was said on the way, not the answer
    let aside = |a: &mut Answer| {
        let said = js_trim(&a.text);
        if !said.is_empty() {
            a.steps.push(Step::Text { text: said.into() });
        }
        a.text.clear();
    };
    match event {
        ChatEvent::Status { text } => answer.status = text.clone(),
        ChatEvent::Thinking { text } => {
            aside(answer);
            match answer.steps.last_mut() {
                Some(Step::Thinking { text: last }) => last.push_str(text),
                _ => answer.steps.push(Step::Thinking { text: text.clone() }),
            }
            answer.status = "Thinking".into();
        }
        ChatEvent::ThinkingTokens { tokens } => answer.thinking_tokens = *tokens,
        ChatEvent::Tool { text, detail } => {
            aside(answer);
            answer.steps.push(Step::Tool {
                text: text.clone(),
                detail: detail.clone(),
            });
            answer.status = text.clone();
        }
        ChatEvent::Text { text } => {
            answer.text.push_str(text);
            answer.status = "Answering".into();
        }
        ChatEvent::Done { thread } => answer.thread = Some(thread.clone()),
        ChatEvent::Error { message } => answer.error = Some(message.clone()),
    }
}

/// D5-R37.
pub fn straight_answer(text: &str) -> String {
    // JS `\s` is Unicode and also takes U+FEFF
    static CUT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\n[ \t]*-{3,}[ \t]*\n|\n[\s\x{FEFF}]*\n").unwrap());
    let trimmed = js_trim(text);
    match CUT.find(trimmed) {
        Some(cut) => js_trim(&trimmed[..cut.start()]).into(),
        None => trimmed.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 50 §9.4
    #[test]
    fn straight_answer_is_what_comes_before_the_first_rule_or_paragraph_break() {
        assert_eq!(
            straight_answer("Yes, it retries.\n---\nBecause `x`.\n\nMore."),
            "Yes, it retries."
        );
        assert_eq!(straight_answer("No.\n\nThe loop exits early.\n---\nMore."), "No.");
        assert_eq!(straight_answer("  Just this.  "), "Just this.");
    }

    #[test]
    fn events_fold_into_steps() {
        let mut a = start_answer();
        assert_eq!(a.status, "Starting Claude");
        let text = |t: &str| ChatEvent::Text { text: t.into() };
        for e in [
            ChatEvent::Status {
                text: "Reading the diff".into(),
            },
            text("Let me look. "),
            ChatEvent::Thinking { text: "hm".into() },
            ChatEvent::Thinking { text: "m".into() },
            ChatEvent::ThinkingTokens { tokens: 7 },
            text("  "),
            ChatEvent::Tool {
                text: "Reading a.ts".into(),
                detail: None,
            },
            text("It renames."),
        ] {
            apply_chat_event(&mut a, &e);
        }
        assert_eq!(
            a.steps,
            vec![
                Step::Text {
                    text: "Let me look.".into()
                },
                Step::Thinking { text: "hmm".into() },
                Step::Tool {
                    text: "Reading a.ts".into(),
                    detail: None
                },
            ]
        );
        assert_eq!(
            (a.text.as_str(), a.status.as_str(), a.thinking_tokens),
            ("It renames.", "Answering", 7)
        );
        apply_chat_event(&mut a, &ChatEvent::Error { message: "x".into() });
        assert_eq!(a.error.as_deref(), Some("x"));
    }
}
