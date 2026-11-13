# 80 — D8 Agents tab: Claude Code sessions, worktrees, sync, terminals, palette

Crate `sloppy-agents`, UI in `crates/sloppy-app/src/ui/agents/`. The source of truth is the `guided-diff` working tree, and this spec follows it. Shared types are referenced by their TS names and are defined in `02-contracts.md`.

---

## 1. Scope

The Agents page runs the user's own `claude` CLI as long-lived interactive sessions, one per chat, in git worktrees of the open repo. It covers:

- approvals, mode/model/effort switching, queued messages, subagent tracking, forking, and importing terminal sessions;
- the worktree sidebar: ahead/behind/dirty, fetch every minute, pull, rebase, push, abort and delete;
- live file watching;
- embedded PTY terminals with setup and run scripts;
- a ⌘K fuzzy session finder, using an exact fzf port.

The Node app drove the CLI through `@anthropic-ai/claude-agent-sdk` 0.3.318. **The Rust port has no SDK.** It speaks the CLI's stream-json control protocol directly (§6.1) and reads transcripts itself (§6.2).

Owned files. ✅ means read in full.

| File | Lines | |
|---|---|---|
| `src/lib/server/agents.ts` | 1335 | ✅ |
| `src/lib/server/agents.test.ts` | 412 | ✅ |
| `src/lib/server/sync.ts` | 276 | ✅ |
| `src/lib/server/watch.ts` | 92 | ✅ |
| `src/lib/server/watch.test.ts` | 61 | ✅ |
| `src/lib/server/terminals.ts` | 123 | ✅ |
| `src/lib/server/terminals.test.ts` | 38 | ✅ |
| `src/lib/agents/types.ts` | 232 | ✅ (types → contracts; `nextMode`, `cyclesMode`, `checkEffort`, `checkModel` behaviour here) |
| `src/lib/agents/agents.remote.ts` | 401 | ✅ |
| `src/lib/agents/terminals.remote.ts` | 72 | ✅ |
| `src/lib/agents/steps.ts` | 58 | ✅ |
| `src/lib/agents/steps.test.ts` | 54 | ✅ |
| `src/lib/agents/drafts.svelte.ts` | 5 | ✅ |
| `src/lib/agents/branch.ts` | 13 | ✅ |
| `src/lib/fuzzy.ts` | 535 | ✅ |
| `src/lib/fuzzy.test.ts` | 415 | ✅ |
| `src/routes/agents/+page.server.ts` | 16 | ✅ |
| `src/routes/agents/+page.svelte` | 989 | ✅ |
| `src/routes/agents/terminal/+server.ts` | 28 | ✅ |
| `src/lib/components/agents/SessionView.svelte` | 653 | ✅ |
| `src/lib/components/agents/Subagent.svelte` | 48 | ✅ |
| `src/lib/components/agents/AgentPickers.svelte` | 68 | ✅ |
| `src/lib/components/agents/CommandPalette.svelte` | 185 | ✅ |
| `src/lib/components/agents/TerminalPanel.svelte` | 126 | ✅ |
| `src/lib/components/agents/XTerm.svelte` | 89 | ✅ |
| `src/lib/components/agents/Band.svelte` | 18 | ✅ |

Also read, for the wire protocol: `node_modules/@anthropic-ai/claude-agent-sdk` 0.3.318 (`sdk.mjs`: `ProcessTransport` (minified `Mx`), `Query` (`Ky`), `query()` (`l5e`), and the session-file helpers `getSessionInfo`/`listSessions`/`forkSession`; plus `sdk.d.ts`). Real transcripts under `~/.claude/projects/` were inspected to confirm the layout.

Read for context but not owned: `lib/agents/places.ts` (`signal`, `linkedPr`, `LAST_SESSION_KEY`, all D1), `components/chat/*` (D5), `markdown.ts` `firstLine` (D5), `guides.ts` `repoDir` (D4), `gh.ts` `checkoutPullRequest`/`checkPrNumber` (D7) and `git.ts` `git()` (D3a).

---

## 2. Crates and modules

```
crates/sloppy-agents/src/
  lib.rs            pub API (§3), one `Agents` service value owned by the app
  claude/argv.rs    argv + env for the CLI, wrapper substitution          (WP1)
  claude/process.rs spawn, NDJSON reader/writer, close escalation          (WP1)
  claude/control.rs control_request/response correlation, can_use_tool    (WP1)
  transcript.rs     slug, file lookup, stitch, from_transcript, info/list  (WP2)
  describe.rs       describe(), cut(), result_text()                       (WP2)
  sessions.rs       Live store, send/start/pump/approve/tasks/idle/fork    (WP5)
  settings.rs       AgentSettings load/save                                (WP5)
  worktrees.rs      add/remove/check_worktree/branch_for (WP3); `pub use sloppy_git::{list_worktrees, main_checkout}`
                    (code in sloppy-git/src/worktrees.rs, still WP3; breaks the gh↔agents cycle, 04 §10 G1)
  sync.rs           status, sync_of, fetch scheduling, pull/rebase/push/abort (WP3)
  branch.rs         slug_of                                                (WP3)
  watch.rs          notify/listen bus, Watchers (notify crate)             (WP4)
  follow.rs         follow_worktrees snapshot stream, auto pull            (WP4)
  terminals.rs      PTY shells, replay buffer, scripts                     (WP6)
  steps.rs          fold_steps, summarize                                  (WP10)
  fuzzy.rs          fzf port                                               (WP8)
crates/sloppy-app/src/ui/agents/
  page.rs           the /agents page: header, sidebar, rail, main column, toast (WP9)
  sidebar.rs        worktree list, sync buttons, conflict box               (WP9)
  composer.rs       new-session composer                                    (WP9)
  settings.rs       settings form                                           (WP9)
  palette.rs        ⌘K CommandPalette                                       (WP9)
  terminal_panel.rs TerminalPanel                                           (WP9)
  terminal_view.rs  terminal widget (alacritty_terminal grid)               (WP7)
  session_view.rs   SessionView                                             (WP10)
  subagent.rs       Subagent                                                (WP10)
  pickers.rs        AgentPickers                                            (WP10)
  band.rs           Band                                                    (WP10)
```

Dependencies:
- `tokio` (process, io-util, sync, time, fs), `serde`, `serde_json` and `uuid` (v4);
- `notify` for file events;
- `portable-pty` for the PTYs;
- `alacritty_terminal` in `sloppy-app`, which brings in `vte`;
- `rand` (the version `sloppy-core` already uses), only for control request ids; no `fastrand` (integrator, I7).

---

## 3. Provided interface

All calls are async on the backend tokio runtime and return `Result<T, Error>` (the contracts `Error` carries a user-facing message). "Live" functions return a `Stream`. The UI keeps only the latest item, except `watch_terminal`, where every item matters. `repo` is any path inside the repo, and every function resolves it with `main_checkout` first, as the TS did.

### 3.1 Worktrees and sync (old `agents.remote.ts`)

| TS | Rust |
|---|---|
| `followWorktrees live({repo, fetch})` | `fn follow_worktrees(repo: String, fetch: bool) -> impl Stream<Item = Result<WorktreeSnapshot>>`. `WorktreeSnapshot { worktrees: Vec<WorktreeStatus>, base: Option<String>, fetch: FetchState }` (contract gap, see §12) |
| `fetchRepo c(repo)` | `async fn fetch_repo(repo: &str) -> Result<()>` |
| `pullWorktree c({repo,cwd})` | `async fn pull_worktree(repo, cwd) -> Result<PullOutcome>`, with `PullOutcome { stash_conflicts: Option<Vec<String>> }` |
| `rebaseWorktree` | `async fn rebase_worktree(repo, cwd) -> Result<RebaseOutcome>`, with `RebaseOutcome { conflicts: Option<Vec<String>>, stash_conflicts: Option<Vec<String>> }` |
| `pushWorktree` | `async fn push_worktree(repo, cwd) -> Result<()>` |
| `deleteWorktree ({repo,cwd,force})` | `async fn delete_worktree(repo, cwd, force: bool) -> Result<()>` |
| `abortWorktree` | `async fn abort_worktree(repo, cwd) -> Result<()>` |
| `checkoutPr c({repo,number})` | `async fn checkout_pr(repo, number: u64) -> Result<String /*path*/>`, consumed by D1 `+page` |
| (server) `mainCheckout` | `async fn main_checkout(repo: &str) -> Result<String>`, consumed by D1, D7 |
| (server) `checkWorktree` | `async fn check_worktree(repo: &str, cwd: &str) -> Result<String>` |
| (server) `busyIn` | `fn busy_in(cwd: &str) -> bool` |
| (server) `notify` | `fn notify(main: &str)`. The UI calls it when the window regains focus (§6.7, R71) |

### 3.2 Sessions

| TS | Rust |
|---|---|
| `startSession c({repo,cwd?,text,mode,model,effort,base?})` | `async fn start_session(StartSession { repo, cwd: Option<String>, text, mode: Mode, model: String, effort: Effort, base: Option<String> }) -> Result<Started { id, cwd }>` |
| `setSessionOpen ({repo,id,open})` | `async fn set_session_open(repo, id, open: bool) -> Result<()>` |
| `seeSession ({repo,id})` | `async fn see_session(repo, id) -> Result<()>` |
| `followSession live({repo,id})` | `fn follow_session(repo, id) -> impl Stream<Item = Result<Session>>` |
| `followSubagent live({repo,id,toolUseId})` | `fn follow_subagent(repo, id, tool_use_id) -> impl Stream<Item = Result<Option<Vec<Item>>>>`. Before the first item the UI shows "Reading…" |
| `sendMessage c({repo,id,text,force?})` | `async fn send_message(repo, id, text, force: bool) -> Result<SendResult { busy: Option<u64 /*ms*/> }>` |
| `forkAndSendMessage c({repo,id,text})` | `async fn fork_and_send_message(repo, id, text) -> Result<String /*fork id*/>` |
| `stopTurn ({repo,id})` | `async fn stop_turn(repo, id) -> Result<()>` |
| `stopAgent ({repo,id,taskId})` | `async fn stop_agent(repo, id, task_id) -> Result<()>` |
| `changeMode / changeModel / changeEffort` | `async fn change_mode(repo,id,Mode)`, `change_model(repo,id,String)`, `change_effort(repo,id,Effort)` |
| `answerApproval ({repo,id,approval,decision})` | `async fn answer_approval(repo, id, approval, decision: Decision /*Allow|Always|Deny*/) -> Result<()>` |
| `openClaudeCodeSession ({repo,cwd,claude})` | `async fn open_claude_code_session(repo, cwd, claude: String) -> Result<String /*app id*/>` |
| `getModels q(repo)` | `async fn get_models(repo) -> Result<Vec<ModelOption>>`. Cached for the process lifetime and dropped on failure |
| `getAgentSettings q()` / `setAgentSettings c(s)` | `async fn get_agent_settings() -> AgentSettings` / `async fn set_agent_settings(AgentSettings) -> Result<AgentSettings>` |

### 3.3 Terminals (old `terminals.remote.ts` + SSE endpoint)

| TS | Rust |
|---|---|
| `getTerminals q({repo,cwd})` | `async fn get_terminals(repo, cwd) -> Result<Vec<TerminalInfo>>` |
| `newTerminal c({repo,cwd,run?})` | `async fn new_terminal(repo, cwd, run: bool) -> Result<TerminalInfo>` |
| `closeTerminalIn c({repo,cwd,id})` | `async fn close_terminal_in(repo, cwd, id) -> Result<()>` |
| `typeInTerminal c({id,data})` | `fn type_in_terminal(id, data: &[u8]) -> Result<()>`. It is synchronous, so typed order is kept |
| `sizeTerminal c({id,cols,rows})` | `fn size_terminal(id, cols: u16, rows: u16) -> Result<()>` |
| `GET /agents/terminal?id=` SSE | `fn watch_terminal(id) -> Result<impl Stream<Item = TerminalEvent>>`. The first item is `Data(replay)`, then live data, and `Exit(code)` ends the stream. Fails with "That terminal is closed" |
| `getScripts q(repo)` / `setScripts c({repo,setup,run})` | `async fn get_scripts(repo) -> Result<Scripts>` / `async fn set_scripts(repo, Scripts) -> Result<()>` |

### 3.4 Pure helpers (used by UI, D1, D5)

- `steps::fold_steps(&[Item]) -> Vec<Shown>` and `steps::summarize(&[Step]) -> String` (§6.9).
- `branch::slug_of(&str) -> String`.
- `Mode::next(self) -> Mode`, which is `nextMode`. `check_mode`, `check_model` and `check_effort` sit beside the types and implement the contracts' validation (§6.10).
- `fuzzy::fzf(query) -> impl Fn(&str) -> Option<FzfHit { score: i32, positions: Vec<usize> }>`.

### 3.5 UI components

These are used by D1 (`+page` docked panel) and D5 (`AskLens`, `Conversation`).

- **`session_view(SessionViewProps)`**:
  - `repo`, `id`, `branch: String`, `review: String` (href);
  - `on_fork(id)`;
  - `docked: bool`;
  - `attached: Option<El>` (shown above the field);
  - `attach: Option<fn(&str) -> String>`;
  - `on_jump(Anchor)`.

  Docked, it scrolls by itself, ⌘. works only inside it, and it has no Band.
- **`agent_pickers(PickersProps)`**: `repo`, `mode: Option<Mode>`, `model`, `effort`, `on_mode`, `on_model`, `on_effort`, `shortcut: bool`, and `provider: AgentProvider` (default `claude`; `codex` replaces the model and effort pickers with a name pill).
- **`band(children)`**.
- `drafts` (memory-only `HashMap<session id, String>` in app state) and `LAST_SESSION_KEY` usage.

---

## 4. Consumed interface

