//! owner: D4-WP4 — 40 §6.7 R35–R54: start_guide, get_job, cancel_job, prompt, render_diff, GUIDE_SCHEMA

use std::sync::{Arc, LazyLock};

use futures::StreamExt;
use sloppy_core::js::{js_trim, utf16_len};
use sloppy_core::json::now_iso;
use sloppy_core::types::{AgentProvider, DiffFile, FileStatus, Guide, GuideDraft, GuideEvent};
use sloppy_core::{Error, Result};
use sloppy_diff::{hunk_text, parse_diff};

use crate::agent::{AgentEvent, AgentOptions, BlockKind, run_agent};
use crate::jobs::{Job, JobQueue};
use crate::provider::{Purpose, model_for, provider_label};

pub(crate) mod api;
mod progress;
pub(crate) mod store;

pub use api::{BranchStatus, GuideRange, RangeInfo};
pub use progress::{GuideProgress, apply_guide_event, start_progress};
pub use sloppy_core::types::guide::{KINDS, order_sections};

/// The structured output the agent must return (40 Appendix C, `JSON.stringify` of the old object).
pub const GUIDE_SCHEMA: &str = r#"{"type":"object","additionalProperties":false,"required":["title","summary","sections"],"properties":{"title":{"type":"string","description":"Short title for the whole change"},"summary":{"type":"string","description":"Markdown, 2-4 sentences on what the change does"},"sections":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["title","kind","rationale","commits","hunks","notes"],"properties":{"title":{"type":"string"},"kind":{"type":"string","enum":["core","supporting","chore"]},"rationale":{"type":"string","description":"Markdown: why this part exists"},"commits":{"type":"array","items":{"type":"string"}},"hunks":{"type":"array","items":{"type":"string"},"minItems":1},"notes":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["hunk","text"],"properties":{"hunk":{"type":"string"},"text":{"type":"string"}}}}}}}}}"#;

/// `GUIDE_SCHEMA` for an update: each section also says which step of the previous guide it continues.
static UPDATE_SCHEMA: LazyLock<String> = LazyLock::new(|| {
    GUIDE_SCHEMA.replace(
        r#""required":["title","kind","rationale","commits","hunks","notes"],"properties":{"#,
        r#""required":["id","title","kind","rationale","commits","hunks","notes"],"properties":{"id":{"type":"string","description":"The id of the step of the previous guide this one continues, empty for a new step"},"#,
    )
});

/// 40 Appendix A, no trailing newline.
const PROMPT: &str = include_str!("../../assets/guide-prompt.txt");

/// Beyond this (UTF-16 units) the hunk bodies are shortened and the agent reads the rest itself.
const MAX_DIFF_CHARS: usize = 400_000;
const SHORT_HUNK_LINES: usize = 30;

static GUIDES: LazyLock<JobQueue<GuideEvent>> = LazyLock::new(|| JobQueue::new("guides"));

/// D4-R35.
fn job_key(root: &str, start: &str, stop: &str) -> String {
    format!("{root}\0{start}..{stop}")
}

/// Joins a running job for the range, else starts one on the `guides` queue (D4-R35…). `previous` is the range
/// of a saved guide for an earlier version of the change: the agent updates that one, and the steps it keeps
/// stay under their ids.
pub fn start_guide(
    root: &str,
    start: &str,
    stop: &str,
    pr: Option<u64>,
    previous: Option<(String, String)>,
    provider: AgentProvider,
) -> Arc<Job<GuideEvent>> {
    let (r, a, b) = (root.to_string(), start.to_string(), stop.to_string());
    GUIDES.start(job_key(root, start, stop), move |job| {
        Box::pin(run(job, r, a, b, pr, previous, provider))
    })
}

pub fn get_job(root: &str, start: &str, stop: &str) -> Option<Arc<Job<GuideEvent>>> {
    GUIDES.get(&job_key(root, start, stop))
}

pub fn cancel_job(root: &str, start: &str, stop: &str) {
    GUIDES.cancel(&job_key(root, start, stop));
}

fn status(text: impl Into<String>) -> GuideEvent {
    GuideEvent::Status { text: text.into() }
}

