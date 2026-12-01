//! owner: D5-WP1 — 50 §5, §6.1 R1–R18: thread storage, scopes, ids, render/prepare/adopt
//! Threads are saved next to the guides, one file per scope, and anchored to hunk ids.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};

use serde::{Deserialize, Serialize};
use sloppy_core::json::{atomic_write, to_json_tabs};
use sloppy_core::paths::repo_dir;
use sloppy_core::types::{
    Anchor, DiffFile, DiffMode, Elsewhere, ElsewhereAnchor, ElsewhereThread, LineSpan, Role, Scope, ShownSuggestion,
    Suggestion, Thread, check_scope, check_thread_id, find_hunk, lines_of, span_at, span_label, span_lines,
};
use sloppy_core::{Error, Result};

use crate::markdown::first_line;
use crate::span::marked;
use crate::suggest::suggestion_blocks;

/// D5-R4: `repo_dir(root)/threads/<scope>.json`; a `Scope` is checked when it is made.
pub(crate) fn threads_path(root: &str, scope: &Scope) -> PathBuf {
    repo_dir(root).join("threads").join(format!("{}.json", scope.as_str()))
}

/// D5-R6: any read or parse error is no threads; `version` is not checked.
pub async fn load_threads(root: &str, scope: &Scope) -> Vec<Thread> {
    #[derive(Deserialize)]
    struct Saved {
        #[serde(default)]
        threads: Option<Vec<Thread>>,
    }
    let Ok(text) = tokio::fs::read_to_string(threads_path(root, scope)).await else {
        return Vec::new();
    };
    serde_json::from_str::<Saved>(&text)
        .ok()
        .and_then(|s| s.threads)
        .unwrap_or_default()
}

/// D5-R7: `change` returns None to leave the file alone. One change at a time per file: two answers finishing
/// together would otherwise each write the file without the other's thread.
pub(crate) async fn update_threads(
    root: &str,
    scope: &Scope,
    change: impl FnOnce(&[Thread]) -> Option<Vec<Thread>>,
) -> Result<Vec<Thread>> {
    // ponytail: one lock per threads file ever touched, never dropped; a handful per repo
    static QUEUES: LazyLock<Mutex<HashMap<PathBuf, Arc<tokio::sync::Mutex<()>>>>> = LazyLock::new(Mutex::default);
    #[derive(Serialize)]
    struct Saved<'a> {
        version: u32,
        threads: &'a [Thread],
    }
    let path = threads_path(root, scope);
    let queue = QUEUES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(path.clone())
        .or_default()
        .clone();
    let _turn = queue.lock().await;
    let current = load_threads(root, scope).await;
    let Some(threads) = change(&current) else {
        return Ok(current);
    };
    // written aside first: a crash mid-write must not lose every thread
    let mut temp = path.clone().into_os_string();
    temp.push(format!(".{}.tmp", std::process::id()));
    let json = to_json_tabs(&Saved {
        version: 1,
        threads: &threads,
    })?;
    atomic_write(&path, json.as_bytes(), &PathBuf::from(temp)).await?;
    Ok(threads)
}

/// D5-R8: replaces the thread with its id, or appends it.
pub(crate) async fn save_thread(root: &str, scope: &Scope, thread: Thread) -> Result<Vec<Thread>> {
    update_threads(root, scope, |threads| {
        let mut next = threads.to_vec();
        match next.iter_mut().find(|t| t.id == thread.id) {
            Some(t) => *t = thread,
            None => next.push(thread),
        }
        Some(next)
    })
    .await
}

/// A thread's images: by its id alone, so they stay put when `adopt_threads` moves its scope's file (Codex was
/// given their paths).
pub(crate) fn images_dir(root: &str, thread: &str) -> PathBuf {
    repo_dir(root).join("threads").join("images").join(thread)
}

