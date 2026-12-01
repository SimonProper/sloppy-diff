//! owner: P0 (frozen wiring; D8-WP0 adds the API switch in W1, INT after) — 80 §2
//! Claude Code sessions (stream-json control protocol), worktrees, sync, watchers, PTY terminals.
//! The §3 API calls the real fns, or `fake` while fixtures are on (04 §2.5, §4, gaps/INT-fixtures.md).
//! The pure helpers (`steps`, `branch`, `fuzzy`) are never faked.

mod api;
pub mod branch;
mod claude;
mod describe;
pub mod factory;
mod follow;
pub mod fuzzy;
mod refs;
mod sessions;
mod settings;
pub mod steps;
mod sync;
mod terminals;
mod transcript;
mod watch;
mod worktrees;

pub mod fake;

use futures::Stream;
use sloppy_core::Result;
use sloppy_core::types::{
    AgentSettings, AgentsPage, Decision, Effort, Item, Mode, ModelOption, PullOutcome, RebaseOutcome, Scripts,
    SendResult, Session, SlashCommand, Started, TerminalEvent, TerminalInfo, WorktreeSnapshot,
};

pub use crate::api::StartSession;
/// `sloppy_git`'s (04 §10 G1), switched by its own fixtures.
pub use crate::worktrees::{list_worktrees, main_checkout};

sloppy_core::io_fns! { api, fake;
    pub async fn answer_approval(repo: &str, id: &str, approval: &str, decision: Decision) -> Result<()>;
    pub fn busy_in(cwd: &str) -> bool;
    pub async fn change_effort(repo: &str, id: &str, effort: Effort) -> Result<()>;
    pub async fn change_mode(repo: &str, id: &str, mode: Mode) -> Result<()>;
    pub async fn change_model(repo: &str, id: &str, model: String) -> Result<()>;
    pub async fn checkout_branch(repo: &str, branch: &str) -> Result<String>;
    pub async fn checkout_pr(repo: &str, number: u64) -> Result<String>;
    pub stream fn follow_session(repo: String, id: String) -> impl Stream<Item = Result<Session>> + Send + 'static;
    pub stream fn follow_subagent(repo: String, id: String, tool_use_id: String)
        -> impl Stream<Item = Result<Option<Vec<Item>>>> + Send + 'static;
    pub async fn fork_and_send_message(repo: &str, id: &str, text: &str, images: &[String]) -> Result<String>;
    pub async fn get_agent_settings() -> AgentSettings;
    pub async fn get_commands(repo: &str) -> Result<Vec<SlashCommand>>;
    pub async fn get_models(repo: &str) -> Result<Vec<ModelOption>>;
    pub async fn open_claude_code_session(repo: &str, cwd: &str, claude: String) -> Result<String>;
    pub async fn see_session(repo: &str, id: &str) -> Result<()>;
    pub async fn send_message(repo: &str, id: &str, text: &str, images: &[String], force: bool) -> Result<SendResult>;
    pub async fn set_agent_settings(settings: AgentSettings) -> Result<AgentSettings>;
    pub async fn set_session_open(repo: &str, id: &str, open: bool) -> Result<()>;
    pub async fn start_session(start: StartSession) -> Result<Started>;
    pub async fn stop_agent(repo: &str, id: &str, task_id: &str) -> Result<()>;
    pub async fn stop_turn(repo: &str, id: &str) -> Result<()>;
}

sloppy_core::io_fns! { factory, fake;
    pub async fn approve_flow(repo: &str, id: &str) -> Result<()>;
    pub stream fn follow_flows(repo: String) -> impl Stream<Item = Result<Vec<factory::Flow>>> + Send + 'static;
    pub async fn forget_flow(repo: &str, id: &str) -> Result<()>;
    pub async fn resume_flow(repo: &str, id: &str) -> Result<()>;
    pub async fn start_flow(repo: &str, text: &str, base: &str) -> Result<String>;
}

sloppy_core::io_fns! { follow, fake;
    pub stream fn follow_worktrees(repo: String, fetch: bool) -> impl Stream<Item = Result<WorktreeSnapshot>> + Send + 'static;
}

sloppy_core::io_fns! { sync, fake;
    pub async fn abort_worktree(repo: &str, cwd: &str) -> Result<()>;
    pub async fn delete_worktree(repo: &str, cwd: &str, force: bool) -> Result<()>;
    pub async fn fetch_repo(repo: &str) -> Result<()>;
    pub async fn pull_worktree(repo: &str, cwd: &str) -> Result<PullOutcome>;
    pub async fn push_worktree(repo: &str, cwd: &str) -> Result<()>;
    pub async fn rebase_worktree(repo: &str, cwd: &str) -> Result<RebaseOutcome>;
    pub async fn switch_worktree(repo: &str, cwd: &str, branch: &str) -> Result<()>;
}

sloppy_core::io_fns! { terminals, fake;
    pub async fn close_terminal_in(repo: &str, cwd: &str, id: &str) -> Result<()>;
    pub async fn get_scripts(repo: &str) -> Result<Scripts>;
    pub async fn get_terminals(repo: &str, cwd: &str) -> Result<Vec<TerminalInfo>>;
    pub async fn new_terminal(repo: &str, cwd: &str, run: bool, size: (u16, u16)) -> Result<TerminalInfo>;
    pub async fn set_scripts(repo: &str, scripts: Scripts) -> Result<()>;
    pub fn size_terminal(id: &str, cols: u16, rows: u16) -> Result<()>;
    pub fn type_in_terminal(id: &str, data: &[u8]) -> Result<()>;
    pub try_stream fn watch_terminal(id: &str) -> Result<impl Stream<Item = TerminalEvent> + Send + 'static + use<>>;
}

sloppy_core::io_fns! { watch, fake;
    pub fn notify(main: &str);
}

sloppy_core::io_fns! { worktrees, fake;
    pub async fn agents_page(repo: Option<&str>) -> Result<AgentsPage>;
    pub async fn check_worktree(repo: &str, cwd: &str) -> Result<String>;
}
