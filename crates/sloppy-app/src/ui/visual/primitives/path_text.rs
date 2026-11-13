//! A file or repo path on one line (user, 2026-11-13): cut from the start with "…" ("…/config/air/handler.ts") so
//! the file name always shows, never cut at the end; the whole path in a tooltip while it's cut. Rune fits the cut
//! with the real text width (`truncate_head`). The caller adds `.font(..)` and `.color(..)` (the name's colour).

use rune::{Color, El, Span, rich, text};
use sloppy_diff::path::split_path;

/// `path` in one colour.
pub fn path_text(path: &str) -> El {
    text(path).truncate_head().help_when_truncated(path)
}

/// `path` with its directory in `dir` and its file name at `weight`.
pub fn path_text_split(path: &str, dir: Color, weight: f32) -> El {
    let cut = split_path(path).0.len();
    let spans = vec![Span::new(0, cut).color(dir), Span::new(cut, path.len()).weight(weight)];
    rich(path, spans).truncate_head().help_when_truncated(path)
}
