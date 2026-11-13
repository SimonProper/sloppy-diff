//! owner: D8-WP1 — 80 §6.1 R1–R11: Claude Code CLI control protocol
//! `process::ClaudeProcess` is the client (D8-WP5's `Live.process`); `argv::Kind` says what it runs.

pub(crate) mod argv;
pub(crate) mod control;
pub(crate) mod process;
