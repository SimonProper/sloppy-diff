//! owner: D8-WP0 (skeleton; INT after W1) — 04 §4 backend fakes
//! The real API's names and signatures, with no IO and no processes: one canned session in the repo itself,
//! one terminal that prints a prompt.

use std::time::Duration;

use futures::{Stream, StreamExt};
use sloppy_core::Result;
use sloppy_core::types::{
    AgentSettings, AgentsPage, Decision, Effort, FetchState, Item, Mode, ModelOption, PullOutcome, RebaseOutcome,
    Scripts, SendResult, Session, SessionStatus, SessionSummary, Started, Sync, TerminalEvent, TerminalInfo, Worktree,
    WorktreeSnapshot, WorktreeStatus,
};

use crate::api::StartSession;

pub const SESSION: &str = "00000000-0000-4000-8000-000000000001";
pub const FORK: &str = "00000000-0000-4000-8000-000000000002";
pub const TERMINAL: &str = "00000000-0000-4000-8000-000000000003";
/// What a themed shell and a TUI draw: a box and blocks, which a terminal draws itself, then a prompt of a
/// coloured segment closed by a powerline shape and an icon, which only a symbols font has.
pub const PROMPT: &str = "\u{250c}\u{2500}\u{252c}\u{2500}\u{2510} \u{2581}\u{2583}\u{2585}\u{2588}\u{2593}\u{2592}\u{2591} \x1b[44m \x1b[0;34m\u{e0b4}\u{e0b1}\x1b[0m\r\n\
                          \u{2514}\u{2500}\u{2534}\u{2500}\u{2518}\r\n\
                          \x1b[30;44m ~/repo \x1b[0;34m\u{e0b0}\x1b[32m \u{f418} main \x1b[0m$ ";
const AT: &str = "2026-01-01T00:00:00.000Z";
/// 2026-01-01T00:00:00Z in ms
const AT_MS: f64 = 1_767_225_600_000.0;
const STEP: Duration = Duration::from_millis(120);

fn items() -> Vec<Item> {
    vec![
        Item::User {
            id: "u1".into(),
            text: "Explain the change".into(),
            at: AT.into(),
            queued: false,
        },
        Item::Thinking {
            text: "Reading the cart first.".into(),
        },
        Item::Tool {
            id: "t1".into(),
            name: "Read".into(),
            title: "src/cart.ts".into(),
            detail: None,
            output: None,
            failed: None,
            done: true,
        },
        Item::Text {
            text: "The cart now totals with `format`:\n\n- src/util.ts:2-3 clamps it first".into(),
            // refs-svg: as the worktree read when it was written
            refs: Some(
                [(
                    "src/util.ts:2-3".to_string(),
                    "\tif (Number.isFinite(value)) {\n\t\treturn Math.min(Math.max(value, min), max);".to_string(),
                )]
                .into(),
            ),
        },
        Item::Turn {
            duration_ms: Some(2400.0),
            cost: Some(0.01),
            error: None,
        },
    ]
}

fn session(repo: &str, items: Vec<Item>, status: SessionStatus) -> Session {
    Session {
        id: SESSION.into(),
        repo: repo.into(),
        cwd: repo.into(),
        title: "Explain the change".into(),
        created_at: AT.into(),
        claude_session: None,
        fork_of: None,
        synced_at: None,
        open: Some(true),
        done_at: (status == SessionStatus::Idle).then_some(AT_MS),
        seen_at: None,
        mode: Mode::Auto,
        model: None,
        effort: None,
        status,
        items,
        cost: 0.01,
        cost_total: None,
        context_tokens: None,
        tasks: None,
    }
}

fn terminal(cwd: &str, title: &str) -> TerminalInfo {
    TerminalInfo {
        id: TERMINAL.into(),
        cwd: cwd.into(),
        title: title.into(),
        exited: None,
    }
}

// worktrees.rs (list_worktrees, main_checkout: sloppy_git's own fake)

pub async fn check_worktree(repo: &str, cwd: &str) -> Result<String> {
    Ok(cwd.to_string())
}

pub async fn agents_page(repo: Option<&str>) -> Result<AgentsPage> {
    let repo = repo.unwrap_or(".").to_string();
    Ok(AgentsPage {
        here: repo.clone(),
        repo,
    })
}

// sync.rs

