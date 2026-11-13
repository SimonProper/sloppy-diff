//! owner: D3a-WP7 — 30 §6.5 (whole.ts, getWholeFile; all of it in WP7, 04 §10 G3)

use sloppy_core::types::{DiffLine, Hunk, LineKind, WholeFile};
use sloppy_core::{Error, Result};

use crate::highlight::highlight_text;

/// The context lines before each hunk and after the last one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gaps {
    pub before: Vec<Vec<DiffLine>>,
    pub after: Vec<DiffLine>,
}

/// The lines the diff leaves out between `hunks`, from the whole new file. `None` when the file no longer
/// matches the hunks: the working tree changed since the diff was read (D3a-R54).
pub fn gaps_of(hunks: &[Hunk], file: &WholeFile) -> Option<Gaps> {
    let fits = hunks.iter().flat_map(|h| &h.lines).all(|l| {
        l.new.is_none_or(|n| {
            (n as usize)
                .checked_sub(1)
                .and_then(|i| file.text.get(i))
                .is_some_and(|t| *t == l.text)
        })
    });
    if !fits {
        return None;
    }
    // git numbers an empty side by the line before it
    let first = |start: u32, count: u32| if count > 0 { start } else { start + 1 };
    let run = |from: u32, to: u32, shift: i64| -> Vec<DiffLine> {
        let lo = (from as usize).saturating_sub(1).min(file.text.len());
        let hi = (to as usize).saturating_sub(1).clamp(lo, file.text.len());
        (lo..hi)
            .map(|i| DiffLine {
                kind: LineKind::Ctx,
                text: file.text[i].clone(),
                old: Some((i as i64 + 1 + shift) as u32),
                new: Some(i as u32 + 1),
                no_newline: false,
                tokens: file.tokens.get(i).cloned().unwrap_or_default(),
                spans: None,
                reformatted: false,
            })
            .collect()
    };
    // the next line after the hunks so far, on each side
    let (mut old, mut now) = (1u32, 1u32);
    let before = hunks
        .iter()
        .map(|h| {
            let (old_first, new_first) = (first(h.old_start, h.old_lines), first(h.new_start, h.new_lines));
            let gap = run(now, new_first, old as i64 - now as i64);
            (old, now) = (old_first + h.old_lines, new_first + h.new_lines);
            gap
        })
        .collect();
    let after = run(now, file.text.len() as u32 + 1, old as i64 - now as i64);
    Some(Gaps { before, after })
}

/// `rev == ""` is the working tree; missing: `NotFound("{path} isn't there anymore")`.
pub async fn get_whole_file(repo: &str, rev: &str, path: &str) -> Result<WholeFile> {
    let root = sloppy_git::repo_root(repo).await?;
    let text = sloppy_git::read_file_at(&root, rev, path)
        .await?
        .ok_or_else(|| Error::NotFound(format!("{path} isn't there anymore")))?;
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    if text.ends_with('\n') {
        lines.pop();
    }
    let tokens = highlight_text(path, &lines);
    Ok(WholeFile { text: lines, tokens })
}
