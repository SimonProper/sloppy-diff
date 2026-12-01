//! The factory: a flow takes a request to the user's review through fixed stages, each leaving its facts on the
//! flow's own file, `<repoDir(main)>/flows/<id>.json`.
//!
//! ```text
//! spec     an agent that only reads writes what to build            -> approve
//! approve  the user reads the spec                                  -> build
//! build    a session in a worktree of its own builds it             -> checks
//! checks   the repo's checks script decides whether it works        -> review, or build with the log
//! review   an agent that only reads, with the diff and the spec     -> ready, or build with its findings
//! ready    the user reviews the diff in the app; nothing merges
//! ```
//! `drive` is the only thing that moves a flow, and `Stage::then` the moves there are. It stops at the two
//! stages that are the user's. A flow whose drive died with the app is at the stage it was, and `resume_flow`
//! takes it up there.
// ponytail: one flow at a time is all that's been run; nothing queues or limits them, and nothing takes
// requests from an issue tracker. The reviewer's findings are listed on the flow, not marked in the diff.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use futures::{Stream, StreamExt};
use serde::{Deserialize, Serialize};
use sloppy_ai::{AgentEvent, AgentOptions, run_agent};
use sloppy_core::json::{now_iso, write_json_compact};
use sloppy_core::process::Cmd;
use sloppy_core::types::{AgentProvider, SessionStatus};
use sloppy_core::{Error, Result};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use crate::api::{StartSession, start_session};
use crate::sessions;
use crate::settings::load_settings;
use crate::worktrees::main_checkout;

/// How many times a flow goes back to its builder, for failed checks or the reviewer's findings, before what's
/// left is the user's.
pub const MAX_ROUNDS: u32 = 2;
/// The end of a checks log that's kept, and sent back to the builder.
const LOG_TAIL: usize = 4000;
/// A diff longer than this is cut for the reviewer, who can read the files.
const DIFF_MAX: usize = 200_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Stage {
    Spec,
    Approve,
    Build,
    Checks,
    Review,
    Ready,
}

impl Stage {
    /// The moves there are.
    pub fn then(self, to: Stage) -> bool {
        use Stage::*;
        matches!(
            (self, to),
            (Spec, Approve)
                | (Approve, Build)
                | (Build, Checks)
                | (Checks, Review | Build | Ready)
                | (Review, Build | Ready)
        )
    }

    /// The user's: `drive` stops there.
    pub fn yours(self) -> bool {
        matches!(self, Stage::Approve | Stage::Ready)
    }
}

/// The last run of the repo's checks script.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checks {
    pub ok: bool,
    /// the end of what it printed
    pub log: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Flow {
    pub id: String,
    /// the main checkout
    pub repo: String,
    pub request: String,
    pub created_at: String,
    /// the branch its worktree is made off
    pub base: String,
    pub stage: Stage,
    #[serde(default)]
    pub spec: Option<String>,
    /// the builder's session and its worktree, once it's started
    #[serde(default)]
    pub session: Option<String>,
    #[serde(default)]
    pub cwd: Option<String>,
    /// times it went back to the builder
    #[serde(default)]
    pub round: u32,
    /// None: not run yet, or the repo has no checks script
    #[serde(default)]
    pub checks: Option<Checks>,
    /// the last review's
    #[serde(default)]
    pub findings: Vec<Finding>,
    /// what stopped it at this stage
    #[serde(default)]
    pub error: Option<String>,
    /// a drive of it is running in this process; never stored
    #[serde(skip)]
    pub running: bool,
}

impl Flow {
    fn to(mut self, stage: Stage) -> Result<Flow> {
        if !self.stage.then(stage) {
            return Err(Error::msg(format!("A flow can't go from {:?} to {stage:?}", self.stage)));
        }
        self.stage = stage;
        Ok(self)
    }
}

// ---- store

/// Bumped on every change of any flow; `follow_flows` reads again.
static CHANGED: LazyLock<watch::Sender<u64>> = LazyLock::new(|| watch::channel(0).0);
/// The drives running, by flow id.
static RUNNING: LazyLock<Mutex<HashMap<String, CancellationToken>>> = LazyLock::new(Mutex::default);

fn running() -> std::sync::MutexGuard<'static, HashMap<String, CancellationToken>> {
    RUNNING.lock().unwrap_or_else(|e| e.into_inner())
}