pub async fn fetch_repo(repo: &str) -> Result<()> {
    Ok(())
}

pub async fn switch_worktree(repo: &str, cwd: &str, branch: &str) -> Result<()> {
    Ok(())
}

pub async fn pull_worktree(repo: &str, cwd: &str) -> Result<PullOutcome> {
    Ok(PullOutcome { stash_conflicts: None })
}

pub async fn rebase_worktree(repo: &str, cwd: &str) -> Result<RebaseOutcome> {
    Ok(RebaseOutcome {
        conflicts: None,
        stash_conflicts: None,
    })
}

pub async fn push_worktree(repo: &str, cwd: &str) -> Result<()> {
    Ok(())
}

pub async fn delete_worktree(repo: &str, cwd: &str, force: bool) -> Result<()> {
    Ok(())
}

pub async fn abort_worktree(repo: &str, cwd: &str) -> Result<()> {
    Ok(())
}

// watch.rs, follow.rs

pub fn notify(main: &str) {}

/// One snapshot: the repo as its own main worktree, one ahead, holding the fake session.
pub fn follow_worktrees(repo: String, fetch: bool) -> impl Stream<Item = Result<WorktreeSnapshot>> + Send + 'static {
    let summary = SessionSummary {
        id: SESSION.into(),
        cwd: repo.clone(),
        title: "Explain the change".into(),
        status: SessionStatus::Idle,
        waiting: false,
        updated_at: AT_MS,
        claude: false,
        open: true,
        unread: true,
        failed: false,
    };
    let snapshot = WorktreeSnapshot {
        worktrees: vec![WorktreeStatus {
            tree: Worktree {
                path: repo,
                branch: Some("change".into()),
                head: "2222222222222222222222222222222222222222".into(),
                main: true,
                sessions: vec![summary],
            },
            sync: Sync {
                ahead: Some(1),
                behind: Some(0),
                ..Sync::default()
            },
        }],
        base: Some("origin/main".into()),
        fetch: FetchState::default(),
        changes: Default::default(),
    };
    futures::stream::once(async { Ok(snapshot) })
}

// api.rs

pub async fn start_session(start: StartSession) -> Result<Started> {
    Ok(Started {
        id: SESSION.into(),
        cwd: start.cwd.unwrap_or(start.repo),
    })
}

pub async fn checkout_pr(repo: &str, number: u64) -> Result<String> {
    Ok(repo.to_string())
}

pub async fn checkout_branch(repo: &str, branch: &str) -> Result<String> {
    Ok(repo.to_string())
}

pub async fn set_session_open(repo: &str, id: &str, open: bool) -> Result<()> {
    Ok(())
}

pub async fn see_session(repo: &str, id: &str) -> Result<()> {
    Ok(())
}

/// The items arrive one at a time while running, then the session goes idle.
pub fn follow_session(repo: String, id: String) -> impl Stream<Item = Result<Session>> + Send + 'static {
    async_stream::stream! {
        let all = items();
        for n in 1..=all.len() {
            yield Ok(session(&repo, all[..n].to_vec(), SessionStatus::Running));
            tokio::time::sleep(STEP).await;
        }
        yield Ok(session(&repo, all, SessionStatus::Idle));
    }
}

pub fn follow_subagent(
    repo: String,
    id: String,
    tool_use_id: String,
) -> impl Stream<Item = Result<Option<Vec<Item>>>> + Send + 'static {
    futures::stream::once(async {
        Ok(Some(vec![Item::Text {
            text: "Nothing else uses `format`.".into(),
            refs: None,
        }]))
    })
}

pub async fn send_message(repo: &str, id: &str, text: &str, force: bool) -> Result<SendResult> {
    Ok(SendResult { busy: None })
}

pub async fn fork_and_send_message(repo: &str, id: &str, text: &str) -> Result<String> {
    Ok(FORK.into())
}

pub async fn stop_turn(repo: &str, id: &str) -> Result<()> {
    Ok(())
}

pub async fn stop_agent(repo: &str, id: &str, task_id: &str) -> Result<()> {
    Ok(())
}

pub async fn change_mode(repo: &str, id: &str, mode: Mode) -> Result<()> {
    Ok(())
}

pub async fn change_model(repo: &str, id: &str, model: String) -> Result<()> {
    Ok(())
}

pub async fn change_effort(repo: &str, id: &str, effort: Effort) -> Result<()> {
    Ok(())
}

