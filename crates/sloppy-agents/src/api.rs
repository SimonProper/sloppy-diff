//! owner: D8-WP5 — 80 §3: public API, the Agents service (relocated from lib.rs, 04 §1 rule 3)
//! The §3.2 session fns, `checkout_pr` (R65) and `busy_in` (R25). Every `repo` goes through `main_checkout` first.
//! Like the old remote layer's `badRequestOnError`, every failure comes back as `BadRequest`.

use futures::{FutureExt, Stream, StreamExt};
use sloppy_core::js::js_trim;
use sloppy_core::types::{
    AgentSettings, Decision, Effort, Item, Mode, ModelOption, SendResult, Session, SlashCommand, Started, check_model,
};
use sloppy_core::{Error, Result};

use crate::sessions;
use crate::settings::{load_settings, normalise, save_settings};
use crate::sync::notify;
use crate::worktrees::{add_branch_worktree, add_pr_worktree, add_worktree, branch_for, check_worktree, main_checkout};

/// `start_session`'s input (02 §10.1).
#[derive(Debug, Clone, PartialEq)]
pub struct StartSession {
    pub repo: String,
    pub cwd: Option<String>,
    pub text: String,
    pub mode: Mode,
    pub model: String,
    pub effort: Effort,
    /// Some: a new worktree off this branch, named after `text`
    pub base: Option<String>,
    /// the new worktree is on `base` itself, a branch there already is, with no branch of its own
    pub checkout: bool,
    /// image files sent with `text` (`paths::images_dir()`)
    pub images: Vec<String>,
}

/// `badRequestOnError`
async fn bad<T>(f: impl Future<Output = Result<T>>) -> Result<T> {
    f.await.map_err(|e| match e {
        Error::BadRequest(_) => e,
        e => Error::bad(e.to_string()),
    })
}

/// The main checkout and a checked session id.
async fn session(repo: &str, id: &str) -> Result<String> {
    let main = main_checkout(repo).await?;
    sessions::check_session_id(id)?;
    Ok(main)
}

/// R64 step 3, R65: alongside the agent, a terminal of its own typing the repo's setup script.
async fn setup_terminal(main: &str, cwd: &str) -> Result<()> {
    let setup = crate::terminals::get_scripts(main).await?.setup;
    if !setup.is_empty() {
        crate::terminals::open_terminal(cwd, main, "Setup", &setup, (0, 0))?;
    }
    Ok(())
}

/// R64
pub async fn start_session(start: StartSession) -> Result<Started> {
    bad(async {
        let main = main_checkout(&start.repo).await?;
        // images alone do, but a new worktree's branch is named after what it's told
        if js_trim(&start.text).is_empty() && (start.images.is_empty() || start.base.is_some()) {
            return Err(Error::bad("Say what to do first"));
        }
        let cwd = match &start.base {
            Some(base) if start.checkout && base.is_empty() => return Err(Error::bad("Pick a branch first")),
            Some(base) if start.checkout => add_branch_worktree(&main, base).await?,
            Some(base) => add_worktree(&main, &branch_for(&main, &start.text).await?, base).await?,
            None => check_worktree(&main, start.cwd.as_deref().unwrap_or("")).await?,
        };
        if start.base.is_some() {
            setup_terminal(&main, &cwd).await?;
        }
        check_model(&start.model)?;
        let id = sessions::create_session(
            &main,
            &cwd,
            &start.text,
            start.mode,
            start.model,
            start.effort,
            &start.images,
        )
        .await?;
        notify(&main);
        Ok(Started { id, cwd })
    })
    .await
}

/// R65: `add_pr_worktree`, a `Setup` terminal if there is a setup script, then notify; the worktree path.
pub async fn checkout_pr(repo: &str, number: u64) -> Result<String> {
    bad(async {
        let main = main_checkout(repo).await?;
        let path = add_pr_worktree(&main, number).await?;
        setup_terminal(&main, &path).await?;
        notify(&main);
        Ok(path)
    })
    .await
}

/// As `checkout_pr`, for a branch there already is, local or a remote's.
pub async fn checkout_branch(repo: &str, branch: &str) -> Result<String> {
    bad(async {
        let main = main_checkout(repo).await?;
        let path = add_branch_worktree(&main, branch).await?;
        setup_terminal(&main, &path).await?;
        notify(&main);
        Ok(path)
    })
    .await
}

pub async fn set_session_open(repo: &str, id: &str, open: bool) -> Result<()> {
    bad(async {
        let main = session(repo, id).await?;
        sessions::set_open(&main, id, open).await?;
        notify(&main);
        Ok(())
    })
    .await
}

pub async fn see_session(repo: &str, id: &str) -> Result<()> {
    bad(async {
        let main = session(repo, id).await?;
        sessions::mark_seen(&main, id).await?;
        notify(&main);
        Ok(())
    })
    .await
}

