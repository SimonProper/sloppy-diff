//! owner: D5-WP0 (skeleton; INT after W1) — 04 §4 backend fakes
//! The real API's names and signatures with no IO: one saved thread, and `follow_answer` streaming
//! 5 growing `Answer`s 120 ms apart.

use std::time::Duration;

use futures::Stream;
use sloppy_core::Result;
use sloppy_core::types::{Anchor, Elsewhere, Message, Role, Scope, Thread};

use crate::answer::Answer;
use crate::api::{ChatRequest, ChatResponse};

const ID: &str = "0123456789ab";
const AT: &str = "2026-01-01T00:00:00.000Z";
const WORDS: [&str; 5] = ["The", "change", "renames", "the", "helper."];
/// The saved thread's answer: refs into the fixture diff (`sloppy-diff`'s `files.json`), one outside it, and a
/// drawing stepping through them.
const ANSWER: &str = r##"The change guards `clamp` against values that aren't finite. It checks the value before clamping it:

src/util.ts:2-3

and falls back to `min` for `NaN`:

src/util.ts:5

`count` is bumped on the same line:

src/label.ts:1

```svg
<svg viewBox="0 0 640 152">
  <desc data-step="1">a finite value is clamped as before</desc>
  <desc data-step="2">NaN skips the clamp and returns min</desc>
  <text x="24" y="52" class="head">clamp</text>
  <g data-ref="src/util.ts:2-3" data-step="1"><rect x="112" y="32" width="160" height="32"/><text x="192" y="52" text-anchor="middle" class="mono">isFinite(value)</text></g>
  <g data-step="1"><line x1="272" y1="48" x2="344" y2="48" class="arrow"/><rect x="352" y="32" width="128" height="32"/><text x="416" y="52" text-anchor="middle">clamped</text></g>
  <g data-ref="src/util.ts:5" data-step="2"><line x1="192" y1="64" x2="192" y2="96" class="arrow accent"/><rect x="128" y="96" width="128" height="32" class="accent"/><text x="192" y="116" text-anchor="middle">return min</text></g>
</svg>
```

Nothing else calls it, see `src/main.ts:10`."##;

fn message(role: Role, text: &str) -> Message {
    Message {
        images: Vec::new(),
        role,
        text: text.into(),
        refs: None,
        context: None,
        created_at: AT.into(),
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
    }
}

/// A whole-change thread with `messages`.
fn thread(id: &str, messages: Vec<Message>) -> Thread {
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
        messages,
        created_at: AT.into(),
        provider: None,
        session_id: None,
        session_cost: None,
        session_tokens: None,
        outdated: false,
        model: None,
        effort: None,
    }
}

pub async fn ask_claude(req: ChatRequest) -> Result<ChatResponse> {
    let id = req.question.thread.clone().unwrap_or_else(|| ID.into());
    Ok(ChatResponse {
        scope: Scope::worktree(),
        thread: thread(&id, vec![Message { images: req.question.images.clone(), ..message(Role::User, &req.question.text) }]),
    })
}

/// 5 growing answers 120 ms apart (the first at once); the last carries the saved thread.
pub fn follow_answer(
    repo: &str,
    scope: &Scope,
    thread_id: &str,
) -> Result<impl Stream<Item = Answer> + Send + 'static + use<>> {
    let id = thread_id.to_string();
    Ok(async_stream::stream! {
        for n in 1..=WORDS.len() {
            if n > 1 {
                tokio::time::sleep(Duration::from_millis(120)).await;
            }
            let text = WORDS[..n].join(" ");
            let done = n == WORDS.len();
            yield Answer {
                status: "Answering".into(),
                steps: Vec::new(),
                thread: done.then(|| {
                    thread(&id, vec![message(Role::User, "What does this change?"), message(Role::Assistant, &text)])
                }),
                text,
                thinking_tokens: 0,
                error: None,
            };
        }
    })
}

pub async fn other_threads(repo: &str, scope: &str) -> Result<Vec<Elsewhere>> {
    Ok(Vec::new())
}

pub fn stop_answer(repo: &str, scope: &str, thread: &str) -> Result<()> {
    Ok(())
}

pub async fn remove_thread(repo: &str, scope: &str, thread: &str) -> Result<()> {
    Ok(())
}

pub async fn load_threads(root: &str, scope: &Scope) -> Vec<Thread> {
    vec![thread(
        ID,
        vec![
            message(Role::User, "What does this change?"),
            Message {
                refs: crate::refs::save_refs(ANSWER, |r| crate::refs::lines_in_diff(&sloppy_diff::fake::FILES, r)),
                ..message(Role::Assistant, ANSWER)
            },
            // a list in a question: its bubble is as wide as the list reads, not as its first line
            message(
                Role::User,
                "Two things.\n\n1. Does it warn when the value isn't finite, or only fall back to the minimum \
                 without saying so?\n2. Is `count` read anywhere else?",
            ),
            message(
                Role::Assistant,
                "It falls back without a warning, and `count` is read only there.",
            ),
        ],
    )]
}

pub async fn adopt_threads(root: &str, from: &Scope, to: &Scope) {}

#[cfg(test)]
mod tests {
    use futures::StreamExt;

    use super::*;

    #[tokio::test]
    async fn follow_answer_grows_five_times() {
        let t = std::time::Instant::now();
        // the stream borrows none of its args (`use<>`, 06 round-2 ruling)
        let stream = {
            let (repo, id) = (String::from("r"), String::from(ID));
            follow_answer(&repo, &Scope::worktree(), &id).unwrap()
        };
        let items: Vec<Answer> = stream.collect().await;
        assert!(t.elapsed() >= Duration::from_millis(4 * 120));
        assert_eq!(items.len(), 5);
        assert_eq!(items[0].text, "The");
        assert_eq!(items[4].text, "The change renames the helper.");
        assert!(items[..4].iter().all(|a| a.thread.is_none()));
        assert_eq!(items[4].thread.as_ref().unwrap().messages.len(), 2);
    }
}