| From | What |
|---|---|
| C `02-contracts.md` | all shared types: `Mode`/`MODES`, `Effort`/`EFFORTS`, `Item`, `Session`, `Task`, `SessionSummary`, `Worktree`, `Sync`, `Operation`, `WorktreeStatus`, `FetchState`, `AgentSettings`, `ModelOption`, `TerminalInfo`, `TerminalEvent`, `Scripts`; `Error`; `Prefs`; env (`CLAUDE_BIN`, `WORKTREES_DIR`, `CLAUDE_CONFIG_DIR`, `SHELL`, `REPO`); logging (`log(scope, message)`, `logged`, C-R8); process spawn helpers (`process::Cmd`, §11); `paths::repo_dir(root)` (C §8.1; S2 UTF-16 slug: every UTF-16 unit outside `[a-zA-Z0-9]` → `-`); `repo_name` |
| D3a `30-diff-engine.md` | `git(cwd, args)` (logged, plain env, no timeout, 256 MiB buffer) and `repo_root` |
| D5 `50-ask.md` | `first_line(markdown)`; `ask_field(lens, AskFieldOpts{bare, placeholder, hints, action, busy, autofocus, on_send, on_stop, on_tab /*the "unhandled ⇧⇥" hook, see R95*/, ..})`; `chat::{composer, steps, step, turn_meta, user_message, working, worked_for}`, `ask::stream_text(StreamText{text, streaming, fresh, ..})`, `chat::markdown(md, MarkdownOpts)`, `split_picked` (ask/span) |
| D7 `70-pr.md` | `check_pr_number(n)`, `checkout_pull_request(cwd, n)` (= `gh pr checkout <n>` in `cwd`), `get_pull_requests(repo)` (for `linked_pr`) |
| D1 `10-shell.md` | `worktree_strip(s, main, &Place::Tree { path: cwd }, fetch: true)`, `sidebar_layout`, `resize_handle` + `stored_size(key)`, `modes(own_pr)`, `HEADER = 92`, `places::{signal, linked_pr, in_tab_order, LAST_SESSION_KEY}`, navigation to the diff page (`Shell::navigate`), `ShellEvent::FocusGained` (from the root's `on_window_focus`, contracts §4.3) for R72, `typing()` guard (not used here, see R92) |
| D3b `31-diff-viewer.md` | `page_column(avail, left, right, cap) -> (margin_left, width)` (the old `page-column` utility) |
| D2 `20-visual.md` | `button(Look{variant: Outline (the default) \| Solid \| Danger, size: Xs\|Sm\|Md\|Lg, pressed, ..})`, `segmented`, `pill_select`, the `Working` row's `rain_orb`, tokens (`canvas`, `surface`, `subtle`, `line`, `fg`, `muted`, `faint`, `sidebar`, `accent`, `add`, `del`, `mod`), `Theme::shadow(Float \| Strip)`, `Theme::radius(..)` (`--radius` = 10 px), mono stack |

---

## 5. Local data models

```rust
/// One session in memory: from the first time it is looked at or started. (TS `Live`.)
struct Live {
    session: Session,
    process: Option<ClaudeProcess>,        // TS query + inbox
    approvals: HashMap<String, oneshot::Sender<Decision>>,
    changed: watch::Sender<u64>,           // TS listeners: bumped by changed()
    spent: f64,                            // the process's running total so far
    elsewhere_at: Option<i64>,             // ms: a terminal's Claude Code last wrote
    restart: bool,                         // settings changed mid-turn: stop when the turn ends
    idle: Option<JoinHandle<()>>,          // idle-out or queued-turn watchdog timer
    pending: HashSet<String>,              // user item ids sent and not taken up yet
    heard_at: Option<i64>,                 // ms: last line from the process
    shown: Option<String>,                 // sidebar fingerprint, see changed()
    fork_of: Option<String>,               // NEW, see R33: resume this Claude session with --fork-session
}
// Decision { Allow, Always, Deny } is the shared contracts type (02 §3.10), not redefined here.
struct ClaudeSessionInfo { session_id, summary, last_modified: i64, file_size: u64,
    custom_title: Option<String>, first_prompt: Option<String>, git_branch: Option<String>,
    cwd: Option<String>, tag: Option<String>, created_at: Option<i64> }
/// A transcript row reduced to what stitch keeps (TS SessionMessage).
struct TranscriptMessage { kind: User|Assistant|System, uuid, session_id, message: serde_json::Value, parent_tool_use_id: Option<String> }
enum Shown { Item(Item), Steps(Vec<Step>) }   // Step = Item::Tool | Item::Thinking
struct Fetching { at: Option<i64>, error: Option<String>, running: Option<Shared<…>>, next: i64, failures: u32 }
struct LiveTerminal { info: TerminalInfo, pty: Box<dyn MasterPty>, writer, child, out: Vec<u8> /*≤1_000_000*/, watchers: Vec<mpsc::UnboundedSender<TerminalEvent>> }
```

These are process-wide singletons inside `Agents`:
- `sessions: Mutex<HashMap<id, Arc<tokio::Mutex<Live>>>>`
- `loading`/`openings` dedupe maps
- `mains: HashMap<repo, main>`
- `fetches: HashMap<main, Fetching>`
- `stashed: HashSet<path>`
- `listeners: HashMap<main, watch::Sender<u64>>`
- `terminals: IndexMap<id, LiveTerminal>` (insertion order = oldest first)
- `models: OnceCell` that resets on error.

The TS kept these on `globalThis` to survive a dev reload. That concern does not exist here.

---

## 6. Behaviour

### 6.1 The Claude Code CLI control protocol (replaces the SDK)

**D8-R1 Executable and wrapper.**
- `bin = env CLAUDE_BIN or "claude"`.
- `wrapper_args(settings.wrapper, worktree = cwd, repo = main)`:
  - Split into words by the regex `"[^"]*"|'[^']*'|\S+`.
  - Strip one pair of surrounding matching quotes from each word.
  - Replace every `{worktree}` and `{repo}`.
  - A blank wrapper gives no words.
- Spawn `argv = [...wrapper, bin, ...cli_args]`. The program is `argv[0]` and the rest are arguments. Pass `cwd` and `env` (R2), with stdin, stdout and stderr piped.
- Log `agent`: `starting <argv[0..=wrapper.len()] joined by ' '> in <cwd>`. That is the wrapper words plus `bin`, without the CLI args.
- Log every stderr chunk (trimmed) under `agent`. Also keep the last 2048 characters of stderr as `stderr_tail`.

**D8-R2 Environment.** Start from the app process env, then:
- set `CLAUDE_AGENT_SDK_CLIENT_APP=sloppy-diff`;
- set `CLAUDE_CODE_ENTRYPOINT=sdk-ts` if it is unset (this marks the run as programmatic, so `/resume` and our own session list skip it, R26);
- set `CLAUDE_AGENT_SDK_VERSION=0.3.318` if unset;
- set `CLAUDE_CODE_SDK_READS_SESSION_STATE=1` unless any case-variant is set;
- remove `NODE_OPTIONS`;
- remove `DEBUG`, unless `DEBUG_CLAUDE_AGENT_SDK` is truthy, in which case set `DEBUG=1`.

**D8-R3 CLI args.** The order follows the SDK. `--x=v` is one argv element.

For a **session** process:
```
--output-format stream-json --verbose --input-format stream-json
[--effort=<effort>]            when session.effort is set and != "default"
[--model=<model>]              when session.model is set and != "default"
--permission-prompt-tool=stdio
[--resume=<claudeSession>]     when the session has one (or fork_of, R33)
--disallowedTools=AskUserQuestion
--setting-sources=user,project,local
--permission-mode=<session.mode>
--allow-dangerously-skip-permissions
--include-partial-messages
[--fork-session]               fork only (R33)
[--settings <json>]            two elements, when settings.sandbox:
                               {"sandbox":{"enabled":true,"autoAllowBashIfSandboxed":true,"failIfUnavailable":true}}
```

For the **models probe** (R30), run in the main checkout:
```
--output-format stream-json --verbose --input-format stream-json
--setting-sources=user,project,local
[--settings <same sandbox json>]
```
The SDK sends no `--debug-file` when a custom spawn is used, so we send none. The system prompt preset `claude_code` means no system prompt field is sent (the CLI default).

**D8-R4 Framing.** Both directions use newline-delimited JSON: one compact object per line, terminated by `\n`.
- stdout lines that fail to parse are skipped and logged.
- Ignore stdout messages of type `keep_alive`, `transcript_mirror` and `control_cancel_request`, except the cancel handling in R7.

**D8-R5 Startup.** Right after spawning, write the initialize request:
```json
{"request_id":"<id>","type":"control_request","request":{"subtype":"initialize","agentProgressSummaries":true}}
```
- The models probe sends `{"subtype":"initialize"}` with no other fields.
- `<id>` is 13 random base-36 characters.
- User messages are written only after this line. Its response is not awaited.
- The success response's `response` holds the `SDKControlInitializeResponse`. The only field used is `models: [{value, displayName, description, supportsEffort?, supportedEffortLevels?}]`.

**D8-R6 Outgoing control requests.** Each is `{"request_id","type":"control_request","request":{…}}`. The reply comes back as `{"type":"control_response","response":{"subtype":"success"|"error","request_id","response"?,"error"?}}` and is matched by `request_id`. An `error` reply rejects with `error` as the message. Requests:

| Call | `request` |
|---|---|
| interrupt | `{"subtype":"interrupt"}` |
| set mode | `{"subtype":"set_permission_mode","mode":"<Mode>"}` |
| set model | `{"subtype":"set_model","model":"<m>"}`, with the `model` key omitted for `default` |
| set effort | `{"subtype":"apply_flag_settings","settings":{"effortLevel":<null or "<effort>">}}`, `null` for `default` |
| stop subagent | `{"subtype":"stop_task","task_id":"<id>"}` |

A request on a closed process fails with "Claude Code isn't running". Callers use `if let Some(p)`, as the TS `query?.`, so this only shows in races.

**D8-R7 Incoming `can_use_tool`.**
- The request has the form `{"type":"control_request","request_id":R,"request":{"subtype":"can_use_tool","tool_name","input","permission_suggestions"?,"tool_use_id",…}}`. Call the approver (R40) with `(tool_name, input, permission_suggestions)`, and answer:
  ```json
  {"type":"control_response","response":{"subtype":"success","request_id":R,"response":{<PermissionResult>,"toolUseID":"<tool_use_id>"}}}
  ```
- `PermissionResult` is either `{"behavior":"allow","updatedInput":<input>[,"updatedPermissions":<suggestions>]}` or `{"behavior":"deny","message":"The user said no."}`.
- `{"type":"control_cancel_request","request_id":R}` aborts that pending approval, which resolves to deny.
- Any other incoming control request subtype gets `{"subtype":"error","request_id":R,"error":"Unsupported control request subtype: <subtype>"}`.
- Duplicate `request_id`s that are still in flight are ignored.

**D8-R8 User message.** One line per message:
```json
{"type":"user","uuid":"<item.id>","message":{"role":"user","content":"<text>"},"parent_tool_use_id":null,"origin":{"kind":"human"}}
```

**D8-R9 Close.**
- Close stdin. If the child has not exited after 2000 ms, send `SIGTERM`. If it is still alive 5000 ms later, send `SIGKILL`.
- Closing is silent: the session's pump ends without an error notice.
- On app quit, close every process the same way. The SDK SIGTERMs its children on exit.

**D8-R10 Ending.**
- When stdout reaches EOF on a process we did not close, the pump fails if the exit was abnormal:
  - a non-zero exit code gives `Claude Code process exited with code <n>` plus `. stderr: <stderr_tail trimmed>` when the tail is non-empty;
  - a signal gives `Claude Code process terminated by signal <SIG>` plus the same suffix.
- A spawn failure gives `Failed to spawn Claude Code process: <os error>`.
- These messages become the notice in R39.

**D8-R11 Stdout messages consumed** (shapes from `sdk.d.ts`). Every message may carry `parent_tool_use_id`, `user_message_uuid` and `user_message_uuids`.
- `system/init` with `session_id`.
- `system/compact_boundary`.
- `system/task_started`: `task_id`, `tool_use_id?`, `description`, `task_type?`, `subagent_type?`, `is_backgrounded?`, `skip_transcript?`, `ambient?`.
- `system/task_progress`: `task_id`, `summary?`, `last_tool_name?`.
- `system/task_updated`: `task_id`, `patch {status?, is_backgrounded?, description?}`.
- `system/task_notification`: `task_id`, `status`.
- `system/background_tasks_changed`: `tasks [{task_id, task_type, subagent_type?, description, ambient?}]`.
- `stream_event`: `event` is an Anthropic raw stream event (`content_block_start {content_block:{type}}`, `content_block_delta {delta:{type:text_delta,text}|{type:thinking_delta,thinking}}`, `content_block_stop`).
- `assistant`: `message {content:[…], usage {input_tokens, output_tokens, cache_read_input_tokens?, cache_creation_input_tokens?}}`.
- `user`: `message {content: string | blocks}`.
- `result`: `subtype` (`success`, `error_during_execution`, `error_max_turns`, …), `duration_ms`, `total_cost_usd`.

Everything else is ignored.

### 6.2 Transcripts on disk (replaces `getSessionInfo`, `getSessionMessages`, `listSessions`)

**D8-R12 Location.**
- `projects = (env CLAUDE_CONFIG_DIR or ~/.claude)/projects`.
- The slug of a directory `d` is computed as follows:
  1. Take `p = realpath(d)` (fall back to `d`). On macOS, NFC-normalise it.
  2. Compute `s = p.replace(/[^a-zA-Z0-9]/g, "-")`.
  3. If `s` has at most 200 characters, that is the slug.
  4. Otherwise the slug is `s[0..200] + "-" + base36(abs(h))`. Here `h` is the Java-style 32-bit hash over the UTF-16 units of `p`: `h = (h<<5) - h + unit`, wrapping `i32`.

  Example: `/private/tmp/x-y` → `-private-tmp-x-y`.
- A session's file is `<projects>/<slug>/<claudeSession>.jsonl`.
- Subagent transcripts are `<projects>/<slug>/<claudeSession>/subagents/agent-<agentId>.jsonl`, each next to an `agent-<agentId>.meta.json` of the form `{"agentType","description","toolUseId","spawnDepth",…}`.

**D8-R13 `transcript_file(claude, cwd)`.**
- First try `projects/slug(cwd)/<claude>.jsonl`. The TS used the raw `cwd` without realpath; use the raw `cwd` here as well, then `realpath(cwd)` when it differs.
- Then try `projects/<every entry>/<claude>.jsonl`, in `readdir` order.
- The first path that exists wins. If none exists, return `None`.

**D8-R14 Transcript JSONL rows** (fields used; everything else is ignored):
- `type`: `user`, `assistant`, `system`, `attachment`, `progress`, `custom-title`, `ai-title`, `summary`, `last-prompt`, `tag`, `queue-operation`, `continued-in`, …
- `subtype`: `compact_boundary` on system rows
- `uuid`, `parentUuid` (null at a root), `logicalParentUuid` (on a compact boundary: the last row before it)
- `isSidechain`, `isMeta`, `isCompactSummary`
- `origin {kind}`: `human` is typed by the user, anything else is a subagent report or task notice
- `message {role, content}`
- `sessionId`, `entrypoint` (`cli`, `sdk-ts`, `sdk-cli`, `sdk-py`), `sessionKind`, `cwd`, `gitBranch`, `timestamp` (ISO)
- `customTitle`, `aiTitle`, `lastPrompt`, `summary`, `tag`

Lines may be half-written, so parse errors are skipped.

**D8-R15 `stitch(lines, sidechain = false) -> Vec<TranscriptMessage>`.** This is exact.
1. Parse each non-blank line and skip failures.
2. `by_id` maps `uuid` → row.
3. `said(r)` is true when `r.type` is `user` or `assistant` and `bool(r.isSidechain) == sidechain`.
4. `foreign(r)` is true when all of these hold:
   - `r.type == user`;
   - `origin` is present and `origin.kind != "human"`;
   - the JSON serialisation of `r.message.content` (or `""`) does **not** contain `"tool_result"`.
5. Start at the **last** row where `said` holds. Walk back, recording each row, until a uuid is seen twice or the row is missing:
   - if `parentUuid == null && subtype == "compact_boundary"`, the next row is `by_id[logicalParentUuid]`;
   - otherwise it is `by_id[parentUuid]`.
6. Reverse the walk. Keep a row if `subtype == "compact_boundary"`, or if `said(r) && !isMeta && !isCompactSummary && !foreign(r)`.
7. Map each kept row to `{kind: System if compact_boundary else row.type, uuid, session_id: sessionId or "", message, parent_tool_use_id: None}`.

**D8-R16 `from_transcript(messages, cwd) -> Vec<Item>`.**
- Skip messages with a `parent_tool_use_id`.
- `blocks` is the content: a string becomes `[{type:text,text}]`, and a missing content becomes `[]`.
- A `tools` map goes from id to the tool item already pushed.
- **user**:
  - For each `tool_result` block whose `tool_use_id` is in `tools`, set `failed = (is_error == true)` and `output = cut(result_text(content), 6000)`.
  - Then `text` = the text blocks' `text` joined with `"\n\n"`, trimmed:
    - if it matches `^\[Request interrupted by user`, push `Notice{"Stopped"}`;
    - else if it is non-empty, does not match `^<[a-z-]+>` and does not start with `"Caveat: "`, push `User{id: new uuid v4, text, at: ""}`.
- **system**: push `Notice{"Compacted the conversation"}`.
- **assistant**, for each block:
  - `text` with non-blank `text`: push `Text{text}`, untrimmed;
  - `thinking` with non-blank `thinking`: push `Thinking{text}`;
  - `tool_use`: push `Tool{id, name, …describe(name, input or {}, cwd), done: true}` and register it in `tools`.

**D8-R17 `describe(name, input, cwd) -> {title, detail?}`.**
- `str(k)` is the string at `k`, or `""`.
- `path(k)` is `relative(cwd, str(k))` (or `"."` when that is empty), and `""` when `str(k)` is empty. Use a lexical relative path such as `pathdiff::diff_paths`, which matches Node `relative`.

| Tool | Result |
|---|---|
| `Bash` | `title = first_line(command)`, `detail = command` if it contains `\n` |
| `Read` | `title = path(file_path)` |
| `Write` | `title = path(file_path)`, `detail = cut(content, 4000)` |
| `Edit` | `title = path(file_path)`, `detail = cut(lines(old_string,'-') + "\n" + lines(new_string,'+'), 4000)`, where `lines` prefixes every `\n`-split line |
| `Grep`, `Glob` | `title = pattern + (path? " in " + path(path) : "")` |
| `WebFetch` | `title = url` |
| `WebSearch` | `title = query` |
| `Agent`, `Task` | `title = description`, `detail = cut(prompt, 4000)` |
| `TodoWrite` | `todos = input.todos` if it is an array, else `[]`. `title = "<completed> of <n> done"`, `detail` = one line per todo, `"<mark> <content>"`, with mark `☑` for completed, `◐` for in_progress and `☐` otherwise |
| `ExitPlanMode` | `title = "Ready to start on the plan"` |
| anything else | `title = ""`, `detail = cut(pretty JSON with 2-space indent, 4000)` |

- `cut(t, max)` is `t` when `len ≤ max`, else `t[..max] + "\n… <len-max> more characters"`. Lengths count chars; the TS counted UTF-16 units.
- `result_text(c)`:
  - a string is returned as is;
  - an array becomes, for each element, `elem.text` if it is an object with a `text` key, else `""`, all joined with `"\n"`;
  - anything else is `""`.

**D8-R18 `session_info(claude, dir) -> Option<ClaudeSessionInfo>`** (SDK `getSessionInfo`).
- `claude` must be a UUID, otherwise `None`.
- The file is `transcript_file(claude, dir)` and must have size > 0.
- Read the `head` (the first 65,536 bytes) and the `tail` (the last 65,536 bytes; this is the head when the file is smaller).
- Return `None` if the first line of the head contains `"isSidechain":true` or `"isSidechain": true`.
- Field extractors:
  - `last(s,k)` is the last occurrence in `s` of `"k":"…"` or `"k": "…"`, unescaped as a JSON string;
  - `first(s,k)` is the first occurrence.

  The fields are:
  - `custom_title` = `last(tail,customTitle)` ‖ `last(head,customTitle)` (INT, D8-WP2: as SDK ml) ‖ `last(tail,aiTitle)` ‖ `last(head,aiTitle)`;
  - `first_prompt` (R19);
  - `created_at` = `Date.parse(first(head,timestamp))`;
  - `summary` = `custom_title` ‖ `last(tail,lastPrompt)` ‖ `last(tail,summary)` ‖ `first_prompt` ‖ `"Image"` or `"Document"` (the first non-meta user line containing an image or document block). If none of these exists, return `None`;
  - `git_branch` = `last(tail,gitBranch)` ‖ `first(head,gitBranch)`;
  - `cwd` = `first(head,cwd)`;
  - `tag` = from the last line containing `"type":"tag"`;
  - `last_modified` = the file's mtime in ms;
  - `file_size`.
- The SDK also reads a per-session sidecar title file. That is not ported (§12).

**D8-R19 First prompt.**
- Scan the head line by line. Keep lines that contain `"type":"user"` and do not contain `"tool_result"`, `"isMeta":true` or `"isCompactSummary":true`, then parse them.
- From a parsed row, take the string content, or the text blocks; return `None` for the row if it has a `tool_result` block.
- For each text, replace newlines with spaces and trim, then:
  - if it is empty, skip it;
  - if it matches `<command-name>(.*?)</command-name>`, remember group 1 as a fallback and skip it;
  - if it matches `<bash-input>([\s\S]*?)</bash-input>`, return `"! " + group1.trim()`;
  - if it matches `^(?:\s*<[a-z][\w-]*[\s>]|\[Request interrupted by user[^\]]*\])`, skip it;
  - otherwise truncate to 200 chars plus `"…"` if longer, and return it.
- If nothing is returned, the result is the remembered command fallback or `""`.

**D8-R20 `list_claude_sessions(dir) -> Vec<ClaudeSessionInfo>`** (SDK `listSessions({dir, includeWorktrees: false, includeProgrammatic: false})`).
- Candidate project dirs:
  - `projects/slug(realpath(dir))` if it exists;
  - when the slug was hashed (it is longer than 200 characters), also every dir in `projects` whose name starts with `slug[0..200] + "-"`.
- In each candidate, take every `*.jsonl` file **directly** inside it. Its stem is the session id and must be a UUID.
- Build the info as in R18, with these extra skip rules:
  - **programmatic**: skip if `first(head,entrypoint)` ‖ `last(tail,entrypoint)` is in `{sdk-cli, sdk-ts, sdk-py}`, or if `first(line, sessionKind)` of the first line containing `"parentUuid":` is `daemon` or `daemon-worker`;
  - **continued**: skip if the tail's last `{"type":"continued-in","continuedInSessionId":X}` row names a session `X` whose file exists in the same project dir.
- Deduplicate by session id, keeping the newest `last_modified`.
- Sort by `last_modified` descending, then by session id descending.
- Any IO error for a dir gives `[]`.

**D8-R21 `getSessionMessages` fallback.** The TS fell back to the SDK's reader when no file was found. In Rust, `transcript()` with no file returns `[]`, because R13 already searches every project dir.

### 6.3 Session store

**D8-R22 Ids and files.**
- `check_session_id(id)`: it must match `^[a-f0-9-]{36}$`, otherwise the error is "Not a session id".
- The session file is `repo_dir(main)/agent-sessions/<id>.json`.
- Saving uses `mkdir -p`, then writes compact JSON with no indentation: the whole `Session`, camelCase, with optional fields omitted when absent.
- Saves are awaited in order per session.

**D8-R23 `live(main, id)`.**
- If the session is in memory, return it.
- Otherwise read the file, sharing one in-flight read per id. A missing file is an error carrying the IO message.
- Build `Live` from the session with `status = closed` and `tasks = []` (its process went with the old app), insert it, and run `catch_up`.

**D8-R24 `changed(live)`.**
- Bump `live.changed`, which wakes `follow_session` and subagent watchers.
- Compute the fingerprint as the JSON of `[shown_status(session), open, title, doneAt, seenAt, waiting, syncedAt]`, where `waiting` means some approval item has no decision.
- If the fingerprint differs from `live.shown`, store it and call `notify(session.repo)`.
- This way the sidebar is not re-read for every streamed word.

**D8-R25 `shown_status(s)`** is `running` if `status == idle` and there are tasks, otherwise `status`. `busy_in(cwd)` is true when any in-memory session with `cwd` has a shown status of `running` or `starting`.

**D8-R26 `list_sessions(main, worktree_paths) -> Vec<SessionSummary>`.**

`mine`: parse every `*.json` in `agent-sessions`, skipping unreadable ones. For each, take the in-memory `Live.session` if there is one, else the saved session with `status = closed`. Map it to:
- `id`, `cwd`, `title`, `status: shown_status`;
- `waiting = status != closed && some approval undecided`;
- `failed = last Turn item has error`;
- `updatedAt = syncedAt ?? parse(createdAt)` in ms;
- `open = open != false`;
- `unread = doneAt present && doneAt > (seenAt ?? 0)`.

`theirs`: for each worktree path, `list_claude_sessions(path)` (errors give `[]`). Keep only sessions whose `session_id` is not some `mine.claudeSession`. Map each to:
- `id = session_id`, `cwd = path`, `title = custom_title ‖ summary`;
- `status = closed`, `waiting = false`;
- `updatedAt = last_modified`;
- `claude = true`, `open = false`, `unread = false`.

Return `mine` followed by `theirs`, sorted by `updatedAt` descending (stable).

**D8-R27 `catch_up(live)`.** This re-reads a session that a terminal resumed.
- Skip it if the session has a process or has no `claudeSession`.
- `info = session_info(claudeSession, cwd)`.
- `theirs` = no `User` item has a non-empty `at`. Nothing was ever sent from the app.
- `behind` = `info.last_modified > (syncedAt ?? 0) + 5000`. `SYNC_SLACK_MS = 5000` allows for Claude Code finishing its transcript after it reports a turn done.
- If there is no info, or `!behind && !theirs`, return.
- `read = transcript(claudeSession, cwd)`, which is `from_transcript(stitch(lines), cwd)`.
- If `!theirs` and the number of User items in `read` is ≤ the number of User items in `session.items`, only post-turn bookkeeping lines were written: set `syncedAt = info.last_modified`, save, and return.
- Otherwise:
  - `items = read`, losing approvals and turn costs, which only the app knew;
  - `syncedAt = elsewhere_at = info.last_modified`;
  - `changed`, then save.

**D8-R28 `create_session(main, cwd, text, mode, model, effort)`.**
- Load settings. Build a new session:
  - `id = uuid v4`;
  - `title = first_line(text)` truncated to 80 chars, or `"New session"` if empty;
  - `createdAt = now ISO`;
  - `mode`, `model` and `effort` from the arguments, falling back to settings;
  - `status = closed`, `open = true`, `items = []`, `cost = 0`.
- Insert it, then `send(main, id, text, false)`, and return the id.

**D8-R29 `send(main, id, text, force) -> SendResult`.**
1. Get `live`, then `catch_up`.
2. `ago = now - elsewhere_at`, or ∞ if unset. If there is no process, `ago < BUSY_MS = 600_000` and not `force`, return `{busy: ago}` without sending.
3. Set `elsewhere_at = None` and cancel the idle timer.
4. Build `item = User{id: uuid, text, at: now ISO}`. Add `queued: true` when there is a process and `status == running`. Push it.
5. If there is no process, `start(live)`; otherwise set `status = running`.
6. If there is now a process, `deliver(item)`: add `item.id` to `pending` and write R8.
7. `changed`, save, and return `{}`.

**D8-R30 `get_models(repo)`.**
- Cached once per app run, and the cache is cleared on error.
- Spawn the models probe (R3) in `main`. Await the initialize response, then close it (R9).
- Map each model to:
  - `value`;
  - `label`: `"Default · " + description.split(" · ")[0]` when `value == "default"`, else `displayName`;
  - `title = description`;
  - `efforts = supportsEffort ? supportedEffortLevels ?? [] : []`.

**D8-R31 `start(live)`.**
- Spawn the session process (R1–R3), using the session's `claudeSession` for `--resume`.
- Set `spent = session.costTotal ?? 0` if the session has a `claudeSession` (or `fork_of`), else `0`.
- Set `status = starting` and `tasks = []`.
- Redeliver every `User` item with `queued`: these were queued for a process that ended before taking them up.
- Run `pump` as its own task.

**D8-R32 `open_claude_session(main, cwd, claude, from: Option<&Session>)`.** One in-flight open per `claude` id, to absorb double clicks.
- If a saved session file has `claudeSession == claude`, `set_open(true)` it and return its id.
- `info = session_info(claude, cwd)`. If there is none, the error is "Claude Code doesn't have that session anymore".
- Build a new session:
  - `id = uuid`;
  - `title = info.custom_title ‖ info.summary`;
  - `createdAt = ISO(info.created_at ?? info.last_modified)`;
  - `claudeSession = claude`, `syncedAt = info.last_modified`;
  - `open = true`, `seenAt = now`;
  - `mode`, `model` and `effort` from `from`, falling back to settings;
  - `status = closed`;
  - `items = transcript(claude, cwd)`;
  - `cost = 0`, plus `costTotal = from.costTotal` when `from` has it.
- Insert it with `elsewhere_at = info.last_modified`, except for a fork.
- Save, and return the id.

**D8-R33 `fork_and_send(main, id, text)`.** This is a deliberate deviation: the SDK's file-level `forkSession` is not ported.
- Get `live`. If it has no `claudeSession`, the error is "This session has nothing to fork yet".
- Build the new session as R32 would with `from = session`:
  - its items are `transcript(parent.claudeSession, cwd)`;
  - its title is `(info.custom_title ‖ info.first_prompt ‖ "Forked session") + " (fork)"`, which is what the SDK named a fork;
  - `claudeSession = None`;
  - `fork_of = parent.claudeSession`.
- Then `send(main, fork, text, force = true)`.
- `start` passes `--resume=<fork_of> --fork-session`. The new `system/init` `session_id` becomes `claudeSession`, and `fork_of` is cleared.
- `fork_of` is persisted (contract note §12), so a crash before init still resumes the fork.

**D8-R34 `set_open(main, id, open)`.**
- Set `open`. Opening also sets `seenAt = now`. Closing calls `stop(live)`.
- `changed`, then save. Nothing is ever deleted.
- `mark_seen` sets `seenAt = now` and saves, with **no** `changed`; the remote wrapper calls `notify`.

**D8-R35 Controls.**
- `interrupt`: `process?.interrupt()`.
- `stop_task`: the task must be in `tasks`, otherwise the error is "No such agent running". Then `process?.stop_task(task_id)`.
- `set_mode`: set `session.mode`, `process?.set_permission_mode`, `changed`, save.
- `set_model`: set `session.model`, `process?.set_model(None if "default")`, `changed`, save.
- `set_effort`: set `session.effort`, `process?.apply_flag_settings({effortLevel: null if default})`, `changed`, save.
- `decide`: the approval must still be in `approvals`, otherwise the error is "That request was already answered". Send the decision.

**D8-R36 `stop(live)` and `ended(live)`.**
- `stop` cancels the idle timer, closes the process (R9), and runs `ended`.
- `ended`:
  - sets `process = None`, `restart = false` and `pending = {}`;
  - sets `status = closed`, `tasks = []`, `syncedAt = now`;
  - resolves every pending approval as `Deny`;
  - calls `changed`.

**D8-R37 Idle-out: `rest(live)`.** `IDLE_MS = 600_000`.
- Return if `status != idle` or `pending` is non-empty.
- Cancel the timer. Return if there are tasks: a subagent's end comes back as a turn of its own.
- Arm a timer for `restart ? 0 : 600_000` ms. When it fires, if the session is still idle, `pending` is empty and there are no tasks, call `stop`.
- The next message resumes the session with `--resume`.

**D8-R38 Settings save.** `save_settings(s)`:
- `mkdir -p ~/.sloppy-diff` and write `agent-settings.json` as tab-indented JSON.
- For every live session that has a process: if `status == idle` and there are no tasks, `stop` it now; otherwise set `restart = true`, and the next `rest` fires after 0 ms.

**D8-R39 `pump(live, process)`.** It runs for each stdout message, in order:

1. Set `heard_at = now`.
2. If `parent_tool_use_id` is non-null, skip the message. It is a subagent's own step.
3. If `status == idle` and the type is `stream_event` or `assistant`, set `status = running`. This is a queued message's turn, which Claude Code started without a send.
4. `taken_up(ids)`, where `ids = user_message_uuids` or `[user_message_uuid]` or `[]`. For each id removed from `pending`, move its `User` item to the **end** of `items` with `queued` removed.
5. Dispatch on the type:
   - `system/init`: `claudeSession = session_id`, clear `fork_of`, and change `starting` to `running`.
   - `system/compact_boundary`: push `Notice{"Compacted the conversation"}`.
   - `system/task_*`: `follow_task` (R41).
   - `system/background_tasks_changed`: `follow_background` (R42).
   - `stream_event`:
     - `content_block_start` with block type `text` or `thinking`: push `{type, text: ""}` and make it the open block.
     - `content_block_delta` while a block is open: append `text_delta.text` or `thinking_delta.thinking`.
     - `content_block_stop`: clear the open block.
   - `assistant`:
     - For each `tool_use` block, push `Tool{id, name, …describe(name, input ?? {}, cwd), done: false}`.
     - If `usage` is present, `contextTokens = input + (cache_read ?? 0) + (cache_creation ?? 0) + output`.
   - `user` with array content: for each `tool_result` block, find the **last** Tool item with that id and set `done = true`, `failed = is_error ?? false`, `output = cut(result_text(content), 6000)`.
   - `result`:
     - `total = total_cost_usd`.
     - `cost = total >= spent ? total - spent : total`. A total below `spent` means the count started over, as after a `/clear`.
     - Set `spent = costTotal = total` and `session.cost += cost`.
     - Mark every Tool item `done = true`.
     - Push `Turn{durationMs: duration_ms, cost, error}`. `error` is omitted for `success`, is `"Stopped"` for `error_during_execution`, and is the subtype otherwise.
     - Set `syncedAt = doneAt = now` and cancel the idle timer.
     - If `pending` is non-empty, set `status = running` and arm a 30 s watchdog. When it fires, if `pending` is still non-empty and `now - heard_at >= 25_000`: `taken_up(all pending)`, set `status = idle`, `rest`, `changed`. This covers Claude Code never saying it took the message up.
     - Otherwise set `status = idle` and `rest`.
     - Save.
6. `changed` after every message.

On a pump error (R10), push `Notice{"Claude Code stopped: <message>"}`.

When the pump ends, either way: if the live process is still this one, run `ended`. Then `changed`, and save, ignoring save errors.

**D8-R40 Approver.** For a `can_use_tool(name, input, suggestions)`:
1. Push `Approval{id: uuid, tool: name, …describe(name, input, cwd), plan: input.plan as string (only for ExitPlanMode)}`.
2. `changed`, save.
3. Await the decision. A cancel request or the process ending resolves it as `Deny`.
4. Remove it from `approvals`, set `decision`, `changed`, save.
5. Answer R7:
   - `Deny` → `deny` with "The user said no.";
   - `Allow` → `allow` with `updatedInput = input`;
   - `Always` → the same, plus `updatedPermissions = suggestions` when they are present.

**D8-R41 `follow_task(live, msg)`.** `is_agent(t)` is true when all of these hold:
- `!t.ambient`;
- `t.subagent_type != "main-session"`;
- `t.task_type` is `local_agent` or `local_workflow`, or there is no `task_type` and `subagent_type` is non-empty.

Background shells and monitors are not agents: a dev server would otherwise keep the session busy for ever. Then, by subtype:
- **started**: ignore it if the task is already known, `!is_agent`, or `skip_transcript`. Otherwise push `Task{id: task_id, toolUseId: tool_use_id, description, background: bool(is_backgrounded)}`.
- **progress** of a known task: `doing = summary ‖ last_tool_name ‖ doing`.
- **updated** of a known task:
  - `patch.is_backgrounded` set → `background = it`;
  - `patch.description` non-empty → replace the description;
  - `patch.status` set and not `running` or `pending` → `finished`.
- **notification** of a known task: `finished`.
- Unknown tasks are ignored.
- `finished` removes the task and calls `rest`.

**D8-R42 `follow_background(live, msg)`.**
- `live_set` = the agents among `msg.tasks`, keyed by `task_id`.
- Keep the existing tasks that are not background or are in `live_set`.
- For each entry in `live_set`: a known task gets `background = true`; an unknown one is appended as `Task{id, description, background: true}` with no `toolUseId`.
- Then `rest`.

**D8-R43 `watch_session(main, id)` stream.**
- Get `live`, then `catch_up`. Start dirty.
- Loop:
  - wait until dirty, i.e. `changed` was bumped;
  - sleep 50 ms;
  - clear dirty;
  - yield a clone of the session.

  Bursts within those 50 ms coalesce. The stream ends when it is dropped.

**D8-R44 `watch_subagent(main, id, tool_use_id)` stream.**
- `file = transcript_file`. If there is none, yield `None` once and end.
- `dir = file minus ".jsonl" + "/subagents"`.
- Watch `dir` non-recursively with `notify`, where any event pokes the loop. If the dir does not exist yet, subscribe to the session's `changed` and retry the watch on each poke.
- Loop, starting dirty:
  1. Wait until dirty, then sleep 250 ms and clear dirty.
  2. `path` = the cached path, or else the `agent-*.meta.json` in `dir` whose `toolUseId == tool_use_id`, with `.meta.json` replaced by `.jsonl`.
  3. `size` = the file size, or −1. The previous size starts at −2.
  4. If the size is unchanged, continue.
  5. Otherwise yield `Some(from_transcript(stitch(lines, sidechain = true), cwd))` if the size is ≥ 0, else `None`.

### 6.4 Worktrees

**D8-R45 `list_worktrees(repo)`.**
- Run `run(repo, ["worktree","list","--porcelain"])` (the sync runner, R54, unlogged).
- Trim the output and split it on `"\n\n"`. In each block:
  - `path` = the text after `worktree `;
  - `head` = the text after `HEAD `;
  - `branch` = the text after `branch ` with `refs/heads/` removed, or null;
  - `main` = (the block index == 0).
- Then drop blocks with an empty path or a path ending in `.bare`.

**D8-R46 `main_checkout(repo)`.** `list_worktrees(repo)[0].path`, memoised per input string. A failure is not cached.

**D8-R47 `check_worktree(repo, cwd)`.** Returns `cwd` if some worktree path equals it exactly. Otherwise the error is `"<cwd> isn't a worktree of <repo>"`.

**D8-R48 `slug_of(text)`.**
1. Take `first_line(text)` and lowercase it.
2. Replace every run of `[^a-z0-9]+` with `-`.
3. Trim leading and trailing `-`.
4. Truncate to 40 chars.
5. Strip trailing `-` again.
6. Return `"session"` if the result is empty.

**D8-R49 `branch_for(repo, text)`.**
- `taken` = the lines of `git(repo, ["for-each-ref","--format=%(refname:short)","refs/heads"])`.
- Start with `slug`. While it is taken, try `slug-2`, `slug-3`, and so on.

**D8-R50 `add_worktree(repo, branch, base)`.**
1. `main = main_checkout(repo)`.
2. `branch = git(main, ["check-ref-format","--branch", branch.trim()]).trim()`.
3. If `base` starts with `-`, the error is `"<base> isn't a branch"`.
4. `path = worktrees_dir()/basename(main)/branch.replace('/','-')`. `worktrees_dir()` is env `WORKTREES_DIR` or `~/.sloppy-diff/worktrees`.
5. `fetch_now(main)`, awaited. It never throws.
6. `remote = base non-empty && git(main, ["rev-parse","--verify","--quiet","origin/<base>"])` succeeds → `"origin/<base>"`, else none.
7. `git(main, ["worktree","add","--no-track","-b", branch, path, remote ‖ base ‖ "HEAD"])`.
8. Return `path`.

**D8-R51 `add_pr_worktree(repo, n)`.**
- `path = worktrees_dir()/basename(main)/pr-<check_pr_number(n)>`.
- `git(main, ["worktree","add","--detach", path])`.
- Then `checkout_pull_request(path, n)`. If that fails, run `git(main, ["worktree","remove","--force", path])`, ignoring its error, and rethrow.

**D8-R52 `remove_worktree(repo, path, force)`.**
1. If `path == main`, the error is "The main checkout isn't removed".
2. The worktree must be listed, otherwise the error is `"<path> isn't a worktree of <repo>"`.
3. Run `git(main, ["worktree","remove", ["--force" if force], path])`. If it fails:
   - if git still lists the worktree, rethrow;
   - otherwise git unregistered it but the folder would not go away (something was writing into it), so `rm -rf path` with up to 5 retries.
4. `base = base_ref(main)` with the `<remote>/` prefix stripped. If the tree had a branch and it differs from `base`, run `git(main, ["branch","-D", branch])`.

### 6.5 Sync

**D8-R53 Git runner `run(cwd, args, timeout = 60 s)`.**
- Runs `git -C <cwd> …args` with a 16 MiB output cap.
- The environment is the app env plus `GIT_TERMINAL_PROMPT=0`, `GIT_OPTIONAL_LOCKS=0`, `LC_ALL=C` and `GIT_EDITOR=true`, and `GIT_SSH_COMMAND` = the existing value or `ssh -o BatchMode=yes`.
- `GIT_OPTIONAL_LOCKS=0` keeps status from refreshing the watched index, which would otherwise feed back into the watcher.
- `told()` returns both stdout and stderr. Its errors carry `stderr` and `message`.
- `quiet()` is `run` with errors turned into `""`.

**D8-R54 `status_of(path)`.**
- Run `quiet(path, ["status","--porcelain=v2","--branch","-z"])` and split the output on `\0`. Skip empty records.
- `# branch.upstream X` sets `upstream`.
- `# branch.ab +A -B` gives `ahead = |A|` and `behind = |B|`.
- Any record not starting with `#` sets `dirty = true`, then:
  - a record starting with `u` adds `record.split(' ')[10..].join(' ')` to `unmerged`;
  - a record starting with `2` also skips the next record, which is the rename's original path.

**D8-R55 `sync_of(path, base) -> Sync`.** It runs four spawns concurrently:
- `status_of`;
- if there is a base, `quiet(["rev-list","--left-right","--count", "<base>...HEAD"])`;
- `quiet(["diff","--shortstat","HEAD"])`;
- `operation_in`.

Then:
- `up` = none if `base` is set and `upstream == base`, otherwise `status.ab`. A branch that tracks the base is counted once, as the base.
- `from_base` = the two whitespace-separated numbers `left right`, or none when the output is empty.
- `added` = the number in `(\d+) insertion`, or 0. `removed` = the number in `(\d+) deletion`, or 0.
- If nothing is unmerged, remove `path` from `stashed`.

The result:
- `behind` and `ahead`, only when `up` is set;
- `base`, `behindBase = left` and `aheadBase = right`, only when `from_base` is set and there is a base;
- `added`, `removed` and `dirty`, always;
- `operation`, when there is one;
- `stashConflict: true`, only when there is no operation, something is unmerged, and `stashed` contains `path`;
- `conflicts = unmerged` whenever there is an operation **or** something is unmerged. **This may be an empty list**, and the UI treats any present value as "in conflict" (R80).

**D8-R56 `operation_in(path)`.**
- Run `quiet(path, ["rev-parse","--git-path","rebase-merge","--git-path","rebase-apply","--git-path","MERGE_HEAD","--git-path","CHERRY_PICK_HEAD","--git-path","REVERT_HEAD"])`. This gives one line each.
- A relative line is joined onto `path`.
- The first one that exists decides the operation: `rebase`, `rebase`, `merge`, `cherry-pick` or `revert`, in that order.

**D8-R57 `base_ref(main)`.**
- `quiet(main, ["symbolic-ref","--quiet","--short","refs/remotes/origin/HEAD"]).trim()`, if non-empty.
- Otherwise the first of `origin/main` and `origin/master` for which `rev-parse --verify --quiet <ref>` prints something.
- Otherwise none.

**D8-R58 Fetch scheduling.** There is one `Fetching` per main.
- `fetch_state(main) = {at, error, fetching: running.is_some()}`.
- `fetch_now(main, then)` joins a running fetch, or starts `run(main, ["fetch","--quiet","--no-tags","--no-auto-gc","--prune"])`:
  - **success**: `at = now`, `error = None`, `failures = 0`, `next = at + 60_000`, then await `then` (the auto pull);
  - **failure**: `error` = the first line of the trimmed `stderr` or message, `failures += 1`, `next = now + min(60_000 × 2^failures, 900_000)`, and log `git`: `fetch in <main> failed: <error>`;
  - **either way**: clear `running`, then `notify(main)`;
  - `fetch_now` never fails.
- `fetch_if_due(main, then)` starts `fetch_now` without awaiting it, when nothing is running and `now >= next`.

**D8-R59 `pull(path)`.**
- `told(path, ["merge","--ff-only","--autostash","@{upstream}"])`. Errors propagate: a pull that would need a merge is refused.
- If stderr matches `Applying autostash resulted in conflicts`, add `path` to `stashed` and return `{stashConflicts: unmerged}`. Otherwise return `{}`.

**D8-R60 `rebase(path, base)`.**
- `told(path, ["rebase","--autostash","--quiet", base])`, with the same stash check as R59.
- On error: if something is unmerged, return `{conflicts: unmerged}`. Otherwise rethrow.

**D8-R61 `abort_operation(path)`.** Uses `operation_in`. If there is none, the error is "Nothing is in progress to abort". Otherwise `run(path, [op, "--abort"])`.

**D8-R62 `push(path, base)`.**
1. `branch = quiet(["symbolic-ref","--quiet","--short","HEAD"]).trim()`. If it is empty, the error is "A detached HEAD has no branch to push".
2. `upstream = quiet(["rev-parse","--abbrev-ref","@{upstream}"]).trim()`.
3. `force = base set && branch != base without its "<remote>/"` → `["--force-with-lease","--force-if-includes"]`, else `[]`. The default branch is never forced.
4. `to = upstream non-empty && upstream != base` → `[]`, else `["--set-upstream","origin","HEAD"]`.
5. `run(path, ["push","--quiet", …force, …to])`.

**D8-R63 Command guards (remote layer).**
- `idle(repo, cwd)` resolves `check_worktree(main, cwd)`. If `busy_in` holds, the error is "An agent is working in this worktree, wait for its turn to end".
- Every worktree command calls `notify(main)` after it succeeds.

| Command | Steps |
|---|---|
| `pull_worktree` | `pull(idle)` |
| `rebase_worktree` | `idle`, then `base_ref` (none → "There is no origin/main to rebase onto"), then `rebase` |
| `push_worktree` | `push(idle, base_ref)` |
| `delete_worktree` | `idle`, then close every terminal in the path first (a dev server writes into it), then `remove_worktree(force)` |
| `abort_worktree` | `abort_operation(idle)` |
| `fetch_repo` | `fetch_now(main)` |

**D8-R64 `start_session`.**
1. `main = main_checkout(repo)`. If `text.trim()` is empty, the error is "Say what to do first".
2. `where` = `add_worktree(main, branch_for(main, text), base)` when a base is given, else `check_worktree(main, cwd ?? "")`.
3. If a base was given and `scripts.setup` is non-empty, open a terminal in `where` titled `Setup` that types the setup script.
4. `create_session(main, where, text, check_mode(mode), check_model(model), check_effort(effort))`.
5. `notify(main)`, and return `{id, cwd: where}`.

**D8-R65 `checkout_pr(repo, n)`.** `add_pr_worktree`, then a `Setup` terminal if a setup script exists, then `notify`, and return the path.

**D8-R66 Remaining remote-layer checks.**
- `send_message` and `fork_and_send_message`: blank text is the error "Say something first". Fork calls `notify` afterwards.
- `open_claude_code_session` checks the worktree, then `check_session_id(claude)`, then `notify`.
- `answer_approval` accepts only a valid `Decision`; any other value is the error "Allow or deny".

**D8-R67 `set_agent_settings`.**
- Normalise: `wrapper = trim`, `sandbox == true`, `check_mode`, `check_model`, `check_effort`, `autoPull == true`.
- `save_settings`, update the cached `get_agent_settings`, and return the result.
- `load_settings` is `DEFAULTS` overlaid with the file. A missing or invalid file gives `{}`. `DEFAULTS = {wrapper:"", sandbox:true, mode:"auto", model:"default", effort:"default", autoPull:false}`.

### 6.6 Watcher and `follow_worktrees`

**D8-R68 Bus.**
- `listen(main) -> watch::Receiver<u64>`.
- `notify(main)` bumps the counter. Receivers only care that something changed, which is the TS `dirty + wake`.
- `fetch_now` completion notifies.

**D8-R69 `Watchers` (per follow).** `follow(paths)` first stops watchers for paths that left the set. Then, for each new path:
1. `git_dir = run(path, ["rev-parse","--absolute-git-dir"]).trim()` and `common = run(path, ["rev-parse","--path-format=absolute","--git-common-dir"]).trim()`. Errors give `""`.
2. If the path was dropped meanwhile, skip it.
3. Watch `git_dir` non-recursively.
4. If `common != git_dir`, watch `common` non-recursively. A worktree's git folder lives inside the shared one; the main checkout's is the shared one.
5. Watch `common/refs`, recursively except on Linux.
6. Except on Linux, watch `path` recursively, ignoring events whose path relative to the worktree matches `(^|/)(\.git|\.guides|node_modules|\.svelte-kit|build|dist|\.next|target)(/|$)`.

Any other event calls `notify(main)`. Use `notify::RecommendedWatcher`, which is FSEvents on macOS, ReadDirectoryChangesW on Windows and inotify on Linux.
- Drop `EventKind::Access(_)`, so our own `git status` reads never re-trigger.
- A watch error (a missing dir, or a limit hit) is swallowed; the focus refresh still covers it.
- `close()` drops them all.

**D8-R70 `follow_worktrees(repo, fetch)` stream.** `SETTLE_MS = 300`, `FETCH_EVERY_MS = 60_000`.
1. `main = main_checkout(repo)`. A failure is the stream's first error.
2. Subscribe to `listen(main)`, then `now = snapshot(main)`.
3. If `fetch`: call `fetch_if_due(main, then = auto_pull(latest now))` immediately and every 60 s. `then` reads the **current** snapshot at fetch completion.
4. Loop:
   - `watchers.follow(now.worktrees paths)`;
   - yield `now`;
   - wait until dirty;
   - sleep 300 ms;
   - clear dirty;
   - `now = snapshot(main)`.
5. On drop, stop the interval, unsubscribe and close the watchers.

`snapshot(main)`:
- `trees = list_worktrees(main)`;
- concurrently, `sessions = list_sessions(main, tree paths)` and `base = base_ref(main)`;
- concurrently, for each tree, `stats = sync_of(t.path, if t.main { None } else { base })`;
- each tree becomes `WorktreeStatus` = the tree, its stats, and `sessions.filter(cwd == path)`;
- return `{worktrees, base, fetch: fetch_state(main)}`.

**D8-R71 `auto_pull(trees, base)`.**
- Only when `settings.autoPull` is on.
- Take the main tree. Require that `base` is set and that `tree.branch == base` with its remote prefix stripped.
- `s = sync_of(tree.path, None)`. Require `s.behind > 0`, no ahead, not dirty, no conflicts, and `!busy_in(path)`.
- Then `pull(path)`, ignoring errors.

**D8-R72 Focus refresh.** The page re-reads whatever the server cannot watch, such as an edit on Linux, when the window regains focus. The UI calls `notify(main)` on focus-gained. That is equivalent to the TS reconnect.

### 6.7 Terminals

**D8-R73 `open_terminal(cwd, repo, title, command = "")`.**
- Open a PTY of 80×24 and spawn `$SHELL` (fallback `/bin/zsh`) with argument `-l` in `cwd`.
- The env is the app env with every key matching `^(TERM_PROGRAM|TERMINFO|GHOSTTY_|HERDR_|TMUX|ITERM_|KITTY_|WEZTERM_)` removed, plus `TERM=xterm-256color`, `COLORTERM=truecolor`, `SLOPPY_ROOT=<repo>` and `SLOPPY_WORKTREE=<cwd>`.
- `id = uuid v4`.
- A reader thread appends output to `out`, keeping the **last 1,000,000 bytes**. Cut forward to a UTF-8 char boundary. The TS cut at 1,000,000 UTF-16 units; a split escape sequence can garble the top of the replay, and this is accepted.
- Every chunk goes to the watchers as `Data`. The UI decodes it with a streaming UTF-8 decoder.
- On exit, set `exited = code` (a signal maps to 0, matching node-pty), send `Exit(code)` and drop the watchers.
- If `command.trim()` is non-empty, write `command.trim() + "\r"` as if typed, so `^C` leaves the shell and `↑` recalls it.
- Return `TerminalInfo{id, cwd, title, exited}`.

**D8-R74 Terminal operations.**
- `list_terminals(cwd)` returns the terminals with that cwd, oldest first.
- `get(id)` fails with "That terminal is closed".
- `write` is ignored once the terminal has exited.
- `resize` is ignored once exited, and clamps to `cols ≥ 2`, `rows ≥ 1`.
- `close` sends SIGHUP to the shell if it is still running (node-pty's `kill()` default), then removes it.
- `watch_terminal(id)` sends `Data(out)` first (possibly empty), then `Exit(code)` and ends if the terminal has exited, else streams. Unsubscribing removes the watcher.

**D8-R75 Terminal remote layer.**
- `new_terminal(run)`: with `run`, take `scripts.run`. If it is blank, the error is "This repo has no run script, see Settings". The title is `Run`, or `Terminal` otherwise.
- `size_terminal` rejects non-integers with "Not a size".
- `get_terminals` checks the worktree.

**D8-R76 Scripts.**
- The file is `repo_dir(main)/worktree-scripts.json`, written as tab-indented JSON `{setup, run}`.
- Loading overlays `{setup:"", run:""}` with the file. A missing file gives `{}`.
- `set_scripts` trims both values and creates the dir with `mkdir -p`.

### 6.8 Fuzzy (exact fzf port, `fuzzy.rs`)

**D8-R77 Normative reference.** Port `src/lib/fuzzy.ts` line for line. The golden tests in §9.5 are fzf's own `algo_test.go` cases.
- Positions are **char indexes**; the TS used UTF-16 units. They are identical for BMP text.
- Left out, as in the TS: the fast paths for one and two characters, the greedy fallback, backward search and accent normalisation.

Constants:
- `SCORE_MATCH=16`, `SCORE_GAP_START=-3`, `SCORE_GAP_EXTENSION=-1`;
- `BONUS_BOUNDARY=8`, `BONUS_NON_WORD=8`, `BONUS_CAMEL_123=7`, `BONUS_CONSECUTIVE=4`;
- `BONUS_FIRST_CHAR_MULTIPLIER=2`;
- `BONUS_BOUNDARY_WHITE=10`, `BONUS_BOUNDARY_DELIMITER=9`.

Character classes, in this order: `White < NonWord < Delimiter < Lower < Upper < Letter < Number`. `class_of(c)` checks, in order:
1. `a–z` → Lower; `A–Z` → Upper; `0–9` → Number;
2. one of ` \t\n\v\f\r\u{85}\u{A0}` → White;
3. one of `/,:;|` → Delimiter;
4. any other ASCII → NonWord;
5. otherwise `is_lowercase` → Lower, `is_uppercase` → Upper, `is_numeric` → Number, `is_alphabetic` → Letter, `is_whitespace` → White, else NonWord.

`bonus_for(prev, cls)`:
- if `cls >= NonWord` and `prev` is White → 10; `prev` is Delimiter → 9; `prev` is NonWord → 8;
- `(prev==Lower && cls==Upper) || (prev!=Number && cls==Number)` → 7;
- `cls` is NonWord or Delimiter → 8;
- `cls` is White → 10;
- else 0.

`bonus_at(text, 0) = 10`. `lower(c)` is the single-char lowercase, or `c` itself when lowercasing gives more than one char.

`scope`:
- Walk forward matching the pattern chars in order. `first` is the index before the first match when that match is > 0.
- Then look backward from the end for the last pattern char past the last match.
- The result is `[first, end+1)`, or `None` when the pattern cannot match.

`fuzzy_match_v2` follows the TS phases exactly:
1. The scope.
2. The H0/C0/B/F arrays. Lowercase the text when the match is case-insensitive. For M == 1, return early at the best H0 position. The scan stops at a position whose bonus is ≥ `BONUS_BOUNDARY`.
3. The score matrix. A boundary breaks a run: when `b >= 8 && b > fb`, set `consecutive = 1`; otherwise `b = max(b, 4, fb)`. If `s1 + b < s2`, then `s1 += B[col]` and `consecutive = 0`.
4. The backtrace with `prefer_match`.

`calculate_score`, `exact_match` (naive and boundary), `prefix_match`, `suffix_match` and `equal_match` also follow the TS:
- the boundary score is `bonus`, with underscore deductions, plus `16·M + 10·(M+1)`;
- the equal score is `(16+10)·M + (2-1)·10`;
- prefix trims the text's leading whitespace unless the pattern starts with whitespace, and suffix does the same with trailing whitespace.

`parse_query(q)`:
1. Replace `\ ` with a tab and split on runs of spaces.
2. For each token, compute smart case: the term is case-sensitive iff it differs from its lowercase. Case-insensitive terms are lowercased.
3. A bare `|` after a term joins the next term into the same OR-set.
4. Then:
   - a leading `!` makes the term inverse and exact;
   - a trailing `$` (but not a lone `$`) makes it a suffix term;
   - `'x'` with length > 2 makes it a boundary term;
   - a leading `'` toggles exactness: exact, or fuzzy when inverse;
   - a leading `^` makes it a prefix term, or an equal term if it was already a suffix term.
5. Empty terms are dropped.

`fzf(q)(text)` treats every set as required:
- Within a set, the first term that matches wins: its score is added and its positions are collected. An inverse term that matches is skipped.
- An inverse term that does not match satisfies the set with score 0.
- If no term in a set is satisfied, the whole query fails.
- The result is the total score and the sorted unique positions.
- An empty query matches everything with score 0.

### 6.9 Steps

**D8-R78 `fold_steps(items)`.**
- Drop `Thinking` items whose text is blank.
- `Tool` and `Thinking` items join the preceding `Steps` group, or start a new one.
- Every other item is pushed as is, and it breaks the run.

**D8-R79 `summarize(steps)`.**
- `tools` = the tool steps.
- `files(names)` = the number of distinct `title`s among the tools with those names.
- The parts, in this order, keeping only the non-empty ones:
  1. `"thought"` if any thinking step;
  2. `"read N file(s)"` from `files(Read)`;
  3. `"ran N command(s)"` from the `Bash` count;
  4. `"edited N file(s)"` from `files(Edit, Write)`;
  5. `"N search(es)"` from the `Grep` + `Glob` count;
  6. `"N web lookup(s)"` from the `WebFetch` + `WebSearch` count;
  7. `"N agent(s)"` from the `Agent` + `Task` count;
  8. `"updated the todos"` if any `TodoWrite`;
  9. `"N other step(s)"` from the tools whose name is not one of `Read Edit Write Bash Grep Glob WebFetch WebSearch Agent Task TodoWrite`.
- The singular form is used for 1. The plural of `search` is `searches`, and every other plural adds `s`.
- Join the parts with `" · "` and uppercase the first character.
- Behaviour when nothing is left: the TS crashes on `text[0]`. The Rust port returns `""`. `fold_steps` never produces an empty group.

### 6.10 Mode helpers

**D8-R80 Validation and mode cycling.**
- `check_mode` accepts any `MODES` value, otherwise the error is "Not a permission mode".
- `check_effort` accepts any `EFFORTS` value, otherwise "Not an effort level".
- `check_model` accepts a string matching `^[\w.\-\[\]]+$`, otherwise "Not a model".
- `next_mode(m)` steps through the MODES order without `bypassPermissions`: default → acceptEdits → auto → plan → default. Bypass, or any unknown mode, goes to `default`, because the index −1 plus 1 is 0.

---

## 7. UI

All sizes are in px: Tailwind spacing is 4 px, `--radius` is 10 px, `rounded-md` 7.5, `rounded-lg` 10, `rounded-xl` 15 and `rounded-2xl` 20. Colours use D2 tokens, and `x/N` means the token at N% alpha.

### 7.1 Page structure (`/agents`)

**D8-R81 Page state** (part of the app `S`):
- the route `{repo (main), here, session: Option, cwd: Option, new: bool}`. `cwd` defaults to `here`, which is `repo_root(repo param ‖ env REPO ‖ cwd)`, and `main_checkout` of that is the page `repo`;
- `live: latest WorktreeSnapshot | error`;
- `failure: String`;
- `finding: bool`;
- `terminal: bool`, from the pref `agents-terminal == "open"`;
- `panel_width`, from `storedSize("agents-terminal-width")`;
- `syncing: HashSet<path>`;
- `removing: Option<WorktreeStatus>`;
- the composer: `task`, `mode`, `model` and `effort` overrides (all `Option`), `starting`, `where_: Option<(route_key, value)>`, `base: Option`, `asked: u32`;
- `editing: Option<AgentSettings>`, `editing_scripts: Scripts`;
- the cached `settings`, `scripts` and models.

Navigating (`open(params)`) sets `editing = None`, replaces the route, and keeps focus. The page subscribes to `follow_worktrees(repo, fetch = true)` while it is shown.

`trees` = `in_tab_order(repo, live.worktrees)` (D1). `tree` = the tree whose path is `cwd`. `label(t)` = `t.branch`, or `"detached " + head[0..7]`.

**D8-R82 Window title.** `"(<n>) "` when `n > 0`, then `"<repo_name> · agents · sloppy diff"`. `n` is the number of open sessions with `waiting`.

**D8-R83 Remember and restore the last session.**
- Whenever a session is shown, write the pref `agents-last-session` (a JSON object mapping cwd to session id) with `[cwd] = id`.
- Once per page mount, when there is no `session` and no `new` and the trees have loaded: if `map[cwd]` is an open session of `tree`, open `{cwd, session: last}`.

**D8-R84 Layout tree.**
```
root (min-h 100%, sans)
├ header sticky top 0, z 20, bg canvas
│ ├ WorktreeStrip(main=repo, place=Tree(cwd), fetch=true)        48
│ └ bar h 44, items-center, gap 6 px 12 (≥1351 wide: gap 8 px 16)
│   ├ SegmentedControl(options=modes(own_pr), value="agents", label "Agents and comparisons") shrink-0
│   ├ spacer
│   ├ Button lg pressed=terminal, title "The worktree's terminals  ⌘J", "Terminal"
│   └ Button lg pressed=editing.is_some(), "Settings"
├ failure toast (D8-R89)
└ SidebarLayout(layout=unified, chars=70, stickyTop=92, panelTop=92, aside=worktrees, rail,
                sizeKey "agents-sidebar-width", defaultWidth 300,
                panel = terminal ? TerminalPanel : none, onpanelclose=toggle_terminal,
                panelKey "agents-terminal-width", panelWidth bound)
  └ main: editing ? Settings form : session ? SessionView(keyed by id) : New-session composer
```
- `own_pr = linked_pr(tree, prs)?.number`, where `prs` comes from `get_pull_requests(repo)` and is null on error.
- SegmentedControl `on_change(tab)` navigates to the diff page with `repo = cwd`, plus:
  - `branch`: `branch = tree.branch`;
  - `range`: `from = HEAD~1`, `to = HEAD`;
  - `pr`: `pr = own_pr`;
  - `agents`: does nothing.
- Preloading (the TS `onpress`) is not needed.
- Settings button: toggle `editing` to a copy of `settings`, or of `DEFAULTS` when they are unloaded. Set `editing_scripts = {setup:"", run:""} ⊕ scripts`.

**D8-R85 Sidebar (`aside`).** The column has `flex-1 min-h 0`, scrolls on y, and has padding 8.

States:
- error and no data: 12 px `del` at px 8 py 12, "Couldn't list the worktrees: <error>";
- no data yet: muted, "Reading the worktrees…".

Each tree is a group with mb 6. Its header row is a flex with gap 4, `rounded-lg`, py 4, pr 4 and pl 8. It gets `bg subtle` on hover, and permanently when `t.path == cwd && !session && !editing`.

- **Main button** (flex col, grows, left-aligned):
  - Its tooltip is `[t.path, standing(t)]` with empties dropped, joined by `\n`.
  - Click: if the tree has open sessions, `show(first(open))`. `first` is the first waiting session, else the first unread, else the first. With no open sessions, the click is `new_session(t.path)`.
  - Line 1: mono 12.5, line height 20, truncated, `label(t)`, in `fg` when main and `muted` otherwise.
  - Line 2, when any of ahead, behind, behindBase, added or removed is non-zero: mono 11, line height 16, muted, gap 6:
    - `↑<ahead>`;
    - `↓<behind>`;
    - `↓<behindBase> <base without remote>` in `mod`, truncated, with tooltip `"<behindBase> behind <base>"`;
    - `+<added> −<removed>` (U+2212), tabular.
- **Action column** (shrink-0, flex col, items-end):
  - A row with the **+** button: 20 round, muted, a 14 px plus icon (stroke 1.75), shown only on group hover or focus-within, `hover: bg canvas, fg`. Its title is `"New session in <label>  ⌘N"` (two spaces) and its aria label `"New session in <label>"`. It calls `new_session(path)`.
  - For non-main trees, the **×** button: 20 round, a 12 px × icon, `hover: del`, disabled at opacity 50% when `busy(t)`. Its title is "Wait for the agent's turn to end" when busy, else `"Remove <label>"`, and its aria label `"Remove <label>"`. It sets `removing = t`.
  - **Sync button** (R86), when `action(t)` is set. It is 16 high, `rounded-full`, px 6, 10.5 px, muted, with a 1 px `line` ring, and `hover: fg`. It shows on hover or focus-within, and always while syncing; while syncing it starts with an 8 px spinner (1.5 px border, top transparent, spinning). It is disabled when there is a `why` or a sync is running.
- **Conflict box**, when `t.conflicts.is_some()` (an empty list counts). It sits at mx 8, mb 4, `rounded-lg`, with a `mod/40` border, `mod/8` background, px 8, py 6 and 11.5 px text.
  - Text in `fg` with tooltip `conflicts.join("\n")`: `conflicted(t)` (R87).
  - Row mt 4, gap 6:
    - Button xs solid "Ask the agent", disabled when busy, titled "Wait for the agent's turn to end" or "Puts what to ask in its field, for you to read and send". It runs `resolve(t)`.
    - If there is an operation, Button xs "Abort", disabled when busy, titled the busy text or `"git <op> --abort, back to before it"`. It runs `abort_worktree`.
- **Session rows**, for each open session. Each row is 28 high, `rounded-md`, pr 4, pl 16, gap 8, `hover bg subtle`, and `bg subtle` when it is the current session.
  - The button grows, 12 px, `fg` when current, waiting or unread, else `muted`. Its tooltip is `"<title>\n<signal.title>"`. Click: `show(s)`.
  - Glyph in a 12 box: `signal(s)` (D1 `places`). For `check`, a check icon with stroke 2 in the signal colour. Otherwise a 6 dot in the signal fill: `mod` "Needs you"; `accent` pulsing "Working"; `del` "Stopped or failed, not looked at yet"; check `accent` "Done, not looked at yet"; `muted/50` "Idle".
  - Screen-reader text `"<signal.title>:"`, then the truncated title, then `age(updatedAt)` at 10.5 px, muted and tabular, hidden on hover.
  - The close button is 20 round with a 12 px ×, shown on hover. Its title is "Close, ⌘K finds it again" and its aria label `"Close <title>"`. It runs `close(s)` (R88).
- **Footer**: border-top `line`, padding 8, a flex column with gap 4.
  - Button sm, full width, "New worktree" → `open({cwd, new})`.
  - The fetch row: 28 high, `rounded-md`, px 8, 11.5 px, muted, `hover: subtle bg, fg`, disabled while fetching. Its title is `"The last fetch failed: <error>"` or "Fetch now". On the left, a 6 px `del` dot when there is an error, then "Fetching…" / `"Fetched <age> ago"` / "Not fetched yet". On the right, a 12 px refresh icon that spins while fetching. Click: `act(fetch_repo)`.
  - The "Find a session" row: same style, with a right-aligned `⌘K` kbd in `faint`. It opens the palette.

`busy(t)` = some session in `t` has status `running` or `starting`.

`age(at)`: whole minutes `m` since `at`. `< 1` → `"now"`, `< 60` → `"<m>m"`, `< 1440` → `"<h>h"`, else `"<d>d"`, flooring each.

`standing(t)` is a list of lines:
- if `ahead` is set:
  - when both ahead and behind: `"Diverged from its upstream: <a> ahead, <b> behind. Rebase or merge first"`;
  - otherwise `"<a> ahead of its upstream, <b> behind"`;
- if `behindBase`: `"<n> behind <base>"`;
- if added or removed: `"uncommitted: +<a> −<r>"`.

**D8-R86 `action(t)`.**
- `unpushed = t.ahead ?? (t.main ? 0 : t.aheadBase ?? 0)`.
- `kind`:
  - `behind > 0 && !ahead` → `pull`;
  - else `branch && unpushed > 0` → `push`;
  - else `behindBase > 0` → `rebase`;
  - else none.
- There is no action when `kind` is none or `t.conflicts` is present.
- `why = busy ? "Wait for the agent's turn to end" : none`.

Button text is `Pull`, `Push`, `Force push` (push when `behind > 0`), or `Rebase`.

Button title, when there is no `why`:
- pull: `"Fast-forwards to its upstream"`, plus `", its uncommitted changes stashed and put back"` if dirty;
- push when behind: ``Diverged from its upstream, a rebase rewrote it: git push --force-with-lease --force-if-includes, refused if the remote has commits you haven't pulled``;
- push otherwise: `"git push"`, plus `" --set-upstream origin"` if `ahead` is unset, plus `" --force-with-lease"` if the tree is not main;
- rebase: `"git rebase <base>"`, plus `", its uncommitted changes stashed and put back"` if dirty, plus `", conflicts are left for the agent"`.

Click: add the path to `syncing`, `act(pull|push|rebase_worktree)`, then remove it.

**D8-R87 Conflict text and the agent prompt.** `files(n, one, many)` = `"<n or 'its'> <one if n == 1 else many>"`, where `n` is the conflicts count.

`conflicted(t)`:
- rebase: `"Rebase stopped on <files(n,'conflict','conflicts')>"`;
- another operation: `"A <op> is stopped on <files(…)>"`;
- stash conflict: `"Your stashed changes conflict in <files(n,'file','files')>, and are kept in the stash too"`;
- otherwise: `"<files(n,'file is','files are')> in conflict"`.

`resolution(t)` uses `list` = the conflicts, each in backticks, joined with `", "`. Verbatim:
- rebase: ``The rebase of this branch onto <base ?? 'the base'> stopped on conflicts in <list>. Resolve them, keeping what both sides meant where they overlap, `git add` each file, then run `GIT_EDITOR=true git rebase --continue`, again for each commit that stops, until the rebase is done. Don't abort it.``
- another operation: ``A <op> in this worktree stopped on conflicts in <list>. Resolve them, keeping what both sides meant, `git add` each file, then finish it with `GIT_EDITOR=true git <merge ? 'commit --no-edit' : '<op> --continue'>`.``
- stash: ``Bringing this branch up to date stashed the uncommitted changes, and putting them back conflicted in <list>: they have conflict markers now, and the changes are also kept in the stash. Resolve the markers, keeping both the changes and what the branch now has, then `git restore --staged` those files so they stay uncommitted, and `git stash drop` once nothing in the stash is missing from the files. Don't commit.``
- otherwise: ``These files are in conflict: <list>. Find out why, resolve them keeping what both sides meant, and tell me what you did.``

`resolve(t)`: if the tree has a first open, non-`claude` session, set `drafts[id] = text` and open it. Otherwise set `task = text` and `new_session(t.path)`.

**D8-R88 Session actions.**
- `show(s)` (from the sidebar and the palette):
  - close the palette and clear `failure`;
  - if `s.claude`, `id = open_claude_code_session(repo, s.cwd, s.id)`; else if it is not open, `set_session_open(true)`;
  - open `{cwd: s.cwd, session: id}`;
  - errors go to `failure`.
- `close(s)`: if the session is working (waiting, running or starting), ask for confirmation in a rune-kit `Dialog` replacing the native `confirm`. The text is `"<title>" is working. Close it and stop its Claude Code?` with OK and Cancel. Then `set_session_open(false)`, and if it was the current session, open `{cwd: s.cwd}`.
- `new_session(path)`: open `{cwd: path}` and `asked += 1`, which re-keys and refocuses the composer.

**D8-R89 Failure toast.**
- Fixed, 144 from the top, horizontally centred, z 30.
- `max-w = min(640, viewport-32)`, `rounded-xl`, a `del/40` border, `surface` background, px 12, py 8, 12.5 px, `shadow-float`, role alert.
- Contents: a 6 `del` dot at mt 6, the message (word-break), and a `×` button labelled "Dismiss" that clears it.
- Every `act()` clears `failure` first.

**D8-R90 Remove dialog** (rune-kit `Dialog`, modal).
- Width 384, `max-w = viewport-32`, `rounded-2xl`, `line` border, `surface` background, padding 16, `shadow-float`, a black/25 backdrop. Clicking the backdrop or pressing Esc closes it.
- `h2` 14 semibold: `Remove <label>?`, with the label in mono.
- `p` mt 6, 12.5 muted: "The worktree's folder and its branch are deleted.", then in `del`:
  - when `unpushed(t) > 0`: `"<n> commit isn't pushed and will be lost."` or `"<n> commits aren't pushed and will be lost."`;
  - when dirty: "Its uncommitted changes are lost."
- Buttons right-aligned, gap 8: "Cancel", and "Remove" (danger) → `delete_worktree(force = t.dirty)`. If the current cwd was removed, open `{cwd: main.path}`.

**D8-R91 Rail (folded sidebar).**
- For each tree that has open sessions: a 1×20 `line` divider before every group except the first.
- For each open session, a 28 round button: `bg subtle` when current, `hover bg subtle` otherwise. It holds a 12 px check icon, or an 8 dot in the signal style.
- Its aria label is `"<title>, <label>: <signal.title>"` and its tooltip `"<title> · <label> · <signal.title>"`. Click: `show`.

**D8-R92 Page keys.** These are window-level, so they fire in fields too, matching the TS: (Cmd or Ctrl), without Alt and Shift.
- `k` toggles the palette;
- `n` is `new_session(cwd)`;
- `j` toggles the terminal panel and writes the pref `agents-terminal` (`"open"`, or removed).

Each of these consumes the key.

**D8-R93 New-session composer.**
- Band with "New session" (13 medium).
- Column `page-column`, cap 672 (42rem), `min-h: viewport − 192`, centred vertically, gap 12, px 12, pb 96:
  1. "What should the agent do?" (15 medium).
  2. Row 12 muted, gap 6: "In" + PillSelect(label "Where the agent works", options `places`, value `target`).
     - `places` = every tree as `{value: path, label: label(t), title: path}`, plus `{value:"new", label:"New worktree", title:"A worktree of its own, its branch named after what you ask"}`.
     - `target` = `where_.value` when `where_.at` equals the current route key; else `"new"` if the route has `new`; else `cwd`.
     - Changing it sets `where_ = (route key, value)`.
     - If `target == "new"`: "off" + PillSelect(label "The branch the worktree starts from", options = the distinct branches of the trees, or `[main_branch]` when there are none, value `base ?? main_branch`). `main_branch` is the main tree's branch, or `"HEAD"`. Then, if `task.trim()` is non-empty, `as <slug_of(task)>`, with the slug in mono `fg`, truncated.
  3. Card: `rounded-2xl`, `line` border, `surface` background, padding 6, `shadow-float`.
     - ⇧⇥ that the editor did not handle sets `mode = next(mode ?? settings.mode ?? auto)`.
     - AskField (keyed by `asked`): bare, bound to `task`, autofocus, action "Start", busy `starting`, hints `["", "⌘↵ to start"]`. The placeholder is "Describe the change, its branch is named after it" when the target is new, else "Describe the change". `on_send` runs `start`.
     - Then the pickers row: mt 4, px 6, pb 2, justify-between, with AgentPickers(shortcut, the overrides falling back to settings, then `auto` / `default` / `default`).
  4. While starting: a 12 px spinner and 12 px muted text, aria-live polite: `"Fetching, creating the worktree <slug> and starting Claude Code…"` when the target is new, else "Starting Claude Code…".

`start(text)`:
- set `starting` and clear `failure`;
- call `start_session` with `{base: base ?? main_branch}` when the target is new, else `{cwd: target}`, plus mode, model and effort resolved as above;
- on success, clear `task` and `where_`, and open `{cwd, session}`;
- on error, set `failure`.
- Finally, clear `starting`.

**D8-R94 Settings form** (main column while `editing`).
- Band "Agent settings" (13 medium).
- Form `page-column`, cap 576 (36rem), a column with gap 16, px 12, pt 16, pb 96, 12.5 px.
- Text inputs are 36 high, `rounded-md`, with a `line` border, `surface` background, px 10, mono 12. Help text is `muted`.

Fields (verbatim):
1. **"Run Claude Code inside"**: text input, placeholder `nono run --allow {worktree} --allow {repo} --`, bound to `wrapper`. Help: "A command put before `claude`, like a sandbox. `{worktree}` is the session's worktree, `{repo}` the main checkout, whose `.git` a worktree's git needs. Empty runs `claude` as it is." (code spans in mono).
2. Checkbox **"Claude Code's own sandbox"**, bound to `sandbox`. Help: "Its commands run in Seatbelt on macOS, bubblewrap on Linux. Turn it off when the command above is a sandbox already, one can't always run inside another."
3. Checkbox **"Pull the main checkout after each fetch"**, bound to `autoPull`. Help: "Only fast-forwarding, and only when it's on the default branch, has nothing uncommitted or of its own, and no agent is working in it."
4. **"Set up a new worktree with"**: placeholder `pnpm install`, bound to `scripts.setup`. Help: "This repo's. Typed into a Setup terminal in each worktree the app makes, while the agent starts. `$SLOPPY_ROOT` is the main checkout, to copy an `.env` from."
5. **"Run with"**: placeholder `pnpm dev`, bound to `scripts.run`. Help: "This repo's. The terminal panel's Run button types it into a terminal of its own, Stop closes it."
6. **"New sessions start in"**: AgentPickers bound to `editing.mode`, `model` and `effort`, without the shortcut.

Note: "Running sessions pick up changes after their current turn. New sessions start with these; mode, model and effort can then be changed in each."

Buttons: "Save" (solid md, submit) and "Cancel" (md). Save runs `set_agent_settings`, then `set_scripts`, then `editing = None`; errors go to `failure`.

### 7.2 Band

**D8-R95 Band.**
- Sticky at top 92 (`HEADER`), z 17, height 44.
- Inner: `bg canvas`, px 8. A `page-column` with cap 768 (48rem), flex, items-center, gap 8, holds the children.
- Below it, an absolute 16-high gradient from `canvas` to transparent. It is pointer-transparent, and content scrolling under it fades.

### 7.3 SessionView

**D8-R96 Data.**
- Subscribe to `follow_session(repo, id)` while the view is mounted. A stream error is shown in `failure`.
- `draft` is `drafts[id]`, read and written both ways.
- `running` = the status is `running` or `starting`. `open` = a session exists and its status is not `closed`.

Seen:
- when `doneAt > (seenAt ?? 0)`, `doneAt` differs from the last value acted on, and the window is visible, call `see_session`, ignoring errors.

Derived values:
- `queued` = the User items with `queued`.
- `turns`: walk the items, skipping queued User items.
  - A User item starts a turn `{user, items: []}`.
  - Any other item goes into the last turn, or a turn with no user when none exists.
  - Each turn is then shown as `fold_steps(items)`.
- `last_item` = the last item that is not a queued User item.
- `opened` = the item count when the session first arrived. `arrived(item)` = the item's index is ≥ `opened`, which drives `StreamText`'s fresh fade-in.

**D8-R97 Sending.**
- `send(text, force)`:
  1. Set `sending`.
  2. If not running: `outgoing = text` (an optimistic echo, rendered as a sent message) and `sent_at = now = now()`.
  3. Clear `draft`.
  4. Call `send_message`, then `busy = result.busy`. If `busy` is set, restore `draft = text`.
  5. On failure, restore `draft = text`. On failure or busy, clear `outgoing`.
  6. Clear `sending`.
- `outgoing` is cleared once `running` becomes true, or after 10 s.
- `fork()`: set `sending`, call `fork_and_send_message(draft.trim())`, then `busy = None`, `draft = ""` and `on_fork(copy)`. Errors go to `failure`.
- `stop()` = `stop_turn`.
- `stop_task(task_id)`: add the id to `stopping` (disabling its Stop button) and call `stop_agent`. If that fails, remove it again.

**D8-R98 Working row.**
- `tasks` = `session.tasks`. `task_of(tool_id)` = the task whose `toolUseId` equals it.
- `doing(t)` = `"<description>: <doing>"`, or just the description.
- `working` = running, or `outgoing` is set, or any tasks.
- `background` = not running, no `outgoing`, and some tasks.
- `started_at` = when running, the timestamp of the last non-queued User item's `at` if it is non-empty; otherwise `sent_at`.
- `now` ticks every 1 s while working.

`activity`:
- not running, with tasks: `doing(tasks[0])` when there is one, else `""`;
- status `starting`, or not running: `"starting Claude Code"` once more than 3000 ms have passed since `started_at`, else `""`;
- `last` is an undecided approval: `None`, which shows "Waiting for you";
- `last` is an unfinished tool:
  - with more than one non-background task: `"<n> agents running"`;
  - else `doing(task_of(id))`, or `"<name> <title>"` trimmed;
- `last` is thinking: `"Thinking"`;
- `last` is text: `"Writing"`;
- otherwise `""`.

Label:
- when running or with `outgoing`: `"Working for " + worked_for(now − started_at)`;
- else one task: `"An agent in the background"`;
- else `"<n> agents in the background"`.

When `background` holds:
- with one task, a Stop button inside the row;
- with more, a list below it: ml 6, mb 4, a 2 px `line` left border, pl 12, 12 muted. Each entry is 24 high: truncated `doing(t)` plus a Stop button (danger xs, aria `"Stop <description>"`).

**D8-R99 Transcript.**
- The container grows. Docked, it has `min-h 0` and its own y scroll.
- Inner column: flex col, gap 8, px 12, pt 16, pb 24. Not docked, it is a `page-column` with cap 768; docked, it is centred with max width 768.
- It follows the end while the reader is there, meaning within 24 px of the bottom. Scrolling up stops following until the reader is back. It opens at the end. In Rune, use `ScrollSpec { stick_bottom: true }` on the page or the docked scroller.

Per turn:
- `user_message(UserMessage{text: split_picked(text).1 (rendered by D5 via `chat::markdown`; none when blank), context: picked, on_jump, first: turn index 0})`.
- Then each shown item:
  - **Steps**: `Steps(summary = summarize(list) + (" · <n> failed" if any), working = running && list contains last_item, prefer_open = pref "sloppy-diff:ask-trail" (bool, default false))`. Its children:
    - Tool → `Step(kind=tool, text=step_text, latest = !done, failed, detail = present when detail or output or it is an agent tool)`;
    - Thinking → `Step(kind=thinking, text, latest = running && is last_item)`.
  - **Text** with non-blank text: 13.5 px, relaxed leading, `StreamText(text, streaming = running && is last_item, fresh = arrived)`.
  - **Approval** card (R100).
  - **Turn**: `TurnMeta(parts = [seconds(durationMs), money(cost) if cost], error, copy = the turn's non-blank texts joined with "\n\n", or none)`.
  - **Notice**: centred, 11.5 muted.
- Then, if `outgoing` is set and not running, the optimistic sent message (`first` = there are no turns).
- Then the Working row and the background list when `working`.

`step_text(tool)`: the verb is `Reading` for Read, `Searching` for Grep and Glob, and the tool name otherwise. The text is `"<verb> <title>"` trimmed, plus `" · <task_of(id).doing>"` when there is one.

Tool detail, shown when the step is opened:
- Edit: a box with max height 288 that scrolls, `rounded-md`, `subtle` background, py 4, holding `diff_lines(detail)`;
- other detail: a `pre`, max height 288 (192 for an agent tool), scrolls, `rounded-md`, `subtle` background, px 8, py 6, 11 px, normal leading, pre-wrap;
- for Agent and Task tools, while open: the `Subagent` view. Opening and closing it is tracked in `open_agents`, and closing it stops following;
- output: the same `pre`, in `del` when failed.

`diff_lines(text)`: a mono 11.5 `pre` with line height 1.55 that scrolls on x. Each line is a block at px 8: lines starting with `+` get `add/12` background and `add` text, lines starting with `-` get `del/12` and `del`, and an empty line renders as `" "`.

`seconds(ms)` = `max(1, round(ms/1000)) + "s"`.
`money(usd)`: `< 0.001` → `"<$0.001"`; `< 0.1` → `"$" + 3 decimals`; else 2 decimals.
`tokens(n)`: `< 1000` → `n`; `< 10000` → `"x.yk"`; else `"xk"`, rounded.

**D8-R100 Approval card.**
- `rounded-xl`, border, padding 12, 12.5 px. Undecided: `accent/50` border and `accent/5` background; decided: `line` border.
- Heading, medium: `"Start on this plan?"` for ExitPlanMode, else `"Allow <tool>?"`.
- Then one of:
  - a title and no detail: a mono 11.5 `pre` at mt 6, break-all, pre-wrap, muted, showing the full title;
  - a title with detail: a mono 11.5 muted paragraph at mt 4;
  - a plan: rendered markdown, 13 px, mt 8, max height 384, scrolling;
  - otherwise, detail: mt 8, max height 288, scrolling, `rounded-md`, `line` border, `surface` background, py 6. Edit uses `diff_lines`; anything else is a mono 11.5 `pre` at px 10, pre-wrap.
- Actions row, mt 10, gap 8:
  - decided: 11.5 muted "Denied", "Always allowed" or "Allowed";
  - session not open: "The session ended before this was answered";
  - otherwise:
    - "Allow" (or "Start" for a plan), solid sm;
    - "Always allow", sm, titled "Allows calls like this one for the rest of the session", not shown for plans;
    - "Deny" (or "Keep planning"), danger sm.

    Each calls `answer_approval`.

**D8-R101 Composer** (D5 `Composer`). Not docked, it sits in a sticky footer: bottom 0, z 16, a gradient from `canvas` at 70% to transparent, pt 24, holding a `page-column` with cap 768, px 12, pb 8. Docked, it is a column of its own.

`notices`:
1. When `busy` is set, the busy banner: `rounded-xl`, a `mod/40` border, `mod/8` background, padding 12, 12.5 px, role alert. Text: `"This session was used in another Claude Code <less than a minute | N min> ago and may still be open there. Sending from both would make them lose track of each other."`, where N = `round(busy / 60000)`, and "less than a minute" is used when N < 1. Buttons:
   - "Fork and send" (solid sm), which runs `fork`;
   - "It's closed, send" (sm), which runs `send(draft.trim(), force = true)`;
   - "Cancel", a right-aligned text button at 11.5 muted that clears `busy`.

   The buttons are disabled while sending.
2. Queued items: mb 8, gap 4. Each is right-aligned, at most 85% wide, with a 12.5 radius, a dashed `line` border, px 12, py 6, 12.5 muted, showing "Queued" (11 medium) and the truncated text.

Other Composer props:
- `error = failure`, `above = attached`.
- `spent` = `"<tokens(contextTokens)> tokens"` and `money(cost)`, each only when non-zero, joined with `" · "`.

The field is `AskField`: bare, autofocus, bound to `draft`, action "Send", busy `sending`.
- Placeholder: "Queue a message for the agent" when running, else "Reply".
- Hints: `["", "⌘↵ to queue" | "⌘↵ to send"]`.
- `on_send = send(attach(text))`.
- `on_stop` is offered only while running and the draft is blank.

The `below` slot holds AgentPickers(shortcut) for the session's mode, `model ?? "default"` and `effort ?? "default"`, calling `change_mode`, `change_model` and `change_effort`.

⇧⇥ inside the field, when not handled by the editor's list outdent, calls `change_mode(next(session.mode))`.

**D8-R102 SessionView keys and header.**
- ⌘. (Meta only), while running: `stop()`. When not docked this is window-level; docked, it applies only to focus inside the view.
- Not docked, the Band holds:
  - a column at 12 px: the title (medium, line height 16, truncated, `"…"` while loading) and the branch (mono 11, muted, truncated);
  - a spacer;
  - when the session is loaded, a "Review changes" link button (sm), titled "Review what the agent changed in this worktree", that navigates to `review`. The page passes `/?repo=<cwd>&branch=<branch>` when `tree.aheadBase > 0` and the tree has a branch, else `/?repo=<cwd>`.

The section has a minimum height of viewport − 92 when not docked.

### 7.4 Subagent, AgentPickers

**D8-R103 Subagent** (`repo`, `id`, `tool_use_id`, plus the parent's `steps` renderer, so nested agents open the same way).
- Before the first stream item: faint, px 10, "Reading its conversation…".
- `None`: "No conversation of its own to show".
- Otherwise `shown = fold_steps(items without User items)`. When it is non-empty, a box: top and bottom `line` border, `canvas/50` background, px 10, py 8, gap 6. Each entry is one of:
  - steps, using the parent's renderer;
  - non-blank text as markdown prose at 12.5;
  - a notice, centred, 11 muted.

**D8-R104 AgentPickers.**
- With `mode` and `on_mode`: PillSelect(label `"Permission mode"` + `", ⇧⇥ to switch"` when `shortcut`, options MODES with label and title).
- With `provider == codex`: a pill 24 high, `rounded-full`, `line` border, px 10, 11.5 muted, showing `provider_label`, titled `"Asked of <provider_label> as it's set up"`.
- Otherwise:
  - PillSelect(label "Model"). Its options are the models from `get_models(repo)`, with `{model, "Default model" if default else model}` prepended when the current model is not among them (also while loading).
  - When the picked model's `efforts` list is non-empty: PillSelect(label "Effort"), with the EFFORTS entries that are `default`, the current value, or in that list.

### 7.5 CommandPalette (⌘K)

**D8-R105 CommandPalette.**
- A modal rune-kit `Dialog`, 64 from the top (`12vh`), width 768, `max-w = viewport − 32`, `rounded-2xl`, `line` border, `surface` background, no padding, `shadow-float`, a black/25 backdrop. Esc and backdrop clicks close it. Its aria label is "Find a session".
- Input: 48 high, full width, a `line` bottom border, transparent, px 16, 14 px, no outline. Placeholder "Find a session, by its title or branch"; tooltip `fzf's syntax: 'exact, 'word', ^start, end$, !not, a | b`. Focused on open, with combobox semantics. Input resets `picked = 0`.
- Entries:
  - every session (all worktrees, `branch = label(tree)`, newest first);
  - then `{kind: new, title: "New session", branch: label}` for each worktree.
- Matching:
  - `m = fzf(query)` is applied to `"<title> <branch>"`;
  - title positions are those `< title.len()`, and branch positions are those `≥ title.len() + 1`, shifted back by that amount;
  - sort by score descending, then by entry order, and keep at most 50.
- List: max height `min(50vh, 448)`, scrolls on y, padding 6. Rows: flex, gap 10, `rounded-lg`, px 10, py 6, 12.5 px, pointer cursor. The picked row is `subtle` background with `fg` text; others are muted.
  - Marker: 8 wide, mono 10.
    - sessions: `›` (titled "From a terminal") for claude sessions, `●` in `accent` (titled "Open") for open ones, `○` (titled "Closed") otherwise;
    - new entries: `+`.
  - The title is truncated and grows. Matched characters are semibold `accent` (a `mark` with transparent background).
  - The branch is mono 11 muted, max width 240, truncated, with the same marks.
  - Age: 28 wide, right-aligned, 11 muted, tabular; sessions only.
- Empty: px 12, py 24, centred, 12.5 muted, "No session matches".
- Footer: a `line` top border, px 16, py 8, 11 muted, gap 12: "↑↓ to pick", "↵ to open", "esc to close", and a right-aligned "fzf syntax" carrying the same tooltip.
- Keys in the input:
  - ↓ or Ctrl-N: `picked = (picked + 1) mod n`, then scroll the picked row into view (nearest);
  - ↑ or Ctrl-P: the same backwards;
  - ↵: choose.

  Each is consumed.
- Pointer: entering a row sets `picked`; clicking chooses.
- Choosing a session calls `show`. Choosing a new entry closes the palette and calls `new_session(path)`.

### 7.6 TerminalPanel and terminal widget

**D8-R106 TerminalPanel** (`repo`, `cwd`, `on_close`).
- `terminals = get_terminals(repo, cwd)`, refreshed after every open or close and on exit.
- `active` = the picked terminal, else the last one.
- `running` = a terminal titled `Run` that has not exited.
- When the list has loaded empty and `cwd` has not been auto-opened yet, open a plain terminal.
- Header: 44 high, a `line` bottom border, `shadow-strip`, pl 8, pr 8, gap 4.
  - Tab strip: grows, scrolls on x with a hidden scrollbar, gap 2. Each tab is 28 high, `rounded-md`, pl 8, pr 2, 12 px. The active tab is `subtle` background with `fg` text; others are muted, `hover fg`.
    - Clicking the title button picks it. An exited terminal shows a 6 `faint/60` dot and the tooltip `"Exited with <code>"`.
    - A close button, 20 square, rounded, `faint`, a 12 px ×, shown on hover or focus-visible, aria `"Close <title>"`, titled "Close, stopping what it runs". `close(id)`: when it is the last terminal, call `on_close()` afterwards, which hides the panel as VS Code does.
  - "+" button: 28 square, `rounded-md`, `faint`, `hover subtle bg, fg`, aria and title "New terminal".
  - Right side: when `running`, Button sm "Stop", titled "Closes the Run terminal", which closes it. Otherwise Button sm "Run", disabled without a run script, titled with the script or "Set a run script in Settings", which runs `new_terminal(run = true)`.
- Errors show under the header in 12 `del`, px 12, pt 8.
- Body: grows, `min-h 0`, py 6, pl 8, holding the terminal view of `active`, re-created when the active id changes.

**D8-R107 Terminal widget** (`terminal_view.rs`). This replaces xterm.js and is built from `alacritty_terminal::Term` + `vte` (§10).
- **Stream.** On mount, call `watch_terminal(id)`. Feed each `Data` to the `Term`, and redraw. On `Exit`, stop and call `on_exit`, which refreshes the list. A remount starts from a fresh `Term`, which matches xterm's reset on reconnect.
- **Options** (xterm parity):
  - font: the D2 mono stack at 12 px;
  - blinking cursor, with a block shape. xterm blinks at a 600 ms phase; stop blinking when unfocused;
  - scrollback of 10,000 lines;
  - the widget takes focus on mount.
- **Theme**:
  - background `sidebar`, foreground `fg`, cursor `fg`, selection `accent` at 0.3 alpha;
  - the ANSI 16 are xterm.js's defaults (Tango): `#2e3436 #cc0000 #4e9a06 #c4a000 #3465a4 #75507b #06989a #d3d7cf`, bright `#555753 #ef2929 #8ae234 #fce94f #729fcf #ad7fa8 #34e2e2 #eeeeec`;
  - 16–231 is the 6×6×6 cube with levels `0,95,135,175,215,255`, and 232–255 are greys `8 + 10·i`;
  - truecolor passes through;
  - re-theme when the app theme changes.
- **Minimum contrast** 4.5: when a cell's fg-to-bg contrast ratio (WCAG relative luminance) is below 4.5, adjust the fg until it reaches 4.5, as xterm's `ensureContrastRatio` does:
  - step the fg's lightness away from the bg: darken by multiplying the channels by 0.9 per step, or lighten by moving 10% toward 255 per step;
  - start in the direction that increases contrast, try the other direction if the first fails, and keep the better result;
  - cache the result per (fg, bg) pair.

  This makes dark-terminal ANSI colours readable on light themes.
- **Fit**:
  - `cols = floor(width / cell_w)` and `rows = floor(height / cell_h)`, from the widget's laid-out size;
  - `cell_w` is the advance of `"W"` in the mono font at 12 px, and `cell_h` is the font's line height (`ceil(ascent + descent)`);
  - when the size changes (and the width is non-zero), resize the `Term` and call `size_terminal`;
  - call it once on mount as well.
- **Input encoding**, sent to `type_in_terminal`. Use DECCKM (application cursor) and DECKPAM (application keypad) state from the `Term` mode.
  - Printable text, including IME commits: UTF-8.
  - Enter `\r`; Backspace `\x7f`; Tab `\t`; ⇧Tab `\x1b[Z`; Esc `\x1b`.
  - Arrows: `\x1b[A/B/C/D`, or `\x1bOA…` in application-cursor mode. With modifiers: `\x1b[1;<m>A`, where `m = 1 + shift + 2·alt + 4·ctrl`.
  - Home/End: `\x1b[H` / `\x1b[F`, or `\x1bOH` / `\x1bOF` in application-cursor mode.
  - Insert `\x1b[2~`, Delete `\x1b[3~`, PageUp `\x1b[5~`, PageDown `\x1b[6~`.
  - F1–F4: `\x1bOP`–`\x1bOS`. F5–F12: `\x1b[15~ 17~ 18~ 19~ 20~ 21~ 23~ 24~`.
  - Ctrl+letter → `0x01–0x1a`. Ctrl+Space and Ctrl+@ → `0x00`. Ctrl+`[ \ ] ^ _` → `0x1b–0x1f`.
  - Alt+key, where the platform delivers it unmodified: `\x1b` prefix. On macOS, Option composes characters, matching xterm's `macOptionIsMeta = false`.
  - Cmd shortcuts are **not** sent: ⌘C copies the selection when there is one (then D3b's `clear_last_copy()`, I9), ⌘V pastes, ⌘K and ⌘J reach the page, and ⌘. is not consumed.
- **Paste**: normalise `\r?\n` to `\r`. When bracketed paste (mode 2004) is on, wrap the text in `\x1b[200~ … \x1b[201~`.
- **Mouse**:
  - drag selects, using an alacritty `Selection` (simple; a double-click selects a semantic word);
  - the wheel scrolls the scrollback (3 lines per notch) when the alternate screen is off. With the alternate screen on, it sends arrow keys, which is xterm's alternate-scroll behaviour.
  - When the app enables mouse reporting (1000/1002/1006), send SGR mouse reports: `\x1b[<b;x;yM/m`. This is optional for v1; mark it with a `ponytail:` comment if skipped.
- **Focus reporting** (mode 1004): send `\x1b[I` / `\x1b[O`.
- **Rendering**:
  - one `rich()` mono text per visible row. Spans carry fg, bg, bold (weight 600), italic, underline and inverse (fg/bg swapped). Dim is fg at 50%. Hidden and blink attributes are ignored;
  - each row is memoised by `(row index, display offset, row content hash)`;
  - the cursor is an absolutely positioned cell-sized block (focused) or outline (unfocused);
  - the selection is a tint over the row spans;
  - the `Term`'s reply events (`PtyWrite`, e.g. DSR replies) are sent to `type_in_terminal`;
  - the title (OSC 0/2) and the bell are ignored.

### 7.7 Shortcuts summary

| Key | Where | Action |
|---|---|---|
| ⌘K / Ctrl-K | agents page, anywhere | toggle the palette |
| ⌘N / Ctrl-N | agents page | new session in the current cwd |
| ⌘J / Ctrl-J | agents page | toggle the terminal panel |
| ⇧⇥ | in a composer's text (not consumed by list outdent) | cycle the mode (skips Bypass) |
| ⌘↵ | AskField | send / start / queue (D5) |
| ⌘. | SessionView, while running | stop the turn |
| ↑ ↓ / Ctrl-P Ctrl-N / ↵ / Esc | palette | move / open / close |

Focus rules:
- the composer autofocuses on mount, and again on every `new_session` (re-keyed by `asked`);
- the SessionView field autofocuses;
- the palette input focuses on open, and the dialog returns focus to its opener when it closes;
- the terminal focuses on mount.

---

## 8. Persistence

| What | Where | Format |
|---|---|---|
| Sessions | `GUIDES_DIR/<root-slug>/agent-sessions/<id>.json` | `Session` as compact JSON, camelCase. Read old files as they are; unknown fields are ignored, and missing optionals default |
| Settings | `~/.sloppy-diff/agent-settings.json` (always the user's, never the checkout's) | `AgentSettings`, tab-indented JSON. Missing keys come from `DEFAULTS` |
| Scripts | `GUIDES_DIR/<root-slug>/worktree-scripts.json` | `{setup, run}`, tab-indented |
| Worktrees | `$WORKTREES_DIR` or `~/.sloppy-diff/worktrees/<basename(main)>/<branch with / → -> | pr-<n>>` | git worktrees |
| Claude transcripts (read only) | `$CLAUDE_CONFIG_DIR` or `~/.claude/projects/<slug>/<id>.jsonl`, plus `<id>/subagents/agent-*.{jsonl,meta.json}` | §6.2 |
| Prefs (`sloppy-core` `Prefs`, replacing localStorage) | `agents-last-session` (JSON map cwd → id), `agents-terminal` (`"open"` or absent), `agents-terminal-width`, `agents-sidebar-width` (D1 `storedSize` format), read-only `sloppy-diff:ask-trail` (bool) | |
| Memory only | `drafts`; the models cache; fetch state; `stashed`; terminals and their replay buffers | |

The `root-slug` is D4's `repo_dir`: the main checkout path with every non-`[a-zA-Z0-9]` character replaced by `-`.

---

## 9. Golden tests

### 9.1 `agents.test.ts`

**wrapper_args**
- ``wrapper_args(`nono run --allow {worktree} --allow "{repo}/a b" --`, "/w", "/r")`` → `["nono","run","--allow","/w","--allow","/r/a b","--"]`.
- `wrapper_args("  ", "/w", "/r")` → `[]`.

**describe**
- `describe("Edit", {file_path:"/w/src/a.ts", old_string:"a\nb", new_string:"c"}, "/w")` → `{title:"src/a.ts", detail:"-a\n-b\n+c"}`.

**from_transcript.** Messages are `{type, message:{content}, parent_tool_use_id}`:
1. user `"<command-name>/clear</command-name>"`
2. user `"fix the bug"`
3. assistant `[{thinking:"hmm"}]`
4. assistant `[{tool_use id t1 Read {file_path:"/w/a.ts"}}]`
5. user `[{tool_result tool_use_id t1 content "code" is_error false}]`
6. assistant `[{text "subagent says hi"}]` with parent `t1`
7. assistant `[{text "Fixed."}]`

with cwd `/w` gives:
- types `[user, thinking, tool, text]`;
- `items[2]` ⊇ `{name:"Read", title:"a.ts", output:"code", failed:false}`;
- `items[3] == {type:text, text:"Fixed."}`.

**stitch.** `row(uuid, parent, extra)` = `{type:user, uuid, parentUuid, message:{content:uuid}, …extra}`. The lines are, in order:
1. `a` (null)
2. `b` (a)
3. `rewound` (a)
4. `side` (b, `isSidechain`)
5. `{type:system, subtype:compact_boundary, uuid:c, parentUuid:null, logicalParentUuid:b}`
6. `summary` (c, `isCompactSummary`)
7. `meta` (summary, `isMeta`)
8. `e` (meta)
9. `report` (e, origin peer)
10. `notice` (report, origin task-notification)
11. `{type:user, uuid:result, parentUuid:notice, origin:peer, message:{content:[{type:tool_result, tool_use_id:t}]}}`
12. `typed` (result, origin human)
13. `'{"half a line'`

Expected uuids, with the boundary shown as `compacted`: `[a, b, compacted, e, result, typed]`.

**subagent transcript.** All rows are `isSidechain`, with `message:{role, content}`:
1. `1` user "Find the auth code"
2. `2` assistant `tool_use t Grep {pattern:auth}`
3. `3` user `tool_result t "src/auth.ts"`
4. `4` assistant text "It is in src/auth.ts"

- `stitch(lines) == []`.
- `from_transcript(stitch(lines, true), "/w")` as `[type, text or output]` → `[[user,"Find the auth code"],[tool,"src/auth.ts"],[text,"It is in src/auth.ts"]]`.

**follow_task.** The entry starts with status running and no items or tasks.
1. Feed:
   - started `a` (tool_use t1, "Explore auth", local_agent);
   - started `b` ("pnpm dev", local_bash);
   - started `c` (local_agent, ambient);
   - progress `a` (last_tool_name Read).

   Tasks are now `[{id:a, toolUseId:t1, description:"Explore auth", background:false, doing:"Read"}]`.
2. updated `a` with patch `{is_backgrounded:true}` → `tasks[0].background == true`.
3. notification `a` completed → `[]`.

**follow_background.**
1. Feed:
   - started `a` ("old", local_agent, backgrounded);
   - started `f` ("waited on", local_agent);
   - `background_tasks_changed [{b local_agent "new"}, {d local_bash "pnpm dev"}]`.
2. `[id, background]` → `[[f,false],[b,true]]`.

**Worktree.** A temp repo `main` with `a.txt = "one\ntwo\n"` committed.
1. `branch_for(repo, "Fix the *weird* sidebar!\nand more")` → `fix-the-weird-sidebar`. After `git branch fix-the-weird-sidebar`, `branch_for(repo, "Fix the weird sidebar")` → `fix-the-weird-sidebar-2`.
2. Write `a.txt = "one\n2\nthree\n"`. `sync_of(repo, None)` → exactly `{added:2, removed:1, dirty:true}`. Then restore the file.
3. Branch `feature` changes line 2 to "feature"; `main` changes it to "main"; check out `feature`.
   - `sync_of(repo, "main")` ⊇ `{base:"main", behindBase:1, aheadBase:1}`;
   - `rebase(repo, "main")` → `{conflicts:["a.txt"]}`;
   - `sync_of().conflicts == ["a.txt"]`;
   - `abort_operation` → `conflicts` is none.
4. Branch `tracking` at `main~1` with upstream `main`. `sync_of(repo, "main")` ⊇ `{behindBase:1, aheadBase:0}`, and `behind` is none.
5. Branch `merging` from feature, then `git merge main` fails. `sync_of` ⊇ `{operation:merge, conflicts:["a.txt"]}`, `stashConflict` is none. After abort, `operation` is none.
6. Branch `dirty` at `main~1`: commit `b.txt = "mine\n"`, then modify it to `"mine, more\n"`. `rebase(repo, "main")` → `{}`. `sync_of` ⊇ `{behindBase:0, dirty:true}`.
7. Branch `clash` at `main~1` with `a.txt = "one\nmine\n"` uncommitted.
   - `rebase` → `{stashConflicts:["a.txt"]}`;
   - `sync_of`: `conflicts == ["a.txt"]`, `operation` none, `stashConflict == true`;
   - the stash list is non-empty.
8. Branch `behind` at `main~1` with upstream main: `sync_of(None)` ⊇ `{behind:1, ahead:0}`. After `pull`, `{behind:0, ahead:0}`. On `feature` with upstream main, `pull` fails.

**Push.** A bare `origin` with `main`, and a clone `repo` on `feature`.
1. Commit `b` and `push(repo, "origin/main")`. The upstream is `origin/feature`, and `origin` feature equals HEAD.
2. A second clone `other` pushes `c` to main. `repo` fetches and rebases onto `origin/main`.
   - `sync_of(repo, "origin/main")` ⊇ `{ahead:2, behind:1}`;
   - `push` succeeds and is forced: origin feature equals HEAD.
3. `other` checks out feature, commits `d` and pushes. `repo` fetches and amends.
   - `push` fails (the lease with `--force-if-includes`);
   - origin's last subject is `d`.
4. `remove_worktree`:
   - the worktree `tree` on a new branch `gone` with a commit: after `remove_worktree(repo, tree, false)`, `git branch --list gone` is empty;
   - a worktree on `main`: after removal, `main` still exists.

### 9.2 `watch.test.ts`

Temp repo. A listener counts notifications, and `Watchers.follow([repo])` runs. `tells(f)` waits 150 ms, resets the count, runs `f`, then polls every 25 ms for up to 1 s.
- Except on Linux, writing `a.txt` notifies.
- `git add`, `git commit` and `git branch other` each notify.
- After writing a file and waiting 300 ms, `sync_of(repo, None)` does **not** notify.
- Except on Linux, writing `node_modules/x.js` does **not** notify.

### 9.3 `terminals.test.ts`

1. `open_terminal(cwd, "/repo", "Run", r#"echo "$SLOPPY_ROOT"; exit 3"#)`:
   - the watcher gets `Exit(3)`;
   - a late `watch_terminal` replays data containing `/repo`;
   - `list_terminals(cwd) == [{id, cwd, title:"Run", exited:3}]`;
   - after `close_terminal`, `[]`.
2. With env `HERDR_PANE_ID=p1` and `TERM_PROGRAM=ghostty` set in the app env, running `echo "[$HERDR_PANE_ID|$TERM_PROGRAM|$TERM]"; exit` outputs something containing `[||xterm-256color]`.

### 9.4 `steps.test.ts`

- `fold_steps([thinking "hm", Read a.ts, text "Found it.", thinking "", Edit a.ts])`, shown as steps-length or type → `[2, "text", 1]`.
- `summarize([thinking hm, Read a.ts, Read a.ts, Read b.ts, Bash "pnpm test", Edit a.ts, Write c.ts, Grep foo, mcp__x__y ""])` → `"Thought · read 2 files · ran 1 command · edited 2 files · 1 search · 1 other step"`.
- `next_mode`: default → acceptEdits, plan → default, bypassPermissions → default.

### 9.5 `fuzzy.test.ts` (fzf `algo_test.go`)

The assertion is `(first position, last position + 1, score)`. When there are no positions, use `(start, end, score)`. No match is `(-1, -1, 0)`. When the case-insensitive flag is set, the pattern is lowercased first.

**fuzzy_match_v2**

| cs | text | pattern | sidx | eidx | score |
|---|---|---|---|---|---|
| no | `fooBarbaz1` | `oBZ` | 2 | 9 | 49 |
| no | `foo bar baz` | `fbb` | 0 | 9 | 78 |
| no | `/AutomatorDocument.icns` | `rdoc` | 9 | 13 | 79 |
| no | `/man1/zshcompctl.1` | `zshc` | 6 | 10 | 109 |
| no | `/.oh-my-zsh/cache` | `zshc` | 8 | 13 | 102 |
| no | `.vimrc` | `.vimrc` | 0 | 6 | 166 |
| no | `/.vimrc` | `.vimrc` | 1 | 7 | 159 |
| no | `a.vimrc` | `.vimrc` | 1 | 7 | 152 |
| no | `ab0123 456` | `12356` | 3 | 10 | 88 |
| no | `abc123 456` | `12356` | 3 | 10 | 108 |
| no | `foo/bar/baz` | `fbb` | 0 | 9 | 76 |
| no | `fooBarBaz` | `fbb` | 0 | 7 | 74 |
| no | `foo barbaz` | `fbb` | 0 | 8 | 69 |
| no | `fooBar Baz` | `foob` | 0 | 4 | 114 |
| no | `xFoo-Bar Baz` | `foo-b` | 1 | 6 | 124 |
| yes | `fooBarbaz` | `oBz` | 2 | 9 | 49 |
| yes | `Foo/Bar/Baz` | `FBB` | 0 | 9 | 76 |
| yes | `FooBarBaz` | `FBB` | 0 | 7 | 74 |
| yes | `FooBar Baz` | `FooB` | 0 | 4 | 114 |
| yes | `foo-bar` | `o-ba` | 2 | 6 | 88 |
| yes | `fooBarbaz` | `oBZ` | — | — | no match |
| yes | `Foo Bar Baz` | `fbb` | — | — | no match |
| yes | `fooBarbaz` | `fooBarbazz` | — | — | no match |

These are fzf's symbolic formulas evaluated with the constants. Example: 49 = 16·3 + 7 − 3 − 1·3.

- Best placement: `fuzzy_match_v2(false, "fix sidebar spacing", "side").positions == [4,5,6,7]`.

**exact_match (naive)**

| cs | text | pattern | result |
|---|---|---|---|
| yes | `fooBarbaz` | `oBA` | no match |
| yes | `fooBarbaz` | `fooBarbazz` | no match |
| no | `fooBarbaz` | `oBA` | 2, 5, 59 |
| no | `/AutomatorDocument.icns` | `rdoc` | 9, 13, 79 |
| no | `/man1/zshcompctl.1` | `zshc` | 6, 10, 109 |
| no | `/.oh-my-zsh/cache` | `zsh/c` | 8, 13, 129 |

**prefix_match.** Every match scores 88.
- `fooBarbaz` / `Foo` (cs) → no match.
- `fooBarBaz` / `baz` → no match.
- `fooBarbaz` / `Foo` → 0, 3.
- `foOBarBaZ` / `foo` → 0, 3.
- `f-oBarbaz` / `f-o` → 0, 3.
- `" fooBar"` / `foo` → 1, 4.
- `" fooBar"` / `" fo"` → 0, 3.
- `"     fo"` / `foo` → no match.

**suffix_match**
- `fooBarbaz` / `Baz` (cs) → no match.
- `fooBarbaz` / `Foo` → no match.
- `fooBarbaz` / `baz` → 6, 9, 56.
- `fooBarBaZ` / `baz` → 6, 9, 76.
- `"fooBarbaz "` / `baz` → 6, 9, 56.
- `"fooBarbaz "` / `"baz "` → 6, 10, 82.

**Empty pattern** (cs, `foobar`, `""`): fuzzy → 0, 0, 0; exact → 0, 0, 0; prefix → 0, 0, 0; suffix → 6, 6, 0.

**parse_query.** `"fuz 'ex 'word' ^pre suf$ ^all$ !no Case a | b"`, rendered as `inverse? kind:text :cs?` per set, gives `[[fuzzy:fuz],[exact:ex],[boundary:word],[prefix:pre],[suffix:suf],[equal:all],[!exact:no],[fuzzy:Case:cs],[fuzzy:a, fuzzy:b]]`.

**fzf filter** over `["Fix the sidebar", "Sidebar polish", "Agents view polish", "README update"]`:

| query | result |
|---|---|
| `side pol` | `[Sidebar polish]` |
| `^side` | `[Sidebar polish]` |
| `polish$ !agents` | `[Sidebar polish]` |
| `readme \| fix` | `[Fix the sidebar, README update]` |
| `'bar` | `[Fix the sidebar, Sidebar polish]` |
| `SIDE` | `[]` |
| `""` | all four |

### 9.6 New tests for the Rust-only parts (add them)

- **Slug**:
  - `/Users/x/my repo` → `-Users-x-my-repo`;
  - a path of 300 chars → the first 200 slug chars, then `-`, then base36 of `abs(java_hash(path))`.
- **Protocol**, against a fake CLI (a script that echoes canned stream-json):
  - the argv for a session with effort `high`, model `opus`, resume `X`, mode `plan` and sandbox on matches R3 exactly;
  - the initialize line is written before the first user line;
  - a `can_use_tool` request answered with Always produces a response with `updatedPermissions` equal to the suggestions and `toolUseID`;
  - a `control_cancel_request` produces a deny;
  - an unknown subtype produces an error response.
- **Pump**:
  - canned messages `init` → `stream_event` text deltas "Hel" and "lo" → `assistant` tool_use Bash → `user` tool_result → `result` success with cost 0.5 produce items `[user, text "Hello", tool(done, output)]` plus `turn{cost: 0.5}`, followed by status idle and `claudeSession` set;
  - a second `result` with total 0.75 gives turn cost 0.25;
  - a total of 0.1 below spent gives cost 0.1.

---

## 10. Rune mapping and gaps

| Need | Approach |
|---|---|
| Background work | One tokio runtime owned by the app (C). Streams are drained on tasks that call `AppHandle::update(|s, _| s.agents.apply(item))`. Live subscriptions are tied to view lifetime: the page keeps `JoinHandle`s and aborts them on route change, which replaces Kit's "read where shown" stream closing. |
| Latest-only live queries | `follow_worktrees`, `follow_session` and `follow_subagent`: the UI stores only the latest value. `watch_terminal` must deliver every chunk; use an unbounded mpsc. |
| Sidebar, rail, panel | D1 `SidebarLayout` (rune-kit `shell::SplitView` underneath). |
| Pills, buttons, segmented | D2 primitives (rune-kit `Select`, `Button`, `SegmentedControl`). |
| Dialogs (remove, palette, close-confirm) | rune-kit `Dialog`: modal, focus trap, Esc, inert background. There is no native `confirm()`. |
| Transcript | A plain `col` with `memo(turn key, revision)` per turn. Use `virtual_rows` only if sessions get very long (`ponytail:` note). `ScrollSpec { stick_bottom: true }` gives "follow the end unless scrolled up". |
| Markdown | `rune_kit::Markdown` with `.streaming(running)`, via D5's `StreamText`. |
| Hover-only buttons | `.hover_group()` with `.group_opacity(0, 1)` is render-side, with no state re-run. Keyboard users need focus-within; give the buttons `.focusable(true)` so focus reveals them (UNVERIFIED that group opacity reacts to focus; if not, always show them at low opacity). |
| Tooltips | `.help(text)`. |
| Spinner | rune-kit `Spinner`. Pulsing dot: `rune-motion` loop, or D2's pulse helper. |
| File watching | the `notify` crate (R69); no debouncer crate, because the 300 ms settle is in `follow.rs`. |
| PTY | `portable-pty`: `native_pty_system().openpty(PtySize{rows:24, cols:80, ..})`, `CommandBuilder::new(shell).arg("-l").cwd(cwd)`, env cleared and set from R73, one blocking reader thread per terminal, `take_writer()`, `master.resize()`, `child.wait()` on a thread for the exit code. Close sends `SIGHUP` via `libc::kill(child.process_id(), SIGHUP)`; on Windows, use `ChildKiller::kill`. |
| Terminal widget | **No Rune terminal exists.** Build one on `alacritty_terminal::Term<EventProxy>` (VT parsing through its `vte`-based `ansi::Processor`, grid, scrollback, selection, modes) and render rows as `rich()` mono spans (R107). This beats raw `vte`, which would mean writing the grid, scrollback, alt screen and modes by hand. Key text: Rune's `KeyEvent` text or IME commit (UNVERIFIED field name; see `90-rune-platform-notes.md` §5 key routing). Clipboard: `tx.copy`, `tx.read_clipboard`/`.on_paste`. Measuring: `rune::text::measure`. The widget must be `.focusable(true)` and take keys before the page's shortcut handler, except Cmd chords. |
| Theme colours for the terminal | Resolve the D2 tokens `sidebar`, `fg` and `accent` to RGB from the active theme. |
| Window focus | Rune's root `.on_window_focus` (Rune answer 19), turned by D1 into `ShellEvent::FocusGained` (contracts §4.3) → `sloppy_agents::notify(main)`. |
| Window title | `tx.set_title`. |
| Fuzzy | Port `fuzzy.ts` (do **not** use `nucleo` or `Combobox` ranking: the scores must match fzf for parity). Run it inline; 50 results over hundreds of sessions is cheap. |
| xterm `minimumContrastRatio`, FitAddon | Ported in the widget (R107). |
| SDK | Replaced by `claude/*` (§6.1). |

---

## 11. Work packages

| WP | Scope | Approx LOC | Depends on |
|---|---|---|---|
| **D8-WP1** CLI control-protocol client | `claude/argv.rs`, `process.rs` and `control.rs`: R1–R11. `ClaudeProcess::spawn(opts) -> (ClaudeProcess, mpsc::Receiver<CliMessage>)`, `send_user`, `interrupt`, `set_permission_mode`, `set_model`, `apply_flag_settings`, `stop_task`, `initialize() -> InitResponse`, `close()`; a `can_use_tool` callback channel; the fake-CLI tests (§9.6) | 700 | C (spawn helpers, env, log) |
| **D8-WP2** Transcript reader | `transcript.rs` and `describe.rs`: R12–R21, the slug, `stitch`, `from_transcript`, `session_info`, `list_claude_sessions`, subagent file lookup; tests §9.1 (describe, from_transcript, stitch, subagent) and §9.6 (slug) | 700 | C, D5 `first_line` |
| **D8-WP3** Worktrees + sync | `worktrees.rs`, `sloppy-git/src/worktrees.rs` (R45–R46: same settings as `run`, R54: 60 s timeout, 16 MiB cap, unlogged), `sync.rs` and `branch.rs`: R45–R63; tests §9.1 (worktree, push) | 700 | C, D3a `git`, D7 `checkout_pull_request`, C `paths::repo_dir` |
| **D8-WP4** Watch bus + `follow_worktrees` | `watch.rs` and `follow.rs`: R68–R72, the snapshot, auto pull; tests §9.2 | 400 | WP3, WP5 (`list_sessions`, `busy_in`) |
| **D8-WP5** Session manager | `sessions.rs` and `settings.rs`: R22–R44, R64–R67, the public §3.2 fns; tests §9.1 (follow_task/background) and §9.6 (pump) | 1300 | WP1, WP2, WP3 (`add_worktree`, `branch_for`), WP6 (`open_terminal` for Setup) |
| **D8-WP6** PTY terminals | `terminals.rs`: R73–R76; tests §9.3 | 300 | C, C `paths::repo_dir` |
| **D8-WP7** Terminal widget | `ui/agents/terminal_view.rs`: R107 | 1000 | WP6 (interface only), D2 tokens |
| **D8-WP8** Fuzzy | `fuzzy.rs`: R77; tests §9.5 | 550 | none |
| **D8-WP9** Agents page | `page.rs`, `sidebar.rs`, `composer.rs`, `settings.rs`, `palette.rs` and `terminal_panel.rs`: R81–R95, R105–R106 | 1400 | WP4, WP5, WP6 interfaces, WP8, WP10 (`session_view`, `pickers`, `band`), D1 (SidebarLayout, WorktreeStrip, places), D2, D5 (AskField) |
| **D8-WP10** SessionView + steps | `steps.rs` (R78–R79, tests §9.4), `session_view.rs`, `subagent.rs`, `pickers.rs`, `band.rs`, mode helpers (R80): R96–R104 | 1100 | WP5 interface, D5 chat components, D2 |

Parallelism:
- WP1, WP2, WP3, WP6 and WP8 can start at once.
- WP7 can start at once against a stub stream.
- WP10's pure parts (`steps`, pickers, band) can start at once.
- WP5 needs WP1 and WP2. WP4 needs WP3 and the WP5 interface; it can stub `list_sessions` → `[]`.
- WP9 comes last, but can build against stub backend fns.

---

## 12. Contract notes and open questions

1. **`WorktreeSnapshot`** (`{worktrees: WorktreeStatus[], base: string | null, fetch: FetchState}`, returned by `followWorktrees`) is unnamed in TS but consumed by D1's WorktreeStrip and `+page`. **Resolved:** contracts §3.11 defines it.
2. **`Session.forkOf?: string`**: a new optional field (R33). It is persisted while a fork has not yet received its first `system/init`, and cleared afterwards. Old app files never have it; the old app ignores it if it reads a new file.
3. **Small result types** need contract names: `SendResult {busy?: number}`, `Started {id, cwd}`, `PullOutcome {stashConflicts?}`, `RebaseOutcome {conflicts?, stashConflicts?}`, and `Decision = 'allow' | 'always' | 'deny'` (`Item::Approval.decision` uses the same union). **Resolved:** all are in contracts (§3.10, §3.11), with `SendResult.busy: Option<u64>`.
4. **`Sync.conflicts` presence matters**: `Some([])` (an operation in progress with nothing unmerged) must survive serialisation. In Rust it is `Option<Vec<String>>` with `skip_serializing_if = "Option::is_none"`, never `Vec::is_empty`.
5. **`TerminalEvent`** is `{data}` or `{exit}`. In Rust, `Data` should carry `Vec<u8>` (raw PTY bytes) rather than `String`, because a chunk can split a UTF-8 sequence. The TS used node-pty's decoded strings. **Resolved:** contracts has `TerminalEvent { Data(Vec<u8>), Exit(i32) }`.
6. **Deviations from the SDK**, deliberate and documented:
   - fork is done via `--resume X --fork-session` instead of a file-level copy (R33);
   - no sidecar title file (R18);
   - no `getSessionMessages` fallback (R21);
   - no worktree-relocation filter in `list_claude_sessions` (the SDK's `OL` check drops sessions whose recorded cwd belongs to another worktree; `ponytail:` note, add it if terminal sessions show up under the wrong worktree).
7. **`CLAUDE_AGENT_SDK_VERSION=0.3.318` and `CLAUDE_CODE_ENTRYPOINT=sdk-ts`** are set so the CLI treats us as the SDK it was tested with. Open question: whether a different entrypoint (e.g. `sloppy-diff`) would change CLI behaviour. Keep `sdk-ts` for parity.
8. **The CLI protocol is not a public contract.** Pin the tested `claude` version range in the README and log `claude_code_version` from `system/init`.
9. **`get_models` per repo**: the TS cache is global (the first repo's settings sources win). Kept as is.
10. **Unlogged versus logged git**: listing, status and sync use `run` (unlogged, with the special env). Worktree add/remove, for-each-ref and `branch -D` use D3a's logged `git` with the plain env. D3a's `git` must stay exported with that behaviour.
