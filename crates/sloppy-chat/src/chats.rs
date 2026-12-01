//! owner: D5-WP2 — 50 §6.2–6.4 R20–R45: ask, answer job, attempt, finish, source_for
//! A question is saved to its thread, then a job runs the agent CLI on it and saves the answer.

use std::path::PathBuf;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use futures::{FutureExt, StreamExt};
use regex::Regex;
use sloppy_ai::{
    AgentEvent, AgentOptions, BlockKind, Channel, Job, JobQueue, Purpose, model_for, provider_label, run_agent,
};
use sloppy_core::js::js_trim;
use sloppy_core::json::now_iso;
use sloppy_core::paths::repo_dir;
use sloppy_core::types::{
    AgentProvider, ChatEvent, ContextRef, DiffFile, Effort, Message, Question, Role, Scope, Source, Step, Thread,
    branch_scope, check_model, check_scope, check_thread_id, new_thread_id,
};
use sloppy_core::{Error, Result, error_message};
use sloppy_diff::parse_diff;
use sloppy_git::{read_diff, repo_root, resolve_commit, resolve_start};

use crate::prompt::{first_prompt, skills_dir, system, with_context};
use crate::refs::{lines_in_diff, save_refs};
use crate::skills::{SKILLS, write_skills};
use crate::threads::{anchor_for, load_threads, render_thread, save_thread, update_threads, whole_anchor};

pub(crate) static CHAT: LazyLock<JobQueue<ChatEvent>> = LazyLock::new(|| JobQueue::new("chat"));

fn job_key(root: &str, scope: &Scope, thread: &str) -> String {
    format!("{root}\0{}\0{thread}", scope.as_str())
}

pub(crate) fn get_chat_job(root: &str, scope: &Scope, thread: &str) -> Option<Arc<Job<ChatEvent>>> {
    CHAT.get(&job_key(root, scope, thread))
}

/// Kills the agent and emits `error: "Cancelled"`.
pub(crate) fn cancel_chat(root: &str, scope: &Scope, thread: &str) {
    CHAT.cancel(&job_key(root, scope, thread));
}

/// D5-R20: where the page's diff comes from. A range keeps the shas the page resolved, so the thread file
/// matches the page's.
pub(crate) async fn source_for(
    repo: &str,
    from: &str,
    to: &str,
    pr: Option<u64>,
    branch: Option<&str>,
) -> Result<Source> {
    let root = repo_root(repo).await?;
    if to.is_empty() {
        let from = if from.is_empty() { "HEAD" } else { from };
        return Ok(Source {
            root,
            scope: Scope::worktree(),
            from: from.into(),
            to: String::new(),
            pr: None,
        });
    }
    futures::try_join!(resolve_start(&root, from), resolve_commit(&root, to))?;
    let scope = match (pr, branch.filter(|b| !b.is_empty())) {
        (Some(n), _) => {
            sloppy_gh::check_pr_number(&n.to_string())?;
            check_scope(&format!("pr-{n}"))?
        }
        (None, Some(b)) => check_scope(branch_scope(b).as_str())?,
        (None, None) => check_scope(&format!("{from}..{to}"))?,
    };
    Ok(Source {
        root,
        scope,
        from: from.into(),
        to: to.into(),
        pr,
    })
}