/// D4-R36.
async fn run(
    job: Arc<Job<GuideEvent>>,
    root: String,
    start: String,
    stop: String,
    pr: Option<u64>,
    previous: Option<(String, String)>,
    provider: AgentProvider,
) -> Result<()> {
    let emit = |e: GuideEvent| GUIDES.emit(&job, e);
    emit(status("Reading commits and diff"));
    let context = async {
        match pr {
            None => Ok(String::new()),
            Some(n) => pr_context(&root, n).await,
        }
    };
    let (log, patch, context) = futures::try_join!(
        sloppy_git::commit_log(&root, &start, &stop),
        sloppy_git::read_diff(&root, &start, &stop),
        context
    )?;
    // cancelled while reading
    if job.finished() {
        return Ok(());
    }
    let files = parse_diff(&patch);
    if files.iter().all(|f| f.hunks.is_empty()) {
        return Err(Error::msg("There are no content changes to guide in this range."));
    }

    // as the reader sees it now: the hunks each step still has, under the ids the marks are kept by
    let previous = match &previous {
        Some((a, b)) => store::load_guide(&root, a, b)
            .await
            .map(|g| store::previous_guide(g, &files)),
        None => None,
    };
    let mut input = prompt(&start, &stop, &log, &files, &context);
    if let Some(p) = &previous {
        input.push_str(&update_block(p));
    }

    let label = provider_label(provider);
    let selected = model_for(provider, Purpose::Guide);
    let failed = job.clone();
    let agent = run_agent(AgentOptions {
        provider,
        cwd: root.clone().into(),
        root: root.clone().into(),
        dirs: vec![],
        input,
        images: Vec::new(),
        system: None,
        model: selected.clone(),
        effort: None,
        resume: None,
        schema: Some(if previous.is_some() {
            &UPDATE_SCHEMA
        } else {
            GUIDE_SCHEMA
        }),
        thinking: false,
        user_settings: false,
        cancel: job.stop.clone(),
        on_spawn_error: Box::new(move |e| {
            GUIDES.emit(
                &failed,
                GuideEvent::Error {
                    message: format!("Couldn't start {label}: {e}"),
                },
            )
        }),
    })
    .await?;
    job.set_child(agent.child.clone());
    if job.finished() {
        agent.child.kill();
        return Ok(());
    }

    emit(status(format!("Starting {label}")));
    let mut model = selected.unwrap_or_else(|| "default".into());
    let mut events = agent.events;
    while let Some(event) = events.next().await {
        // returning drops `events`, which kills the child
        if job.finished() {
            return Ok(());
        }
        match event {
            AgentEvent::Init { model: m, .. } => {
                model = m.unwrap_or(model);
                emit(status(format!("{label} is reviewing the change ({model})")));
            }
            AgentEvent::Content { blocks, .. } => {
                for b in blocks.into_iter().filter(|b| b.kind == BlockKind::Tool) {
                    emit(GuideEvent::Tool { text: b.text });
                }
            }
            AgentEvent::Result { error, structured, .. } => {
                let keys = store::draft_keys(structured.as_ref());
                let ids = store::draft_ids(structured.as_ref());
                let draft = structured.and_then(|v| serde_json::from_value::<GuideDraft>(v).ok());
                let draft = match (error.filter(|e| !e.is_empty()), draft) {
                    (None, Some(draft)) => draft,
                    (error, _) => {
                        return Err(Error::msg(
                            error.unwrap_or_else(|| format!("{label} stopped without a guide")),
                        ));
                    }
                };
                emit(status("Writing the guide"));
                let mut sections = store::reconcile(&draft, &files);
                if let Some(p) = &previous {
                    store::keep_ids(&mut sections, &ids, &p.sections);
                }
                let guide = Guide {
                    version: if previous.is_some() { 2 } else { 1 },
                    repo: root.clone(),
                    start: start.clone(),
                    stop: stop.clone(),
                    created_at: now_iso(),
                    model,
                    provider: Some(provider),
                    pr,
                    review_key: previous.as_ref().map(Guide::marks_key),
                    sections,
                    title: draft.title,
                    summary: draft.summary,
                    earlier: false,
                    changed: 0,
                };
                store::write_guide(&guide, &keys).await?;
                emit(GuideEvent::Done { start, stop });
                // the result is all we need, don't wait on hooks or anything else keeping it alive
                agent.child.kill();
                return Ok(());
            }
            _ => {}
        }
    }

    let code = agent.exited.wait().await;
    agent.stderr.closed().await;
    if job.finished() {
        return Ok(());
    }
    let stderr = agent.stderr.get();
    let stderr = js_trim(&stderr);
    Err(Error::msg(if stderr.is_empty() {
        let code = code.map_or("null".into(), |c| c.to_string());
        format!("{label} exited with code {code} before finishing")
    } else {
        stderr.to_string()
    }))
}

