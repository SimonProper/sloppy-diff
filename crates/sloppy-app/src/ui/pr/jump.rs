//! owner: D7-WP8 — 70 R59a: jump_to_thread

use rune::Tx;
use sloppy_core::types::{DiffFile, Hunk, ReviewThread, span_at};

use super::comments::pr_of;
use super::review_card::open_card;
use crate::AppState;
use crate::ui::chats::reveal;

/// D7-R59a: reveal the thread's lines and open its card, else scroll to its file. D1 calls it in the files view.
pub fn jump_to_thread(s: &mut AppState, tx: &mut Tx, thread: &ReviewThread, files: &[DiffFile]) {
    let span = match thread.line {
        Some(line) if !thread.is_outdated => span_at(files, &thread.path, thread.side, line, thread.start_line),
        _ => None,
    };
    if let Some(span) = span {
        let b = s.shell.bridge().clone();
        reveal(s, &b, tx, &span);
    }
    // the card of the mark whose bubble holds it, as if that bubble was pressed
    let all = pr_of(s).map(|p| p.threads.clone()).unwrap_or_default();
    let page = s.diff.page.iter().find(|p| {
        let f = p.file();
        f.new_path == thread.path || f.old_path == thread.path
    });
    let bubble = page.and_then(|p| {
        let hunks: Vec<Hunk> = p.shown().into_iter().cloned().collect();
        let placed = sloppy_gh::place_threads(p.file(), &hunks, &all, p.layout);
        placed
            .marks
            .into_values()
            .find(|m| m.threads.iter().any(|t| t.id == thread.id))
    });
    match bubble {
        Some(mark) => open_card(s, &mark.threads),
        None => s.diff.scroll_to_file(tx, &thread.path),
    }
}
