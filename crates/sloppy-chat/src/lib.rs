//! owner: P0 (frozen wiring; D5-WP0 adds the API switch in W1, INT after) — 50 §2
//! Chat with the agent: prompt, run, save; thread storage. Re-exports `sloppy_diff::hunk_text` and
//! `sloppy_gh::{pr_context, pr_context_of, untrusted, cut}` (04 §10 G1).
//! Types and pure D5-internal helpers are always exported; the 50 §3.1 API calls `fake` while fixtures
//! are on (04 §2.5, gaps/INT-fixtures.md).

mod answer;
mod api;
mod chats;
mod groups;
mod markdown;
mod mentions;
mod prompt;
mod refs;
mod reveal;
mod skills;
mod span;
mod suggest;
mod threads;

mod fake;

use futures::Stream;
use sloppy_core::Result;
use sloppy_core::types::{Elsewhere, Scope, Thread};

pub use crate::answer::{Answer, apply_chat_event, start_answer};
pub use crate::api::{ChatRequest, ChatResponse};
pub use crate::groups::{Group, group_threads, section_label, short_lines};
pub use crate::mentions::{Mention, MentionKind, Mentionable, mentions_for, people_on};
pub use crate::refs::{
    Found, Ref, find_ref, lines_in_diff, parse_ref, path_in, ref_ranges, refs_in, save_refs, short_names, whole_as_diff,
};
pub use crate::reveal::{Reveal, advance, blocks, stable_length, start_reveal};
pub use crate::skills::{SKILLS, Skill, parse_skill, skills_prompt, write_skills};
pub use crate::suggest::{SuggestionBlock, suggestion_blocks};
// 50 §3.1 items that live in core (02 §3.3, 04 §10 G5) or sloppy-diff (G1)
pub use sloppy_core::types::{branch_scope, check_scope, in_span, lines_of, span_label, span_lines, span_numbers};
pub use sloppy_diff::hunk_text;
pub use sloppy_gh::{cut, pr_context, pr_context_of, untrusted};

// pure (INT, 07 §6.2): real under fixtures too
pub use crate::{
    answer::straight_answer,
    api::code_tokens,
    markdown::first_line,
    span::{split_picked, with_picked},
    suggest::parse_suggestions,
    threads::{display_text, prepare_threads},
};

sloppy_core::io_fns! { api, fake;
    pub async fn ask_claude(req: ChatRequest) -> Result<ChatResponse>;
    pub try_stream fn follow_answer(repo: &str, scope: &Scope, thread: &str)
        -> Result<impl Stream<Item = Answer> + Send + 'static + use<>>;
    pub async fn other_threads(repo: &str, scope: &str) -> Result<Vec<Elsewhere>>;
    pub async fn remove_thread(repo: &str, scope: &str, thread: &str) -> Result<()>;
    pub fn stop_answer(repo: &str, scope: &str, thread: &str) -> Result<()>;
}

sloppy_core::io_fns! { threads, fake;
    pub async fn adopt_threads(root: &str, from: &Scope, to: &Scope);
    pub async fn load_threads(root: &str, scope: &Scope) -> Vec<Thread>;
}
