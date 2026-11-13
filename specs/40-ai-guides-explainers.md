# 40 — D4: AI CLI runner, jobs, guides

Crate `sloppy-ai`, with the UI in `sloppy-app/src/ui/guide/`. D5 (Ask) reuses the runner, the provider choice and the job queue.

Shared types are referenced by their TS names and defined in `02-contracts.md`: `AgentProvider`, `AgentEvent`, `AgentRun`, `Job<E>`, `Guide`, `GuideSection`, `SectionKind`, `GuideNote`, `GuideDraft`, `GuideListing`, `GuideEvent`, `DiffFile`, `Hunk`, `Commit`, `BranchInfo`, `Layout`, `Thread`, `ReviewThread`.

---

## 1. Scope

D4 covers:
- running the user's `claude` / `codex` CLI read-only and normalising both wire protocols into one `AgentEvent` stream
- choosing the provider and model
- a background job queue with replay to late watchers
- review guides: generation, storage, reconcile, UI
- the AI provider picker

**Visual explainers: not ported (user decision).** Nothing under the explainer feature is specified or built. The old app's `explainers/` folders under `GUIDES_DIR` are left on disk untouched; the Rust app never reads or deletes them.

Owned source files (all paths under `<old-app>/src/lib/`). ✅ means read in full.

| File | | Notes |
|---|---|---|
| `agent.ts` | ✅ | `AgentProvider`, `AGENT_PROVIDERS`, `isAgentProvider`, `providerLabel` |
| `agent.remote.ts` | ✅ | `getAgentProvider`, `setAgentProvider` |
| `server/agent.ts` + `agent.test.ts` | ✅ ✅ | `runAgent`, Claude and Codex adapters |
| `server/claude.ts` | ✅ | `runClaude`, `describeTool` |
| `server/provider.ts` + `provider.test.ts` | ✅ ✅ | env defaults, `modelFor` |
| `server/provider-request.ts` | ✅ | provider from the cookie |
| `server/provider-generation.test.ts` | ✅ | Codex end-to-end guide (its explainer case is excluded) |
| `server/jobs.ts` + `jobs.test.ts` | ✅ ✅ | `jobQueue`, `watchJob` |
| `server/generate.ts` + `generate.test.ts` | ✅ ✅ | guide job, prompt, schema |
| `server/guides.ts` + `guides.test.ts` | ✅ ✅ | storage, reconcile, prepare |
| `guide/types.ts`, `progress.ts`, `order.ts`, `job.svelte.ts`, `guides.remote.ts` | ✅ ×5 | |
| `components/GuideDialog.svelte`, `GuideRunning.svelte`, `GuideView.svelte`, `SavedGuides.svelte`, `AgentPicker.svelte` | ✅ ×5 | |

**Excluded (visual explainers, not ported):**
- `lib/explainer/types.ts`, `document.ts`, `document.test.ts`, `explainers.remote.ts`, `SKILL.md`, `template.html`
- `lib/server/explainers.ts`, `explainers.test.ts`
- `lib/components/ExplainerView.svelte`
- the explainer case of `provider-generation.test.ts`, the `EXPLAINER_MODEL` / `CODEX_EXPLAINER_MODEL` env vars, and the page's `view=explainer` tab (D1 drops the tab)

I also read these for their interfaces only. They are not owned by D4:
- `StepChip`, `ToolText`, `hairline/sorter.js` (D2)
- `FileDiff` props (D3b)
- `server/ask.ts` `runAgent` call site, `threads.ts` `hunkText`, `server/markdown.ts`, `lib/markdown.ts` (D5)
- `git.ts` `commitLog` / `readDiff` / `resolveStart` / `describeBranch` / `errorMessage` (D3a)
- `routes/+page.svelte` guide wiring, `+page.server.ts` `guideFor`, `layout.css` `.page-column` (D1/D2)

---

## 2. Crates and modules

```
crates/sloppy-ai/
  src/lib.rs            re-exports
  src/provider.rs       AGENT_PROVIDERS, provider_label, default_provider, provider_from_pref, model_for, get/set_agent_provider
  src/agent.rs          AgentOptions, run_agent, AgentRun, logging wrapper (Killer, StderrTail, Exited are sloppy_core::process, 02 §11)
  src/claude.rs         argv builder, stream-json → AgentEvent, describe_tool, claude_tokens
  src/codex.rs          argv builder, temp cwd + schema file, --json → AgentEvent
  src/jobs.rs           JobQueue<E>, Job<E>, JobEvent, watch_job
  src/guide/mod.rs      start_guide, get_job, cancel_job, prompt, render_diff, GUIDE_SCHEMA
  src/guide/store.rs    load/save/delete_guide, guide_ending_at, list_guides, reconcile, prepare_guide
  src/guide/progress.rs GuideProgress, apply_guide_event, KINDS, order_sections
  src/guide/api.rs      get_branch, get_range, generate_guide, follow_guide, cancel_guide, delete_saved_guide
  assets/guide-prompt.txt          (Appendix A)
crates/sloppy-app/src/ui/guide/    job.rs (GuideJob), dialog.rs, running.rs, view.rs, view_rows.rs (GuideView row host), saved.rs
crates/sloppy-app/src/ui/guide/agent_picker.rs  (AgentPicker; placed in the mode bar by D1)
```

Dependencies: `tokio` (process, io-util, sync, time, macros), `tokio-util` (CancellationToken), `futures`, `serde`, `serde_json`, `regex`, `tempfile`, `chrono`, `pathdiff`. SIGTERM goes through `sloppy_core::process::Killer`, so no direct `libc` (integrator, I7).

---

## 3. Provided interface

```rust
// ---- provider.rs ----
pub use sloppy_core::types::provider::{AGENT_PROVIDERS, provider_label};   // 02-contracts; "Claude Code" | "Codex"
pub fn default_provider() -> Result<AgentProvider>;                // env AI_PROVIDER
pub fn provider_from_pref(value: Option<&str>) -> Result<AgentProvider>;
pub enum Purpose { Guide, Ask }
pub fn model_for(p: AgentProvider, purpose: Purpose) -> Option<String>;
pub const PROVIDER_PREF: &str = "ai-provider";
pub fn get_agent_provider() -> Result<AgentProvider>;              // = old requestProvider()/getAgentProvider
pub fn set_agent_provider(p: AgentProvider) -> Result<AgentProvider>;

// ---- agent.rs ----  (used by D5 ask)
pub struct AgentOptions {
    pub provider: AgentProvider,
    pub cwd: PathBuf,
    pub root: PathBuf,
    pub dirs: Vec<PathBuf>,
    pub input: String,
    pub system: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,         // Claude only
    pub resume: Option<String>,
    pub schema: Option<&'static str>,   // minified JSON, Appendix C
    pub thinking: bool,                 // Claude only
    pub cancel: CancellationToken,      // old AbortSignal
    pub on_spawn_error: Box<dyn FnOnce(std::io::Error) + Send>,
}
pub async fn run_agent(o: AgentOptions) -> Result<AgentRun>;
pub struct AgentRun {
    pub events: AgentEvents,  // impl Stream<Item = AgentEvent>; Drop kills the child if still running
    pub child: Killer,        // Clone; kill() = SIGTERM once, no-op after exit
    pub stderr: StderrTail,   // Clone; get() -> last 2000 chars of stderr
    pub exited: Exited,       // Clone; async wait() -> Option<i32> (None = could not start / killed by signal)
}
pub fn describe_tool(name: &str, input: &serde_json::Value, root: &str) -> String;

// ---- jobs.rs ----  (used by D5 ask)
pub trait JobEvent: Clone + Send + Sync + 'static {
    fn is_final(&self) -> bool;               // type == done | error
    fn failed(message: String) -> Self;       // { type: 'error', message }
}
pub struct JobQueue<E> { /* name, Mutex<HashMap<String, Arc<Job<E>>>> */ }
impl<E: JobEvent> JobQueue<E> {
    pub fn new(name: &'static str) -> Self;   // held in a `static LazyLock`
    pub fn get(&self, key: &str) -> Option<Arc<Job<E>>>;
    pub fn start<F>(&'static self, key: String, run: F) -> Arc<Job<E>>
        where F: FnOnce(Arc<Job<E>>) -> BoxFuture<'static, Result<()>> + Send + 'static;
    pub fn emit(&'static self, job: &Arc<Job<E>>, event: E);
    pub fn cancel(&self, key: &str);
}
impl<E> Job<E> {
    pub key: String; pub stop: CancellationToken;
    pub fn finished(&self) -> bool;
    pub fn events(&self) -> Vec<E>;
    pub fn set_child(&self, k: Killer);
    pub fn listen(&self, f: Arc<dyn Fn(&E) + Send + Sync>) -> u64;  // synchronous, called inside emit
    pub fn unlisten(&self, id: u64);
    pub fn listener_count(&self) -> usize;
}
pub fn watch_job<E: JobEvent, S: Clone + Send + 'static>(
    job: Arc<Job<E>>, fold: fn(S, &E) -> S, init: S, cancel: CancellationToken,
) -> impl Stream<Item = S> + Send;

// ---- guide ----  (old guides.remote.ts; consumed by D1 page and ui/guide)
pub enum BranchStatus { Ready(BranchInfo), NoUnpushedCommits { name: String } }
pub async fn get_branch(repo: &str, branch: &str) -> Result<BranchStatus>;
pub struct RangeInfo { pub start: String, pub stop: String, pub commits: Vec<Commit>, pub has_guide: bool, pub running: bool }
pub async fn get_range(repo: &str, start: &str, stop: &str) -> Result<RangeInfo>;
pub struct GuideRange { pub repo: String, pub start: String, pub stop: String }
pub async fn generate_guide(repo: &str, start: &str, stop: &str, pr: Option<u64>) -> Result<GuideRange>;
pub fn follow_guide(repo: &str, start: &str, stop: &str, cancel: CancellationToken)
    -> Result<impl Stream<Item = GuideProgress>>;                 // Err NotFound when no job
pub fn cancel_guide(repo: &str, start: &str, stop: &str);
pub async fn delete_saved_guide(repo: &str, start: &str, stop: &str) -> Result<()>;
// storage, used by D1's page load and D5's ask
pub async fn load_guide(root: &str, start: &str, stop: &str) -> Option<Guide>;
pub async fn save_guide(g: &Guide) -> Result<()>;
pub async fn delete_guide(root: &str, start: &str, stop: &str) -> Result<()>;
pub async fn guide_ending_at(root: &str, tips: &[String]) -> Option<Guide>;
pub async fn list_guides() -> Vec<GuideListing>;
pub fn reconcile(draft: &GuideDraft, files: &[DiffFile]) -> Vec<GuideSection>;
pub fn prepare_guide(g: Guide, files: &[DiffFile]) -> Guide;
pub use sloppy_core::types::guide::{KINDS, order_sections};   // defined in 02-contracts (C-WP3), re-exported
pub fn start_guide(root: &str, start: &str, stop: &str, pr: Option<u64>, provider: AgentProvider) -> Arc<Job<GuideEvent>>;
pub fn get_job(root: &str, start: &str, stop: &str) -> Option<Arc<Job<GuideEvent>>>;
pub fn cancel_job(root: &str, start: &str, stop: &str);

// ---- UI (sloppy-app) ----
ui::guide::GuideJob          // the guideJob store, one per window state
ui::guide::open_if_still(..) // §D4-R59
ui::guide::guide_dialog(..), guide_running(..), guide_view(..), saved_guides(..), agent_picker(..)
```

`generate_guide` reads the provider itself with `get_agent_provider()` at call time, the way the old `requestProvider()` did. The choice is captured before the job runs in the background.

---

## 4. Consumed interface