/// D4-R36: the PR block, D5's `pr_context_of` (a failed read falls back to one sentence).
async fn pr_context(root: &str, number: u64) -> Result<String> {
    let number = sloppy_gh::check_pr_number(&number.to_string())?;
    Ok(sloppy_gh::pr_context_of(root, number).await)
}

/// Appendix A, filled in one pass so a diff holding `{stop}` stays as it is (D4-R37).
pub fn prompt(start: &str, stop: &str, log: &str, files: &[DiffFile], pr: &str) -> String {
    let pr_block = if pr.is_empty() {
        String::new()
    } else {
        format!(
            "{pr}\n\nWhere the change doesn't do what the description says, or does more than it says, point it out in the summary or in a note on the hunk.\n\n"
        )
    };
    let diff = render_diff(files);
    let vars = [
        ("start", start),
        ("stop", stop),
        ("pr_block", &pr_block),
        ("log", js_trim(log)),
        ("diff", &diff),
    ];
    let mut out = String::with_capacity(PROMPT.len() + diff.len() + log.len() + pr_block.len());
    let mut rest = PROMPT;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        match vars
            .iter()
            .find(|(k, _)| rest.strip_prefix(k).is_some_and(|r| r.starts_with('}')))
        {
            Some((k, v)) => {
                out.push_str(v);
                rest = &rest[k.len() + 1..];
            }
            None => out.push('{'),
        }
    }
    out.push_str(rest);
    out
}

/// What follows the prompt when the change was guided before: the previous guide as it fits the diff now, and
/// what to keep of it.
fn update_block(previous: &Guide) -> String {
    let (new, steps): (Vec<_>, Vec<_>) = previous.sections.iter().partition(|s| s.id == "other");
    let ids = |of: Vec<&str>| if of.is_empty() { "none".into() } else { of.join(" ") };
    let new = ids(new.iter().flat_map(|s| s.hunks.iter().map(String::as_str)).collect());
    let lost = ids(steps.iter().filter(|s| s.changed).map(|s| s.id.as_str()).collect());
    format!(
        r#"

This change was guided before, at an earlier version of it, and the reviewer has been reading that guide. Update it instead of starting over wherever it still fits. Its title was "{title}" and its summary:

{summary}

Its steps, each with the hunks it still has in the diff above, which may be none:

<previous-guide>
{steps}
</previous-guide>

Hunks that are new or changed since then, in no step yet: {new}
Steps that lost hunks since then: {lost}

- Return a step that still holds with its `id`, also one whose hunks all changed and are now among the new ones, and with its title, rationale and notes as they were, corrected only where the newer commits made them untrue or incomplete. The reviewer's progress is kept by step id and hunk, so leave an unchanged hunk in its step unless it plainly belongs elsewhere now.
- Put each new or changed hunk in the step it belongs to, or in a new step. A new step has an empty `id`.
- Leave out a step that has no hunks left, and rewrite the title and the summary where they no longer describe the whole change.
- If the change has become a different one that the old steps no longer describe, write a new guide: every `id` empty."#,
        title = previous.title,
        summary = previous.summary,
        steps = serde_json::to_string_pretty(&steps).unwrap_or_default(),
    )
}

/// Every file in full, or every hunk cut to 30 lines when that is over 400 000 UTF-16 units (D4-R38).
pub fn render_diff(files: &[DiffFile]) -> String {
    let render = |max| {
        files
            .iter()
            .map(|f| render_file(f, max))
            .collect::<Vec<_>>()
            .join("\n\n")
    };
    let full = render(None);
    if utf16_len(&full) <= MAX_DIFF_CHARS {
        return full;
    }
    render(Some(SHORT_HUNK_LINES))
}

pub fn render_file(file: &DiffFile, max_lines: Option<usize>) -> String {
    let path = if file.old_path != file.new_path {
        format!("{} → {}", file.old_path, file.new_path)
    } else {
        file.new_path.clone()
    };
    let status = match file.status {
        FileStatus::Modified => "modified",
        FileStatus::Added => "added",
        FileStatus::Deleted => "deleted",
        FileStatus::Renamed => "renamed",
        FileStatus::Copied => "copied",
    };
    let head = format!("### {path} ({status})");
    if file.binary {
        return format!("{head}\nbinary file");
    }
    std::iter::once(head)
        .chain(
            file.hunks
                .iter()
                .map(|h| format!("[{}] {}", h.id, hunk_text(h, max_lines))),
        )
        .collect::<Vec<_>>()
        .join("\n")
}