fn dir(main: &str) -> PathBuf {
    sloppy_core::paths::repo_dir(main).join("flows")
}

fn check_id(id: &str) -> Result<()> {
    if uuid::Uuid::parse_str(id).is_err() {
        return Err(Error::bad("Invalid flow id"));
    }
    Ok(())
}

async fn load(main: &str, id: &str) -> Result<Flow> {
    check_id(id)?;
    let text = tokio::fs::read_to_string(dir(main).join(format!("{id}.json")))
        .await
        .map_err(|_| Error::not_found("That flow isn't there anymore"))?;
    Ok(serde_json::from_str(&text)?)
}

async fn save(flow: &Flow) -> Result<()> {
    let dir = dir(&flow.repo);
    tokio::fs::create_dir_all(&dir).await?;
    write_json_compact(&dir.join(format!("{}.json", flow.id)), flow).await?;
    CHANGED.send_modify(|n| *n += 1);
    Ok(())
}

/// The repo's flows, newest first; a file that doesn't read is skipped.
async fn list(main: &str) -> Vec<Flow> {
    let mut flows = Vec::new();
    let Ok(mut entries) = tokio::fs::read_dir(dir(main)).await else {
        return flows;
    };
    while let Ok(Some(e)) = entries.next_entry().await {
        let Ok(text) = tokio::fs::read_to_string(e.path()).await else {
            continue;
        };
        if let Ok(mut flow) = serde_json::from_str::<Flow>(&text) {
            flow.running = running().contains_key(&flow.id);
            flows.push(flow);
        }
    }
    flows.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    flows
}

// ---- the stages

const SPEC_PROMPT: &str = "You write the spec for a change to this repository, for another agent to build and a \
person to approve first. Read the code the request touches before you write. Answer with the spec alone, in \
markdown, short enough to read in a minute: what changes and where (files and functions by name), what stays as \
it is, and acceptance criteria as a list a reviewer can check one by one. Where the request leaves a choice \
open, make it and say so in a line. Don't write the code.";

const REVIEW_PROMPT: &str = "You review a change another agent built, before a person does. You have the \
request, the spec that was approved and the diff; read the files where the diff isn't enough. Report only what \
has to be fixed before a person spends time on it: a bug, an acceptance criterion that isn't met, a test that \
was weakened, skipped or special-cased to pass. No style, no naming, no suggestions. Nothing to fix is an empty \
list.";

const REVIEW_SCHEMA: &str = r#"{"type":"object","properties":{"findings":{"type":"array","items":{"type":"object","properties":{"path":{"type":"string"},"line":{"type":"integer"},"text":{"type":"string"}},"required":["path","text"],"additionalProperties":false}}},"required":["findings"],"additionalProperties":false}"#;

/// One run of an agent that only reads, in `cwd`: its answer, and what it gave for `schema`.
// ponytail: Claude Code whatever the provider pref says, since Codex runs outside the repo and can't read it;
// the model is the CLI's own unless FACTORY_SPEC_MODEL / FACTORY_REVIEW_MODEL name one
async fn ask(
    cwd: &str,
    system: &str,
    input: String,
    model: &str,
    schema: Option<&'static str>,
    stop: &CancellationToken,
) -> Result<(String, Option<serde_json::Value>)> {
    let run = run_agent(AgentOptions {
        provider: AgentProvider::Claude,
        cwd: cwd.into(),
        root: cwd.into(),
        dirs: Vec::new(),
        input,
        images: Vec::new(),
        system: Some(system.into()),
        model: sloppy_core::env::var(model).filter(|m| !m.is_empty()),
        effort: None,
        resume: None,
        schema,
        thinking: false,
        user_settings: false,
        cancel: stop.clone(),
        on_spawn_error: Box::new(|_| {}),
    })
    .await?;
    let mut events = run.events;
    while let Some(event) = events.next().await {
        if let AgentEvent::Result {
            text,
            structured,
            error,
            ..
        } = event
        {
            return match error.filter(|e| !e.is_empty()) {
                Some(e) => Err(Error::msg(e)),
                None => Ok((text.unwrap_or_default(), structured)),
            };
        }
    }
    let said = run.stderr.get();
    Err(Error::msg(if said.trim().is_empty() {
        "Claude Code stopped without an answer".into()
    } else {
        format!("Claude Code stopped without an answer: {}", said.trim())
    }))
}

