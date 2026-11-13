//! owner: D8-WP7 — 80 §7.6 R107: terminal widget

use rune::{Cx, El};

use super::Handler;
use crate::AppState;
use crate::ui::stub::placeholder;

/// D8-WP7's widget state (the alacritty `Term`, the `watch_terminal` handle, focus, selection…).
#[derive(Default)]
pub struct TerminalViewState {}

/// R107: the terminal `id`, fed by `watch_terminal(id)`; `on_exit` runs when it ends.
pub fn terminal_view(s: &AppState, cx: &mut Cx<AppState>, id: &str, on_exit: Handler) -> El {
    placeholder("TerminalView")
}
