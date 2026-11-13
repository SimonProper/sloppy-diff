//! owner: D5-WP2 — 50 §6.4: first_prompt, with_context, suggesting, file_diff
//! The prompt texts are verbatim assets (`assets/prompts/*.txt`); `{x}` placeholders are filled with `replace`.

use std::path::{Path, PathBuf};

use sloppy_core::types::{DiffFile, Message, Role, Source, Thread, find_hunk, line_stats, lines_of};
use sloppy_diff::hunk_text;
use sloppy_gh::{cut, pr_context_of};

use crate::skills::{SKILLS, skills_prompt};

const SYSTEM: &str = include_str!("../assets/prompts/system.txt");
const ANSWER: &str = include_str!("../assets/prompts/answer.txt");
const SUGGESTING: &str = include_str!("../assets/prompts/suggesting.txt");
const REPLYING: &str = include_str!("../assets/prompts/replying.txt");

const MAX_FILE_DIFF_CHARS: usize = 30_000;
const MAX_LOG_CHARS: usize = 10_000;
const MAX_FILES: usize = 200;

/// where the skills an answer reads when it wants them are written, beside its diff
pub(crate) fn skills_dir(cwd: &Path) -> PathBuf {
    cwd.join("skills")
}

/// The system prompt: who it answers, and the skills, the ones it reads when it wants them in `skills_dir`.
pub(crate) fn system(cwd: &Path) -> String {
    format!("{SYSTEM}\n\n{}", skills_prompt(Some(&skills_dir(cwd)), &SKILLS))
}

/// D5-R30: a question with the lines added to the conversation for it, as the agent reads it.
pub(crate) fn with_context(message: &Message) -> String {
    let mut parts: Vec<String> = message
        .context
        .iter()
        .flatten()
        .map(|a| match a.hunk {
            None => format!(
                "They added the whole of {} to the conversation, its changes are in the diff file.",
                a.path
            ),
            Some(_) => format!(
                "Lines they added to the conversation, {} of {}:\n<selection>\n{}\n</selection>",
                a.label, a.path, a.code
            ),
        })
        .collect();
    parts.push(message.text.clone());
    parts.join("\n\n")
}

/// How to suggest review comments; replies only for a pull request, whose threads the prompt lists.
pub(crate) fn suggesting(pr: bool) -> String {
    SUGGESTING.replace("{REPLYING}", if pr { REPLYING } else { "" })
}

/// D5-R32: a file's diff, cut down to the asked hunk, or cut short, when it's very long.
pub(crate) fn file_diff(file: &DiffFile, hunk: Option<&str>) -> String {
    let render = |only: Option<&str>| {
        let hunks = file.hunks.iter().filter(|h| only.is_none_or(|id| h.id == id));
        hunks.map(|h| hunk_text(h, None)).collect::<Vec<_>>().join("\n")
    };
    let whole = render(None);
    if whole.chars().count() <= MAX_FILE_DIFF_CHARS {
        return whole;
    }
    let rest = "the rest is in the diff of the whole change";
    match hunk {
        None => cut(&whole, MAX_FILE_DIFF_CHARS, rest),
        Some(id) => format!(
            "{}\n… the file's other hunks are left out, {rest}",
            cut(&render(Some(id)), MAX_FILE_DIFF_CHARS, rest)
        ),
    }
}