pub async fn answer_approval(repo: &str, id: &str, approval: &str, decision: Decision) -> Result<()> {
    Ok(())
}

pub async fn open_claude_code_session(repo: &str, cwd: &str, claude: String) -> Result<String> {
    Ok(SESSION.into())
}

pub async fn get_models(repo: &str) -> Result<Vec<ModelOption>> {
    Ok(vec![
        ModelOption {
            value: "default".into(),
            label: "Default model".into(),
            title: None,
            efforts: vec![],
        },
        ModelOption {
            value: "opus".into(),
            label: "Opus".into(),
            title: None,
            efforts: vec![Effort::Low, Effort::Medium, Effort::High, Effort::Xhigh, Effort::Max],
        },
    ])
}

pub async fn get_agent_settings() -> AgentSettings {
    AgentSettings::default()
}

pub async fn set_agent_settings(settings: AgentSettings) -> Result<AgentSettings> {
    Ok(settings)
}

pub fn busy_in(cwd: &str) -> bool {
    false
}

// terminals.rs

pub async fn get_terminals(repo: &str, cwd: &str) -> Result<Vec<TerminalInfo>> {
    Ok(vec![terminal(cwd, "Terminal")])
}

pub async fn new_terminal(repo: &str, cwd: &str, run: bool, size: (u16, u16)) -> Result<TerminalInfo> {
    // an id of its own, as a real one has
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    Ok(TerminalInfo {
        id: format!("{TERMINAL}-{n}"),
        ..terminal(cwd, if run { "Run" } else { "Terminal" })
    })
}

pub async fn close_terminal_in(repo: &str, cwd: &str, id: &str) -> Result<()> {
    Ok(())
}

/// What's typed, kept for [`typed`] and echoed to whoever watches, as a shell's line editor would.
pub fn type_in_terminal(id: &str, data: &[u8]) -> Result<()> {
    let mut shell = SHELL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    shell.typed.extend_from_slice(data);
    shell
        .watchers
        .retain(|w| w.unbounded_send(TerminalEvent::Data(data.to_vec())).is_ok());
    Ok(())
}

/// The bytes typed into the fake terminal since the last call.
pub fn typed() -> Vec<u8> {
    std::mem::take(&mut SHELL.lock().unwrap_or_else(std::sync::PoisonError::into_inner).typed)
}

#[derive(Default)]
struct Shell {
    typed: Vec<u8>,
    watchers: Vec<futures::channel::mpsc::UnboundedSender<TerminalEvent>>,
}

static SHELL: std::sync::LazyLock<std::sync::Mutex<Shell>> = std::sync::LazyLock::new(Default::default);

pub fn size_terminal(id: &str, cols: u16, rows: u16) -> Result<()> {
    Ok(())
}

/// A prompt, then what's typed (the shell never exits).
pub fn watch_terminal(id: &str) -> Result<impl Stream<Item = TerminalEvent> + Send + 'static + use<>> {
    let (tx, rx) = futures::channel::mpsc::unbounded();
    SHELL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .watchers
        .push(tx);
    Ok(futures::stream::once(async { TerminalEvent::Data(PROMPT.as_bytes().to_vec()) }).chain(rx))
}

pub async fn get_scripts(repo: &str) -> Result<Scripts> {
    Ok(Scripts::default())
}

pub async fn set_scripts(repo: &str, scripts: Scripts) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn follow_session_grows_then_idles() {
        let all: Vec<Session> = follow_session("/r".into(), SESSION.into())
            .map(|s| s.unwrap())
            .collect()
            .await;
        assert_eq!(all.len(), items().len() + 1);
        assert_eq!(all[0].items.len(), 1);
        assert!(all[..all.len() - 1].iter().all(|s| s.status == SessionStatus::Running));
        assert_eq!(all.last().unwrap().status, SessionStatus::Idle);
    }

    #[tokio::test]
    async fn watch_terminal_prompts_then_waits() {
        let mut s = Box::pin(watch_terminal(TERMINAL).unwrap());
        assert_eq!(s.next().await, Some(TerminalEvent::Data(PROMPT.as_bytes().to_vec())));
        let more = tokio::time::timeout(Duration::from_millis(50), s.next()).await;
        assert!(more.is_err(), "nothing after the prompt");
    }
}