async fn spec(flow: Flow, stop: &CancellationToken) -> Result<Flow> {
    let (text, _) = ask(
        &flow.repo,
        SPEC_PROMPT,
        flow.request.clone(),
        "FACTORY_SPEC_MODEL",
        None,
        stop,
    )
    .await?;
    if text.trim().is_empty() {
        return Err(Error::msg("The spec came back empty"));
    }
    Flow {
        spec: Some(text.trim().to_string()),
        ..flow
    }
    .to(Stage::Approve)
}

/// What the builder is first told. Its first line names the session and the worktree's branch.
fn build_prompt(flow: &Flow) -> String {
    format!(
        "{}\n\nBuild this to the spec below, which was approved. Keep to it: where it turns out wrong, say so \
         and stop, don't build something else. Run the tests that cover what you change, and commit when it's \
         done.\n\n# The request\n\n{}\n\n# The spec\n\n{}",
        sloppy_chat::first_line(&flow.request),
        flow.request.trim(),
        flow.spec.as_deref().unwrap_or_default()
    )
}

/// Until the session's turn has ended and it asks for nothing. An approval it waits on is the user's to give,
/// in the session.
async fn turn_done(main: &str, id: &str) -> Result<()> {
    let mut sessions = std::pin::pin!(sessions::watch_session(main.into(), id.into()));
    while let Some(session) = sessions.next().await {
        let session = session?;
        let resting = matches!(sessions::shown_status(&session), SessionStatus::Idle | SessionStatus::Closed);
        if resting && !sessions::waiting(&session) {
            return Ok(());
        }
    }
    Err(Error::msg("The builder's session went away"))
}

/// The builder's turn: a session started in a worktree of its own, or the one there is, sent back to already.
async fn build(mut flow: Flow) -> Result<Flow> {
    let id = match flow.session.clone() {
        Some(id) => id,
        None => {
            let settings = load_settings().await;
            let started = start_session(StartSession {
                repo: flow.repo.clone(),
                cwd: None,
                text: build_prompt(&flow),
                mode: settings.mode,
                model: settings.model,
                effort: settings.effort,
                base: Some(flow.base.clone()),
                checkout: false,
                images: vec![],
            })
            .await?;
            flow.session = Some(started.id.clone());
            flow.cwd = Some(started.cwd);
            // kept at once: a drive that dies here mustn't start a second session
            save(&flow).await?;
            started.id
        }
    };
    turn_done(&flow.repo, &id).await?;
    flow.to(Stage::Checks)
}

fn tail(s: &str) -> String {
    let s = s.trim();
    let from = s.len().saturating_sub(LOG_TAIL);
    let from = (from..=s.len()).find(|&i| s.is_char_boundary(i)).unwrap_or(s.len());
    s[from..].to_string()
}

/// Back to the builder with `text`, if it has a round left; else it's the user's as it is.
async fn back(mut flow: Flow, text: String) -> Result<Flow> {
    if flow.round >= MAX_ROUNDS {
        return flow.to(Stage::Ready);
    }
    let id = flow.session.clone().ok_or_else(|| Error::msg("The flow has no session"))?;
    sessions::send(&flow.repo, &id, &text, &[], true).await?;
    flow.round += 1;
    flow.to(Stage::Build)
}

/// The repo's checks script (Settings), in the flow's worktree. The command is the app's, not the branch's.
async fn checks(mut flow: Flow) -> Result<Flow> {
    let command = crate::terminals::get_scripts(&flow.repo).await?.checks;
    if command.is_empty() {
        flow.checks = None;
        return flow.to(Stage::Review);
    }
    let cwd = flow.cwd.clone().ok_or_else(|| Error::msg("The flow has no worktree"))?;
    let ran = Cmd::new("sh")
        .args(["-c", &command])
        .cwd(&cwd)
        .timeout(Duration::from_secs(30 * 60))
        .max_output(64 * 1024 * 1024)
        .output()
        .await;
    let (ok, log) = match ran {
        Ok(out) => (true, tail(&format!("{}\n{}", out.stdout, out.stderr))),
        Err(Error::Process(e)) => (false, tail(&format!("{}\n{}\n{e}", e.stdout, e.stderr))),
        Err(e) => return Err(e),
    };
    flow.checks = Some(Checks { ok, log: log.clone() });
    if ok {
        return flow.to(Stage::Review);
    }
    back(
        flow,
        format!("The checks failed (`{command}`). Fix what they report, then commit.\n\n```\n{log}\n```"),
    )
    .await
}

