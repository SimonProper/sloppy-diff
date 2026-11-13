//! owner: D8-WP9 — 80 §7.6 R106: TerminalPanel

use rune::{Cx, El};

use super::Handler;
use crate::AppState;
use crate::ui::stub::placeholder;

/// R106: the worktree's terminals; `on_close` hides the panel after its last terminal closes.
pub fn terminal_panel(s: &AppState, cx: &mut Cx<AppState>, repo: &str, cwd: &str, on_close: Handler) -> El {
    placeholder("TerminalPanel")
}