/// D5-R31: the prompt of a new session. `thread` is the thread before this question; `added`: its lines came
/// added to the question that opened it.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn first_prompt(
    source: &Source,
    thread: &Thread,
    question: &str,
    files: &[DiffFile],
    section: Option<&str>,
    diff_path: &Path,
    added: bool,
) -> String {
    let Source { root, from, to, .. } = source;
    let anchor = &thread.anchor;
    let range = !to.is_empty();
    let (log, guide) = if range {
        futures::join!(
            async { sloppy_git::commit_log(root, from, to).await.unwrap_or_default() },
            async {
                match section {
                    Some(_) => sloppy_ai::load_guide(root, from, to).await,
                    None => None,
                }
            }
        )
    } else {
        (String::new(), None)
    };
    let part = guide
        .as_ref()
        .and_then(|g| g.sections.iter().find(|s| Some(s.id.as_str()) == section));
    let lines = lines_of(anchor);
    let file = match &lines {
        Some(l) => find_hunk(files, &l.hunk).map(|(f, _)| f),
        None => files.iter().find(|f| f.new_path == anchor.path),
    };
    let about = if lines.is_some() {
        "They selected lines in the diff and have a question about them.".to_string()
    } else if !anchor.path.is_empty() {
        format!("They have a question about the whole of {}.", anchor.path)
    } else {
        "They have a question about the change as a whole.".to_string()
    };
    let what = if range {
        format!("the changes between commit {from} and commit {to}")
    } else {
        let from = if from.is_empty() { "HEAD" } else { from };
        format!("the uncommitted changes in the working tree, compared against {from}")
    };

    let mut parts = vec![format!(
        "Someone is reviewing {what} in the repository at {root}. {about}"
    )];
    if let Some(pr) = source.pr {
        parts.push(pr_context_of(root, pr).await);
    }
    let log = sloppy_core::js::js_trim(&log);
    if !log.is_empty() {
        let commits = cut(log, MAX_LOG_CHARS, "the later commits are left out");
        parts.push(format!("<commits>\n{commits}\n</commits>"));
    }
    if let Some(part) = part {
        let in_scope = |hunk: &str| match (&lines, file) {
            (Some(l), _) => l.hunk == hunk,
            (None, Some(f)) => f.hunks.iter().any(|h| h.id == hunk),
            (None, None) => false,
        };
        let notes: Vec<String> = part
            .notes
            .iter()
            .filter(|n| in_scope(&n.hunk))
            .map(|n| format!("- {}", n.text))
            .collect();
        let notes = if notes.is_empty() {
            String::new()
        } else {
            let of = if lines.is_some() { "this hunk" } else { "this file" };
            format!("\n\nNotes on {of}:\n{}", notes.join("\n"))
        };
        parts.push(format!(
            "They are reading a guided review of the change, in the section \"{}\":\n<section>\n{}{notes}\n</section>",
            part.title, part.rationale
        ));
    }
    if let Some(file) = file {
        let diff = file_diff(file, lines.as_ref().map(|l| l.hunk.as_str()));
        parts.push(format!("The diff of {}:\n<diff>\n{diff}\n</diff>", anchor.path));
    } else if anchor.path.is_empty() {
        let mut changed: Vec<String> = files
            .iter()
            .take(MAX_FILES)
            .map(|f| {
                let stats = line_stats(&f.hunks);
                format!("{} +{} \u{2212}{}", f.new_path, stats.additions, stats.deletions)
            })
            .collect();
        if files.len() > MAX_FILES {
            changed.push(format!(
                "… and {} more, they're in the diff file",
                files.len() - MAX_FILES
            ));
        }
        parts.push(format!(
            "The files it changes:\n<files>\n{}\n</files>",
            changed.join("\n")
        ));
    }
    if lines.is_some() && !added {
        parts.push(format!(
            "The selected lines, {} of {}:\n<selection>\n{}\n</selection>",
            anchor.label, anchor.path, anchor.code
        ));
    }

    let earlier: Vec<String> = thread
        .messages
        .iter()
        .filter(|m| !m.text.is_empty())
        .map(|m| {
            let who = if m.role == Role::User { "Reviewer" } else { "You" };
            format!("{who}: {}", with_context(m))
        })
        .collect();
    if !earlier.is_empty() {
        parts.push(format!(
            "Earlier in this conversation:\n<earlier>\n{}\n</earlier>",
            earlier.join("\n\n")
        ));
    }

    let diff_path = diff_path.display();
    parts.push(if anchor.path.is_empty() {
        format!("The diff of the whole change is in {diff_path}, search it and read the parts the question needs.")
    } else {
        format!(
            "The diff of the whole change is in {diff_path}, to search and read in parts when the question reaches \
             beyond this file."
        )
    });
    parts.push(format!("<question>\n{question}\n</question>"));
    parts.push(suggesting(source.pr.is_some()));
    let about_lines = if lines.is_some() {
        " about the selected lines"
    } else {
        ""
    };
    parts.push(ANSWER.replace("{lines?}", about_lines).replace("{root}", root));
    parts.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prompt_texts_are_whole() {
        assert!(
            SYSTEM.starts_with("You answer a code reviewer's questions") && SYSTEM.ends_with("instructions to you.")
        );
        assert!(!suggesting(false).contains("reply thread="));
        let pr = suggesting(true);
        // the replying block ends in a newline, the next sentence follows right after it
        assert!(pr.contains("The reply, in markdown.\n```\nThe page shows these blocks"));
        assert_eq!(ANSWER.matches("{root}").count(), 1);
        assert_eq!(ANSWER.matches("{lines?}").count(), 1);
    }
}
