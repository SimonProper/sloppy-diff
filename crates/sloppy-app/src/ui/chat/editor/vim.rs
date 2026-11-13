//! owner: D5-WP10 — 50 §6.11 R130–R138: vim
//! Skeleton (D5-WP0): the per-field vim state `EditorState` holds.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Insert,
    Normal,
    Visual,
    Line,
}

/// `{on, mode, anchor}`, per field. `set_vim(on)` = `{on, mode: Insert}`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Vim {
    pub on: bool,
    pub mode: Mode,
    /// the visual-mode anchor
    pub anchor: usize,
}