/// A stream that first resolves the session, then follows `watch`; a failure is its one item.
fn followed<T: Send + 'static, S: Stream<Item = Result<T>> + Send + 'static>(
    repo: String,
    id: String,
    watch: impl FnOnce(String, String) -> S + Send + 'static,
) -> impl Stream<Item = Result<T>> + Send + 'static {
    async move {
        match bad(session(&repo, &id)).await {
            Ok(main) => watch(main, id).boxed(),
            Err(e) => futures::stream::once(async { Err(e) }).boxed(),
        }
    }
    .flatten_stream()
    // boxed: Unpin, like the fakes the UI was built against
    .boxed()
}

/// Latest-wins, batched at 50 ms.
pub fn follow_session(repo: String, id: String) -> impl Stream<Item = Result<Session>> + Send + 'static {
    followed(repo, id, sessions::watch_session)
}

/// Latest-wins, batched at 250 ms. `None`: the subagent has no conversation of its own.
pub fn follow_subagent(
    repo: String,
    id: String,
    tool_use_id: String,
) -> impl Stream<Item = Result<Option<Vec<Item>>>> + Send + 'static {
    followed(repo, id, move |main, id| {
        sessions::watch_subagent(main, id, tool_use_id)
    })
}

fn said(text: &str, images: &[String]) -> Result<()> {
    if js_trim(text).is_empty() && images.is_empty() {
        return Err(Error::bad("Say something first"));
    }
    Ok(())
}

/// R29, R66: blank text is "Say something first". `busy`: ms since another Claude Code wrote. `images`: files
/// sent with it (`paths::images_dir()`).
pub async fn send_message(repo: &str, id: &str, text: &str, images: &[String], force: bool) -> Result<SendResult> {
    bad(async {
        said(text, images)?;
        sessions::send(&session(repo, id).await?, id, text, images, force).await
    })
    .await
}

/// R33, R66: the fork's app session id.
pub async fn fork_and_send_message(repo: &str, id: &str, text: &str, images: &[String]) -> Result<String> {
    bad(async {
        said(text, images)?;
        let main = session(repo, id).await?;
        let fork = sessions::fork_and_send(&main, id, text, images).await?;
        notify(&main);
        Ok(fork)
    })
    .await
}

pub async fn stop_turn(repo: &str, id: &str) -> Result<()> {
    bad(async { sessions::interrupt(&session(repo, id).await?, id).await }).await
}

pub async fn stop_agent(repo: &str, id: &str, task_id: &str) -> Result<()> {
    bad(async { sessions::stop_task(&session(repo, id).await?, id, task_id).await }).await
}

pub async fn change_mode(repo: &str, id: &str, mode: Mode) -> Result<()> {
    bad(async { sessions::set_mode(&session(repo, id).await?, id, mode).await }).await
}

/// `check_model` first.
pub async fn change_model(repo: &str, id: &str, model: String) -> Result<()> {
    bad(async {
        let main = session(repo, id).await?;
        check_model(&model)?;
        sessions::set_model(&main, id, model).await
    })
    .await
}

pub async fn change_effort(repo: &str, id: &str, effort: Effort) -> Result<()> {
    bad(async { sessions::set_effort(&session(repo, id).await?, id, effort).await }).await
}

/// R66's "Allow or deny" is the type: a `Decision` is always one of the three.
pub async fn answer_approval(repo: &str, id: &str, approval: &str, decision: Decision) -> Result<()> {
    bad(async { sessions::decide(&session(repo, id).await?, id, approval, decision).await }).await
}

/// R66: imports a terminal's Claude Code session; the app session id.
pub async fn open_claude_code_session(repo: &str, cwd: &str, claude: String) -> Result<String> {
    bad(async {
        let main = main_checkout(repo).await?;
        let cwd = check_worktree(&main, cwd).await?;
        sessions::check_session_id(&claude)?;
        let id = sessions::open_claude_session(&main, &cwd, &claude).await?;
        notify(&main);
        Ok(id)
    })
    .await
}

/// R30: cached for the process lifetime, dropped on failure.
pub async fn get_models(repo: &str) -> Result<Vec<ModelOption>> {
    bad(async { sessions::list_models(&main_checkout(repo).await?).await }).await
}

/// The `/` commands and skills a session can use, from the same probe as `get_models`.
pub async fn get_commands(repo: &str) -> Result<Vec<SlashCommand>> {
    bad(async { sessions::list_commands(&main_checkout(repo).await?).await }).await
}

/// Field-by-field defaults; never fails.
pub async fn get_agent_settings() -> AgentSettings {
    load_settings().await
}

/// R67
pub async fn set_agent_settings(settings: AgentSettings) -> Result<AgentSettings> {
    bad(async {
        let next = normalise(settings)?;
        save_settings(&next).await?;
        Ok(next)
    })
    .await
}

/// R25: some in-memory session in `cwd` shows `running` or `starting`.
pub fn busy_in(cwd: &str) -> bool {
    sessions::busy_in(cwd)
}