/// What the worktree holds past where it left its base, uncommitted changes too, and the files git doesn't
/// track yet.
async fn changes(cwd: &str, base: &str) -> Result<(String, String)> {
    let git = |args: Vec<String>| async move {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        sloppy_git::git(cwd, &args).await.map_err(Error::from)
    };
    let from = match git(vec!["merge-base".into(), "HEAD".into(), format!("origin/{base}")]).await {
        Ok(at) => at.trim().to_string(),
        Err(_) => git(vec!["merge-base".into(), "HEAD".into(), base.into()])
            .await?
            .trim()
            .to_string(),
    };
    let diff = git(vec!["diff".into(), from]).await?;
    let new = git(vec!["ls-files".into(), "--others".into(), "--exclude-standard".into()]).await?;
    Ok((diff, new))
}

async fn review(mut flow: Flow, stop: &CancellationToken) -> Result<Flow> {
    #[derive(Deserialize)]
    struct Said {
        findings: Vec<Finding>,
    }
    let cwd = flow.cwd.clone().ok_or_else(|| Error::msg("The flow has no worktree"))?;
    let (diff, new) = changes(&cwd, &flow.base).await?;
    if diff.trim().is_empty() && new.trim().is_empty() {
        return Err(Error::msg("The builder changed nothing. Its session says why."));
    }
    let cut = (0..=DIFF_MAX.min(diff.len()))
        .rev()
        .find(|&i| diff.is_char_boundary(i))
        .unwrap_or(0);
    let input = format!(
        "# The request\n\n{}\n\n# The spec\n\n{}\n\n# New files, not in the diff\n\n{}\n\n# The diff{}\n\n{}",
        flow.request.trim(),
        flow.spec.as_deref().unwrap_or_default(),
        if new.trim().is_empty() { "none" } else { new.trim() },
        if cut < diff.len() { " (cut short, read the files)" } else { "" },
        &diff[..cut]
    );
    let (_, said) = ask(&cwd, REVIEW_PROMPT, input, "FACTORY_REVIEW_MODEL", Some(REVIEW_SCHEMA), stop).await?;
    let said: Said = said
        .and_then(|v| serde_json::from_value(v).ok())
        .ok_or_else(|| Error::msg("The reviewer stopped without its findings"))?;
    flow.findings = said.findings;
    if flow.findings.is_empty() {
        return flow.to(Stage::Ready);
    }
    let list: Vec<String> = flow
        .findings
        .iter()
        .map(|f| match f.line {
            Some(n) => format!("- {}:{n}: {}", f.path, f.text),
            None => format!("- {}: {}", f.path, f.text),
        })
        .collect();
    let text = format!(
        "A reviewer read the change against the spec and found these. Fix them, then commit.\n\n{}",
        list.join("\n")
    );
    back(flow, text).await
}

/// Takes the flow from stage to stage until one is the user's, one fails, or `stop`.
async fn drive(main: String, id: String, stop: CancellationToken) {
    loop {
        let Ok(mut flow) = load(&main, &id).await else { return };
        if flow.stage.yours() {
            return;
        }
        if flow.error.take().is_some() {
            let _ = save(&flow).await;
        }
        let step = async {
            match flow.stage {
                Stage::Spec => spec(flow.clone(), &stop).await,
                Stage::Build => build(flow.clone()).await,
                Stage::Checks => checks(flow.clone()).await,
                Stage::Review => review(flow.clone(), &stop).await,
                Stage::Approve | Stage::Ready => Ok(flow.clone()),
            }
        };
        let next = tokio::select! {
            _ = stop.cancelled() => return,
            next = step => next,
        };
        match next {
            Ok(next) => {
                if save(&next).await.is_err() {
                    return;
                }
            }
            Err(e) => {
                // `build` may have kept a session since `flow` was read
                let mut failed = load(&main, &id).await.unwrap_or(flow);
                failed.error = Some(e.to_string());
                let _ = save(&failed).await;
                return;
            }
        }
    }
}

/// The flow's drive is this caller's to launch: None when one is running. Claimed before the flow is saved,
/// so no reader sees a flow that's moving as stopped.
fn claim(id: &str) -> Option<CancellationToken> {
    let mut running = running();
    if running.contains_key(id) {
        return None;
    }
    let stop = CancellationToken::new();
    running.insert(id.to_string(), stop.clone());
    Some(stop)
}