/// D5-R9: the file goes once its last thread does, and a thread's images with it.
pub(crate) async fn delete_thread(root: &str, scope: &Scope, id: &str) -> Result<()> {
    check_thread_id(id)?;
    let left = update_threads(root, scope, |threads| {
        Some(threads.iter().filter(|t| t.id != id).cloned().collect())
    })
    .await?;
    let _ = tokio::fs::remove_dir_all(images_dir(root, id)).await;
    if left.is_empty() {
        match tokio::fs::remove_file(threads_path(root, scope)).await {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    Ok(())
}

/// D5-R10: moves the threads saved under `from` to `to` when `to` has none yet.
pub async fn adopt_threads(root: &str, from: &Scope, to: &Scope) {
    let target = threads_path(root, to);
    if tokio::fs::metadata(&target).await.is_ok() {
        return;
    }
    let _ = tokio::fs::rename(threads_path(root, from), target).await;
}

struct Subject {
    sha: String,
    parent: String,
    subject: String,
}

/// D5-R17: the threads saved about the repo's other diffs, newest first.
pub(crate) async fn threads_elsewhere(root: &str, here: &Scope) -> Vec<Elsewhere> {
    let mut scopes = Vec::new();
    if let Ok(mut dir) = tokio::fs::read_dir(repo_dir(root).join("threads")).await {
        while let Ok(Some(entry)) = dir.next_entry().await {
            let name = entry.file_name().to_string_lossy().into_owned();
            let scope = name.strip_suffix(".json").and_then(|s| check_scope(s).ok());
            scopes.extend(scope.filter(|s| s != here));
        }
    }
    scopes.sort();
    let found = futures::future::join_all(scopes.iter().map(|scope| async move {
        let mut threads: Vec<ElsewhereThread> = load_threads(root, scope)
            .await
            .iter()
            .map(|t| ElsewhereThread {
                id: t.id.clone(),
                question: t.messages.first().map(|m| first_line(&m.text)).unwrap_or_default(),
                anchor: ElsewhereAnchor {
                    path: t.anchor.path.clone(),
                    label: t.anchor.label.clone(),
                },
                at: t.messages.last().map_or(&t.created_at, |m| &m.created_at).clone(),
            })
            .collect();
        threads.sort_by(|a, b| b.at.cmp(&a.at));
        (scope.clone(), threads)
    }));
    let tos: Vec<&str> = scopes
        .iter()
        .filter_map(|s| s.as_str().split_once("..").map(|(_, to)| to))
        .collect();
    let (found, commits) = futures::join!(found, subjects(root, &tos));
    let mut out: Vec<Elsewhere> = found
        .into_iter()
        .filter(|(_, threads)| !threads.is_empty())
        .map(|(scope, threads)| {
            let (kind, label, params) = where_is(&scope, &commits);
            Elsewhere {
                scope,
                kind,
                label,
                params,
                threads,
            }
        })
        .collect();
    out.sort_by(|a, b| b.threads[0].at.cmp(&a.threads[0].at));
    out
}

/// Each commit's subject and first parent, by full sha; commits gone since are left out.
async fn subjects(root: &str, shas: &[&str]) -> Vec<Subject> {
    if shas.is_empty() {
        return Vec::new();
    }
    let mut args = vec![
        "log",
        "--no-walk=unsorted",
        "--ignore-missing",
        "--format=%H%x00%P%x00%s",
    ];
    args.extend(shas);
    args.push("--");
    let out = sloppy_git::git(root, &args).await.unwrap_or_default();
    out.split('\n')
        .filter(|l| !l.is_empty())
        .map(|line| {
            let mut parts = line.splitn(3, '\0');
            let mut next = || parts.next().unwrap_or("").to_string();
            let (sha, parents, subject) = (next(), next(), next());
            let parent = parents.split(' ').next().unwrap_or("").to_string();
            Subject { sha, parent, subject }
        })
        .collect()
}

/// D5-R18: how a scope reads, and the page params that show its diff.
fn where_is(scope: &Scope, commits: &[Subject]) -> (DiffMode, String, Vec<(String, String)>) {
    let s = scope.as_str();
    let param = |k: &str, v: &str| (k.to_string(), v.to_string());
    if s == "worktree" {
        return (DiffMode::Worktree, "Uncommitted changes".into(), Vec::new());
    }
    if let Some(pr) = s.strip_prefix("pr-") {
        return (DiffMode::Pr, format!("#{pr}"), vec![param("pr", pr)]);
    }
    if let Some(branch) = s.strip_prefix("branch-") {
        let branch = decode_uri_component(branch);
        return (DiffMode::Branch, branch.clone(), vec![param("branch", &branch)]);
    }
    let (from, to) = s.split_once("..").unwrap_or((s, ""));
    let commit = commits.iter().find(|c| c.sha.starts_with(to));
    // one commit against its parent, otherwise a range named after its last commit
    let kind = if commit.is_some_and(|c| c.parent.starts_with(from)) {
        DiffMode::Commit
    } else {
        DiffMode::Range
    };
    let label = commit.map_or_else(
        || format!("{}..{}", &from[..from.len().min(7)], &to[..to.len().min(7)]),
        |c| c.subject.clone(),
    );
    (kind, label, vec![param("from", from), param("to", to)])
}

/// JS `decodeURIComponent`; the raw text where JS would throw (D5-R3).
fn decode_uri_component(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), Vec::new(), 0);
    while i < b.len() {
        if b[i] == b'%' {
            match b.get(i + 1..i + 3).filter(|h| h.iter().all(u8::is_ascii_hexdigit)) {
                Some(h) => out.push(u8::from_str_radix(std::str::from_utf8(h).unwrap_or("0"), 16).unwrap_or(0)),
                None => return s.to_string(),
            }
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

/// D5-R12: checks a span against the diff and describes it.
pub(crate) fn anchor_for(files: &[DiffFile], span: &LineSpan) -> Result<Anchor> {
    let (file, hunk) = find_hunk(files, &span.hunk)
        .ok_or_else(|| Error::bad("Those lines are not in the diff anymore, reload the page"))?;
    let valid = span.start <= span.end && (span.end as usize) < hunk.lines.len();
    let lines = if valid { span_lines(hunk, span) } else { Vec::new() };
    if lines.is_empty() {
        return Err(Error::bad("Select some lines of the diff to ask about"));
    }
    Ok(Anchor {
        hunk: Some(span.hunk.clone()),
        start: Some(span.start),
        end: Some(span.end),
        side: span.side,
        path: file.new_path.clone(),
        label: span_label(hunk, span),
        code: lines.into_iter().map(marked).collect::<Vec<_>>().join("\n"),
    })
}

/// D5-R13: a whole file of the diff, or with no path the whole change.
pub(crate) fn whole_anchor(files: &[DiffFile], path: Option<&str>) -> Result<Anchor> {
    let anchor = |path: &str, label: &str| Anchor {
        hunk: None,
        start: None,
        end: None,
        side: None,
        path: path.into(),
        label: label.into(),
        code: String::new(),
    };
    match path.filter(|p| !p.is_empty()) {
        None => Ok(anchor("", "whole change")),
        Some(path) if files.iter().any(|f| f.new_path == path) => Ok(anchor(path, "whole file")),
        Some(_) => Err(Error::bad("That file is not in the diff anymore, reload the page")),
    }
}

/// D5-R15: lines that aren't in the diff make it about the whole file; a file that isn't leaves it out.
fn place(suggestion: Suggestion, files: &[DiffFile]) -> Option<(Suggestion, Option<LineSpan>)> {
    let Suggestion::Review {
        path,
        side,
        line,
        start_line,
        body,
    } = suggestion
    else {
        return Some((suggestion, None));
    };
    let file = files.iter().find(|f| f.new_path == path || f.old_path == path)?;
    let span = line.and_then(|line| span_at(files, &path, side, line, start_line));
    // the page finds files by their new path
    let path = file.new_path.clone();
    let (line, start_line) = if span.is_some() {
        (line, start_line)
    } else {
        (None, None)
    };
    Some((
        Suggestion::Review {
            path,
            side,
            line,
            start_line,
            body,
        },
        span,
    ))
}

/// D5-R14: the placed suggestions cut out of `text`, and them.
fn cut_suggestions(text: &str, files: &[DiffFile]) -> (String, Vec<ShownSuggestion>) {
    let mut display = text.to_string();
    let mut shown = Vec::new();
    // from the last, cutting a block out leaves the earlier ones where they were
    for block in suggestion_blocks(text).into_iter().rev() {
        let Some((suggestion, span)) = place(block.suggestion, files) else {
            continue;
        };
        shown.insert(
            0,
            ShownSuggestion {
                suggestion,
                span,
                display: None,
            },
        );
        display.replace_range(block.start..block.end, "");
    }
    (display, shown)
}

/// D5-R14: the answers prepared for display, their suggestions as cards; `text` is left as it was.
pub(crate) fn render_thread(mut thread: Thread, files: &[DiffFile]) -> Thread {
    for m in &mut thread.messages {
        if m.role == Role::Assistant && !m.text.is_empty() {
            let (display, suggestions) = cut_suggestions(&m.text, files);
            m.display = Some(display);
            m.suggestions = suggestions;
        }
    }
    thread
}

/// D5-R16: render each thread and set `outdated`: a file is outdated once it's out of the diff, the whole
/// change never is.
pub fn prepare_threads(threads: Vec<Thread>, files: &[DiffFile]) -> Vec<Thread> {
    threads
        .into_iter()
        .map(|thread| {
            let anchor = &thread.anchor;
            let outdated = match lines_of(anchor) {
                Some(lines) => {
                    find_hunk(files, &lines.hunk).is_none_or(|(_, hunk)| lines.end as usize >= hunk.lines.len())
                }
                None => !anchor.path.is_empty() && !files.iter().any(|f| f.new_path == anchor.path),
            };
            Thread {
                outdated,
                ..render_thread(thread, files)
            }
        })
        .collect()
}

/// The answer text with placed suggestion blocks cut out (D5-R14): the UI fallback when `Message.display` is None.
pub fn display_text(text: &str, files: &[DiffFile]) -> String {
    cut_suggestions(text, files).0
}

#[cfg(test)]
mod tests;