| From | Name | Use |
|---|---|---|
| C `02-contracts.md` | `Prefs` (`get/set` string by key), `Error` (incl. `NotFound`, `BadRequest(msg)`), env access, `paths::{guides_dir, repo_dir}`, `log(scope, msg)`, tokio runtime handle | everything |
| D3a `30-diff-engine.md` | `sloppy_git::{repo_root, resolve_start, resolve_commit, commits_in_range, commit_log, read_diff, describe_branch, default_branch, NoUnpushedCommits error, error_message}`, `sloppy_diff::{parse_diff, line_stats, columns_of}` | guide inputs |
| D5 `50-ask.md` | `sloppy_diff::hunk_text(hunk, max_lines: Option<usize>)`, `async sloppy_gh::pr_context_of(root: &str, number: u64) -> String` (both specified by D5, placed outside sloppy-ask so sloppy-ai doesn't depend on it, 04 §10 G1), `chat::markdown(md, MarkdownOpts)` (the one renderer: no raw HTML, no images, links open externally, fenced code highlighted) | prompt, section rationale |
| D7 `70-pr.md` | `check_pr_number(value: &str) -> Result<u64>` ("Invalid pull request number: X") | pr argument |
| D1 `10-shell.md` | `Location` / `Shell::navigate`, `invalidate_all(s, b) -> ReloadDone` (old `invalidateAll`), `typing(s, tx)`, `HEADER = 92`, `sidebar_layout(s, SidebarProps)` (aside, rail, toolbar, panel slots), `diff_width(layout, chars, char_px)`, `ref_picker`, `commit_list`, `current_index` / `ScrollSpy`, `AppState.modal_depth` (the old modal helper, D1 note 9) | UI |
| C `02-contracts.md` | `same_sha`, `time_ago`, `repo_name` (sloppy-core) | UI |
| D2 `20-visual.md` | tokens, `Button` (variants solid/ghost/danger, sizes sm/lg, icon, pressed), `SegmentedControl`, `PillSelect`, `StatusBadge`, `StepChip`, `ToolText`, `FileIcon`, the hairline `sorter` figure | UI |
| D3b `31-diff-viewer.md` | `FileDiff` builder (props `only, also, reviewed(bool, on), notes, anchor, href, in_section, floating, layout, virtualize, threads, review, section, remember`) and its host API: `rows()`, `estimate()`, `build_row()`, `header(.., overlay)`, `content_width(ch)`, `sticky_inset()`, `find_source()`; `DiffViewState::index(host)` / `RowIndex`; host duties of D3b-R24 (`scroll_xy`, `min_w(content_width)`, pinned chrome), D3b-R27 (one `virtual_rows` list) and D3b-R30 (`on_visible_rows` top-file tracking, overlay sticky header) | GuideView (§7.5) |
| D5 | `Threads::in_(hunks) -> Vec<&Thread>` (D5-R50), `Threads::live` | GuideView sidebar counts |

---

## 5. Local data models

```rust
pub struct GuideProgress { pub status: Option<String>, pub tools: Vec<String>,
                           pub done: Option<(String, String)>, pub error: Option<String> }   // TS GuideProgress
pub fn start_progress() -> GuideProgress { status: None, tools: vec![], .. }

// claude adapter
type ClaudeMessage = serde_json::Value;   // untyped, pick fields by name

// codex adapter state
struct CodexState { session_id: Option<String>, failure: Option<String>, diagnostic: Option<String>,
                    completed: bool, context_tokens: Option<u64>, final_text: String,
                    streamed: HashMap<String, String>, finished: HashSet<String>, tools: HashSet<String> }

// UI
pub struct GuideJob { repo, start, stop: String, commits: usize, progress: Option<GuideProgress>,
                      running: bool, done: bool, failure: String, follow: u64 /* token */ }
pub struct Step { n: usize, title: String, href: String /* anchor key */, done: bool }  // StepChip props (D2)
```

---

## 6. Behaviour

### 6.1 Provider and model

- **D4-R1** `default_provider()` reads env `AI_PROVIDER`. Empty or unset means `claude`. `claude` and `codex` are valid. Anything else is `Err("AI_PROVIDER must be claude or codex")`.
- **D4-R2** `provider_from_pref(v)`: a valid `v` wins. Otherwise use `default_provider()`, which may be an Err.
- **D4-R3** The pref replaces the `ai-provider` cookie:
  - It is stored under the `Prefs` key `ai-provider` as `"claude"` or `"codex"`.
  - `get_agent_provider()` = `provider_from_pref(prefs.get("ai-provider"))`.
  - `set_agent_provider(p)` writes it and returns `p`.
  - The old remote validated input with `400 "Choose Claude Code or Codex"`. Rust's enum makes that impossible, except when a string from the UI is parsed. Use the same message there.
- **D4-R4** `model_for(provider, purpose)` reads env each call. Empty counts as unset.

  | provider | guide | ask |
  |---|---|---|
  | claude | `GUIDE_MODEL` | `ASK_MODEL` |
  | codex | `CODEX_GUIDE_MODEL` ‖ `CODEX_MODEL` | `CODEX_ASK_MODEL` ‖ `CODEX_MODEL` |

  Claude-only variables must never reach Codex. The explainer purpose and its `EXPLAINER_MODEL` / `CODEX_EXPLAINER_MODEL` variables are gone with the feature.
- **D4-R5** `provider_label`: `codex` → `Codex`, otherwise `Claude Code`.

### 6.2 Runner, common

- **D4-R6** `run_agent` first checks `cancel`. If it is already cancelled, return `Err("Generation cancelled")` without spawning.
- **D4-R7** It logs `log(provider, "starting{ <model>}{, resumed,} in <root>")`:
  - ` <model>` appears only when `model` is set.
  - `, resumed,` appears only when `resume` is set.

  When the child exits it logs `exited with code <code|null> after <secs, 1 decimal>s`. The event stream is wrapped so it also logs:
  - each `content` tool block text
  - on `result`: `failed: <error>`, or `done` plus ` $<sessionCost to 3 decimals>` when a cost exists

  `log` truncates the message to 300 chars plus `…`, and is silent under tests (that is C's `log`).
- **D4-R8** **Stdin delivery.** Write the full prompt to the child's stdin from a separate task, then close it. Do this concurrently with reading stdout, because prompts reach about 1 MB and doing it in sequence would deadlock. Swallow `BrokenPipe` and every other stdin write error: a CLI that quits early (bad flag, not signed in) must produce a reported exit, not a crash.
- **D4-R9** **Stdout** is read line by line. A line that does not parse as JSON, or parses to a non-object (`null`, a number), is skipped.
- **D4-R10** **Stderr** keeps only the last 2000 chars. Append each chunk, then keep the tail, cutting on a char boundary.
- **D4-R11** **Kill** sends `SIGTERM` (`libc::kill(pid, SIGTERM)`), matching Node `child.kill()`. Do not use tokio `start_kill`, which sends SIGKILL. Kill is idempotent and a no-op once the child has exited. Cancelling `cancel` after spawn kills the child. If it was already cancelled during setup, kill right after spawn.
- **D4-R12** **Spawn failure** (ENOENT and similar):
  - call `on_spawn_error(err)` exactly once
  - `exited` resolves `None`
  - the event stream ends; for Codex it first yields the final `result`, see R27
  - `run_agent` itself still returns `Ok`

  For the Claude path, `run_agent` returns `Ok` and the stream is empty. Exit code mapping: `ExitStatus::code()`, so `None` when killed by a signal (Node `close` reports `null` then).
- **D4-R13** **No timeouts.** No runner, job or call site has a wall-clock limit. A run ends on its own exit, on cancel, or when the consumer drops the stream.
- **D4-R72** **Pure parsers.** Keep the wire-protocol logic free of processes, so the golden tests in §9.1 and §9.2 run on plain lines:

  ```rust
  pub struct ClaudeParser { root: PathBuf }
  impl ClaudeParser { pub fn line(&mut self, line: &str) -> Vec<AgentEvent>; }        // R9 + R16–R19
  pub struct CodexParser { state: CodexState, model: Option<String> }
  impl CodexParser {
      pub fn line(&mut self, line: &str) -> Vec<AgentEvent>;                         // R25–R26
      pub fn finish(self, code: Option<i32>, stderr: &str, cancelled: bool,
                    schema: bool) -> Option<AgentEvent>;                              // R27; None when cancelled
  }
  ```

  The process tests (C1–C15, L1–L2) then only cover argv, stdin, env, cwd, exit, cleanup and kill.
- **D4-R73** **Process plumbing** (both adapters):
  1. `Command::new(bin).args(argv).current_dir(cwd).envs(..).stdin(piped).stdout(piped).stderr(piped).spawn()`.
     - On `Err(e)`: call `on_spawn_error(e)`, resolve `exited` to `None`, and return an `AgentRun` whose stream is empty (Claude) or holds only the R27 final `result` (Codex, `code = None`).
     - In either case, run the Codex temp-dir cleanup before resolving `exited`.
  2. Spawn three tasks:
     - **stdin writer**: write all of `input`, then drop the handle; ignore every error.
     - **stderr reader**: append into `StderrTail` (R10).
     - **waiter**: `child.wait()`, then the Codex cleanup, then publish the code to `Exited` (a `tokio::sync::watch<Option<Option<i32>>>`).
  3. `AgentEvents` reads stdout lines (`BufReader::lines`, lossy UTF-8) and feeds the parser.
     - At EOF, Codex awaits `exited` and yields `finish(..)`.
     - Its `Drop` calls `Killer::kill()` if `exited` has not resolved.
  4. `Killer` holds the pid and an `AtomicBool` `exited` flag set by the waiter, so a recycled pid is never signalled.
  5. Cancellation: one task does `cancel.cancelled().await` then `killer.kill()`. It is aborted when the waiter finishes.

### 6.3 Claude adapter

- **D4-R14** Binary: env `CLAUDE_BIN` if non-empty, else `claude` from `PATH`. `PATH` is the login-shell `PATH` that D1 sets up at startup.
  - cwd = `options.cwd`
  - env = the whole process env plus `CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD=1`
  - stdio: all three piped
- **D4-R15** Exact argv, in this order:

  ```
  -p --verbose --output-format stream-json --include-partial-messages
  --add-dir <d1> [--add-dir <d2> ...]          # d = unique([root, ...dirs]), first occurrence order
  --tools Read,Grep,Glob --allowedTools Read,Grep,Glob
  --disallowedTools Bash,Edit,Write,NotebookEdit,WebFetch,WebSearch
  --strict-mcp-config --setting-sources project
  [--append-system-prompt <system>]            # system set
  [--thinking-display summarized]              # thinking == true
  [--model <model>]
  [--effort <effort>]
  [--resume <resume>]
  [--json-schema <schema JSON string>]         # exactly the Appendix C string
  ```

  `dirs` are compared as strings for uniqueness, the way JS `Set` does.
- **D4-R16** **Message → `AgentEvent` mapping**, in stream order:

  | Line | Yields |
  |---|---|
  | `type=system, subtype=init` | `init { sessionId: session_id, model }` |
  | `type=system, subtype=thinking_tokens` | `thinking_tokens { tokens: estimated_tokens ?? 0 }` |
  | `type=stream_event`, `event.type=content_block_delta`, `delta.type=thinking_delta`, `delta.thinking` non-empty | `delta { channel: thinking, text }` |
  | same with `delta.type=text_delta`, `delta.text` non-empty | `delta { channel: text, text }` |
  | any other `stream_event` (message_start, content_block_start/stop, signature_delta, input_json_delta, …) | nothing |
  | `type=assistant` | `content { blocks, contextTokens: claude_tokens(message.usage) }`, **also when `blocks` is empty** |
  | `type=result` | `result { … }`, see R18 |
  | every other type (`user`, `system` with another subtype, `rate_limit_event`, …) | nothing |

  The blocks of an `assistant` message come from `message.content[]`:
  - `thinking` with non-empty `.thinking` → `{thinking, text}`
  - `text` with non-empty `.text` → `{text, text}`
  - `tool_use` → `{tool, describe_tool(name, input, root)}`
  - other block types are skipped
- **D4-R17** `claude_tokens(usage)`:
  - `None` if usage is missing, or if none of `input_tokens`, `cache_read_input_tokens`, `cache_creation_input_tokens`, `output_tokens` is a number
  - otherwise the sum of those four, with missing ones counting as 0
- **D4-R18** A `result` line yields `result` with these fields:
  - `text`: `result` if it is a string
  - `structured`: `structured_output` (any JSON)
  - `sessionId`: `session_id`
  - `sessionCost`: `total_cost_usd`
  - `thinkingTokens`: `usage.output_tokens_details.thinking_tokens`
  - `contextTokens`: `claude_tokens(usage)`
  - `error`: if `is_error` is truthy, the string of `result` if it is truthy, else `"Claude stopped (<subtype>)"`

  `turnCost` is never set by either adapter.
- **D4-R19** `describe_tool(name, input, root)`:
  - `Read` → `"Reading " + rel(input.file_path)`
  - `Grep` → `"Searching for " + input.pattern`
  - `Glob` → `"Looking for " + input.pattern`
  - otherwise `name`

  `rel(p)` is `""` when p is missing or empty. Otherwise it is Node `path.relative(root, p)`, or `"."` when that is empty. Both paths are made absolute against the process cwd first, and the result may start with `../`. Use `pathdiff::diff_paths`. A missing `pattern` renders as the literal `undefined`, as JS does.
- **D4-R20** The Claude stream has no abort special case. Killing the child closes stdout, and the stream just ends without a `result`.

### 6.4 Codex adapter

- **D4-R21** **Setup.**
  1. Create a temporary directory with prefix `sloppy-diff-codex-` under the OS temp dir.
  2. If `schema` is set, write it to `<tmp>/output-schema.json`, create-new only (`wx`).
  3. Check `cancel` again. If cancelled, remove the dir and return `Err("Generation cancelled")` without spawning (test: "does not spawn after cancellation during asynchronous setup").
  4. Spawn env `CODEX_BIN` if non-empty, else `codex`, with cwd = the temp dir, so no `.codex` config, hooks or plugins load from the reviewed repo. Env is the process env unchanged.

  Any setup error removes the temp dir before returning `Err`.
- **D4-R22** Exact argv:

  ```
  --no-daemon exec [resume] --json --skip-git-repo-check --ignore-user-config --ignore-rules
  -c sandbox_mode="read-only" -c approval_policy="never" -c sandbox_workspace_write.network_access=false
  -c web_search="disabled" -c mcp_servers={}
  --disable apps --disable hooks --disable plugins
  [--model <model>] [--output-schema <tmp>/output-schema.json] [<resume id>] -
  ```

  - `resume` appears after `exec` only when `resume` is set, with the id as the second-last argument.
  - The `-c` values are passed literally, quotes included.
  - Never `--add-dir`, never anything containing `bypass`.
  - `effort` and `thinking` are ignored for Codex.
- **D4-R23** **Stdin** = `[system, PREAMBLE, input]`, dropping empty and missing parts, joined with `"\n\n"`. PREAMBLE is exactly:

  `You are reviewing source code read-only. The repository is <J(root)>. Read source and context from these absolute directories as needed: <J(d1)>, <J(d2)>…. Do not modify files, execute project scripts, access the network, or use external services.`

  - `J` = JSON string encoding (`serde_json::to_string`).
  - The `d` list is `unique([root, cwd, ...dirs])`, where `cwd` is `options.cwd`, not the temp dir.
  - The list is joined with `", "`.
- **D4-R24** **Exit and cleanup.** `exited` resolves only after the temp dir has been removed recursively. Errors are ignored. A spawn error claims the result as `None` first, so a later close cannot race it. Dropping the event stream early kills the child if it is still running. The dir is then removed when it exits (test: "stopping iteration also terminates the child…").
- **D4-R25** **Line handling** (state from §5):

  | Line `type` | Effect |
  |---|---|
  | `thread.started` | `session_id = thread_id`; yield `init { sessionId, model: options.model }` |
  | `turn.failed` | `failure = error_text(error) ‖ message ‖ "Codex could not complete the turn"` (last one wins) |
  | `error` | `diagnostic = ` same expression. A transport diagnostic can precede a successful reconnect. |
  | `turn.completed` | `completed = true`; `diagnostic = None`; if `usage` is present: `context_tokens = input_tokens + output_tokens`, missing = 0. Do not add `cached_input_tokens`, which is already included. |
  | starts with `item.` and has `item` | see R26 |
  | anything else (`turn.started`, …) | nothing |

  `error_text(v)`: a string gives itself. An object with `message` gives `message` as a string. Anything else gives `None`. An empty string counts as missing for `‖`.
- **D4-R26** **Items.** `id = item.id`, or else `"<item.type>:<item.text ‖ item.command ‖ ''>"`. Missing parts become `undefined` in JS: render a missing type as `undefined`.
  - **`reasoning` / `agent_message`.** If `text` is not a string, skip the line. Otherwise:
    - channel = `thinking` for `reasoning`, else `text`
    - `previous = streamed[id] ‖ ""`
    - `addition = text.starts_with(previous) ? text[previous.len()..] : ""`
    - a non-empty addition yields `delta { channel, text: addition }`
    - then `streamed[id] = text`
    - on `item.completed` with `id` not yet in `finished`: add it. If `text` is non-empty, yield `content { blocks: [{type: channel, text}] }`, with no contextTokens. If channel = text, set `final_text = text`. The schema constrains only the last agent message.
  - **`command_execution` / `mcp_tool_call`** with `id` not yet in `tools`, on any `item.*` event (so the first sighting, usually `item.started`):
    - add the id
    - `final_text = ""`
    - yield `content { blocks: [{tool, text}] }`, where `text` is `"Running " + (command ‖ "read-only command")` for commands, or `"Using " + (server ‖ "tool") + (tool ? ": " + tool : "")`
  - Other item types (`file_change`, `todo_list`, `web_search`, …) are ignored.
- **D4-R27** **End of stdout.**
  1. Await `exited`. If `cancel` is cancelled, end without a `result` (test: "cancels a running process" → events `[]`).
  2. Set `text = final_text`.
  3. If there is no failure and `code != Some(0)`: `failure = diagnostic ‖ stderr.trim() ‖ "Codex exited with code <code> before finishing"`, where `<code>` is `null` for `None`.
  4. If there is still no failure and (`!completed` or `text.trim()` is empty): `failure = diagnostic ‖ stderr.trim() ‖ "Codex stopped without a final response"`.
  5. If there is no failure and `schema` is set: `structured = serde_json::from_str(text)`. On error, `failure = "Codex returned an invalid structured response"`.
  6. Yield `result { text, structured, sessionId, contextTokens, error: failure }`. There is never `sessionCost` or `thinkingTokens`.

### 6.5 Call-site variants

| Caller | cwd | root | dirs | system | schema | model | effort | resume | thinking |
|---|---|---|---|---|---|---|---|---|---|
| guide (D4) | repo root | repo root | — | — | GUIDE_SCHEMA | `model_for(p, Guide)` | — | — | false |
| ask (D5, `ask.ts`) | `repo_dir(root)/sessions` | repo root | extra folders | D5's `SYSTEM` | — | picked model unless `default`, else `model_for(p, Ask)` | picked effort unless `default` | prior session id | per thread |

Example for a Claude guide with `GUIDE_MODEL=opus`:

`claude -p --verbose --output-format stream-json --include-partial-messages --add-dir /r --tools Read,Grep,Glob --allowedTools Read,Grep,Glob --disallowedTools Bash,Edit,Write,NotebookEdit,WebFetch,WebSearch --strict-mcp-config --setting-sources project --model opus --json-schema {"type":"object",…}`

Every caller sets `cancel = job.stop`. Every caller's `on_spawn_error` emits a job error `"Couldn't start <label>: <io error message>"`.

### 6.6 Job queue

- **D4-R28** There is one `JobQueue` per kind: `guides` (D4) and `ask` (D5). Each is a process-wide `static LazyLock`. The old `globalThis` store existed only for dev-server HMR, so it is not needed.
- **D4-R29** `start(key, run)`:
  - If a job is under `key` and not finished, return it (dedupe).
  - Otherwise create `Job { events: [], listeners: [], finished: false, child: None, stop: new token }`, insert it, replacing a finished one, and `tokio::spawn` the run.
  - If the run returns `Err(e)`: kill `job.child` if set, then `emit(job, failed(error_message(e)))`. `error_message` is git stderr trimmed with a leading `fatal: ` stripped, else the error's message.

  `start` returns immediately.
- **D4-R30** `emit(job, e)`:
  1. Ignored if the job is finished.
  2. Under the lock: push `e`. If `e.is_final()`: set `finished`, cancel `job.stop`, and spawn a 5-minute timer (`KEEP_FINISHED = 300 s`). When it fires, it removes the job from the map only if the map still holds this same `Arc` (`Arc::ptr_eq`).
  3. Release the lock, then call every listener synchronously with `&e`. Listeners may call `cancel`, which must not deadlock (test J8: cancel from a `tool` listener, then the result already queued in the same output must be ignored).
- **D4-R31** `cancel(key)`: if the job exists and is not finished, kill the child and `emit(failed("Cancelled"))`.
- **D4-R32** Retired. It was `commit()`, the atomic finished-check plus rename that only the explainer save needed.
- **D4-R33** `watch_job(job, fold, init, cancel)` is a stream of states:

  ```
  state = init; folded = 0
  register listener → notify (tokio::sync::Notify, notify_one so a wake before await isn't lost)
  loop:
      fold every event from `folded` to job.events.len() into state
      yield state.clone()
      if job.finished || cancel.is_cancelled(): break
      if folded == events.len(): select! { notify.notified(), cancel.cancelled() }; sleep(BATCH = 50 ms)
  on end or drop: remove the listener
  ```

  - A finished job yields exactly one state.
  - Bursts within 50 ms are folded into one yield.
  - Yields are clones, so later folds do not mutate what was sent.
  - A cancelled watch yields the current state once, then ends with 0 listeners left.
- **D4-R34** `follow_*` maps the UI's lifetime to `cancel`. The UI drops the stream or cancels the token when the view goes away. The old `follow: uuid` parameter only keyed the HTTP stream and is dropped in Rust.

### 6.7 Guide generation (`generate.ts`)

- **D4-R35** The job key is `"<root>\0<start>..<stop>"`, with start and stop as resolved short shas. `start_guide` = `GUIDES.start(key, run)`.
- **D4-R36** `run(job, root, start, stop, pr, provider)`:
  1. `emit status "Reading commits and diff"`.
  2. Run these concurrently:
     - `commit_log(root, start, stop)`, which is `git log --reverse --format=commit %h%n%s%n%n%b --stat=100 <range> --`
     - `read_diff(root, start, stop)`
     - `pr_context_of(root, check_pr_number(&pr.to_string())?)` when pr is set, else `""`
  3. If the job is finished (cancelled while reading), return `Ok`. The CLI never starts (test).
  4. `files = parse_diff(patch)`. If every file has 0 hunks: `Err("There are no content changes to guide in this range.")`.
  5. `label = provider_label(p)`, `selected = model_for(p, Guide)`.
  6. `run_agent` per the §6.5 guide row, with `input = prompt(start, stop, log, files, context)`.
  7. `job.set_child(agent.child)`. If the job is now finished, kill it and return.
  8. `emit status "Starting <label>"`. Set `model = selected ‖ "default"`.
  9. For each event, in order. First, if the job is finished, return; this drops the stream, which kills the child.
     - `init`: `model = event.model ?? model`, then `emit status "<label> is reviewing the change (<model>)"`.
     - `content`: for each `tool` block, `emit tool <text>`.
     - `result`: `draft = structured` deserialised as `GuideDraft`, with section `commits` and `notes` defaulting to `[]`.
       - If `error` is set, or `structured` is missing, or it does not deserialise: `Err(error ‖ "<label> stopped without a guide")`.
       - Otherwise `emit status "Writing the guide"` and build the `Guide`:
         - `version: 1`
         - `repo: root`, `start`, `stop`
         - `createdAt`: now as ISO-8601 UTC with milliseconds (`2026-11-07T14:48:00.123Z`)
         - `model`, `provider`
         - `title`, `summary`
         - `sections: reconcile(draft, files)`
       - Then `save_guide`, `emit done {start, stop}`, kill the child (don't wait on hooks keeping it alive), and return.
  10. After the stream ends: `code = exited.wait()`. If the job is not finished: `Err(stderr.trim() ‖ "<label> exited with code <code|null> before finishing")`.
- **D4-R74** **Event sequence golden.** For a Claude stub printing init (model `stub`), an assistant `tool_use Read <root>/a.ts`, then a successful result, the job's events are exactly:
  1. `status "Reading commits and diff"`
  2. `status "Starting Claude Code"`
  3. `status "Claude Code is reviewing the change (stub)"`
  4. `tool "Reading a.ts"`
  5. `status "Writing the guide"`
  6. `done {start, stop}`

  For Codex, step 3 reads `Codex is reviewing the change (<CODEX model or "default">)`, because the Codex `init` carries `options.model`, falling back to `model = selected ‖ "default"`. When `event.model` is None, the old value is kept.
- **D4-R37** `prompt(start, stop, log, files, pr)` is Appendix A, with `{log}` = `log.trim()` and `{diff}` = `render_diff(files)`.
- **D4-R38** `render_diff(files)`:
  - `full` = each file rendered with no line limit, joined with `"\n\n"`.
  - If `full` has a UTF-16 length (`encode_utf16().count()`) of at most `MAX_DIFF_CHARS = 400_000`, use it.
  - Otherwise render every file with `SHORT_HUNK_LINES = 30`.

  `render_file(f, max)`:
  - `path` = `"<oldPath> → <newPath>"` when they differ, else `newPath`
  - `head` = `"### <path> (<status>)"`, where status is the `FileStatus` string
  - binary → `head + "\nbinary file"`
  - else `[head, "[<hunk.id>] " + hunk_text(hunk, max) …]` joined with `"\n"`; a file with no hunks is just `head`

  `hunk_text` (D5) is `header + "\n" + lines.take(max).map(marker+text).join("\n")`, plus `"… <n> more lines, read the file to see them"` when truncated. Markers are `+`, `-` and space.
- **D4-R39** `get_job` and `cancel_job` map onto the queue. The guide job key does **not** validate shas (the API resolves them through git first).

### 6.8 Guide storage (`guides.ts`)

- **D4-R40** Paths:
  - `guides_dir()` = absolute(env `GUIDES_DIR` ‖ `<process cwd>/.guides`)
  - `repo_dir(root)` = `guides_dir()/<root with every UTF-16 unit outside [a-zA-Z0-9] replaced by "-">`. Non-ASCII chars become `len_utf16()` dashes.
  - guide file: `repo_dir(root)/<start>..<stop>.json`

  Both live in C's `paths`. They are restated here because D4 defines them.
- **D4-R41** `load_guide`: read and parse the file. Any error gives `None`. There is no validation.
- **D4-R42** `save_guide`: `mkdir -p repo_dir`, then write pretty JSON indented with **one tab** (`PrettyFormatter::with_indent(b"\t")`). There is no trailing newline. It is not atomic and does not check cancellation (same as today).
- **D4-R43** `delete_guide`: both shas must match `^[0-9a-f]{4,64}$`, else `Err("Invalid commit: <sha>")`. Then remove the file, ignoring a missing one.
- **D4-R44** `guide_ending_at(root, tips)`:
  1. List `repo_dir(root)`; a missing dir means `[]`.
  2. Keep names matching `^([0-9a-f]+)\.\.([0-9a-f]+)\.json$`, **sorted ascending** for determinism (Node's readdir order).
  3. For each tip in order: take the first range whose stop is a prefix of the tip (`tip.starts_with(stop)`), and return `load_guide` of it.
  4. If no tip matches: `None`.
- **D4-R45** `list_guides()`:
  - for every entry in `guides_dir()`, every `*.json` directly inside, not recursing (`threads/`, `sessions/`, `agent-sessions/` and the old app's `explainers/` are subdirs)
  - parse each one into a listing `{repo, title, start, stop, createdAt, sections: sections.len()}`
  - skip any that fail, missing fields included; `worktree-scripts.json` fails this way
  - sort by `createdAt` descending (string compare)
- **D4-R46** `reconcile(draft, files)`:

  ```
  known   = every hunk id in files
  claimed = {}
  for (i, s) in draft.sections:
      hunks = s.hunks.filter(id ∈ known && id ∉ claimed); claimed += hunks
      section = { ...s, id: "s{i+1}", hunks, notes: s.notes.filter(n.hunk ∈ hunks), commits: s.commits }
  drop sections with no hunks      // numbering still counts them: ids keep the draft index
  rest = file-order hunk ids not claimed
  if rest non-empty: push { id: "other", title: "Other changes", kind: chore,
       rationale: "Changes the guide did not place in a section.", commits: [], hunks: rest, notes: [] }
  ```

  `changed` and `html` from a stored section are carried through the spread unchanged.
- **D4-R47** `prepare_guide(guide, files)`:

  ```
  stored  = map "s{i+1}" → guide.sections[i].hunks.join(" ")      // by stored index, dropped ones included
  sections = reconcile(guide as draft, files)
  kept    = map id → hunks.join(" ")
  each section.changed = stored.get(id) != Some(hunks.join(" "))  // "other" is never in stored → always true
  guide.changed = count of stored entries whose kept value differs (missing counts as different)
  ```

  The old code also rendered `html` and `summaryHtml` here. In Rust the UI renders `rationale` and `summary` markdown directly through D5's markdown widget, so those fields are not computed (see §12).
- **D4-R48** `KINDS = [(Core,"Core"), (Supporting,"Supporting"), (Chore,"Chores")]`. `order_sections` = a stable filter per kind in that order.
- **D4-R49** `GuideProgress` fold (`apply_guide_event`, in place):
  - `status` sets `status`
  - `tool` pushes to `tools`
  - `done` sets `done`
  - `error` sets `error`

### 6.9 Guide API (old `guides.remote.ts`)

All of these turn underlying errors into `Error::BadRequest(error_message(e))`, so the UI shows git's own words.

- **D4-R50** `get_branch(repo, branch)`: `root = repo_root(repo)`, then `describe_branch(root, branch, default_branch(root))`.
  - Ok → `Ready(info)`
  - the git error `NoUnpushedCommits` → `NoUnpushedCommits { name: branch }`
  - any other error → Err
- **D4-R51** `get_range(repo, start, stop)`:
  1. `root = repo_root(repo)`, then `resolve_start(root, start)` and `resolve_commit(root, stop)` concurrently.
  2. Then, concurrently, `commits_in_range(root, s, t)` and `load_guide(root, s, t)`.
  3. Return `{start: s, stop: t, commits, has_guide: guide.is_some(), running: job exists && !finished}`.
- **D4-R52** `generate_guide(repo, start, stop, pr)`: resolve as in R51, then `start_guide(root, s, t, pr, get_agent_provider()?)`. It returns `{repo: root, start: s, stop: t}` without waiting for the job.
- **D4-R53** `follow_guide(repo, start, stop, cancel)`: the args are the already resolved range plus the **root**. If there is no job: `Err(NotFound("No guide is being generated for this range"))`. Otherwise `watch_job(job, apply_guide_event, start_progress(), cancel)`.
- **D4-R54** `cancel_guide` calls `cancel_job`. `delete_saved_guide` calls `delete_guide`, against the repo the guide was saved for, which may no longer exist.

### 6.10 GuideJob store (old `job.svelte.ts`, UI side)

- **D4-R55** There is one `GuideJob` in window state. It survives the dialog closing and page navigation, and is shown as progress on the guide tab and as a spinner on the Guides button.
- **D4-R56** `generate(request{repo,start,stop,pr}, resolved{start,stop,commits}, ondone)`:
  1. `follow = 0`.
  2. Set `repo = request.repo`, plus `start`, `stop` and `commits` from `resolved`.
  3. `reset()`.
  4. Spawn `generate_guide`. On Ok(`started`): `follow({repo: request.repo, start: started.start, stop: started.stop}, resolved.commits, ondone)`. On Err: `failure = message`, `running = false`.

  `repo` stays `request.repo`, not the root, so `covers()` compares against the page's repo.
- **D4-R57** `follow(range, commits, ondone)`:
  1. `token = next u64`, `self.follow = token`.
  2. Set repo, start, stop, commits; `reset()`.
  3. Open `follow_guide` and drain it on the runtime, applying each item through `AppHandle::update`. For each item:
     - if `self.follow != token`, stop (a later generation took over)
     - `progress = item`
     - if `item.done`: `done = true`, then `ondone(start, stop)`
     - if `item.error`: `failure = error`
  4. A stream error sets `failure` if the token is still current.
  5. At the end, `running = false` if the token is still current.
- **D4-R58** `cancel()`: if running, call `cancel_guide(repo, start, stop)` without waiting.
  `covers(repo, start, stop)` = `self.repo == repo && same_sha(self.start, start) && same_sha(self.stop, stop)`.
  `reset()` sets `running = true`, `done = false`, `failure = ""`, `progress = None`.
- **D4-R59** `open_if_still(open)` captures D1's current `Location` at call time. It returns a callback `(start, stop)`:
  - if the location is unchanged, `open(start, stop)`
  - otherwise D1 `invalidate_all(..)`, so the guide only joins the saved list

  Leaving while a guide is written never pulls the user back.

### 6.11 Explainers: removed

D4-R60 to D4-R71 are retired. Visual explainers are not ported (user decision, see §1), so these IDs are intentionally unused.

---

## 7. UI

All sizes are in px; Tailwind `text-[N]` is N px, and 1rem = 16. Tokens are D2's names: `canvas`, `surface`, `subtle`, `line`, `fg`, `muted`, `faint`, `control`, `accent`, `add`, `del`, `ink`, shadows `raised`, `pressed`, `float`, `card`, and radii `radius-2xl` = 2 × `radius` (20 with the default 10), `xl`, `lg`, `md`, `sm`, `full`. "Spinner N" means a circle N px, a 2 px ring (1.5 px on the Guides button), with the coloured part rotating `0.8–1 s linear infinite` and still under reduced motion.

### 7.1 AgentPicker (`ui/guide/agent_picker.rs`; D1 places it in the mode bar right of the Guides button)

- Layout: a row, gap 6, non-shrinking.
  - Label `AI`: 11 px, `faint`. The screen-reader text is "AI provider".
  - Pill select: h 28, max-w 128, radius full, 1 px `line` border, `control` fill, shadow `raised`, pad left 8, right 28, 11.5 px `muted`.
    - hover: border `muted`, text `fg`
    - focus: border `accent`, no outline
    - disabled: opacity 0.5
  - Chevron 12 px, `muted`, 8 px from the right, vertically centred.
  - Use D2 `PillSelect`.
- Options: `Claude Code`, `Codex`. While nothing is selected, a first option shows `Loading…` (loading) or `Choose AI…`.
- Tooltip: `AI provider for new questions and guides. Existing conversations keep their agent.` This is changed from the old `…questions, guides, and explainers…`, because explainers are not ported.
- Load: on mount, `get_agent_provider()`. This is synchronous in Rust, so it is never visibly "loading". On Err, failure = `Could not load the AI provider: <msg>`; this is reachable when `AI_PROVIDER` is invalid.
- Save on change: if loading or saving, ignore. Otherwise:
  - select it optimistically
  - `set_agent_provider`
  - on Err: revert, remember the retry value, failure = `Could not save the AI provider: <msg>`

  The select is disabled while loading or saving. A live status line reads `Saving AI provider…`.
- Failure popover: anchored below-right (top 100% + 8, right 0, z 30), w 288, radius 2xl, `line` border, `surface` fill, pad 12/10, 11.5 px, shadow `float`, role alert.
  - text in `del`, wrapping anywhere
  - a row (mt 8, gap 12, `muted`, hover `fg`): `Try again` (medium; retries the save if a retry value exists, else reloads) and `Dismiss` (clears the failure)

### 7.2 GuideDialog (`ui/guide/dialog.rs`)

Props:
- `repo`
- `initial {tab: Branch|Range, branch, first: Option<sha>, last: Option<sha>, start, stop}`, computed by D1 from the screen
- `guides: Vec<GuideListing>`
- `branches`, `commits` for the RefPickers
- `can_generate` (repo has commits)
- `onscreen: bool`
- `pr: Option<u64>` (only for onscreen)
- `on_open(start, stop)`, `on_close`

State:
- `tab` = `Range` if onscreen, else `initial.tab`
- `branch`, `first`, `last`, `start`, `stop` from `initial`
- `info: Option<BranchStatus>`, `info_error`, `range: Option<RangeInfo>`, `range_error`
- `view` = `New` if `can_generate || onscreen`, else `Saved`

Derived:
- `branch_needs_range` = `info` is `NoUnpushedCommits{name}` with `name == branch`.
- `target`:
  - `Range` → `{start, stop}`
  - `Branch` → `None` unless `info` is `Ready` with `name == branch`
    - no `first`/`last` → `{mergeBase, tip}`
    - otherwise order `first`/`last` by their index in `info.commits` (a missing one is −1) and give `{start: "<a>^", stop: b}`

Effects:
1. **Branch info.** When `can_generate && tab == Branch && branch` is non-empty and changes:
   - clear `info_error`
   - call `get_branch`; the result applies only if still current
   - Ok sets `info`; Err sets `info = None` and `info_error = msg`

   `info` is not cleared up front, so an old branch's info is hidden by the `name == branch` guard and shows "Loading commits…".
2. **Range info.** When `target` changes:
   - set `range = None` and clear `range_error`, so a stale range can never drive Open or Generate
   - if `can_generate && target`: call `get_range(repo, target)`
   - on Ok (still current): `range = v`; if `v.running && !guide_job.running`, then `guide_job.follow({repo, v.start, v.stop}, v.commits.len(), open_if_still(on_open))`
   - on Err: `range_error = msg`

Actions:
- `set_tab(Range)` first copies `target` into `start`/`stop`.
- `choose_commit_range()` sets `start = "<branch>^"`, `stop = branch`, `tab = Range`.
- `open(s, t)` calls `on_close()`, then `on_open(s, t)`.
- `generate()` requires `target && range`. It calls `guide_job.generate({repo, target…, pr}, {range.start, range.stop, range.commits.len()}, open_if_still(on_open))`, then `on_close()` immediately.

Layout:
- **Modal.** Rune-kit `Dialog`; it increments D1's `AppState.modal_depth` while open. Esc or a click on the backdrop calls `on_close`. The backdrop is black at 25 % with a 2 px blur.
  - Panel: w 576, max-w = window − 32, centred, radius 2xl, `line` border, `surface` fill, shadow `0 24 80 −24 rgba(0,0,0,.35)`, column.
  - Height is fixed at **512** unless onscreen, so switching tabs keeps the height.
- **Header.** Row, space-between, gap 16, bottom border, pad 16/12.
  - onscreen: `Review guide` (14 px semibold, pad-x 4)
  - otherwise: a ghost SegmentedControl labelled `Guides` with `New guide` | `Saved`. `Saved` is followed by the guide count (11 px `faint`, tabular) when non-zero.
  - Right: a ghost icon Button, aria `Close`, with a 14 px ✕ (stroke 1.5).
- **Body**, in this order:
  1. `view == Saved`: scroll area (pad 12/8) with `SavedGuides{guides, repo, on_navigate: on_close}`, or `No saved guides yet.` (12 px `faint`, centred, pad 8/24).
  2. `!can_generate`: a paragraph (pad 20/16, 12.5 px `muted`): `This repo has no commit history to guide yet. Open a repo with commits to generate a guide` + (`, or open a saved one` if there are guides) + `.`
  3. `guide_job.running`:
     - `GuideRunning{plate: surface}` with pad 20
     - footer (top border, pad 20/12, space-between): `Closing keeps it running in the background.` (11.5 px `faint`) and a danger lg medium `Cancel` that calls `guide_job.cancel()`
  4. Otherwise a column (gap 16, pad 20/16):
     - `Your selected agent reads the commits and splits the change into sections to review in order.` (12 px `muted`)
     - if `!onscreen`: a row (gap 8) with a lg SegmentedControl labelled `Guide` (`Branch` | `Range`, calls `set_tab`). With Branch, it also shows `RefPicker{label: "branch", value: branch, fallback: "", only: branches, placeholder: "Filter branches"}`; selecting sets `branch` and clears `first`/`last`.
     - **Branch tab**: a box (radius xl, `line` border) holding one of the following:
       - `branch_needs_range`: row (gap 12, pad 16) with a 32 px tile (radius lg, `line` border, `subtle`, `muted`, branch icon 16), then the text `No unpushed commits on <mono branch>` (12.5 px medium) and `Choose a commit range to create a guide from changes already in this branch’s history.` (12 px `muted`, relaxed, max-w 384, mt 4). The apostrophe is U+2019.
       - `info_error`: 11.5 px `del` with a 6 px dot, pad 12/10.
       - Ready: a header row (bottom border, pad 12/8, 11.5 px `muted`, gap 6): `from` (`faint`), `<base>` (mono `fg`), `<mergeBase[..7]>` (mono `accent`), and a `merged` chip (10 px medium `muted`, `line` border, radius sm, pad-x 4) if merged. Then `CommitList{commits: info.commits, first, last, on_select(a, b)}`.
       - else `Loading commits…` (11.5 px `muted`, pad 12/10).
     - **Range tab**, `!onscreen`: a row (gap 8) of `RefPicker{label: "start"}`, a → icon (14 `faint`), and `RefPicker{label: "stop"}`.
     - **Range tab**: a box (radius xl, `line` border):
       - Header row (bottom border, pad 12/8, 11.5 px `muted`, space-between), one of:
         - `range_error` in `del` with a dot
         - `<n> commit|commits in range` with mono `faint` `<start7>..<stop7>`
         - `Loading commits…`
       - Then, if `range`: a list, max-h 176, scrolling, pad 4. It reveals with a height slide plus fade of 220 ms cubic-out, 0 under reduced motion.
         - rows: row, gap 10, radius lg, pad 8/4, 12 px; sha (mono 11 `accent`, as given), subject (truncated, grows), `time_ago(date)` (11 `faint`, tabular)
         - empty: `No commits between these two points. Is start an ancestor of stop?` (12 `faint`, centred, pad 8/12)
     - Branch tab with `range_error`: 12 px `del` and a dot.
     - `guide_job.failure`: 12 px `del` and a dot.
  5. Footer, under (4) only (top border, pad 20/12, end-aligned, gap 8):
     - `branch_needs_range`: solid lg `Choose a commit range →`
     - otherwise:
       - `Open existing guide` (lg medium) when `range.has_guide`, calling `open(range.start, range.stop)`
       - a solid lg `Regenerate` (has guide) or `Generate guide`, disabled when `!target || !range || range.commits.is_empty()`

### 7.3 GuideRunning (`ui/guide/running.rs`)

Prop `plate`: the colour the figure stands on. Default `canvas`; `surface` in the dialog.

Column, gap 4:
1. **Figure.** D2's hairline `sorter`, with viewBox 400 × 320, value `sorter.range[1] = 36`, and colours plate=`plate`, hi=`accent`, edge=`muted`, mid=`faint`, lo=`line`.
   - The figure reports `screen = [x, y, w, h, slope°]` in viewBox units.
   - Overlay the status text:
     - left = x / 400 of the stage width, top = y / 320 of the stage height, width = w / 400
     - skewY(slope) around the top-left corner
     - 13 px medium, snug leading, at most 3 lines, pad-x 4
   - Text: `progress.status` or `Starting the agent…`, followed by an accent `▍` that pulses (opacity 1 → 0.5 → 1, 2 s, ease (0.4, 0, 0.6, 1), infinite).
   - The overlay is a polite live status region.
2. `<start[..7]>..<stop[..7]> · <n> commit|commits` (mono 11 `faint`, centred).
3. If there are tools: a box (mt 8, h 144, column, bottom-aligned, gap 2, clips overflow, radius 2xl, `line` border, `subtle` at 60 %, pad 12/10) with the **last 6** tools. Each item is mono 11, truncated, `fg` for the last and `muted` otherwise, rendered with D2 `ToolText`: `Reading <path>` shows a file chip whose path is ellipsised at its start.

### 7.4 SavedGuides (`ui/guide/saved.rs`)

Props: `guides`, `repo`, `on_navigate`.
- Order: guides of `repo` first, then the rest, each keeping list order (newest first).
- Key: `repo\0start\0stop`.

Each row (hover group, radius lg, hover `subtle`; opacity 0.5 while deleting):
- **Link part** (grows, gap 10, pad 8/6). Press → D1 `navigate({repo: g.repo, from: g.start, to: g.stop, view: Guide})`, then `on_navigate`. Tooltip: `<title>\nCreated <local date-time>`.
  - sparkle icon 14 `accent`
  - title (12.5 px, truncated)
  - a line (11 px `faint`, truncated): `<repo_name(g.repo)> · ` (`muted`, only when `g.repo != repo`) + mono `<start7>..<stop7>` + ` · <n> sections`
- **Trailing cell**: age and delete share one grid cell, mr 4.
  - age = `time_ago(createdAt)` (11 `faint`, tabular, pr 4); hidden while the row is hovered or focused, or while armed
  - delete button (h 24, radius md, 11 px medium):
    - unarmed: w 24, `faint`, hover `del`, visible only on row hover/focus; trash icon 14; title `Delete guide`; aria `Delete <title>`
    - armed: `del` fill, white text, pad-x 8, text `Delete`; title `Click again to delete`; aria `Confirm deleting <title>`
  - All delete buttons are disabled while any delete runs.
  - First press arms the row. The second press, on the armed row, calls `delete_saved_guide`, then D1 `invalidate_all(..)` (awaited, as the old `await invalidateAll()`).
  - Errors show as `failure`: 11.5 px `del` with a dot, pad 8/6 top, under the list.
  - Afterwards both `deleting` and `confirming` are cleared.
  - Pointer leaving the row disarms. The delete button losing focus disarms.

### 7.5 GuideView (`ui/guide/view.rs`)

**Props:**
- `guide` (prepared)
- `files`
- `sticky_top` (default `HEADER + 44 = 136`)
- `panel_top`
- `toolbar` slot
- `layout` (default unified)
- `virtualize`
- `threads: Option<&Threads>`
- `review: Vec<ReviewThread>`
- `on_regenerate`
- `panel` slot, `panel_width` (two-way), `on_panel_close`

D1's page passes `sticky_top`, `panel_top = HEADER`, the view toolbar, the shown layout, `asking`, `pr.threads`, the docked ask panel and `on_regenerate = guide_here` (it opens the dialog onscreen).

**Derived:**
- `sections` = `order_sections(guide.sections)`; `number[id]` = 1-based position in that order.
- `hunk_file`: hunk id → file.
- `groups(section)`: the section's hunks grouped by file. Files appear in first-mention order and ids keep section order; unknown ids are skipped.
- `file_steps[file.id]` = every section (in reading order) that has a group for that file.
- `also(section, file)` = for the other sections in `file_steps`: `Step{n, title, href: "<s.id>-<file.id>" anchor, done: is_reviewed(s)}`.
- `counts(section)` = `line_stats` over the section's hunks.
- `guide_key` = `"<repo>:<start>..<stop>:<createdAt>"`. `createdAt` is part of it so a regenerated guide with the same section ids is not shown as reviewed.
- `wide` = `main_width − 16 ≥ diff_width(layout, columns_of(files)) + 512`.

**Reviewed state.** Prefs key `sloppy-diff:reviewed:<guide_key>` holds a JSON `string[]`. It is read synchronously when the guide changes, so reviewed files are folded before any scroll.
- Marks:
  - whole step (legacy): `"<section.id> <hunks.join(' ')>"`
  - file: `"<section.id>/<file.id> <ids.join(' ')>"`

  A file is reviewed with the hunks it had then. If those hunks changed since, it is not reviewed.
- `is_file_reviewed(s, g)` = the file mark or the step mark is present.
- `is_reviewed(s)` = the step mark is present, or `groups(s)` is non-empty and every group is file-reviewed.
- `set_reviewed(s, groups, on)`:
  1. If the step mark is present, replace it with the file marks of all groups.
  2. Remove the marks of `groups`.
  3. If `on`, append them.
  4. Write the pref.
- `toggle_reviewed(s)`:
  1. `into` = the step's top is above `sticky_top`.
  2. `set_reviewed(s, all groups, !is_reviewed(s))`.
  3. After the commit, if `into`, scroll the step's top into view instantly.
- `progress` = reviewed sections / sections, or 0 when there are none.

**Step file lists.** Prefs key `sloppy-diff:step-files:<guide_key>` holds a JSON `Record<sectionId, bool>`.
- `listed(s)` = the stored value, else `!is_reviewed(s)`.
- `toggle_list` stores `!listed`.

**Keyboard** (window level, through D1's key routing):
- `Esc` while a description is open closes it, and the key is consumed.
- Ignore the key if Cmd, Ctrl or Alt is held, or if D1 `typing()` is true.
- `j`: smooth-scroll to the first section whose top is greater than `sticky_top + 4`. With the row host (below), that is `top_section` itself if its lead row's top is greater than `sticky_top + 4`, else the section after it.
- `k`: smooth-scroll to the last section whose top is less than `sticky_top − 4`. That is `top_section` if its lead row's top is less than `sticky_top − 4`, else the section before it.

  If there is no such section, nothing happens. "Scroll to a section" always means: its lead row lands at `sticky_top` (the old scroll-margin-top 136).

**Scroll spy.** `reading` is computed by the host's `on_visible_rows` (host item 4 below), using D1-R124/R125 with line `HEADER + 72 = 164`. When `reading` changes, keep its sidebar row visible with D1 `reveal_in_list(…, top_inset 0)`.

**Layout tree** (inside D1 `SidebarLayout{layout, chars, sticky_top, panel_top, toolbar, aside (scrolls), rail, panel, panel_width, on_panel_close}`):

```
aside
├─ header (bottom border, pad 16)
│   title 13 medium snug · "<n> sections · <model> · <time_ago> ago" (11 faint, mt 4)
│   progress row (mt 12, gap 8): bar h4 grows radius full fill line; fill accent width=progress% (animate width 150 ms ease (0.4,0,0.2,1)); "<r>/<n>" 11 muted tabular (r = round(progress·n))
└─ nav (pad 8, column gap 12) per KIND with sections:
    kind label (10.5 medium, tracking-wide, faint, UPPERCASE, pad 8/4/6)
    row per section (relative, items-start, gap 10, radius 2xl−8, pad 8/6, hover subtle; current → subtle + 2 px accent bar at left, inset 6 top/bottom, radius 1)
      check button 18 circle, 1 px border, 10 medium tabular:
         done → add border+fill, text surface, ✓ 10 px, hover opacity .8; title/aria "Mark as not reviewed[: <title>]"
         else → line border, muted; hover border/text add and shows ✓ instead of the number; "Mark reviewed[: <title>]"; aria-pressed
         press → toggle_reviewed
      link (grows) press → scroll to section:
         title 12.5 snug, max 2 lines; done → muted + line-through (faint)
         stats (mt 2, gap 4, mono 10.5 tabular): "+<add>" add, "−<del>" del (U+2212),
            "· changed" faint (guide.earlier && section.changed; tooltip "Its code changed since the guide was written"),
            threads: n = threads.in_(hunks).len() > 0 → "· <n> ?" faint (tooltip "Questions to AI in this section"),
            plus a 6 px ink dot pulsing (opacity 1→.25→1, 1.2 s ease-in-out, infinite) if any is live
      if !wide: list toggle 18 circle faint, hover line fill fg; chevron 12 rotated −90° when not listed (150 ms);
         aria-expanded; aria "Hide|Show the files of <title>"; title "Hide its files|Show its files"
    if !wide && listed: file rows (pl 30, pb 4)
rail (folded sidebar): "<r>/<n>" 10 muted tabular (tip "<r> of <n> reviewed"); per kind a 1×16 line separator (my 4, tip = kind label);
   per section 18 circle: done → add style ✓; current → muted border, subtle fill, fg; else line/muted, hover muted/fg; tip = title; press → scroll (instant)
main (column, pad 8/8/160, gap 96 if wide else 64)
├─ intro card (page-column; width as the steps: wide → two-col caps, else unified → narrow cap 960; radius 2xl, line border, surface, clips)
│   if guide.earlier: band (bottom border, subtle fill, pad 20/8, 12 muted, wrap gap 8/4):
│       history icon 14 faint · "Written for an earlier version of this branch." (medium fg)
│       + if changed: " <n> step has|steps have changed since, their descriptions may be out of date."
│       · spacer · [Regenerate] (sm medium, only with on_regenerate)
│   body pad 20: title 17 semibold tight · summary markdown (prose, mt 8, 13.5 relaxed muted)
│       hint (mt 16, 11 faint, gap 6): "Use [j] [k] to move between sections." (kbd: radius sm, line border, pad-x 4, mono 10.5 muted)
└─ article per section (key = section.id; scroll-margin-top 136)
    wide: grid two-col (gap 64), columns per layout (below)
      left column: sticky, top = column_top(id), self-start, max-h = viewport − (sticky_top + 32), scrolls, column gap 12, pb 4
         "<NN> / <NN>" (2-digit, 11 faint tabular) · spacer · badges
         title h2 16 semibold tight (mt −8; done → muted) · description · file rows (mx −6) · review button
      right: diffs (column gap 16)
    narrow:
      sticky header (top 136, z 16, mx −8, h 48, canvas fill, pad-x 8):
        page-column (narrow when unified), relative h-full:
          card (absolute top/left/right 0, radius 2xl, line border, surface, shadow card → float while described, 150 ms ease-out)
            row h 40 pad-x 8 gap 10: number 24 circle (line border, 11 medium muted tabular) ·
              h2 15 semibold tight (done → muted) as a truncating button → smooth-scroll to the section top (tooltip = title) ·
              if past[id]: ghost sm icon Button (chevron 14, rotated 180 while open; pressed while open;
                 aria-expanded, aria-controls "<id>-described", title "Show what this step is about",
                 aria "Show the description of <title>") ·
              spacer · badges · review button
            if described == id: panel (max-h 60 % viewport, scrolls, pad r16 b16 l43) with description;
              enters with a height slide of 180 ms quint-out and leaves in 120 ms (0 under reduced motion)
      content (column gap 12, pt 4): description block (page-column, narrow when unified, pr 4, pl 43; tracked for `past`) · diffs
```

- `column_top(id)` = `sticky_top + max(16, (viewport_h − sticky_top − column_h[id]) / 2)`. `column_h` is the measured height of that column.
- **Two-col grids** are centred like `.page-column` with a cap (D1/D2 implement page-column):
  - unified: cap 1664, columns `minmax(448, 1fr) minmax(0, 960)`
  - split: cap 2624, columns `minmax(448, 1fr) minmax(0, 1920)`
  - D1's "full width" view setting: cap 100 %, columns `448 | 1fr`
- **badges**:
  - `changed` (when `guide.earlier && section.changed`): 10 medium `muted`, `line` border, radius sm, pad-x 4. Tooltip: `Its code changed since the guide was written, the description may be out of date`.
  - kind chip (10.5 medium, radius md, pad 6/2), text = the raw kind (`core` / `supporting` / `chore`):
    - core: `accent` at 10 % fill, `accent` text
    - supporting: `subtle` fill, `muted` text
    - chore: `faint` text
- **review button**: h 28, radius full, 1 px border, pad-x 10, 12 medium, shadow `raised` (`pressed` while active), ✓ 12 stroke 2, gap 6.
  - done: `add` at 40 % border, `add` at 10 % fill, `add` text, `Reviewed`
  - else: `line` border, `surface` fill, `muted` text (hover `muted` border, `fg` text), `Mark reviewed`
  - press → `toggle_reviewed`
- **description**:
  - markdown of `rationale` (prose, max-w 768, 13.5 relaxed), through D5's widget
  - if there are commits: a row (mt 8, wrap, gap 6, 11 `faint`): `from` followed by sha chips (radius sm, `subtle`, pad-x 4, mono 10.5 `accent`)
- **file rows**, per group: h 24, gap 6, radius md, pad-x 6, 11.5 px, hover `subtle`.
  - `StatusBadge(status)`
  - name link (mono, truncated, grows; `faint` if reviewed else `muted`; hover `fg`; tooltip = full display path) → scroll to anchor `<section.id>-<file.id>`
  - if the group has fewer hunks than the file: `<k>/<n>` (mono 10.5 `faint`, tabular), tooltip `<k> of the file's <n> hunks are in this step`
  - `StepChip` for each of `also()`
  - check button 16 (radius sm; done → `add`, hover opacity 0.8; else `line`, hover `muted`; ✓ 12; aria-pressed; aria `Mark reviewed|Mark as not reviewed: <path>`) → `set_reviewed(s, [g], !done)`
- **diffs**, per group: `FileDiff{file, only: ids, also: also(s, file), reviewed: is_file_reviewed, on_reviewed: |on| set_reviewed(s, [g], on), notes: section.notes, anchor: "<s.id>-<file.id>", href: files-view link for file.id, in_section: !wide, floating: true, layout, virtualize, threads, review, section: s.id, remember: "<guide_key>:<s.id>"}`.
  - The files-view link is D1's: the current location with `view = files`, scrolled to `file.id`.
  - FileDiff row keys stay the same when `wide` flips (only spacer, frame and overlay rows differ), and every row is wrapped in `memo(row_key, version)` per D3b-R27. A wide/narrow flip or a reviewed toggle in another section therefore rebuilds no diff rows. The old app had the same goal: rebuilding diffs as the panel opened took a quarter second.
  - `virtualize` is passed through for parity. The guide always uses the single virtual list (D3b-R27) whatever its value.

**`past[id]`.** True when the description block is fully above `HEADER + 92 = 184` px from the viewport top (old IntersectionObserver with root margin −184 px top). With the row host it is computed in `on_visible_rows`, see host item 4.

**FileDiff host (D3b-R24, D3b-R27, D3b-R30).** GuideView hosts FileDiffs exactly the way the files page (D1) does. The layout tree above is the visual target. It is realised like this (`ui/guide/view_rows.rs`):

1. **Viewport.** GuideView's main column is one `scroll_xy()` viewport (SidebarLayout's middle column) holding **one** `virtual_rows` list keyed `guide-rows`. Never nest a scroller per FileDiff or per section.
2. **Rows**, in order (`enum GuideRow`):

   | Row | Key | Estimate (px) | Notes |
   |---|---|---|---|
   | `Intro` | `intro` | 160 | the intro card |
   | `Spacer(px)` | `gap-<id>` / `fgap-<id>-<n>` / `end` | exact | 96 (wide) or 64 (narrow) before each section; 16 (wide) or 12 (narrow) between a section's files, plus 4 before the first file when narrow; 160 at the end |
   | `Lead(si)` | `step-<id>` | narrow 48, wide 0 | narrow: the in-list step title bar (same builder as the overlay). Wide: an empty zero-height marker. This is the section's **lead row**, its scroll target. |
   | `Description(si)` | `desc-<id>` | 80 | narrow only |
   | `Diff(si, gi, item)` | `<id>-<file.id>/<item key>` | `FileDiff::estimate` | `FileDiff::rows()` of group gi. The FileDiff file key is its anchor `<section.id>-<file.id>`, because one file can be in several sections. |
   | `ColumnPad(si)` | `pad-<id>` | computed | wide only, the section's last row. Height = `max(0, column_h[id] − Σ height of the section's other rows)`, using measured heights where the list has them and estimates otherwise. It keeps a step whose column is taller than its diffs as tall as the old grid row. `// ponytail: estimate-based until the rows are measured.` |

3. **Width.** The list gets `min_w(content_width)`. `content_width` = the largest `FileDiff::content_width(ch)` over every group on the page, plus, when wide, the step column and the 64 px gap in front of the diffs. Compute it once per (guide, files version, layout), never from mounted rows (D3b-R24).
   - Everything that is not code is pinned with `sticky_left(0)`: `Intro`, `Lead`, `Description`, spacers, `ColumnPad`, and, in wide mode, the leading column space of each diff row. That leading space goes inside the column-wide transparent frame of D3b-R24's fallback, so no non-zero `sticky_left` inset is needed.
   - Split layout wraps, so nothing scrolls sideways there.
4. **`on_visible_rows(|s, range| ..)`** computes everything below in one pass. It returns `true` only when one of the values changed, so ordinary scrolling does not re-run the view.
   - `top_file` for D3b-R30, using each FileDiff's `sticky_inset()`: narrow (`in_section`) gives 184, wide (`floating`) gives 152.
   - `top_section`: the section owning the first row whose bottom is below `sticky_top` (136).
   - `reading`: D1-R124 `current_index` over the lead rows' tops, line 164, with the D1-R125 at-end rule. A lead row that is not mounted counts as `−∞` if it is before the mounted range and `+∞` after it, never NaN, so a long section stays current.
   - `past[id]` (narrow): the description row's bottom is above 184, or it is unmounted and before the mounted range.

   Row rects come from the last layout (`cx.layout(row key)`) in viewport coordinates.
5. **Overlays.** These are `.absolute(..)` children of the viewport, above the rows and pinned horizontally.
   - **Narrow step title** (z 16, above the file-header overlay, as the old step header sat above the file header's z 10): when `top_section`'s lead row top is above 136, draw that section's title bar at y 136 in the page column, keyed `step-overlay`. It swaps to the next section when that section's lead row reaches 136. There is no push-out motion (as D3b-R30).
     - The description popover opens from this overlay.
     - The ⓘ button only ever shows here, because `past` is true only for sections whose description has scrolled above 184.
   - **File header** (D3b-R30): when `top_file` qualifies, draw `FileDiff::header(s, cx, true)` keyed `sticky` at its inset: 184 below the step overlay when narrow, 152 when wide. It is a live header, with every button working.
   - **Wide step column** (`col-<id>`): for each section whose rows intersect the mounted range, draw its column in the grid's left track.
     - y = `clamp(column_top(id), lead_top, section_bottom − column_h[id])`, where `lead_top` is the lead row's top (−∞ if before the mounted range) and `section_bottom` is the bottom of its `ColumnPad` row (+∞ if after it). This reproduces `position: sticky; align-self: start` inside the old article.
     - `column_h` is measured with `cx.layout_size("col-<id>")`.
6. **Scroll targets.**
   - Section: its lead row at `sticky_top`.
   - File anchor `<id>-<file.id>` (file-row links, `StepChip`): the FileDiff's header row, landing per D3b-R31 (in_section 200, floating 172).
   - Toggle-reviewed's "back to the step top" is the instant variant of the section target.
7. **Find and row index.**
   - Register each group's `FileDiff::find_source()` in reading order, and bump `sources_version` whenever the guide, files or layout change (D3b-R55).
   - D5 and D7 reach rows through `DiffViewState::index(host)`, with GuideView implementing `DiffHost` over its row list.
   - Busy files' rows (open review card, offer, drag) stay mounted per D3b-R27.
8. Handlers inside rows look up their section and file by key, never by index.

**Description popover logic:**
- `hover(id | None)`: ignored for touch. Clear the pending timer, then set one: 120 ms to open, 200 ms to close. When it fires, `described = id` and `by_hover = id.is_some()`.
- Info button:
  - pointer enter → `hover(Some(id))`
  - pointer leave → `hover(None)` only if not yet open (it cancels an opening)
  - press → clear the timer; `described = (described == id && !by_hover) ? None : id`; `by_hover = false`
- Card: pointer enter while `described == id` → `hover(Some(id))`, which cancels a pending close. Pointer leave while `described == id` → `hover(None)`.
- A pointer-down anywhere outside the open card closes it.
- If the open section is no longer `past`, set `described = None`.
- Esc closes it (see the keyboard rules).

### 7.6 Page-level guide surfaces (owned and placed by D1; strings listed here for completeness)

**Guides button** in the mode bar:
- Style: h 32, radius full, `faint` border, `accent` at 8 % fill (14 % on hover), pad-x 14, 12 medium `accent`, shadow `raised`, gap 6.
- Icon: spinner 14 while `guide_job.running` (aria `Writing a guide`), else the sparkle icon 14.
- Label `Guides`.
- A 6 px `del` dot when there is a failure and nothing is running (aria `The last guide failed`).
- A count badge for this repo's guides: h 16, min-w 16, `accent` fill, 10 px `surface` text, tooltip `<n> saved for this repo`.
- Tooltip: `Writing a guide, open to follow or cancel it` | failure | `Generate or open review guides`.
- Press → dialog `pick`.

**Guide tab** without a guide:
- If `guide_job.covers(range) && (running || done)`:
  - a column (w 576, gap 16, pad 16/48) with `GuideRunning`
  - a row: `It keeps going while you look elsewhere.` (11.5 `faint`) and a danger lg `Cancel`
- Else an empty state:
  - PR: `No guide for this pull request yet` / `Your selected agent can split its changes into sections to review in order.`
  - otherwise: `No guide for this range yet` / `Your selected agent can split these changes into sections to review in order. Guides are saved per commit range, a branch keeps its guide through new commits and rebases.`
  - Then a solid lg `Generate a guide` (opens the dialog onscreen), the failure line when `covers`, and, when not a PR, a `Saved guides` card holding `SavedGuides`.
- Once per range key, the guide tab calls `get_range`. If `running && !guide_job.running`, it follows with `open_if_still(open_guide)`.

---

## 8. Persistence

| What | Where | Format |
|---|---|---|
| guide | `repo_dir(root)/<start>..<stop>.json` | `Guide` JSON, tab-indented, no trailing newline. Keys written: `version, repo, start, stop, createdAt, model, provider, title, summary, sections[{title, kind, rationale, commits, hunks, notes[{hunk,text}], id}]`. Key order is not significant on read. `provider` is absent in old files, meaning claude. `changed`, `html`, `earlier`, `summaryHtml` are never written. |
| codex temp | `$TMPDIR/sloppy-diff-codex-XXXXXX/` (+ `output-schema.json`) | removed after exit |
| provider | Prefs `ai-provider` | `"claude"` / `"codex"` (was an httpOnly cookie, 1 year) |
| reviewed | Prefs `sloppy-diff:reviewed:<repo>:<start>..<stop>:<createdAt>` | JSON `string[]` of marks (§7.5) |
| step files | Prefs `sloppy-diff:step-files:<same>` | JSON `{ [sectionId]: bool }` |
| file folds | Prefs `file-folds` via FileDiff `remember = "<guideKey>:<sectionId>"` | D3b format |

Guides written by the old app load unchanged. Old `explainers/` folders are ignored. Rust reads `version`, the `provider` default and extra keys leniently (`#[serde(default)]`, unknown fields ignored).

---

## 9. Golden tests

**I13 (integrator):** rows marked `(added)` or `(re-homed)` have expectations derived by reading the TS, not by running it. They are **UNVERIFIED**: the implementing WP first runs the same case against the old Node code (or confirms by inspection) and corrects the expectation before porting it.

Test harness: a stub CLI written to a temp dir, either a `/bin/sh` script or a small Rust test binary. It:
- records argv (one per line), `pwd`, all of stdin, `$CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD`, and a copy of the file after `--output-schema`
- then plays back a JSON-lines script
- supports `exit_code`, `stderr`, `hang` (sleeps forever after reading stdin), and `quit_before_input` (exits immediately without reading stdin)

Point `CLAUDE_BIN` / `CODEX_BIN` at it. Env is process-global, so run these tests serially, or through C's env override hook (§12).

`schema` = `{"type":"object","properties":{"title":{"type":"string"}},"required":["title"]}`. Base options: provider codex, `cwd = D` (the test dir), `root = D/reviewed-project`, input `Explain the change.`.

`codexAnswer` =
```
{"type":"thread.started","thread_id":"codex-session"}
{"type":"turn.started"}
{"type":"item.completed","item":{"id":"answer","type":"agent_message","text":"The answer."}}
{"type":"turn.completed","usage":{"input_tokens":100,"cached_input_tokens":80,"output_tokens":20}}
```

### 9.1 Codex adapter (`agent.test.ts`)

| # | Input | Expected |
|---|---|---|
| C1 | codexAnswer; `dirs: ["/extra/context"]`, system `Be concise.`, model `codex-model` | exit 0. Recorded cwd ≠ D and ≠ root. `args[0..3] = ["--no-daemon","exec","--json"]`. args contain `--ignore-user-config`, `--ignore-rules`, `--skip-git-repo-check`, `sandbox_mode="read-only"`, `approval_policy="never"`, `sandbox_workspace_write.network_access=false`, `web_search="disabled"`, `mcp_servers={}`, `--model`, `codex-model`. No arg contains `bypass`. No `--add-dir`. stdin contains root, D, `/extra/context`, `Be concise.`, `Explain the change.`. Recorded cwd no longer exists afterwards. `events[0] = init{sessionId:"codex-session", model:"codex-model"}`. Last = `result{text:"The answer.", sessionId:"codex-session", contextTokens:120, error:None}`, with no `sessionCost`. |
| C2 | codexAnswer with the item text `{"title":"A guide"}`; schema; `resume: "previous-thread"` | `args[0..4] = ["--no-daemon","exec","resume","--json"]`. Last two args `["previous-thread","-"]`. The recorded schema file equals `schema`, is named `output-schema.json`, its parent dir is the cwd, and it is gone afterwards. Last `result{structured:{"title":"A guide"}, error:None}`. |
| C3 | lines: `not JSON`, `null`, `thread.started(session)`, `item.updated r reasoning "Look"`, `item.completed r reasoning "Looking closely."`, `item.completed before agent_message "Let me read."`, `item.started tool command_execution "cat src/a.ts"`, `item.completed` same, `item.updated a agent_message "The "`, `item.completed a "The answer."` ×2, `turn.completed` | deltas exactly: `thinking "Look"`, `thinking "ing closely."`, `text "Let me read."`, `text "The "`, `text "answer."`. contents exactly: `[thinking "Looking closely."]`, `[text "Let me read."]`, `[tool "Running cat src/a.ts"]`, `[text "The answer."]`. Last result text `The answer.` |
| C4 | `thread.started`, `item.completed comment "Here is the explanation."`, `item.completed final "{\"title\":\"The explanation\"}"`, `turn.completed`; schema | result `text = {"title":"The explanation"}`, `structured = {title:"The explanation"}`, error None. The content `[text "Here is the explanation."]` is present. |
| C5 | `{"type":"error","message":"Reconnecting... 1/5"}` + codexAnswer | result `text "The answer."`, error None |
| C6 | `{"type":"turn.failed","error":{"message":"Session not found"}}` | error `Session not found`; cwd removed |
| C7 | `{"type":"error","message":"Authentication failed"}` | error `Authentication failed`; cwd removed |
| C8 | codexAnswer, exit 1, stderr `The CLI failed` | error `The CLI failed` |
| C9 | `{"type":"turn.completed"}` only | error `Codex stopped without a final response` |
| C10 | codexAnswer + schema (text is not JSON) | error `Codex returned an invalid structured response` |
| C11 | `CODEX_BIN` = a missing path; 1 MB input; schema | `exited` = None. `on_spawn_error` called exactly once. Last result error contains `exited` (`Codex exited with code null before finishing`). Nothing panics. |
| C12 | quit_before_input, exit 2; 1 MB input; schema | error contains `code 2`; cwd removed; no EPIPE panic |
| C13 | hang; schema; cancel after the record file appears | events = `[]`; after `exited`, cwd is removed |
| C14 | cancel the token right after calling `run_agent` (before spawn) | `run_agent` returns Err (`Generation cancelled`); the stub never records |
| C15 | codexAnswer + schema; take the first event (`init`), then drop the stream | after `exited`, cwd is removed |
| C16 (added, parser) | two `item.completed` lines `{"type":"agent_message","text":"Hi"}` with no `id`, then `turn.completed` | one `delta text "Hi"`, one `content [text "Hi"]` (both share id `agent_message:Hi`); result text `Hi` |
| C17 (added, parser) | `item.started {id:"m", type:"mcp_tool_call", server:"fs", tool:"read"}`, then `item.started {id:"n", type:"mcp_tool_call"}` | contents `[tool "Using fs: read"]`, `[tool "Using tool"]` |
| C18 (added) | `turn.failed{error:{message:"Boom"}}`, exit 1, stderr `other` | error `Boom` (turn.failed wins over the exit code) |
| C19 (added, parser) | `thread.started`, `item.completed agent_message "Let me check."`, `item.started command_execution "ls"`, `turn.completed`; exit 0 | contents `[text "Let me check."]`, `[tool "Running ls"]`; result error `Codex stopped without a final response` (a tool call clears `final_text`) |
| C20 (added, parser) | `{"type":"turn.failed","error":"plain string"}` / `{"type":"turn.failed","error":{},"message":""}` | failure `plain string` / `Codex could not complete the turn` |

### 9.2 Claude adapter

| # | Input | Expected |
|---|---|---|
| L1 | lines: `{"type":"system","subtype":"init","session_id":"claude-session","model":"claude-model"}`, `{"type":"system","subtype":"thinking_tokens","estimated_tokens":12}`, `{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"Hmm"}}}`, `… "delta":{"type":"text_delta","text":"Answer"}`, `{"type":"assistant","message":{"content":[{"type":"thinking","thinking":"Hmm."},{"type":"text","text":"Answer."},{"type":"tool_use","name":"Read","input":{"file_path":"<root>/a.ts"}}],"usage":{"input_tokens":10,"cache_read_input_tokens":20,"cache_creation_input_tokens":5,"output_tokens":3}}}`, `{"type":"result","result":"Answer.","structured_output":{"title":"A guide"},"session_id":"claude-session","total_cost_usd":0.12,"usage":{"output_tokens_details":{"thinking_tokens":42}}}`. Options: provider claude, system `Answer carefully.`, dirs `["/extra/context"]`, model `claude-model`, resume `previous-session`, thinking, schema | cwd = D. env flag = `"1"`. args contain `--include-partial-messages`, `--add-dir`, root, `/extra/context`, `--tools`, `Read,Grep,Glob`, `--allowedTools`, `--strict-mcp-config`, `--setting-sources`, `project`, `--append-system-prompt`, `Answer carefully.`, `--thinking-display`, `summarized`, `--resume`, `previous-session`, `--json-schema`, the schema string. Events exactly: `init{claude-session, claude-model}`, `thinking_tokens{12}`, `delta thinking "Hmm"`, `delta text "Answer"`, `content{[thinking "Hmm.", text "Answer.", tool "Reading a.ts"], contextTokens:38}`, `result{text:"Answer.", structured:{title:"A guide"}, sessionId:"claude-session", sessionCost:0.12, thinkingTokens:42, contextTokens:None, error:None}` |
| L2 | `{"type":"result","subtype":"error","is_error":true,"result":"No session"}` | last result error `No session` |
| L3 (added) | `{"type":"result","is_error":true,"subtype":"error_max_turns"}` | error `Claude stopped (error_max_turns)` |
| L4 (added) | `describe_tool("Grep", {"pattern":"foo"}, root)` / `("Glob", {"pattern":"*.ts"})` / `("Read", {"file_path": root})` / `("Task", {})` | `Searching for foo` / `Looking for *.ts` / `Reading .` / `Task` |
| L5 (added, parser) | lines `null`, `42`, `not json`, `{"type":"user"}`, `{"type":"system","subtype":"hook_response"}`, `{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"input_json_delta","partial_json":"{"}}}` | no events |
| L6 (added, parser) | `{"type":"assistant","message":{"content":[{"type":"text","text":""},{"type":"redacted_thinking"}]}}` | `content{blocks: [], contextTokens: None}` (still yielded) |
| L7 (added) | `describe_tool("Read", {"file_path": "<root>/../other/x.ts"}, root)` / `("Read", {})` / `("Grep", {})` | `Reading ../other/x.ts` / `Reading ` (trailing space) / `Searching for undefined` |
| L8 (added) | provider claude, `CLAUDE_BIN` = a missing path | `run_agent` Ok; `on_spawn_error` once; events `[]`; `exited` = None |
| L9 (added, parser) | `{"type":"result","is_error":false,"result":42,"usage":{"input_tokens":5}}` | `result{text: None, contextTokens: 5, error: None}` |

### 9.3 Provider (`provider.test.ts`), with env cleared before each test

- P1:
  - `default_provider()` = claude
  - with `AI_PROVIDER=codex`: codex
  - `provider_from_pref(Some("claude"))` = claude
  - `provider_from_pref(Some("invalid"))` = codex
  - with `AI_PROVIDER=unknown`: `default_provider()` errs `AI_PROVIDER must be claude or codex`
- P2, with `GUIDE_MODEL=claude-guide`, `ASK_MODEL=claude-ask`:
  - codex gives None for all three purposes
  - add `CODEX_MODEL=codex-default`: codex Ask = `codex-default`
  - add `CODEX_GUIDE_MODEL=codex-guide`: codex Guide = `codex-guide`, codex Ask still `codex-default`
  - add `CODEX_ASK_MODEL=codex-ask`: codex Ask = `codex-ask`
  - claude Guide = `claude-guide`, claude Ask = `claude-ask`

### 9.4 Jobs (`jobs.test.ts`)

`sum` folds `tick n` into a total. A manual job is started with a run that just returns.

| # | Steps | Expected states |
|---|---|---|
| J1 | emit tick 2, tick 3, done; then watch from 0 | `[5]` |
| J2 | emit tick 1; watch; wait 10 ms; emit tick 2; wait 100 ms; emit tick 3, done | `[1, 3, 6]` |
| J3 | watch with a token, then cancel immediately | `[0]`; then `listener_count() == 0` |
| J4 | fold that pushes n into a Vec; watch; wait 10 ms; emit tick 1, done | `[[], [1]]` (the first yield is not mutated) |
| J5 (added) | `start(k)` twice while running | the same `Arc` |
| J6 (added) | `cancel(k)` | final event `error "Cancelled"`; the child was killed |
| J7 (added) | run returns `Err("boom")` | final event `error "boom"` |
| J8 (re-homed from the explainer tests) | guide job against a stub that prints init, an assistant `tool_use Read`, and a result in one write. A listener calls `cancel_job` when it sees `tool`. | final `error "Cancelled"`; after 50 ms no guide is saved. The listener ran inside `emit`, before the run looked at the next event. |
| J9 (re-homed) | `start(k)`, let it finish, then `start(k)` again | a new `Arc` (not `ptr_eq`); `get(k)` returns the new one; the stub was launched twice |
| J10 (re-homed) | the guide `run` with the default Claude stub; check argv | after `--allowedTools` comes `Read,Grep,Glob`; after `--disallowedTools` comes `Bash,Edit,Write,NotebookEdit,WebFetch,WebSearch`; after `--model` comes `GUIDE_MODEL` |
| J11 (re-homed) | the guide `run`, then read the stub's stdin | it contains `<commits>`, `<diff>` and every hunk id of the range in `[<id>]` form |

The `applyAskEvent` case in `jobs.test.ts` belongs to D5.

### 9.5 Guide generation (`generate.test.ts`; fixture repo from D3a, `GUIDES_DIR` = temp)

The stub CLI has these modes:
- `result`: print init(model stub), then `{"type":"result","structured_output":{"title":"T","summary":"S","sections":[]}}`
- `exit-early`: `exit 3` without reading stdin

| # | Steps | Expected |
|---|---|---|
| G1 | mode `result`; a fresh commit range; `start_guide` | final `done{start, stop}`; `load_guide(..).title == "T"` |
| G2 | mode `exit-early`; a commit with a 400 000-char line | final event type `error`; no panic |
| G3 | mode `result`; `start_guide`, then `cancel_job` immediately | final `error "Cancelled"`; after 300 ms the stub has never run; `load_guide` is None |
| G4 (added) | stub: init(model stub), assistant `tool_use Read <root>/a.ts`, result `{title:"T",summary:"S",sections:[]}` | the job's events exactly as in D4-R74 |
| G5 (added) | an empty commit (`git commit --allow-empty`) as the range | `error "There are no content changes to guide in this range."`; stub never runs |
| G6 (added) | stub: init, then `{"type":"result","is_error":true,"result":"Not logged in"}` | `error "Not logged in"` |
| G7 (added) | `CLAUDE_BIN` = a missing path | `error "Couldn't start Claude Code: <io error text>"` (prefix check) |
| G8 (added) | stub: init only, exit 0 | `error "Claude Code exited with code 0 before finishing"` |
| G9 (added) | stub: init, then `{"type":"result","result":"done"}` (no structured_output) | `error "Claude Code stopped without a guide"` |
| G10 (added) | stub `result` with the draft `{"title":"T","summary":"S","sections":[{"title":"A","kind":"core","rationale":"r","hunks":["<real id>"]}]}` (commits and notes missing) | `done`; the saved section has `commits: []`, `notes: []`, `id: "s1"` |
| A1 (added) | `follow_guide(root, "aaaa", "bbbb")` with no job | Err NotFound `No guide is being generated for this range` |
| A2 (added) | hang stub; `generate_guide`, then `get_range` for the same range | `running == true`; after `cancel_guide`, `running == false` |

### 9.6 Codex generation (`provider-generation.test.ts`)

Env: `AI_PROVIDER=codex`, `CODEX_MODEL=codex-test-model`, `GUIDE_MODEL=claude-only-model`.

The stub CLI:
- prints `thread.started`
- in `failure` mode, then prints `turn.failed{message:"Codex test failure"}`
- otherwise reads the schema file (it must exist) and prints the agent_message `{title:"Codex review guide", summary:"What changed.", sections:[]}`
- then `{"type":"turn.completed","usage":{"input_tokens":12,"cached_input_tokens":4,"output_tokens":8}}`

| # | Steps | Expected |
|---|---|---|
| X1 | `start_guide` with the default provider | `done{start, stop}`. Saved guide has title `Codex review guide`, provider codex, model `codex-test-model`; `sections[0].title == "Other changes"`. args contain `--output-schema` and not `claude-only-model`. |
| X2 (replaces the explainer case) | mode `failure`; `start_guide` on a fresh range | `error "Codex test failure"`; no guide saved |
| X3 | `start_guide`, then `cancel_job` at once | `error "Cancelled"`; no guide saved |

### 9.7 Guide storage (`guides.test.ts`)

`guide(repo, a, b)` = `{repo, start: a, stop: b, title: "a..b", summary: "", createdAt: now, sections: []}`.

| # | Steps | Expected |
|---|---|---|
| S1 | save `/work/one` aaaaaaa..bbbbbbb and ccccccc..ddddddd; delete the first | listing for `/work/one` starts = `["ccccccc"]` |
| S2 | save `/work/two` eeeeeee..fffffff; `delete_guide("/work/two", "../../etc", "fffffff")` | Err contains `Invalid commit`; the listing count is unchanged |
| S3 | save `/work/three` a×12..b×12 and c×12..d×12; tips `[e×40, d×40, b×40]` | `.start == c×12`; tips `[e×40]` → None |

The diff for S4–S8 has three hunks h1, h2, h3:
```
diff --git a/a.ts b/a.ts
--- a/a.ts
+++ b/a.ts
@@ -1 +1 @@
-one
+uno
@@ -10 +10 @@
-two
+dos
diff --git a/b.ts b/b.ts
--- a/b.ts
+++ b/b.ts
@@ -1 +1 @@
-three
+tres
```

The draft sections default to title `section i+1`, kind core, rationale `why`, and `[]` for the rest.

| # | Draft sections | Expected |
|---|---|---|
| S4 | `[{hunks:[h1,"hnope"]}, {hunks:[h2,h1]}]` | `[("section 1",[h1]), ("section 2",[h2]), ("Other changes",[h3])]` |
| S5 | `[{hunks:["hnope"]}, {hunks:[h1,h2,h3], notes:[{h2,"mind this"},{"hnope","x"}]}]` | 1 section; notes `[{h2,"mind this"}]` (its id is `s2`) |
| S6 | reconcile `[{hunks:[h2]}]`, then reconcile the result again | same hunks lists |
| S7 | saved = reconcile `[{[h1]}, {[h2,h3]}]`; current diff with h2's `+dos` changed to `+deux` (its id changes) | prepared `[("section 1",false), ("section 2",true), ("Other changes",true)]`; `changed == 1`. Preparing against the original files gives `changed == 0`. |
| S8 | markdown rendering of `rationale` | moved, see **For D5** below |

**For D5** (team-lead routes these): `guides.test.ts` "rendered markdown" tested the shared markdown renderer that D5 owns. Its Rust equivalent is D5's markdown widget config, which GuideView uses for `rationale` and `summary`. Each line below is an input with its expected result:
- `<img src=x onerror=alert(1)>`: shown as literal text, no element is created
- `![p](https://evil.example/?q=1)`: no image loads, no request is made
- `[docs](https://svelte.dev)`: a link that opens in the external browser (old: `target="_blank" rel="noopener noreferrer"`)
- ```` ```ts\nconst a = "<b>";\n``` ````: highlighted with the app's grammar; `<b>` is shown as text
- ```` ```nope\n<b>\n``` ````: plain code, `<b>` shown as text, nothing rendered as HTML

Storage and render additions:

| # | Steps | Expected |
|---|---|---|
| S9 (added) | in one repo dir: a valid guide (createdAt `2026-01-02T…`), a valid guide (createdAt `2026-03-04T…`), `worktree-scripts.json` `{"setup":"","run":""}`, `broken.json` `{`, and a subdir `threads/` holding a JSON file | `list_guides()` = the two guides, the March one first |
| S10 (added) | save `/work/four` `aaaa..abc1234`; tips `["abc1234" + "f"×33]` | found (the stop is a prefix of the tip) |
| S11 (added) | `delete_guide("/work/four", "aaaa", "bbbb")` with no such file | Ok |
| S12 (added) | `repo_dir("/Users/me/my repo")` with `GUIDES_DIR=/g` | `/g/-Users-me-my-repo` |

`render_diff` (hunk ids shown as `<h1>`). The input is: `old.ts → new.ts` renamed with one hunk `@@ -1,2 +1,2 @@` (lines ` keep`, `-a`, `+b`); `img.png` added binary; `m.sh` with a mode change only (no hunks).

| # | Case | Expected |
|---|---|---|
| R1 | full | `### old.ts → new.ts (renamed)\n[<h1>] @@ -1,2 +1,2 @@\n keep\n-a\n+b\n\n### img.png (added)\nbinary file\n\n### m.sh (modified)` |
| R2 | `render_file(rename, 1)` | `### old.ts → new.ts (renamed)\n[<h1>] @@ -1,2 +1,2 @@\n keep\n… 2 more lines, read the file to see them` |
| R3 | a diff whose full rendering is exactly 400 000 UTF-16 units | the full rendering |
| R4 | the same plus one unit | every hunk cut to 30 lines |
| R5 | a 300 000-char line of `é` (2 UTF-8 bytes, 1 UTF-16 unit each) | counted as 300 000, not 600 000 |
| R6 | the prompt with `pr` = `The change is GitHub pull request #7.` | contains `"file by file.\n\nThe change is GitHub pull request #7.\n\nWhere the change doesn't do"` and `"on the hunk.\n\n<commits>"` |

### 9.10 Prompt checksums (added)

Render each prompt with literal placeholder values and compare SHA-256 over the UTF-8 bytes:
- guide: `start = "{start}"`, `stop = "{stop}"`, `log = "{log}"`, `diff = "{diff}"`

| Prompt | sha256 |
|---|---|
| guide, no PR | `e30de2f81daa29a04275727599bba535b10715357f7ca11f325ad2cb7ce790f4` |
| guide, pr = `{pr}` | `802436cb8ec5c03a47569e41dd6897d1dbad4b08cf35b528a7fb712534ced2df` |

---

## 10. Rune mapping and gaps

- **Async.** All backend calls run on C's tokio runtime. The `follow_guide` stream is drained in a task that calls `AppHandle::update(|s, _| …)` per item. Dropping the task or cancelling its token stops `watch_job`. That matters for GuideJob when a newer follow takes over.
- **AgentPicker**: D2 `PillSelect` (rune-kit `Select`). The failure popover uses `El::anchored`.
- **GuideDialog**: rune-kit `Dialog` (focus trap, Esc, inert background) counted in D1's `AppState.modal_depth`. The fixed 512 px height is set on the panel. The slide and fade reveal is `.motion` with a 220 ms cubic-out spring approximation, disabled under reduced motion.
- **GuideRunning**: the hairline sorter is D2's port. **Gap:** whether Rune can skew text (`skewY`). If it has no affine skew, draw the status unskewed at the same rect, or bake it into D2's figure renderer. D2 decides.
- **GuideView** is a FileDiff host like the files page: a `scroll_xy()` viewport, one `virtual_rows` list, `on_visible_rows` tracking and absolute overlays (§7.5 "FileDiff host", D3b-R24/R27/R30). `sticky_top` is not used, because it doesn't survive inside `virtual_rows`. Both the step-title and the step-column stickiness are overlays.
  - The state that depends on scroll (`top_file`, `top_section`, `reading`, `past`) comes from `on_visible_rows`, so no `Live` scroll bridge is needed for this view.
  - j/k and the "back to top" buttons use `tx.scroll_into_view(key)` with the smooth motion. Toggle-reviewed uses the instant variant.
  - **Gap (shared with D1/D3b):** whether `on_visible_rows` also fires when a row's measured height changes without scrolling (a file folds). If it doesn't, the host must recompute in the handler that changed the height.
  - The hover-intent timers (120 / 200 ms) are `tx.wake_after` plus a deadline in state, applied in `poll`. Use `on_hover_change` on the info button and the card only, never on rows.
  - "Pointer down outside closes" uses the root `.on_press` capture, or `.modal(click_outside)` semantics on the card.
  - Markdown goes through D5's `Markdown` config. There is no `{@html}`.
- **Process control**: `tokio::process::Command` with `kill_on_drop(false)`; use the explicit SIGTERM from R11 instead. On Windows (unverified platform) `Killer` falls back to `start_kill`.
- **Logging**: C's `log`.

---

## 11. Work packages

| WP | Contents | ~LOC | Depends on |
|---|---|---|---|
| **D4-WP1** runner core + Claude | `provider.rs`, `agent.rs` (options, R73 plumbing, Killer/StderrTail/Exited, SIGTERM, logging wrapper), `claude.rs` (argv, `ClaudeParser`, describe_tool, claude_tokens), stub-CLI test helper, tests L1–L9, P1–P2 | 900 | C (env, log, Error) |
| **D4-WP2** Codex runner | `codex.rs` (temp dir, schema file, argv, preamble, `CodexParser` with `finish`, drop/cleanup), tests C1–C20 | 650 | WP1 types (can start in parallel against the `AgentEvent` contract) |
| **D4-WP3** jobs | `jobs.rs` (`JobQueue`, `Job`, listeners, 5-minute retention, `watch_job`), tests J1–J11 | 300 | C |
| **D4-WP4** guide backend | `guide/*`: prompt (Appendix A), `render_diff`, `GUIDE_SCHEMA`, `start_guide` run, store (load/save/delete/list/ending_at/reconcile/prepare), progress, order, the API fns, tests G1–G10, A1–A2, X1–X3, S1–S12, R1–R6, prompt checksums | 1000 | WP1, WP3, D3a (git fns, parse_diff), D5 (`hunk_text`, `pr_context_of`), D7 (`check_pr_number`) |
| **D4-WP6** guide UI: job, dialog, running, saved, picker | `GuideJob` + `open_if_still`, GuideDialog, GuideRunning, SavedGuides, AgentPicker | 1200 | WP4 (or stubs), D1 (RefPicker, CommitList, modal, navigate, reload), D2 (Button, SegmentedControl, PillSelect, ToolText, sorter) |
| **D4-WP7a** GuideView row host | `view_rows.rs`: `GuideRow` list, estimates, `ColumnPad`, `content_width` and pinned frames, `on_visible_rows` (top_file, top_section, reading, past), the three overlays, scroll targets, find sources, `DiffHost` impl | 900 | WP4, D3b-WP3 (FileDiff host API), D1 SidebarLayout + `current_index` |
| **D4-WP7b** GuideView chrome | sidebar, rail, intro card, step title bar, step column, badges, review buttons, file rows, reviewed and step-file prefs, j/k/Esc, description popover with hover-intent timers | 1000 | WP7a (can start in parallel against its row enum), D5 markdown + Threads, D2 |

Parallelism:
- WP1 ∥ WP3 from the start, with WP2 alongside WP1.
- WP4 once WP1 and WP3 land; it can code against the WP1/WP3 signatures earlier.
- WP6 ∥ WP7a ∥ WP7b against stubbed backends. WP7a needs D3b-WP3's host API to integrate.

---

## 12. Contract notes and open questions

1. **Resolved (S3, contracts §3.4):** `html` / `summaryHtml` are dropped from `Guide` / `GuideSection`; old files carrying them load (unknown fields ignored). Original note: the `html` and `summaryHtml` fields are UI rendering artefacts. The Rust UI renders markdown natively, so contracts should drop them, or mark them `#[serde(skip)]`. Keep `changed` (section: bool, guide: count) and `earlier`, which are runtime-only and never written.
2. **`AgentEvent`.** Contracts must keep `result.turnCost`, although neither adapter sets it, and `content.contextTokens` optional. `ContentBlock.type` is `thinking | text | tool`.
3. **`AgentRun`.** The TS version holds a Node `ChildProcess`. In Rust it is `{events, child: Killer, stderr: StderrTail, exited: Exited}` as in §3, and D5 must use `Killer::kill()` for `job.child`.
4. **`Job<E>`.** It is generic over a `JobEvent` trait (`is_final`, `failed`). D5's `AskEvent` must implement it.
5. **Env access in tests.** Binaries and models are read from env **at call time**. C should provide `sloppy_core::env::var(name)` with a test-override map, so the runner tests need not mutate the process env (which is unsafe in Rust 2024).
6. **`repo_dir` slug.** It replaces per UTF-16 unit, so a non-BMP char becomes two `-`. C owns `paths`; please match this, or old folders for such repos will not be found.
7. **`GuideProgress`** is the only progress type now (`ExplainerProgress` is gone with the feature). It is not in the §10 shared list, so I define it locally in `sloppy-ai::guide`. Contracts should also drop `ExplainerRange`, `VisualExplainer`, `ExplainerEvent` and `ExplainerProgress`, and the `EXPLAINER_MODEL` / `CODEX_EXPLAINER_MODEL` env vars.
8. **Provider pref plumbing: resolved (S18).** `get_agent_provider()` reads the global `sloppy_core::prefs()` handle; no fn takes `&Prefs` or a provider argument (`generate_guide`, `ask_claude`).
9. **Changed user-facing strings.** The AgentPicker tooltip drops "and explainers" (§7.1). D1 must drop the `Visual explainer` view tab and the `view=explainer` URL value. An old URL carrying it should fall back to the default view.
10. **Guide draft deserialisation.** The old code crashed with a JS TypeError on a malformed `structured`. Rust maps any deserialisation failure to `<label> stopped without a guide`.
11. **`guide_ending_at` order.** It now sorts directory names, where it used OS readdir order. This only matters when two saved guides share a stop prefix.
12. **Old localStorage values** (reviewed and step-files keys, which live in Electron's leveldb) are not migrated unless C decides to import them. Users start with nothing reviewed.
13. **D3b host contract (D3b §12 item 12).** GuideView is the second FileDiff host. Resolved: there is no `page_rows` helper. GuideView uses `rows()` / `content_width()` / `header(overlay)` / `sticky_inset()` directly per group and splices in its own `GuideRow`s, as D1 does.

---

## Appendix A — guide prompt (`assets/guide-prompt.txt`)

Do a single-pass substitution of `{start}`, `{stop}`, `{log}`, `{diff}` and `{pr_block}`. Never re-scan substituted text: diffs can contain `{stop}`. Implement it as segment concatenation, or `format!` on a raw string; the text has no other braces.

`{pr_block}` is empty when there is no PR. Otherwise it is `"<pr context>\n\nWhere the change doesn't do what the description says, or does more than it says, point it out in the summary or in a note on the hunk.\n\n"`, inserted where the marker sits, immediately before `<commits>`. The file ends without a trailing newline.

```
You are preparing a guided code review of the changes between commit {start} and commit {stop} in this repository. A reviewer will read your guide section by section instead of going through the diff file by file.

{pr_block}<commits>
{log}
</commits>

The diff between the two commits. Every hunk starts with its id in square brackets:

<diff>
{diff}
</diff>

Split the change into sections a reviewer should read in order.

- Group hunks by purpose: one concept, behaviour or refactor per section, even when it spans several files. Treat commits as hints, not structure: fold fixup and follow-up commits into the section they belong to, and split a commit that does several unrelated things.
- Order sections so the core of the change comes first (the hunks that implement the new behaviour), then supporting changes (types, plumbing, call sites, tests), then chores (formatting, renames, config, dependency and lockfile updates, generated files). Set `kind` to core, supporting or chore to match.
- Give each section a short title and a rationale in markdown, one to four sentences, explaining why this part exists and what a reviewer should pay attention to. Don't narrate the diff line by line.
- Every hunk id must appear in exactly one section. Use only ids that appear in the diff. Within a section, list hunks in the order they should be read.
- `notes` are optional callouts on specific hunks: something subtle, risky, or worth a closer look, what the code alone doesn't say. Never restate what the lines plainly do, and don't invent concerns. Use them sparingly and leave the array empty when there is nothing to flag.
- `commits` lists the short shas of the commits that contributed to each section.
- `title` names the whole change; `summary` is two to four sentences of markdown on what it does and why.

You may read, search and list files in the repository to understand the surrounding code. Don't modify anything.
```

## Appendix C — schema (exact `JSON.stringify` output, passed byte-for-byte to `--json-schema` and written to `output-schema.json`)

`GUIDE_SCHEMA`:
```
{"type":"object","additionalProperties":false,"required":["title","summary","sections"],"properties":{"title":{"type":"string","description":"Short title for the whole change"},"summary":{"type":"string","description":"Markdown, 2-4 sentences on what the change does"},"sections":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["title","kind","rationale","commits","hunks","notes"],"properties":{"title":{"type":"string"},"kind":{"type":"string","enum":["core","supporting","chore"]},"rationale":{"type":"string","description":"Markdown: why this part exists"},"commits":{"type":"array","items":{"type":"string"}},"hunks":{"type":"array","items":{"type":"string"},"minItems":1},"notes":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["hunk","text"],"properties":{"hunk":{"type":"string"},"text":{"type":"string"}}}}}}}}}
```