fn launch(main: &str, id: &str, stop: CancellationToken) {
    let (main, id) = (main.to_string(), id.to_string());
    sloppy_core::spawn(async move {
        drive(main, id.clone(), stop).await;
        running().remove(&id);
        CHANGED.send_modify(|n| *n += 1);
    });
    CHANGED.send_modify(|n| *n += 1);
}

/// Saves the flow as moving, and moves it.
async fn save_and_go(flow: &Flow) -> Result<()> {
    let stop = claim(&flow.id);
    if let Err(e) = save(flow).await {
        if stop.is_some() {
            running().remove(&flow.id);
        }
        return Err(e);
    }
    if let Some(stop) = stop {
        launch(&flow.repo, &flow.id, stop);
    }
    Ok(())
}

// ---- the API

/// A flow for `text`, its worktree to be made off `base`; its spec is being written when this returns.
pub async fn start_flow(repo: &str, text: &str, base: &str) -> Result<String> {
    let main = main_checkout(repo).await?;
    if text.trim().is_empty() {
        return Err(Error::bad("Say what to build first"));
    }
    let flow = Flow {
        id: uuid::Uuid::new_v4().to_string(),
        repo: main.clone(),
        request: text.trim().to_string(),
        created_at: now_iso(),
        base: base.to_string(),
        stage: Stage::Spec,
        spec: None,
        session: None,
        cwd: None,
        round: 0,
        checks: None,
        findings: Vec::new(),
        error: None,
        running: false,
    };
    save_and_go(&flow).await?;
    Ok(flow.id)
}

/// The user approved the spec: the build starts.
pub async fn approve_flow(repo: &str, id: &str) -> Result<()> {
    let main = main_checkout(repo).await?;
    save_and_go(&load(&main, id).await?.to(Stage::Build)?).await
}

/// Takes a flow up at the stage it stopped at: after an error, or after the app was closed under it.
pub async fn resume_flow(repo: &str, id: &str) -> Result<()> {
    let main = main_checkout(repo).await?;
    load(&main, id).await?;
    if let Some(stop) = claim(id) {
        launch(&main, id, stop);
    }
    Ok(())
}

/// Stops the flow and drops its file. Its session and its worktree stay.
pub async fn forget_flow(repo: &str, id: &str) -> Result<()> {
    let main = main_checkout(repo).await?;
    check_id(id)?;
    if let Some(stop) = running().remove(id) {
        stop.cancel();
    }
    let _ = tokio::fs::remove_file(dir(&main).join(format!("{id}.json"))).await;
    CHANGED.send_modify(|n| *n += 1);
    Ok(())
}

/// The repo's flows now, then again on each change of one.
pub fn follow_flows(repo: String) -> impl Stream<Item = Result<Vec<Flow>>> + Send + 'static {
    async_stream::stream! {
        let main = match main_checkout(&repo).await {
            Ok(main) => main,
            Err(e) => {
                yield Err(e);
                return;
            }
        };
        let mut changes = CHANGED.subscribe();
        loop {
            changes.mark_unchanged();
            yield Ok(list(&main).await);
            if changes.changed().await.is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flow_only_moves_the_ways_there_are() {
        use Stage::*;
        let all = [Spec, Approve, Build, Checks, Review, Ready];
        let moves: Vec<(Stage, Stage)> = all
            .iter()
            .flat_map(|a| all.iter().map(move |b| (*a, *b)))
            .filter(|(a, b)| a.then(*b))
            .collect();
        assert_eq!(
            moves,
            [
                (Spec, Approve),
                (Approve, Build),
                (Build, Checks),
                (Checks, Build),
                (Checks, Review),
                (Checks, Ready),
                (Review, Build),
                (Review, Ready),
            ]
        );
        // nothing leaves Ready, and only the two that are the user's stop a drive
        assert_eq!(all.iter().filter(|s| s.yours()).count(), 2);
    }

    #[test]
    fn a_log_keeps_its_end() {
        let long = "é".repeat(LOG_TAIL);
        let kept = tail(&format!("{long}the end"));
        assert!(kept.len() <= LOG_TAIL && kept.ends_with("the end"));
        assert_eq!(tail("  short\n"), "short");
    }
}
