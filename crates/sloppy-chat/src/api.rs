//! owner: D5-WP2 — 50 §3.1 public API (relocated from lib.rs, 04 §1 rule 3)

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use futures::Stream;
use sloppy_core::types::{Elsewhere, LineToken, Question, Scope, Thread, check_scope, check_thread_id};
use sloppy_core::{Error, Result, error_message};
use tokio_util::sync::CancellationToken;

use crate::answer::{Answer, apply_chat_event, start_answer};
use crate::chats::{ask, cancel_chat, get_chat_job, source_for};
use crate::threads::{delete_thread, threads_elsewhere};

/// ask.remote.ts askClaude. No provider field (S18): `ask_claude` reads `sloppy_ai::get_agent_provider()`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatRequest {
    pub repo: String,
    pub from: String,
    pub to: String,
    pub pr: Option<u64>,
    pub branch: Option<String>,
    pub question: Question,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChatResponse {
    pub scope: Scope,
    pub thread: Thread,
}

/// Every failure reaches the page as BadRequest with its message (the old `badRequestOnError`).
fn bad_request(e: Error) -> Error {
    match e {
        Error::BadRequest(_) => e,
        e => Error::bad(error_message(&e)),
    }
}

/// repo → the root `repo_root` resolved it to, for the sync fns, which can't run git (D5-R38). Without one the
/// repo is taken as the root, as the old app always did.
static ROOTS: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Mutex::default);

async fn root_of(repo: &str) -> Result<String> {
    let root = sloppy_git::repo_root(repo).await?;
    ROOTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(repo.into(), root.clone());
    Ok(root)
}

fn known_root(repo: &str) -> String {
    let roots = ROOTS.lock().unwrap_or_else(|e| e.into_inner());
    roots.get(repo).cloned().unwrap_or_else(|| repo.into())
}

/// Asks the selected agent about lines of the diff from `from` to `to` (empty for the working tree), in a new
/// thread or as a follow-up in `question.thread`.
pub async fn ask_claude(req: ChatRequest) -> Result<ChatResponse> {
    let asked = async {
        let source = source_for(&req.repo, &req.from, &req.to, req.pr, req.branch.as_deref()).await?;
        ROOTS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(req.repo.clone(), source.root.clone());
        let scope = source.scope.clone();
        let thread = ask(source, req.question, sloppy_ai::get_agent_provider()?).await?;
        Ok(ChatResponse { scope, thread })
    };
    asked.await.map_err(bad_request)
}

/// followAnswer: states folded from the job's events; the first item immediately (D5-R35).
/// `Err(Error::NotFound("The agent is not answering in this thread"))` when there is no job.
pub fn follow_answer(
    repo: &str,
    scope: &Scope,
    thread: &str,
) -> Result<impl Stream<Item = Answer> + Send + 'static + use<>> {
    let job = get_chat_job(&known_root(repo), scope, thread)
        .ok_or_else(|| Error::not_found("The agent is not answering in this thread"))?;
    let fold = |mut answer: Answer, event: &_| {
        apply_chat_event(&mut answer, event);
        answer
    };
    // dropping the stream stops the watch
    Ok(sloppy_ai::watch_job(
        job,
        fold,
        start_answer(),
        CancellationToken::new(),
    ))
}

/// The threads saved about the repo's other diffs.
pub async fn other_threads(repo: &str, scope: &str) -> Result<Vec<Elsewhere>> {
    let found = async { Ok(threads_elsewhere(&root_of(repo).await?, &check_scope(scope)?).await) };
    found.await.map_err(bad_request)
}

/// Stops the agent answering.
pub fn stop_answer(repo: &str, scope: &str, thread: &str) -> Result<()> {
    let scope = check_scope(scope)?;
    check_thread_id(thread)?;
    cancel_chat(&known_root(repo), &scope, thread);
    Ok(())
}

/// Deletes a thread, stopping its agent first if it is still answering.
pub async fn remove_thread(repo: &str, scope: &str, thread: &str) -> Result<()> {
    let removed = async {
        let scope = check_scope(scope)?;
        check_thread_id(thread)?;
        let root = root_of(repo).await?;
        cancel_chat(&root, &scope, thread);
        delete_thread(&root, &scope, thread).await
    };
    removed.await.map_err(bad_request)
}

/// Byte offsets into `text`; never errs (D5-R40).
pub fn code_tokens(lang: &str, text: &str) -> Vec<LineToken> {
    let Some(language) = sloppy_diff::fence_language(lang) else {
        return Vec::new();
    };
    let ranges = std::panic::catch_unwind(|| sloppy_diff::token_ranges(language, text));
    let ranges = ranges.ok().and_then(Result::ok).unwrap_or_default();
    ranges
        .into_iter()
        .map(|(start, end, ty)| LineToken {
            start: start as u32,
            end: end as u32,
            ty,
        })
        .collect()
}