/// A message with only what every message has.
fn message(role: Role, text: String) -> Message {
    Message {
        role,
        text,
        refs: None,
        context: None,
        images: Vec::new(),
        created_at: now_iso(),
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

/// D5-R21: saves the question to its thread, new or existing, and starts its agent on the answer. Returns the
/// thread with the question in it.
pub(crate) async fn ask(source: Source, question: Question, provider: AgentProvider) -> Result<Thread> {
    let (root, scope) = (source.root.as_str(), &source.scope);
    let retry = question.retry == Some(true);
    let mut text = js_trim(&question.text).to_string();
    let mut images = question.images.clone();
    if text.is_empty() && images.is_empty() && !retry {
        return Err(Error::bad("Ask a question first"));
    }

    let mut files = None;
    let mut context = None;
    let mut thread = if let Some(id) = &question.thread {
        check_thread_id(id)?;
        let mut thread = load_threads(root, scope)
            .await
            .into_iter()
            .find(|t| &t.id == id)
            .ok_or_else(|| Error::bad("That thread was deleted"))?;
        // a preference change applies to new conversations, never to another CLI's session
        thread.provider = Some(match thread.provider {
            Some(AgentProvider::Codex) => AgentProvider::Codex,
            _ => AgentProvider::Claude,
        });
        if get_chat_job(root, scope, id).is_some_and(|j| !j.finished()) {
            return Err(Error::bad("The agent is still answering the last question"));
        }
        if retry {
            // the failed answer goes, and the question it failed on is asked again
            let failed = |m: &Message| m.role == Role::Assistant && m.error.as_deref().is_some_and(|e| !e.is_empty());
            if thread.messages.last().is_some_and(failed) {
                thread.messages.pop();
            }
            match thread.messages.pop() {
                Some(last) if last.role == Role::User => {
                    text = last.text;
                    context = last.context;
                    images = last.images;
                }
                _ => return Err(Error::bad("There is no question to ask again")),
            }
        }
        thread
    } else if retry {
        return Err(Error::bad("Pick a thread to ask again in"));
    } else {
        let diff = parse_diff(&read_diff(root, &source.from, &source.to).await?);
        let anchor = match &question.span {
            Some(span) => anchor_for(&diff, span)?,
            None => whole_anchor(&diff, question.path.as_deref())?,
        };
        files = Some(diff);
        Thread {
            id: new_thread_id(),
            anchor,
            messages: Vec::new(),
            created_at: now_iso(),
            provider: Some(provider),
            session_id: None,
            session_cost: None,
            session_tokens: None,
            outdated: false,
            model: None,
            effort: None,
        }
    };

    // Claude's own flags, Codex is asked as it's set up
    if thread.provider != Some(AgentProvider::Codex) {
        if let Some(model) = &question.model {
            check_model(model)?;
            thread.model = Some(model.clone());
        }
        if let Some(effort) = question.effort {
            thread.effort = Some(effort);
        }
    }

    // for the suggestions in the answers, checked against the diff as it is now
    let diff = match files {
        Some(files) => files,
        None => parse_diff(&read_diff(root, &source.from, &source.to).await?),
    };
    if let Some(added) = question.context.as_ref().filter(|c| !retry && !c.is_empty()) {
        let anchors = added.iter().map(|a| match a {
            ContextRef::Span(span) => anchor_for(&diff, span),
            ContextRef::Path { path } if path.is_empty() => Err(Error::bad("Pick lines or a file to add")),
            ContextRef::Path { path } => whole_anchor(&diff, Some(path)),
        });
        context = Some(anchors.collect::<Result<Vec<_>>>()?);
    }
    let asked = Message {
        context,
        images: sloppy_ai::images::claim(&images, &crate::threads::images_dir(root, &thread.id)),
        ..message(Role::User, text)
    };
    let before = thread.clone();
    thread.messages.push(asked);
    save_thread(root, scope, thread.clone()).await?;

    let shown = render_thread(thread.clone(), &diff);
    let key = job_key(root, scope, &thread.id);
    let answering = Answering::new(source, thread, before, question.section, diff);
    CHAT.start(key, move |job| answering.run(job).boxed());
    Ok(shown)
}

/// D5-R29.
enum Outcome {
    Result {
        /// the agent's result event, split up
        text: Option<String>,
        error: Option<String>,
        session_cost: Option<f64>,
        turn_cost: Option<f64>,
        thinking_tokens: Option<u64>,
        steps: Vec<Step>,
        /// the answer as streamed, in case the result leaves it out
        pending: String,
        session_id: Option<String>,
        model: Option<String>,
        resumed: bool,
        /// how long the thinking took, from each thought to whatever came after it
        thinking: Duration,
        /// how much of the context the session fills, as of its last turn
        tokens: Option<u64>,
    },
    Failed {
        stderr: String,
        code: Option<i32>,
        answered: bool,
    },
}

fn cancelled(answered: bool) -> Outcome {
    Outcome::Failed {
        stderr: "Cancelled".into(),
        code: None,
        answered,
    }
}

/// What `finish` sets on the thread when the agent reported a session.
struct Session {
    id: String,
    cost: Option<f64>,
    tokens: Option<u64>,
}

/// One answer's job (`answer` in ask.ts).
struct Answering {
    source: Source,
    /// with the question in it
    thread: Thread,
    /// the thread before this question
    before: Thread,
    section: Option<String>,
    files: Vec<DiffFile>,
    provider: AgentProvider,
    /// the question with its context, as the agent reads it
    question: String,
    /// the images asked about with it
    images: Vec<PathBuf>,
    /// sessions are kept apart from the repo's own, so they don't crowd its /resume list
    cwd: PathBuf,
    /// the whole change, for the agent to read and search; written for each answer, gone once it's in
    diff_path: PathBuf,
    started: Instant,
}

impl Answering {
    fn new(source: Source, thread: Thread, before: Thread, section: Option<String>, files: Vec<DiffFile>) -> Answering {
        let cwd = repo_dir(&source.root).join("sessions");
        Answering {
            provider: thread.provider.unwrap_or(AgentProvider::Claude),
            question: thread.messages.last().map(with_context).unwrap_or_default(),
            images: thread.messages.last().map_or_else(Vec::new, |m| m.images.iter().map(PathBuf::from).collect()),
            diff_path: cwd.join(format!("{}.diff", thread.id)),
            cwd,
            source,
            thread,
            before,
            section,
            files,
            started: Instant::now(),
        }
    }

    /// D5-R27: an error is saved in place of the answer, then rethrown for the job to emit.
    async fn run(self, job: Arc<Job<ChatEvent>>) -> Result<()> {
        let result = self.answer(&job).await;
        if let Err(e) = &result {
            // stopped while it waited for the checkout: saved as the page shows it
            let error = last_error(&job).filter(|_| job.finished());
            let _ = self.finish_error(&error.unwrap_or_else(|| error_message(e))).await;
        }
        let _ = tokio::fs::remove_file(&self.diff_path).await;
        result
    }

    /// D5-R23–R26.
    async fn answer(&self, job: &Arc<Job<ChatEvent>>) -> Result<()> {
        if job.finished() {
            return self.finish_error("Cancelled").await.map(drop);
        }
        let status = format!("Starting {}", provider_label(self.provider));
        CHAT.emit(job, ChatEvent::Status { text: status });
        tokio::fs::create_dir_all(&self.cwd).await?;
        if job.finished() {
            return self.finish_error("Cancelled").await.map(drop);
        }
        let Source { root, from, to, .. } = &self.source;
        tokio::fs::write(&self.diff_path, read_diff(root, from, to).await?).await?;
        write_skills(&skills_dir(&self.cwd), &SKILLS).await?;

        // a follow-up resumes the session, falling back to a new one when it's gone. A claude without the
        // summarised thinking flag answers without it
        static OLD_CLAUDE: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?i)unknown option.*thinking-display").unwrap());
        let mut resume = self.before.session_id.clone().filter(|s| !s.is_empty());
        let mut thinking = true;
        let mut outcome = None;
        for _ in 0..3 {
            if job.finished() {
                break;
            }
            let prompt = match resume {
                Some(_) => self.question.clone(),
                None => self.fresh().await,
            };
            let tried = self.attempt(job, &prompt, resume.clone(), thinking).await?;
            let retry = match &tried {
                Outcome::Failed { stderr, answered, .. } if !job.finished() => {
                    if self.provider == AgentProvider::Claude && thinking && OLD_CLAUDE.is_match(stderr) {
                        thinking = false;
                        true
                    } else if resume.is_some() && !answered {
                        resume = None;
                        true
                    } else {
                        false
                    }
                }
                _ => false,
            };
            outcome = Some(tried);
            if !retry {
                break;
            }
        }

        if job.finished() {
            // cancelled, or the CLI couldn't start. The page has the error already
            let error = last_error(job).unwrap_or_else(|| "Cancelled".into());
            return self.finish_error(&error).await.map(drop);
        }
        let label = provider_label(self.provider);
        let Some(Outcome::Result {
            text,
            error,
            session_cost,
            turn_cost,
            thinking_tokens,
            steps,
            pending,
            session_id,
            model,
            resumed,
            thinking,
            tokens,
        }) = outcome
        else {
            let (stderr, code) = match outcome {
                Some(Outcome::Failed { stderr, code, .. }) => (stderr, code),
                _ => (String::new(), None),
            };
            let stderr = js_trim(&stderr);
            return Err(Error::msg(if stderr.is_empty() {
                let code = code.map_or("null".into(), |c| c.to_string());
                format!("{label} exited with code {code} before answering")
            } else {
                stderr.to_string()
            }));
        };
        if let Some(error) = error.filter(|e| !e.is_empty()) {
            return Err(Error::msg(error));
        }
        // claude reports what the whole session cost, a resumed one includes the earlier answers
        let previous = if resumed {
            self.before.session_cost.unwrap_or(0.0)
        } else {
            0.0
        };
        // to a millionth of a dollar, the subtraction leaves float noise behind
        let cost = turn_cost.or(session_cost.map(|total| ((total - previous) * 1e6).round().max(0.0) / 1e6));
        let thinking_ms = thinking.as_millis() as f64;
        let text = js_trim(text.as_deref().unwrap_or(&pending)).to_string();
        let reply = Message {
            refs: save_refs(&text, |r| lines_in_diff(&self.files, r)),
            steps: Some(steps),
            thinking_tokens,
            thinking_ms: (thinking_ms > 0.0).then_some(thinking_ms),
            cost,
            duration_ms: Some(self.started.elapsed().as_millis() as f64),
            model,
            provider: Some(self.provider),
            ..message(Role::Assistant, text)
        };
        let session = session_id.filter(|s| !s.is_empty()).map(|id| Session {
            id,
            cost: session_cost,
            tokens,
        });
        match self.finish(reply, session).await? {
            Some(done) => CHAT.emit(
                job,
                ChatEvent::Done {
                    thread: render_thread(done, &self.files),
                },
            ),
            None => CHAT.emit(
                job,
                ChatEvent::Error {
                    message: "The thread was deleted while the agent answered".into(),
                },
            ),
        }
        Ok(())
    }

    /// D5-R25: a full prompt for a new session, with the earlier questions and answers when there are any.
    async fn fresh(&self) -> String {
        let added = self.thread.messages[0].context.as_ref().is_some_and(|c| !c.is_empty());
        first_prompt(
            &self.source,
            &self.before,
            &self.question,
            &self.files,
            self.section.as_deref(),
            &self.diff_path,
            added,
        )
        .await
    }

    /// D5-R29: one run of the CLI, streaming its thinking and answer to the page.
    async fn attempt(
        &self,
        job: &Arc<Job<ChatEvent>>,
        prompt: &str,
        resume: Option<String>,
        thinking: bool,
    ) -> Result<Outcome> {
        if job.finished() {
            return Ok(cancelled(false));
        }
        let (provider, label) = (self.provider, provider_label(self.provider));
        let on_error = job.clone();
        let mut agent = run_agent(AgentOptions {
            provider,
            cwd: self.cwd.clone(),
            root: PathBuf::from(&self.source.root),
            dirs: Vec::new(),
            input: prompt.into(),
            images: self.images.clone(),
            system: Some(system(&self.cwd)),
            // picked in the chat, "default" or none for what's set up
            model: (self.thread.model.clone())
                .filter(|m| !m.is_empty() && m != "default")
                .or_else(|| model_for(provider, Purpose::Chat)),
            effort: self.thread.effort.filter(|e| *e != Effort::Default).map(effort_name),
            resume: resume.clone(),
            schema: None,
            thinking,
            // the user's skills and plugins, for the field's `/` menu
            user_settings: true,
            cancel: job.stop.clone(),
            on_spawn_error: Box::new(move |e| {
                let message = format!("Couldn't start {label}: {e}");
                CHAT.emit(&on_error, ChatEvent::Error { message });
            }),
        })
        .await?;
        job.set_child(agent.child.clone());
        if job.finished() {
            agent.child.kill();
            return Ok(cancelled(false));
        }

        let mut steps = Vec::new();
        // text said before a tool call is a step on the way, only the last of it is the answer
        let mut pending: Vec<String> = Vec::new();
        let (mut session_id, mut model, mut tokens) = (None, None, None);
        let mut answered = false;
        // thinking comes in stretches between tool calls, each is timed until what follows it
        let mut thought = Duration::ZERO;
        let mut since: Option<Instant> = None;
        while let Some(event) = agent.events.next().await {
            if job.finished() {
                agent.child.kill();
                return Ok(cancelled(answered));
            }
            match event {
                AgentEvent::Init {
                    session_id: id,
                    model: m,
                } => {
                    (session_id, model) = (id, m);
                    CHAT.emit(
                        job,
                        ChatEvent::Status {
                            text: "Thinking".into(),
                        },
                    );
                }
                AgentEvent::ThinkingTokens { tokens } => CHAT.emit(job, ChatEvent::ThinkingTokens { tokens }),
                AgentEvent::Delta {
                    channel: Channel::Thinking,
                    text,
                } => {
                    since.get_or_insert_with(Instant::now);
                    if !text.is_empty() {
                        answered = true;
                        CHAT.emit(job, ChatEvent::Thinking { text });
                    }
                }
                AgentEvent::Delta {
                    channel: Channel::Text,
                    text,
                } => {
                    if !text.is_empty() {
                        done_thinking(&mut since, &mut thought);
                        answered = true;
                        CHAT.emit(job, ChatEvent::Text { text });
                    }
                }
                AgentEvent::Content { blocks, context_tokens } => {
                    answered = true;
                    tokens = context_tokens.or(tokens);
                    for block in blocks {
                        match block.kind {
                            BlockKind::Thinking if !block.text.is_empty() => {
                                steps.push(Step::Thinking { text: block.text });
                            }
                            BlockKind::Text if !block.text.is_empty() => pending.push(block.text),
                            BlockKind::Tool => {
                                done_thinking(&mut since, &mut thought);
                                steps.extend(pending.drain(..).map(|text| Step::Text { text }));
                                steps.push(Step::Tool {
                                    text: block.text.clone(),
                                    detail: None,
                                });
                                CHAT.emit(
                                    job,
                                    ChatEvent::Tool {
                                        text: block.text,
                                        detail: None,
                                    },
                                );
                            }
                            _ => {}
                        }
                    }
                }
                AgentEvent::Result {
                    text,
                    session_id: id,
                    session_cost,
                    turn_cost,
                    thinking_tokens,
                    context_tokens,
                    error,
                    ..
                } => {
                    // the result is all we need, don't wait on anything else keeping the CLI alive
                    agent.child.kill();
                    done_thinking(&mut since, &mut thought);
                    // failed before saying anything, like resuming a session that's gone: worth another try
                    if let Some(stderr) = error.clone().filter(|e| !e.is_empty() && !answered) {
                        return Ok(Outcome::Failed {
                            stderr,
                            code: None,
                            answered,
                        });
                    }
                    return Ok(Outcome::Result {
                        text,
                        error,
                        session_cost,
                        turn_cost,
                        thinking_tokens,
                        steps,
                        pending: pending.join("\n\n"),
                        session_id: id.or(session_id),
                        model,
                        resumed: resume.is_some(),
                        thinking: thought,
                        tokens: context_tokens.or(tokens),
                    });
                }
            }
        }
        // stderr is read to its end, the exit can come before it
        let code = agent.exited.wait().await;
        agent.stderr.closed().await;
        Ok(Outcome::Failed {
            stderr: agent.stderr.get(),
            code,
            answered,
        })
    }

    /// D5-R28: the error saved in place of the answer.
    async fn finish_error(&self, error: &str) -> Result<Option<Thread>> {
        let failed = Message {
            error: Some(error.into()),
            provider: Some(self.provider),
            duration_ms: Some(self.started.elapsed().as_millis() as f64),
            ..message(Role::Assistant, String::new())
        };
        self.finish(failed, None).await
    }

    /// D5-R28: adds the answer, or the error that took its place, to the saved thread. A thread deleted while
    /// the agent answered stays deleted (None).
    async fn finish(&self, reply: Message, session: Option<Session>) -> Result<Option<Thread>> {
        let id = &self.thread.id;
        let mut updated = None;
        update_threads(&self.source.root, &self.source.scope, |threads| {
            let mut next = threads.to_vec();
            let thread = next.iter_mut().find(|t| &t.id == id)?;
            if let Some(s) = session {
                // a None cost or token count clears the old one
                (thread.session_id, thread.session_cost, thread.session_tokens) = (Some(s.id), s.cost, s.tokens);
            }
            thread.messages.push(reply);
            updated = Some(thread.clone());
            Some(next)
        })
        .await?;
        Ok(updated)
    }
}

fn done_thinking(since: &mut Option<Instant>, thought: &mut Duration) {
    if let Some(at) = since.take() {
        *thought += at.elapsed();
    }
}

/// The message of the job's last event when that is an error.
fn last_error(job: &Job<ChatEvent>) -> Option<String> {
    match job.events().pop() {
        Some(ChatEvent::Error { message }) => Some(message),
        _ => None,
    }
}

/// The CLI's word for an effort level (`high`, …).
fn effort_name(e: Effort) -> String {
    serde_json::to_value(e)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// 50 §9.1 (ask.test.ts) and §9.2 (chat-codex.test.ts) against stub CLIs. Inline, as they drive the crate-internal
/// `ask`/`source_for` with an explicit provider: `ask_claude` reads the user's real prefs (S18).
#[cfg(test)]
mod tests;
