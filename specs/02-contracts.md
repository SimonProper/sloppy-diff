# 02 — Contracts (domain C)

This file holds what every domain builds against:
- the shared types
- the backend API surface
- the async and live conventions
- persistence and prefs
- environment variables
- errors, logging and timing
- process spawning
- JS-semantics helpers

Where a domain spec and this file disagree on a **type or name**, this file wins. Where they disagree on **argument passing** (borrowed vs owned, positional vs struct) or **algorithm**, the owning domain wins. The integrator reconciles the rest.

**Out of scope (U1):** the Visual explainer (3D) is not ported. The port drops the `ExplainerRange`, `ExplainerDraft`, `VisualExplainer`, `ExplainerEvent` and `ExplainerProgress` types, the `explainers.remote.ts` functions, the `explainers/` folder under `GUIDES_DIR`, and the `EXPLAINER_MODEL` / `CODEX_EXPLAINER_MODEL` variables. Old explainer files on disk are ignored, and an old `view=explainer` location param falls back to the default view. Nothing else in this file mentions the explainer.

## 1. Scope

Source files read for this spec, from the working tree. ✅ means read in full; ◐ means only the parts this spec needs.

**Shared type files**
- ✅ `src/lib/diff/types.ts`, ✅ `diff/split.ts`, ✅ `diff/hunks.ts` (+ ✅ `hunks.test.ts`)
- ◐ `diff/parse.ts` (hunk ids, lines 60–99)
- ✅ `refs.ts`, ✅ `repos.ts`
- ✅ `ask/types.ts`, ✅ `ask/span.ts` (+ ✅ `span.test.ts`), ✅ `ask/answer.ts`
- ✅ `guide/types.ts`, ✅ `guide/order.ts`, ✅ `guide/progress.ts`
- ✅ `pr/types.ts`
- ✅ `map/types.ts`
- ✅ `agents/types.ts`, ✅ `agents/places.ts`, ◐ `agents/steps.test.ts` (`nextMode`)
- ✅ `agent.ts`, ✅ `tabs.ts`
- ◐ `themes/themes.ts` (`TOKENS`, `UI`, `Roles`, `Shape`, `ThemeDef`), ◐ `theme.svelte.ts`
- ◐ `components/StepChip.svelte` (props)

**Page and routes**
- ✅ `routes/+page.server.ts`, ✅ `routes/no-diff.ts`, ✅ `routes/page.server.test.ts`
- ◐ `routes/+page.svelte` (view, url, navigate, diff and fresh handling)
- ✅ `routes/agents/+page.server.ts`, ✅ `routes/agents/terminal/+server.ts`, ✅ `routes/theme/+page.server.ts`
- ✅ `hooks.server.ts`

**Remote functions**
- ✅ every in-scope `*.remote.ts`: agent, repos, diff, guides, ask, map, pr, agents, terminals

**Server**
- ✅ `git.ts`, `log.ts`, `timing.ts`, `requests.ts`, `cache.ts` (+test)
- ✅ `guides.ts`, `threads.ts`, `agents.ts`, `terminals.ts`, `discover.ts`
- ✅ `claude.ts`, `agent.ts`, `provider.ts`, `provider-request.ts`, `jobs.ts`, `watch.ts`, `picker.ts`
- ◐ `gh.ts` (exec wrappers, write types), `ask.ts` (`Source`, `Question`, jobs, sessions dir), `sync.ts` (`run`), `lsp.ts` (spawn and close), `blast.ts` (dirs, launch), `generate.ts` (save)

**Client utilities**
- ✅ `errors.ts`, `storage.ts`, `prefs.ts`, `chunk.ts` (+test), `pr/refresh.ts`, `diff/folds.ts`, `agents/tabs.svelte.ts`, ✅ `vim.svelte.ts` (owned here: becomes the `vim` pref + app-state `vim_keys`, §4.4)
- ◐ `ask/threads.svelte.ts`, `WorktreeStrip.svelte`, `ResizeHandle.svelte`, `pr/CommentField.svelte`, `RepoList.svelte` + `RepoButton.svelte` (repo pick → `goto`, I16)
- a grep of every `readText|writeText|readJson|writeJson|remember(|localStorage|cookies` in `src`

**Electron and docs**
- ✅ `electron/main.ts`, `electron/server.ts`
- ◐ `README.md` (settings table)

**Domain specs reconciled:** the contract notes (§12) and provided interfaces (§3) of 10, 20, 30, 31, 40, 50, 60, 70 and 80; the Rune answers 19–20 in 90; `05-supervisor-log.md` (U1, S1–S16, I3, I8–I11, I15, I16).

**This domain owns** `sloppy-core` and the `sloppy-app::bridge` and `sloppy-app::nav` modules. It also fully specifies the ports of D1's `cache.ts`, `timing.ts`, `log.ts`, `errors.ts`, `requests.ts`, `storage.ts`, `prefs.ts` and `chunk.ts`, which live in `sloppy-core`; D1 consumes them and does not re-specify them.

## 2. Crates and modules

```
sloppy-core/src/
  lib.rs           init(rt Handle), init_for_tests(), spawn(), Live<T>, live_result(), re-exports
  error.rs         Error, ProcessError, GitError (alias), Failure, Result (C-R6)
  env.rs           var(), override_var(), test_lock(), login_path() (C-R1, C-R2)
  paths.rs         path_slug, guides_dir, repo_dir, resources_dir, … (§8.1)
  json.rs          write_json_tabs, write_json_compact, atomic_write, now_iso, now_ms
  js.rs            JS-semantics helpers (C-R24)
  linkify.rs       linkify::find (C-R24), shared by D5's pre-pass and D7's sanitiser
  process.rs       Cmd, Output, Spawned, Killer, Exited, StderrTail (§11)
  prefs.rs         Prefs, prefs(), keys (C-R13, §8.3)
  serde_util.rs    is_false
  log.rs           log, logged (C-R8)
  timing.rs        Timing (C-R9)
  chunk.rs         chunk: items.chunks(size), each run a Vec, the last one shorter (chunk.ts)
  cache.rs         remember, cached_diff/store_diff/clear_diffs, Revalidated, revalidate_pr,
                   recent_read, forget_pr, pr_key, prs_key (C-R21, C-R22)
  types/
    highlight.rs   Language, TokenType, TokenRole, role_of, LineToken (§3.0; variants authoritative in D3a §5)
    diff.rs        LineKind, DiffLine, Hunk, ChangeMode, ChangeSummary, FileChanges, FileStatus,
                   DiffFile, Layout, Width, WholeFile, LineStats, hunks.ts helpers
    refs.rs        Branch, BranchKind, Commit, CommitInfo, BranchBase, BranchInfo, same_sha, time_ago
    repos.rs       FoundRepo, Scan, repo_name
    ask.rs         Side, LineSpan, Anchor, lines_of, Step, Role, Message, Thread, ThreadsFile, Scope,
                   branch_scope, check_scope, check_thread_id, new_thread_id, Elsewhere*, AskEvent,
                   Suggestion, ShownSuggestion, Question, ContextRef, Source, span.ts helpers
    guide.rs       SectionKind, GuideNote, GuideSection, GuideDraft*, Guide, GuideListing, GuideEvent,
                   KINDS, order_sections, StepChip
    pr.rs          PullRequest, PrComment, CommentPlace, …, Replying, ReviewTarget, PrView, PR_VIEWS,
                   PrSummary, MergeOptions, VerdictEvent, PrChange (+ FromStr impls)
    map.rs         NodeStatus, MapNode, UseKind, MapEdge, ChangeMap, Way, NodeRef
    agents.rs      Mode, MODES, Effort, EFFORTS, Decision, check_*, next_mode, cycles_mode, Item, Session,
                   Task, SessionSummary, Worktree, Sync, Operation, WorktreeStatus, FetchState,
                   AgentSettings, ModelOption, TerminalInfo, TerminalEvent, Scripts
    provider.rs    AgentProvider, AGENT_PROVIDERS, provider_label
    page.rs        DiffMode, Inputs, BranchSelection, Lane, ResolvedRange, Selection, PageData,
                   DiffPayload, Tab, modes, HEADER, AgentsPage
    results.rs     names for anonymous remote-function results (§3.11)
    theme.rs       ThemeMode, CustomTheme, Roles, Shape, ThemeDef
sloppy-app/src/
  bridge.rs        Query<T>, LiveQuery<T>, LiveHandle, Bridge<S> (§4.2)
  nav.rs           Route, Location, DiffRequest::from_location, PageLoadEvent (§5)
```

**Re-exports so domain paths keep working:**
- `sloppy_diff::highlight` re-exports `Language, TokenType, TokenRole, role_of, LineToken`. They live in core because `DiffLine` and `WholeFile` embed them.
- `sloppy_diff` re-exports the hunks.ts helpers (`widest`, `columns_of`, `find_hunk`, `line_stats`, `tinted`, `span_at`), which D1, D5 and D7 import from there.
- `sloppy_ask` re-exports the scope and span helpers of §3.3, which D3b, D6 and D7 import from there.
- `sloppy_git` re-exports `GitError`.

**Types other domains share but a domain defines** (contracts only references them):

| Type | Defined in |
|---|---|
| `Place`, `Tabs`, `LoadOutcome`, `Signal`, `ShownDiff`, `Nav` | D1 §3.2, §5 (`sloppy_app::ui::shell`, `sloppy_app::page`) |
| `ThemeStore`, `Theme`, `TokenStyle`, `Radius` | D2 §3 (`sloppy_app::ui::visual`) |
| `SplitRow`, `TreeNode`, `Gaps`, `Sources` | D3a §5 (`sloppy_diff`) |
| `DiffViewState`, `RowIndex`, `RowRef`, `DiffCopy`, `DiffHost`, `FileDiff` | D3b §3 (`sloppy_app::ui::diff`) |
| `AgentEvent`, `AgentEvents`, `AgentRun`, `AgentOptions`, `Purpose`, `JobQueue`, `Job`, `GuideProgress`, `RangeInfo`, `GuideRange`, `BranchStatus` | D4 §3, §5 (`sloppy-ai`) |
| `Answer`, `AskRequest`, `AskResponse`, `Threads`, `EditorState` | D5 §3 (`sloppy-ask`, `sloppy_app::ui::ask`) |
| `Reporter`, `Hold`, `BlastSource`, `MapRange` | D6 §3 (`sloppy-lsp`) |
| `PrRead`, `Added`, `About`, `Placed`, `ReviewMark` | D7 §3 (`sloppy-gh`) |
| `StartSession`, `Shown`, `FzfHit` | D8 §3 (`sloppy-agents`) |
| `Revalidated<T>` | §6 C-R22 (`sloppy_core::cache`) |

**Dependencies of `sloppy-core`:**
- `serde`, `serde_json`, `thiserror`
- `tokio` (`rt-multi-thread`, `process`, `io-util`, `fs`, `time`, `sync`, `macros`, `signal`)
- `tokio-util` (`CancellationToken`)
- `futures`, `async-stream`
- `chrono`, `dirs`, `regex`, `uuid` (v4), `rand`
- `icu_collator` (with compiled data), `libc` (SIGTERM, unix)
- `form_urlencoded`, used by `sloppy-app::nav`; listed here so both crates share one version

It has **no** Rune dependency.

## 3. Shared types

### Conventions for every shared type

**Derives and naming**
- Every struct and enum derives `Debug, Clone, PartialEq, Serialize, Deserialize`, plus `Eq, Hash, Copy` where possible.
- Structs use `#[serde(rename_all = "camelCase")]`. Field names are snake_case and serde maps them back to the old JSON names, so old files round-trip.
- Type names are the TS names, with these exceptions (S12):
  - the page's `Mode` is **`DiffMode`**
  - the theme's `Mode` is **`ThemeMode`**
  - the agents' `Mode` stays **`Mode`**
  - anonymous TS shapes are named in §3.11 and in the domain specs
- `PartialEq` matters: D1 swaps in a fresh PR read only when it differs (old `JSON.stringify` compare), so `Selection`, `PullRequest`, `PrSummary` and everything they hold derive `PartialEq` and `Serialize`.

**Optional and flag fields**
- An optional field (`x?: T`) is `Option<T>` with `#[serde(default, skip_serializing_if = "Option::is_none")]`. A nullable field (`T | null`) is `Option<T>` without the skip.
- A literal-`true` flag (`x?: true`) is `bool` with `#[serde(default, skip_serializing_if = "is_false")]`.

**Derived fields**
- Fields computed when a file is loaded, and never written, use `#[serde(default, skip_serializing)]`. They are:
  - `Thread.outdated`
  - `Guide.changed`, `Guide.earlier`, `GuideSection.changed`
  - `Message.suggestions`, `Message.display`, `ShownSuggestion.display`
- **There are no HTML strings anywhere** (S3), and old HTML fields found in stored files are ignored on read:
  - Highlighted code is `text` plus `tokens: Vec<LineToken>`.
  - Rendered markdown is replaced by the markdown source, plus a derived `display` markdown where D5 needs one.
  - GitHub's `bodyHTML` is turned by D7's `github_markdown` into a sanitised Markdown string (S13). It goes in `PullRequest.body_md` and `PrComment.body_md` (D7's `body_html` / `html`), next to the raw `body` that is edited and quoted. There is no `GhDoc` or other document tree; every Markdown string is drawn by the one rune-kit `Markdown` renderer.

**Units**
- Column offsets (`DiffLine.spans`, `LineToken`) are **UTF-8 byte offsets relative to the line's `text`**, on char boundaries. The TS used UTF-16 offsets.
- Line indices (`LineSpan.start` and `end`) are unchanged.
- ISO timestamps are written in the JS `toISOString()` form, `YYYY-MM-DDTHH:MM:SS.sssZ` (`now_iso()`).
- Millisecond epochs (`syncedAt`, `doneAt`, `seenAt`, `updatedAt`, `FetchState.at`) are `f64`, because some come from mtimes.
- Counts and line numbers are `u32`, PR numbers `u64`, costs `f64`, token counts `u64`.

```rust
pub fn is_false(b: &bool) -> bool { !*b }   // serde_util.rs
```

### 3.0 Highlighting (`types/highlight.rs`; variants authoritative in 30-diff-engine.md §5)

```rust
#[serde(rename_all = "lowercase")]
pub enum Language { Bash, Cpp, Css, Go, Html, Javascript, Json, Markdown, Python, Rust, Sql, Svelte, Toml, Tsx, Typescript, Yaml }
// as_str(): "bash","cpp","css","go","html","javascript","json","markdown","python","rust","sql","svelte","toml","tsx","typescript","yaml"

/// One highlighted run within one line: byte offsets relative to the line, sorted, non-overlapping; gaps are Fg text.
pub struct LineToken { pub start: u32, pub end: u32, pub ty: TokenType }

/// Every twinkleplop token name in themes.ts TOKENS (100). Variants are the UpperCamelCase of these names;
/// serde/as_str()/from_name() use the snake_case names exactly:
#[serde(rename_all = "snake_case")]
pub enum TokenType { /* boolean comment identifier keyword number operator punctuation regex string template attribute
  builtin class_name constant decorator lifetime namespace parameter property type variable variant function attr_name
  doctype entity tag_name css_variable selector selector_class selector_id selector_pseudo unit changed changed_marker
  deleted deleted_marker hash heading inserted inserted_marker label autolink bold code code_block code_language italic
  link_text strike url url_link url_title autolink_open autolink_close bold_open bold_close code_open code_close
  italic_open italic_close link_text_open link_text_close strike_open strike_close blockquote_marker code_fence
  front_matter_marker heading_marker hr list_marker task_marker escape hard_break expression svelte_block
  svelte_directive output prompt prompt_prefix raw_code_block raw_front_matter raw_json raw_markup raw_script
  raw_shell raw_style raw_svelte_expression string_escape format attr_sigil bit array_table_header datetime
  block_scalar_header directive doc_marker plain_scalar tag null */ }

/// The colour roles D2 maps per theme (25).
pub enum TokenRole { Boolean, Comment, Variable, Keyword, Number, Operator, Punct, Regex, String, Attribute, Builtin,
                     Type, Constant, Decorator, Namespace, Parameter, Property, Function, Escape, Tag, Heading,
                     Fg, Add, Del, Mod }

/// Verbatim TOKENS map (themes.ts:14–115); the full table is 30-diff-engine.md §5 "TokenRole".
pub fn role_of(t: TokenType) -> TokenRole;

impl TokenType {
    pub const COUNT: usize = 100;
    pub const ALL: [TokenType; Self::COUNT];          // in the order above (TOKENS order); `ty as usize` = index in ALL
    pub fn from_name(name: &str) -> Option<TokenType>;
    pub fn as_str(self) -> &'static str;
}
impl Language { pub fn from_name(name: &str) -> Option<Language>; pub fn as_str(self) -> &'static str; }
```

**How tokens are coloured.**
- D2 colours **per `TokenType`**, not per role: `Theme::token(ty: TokenType) -> TokenStyle { color: Option<Color>, bold, italic, underline, strike }` (20-visual.md §3.1, §6.6). The defaults take per-token colours from twinkleplop theme-github, which don't follow TOKENS.
- `role_of` is used only to build the per-token tables of the role-based themes.
- `TokenType::as_str()` also keys the old per-token CSS-var overrides (`--twp-<token>`) of custom themes.
- D3b applies the whole `TokenStyle`, including bold, italic, underline and strike.
- Text outside any token inherits the row's text colour (`Fg`).
- `SyntaxToken` and `SyntaxRole` (earlier drafts) do not exist. Everything uses `LineToken` and `TokenType`.

### 3.1 Diff model (`types/diff.rs`; behaviour D3a)

```rust
#[serde(rename_all = "lowercase")] pub enum LineKind { Ctx, Add, Del }

pub struct DiffLine {
    pub kind: LineKind,
    pub text: String,
    pub old: Option<u32>,     // None for additions
    pub new: Option<u32>,     // None for deletions
    #[serde(default, skip_serializing_if = "is_false")] pub no_newline: bool,
    /// syntax tokens (replaces TS `html`), filled by sloppy_diff::highlight_files; empty without a grammar. Not persisted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub tokens: Vec<LineToken>,
    /// [start, end) byte ranges of what is actually new, Some when a change engine ran; may be zero-width. Not persisted.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub spans: Option<Vec<(u32, u32)>>,
    #[serde(default, skip_serializing_if = "is_false")] pub reformatted: bool,
}

pub struct Hunk {
    /// PERSISTED AND COMPATIBILITY-CRITICAL: saved in guides (sections.hunks, notes.hunk) and threads (anchor.hunk),
    /// so it must equal the old app's id byte for byte. See C-R20 (FNV-1a over UTF-16 code units, base 36, ≥7 digits).
    pub id: String,
    pub header: String,
    pub section: String,      // text after the closing @@
    pub old_start: u32, pub old_lines: u32, pub new_start: u32, pub new_lines: u32,
    pub lines: Vec<DiffLine>,
}

#[serde(rename_all = "lowercase")] pub enum ChangeMode { Lines, Tokens }        // default Tokens
pub struct ChangeSummary { pub mode: ChangeMode, pub formatting_only: u32 }
pub struct FileChanges { pub formatting_only: bool }
#[serde(rename_all = "lowercase")] pub enum FileStatus { Modified, Added, Deleted, Renamed, Copied }

pub struct DiffFile {
    pub id: String,           // "file-<index>" in tree order
    pub old_path: String, pub new_path: String,
    pub status: FileStatus, pub binary: bool,
    pub hunks: Vec<Hunk>,
    pub additions: u32, pub deletions: u32,
    pub language: Option<String>,   // Language::as_str()
    #[serde(default, skip_serializing_if = "Option::is_none")] pub changes: Option<FileChanges>,
}

#[serde(rename_all = "lowercase")] pub enum Layout { Unified, Split }           // default Split (split.ts)
#[serde(rename_all = "lowercase")] pub enum Width { Full, Max }                 // default Max (ChangesToolbar)

/// getWholeFile: lines without "\n" (a trailing "\n" adds no empty last line), and each line's tokens.
pub struct WholeFile { pub text: Vec<String>, pub tokens: Vec<Vec<LineToken>> }

pub struct LineStats { pub additions: u32, pub deletions: u32, pub lines: u32 }
```

**Helpers from `hunks.ts`.** `hunk_id` itself is implemented by D3a.

- **`widest(lines) -> usize`.** The longest `text` after replacing each `\t` with 8 spaces, counted in chars. The TS counted UTF-16 units, so the two differ only for astral characters (D3a Q2).
- **`columns_of(files) -> usize`.** `min(120, max(80, longest))` over all hunks of all files.
- **`find_hunk(files, id) -> Option<(&DiffFile, &Hunk)>`.** The first file with a hunk of that id.
- **`line_stats(hunks) -> LineStats`.** `lines` is the sum of `lines.len()`. `additions` and `deletions` count the `Add` and `Del` lines.
- **`tinted(line) -> bool`.** `kind != Ctx && spans.map_or(true, is_empty) && !reformatted`.
- **`span_at(files, path, side, line, start_line = line) -> Option<LineSpan>`:**
  1. Take the first file with `new_path == path || old_path == path`.
  2. In each hunk, find the first index whose number on `side` equals `start_line`, and the first whose number equals `line`.
  3. Return `{hunk, start, end, side: Some(side)}` for the first hunk where both exist and `start <= end`.

`chunk(items, size)` (chunk.ts) is `items.chunks(size).map(<[_]>::to_vec)`: runs of `size`, the last one shorter, none for an empty input.

**File identity (D3b note 3).** Svelte caches compared objects with `===`. In Rust:
- `DiffPayload.files` is an `Arc<Vec<DiffFile>>`.
- `DiffPayload.files_version` (a `u64` from a global counter) is new for every freshly built file vector, and is kept by D1's `same()`.
- A per-file cache keys on `(files_version, file.id)`. A per-vector cache may compare with `Arc::ptr_eq`.
- Never rely on address identity of a plain `&DiffFile`.
- D3b's builder signatures that take `Arc<DiffFile>` / `&[Arc<DiffFile>]` and D6's `Arc<[DiffFile]>` are to be aligned on this shape: hosts pass `&Arc<Vec<DiffFile>>` plus an index (or `&DiffFile`) and `files_version` (§15).

### 3.2 Refs and repos (`types/refs.rs`, `types/repos.rs`)

```rust
#[serde(rename_all = "lowercase")] pub enum BranchKind { Local, Remote, Tag }
pub struct Branch { pub name: String, pub kind: BranchKind, pub sha: String, pub current: bool, pub date: String, pub subject: String }
pub struct Commit { pub sha: String, pub subject: String, pub author: String, pub date: String,
                    pub refs: Vec<String>, pub parents: Vec<String> /* short, first = its line */ }
pub struct CommitInfo { pub sha: String, pub subject: String, pub author: String, pub date: String, pub parents: Vec<String>,
                        pub body: String, pub hash: String, pub parent_hashes: Vec<String> }
pub struct BranchBase { pub name: String, pub merge_base: String, pub merged: bool }          // git.ts, shared
pub struct BranchInfo { pub name: String, pub base: String, pub merge_base: String, pub merged: bool,
                        pub tip: String, pub commits: Vec<Commit> /* oldest first */ }        // git.ts, shared
pub struct FoundRepo { pub path: String, pub name: String, pub branch: Option<String>, pub active: Option<String>, pub remote: Option<String> }
pub struct Scan { pub home: String, pub roots: Vec<String>, pub repos: Vec<FoundRepo>, pub scanned_at: String,
                  pub ms: u64, pub folders: u64, pub truncated: bool }
```

**Helpers**
- **`same_sha(a, b)`.** `a == b || (a.len() >= 7 && b.len() >= 7 && (a.starts_with(b) || b.starts_with(a)))`.
- **`time_ago(iso, now_ms: f64) -> String`.**
  1. Compute `v = max(0, (now − parse(iso)) / 1000)`.
  2. Walk the units `[(60,s),(60,m),(24,h),(7,d),(4.35,w),(12,mo),(∞,y)]`.
  3. For the first unit with `v < size`, return `"now"` if the unit is `s`, else `floor(v)` followed by the unit. Otherwise divide `v` by `size` and go on.
  4. If `iso` doesn't parse as RFC 3339, return `""`.
- **`repo_name(path)`.** The last non-empty `/` segment, or `path` itself when there is none.

### 3.3 Ask and threads (`types/ask.rs`; behaviour D5)

```rust
#[serde(rename_all = "lowercase")] pub enum Side { Old, New }

pub struct LineSpan { pub hunk: String, pub start: u32, pub end: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub side: Option<Side> }

/// TS: Anchor extends Partial<LineSpan>
pub struct Anchor {
    #[serde(default, skip_serializing_if = "Option::is_none")] pub hunk: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub start: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub end: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub side: Option<Side>,
    pub path: String,      // "" = whole change
    pub label: String,     // "line 12", "lines 12–15", "whole file", "whole change"
    pub code: String,      // the lines as asked, "+"/"-"/" " prefixed, "\n"-joined
}
/// Some when hunk is Some; a missing start/end reads as 0 (undefined in TS, never written by the app)
pub fn lines_of(a: &Anchor) -> Option<LineSpan>;

#[serde(tag = "type", rename_all = "lowercase")]
pub enum Step { Thinking { text: String },
                Tool { text: String, #[serde(default, skip_serializing_if = "Option::is_none")] detail: Option<String> },
                Text { text: String } }

#[serde(rename_all = "lowercase")] pub enum Role { User, Assistant }

pub struct Message {
    pub role: Role,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub context: Option<Vec<Anchor>>,
    pub created_at: String,
    /// derived on load (old `html`): the answer's display markdown, placed suggestion blocks cut out
    #[serde(default, skip_serializing)] pub display: Option<String>,
    /// derived on load
    #[serde(default, skip_serializing)] pub suggestions: Vec<ShownSuggestion>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub steps: Option<Vec<Step>>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub thinking_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub thinking_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub cost: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub duration_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub provider: Option<AgentProvider>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub error: Option<String>,
}

pub struct Thread {
    pub id: String,                // ^[0-9a-f]{12}$
    pub anchor: Anchor,
    pub messages: Vec<Message>,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub provider: Option<AgentProvider>,   // None = Claude
    #[serde(default, skip_serializing_if = "Option::is_none")] pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub session_cost: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub session_tokens: Option<u64>,
    #[serde(default, skip_serializing)] pub outdated: bool,                                           // derived
    #[serde(default, skip_serializing_if = "is_false")] pub blast: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub effort: Option<Effort>,
}
/// threads/<scope>.json
pub struct ThreadsFile { pub version: u32 /* 1 */, #[serde(default)] pub threads: Vec<Thread> }

/// Validated newtype; only check_scope / branch_scope / Scope::worktree() construct it.
#[serde(try_from = "String", into = "String")]
pub struct Scope(String);
impl Scope { pub fn worktree() -> Scope; pub fn as_str(&self) -> &str; }

pub struct ElsewhereAnchor { pub path: String, pub label: String }
pub struct ElsewhereThread { pub id: String, pub question: String, pub anchor: ElsewhereAnchor, pub at: String }
pub struct Elsewhere { pub scope: Scope, pub kind: DiffMode, pub label: String,
                       pub params: Vec<(String, String)> /* ordered: {pr}|{branch}|{from,to}|{} */,
                       pub threads: Vec<ElsewhereThread> /* newest first */ }

#[serde(tag = "type", rename_all = "snake_case")]
pub enum AskEvent { Status { text: String }, Thinking { text: String },
                    Tool { text: String, #[serde(default, skip_serializing_if = "Option::is_none")] detail: Option<String> },
                    Text { text: String }, ThinkingTokens { tokens: u64 }, Done { thread: Thread }, Error { message: String } }
// implements sloppy_ai::JobEvent: is_final = Done|Error, failed(m) = Error{message: m}

#[serde(tag = "kind", rename_all = "lowercase", rename_all_fields = "camelCase")]
pub enum Suggestion {
    Review { path: String, side: Side,
             #[serde(default, skip_serializing_if = "Option::is_none")] line: Option<u32>,
             #[serde(default, skip_serializing_if = "Option::is_none")] start_line: Option<u32>,
             body: String },
    Reply { thread: String, body: String },
}
pub struct ShownSuggestion {
    #[serde(flatten)] pub suggestion: Suggestion,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub span: Option<LineSpan>,
    /// derived (old `html`): the body's display markdown
    #[serde(default, skip_serializing)] pub display: Option<String>,
}

/// server/ask.ts
pub struct Source { pub root: String, pub scope: Scope, pub from: String, pub to: String /* "" = worktree */,
                    #[serde(default, skip_serializing_if = "Option::is_none")] pub pr: Option<u64> }

/// untagged: an object with `hunk` is a Span
#[serde(untagged)] pub enum ContextRef { Span(LineSpan), Path { path: String } }

pub struct Question {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub span: Option<LineSpan>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub thread: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub context: Option<Vec<ContextRef>>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub section: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub retry: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub blast: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub effort: Option<Effort>,
}
```

`Answer`, the `follow_answer` item with `{status, steps, text, thinking_tokens, thread?, error?}`, is D5-local. So are its fold and `AskRequest` / `AskResponse`.

**`Message.display`** (I15) is filled by `prepare_threads` / `renderThread`: the answer text with placed suggestion blocks cut out (D5-R14). `None` means "not prepared"; the UI then falls back to `sloppy_ask::display_text(text, files)`. `ShownSuggestion.display` is the body's display Markdown, prepared the same way.

**Suggestion bodies** are length-checked in UTF-16 units (`js::utf16_len`, `MAX_BODY` 65 536), as the TS did (D7 note 9).

**Scope and id helpers**
- **`branch_scope(name)`.** `"branch-"` followed by `encodeURIComponent(name)`. That keeps `A–Z a–z 0–9 - _ . ! ~ * ' ( )` and writes every other UTF-8 byte as `%XX` in uppercase hex.
- **`check_scope(s)`.** Matches `^(worktree|pr-[1-9][0-9]{0,9}|branch-[\w.~!'()*%-]{1,240}|[0-9a-f]{4,64}\.\.[0-9a-f]{4,64})$`, where `\w` is ASCII. Fails with `Invalid scope: {s}`.
- **`check_thread_id(id)`.** Matches `^[0-9a-f]{12}$`. Fails with `Invalid thread: {id}`.
- **`new_thread_id()`.** 6 random bytes as lowercase hex.

**Span helpers (`span.ts`)**
- **`in_span(span, index, line, side)`.**
  - False when `index` is outside `[start, end]`.
  - False when both `span.side` and `side` are Some and differ.
  - Otherwise: when `span.side` is `Old`, `kind != Add`; when it is `New`, `kind != Del`; when it is None, true.
- **`span_lines(hunk, span)`.** `lines[start..=end]`, filtered with `in_span(span, start + i, l, None)`.
- **`span_numbers(hunk, span) -> Option<(Side, u32, u32)>`.**
  1. The side is `span.side`, else `New` if any covered line has a new number, else `Old`.
  2. Collect the Some numbers on that side.
  3. Return None when there are none, else `(side, min, max)`.
- **`span_label(hunk, span)`.**
  - `"no lines"` when there are no numbers.
  - Otherwise `line {first}` or `lines {first}–{last}` (U+2013), followed by `" (old)"` on the old side.
- **`with_picked(files, picked, text)`.** Each pick becomes one part, and the result is `[...parts, text].join("\n\n")`.
  - An anchor whose hunk is not found (or None) becomes `` The whole of `{path}`, as changed here. ``.
  - Any other anchor becomes `` {label} of `{path}`:\n\n```diff\n{marked span_lines}\n``` ``.
- **`split_picked(message) -> (Vec<Anchor>, String)`.** Repeatedly strip a leading match of one of these patterns:
  - `` ^(.+?) of `([^`\n]+)`:\n\n```diff\n([\s\S]*?)\n```(?:\n\n|$) ``, giving `{path: $2, label: $1, code: $3}`
  - `` ^The whole of `([^`\n]+)`, as changed here\.(?:\n\n|$) ``, giving `{path: $1, label: "whole file", code: ""}`

  Return the anchors collected and the rest of the message.

### 3.4 Guides (`types/guide.rs`; behaviour D4)

```rust
#[serde(rename_all = "lowercase")] pub enum SectionKind { Core, Supporting, Chore }
pub struct GuideNote { pub hunk: String, pub text: String }
pub struct GuideSection {
    pub id: String,                // "s1".. or "other"
    pub title: String, pub kind: SectionKind,
    pub rationale: String,         // markdown
    #[serde(default)] pub commits: Vec<String>,
    pub hunks: Vec<String>,        // hunk ids, reading order (persisted, C-R20)
    #[serde(default)] pub notes: Vec<GuideNote>,
    #[serde(default, skip_serializing)] pub changed: bool,      // derived
}
pub struct GuideDraftSection { pub title: String, pub kind: SectionKind, pub rationale: String,
    #[serde(default)] pub commits: Vec<String>, pub hunks: Vec<String>, #[serde(default)] pub notes: Vec<GuideNote> }
pub struct GuideDraft { pub title: String, pub summary: String, pub sections: Vec<GuideDraftSection> }
/// <repoDir>/<start>..<stop>.json (tab JSON). Old files may carry summaryHtml/html: ignored.
pub struct Guide {
    pub version: u32, pub repo: String, pub start: String, pub stop: String,
    pub created_at: String, pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub provider: Option<AgentProvider>,  // None = Claude
    pub title: String, pub summary: String,
    pub sections: Vec<GuideSection>,
    #[serde(default, skip_serializing)] pub earlier: bool,      // derived
    #[serde(default, skip_serializing)] pub changed: u32,       // derived
}
pub struct GuideListing { pub repo: String, pub title: String, pub start: String, pub stop: String, pub created_at: String, pub sections: u32 }
#[serde(tag = "type", rename_all = "lowercase")]
pub enum GuideEvent { Status { text: String }, Tool { text: String }, Done { start: String, stop: String }, Error { message: String } }
// implements sloppy_ai::JobEvent: is_final = Done|Error, failed(m) = Error{message: m}

/// StepChip props (D2's `step_chip`, D4 builds them; D4's local `Step` and D3b's `also(Vec<Step>)` are this type):
/// another step a file is read in

pub struct StepChip { pub n: u32, pub title: String,
                      /// element key scrolled to on press (old href "#…"): the file in that step, or the step once reviewed
                      pub target: String,
                      pub done: bool }
```

**`KINDS`** is `[(Core, "Core"), (Supporting, "Supporting"), (Chore, "Chores")]`.

**`order_sections`** returns the Core sections, then Supporting, then Chore. The sort is stable within each kind.

`GuideProgress {status, tools, done, error}`, the `follow_guide` item, and its fold are D4's (`sloppy_ai::guide`, D4 note 7). It is the only progress type.

### 3.5 Pull requests (`types/pr.rs`; behaviour D7)

```rust
pub struct PrIssue { pub number: u64, pub title: String, pub url: String }
pub struct PullRequest {
    pub id: String, pub number: u64, pub title: String,
    /// raw Markdown as written: edited, quoted to the agent, used in the squash message and ReviewNav's excerpt
    pub body: String,
    /// sanitised Markdown = github_markdown(body, bodyHTML) (S13, 70-pr.md §5.4, §6.6); what the UI renders.
    /// "" = nothing said. D7's text calls it `body_html`. Not persisted, so the serde name is free.
    pub body_md: String,
    pub url: String, pub author: String, pub avatar: String,
    pub state: PrState, pub is_draft: bool, pub mergeable: Mergeable,
    pub behind: Option<u32>,
    pub reviewers: Vec<Reviewer>, pub checks: Option<Checks>, pub issues: Vec<PrIssue>,
    pub base_ref_name: String, pub head_ref_name: String, pub base_ref_oid: String, pub head_ref_oid: String,
    pub comments: Vec<PrComment>, pub threads: Vec<ReviewThread>,
    pub pending_review_id: Option<String>,
    pub mine: bool, pub merge_state: MergeState,
    pub can_edit: bool, pub can_merge: bool, pub can_update_branch: bool,
    pub merge_methods: Vec<MergeMethod>,
    pub head_owner: String, pub branch_to_delete: Option<String>, pub viewer_avatar: String,
}
#[serde(rename_all = "UPPERCASE")] pub enum PrState { Open, Closed, Merged }
#[serde(rename_all = "UPPERCASE")] pub enum Mergeable { Mergeable, Conflicting, Unknown }
/// removeComment/updateComment `kind`, PrComment.deletable/editable. FromStr error "Invalid comment"
#[serde(rename_all = "lowercase")] pub enum CommentPlace { Issue, Thread }
pub struct PrComment {
    pub id: String, pub author: String, pub avatar: String,
    pub body: String,                                  // raw Markdown
    pub created_at: String, pub url: String, pub pending: bool,
    /// sanitised Markdown = github_markdown(body, bodyHTML), like PullRequest.body_md; D7's text calls it `html`
    pub body_md: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub review: Option<ReviewState>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub threads: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub deletable: Option<CommentPlace>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub editable: Option<CommentPlace>,
}
/// FromStr error "Invalid merge method"
#[serde(rename_all = "UPPERCASE")] pub enum MergeMethod { Squash, Merge, Rebase }
#[serde(rename_all = "SCREAMING_SNAKE_CASE")] pub enum MergeState { Clean, HasHooks, Unstable, Behind, Blocked, Dirty, Draft, Unknown }
#[serde(rename_all = "SCREAMING_SNAKE_CASE")] pub enum ReviewState { Approved, ChangesRequested, Commented, Dismissed }
#[serde(rename_all = "SCREAMING_SNAKE_CASE")] pub enum ReviewerState { Approved, ChangesRequested, Commented, Dismissed, Requested }
pub struct Reviewer { pub name: String, pub avatar: String, pub state: ReviewerState }
pub struct Checks { pub failing: u32, pub running: u32, pub passed: u32, pub skipped: u32, pub runs: Vec<Check> /* failing first */ }
#[serde(rename_all = "lowercase")] pub enum CheckOutcome { Failing, Running, Passed, Skipped }
pub struct Check { pub name: String, pub workflow: String, pub outcome: CheckOutcome, pub url: String, pub seconds: Option<f64> }
pub struct ReviewThread {
    pub id: String, pub path: String, pub file: bool,
    pub line: Option<u32>, pub start_line: Option<u32>, pub side: Side,
    pub is_resolved: bool, pub is_outdated: bool, pub can_resolve: bool,
    pub diff_hunk: String, pub comments: Vec<PrComment>,
}
#[serde(rename_all = "lowercase")] pub enum PrView { All, Review, Mine }      // default All
pub const PR_VIEWS: [PrView; 3] = [PrView::All, PrView::Review, PrView::Mine];
#[serde(rename_all = "SCREAMING_SNAKE_CASE")] pub enum ReviewDecision { Approved, ChangesRequested, ReviewRequired }
#[serde(rename_all = "SCREAMING_SNAKE_CASE")] pub enum MyReview { Approved, ChangesRequested, Commented }
pub struct PrSummary {
    pub number: u64, pub title: String, pub author: String,
    pub head_ref_name: String, pub base_ref_name: String, pub is_draft: bool, pub updated_at: String,
    pub review_decision: Option<ReviewDecision>, pub mine: bool, pub requested: bool, pub reviewed: Option<MyReview>,
}
pub struct MergeOptions {
    pub method: MergeMethod,
    pub head: String,          // full 40-hex head the page showed
    #[serde(default, skip_serializing_if = "Option::is_none")] pub headline: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub delete_branch: Option<String>,   // ref node id
}
/// FromStr error "Invalid review"
#[serde(rename_all = "SCREAMING_SNAKE_CASE")] pub enum VerdictEvent { Comment, Approve, RequestChanges }
pub const VERDICT_EVENTS: [VerdictEvent; 3] = [VerdictEvent::Comment, VerdictEvent::Approve, VerdictEvent::RequestChanges];
/// FromStr error "Invalid change"
#[serde(rename_all = "lowercase")] pub enum PrChange { Close, Reopen, Ready, Draft }

/// TS Replying = {pending, send(thread, body, post)}: data in Rust (D7 note 2). The UI sends a reply by calling
/// D5's `Threads::comment(Suggestion::Reply { thread, body }, post)`, which calls `comment_on_review` with `target`.
pub struct Replying { pub pending: bool, pub target: ReviewTarget }
pub struct ReviewTarget { pub repo: String, pub number: u64, pub pr: String /* node id */, pub commit: String, pub avatar: String }
```

**`FromStr`** (D7-R37). `VerdictEvent` (`COMMENT | APPROVE | REQUEST_CHANGES`), `PrChange` (`close | reopen | ready | draft`), `MergeMethod` (`MERGE | SQUASH | REBASE`) and `CommentPlace` (`issue | thread`) parse exactly their wire strings. Anything else, `"__proto__"` included, fails with `Error::BadRequest` of `Invalid review`, `Invalid change`, `Invalid merge method` and `Invalid comment` respectively. The in-process API takes the typed enum.

**`check_pr_number`** lives in `sloppy-gh` (D7-R4). It matches `^[1-9]\d{0,9}$`, fails with `Invalid pull request number: {v}`, and returns a `u64`. D1, D4, D5 and D8 call it.

### 3.6 Change map (`types/map.rs`; behaviour D6)

```rust
#[serde(rename_all = "lowercase")] pub enum NodeStatus { Added, Modified, Removed, Affected }
pub struct MapNode {
    pub id: String,           // `path:line:character`, 0-based where its name is
    pub name: String,
    pub kind: String,         // open set: component, class, method, function, variable, type, declaration, file, tests, more…
    pub path: String,
    pub line: u32,            // 1-based
    pub char: u32,            // 0-based, UTF-16 units (as LSP reports)
    pub status: NodeStatus,
    pub hunks: Vec<String>,
    #[serde(default, skip_serializing_if = "is_false")] pub new_file: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub parent: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")] pub members: bool,
    #[serde(default, skip_serializing_if = "is_false")] pub signature: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub plus: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub minus: Option<u32>,
}
#[serde(rename_all = "lowercase")] pub enum UseKind { Call, Render, Prop, Type, Write, Read, Import }
pub struct MapEdge {
    pub from: String, pub to: String, pub count: u32, pub added: bool,
    #[serde(rename = "use")] pub use_: UseKind, pub sample: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub at: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub broken: Option<String>,
}
pub struct ChangeMap { pub nodes: Vec<MapNode>, pub edges: Vec<MapEdge>, pub notes: Vec<String> }
#[serde(rename_all = "lowercase")] pub enum Way { Users, Uses, Members }
pub struct NodeRef { pub id: String, pub path: String, pub line: u32, pub char: u32, pub kind: String }
```

### 3.7 Agents (`types/agents.rs`; behaviour D8)

```rust
pub enum Mode { #[serde(rename = "default")] Default, #[serde(rename = "acceptEdits")] AcceptEdits,
                #[serde(rename = "auto")] Auto, #[serde(rename = "plan")] Plan,
                #[serde(rename = "bypassPermissions")] BypassPermissions }
pub struct Choice<T> { pub value: T, pub label: &'static str, pub title: &'static str }    // static, no serde
pub const MODES: [Choice<Mode>; 5] = [
    (Default, "Ask", "Asks before edits and commands"),
    (AcceptEdits, "Accept edits", "Edits files without asking, asks for commands"),
    (Auto, "Auto", "A classifier approves what is safe, asks for the rest"),
    (Plan, "Plan", "Reads and plans, changes nothing"),
    (BypassPermissions, "Bypass", "Never asks. Only inside a sandbox") ];
#[serde(rename_all = "lowercase")] pub enum Effort { Default, Low, Medium, High, Xhigh, Max }
pub const EFFORTS: [Choice<Effort>; 6] = [
    (Default, "Default effort", "The model's own default"), (Low, "Low", "Fastest, thinks least"),
    (Medium, "Medium", "Thinks some"), (High, "High", "Thinks more"), (Xhigh, "Extra high", "Thinks a lot"),
    (Max, "Max", "Thinks most, for this session only") ];
#[serde(rename_all = "lowercase")] pub enum Decision { Allow, Always, Deny }

#[serde(tag = "type", rename_all = "lowercase", rename_all_fields = "camelCase")]
pub enum Item {
    User { id: String, text: String, at: String, #[serde(default, skip_serializing_if = "is_false")] queued: bool },
    Thinking { text: String },
    Text { text: String },
    Tool { id: String, name: String, title: String,
           #[serde(default, skip_serializing_if = "Option::is_none")] detail: Option<String>,
           #[serde(default, skip_serializing_if = "Option::is_none")] output: Option<String>,
           #[serde(default, skip_serializing_if = "Option::is_none")] failed: Option<bool>,
           done: bool },
    Approval { id: String, tool: String, title: String,
               #[serde(default, skip_serializing_if = "Option::is_none")] detail: Option<String>,
               #[serde(default, skip_serializing_if = "Option::is_none")] plan: Option<String>,
               #[serde(default, skip_serializing_if = "Option::is_none")] decision: Option<Decision> },
    Turn { #[serde(default, skip_serializing_if = "Option::is_none")] duration_ms: Option<f64>,
           #[serde(default, skip_serializing_if = "Option::is_none")] cost: Option<f64>,
           #[serde(default, skip_serializing_if = "Option::is_none")] error: Option<String> },
    Notice { text: String },
}
#[serde(rename_all = "lowercase")] pub enum SessionStatus { Closed, Starting, Idle, Running }

/// <repoDir(main)>/agent-sessions/<id>.json (compact JSON)
pub struct Session {
    pub id: String,                // UUID v4, ^[a-f0-9-]{36}$
    pub repo: String,              // main checkout
    pub cwd: String, pub title: String, pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub claude_session: Option<String>,
    /// NEW (S9, D8-R33): the Claude session a fork was made from, until its first system/init. The old app ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub fork_of: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub synced_at: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub open: Option<bool>,      // None (old files) = open
    #[serde(default, skip_serializing_if = "Option::is_none")] pub done_at: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub seen_at: Option<f64>,
    pub mode: Mode,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub effort: Option<Effort>,
    pub status: SessionStatus,
    pub items: Vec<Item>,
    pub cost: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub cost_total: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub context_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub tasks: Option<Vec<Task>>,
}
pub struct Task { pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub tool_use_id: Option<String>,
    pub description: String, pub background: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub doing: Option<String> }
pub struct SessionSummary {
    pub id: String, pub cwd: String, pub title: String, pub status: SessionStatus,
    pub waiting: bool, pub updated_at: f64,
    #[serde(default, skip_serializing_if = "is_false")] pub claude: bool,
    pub open: bool, pub unread: bool,
    #[serde(default, skip_serializing_if = "is_false")] pub failed: bool,
}
pub struct Worktree { pub path: String, pub branch: Option<String>, pub head: String, pub main: bool, pub sessions: Vec<SessionSummary> }
pub struct Sync {
    #[serde(default, skip_serializing_if = "Option::is_none")] pub ahead: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub behind: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub base: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub behind_base: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub ahead_base: Option<u32>,
    pub added: u32, pub removed: u32, pub dirty: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub operation: Option<Operation>,
    #[serde(default, skip_serializing_if = "is_false")] pub stash_conflict: bool,
    /// Some(vec![]) (operation in progress, nothing unmerged) is distinct from None: skip only on None
    #[serde(default, skip_serializing_if = "Option::is_none")] pub conflicts: Option<Vec<String>>,
}
#[serde(rename_all = "kebab-case")] pub enum Operation { Rebase, Merge, CherryPick, Revert }
pub struct WorktreeStatus { #[serde(flatten)] pub tree: Worktree, #[serde(flatten)] pub sync: Sync }
pub struct FetchState { #[serde(default, skip_serializing_if = "Option::is_none")] pub at: Option<f64>,
                        #[serde(default, skip_serializing_if = "Option::is_none")] pub error: Option<String>,
                        pub fetching: bool }
/// ~/.sloppy-diff/agent-settings.json (tab JSON); read field by field, a missing or mistyped field takes its default
pub struct AgentSettings { pub wrapper: String, pub sandbox: bool, pub mode: Mode, pub model: String, pub effort: Effort, pub auto_pull: bool }
// Default: wrapper "", sandbox true, mode Auto, model "default", effort Default, auto_pull false
pub struct ModelOption { pub value: String, pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub title: Option<String>, pub efforts: Vec<Effort> }
pub struct TerminalInfo { pub id: String, pub cwd: String, pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub exited: Option<i32> }
/// Raw PTY bytes (a chunk can split a UTF-8 sequence). Not serialised anywhere.
pub enum TerminalEvent { Data(Vec<u8>), Exit(i32) }
/// <repoDir(main)>/worktree-scripts.json (tab JSON); missing fields = ""
#[serde(default)] pub struct Scripts { pub setup: String, pub run: String }
```

**Helpers**
- **`check_effort(&str)`** fails with `Not an effort level`.
- **`check_model(&str)`** matches `^[\w.\-\[\]]+$`, with ASCII `\w`, and fails with `Not a model`.
- **`check_mode(&str)`** fails with `Not a permission mode`.
- **`next_mode(m)`** walks the cycle `[Default, AcceptEdits, Auto, Plan]`, which skips Bypass, and returns `cycle[(index(m) + 1) % 4]`. `BypassPermissions` has index −1, so it maps to `Default`.
- **`cycles_mode(key_is_tab, shift, already_handled, focus_in_rich_field) -> bool`** returns `tab && shift && !handled && rich`. "Rich field" is D5's editor, which replaces `.ProseMirror`.

`Place` and `Tabs` from `places.ts` are D1's (10-shell.md §3.2, `ui::shell::places`). `Tabs` is persisted in the prefs key `worktree-tabs:<main>`.

### 3.8 Providers, agent runs, jobs, cancellation

```rust
#[serde(rename_all = "lowercase")] pub enum AgentProvider { Claude, Codex }
pub const AGENT_PROVIDERS: [(AgentProvider, &str); 2] = [(Claude, "Claude Code"), (Codex, "Codex")];
pub fn provider_label(p: AgentProvider) -> &'static str;    // Codex → "Codex", else "Claude Code"
```

**`AgentEvent`** (`sloppy-ai`, D4 §3, which is authoritative). The fields are listed so D5 can rely on them:

```rust
pub struct ContentBlock { pub kind: BlockKind /* thinking|text|tool */, pub text: String }
pub enum AgentEvent {
    Init { session_id: Option<String>, model: Option<String> },
    Delta { channel: Channel /* Thinking|Text */, text: String },
    ThinkingTokens { tokens: u64 },
    Content { blocks: Vec<ContentBlock>, context_tokens: Option<u64> },
    Result { text: Option<String>, structured: Option<serde_json::Value>, session_id: Option<String>,
             session_cost: Option<f64>, turn_cost: Option<f64> /* kept, never set */, thinking_tokens: Option<u64>,
             context_tokens: Option<u64>, error: Option<String> },
}
```

`turn_cost` stays although neither adapter sets it. `context_tokens` on `Content` and every `Result` field are optional. `ContentBlock.kind` is `thinking | text | tool`. A tool block's text (`Reading <path>`, …) drives D5's Trail counts and step icons.

**`AgentRun`** (D4) is `{events: AgentEvents, child: Killer, stderr: StderrTail, exited: Exited}`, returned by `run_agent(AgentOptions)`.
- `AgentEvents` is a `Stream<Item = AgentEvent>`; dropping it kills the child if it is still running.
- `Killer`, `StderrTail` and `Exited` are `sloppy_core::process` types (§11), with D4's semantics. D5 kills a job's child with `Killer::kill()`.
- `AgentOptions.on_spawn_error` reports a spawn failure (D5 uses it).

**Jobs** (D4 §3: `JobQueue`, `Job`, `watch_job`):

```rust
pub trait JobEvent: Clone + Send + Sync + 'static {
    fn is_final(&self) -> bool;               // Done | Error
    fn failed(message: String) -> Self;       // { type: 'error', message }
}
// implemented by GuideEvent (D4) and AskEvent (D5).
```

- `JobQueue<E>` (`get`, `start`, `emit`, `cancel`) and `Job<E>` (`key`, `stop: CancellationToken`, `finished()`, `events()`, `set_child(Killer)`, `listen`/`unlisten`) are D4's (40 §3).
- `start(key, run)` joins an unfinished job with that key. `cancel(key)` cancels `stop`, kills the child and emits `failed("Cancelled")`. A `run` that returns `Err(e)` emits `failed(e.to_string())`. Finished jobs are kept 5 min.
- **`watch_job(job, fold: fn(S, &E) -> S, init, cancel) -> impl Stream<Item = S>`** yields the fold of every event so far at once, then one item per **50 ms** batch of new events (a clone per yield), and ends after the final event or when `cancel` fires.

**Cancellation.** There is one shared cancel type, `tokio_util::sync::CancellationToken`, which replaces `AbortSignal`. It is used for:
- `Job.stop`
- `AgentOptions.cancel`
- D6's `hold_checkout` and `blast_radius` (`&CancellationToken`, honoured promptly), and the change map
- every live stream that takes one (§4.1)

### 3.9 Page data (`types/page.rs`; loader and its behaviour are D1's)

```rust
#[serde(rename_all = "lowercase")] pub enum DiffMode { Pr, Branch, Commit, Range, Worktree }
pub struct Inputs { pub from: String, pub to: String, pub branch: String, pub commits: String, pub commit: String,
                    pub on: String, pub pr: String }            // params as given, "" when absent
pub struct BranchSelection { #[serde(flatten)] pub info: BranchInfo, pub first: Option<String>, pub last: Option<String> }
pub struct Lane { pub name: String, pub base: Option<String>, pub commits: Vec<Commit> /* oldest first */,
                  pub earlier: Vec<Commit> /* newest first */ }
/// from/to may be unresolved names in range mode
pub struct ResolvedRange { pub from: String, pub to: String }
pub struct Selection { pub from: String, pub to: String /* "" = working tree */, pub range: Option<ResolvedRange>,
    pub branch: Option<BranchSelection>, pub commit: Option<CommitInfo>, pub on: Option<String>, pub pr: Option<PullRequest> }

/// What the old load returned before `diff` streamed. layout/width/prView are NOT here: the UI reads them
/// from Prefs when its page state is created (C-R12, D1-R23).
pub struct PageData {
    pub repo: String,              // root; the requested repo when it couldn't be opened
    pub mode: DiffMode, pub inputs: Inputs, pub change_mode: ChangeMode,
    pub guides: Vec<GuideListing>, // saved guides for every repo, newest first
    pub main: Option<String>,      // main checkout; None when the repo couldn't be opened
    pub branch: Option<String>,    // checked-out branch ("HEAD" when detached); None on failure
    pub default_base: Option<String>,
    pub branches: Vec<Branch>, pub commits: Vec<Commit>,
}
/// noDiff() shape plus the diff. `DiffPayload::no_diff(error)` = everything empty/None, timing "", fresh files_version.
pub struct DiffPayload {
    pub selection: Option<Selection>, pub lane: Option<Lane>,
    pub files: Arc<Vec<DiffFile>>, pub files_version: u64,   // §3.1 file identity
    pub changes: Option<ChangeSummary>, pub guide: Option<Guide>, pub scope: Option<Scope>, pub threads: Vec<Thread>,
    pub prs: Option<Vec<PrSummary>>,   // PR mode without a number; None without gh/GitHub
    pub error: Option<String>,
    pub timing: String,                // Server-Timing of the steps after PageData
}
#[serde(rename_all = "lowercase")] pub enum Tab { Agents, Worktree, Branch, Range, Pr }
pub fn modes(pr: Option<u64>) -> Vec<(Tab, String)>;  // Agents "Agents", Worktree "Uncommitted", Branch "Branch", Range "Range", + Pr "PR #{n}"
pub const HEADER: f32 = 92.0;                           // 48 strip + 44 mode bar
pub struct AgentsPage { pub repo: String /* main checkout */, pub here: String /* repo_root(param) */ }
```

D1's `ShownDiff.mode` is a `DiffMode`. `PageLoadEvent` is in `sloppy-app::nav` (§5), because its `Redirect` holds a `Location`.

### 3.10 Theme (`types/theme.rs`; behaviour D2)

```rust
/// Stored as "light" / "dark"; System is the absent key, never a stored "system" (D2 N1)
#[serde(rename_all = "lowercase")] pub enum ThemeMode { System, Light, Dark }
/// prefs `sloppy-diff:themes` (not on disk under GUIDES_DIR); serde camelCase; `vars` = declarations as a style
/// attribute holds them, in Shape order
#[serde(rename_all = "camelCase")]
pub struct CustomTheme { pub id: String, pub label: String, pub from: String /* built-in it was copied from */,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub vars: Option<String> }
/// themes.ts Roles: required UI roles, optional move/sidebar, and every TokenRole except Fg/Add/Del/Mod
pub struct Roles {
    pub canvas: &'static str, pub surface: &'static str, pub subtle: &'static str, pub line: &'static str,
    pub fg: &'static str, pub muted: &'static str, pub faint: &'static str,
    pub add: &'static str, pub del: &'static str, pub r#mod: &'static str,
    pub r#move: Option<&'static str>, pub sidebar: Option<&'static str>,
    pub boolean: &'static str, pub comment: &'static str, pub variable: &'static str, pub keyword: &'static str,
    pub number: &'static str, pub operator: &'static str, pub punct: &'static str, pub regex: &'static str,
    pub string: &'static str, pub attribute: &'static str, pub builtin: &'static str, pub r#type: &'static str,
    pub constant: &'static str, pub decorator: &'static str, pub namespace: &'static str, pub parameter: &'static str,
    pub property: &'static str, pub function: &'static str, pub escape: &'static str, pub tag: &'static str,
    pub heading: &'static str,
}
/// --radius, fonts, --float, --raised, …: ORDERED (name, value) pairs; the order drives theme_vars and so CustomTheme.vars
pub type Shape = &'static [(&'static str, &'static str)];
pub struct ThemeDef { pub id: &'static str, pub label: &'static str, pub dark: bool, pub about: &'static str,
                      pub credit: Option<&'static str>, pub roles: Roles, pub shape: Shape }   // static data, no serde
```

The theme table (`THEMES`) is a D2 verbatim asset. `ThemeStore`, `Theme` and `Theme::token` are D2's.

### 3.11 Named results of remote functions (`types/results.rs`)

Names already chosen by domain specs are kept.

```rust
pub struct WorktreeSnapshot { pub worktrees: Vec<WorktreeStatus>, pub base: Option<String>, pub fetch: FetchState }  // followWorktrees
pub struct Started { pub id: String, pub cwd: String }                                       // startSession
pub struct SendResult { pub busy: Option<u64> }                                              // sendMessage; ms since another CLI wrote
pub struct PullOutcome { pub stash_conflicts: Option<Vec<String>> }                          // pullWorktree
pub struct RebaseOutcome { pub conflicts: Option<Vec<String>>, pub stash_conflicts: Option<Vec<String>> } // rebaseWorktree
```

These are not persisted, but they keep the camelCase serde of the old JSON for tests.

Domain-defined results: `BranchStatus`, `RangeInfo`, `GuideRange` (D4); `AskResponse` (D5); `Added { Added, Already }` (D7, `commentOnReview`); `PrRead` (D7).

## 4. UI ↔ backend conventions

### 4.1 Backend side

**Runtime**
- There is one multi-thread tokio runtime, built in `sloppy_app::main` before Rune starts.
- Its `Handle` is given to `sloppy_core::init`.
- `sloppy_core::spawn(fut)` spawns on that handle from any thread. Backend code never calls `tokio::spawn` directly.

**Queries and commands**
- An old `query` or `command` becomes `async fn … -> Result<T>`.
- Arguments may be borrowed. The UI call site wraps the call in `async move { f(&a, &b).await }`, with owned clones.
- A pure CPU function (`code_tokens`) is a plain `fn`. The UI runs it through `rune::Latest` when it can take more than about 8 ms.

**Live streams.** An old `query.live` becomes a fn returning a stream. Both shapes used by the domain specs are allowed:
- `fn f(args…) -> impl Stream<Item = Result<T>> + Send + 'static` (or `Live<T>`). Setup failures come as the first `Err` item, then the stream ends. D1 (`load_page`) and D8 use this shape.
- `fn f(args…, cancel: CancellationToken) -> Result<impl Stream<Item = T> + Send + 'static>`. Setup failures are the outer `Err`, for example `Error::NotFound("No guide is being generated for this range")`. D4, D5 and D8's `watch_terminal` (without a token) use this shape.

```rust
/// `sloppy_core::Live`: not `rune::Live` (an animated value). Import it qualified where both are in scope.
pub type Live<T> = futures::stream::BoxStream<'static, Result<T>>;
/// The second shape into the first: Err(e) → a stream of one Err(e); Ok(s) → s's items as Ok.
pub fn live_result<T, S: Stream<Item = T> + Send + 'static>(r: Result<S>) -> Live<T>;
```

**Cancellation**
- Dropping the stream cancels it, and so does cancelling the token the bridge passes in.
- Live bodies are written with `async_stream` and use Drop guards in place of TS `finally`: watchers, listeners, intervals.
- Old `request.signal` parameters become the `CancellationToken`.
- Work that outlives a viewer is spawned and owned by its queue or session, never by the stream: jobs, ask runs, sessions, terminals, fetch timers.

**Batching stays in the backend.** The intervals are:
- `watch_job`: 50 ms
- `follow_worktrees`: 300 ms settle
- `follow_session`: 50 ms
- `follow_subagent`: 250 ms

**Every-item streams.** `watch_terminal` must deliver all items in order. The first is `Data(replay)`, then live `Data`, then `Exit`, which ends the stream.

**Provider and prefs from the backend.**
- The `ai-provider` choice lives in the global `sloppy_core::prefs()`. `sloppy_ai::get_agent_provider()` reads it at call time, replacing `requestProvider()` and its cookie.
- `generate_guide` reads it itself (D4), so it takes no provider argument.
- `ask_claude` reads it the same way (S18), so `AskRequest` has no `provider` field. The choice is captured when the call starts, before the job runs in the background. D5 §3.1 should drop the field.

### 4.2 UI side (`sloppy-app::bridge`)

```rust
pub struct Query<T> { pub current: Option<T>, pub error: Option<String>, pub loading: bool, gen: u64 }
pub struct LiveQuery<T> { pub q: Query<T>, handle: Option<LiveHandle> }
/// Drop: cancels its CancellationToken and aborts the draining task.
pub struct LiveHandle { /* token, AbortOnDrop JoinHandle */ }

impl<S: 'static> Bridge<S> {
    /// query / .refresh(): gen += 1, loading = true (current kept), spawn; the result lands through
    /// AppHandle::update only if slot(s).gen is still that gen. Ok → current = Some, error = None; Err → error = Some(e.to_string()).
    pub fn query<T: Send + 'static>(&self, s: &mut S, slot: fn(&mut S) -> &mut Query<T>,
                                    fut: impl Future<Output = Result<T>> + Send + 'static);
    /// .set(v): current = Some(v), error = None, gen += 1 (an older in-flight result is discarded)
    pub fn set<T>(q: &mut Query<T>, v: T);
    /// spawn, then `done` on the UI thread
    pub fn command<T: Send + 'static>(&self, fut: impl Future<Output = Result<T>> + Send + 'static,
                                      done: impl FnOnce(&mut S, &mut rune::Tx, Result<T>) + Send + 'static);
    /// latest-wins live: replaces the slot's handle (the old stream and its token are cancelled), creates a token,
    /// calls `open(token)` and drains the stream on the runtime into a one-value mailbox; at most one
    /// AppHandle::update is queued at a time and it applies the newest item. Err → error set, stream over.
    pub fn live<T: Send + 'static>(&self, s: &mut S, slot: fn(&mut S) -> &mut LiveQuery<T>,
                                   open: impl FnOnce(CancellationToken) -> Live<T> + Send + 'static);
    /// every-item (terminal): an unbounded queue; each update applies ALL queued items, in order, via `apply`.
    /// Drop the returned handle to stop.
    pub fn every<T: Send + 'static>(&self, open: impl FnOnce(CancellationToken) -> Live<T> + Send + 'static,
                                    apply: fn(&mut S, &mut rune::Tx, Vec<Result<T>>)) -> LiveHandle;
}
```

Call sites: `b.live(s, slot, move |_| load_page(req))` (D1), `b.live(s, slot, move |t| live_result(follow_guide(&repo, &start, &stop, t)))` (D4), `b.every(move |_| live_result(watch_terminal(&id)), apply)` (D8).

**Query sharing.**
- A query shared by several views is one field in the window state `S`. For example, `follow_worktrees(main, false)` is read by both WorktreeStrip and the page.
- A query whose argument varies keeps its key next to the slot, or sits in a domain-owned `HashMap<Key, Query<T>>`.

**How the old SvelteKit calls map:**
- `getX().set(v)` inside a command (`rescanRepos`, `setAgentProvider`, `setAgentSettings`, `setScripts`) becomes `Bridge::set` in the command's `done` callback.
- `getTerminals().refresh()` inside `newTerminal` / `closeTerminalIn` becomes `done` re-issuing the query.

### 4.3 Page reload and invalidation (I3, S17: defined here; D1 implements the bodies, D1-R60…R61)

`depends('app:page')`, `invalidate`, `invalidateAll`, `await page.data.diff` and `navigating` map to these (all in `sloppy_app::page` / `ui::shell`):

```rust
pub fn invalidate_page(s: &mut AppState, b: &Bridge<AppState>) -> ReloadDone;   // invalidate('app:page')
pub fn invalidate_all(s: &mut AppState, b: &Bridge<AppState>) -> ReloadDone;    // invalidateAll()
pub fn reload(s: &mut AppState, b: &Bridge<AppState>, force: bool);              // View ▸ Reload (force = true)
pub type ReloadDone = futures::future::Shared<futures::channel::oneshot::Receiver<()>>;
impl Shell { pub fn navigating_to(&self) -> Option<&Location>; pub fn navigation_pending(&self) -> bool; }
pub enum ShellEvent { FocusGained, BecameVisible }
pub fn refresh_queries(s: &mut AppState, b: &Bridge<AppState>);                 // one per domain
```

- **`invalidate_page`** re-runs `load_page` for the current `DiffRequest` with `force = false`. D7's `keep_fresh` tick uses it.
- **`invalidate_all`** does the same, then calls every domain's `refresh_queries(s, b)` in the order D3, D4, D5, D6, D7, D8, then D1's own (`get_pull_requests(main)`). Each hook re-issues that domain's **mounted non-live** queries; live streams are not restarted. Every domain with non-live queries provides the hook, even if it is empty. Callers: D7 `refresh()` after a write, D4 `SavedGuides` after a delete and `open_if_still`, D1 opening a guide for the same range.
  - The old `invalidateAll` did re-run queries. `keepFresh` used `invalidate('app:page')` on purpose, because a query left over from another range would close language servers the visible one uses.
- **`ReloadDone`** resolves once the new `Diff` event has been applied (C-R12), or once the load was replaced by a later navigation or ended without a `Diff`. It never errors. D7's `refresh()` awaits it from its write task, then clears its busy state through `Bridge::command`'s `done`.
- **No client state is reset** by a background reload: it is always the "again" path (C-R12). Page state, D7's merge form, comment drafts, the open sidebar, the ask panel and the scroll position stay; only the data swaps.
- **`navigation_pending()`** is `navigating_to().is_some()`: Some while a navigation's `PageData` is pending (old `navigating.to`, D7-R62).
- **Window events.** D1 turns Rune's root `.on_window_focus(|s, focused, tx| ..)` (Rune answer 19) into `ShellEvent::FocusGained`, and a poll of `AppHandle::is_visible()` (no callback exists) going false → true into `ShellEvent::BecameVisible`. It delivers both to D7's `fresh::on_event`. Rune has no online/offline event, so the old `online` trigger is dropped.

`force` is the old `!isDataRequest`.
- It is `true` only for the first load of a window and for View ▸ Reload.
- Every in-app navigation, invalidation and prefetch is `false`. **Opening a repo from the repo picker is `false` too** (I16): the old `RepoButton` did a client-side `goto(?repo=…)`, which is a data request.

### 4.4 UI conventions (all domains)

**Focus keys.** `typing(s, tx)` (D1, keys.ts) is true when `tx.focused()` (Rune answer 20: the focused element's key, `None` when nothing has focus) is a text field or in the ask dock, or a modal is open. It depends on these conventions:
- Every text field or editor's element key ends with `#field`.
- Every element in the docked ask panel has a key starting with `ask-dock/`.
- Every modal (rune-kit `Dialog`, `.modal(..)`) increments `AppState.modal_depth` while open and decrements it on close.

**Copy tracking (I9).** D3b remembers the last copy out of diff code (`DiffViewState::last_copy`) so a paste can become a code reference. Rune calls D3b's hook only for its own elements, so **every other copy path** (`tx.copy(..)` callers, other `selection_copy` hooks, D5's transcript, suggestion and editor copies) must call `DiffViewState::clear_last_copy()` right after copying (D3b-R73, D5-R89; D2 "Copy LLM prompt", D8 terminal ⌘C). Native selection copies from non-diff selectable text (kit Markdown in PR comments, guides, transcripts) have no hook; they are covered by D5-R116's paste check, which only uses `last_copy` when the pasted text equals it (ignoring whitespace), so a stale record cannot misfire unless the same text was copied elsewhere (accepted).

**Per-range state.** View state that the old `{#key}` blocks reset per range is keyed by `(repo, from, to)`. This covers MapState, guide view state and similar.

**Vim keys.** The `vim` pref (§8.3) is read into an app-state `vim_keys: bool` at start. D3b's ChangesToolbar toggle writes both; D5's editor reads `vim_keys`.

**Results and locking**
- Backend results reach `S` only through `AppHandle::update`.
- Views never block.
- No lock is held across a view build.
- Backend crates never see `S`.

## 5. Navigation

`sloppy-app::nav` (C). URLs are gone, but their semantics stay: `Location` replaces `page.url`, and its params behave exactly like `URLSearchParams`. D1 builds locations on top of it (`url()`, `navigate`, `navigate_params`, `COMPARE_KEYS`, the reset logic; 10-shell.md §3.2).

```rust
pub enum Route { Diff /* "/" */, Agents /* "/agents" */, Theme /* "/theme" */ }

pub struct Location { pub route: Route, params: Vec<(String, String)> }
impl Location {
    pub fn get(&self, k: &str) -> Option<&str>;        // first value; Some("") when present but empty
    pub fn param(&self, k: &str) -> &str;              // get().unwrap_or("")  (TS `param`)
    pub fn has(&self, k: &str) -> bool;
    pub fn set(&mut self, k: &str, v: &str);           // replaces the first in place, removes the rest; else appends
    pub fn delete(&mut self, k: &str);                 // removes all
    pub fn to_href(&self) -> String;                   // "/?a=1&b=2", "/agents?…", "/theme"; "/" when no params
    pub fn parse_href(href: &str) -> Option<Location>; // inverse; unknown path → None
}

pub struct DiffRequest { pub repo: String, pub inputs: Inputs, pub mode: DiffMode, pub change_mode: ChangeMode, pub force: bool }
impl DiffRequest {
    pub fn from_location(loc: &Location, prefs: &Prefs, force: bool) -> DiffRequest;
}
impl PartialEq for DiffRequest { /* ignores `force` */ }

pub enum PageLoadEvent {
    Redirect(Location),    // only ever the first and only event: replace the location and load that instead
    Page(PageData),
    Diff(DiffPayload),
    Fresh(DiffPayload),    // second pass: the PR / PR list as GitHub has it now, only when it differs (C-R11)
}
```

**Encoding.** The query string is `application/x-www-form-urlencoded`, as `URLSearchParams` writes it: keep `A–Z a–z 0–9 * - . _`, write a space as `+`, and every other byte as `%XX` in uppercase hex (`form_urlencoded::Serializer` does exactly this). Parsing decodes `+` to a space. That form is what the `worktree-tabs-last:<main>` pref stores.

**Params of `/`**
- `repo`, `from`, `to`, `branch`, `commits` (`<a>..<b>`), `commit`, `on`, `changes` (`lines` | `tokens`)
- `pr`: present but empty means the PR list
- `view`, the client-only tab: `files`, `guide`, `map` or `overview`. When absent it is `overview` for a PR and `files` otherwise.
- `ask`, the client-only open ask thread (D1-R14a, replace navigation)

**Params of `/agents`:** `repo`, `cwd`, `session`, `new` (presence flag). **`/theme`:** none.

**`from_location`:**
- `repo` is the `repo` param, else env `REPO`, else the process cwd (as given, not resolved).
- `mode`: `has(pr)` gives Pr; else a non-empty `branch` gives Branch; else `commit` gives Commit; else `to` gives Range; else Worktree.
- `change_mode` is the `changes` param, else the pref `changes`, else `tokens`. Any other value means Tokens.

**What reloads.** A navigation re-runs `load_page` only when the `DiffRequest` (`repo`, `inputs`, `mode`, `change_mode`) changes. Changing only `view` or `ask` loads nothing. Invalidation re-runs it regardless (§4.3). Electron had no back/forward UI, so `Location` keeps no history.

## 6. Contract requirements

### Startup and environment

- **C-R1 Login PATH.** At the very start of `main`, while single-threaded:
  1. Run `$SHELL -ilc 'printf "\n%s\n" "$PATH"'`. `SHELL` defaults to `/bin/zsh`.
  2. Use a 5000 ms timeout and kill the shell on timeout.
  3. Take the last line of the trimmed stdout. If it is non-empty, set `PATH` to it.
  4. On any failure, keep `PATH` unchanged.
  - This is skipped on Windows. All children inherit the result.
- **C-R2 Env at call time.**
  - `sloppy_core::env::var(name) -> Option<String>` reads the variable each time it is called. A test override is checked first, then the process env. An empty string is `None`, matching JS `||`.
  - `env::override_var(name, Option<&str>) -> EnvGuard` sets a test override and restores it on drop. A `None` override means "unset". This is D4's test-override map (D4 note 5); tests never mutate the process env, which is unsafe in Rust 2024.
  - Tests that override the same variable hold `env::test_lock()`.
  - `sloppy_core::init_for_tests()` makes `guides_dir()` a fresh temp dir once per test binary (through an override of `GUIDES_DIR`) and builds a runtime handle if none exists.
  - Nothing calls `std::env::set_var` after C-R1.
- **C-R3 Process-global state.** There is one process, and the old single-instance lock is D1's. In-memory state replaces the old `globalThis` stores. It lives in `static LazyLock<Mutex<…>>` in the owning crate. That covers caches, jobs, sessions, terminals, listeners, the scan cache and memos.

### Paths and keying

- **C-R4 `path_slug(s)`.** Replace each UTF-16 code unit that is not ASCII `[A-Za-z0-9]` with `-`. A non-BMP char therefore becomes `--` (S2).
  - It names repo folders under `GUIDES_DIR`.
  - It names Claude Code project folders.
- **C-R5 Keying.**
  - Keyed by `root` = `repo_root(repo)` (the worktree toplevel): guides, threads, `sessions/`, `analysis/`, `clangd/`.
  - Keyed by `main_checkout(root)`: agent sessions and worktree scripts.

### Errors and logging

- **C-R6 `Error`** (I8: the requirements of D1, D3a, D5 and D7 merged). One type, and it is `Clone`, so `Shared` futures work.

  ```rust
  #[derive(Debug, Clone, thiserror::Error)]
  pub enum Error {
      #[error("{0}")] BadRequest(String),        // old 400 (badRequestOnError): validation, `Invalid revision: …`,
                                                 // `Invalid path: …`, `<name> isn't a branch`, `No commit named …`, not a repo
      #[error("{0}")] NotFound(String),          // old 404: no job for this range/thread (D5 maps it to `lost`),
                                                 // `<path> isn't there anymore`
      #[error("{0} is the default branch and has nothing unpushed, pick a range instead")]
      NoUnpushedCommits(String),                 // D3a describe_branch; D4 get_branch matches on it
      #[error("{0}")] Process(ProcessError),     // a child failed: git (D3a git()), gh, claude, codex, LSP, D8 run, …
      #[error("Cancelled")] Cancelled,           // a job or run was cancelled
      #[error("{0}")] Other(String),             // anything else (old 500 / handleError: the real message)
  }
  pub type GitError = ProcessError;              // D3a's name (S19); sloppy_git re-exports it. D3a's Error::Git is Error::Process
  impl Error { pub fn msg(m) -> Error /* Other */; pub fn bad(m) -> Error /* BadRequest */; pub fn not_found(m) -> Error }
  impl From<std::io::Error> for Error { /* Other(e.to_string()) */ }
  impl From<serde_json::Error> for Error { /* Other(e.to_string()) */ }
  pub type Result<T, E = Error> = std::result::Result<T, E>;

  #[derive(Debug, Clone)]
  pub struct ProcessError {
      pub program: String,
      pub args: Vec<String>,          // as the caller passed them (git: without "-C <cwd>")
      pub argv: Vec<String>,          // everything spawned after the program (git: "-C", cwd, args…)
      pub cwd: Option<PathBuf>,       // git: the -C dir; others: spawn cwd
      pub code: Option<i32>,          // exit code; None = spawn failure, signal, timeout, max buffer
      pub failure: Failure,
      pub stdout: String, pub stderr: String,
  }
  #[derive(Debug, Clone, PartialEq)]
  pub enum Failure { Spawn(std::io::ErrorKind), Exit, Signal, TimedOut(Duration), MaxBuffer }
  impl ProcessError {
      pub fn not_found(&self) -> bool;    // Failure::Spawn(NotFound): the program is missing (gh, zenity, …)
      pub fn message(&self) -> String;    // Node's error.message (below); D3a's GitError.message
  }
  ```

  - The UI never branches on `BadRequest` vs `Other`. It matches only `NotFound`, `NoUnpushedCommits`, `Cancelled` and, through `ProcessError::not_found()`, a missing program.
  - **gh missing** is distinct from a gh run failure: D7's `gh()` turns `Process(p)` with `p.not_found()` into `Other("Pull requests need gh, the GitHub CLI: https://cli.github.com")` (D7-R1). Any other gh failure keeps the Display rule below.
  - The old HTTP statuses (400, 404, 500) collapse into this type; no UI code read a status.

  **`message()`** (D3a-R2):
  - `Exit` or `Signal`: `Command failed: {program} {argv joined by " "}`, followed by `\n{stderr}` when stderr is non-empty.
  - `Spawn(NotFound)`: `spawn {program} ENOENT`. Any other spawn failure: `spawn {program} {io error text}`.
  - `TimedOut(d)`: `Command failed: {program} {argv…} (timed out after {secs}s)`.
  - `MaxBuffer`: `stdout maxBuffer length exceeded`.

  **`Display`** of `ProcessError` follows the `errorMessage` rule (D1, D3a, D7):
  - When `stderr.trim()` is non-empty, show it trimmed, with one leading `fatal: ` removed.
  - Otherwise show the first line of `message()`, e.g. `Command failed: gh <args>`.

  **`error_message(&Error) -> String`** is `to_string()`. It is kept as a name for D3a's callers.
- **C-R7 User-facing text.**
  - The UI shows `err.to_string()` verbatim. This replaces `errorText`, `handleError`'s real message and `badRequestOnError`'s git words. A domain may add the prefix its spec names, for example `Could not load the AI provider: {e}`.
  - "Internal Error" is never shown.
  - Fixed validation strings are copied verbatim from the source, for example `Invalid revision: {rev}`, `Not a session id`, `Say something first`.
  - Node fs error texts (`ENOENT: no such file…`) become Rust `io::Error` texts (`No such file or directory (os error 2)`). Specs must not match on them.
- **C-R8 Logging** (port of `log.ts`).
  - **`log(scope, message)`** prints `{HH:MM:SS local} [{scope}] {line}` to stdout. `line` is cut to 300 chars, with `…` appended when cut.
  - **`logged(scope, what, fut)`** awaits `fut` and logs `{what} ({ms}ms)` on success, or `{what} failed ({ms}ms): {first line of err}` on failure. `ms` is the rounded elapsed time. It returns the result unchanged.
  - `VITEST` is not ported and there is no quiet switch: Rust tests rely on cargo's output capture (D1 note 5).
  - **Logged calls:**
    - D3a's `git` (`{args} in {cwd}`), except the sync and status reads D8 runs unlogged through its own `run`
    - `gh {args}`
    - LSP requests (D6)
    - agent starts, exits, tools and results (D4, D8)
  - Not logged: D8's `run`.
- **C-R9 Timing** (port of `timing.ts`).
  - `Timing::new()` records its start. `measure(name, fut)` records `(name, elapsed ms)` whether the future succeeds or fails.
  - `header()` returns the entries plus `("total", since start)`, each formatted `{name with [^A-Za-z0-9_-] → '_'};dur={ms:.1}` and joined with `", "`.
  - Rounding may differ from JS `toFixed` on exact ties; tests match `total;dur=\d`.

### Page load contract (D1 implements `sloppy_app::page::load_page`)

- **C-R10 `load_page(req: DiffRequest) -> Live<PageLoadEvent>` event order.** At most one `Redirect`, or else exactly one `Page`, then exactly one `Diff`, then at most one `Fresh`. Then the stream ends.
  - **Redirect.** Branch mode where `is_default_branch(name)` and `branch_base` is None yields one `Redirect` and nothing else. The location is the same params with `branch` and `commits` deleted, `commit` set to `resolve_commit(name)` and `on` set to `name` (`Location::set`, which appends). The UI replaces the location (no new history entry) and loads that with the same `force`.
  - **Repo failure.** If the repo can't be opened (`repo_root` or `repo_version` fails), the events are `Page{repo: requested, main: None, branch: None, default_base: None, branches: [], commits: [], …}`, then `Diff(no_diff(Some(error_message)))`, and nothing else.
  - **Lists failing.** If the branch or commit lists fail, `Page` carries empty lists. If the diff path fails, `Diff(no_diff(Some(e.to_string())))`.
  - **Timing.** `Diff.timing` is `Timing::header()` at the moment the diff finished.
  - **Concurrency.** `Page` must not wait for the diff. The diff work starts in parallel with the lists, as before.
- **C-R11 `force` and the `Fresh` second pass.** `force` is set as §4.3 says.
  - **PR mode with a number.** The selection comes from `cache::revalidate_pr(pr_key(root, n), select, force)`.
    - `Diff` is built from `now`.
    - When `fresh` is Some, the stream awaits it. If the new `Selection` != `now`'s (derived `PartialEq`, the old `JSON.stringify` compare), the whole payload is rebuilt (diff, guide, threads) and yielded as `Fresh`. An error or an equal value yields nothing.
    - When `force` is set, it also fires `sloppy_gh::recent_pull_requests(main, true)` without awaiting it, to warm the list.
  - **PR list mode (`pr` empty).** `Revalidated{now, fresh} = recent_pull_requests(main, force)`. `Diff = no_diff(None)` with `prs: now`; `Fresh = no_diff(None)` with `prs: fresh`, only when `fresh` resolves and differs from `now`.
  - **Every other mode** has no `Fresh`.
- **C-R12 UI consumption of `PageLoadEvent`** (D1-R61).
  - A newer `load_page` stream replaces the older one, and dropping the old one cancels it. A later navigation's diff always wins.
  - `Page` replaces the page data.
  - `Diff`:
    - **Location unchanged and a diff already shown** (invalidation, the "again" path): keep showing the old diff until the new one arrives, with no pending or skeleton state, reset no client state, and apply `same()`.
    - **Otherwise:** set `pending` as soon as navigation starts, and replace the diff when `Diff` arrives.
    - **`same(next)`:** when the old and new `selection.range` are both Some with equal `from`/`to`, keep the **old** `files` (and `files_version`, and the view's mode), so nothing that reads files redoes work. Otherwise take `next` whole.
  - `Fresh` replaces the diff via `same()`, keeping the `timing` of the `Diff` it follows.
  - `layout`, `width` and `prView` are read from Prefs when the page state is created. After that they are local state, and changing them never re-runs the load.

### Prefs

- **C-R13 `Prefs`** replaces every cookie and every localStorage key. It is a JSON object of key → JSON value at `prefs_path()`.
  - **Loading.** It is read once at init.
    - A missing file starts empty.
    - An unreadable file, or one that isn't a JSON object, is renamed to `prefs.json.corrupt` and logged, then the store starts empty.
  - **Global handle.** `sloppy_core::prefs()` is global, so backend code can read it too (`get_agent_provider`).
  - **API:**
    - `get::<T>(key) -> Option<T>`: `None` when the key is missing **or** its value doesn't deserialize as `T`. This is how a bad cookie fell back to its default.
    - `get_or(key, default)`
    - `get_str(key) -> Option<String>`
    - `set(key, &T)`, `set_str(key, &str)`
    - `remove(key)` (the old `writeText(key, null)`)
    - `keys_with_prefix(prefix) -> Vec<String>`
  - **Dynamic keys.** Keys are plain strings, so `keys::theme_css(id)`, `keys::reply(k)` and the like need no registration (D2 N4).
  - **Writes are cheap.** Every write changes memory at once, is seen by the next read, and never fails. That is cheap enough for D2's theme editor, which writes on every keystroke.
    - Writes are coalesced, and a background thread flushes them at most every 500 ms.
    - A flush writes tab-indented JSON with sorted keys to `prefs.json.tmp`, then renames it over the file.
    - `flush()` runs synchronously on quit.
    - A failed write is logged and retried on the next change.
  - It is thread-safe (`Mutex`) and is never called while holding another lock.
- **C-R14 No migration** (S1). Cookies and localStorage live in Electron's profile and are not imported, so prefs start empty: nothing is marked reviewed, no custom themes. Files under `GUIDES_DIR` and `~/.sloppy-diff` stay read-compatible.

### Persistence formats

- **C-R15 JSON writing.**
  - **Tab-indented, no trailing newline** (`write_json_tabs`; JS `JSON.stringify(v, null, '\t')`): guides, thread files, worktree scripts, agent settings, prefs.
  - **Compact** (`write_json_compact`): agent sessions.
  - **Reading** ignores unknown fields, which are lost when a file is rewritten. That includes old `summaryHtml` and `html` fields.
- **C-R16 Atomic writes.** `atomic_write(path, bytes, temp)` creates the parent dirs, writes `temp`, then renames it over `path`.
  - **Threads:** the temp file is `{path}.{pid}.tmp`. Writes are serialised per file through a per-path async mutex (the old `queues` map).
  - **Guides, sessions, scripts and settings:** plain `fs::write`, as before.
- **C-R17 Validate names before touching the filesystem.**

  | Name | Rule | Error |
  |---|---|---|
  | guide shas | `^[0-9a-f]{4,64}$` | `Invalid commit: {sha}` |
  | scope | `check_scope` | `Invalid scope: …` |
  | thread id | `check_thread_id` | `Invalid thread: …` |
  | session id | `^[a-f0-9-]{36}$` | `Not a session id` |

  - `guide_ending_at` matches `^([0-9a-f]+)\.\.([0-9a-f]+)\.json$`.
  - `list_guides` reads every `*.json` file directly in each repo folder, and silently skips any that don't parse as a `Guide`, such as `worktree-scripts.json`.

### Process spawning

- **C-R18 `Cmd` contract** (§11). Every git, gh, osascript, zenity and kdialog call goes through `Cmd::output()`. Every claude, codex, LSP and Claude Code session process goes through `Cmd::spawn()`. PTYs are D8's (`portable-pty`) and do not use `Cmd`.
- **C-R19 git and gh working dirs.** git runs as `git -C {cwd} …` with no spawn cwd; git's own error texts depend on that (`cannot change to '{path}': No such file or directory`, from page.server.test). gh runs with spawn `cwd = root`. D3a's `git()` is logged and uses the **plain inherited env**; D8 relies on that for worktree add/remove, `for-each-ref` and `branch -D` (D8 note 10).

### Diff identity

- **C-R20 Hunk ids** are persisted (in guides and threads) and must match the old app exactly. D3a implements them (D3a-R47).
  1. Build `content`: each line as `kind_initial + text`, joined with `\n`. The initials are `c`, `a` and `d`.
  2. Hash `"{new_path}\n{content}"` with FNV-1a 32 over **UTF-16 code units** (`str::encode_utf16`): start at `h = 0x811c9dc5`, then for each unit `h ^= u; h = h.wrapping_mul(0x01000193)`.
  3. Write the hash in base 36, lowercase, left-padded with `0` to at least 7 chars, and prefix `h`.
  4. A repeat within one file gets `-2`, `-3`, ….
  5. `DiffFile.id` is `file-{index}` in tree order.

### Async semantics the caches rely on

- **C-R21 Eagerness.** JS promises run whether or not anyone awaits them; Rust futures don't. Wherever the TS relied on a promise running without a waiter, the Rust code spawns the work with `sloppy_core::spawn` at once and stores a `Shared` of the spawned handle. This applies to:
  - `remember`, `revalidate_pr` (its `fresh` read must complete and be stored even if nobody awaits it), `recent_read`
  - the scan cache, the `main_checkout` memo, the change-map memo
  - fire-and-forget warm-ups such as `recent_pull_requests(main, true)` and the commit-neighbour prefetch
- **C-R22 `cache` API** (`sloppy_core::cache`, port of `cache.ts`; D1 and D7 use it). All keys are `String`, and the TS `\0` separators are kept.

  ```rust
  pub type SharedResult<T> = futures::future::Shared<BoxFuture<'static, Result<T>>>;
  #[derive(Clone)] pub struct Revalidated<T> { pub now: SharedResult<T>, pub fresh: Option<SharedResult<T>> }
  pub fn remember<T: Clone + Send + Sync + 'static>(key: String, version: String,
      compute: impl FnOnce() -> BoxFuture<'static, Result<T>> + Send + 'static) -> SharedResult<T>;
  pub fn cached_diff<T: Clone + 'static>(key: &str) -> Option<T>;
  pub fn store_diff<T: Clone + Send + Sync + 'static>(key: String, value: T, weight: usize);
  pub fn clear_diffs();
  pub fn pr_key(root: &str, number: u64) -> String;   // "{root}\0pr\0{number}"
  pub fn prs_key(root: &str) -> String;               // "{root}\0prs"
  pub fn revalidate_pr<T: Clone + Send + Sync + 'static>(key: String,
      compute: impl FnOnce() -> BoxFuture<'static, Result<T>> + Send + 'static, force: bool) -> Revalidated<T>;
  pub fn recent_read<T: Clone + Send + Sync + 'static>(key: String,
      compute: impl FnOnce() -> BoxFuture<'static, Result<T>> + Send + 'static, force: bool) -> SharedResult<T>;
  pub fn forget_pr(root: &str, number: u64, main: &str);
  ```

  - **Memo store.** One LRU of `MEMO_LIMIT = 500` entries: `key → {version, value (type-erased Arc<dyn Any>), at: Option<Instant>}`.
  - **Diff store.** One LRU of `DIFF_LIMIT = 40` entries with `DIFF_LINES = 300_000` total weight.
  - **LRU rule.** Every get re-inserts the entry as newest. A set first removes the old weight. Then, while `len > 1` and (`len > max` or `total > max_weight`), drop the oldest. The newest is always kept.
  - **`remember`.** A hit with an equal version returns the stored value. Otherwise it spawns, stores, and on `Err` deletes the key.
  - **`revalidate_pr`.**
    - If there is a kept value, `!force`, and it is under `FRESH_FOR = 10 s` old: return `{now: kept, fresh: None}`.
    - Otherwise spawn a new read and capture `at = now` and `writes = PR_WRITES` before starting it. When it succeeds **and** `writes == PR_WRITES` still holds, store `{version: "", value, at}`. Failures keep the old value.
    - Return `{now: kept, fresh: Some(new)}` if something was kept, else `{now: new, fresh: None}`.
  - **`recent_read`.** If the hit has version `== PR_WRITES.to_string()`, `!force`, and is under 10 s old: return it. Otherwise spawn, store `{version: writes, value, at: now}`, and on `Err` delete only if the stored value is still this one.
  - **`forget_pr`.** `PR_WRITES += 1`, delete `pr_key(root, number)`, and set `at = None` on the `prs_key(main)` entry if there is one.
  - The old dev-only `clearDiffs()` at module load is not ported (there is no HMR).
- **C-R23 Time and ids.**
  - `now_iso()` is `Utc::now()` formatted with `%Y-%m-%dT%H:%M:%S%.3fZ`.
  - `now_ms() -> f64` is milliseconds since the Unix epoch.
  - UUIDs are v4, lowercase: session, terminal, approval and item ids.

### JS-semantics helpers (`sloppy_core::js`; I10)

- **C-R24** These are defined once here. Every crate uses them and does not re-implement them; the domain specs (D1, D2, D3a, D6, D7) reference them by name.

  | Helper | JS it reproduces | Used by |
  |---|---|---|
  | `utf16_len(&str) -> usize` | `s.length` | D5 (`cut`, `MAX_BODY`), D7 (`MAX_BODY`), D6 |
  | `utf16_to_byte(&str, units) -> usize` (clamps; rounds down to a char boundary) / `byte_to_utf16(&str, byte) -> usize` | string indices, LSP `character` | D6, D3a |
  | `slice_utf16(&str, start, end) -> &str` (never splits a surrogate pair; shrinks to char boundaries) | `s.slice(a, b)` | D6 (`slice160`) |
  | `js_trim(&str) -> &str` / `is_js_space(char) -> bool` (Unicode White_Space plus U+FEFF) | `trim()`, `\s` | D3a, D6, D7 |
  | `is_ascii_word(char) -> bool` (`[A-Za-z0-9_]`; in regexes write `(?-u:\w)`, `(?-u:\b)`, `[0-9]`) | `\w`, `\b`, `\d` | C, D3a, D6, D7 |
  | `js_number(f64) -> String`: shortest round-trip, no `.0` on integers, `-0` → `0`, `1e+21` / `1e-7` exponent forms past the JS thresholds, `NaN`, `Infinity` | `Number#toString`, template literals | D2, D6 (SVG paths, labels) |
  | `js_round(f64) -> f64` = `floor(x + 0.5)` | `Math.round` | D2 (`r2`), D6 |
  | `round_half_even(f64) -> f64`: like `js_round`, but an exact `.5` whose result is odd rounds down by one | the CSS colour-mix channel rounding | D2 (`mix`) |
  | `to_fixed(f64, digits) -> String`: rounds the exact binary value to `digits` decimals, an exact tie away from zero (Rust's `{:.n}` rounds ties to even) | `toFixed` | D6 (`secs`), C-R9 |
  | `locale_cmp(a, b, numeric: bool) -> Ordering`: root-locale collation through `icu_collator` (tertiary strength); `numeric = true` is `{numeric: true}` | `localeCompare` | D3a (tree order, numeric), D6 (layout `byPlace`, reference sorting), D4 (guides) |
  | `linkify::find(&str) -> Vec<(Range<usize>, String)>`: byte range + href of each bare `http(s)://…`, fuzzy `www.…` (href `http://www.…`) and e-mail (href `mailto:…`), with the boundary rules of D5-R100 rule 4 (stop at whitespace and `<`, drop unbalanced trailing `.,:;!?'")`); no bare domains | markdown-it `linkify` (linkify-it) | D5 (R100), D7 (R51) (integrator, I14) |

  JS `Map` iteration order is reproduced with `indexmap::IndexMap` and stable `sort_by`, never `sort_unstable_by` (D6 §5.1, D3a-R6).

## 7. UI

C contributes no UI beyond `bridge` (§4.2) and the conventions in §4.4. `HEADER` and `modes()` are in §3.9.

## 8. Persistence

### 8.1 Paths (`sloppy_core::paths`; each read at call time)

| fn | value |
|---|---|
| `home()` | `dirs::home_dir()` |
| `guides_dir()` | `GUIDES_DIR`, resolved against the cwd. Otherwise `dirs::config_dir()/sloppy-diff/guides`, the Electron packaged userData path: `~/Library/Application Support/sloppy-diff` on macOS, `~/.config/sloppy-diff` on Linux. |
| `repo_dir(root)` | `guides_dir()/path_slug(root)` |
| `settings_dir()` | `home()/.sloppy-diff` |
| `agent_settings_path()` | `settings_dir()/agent-settings.json` |
| `worktrees_dir()` | `WORKTREES_DIR` as given, otherwise `settings_dir()/worktrees` |
| `claude_projects_dir()` | `(CLAUDE_CONFIG_DIR or home()/.claude)/projects` |
| `prefs_path()` | `dirs::config_dir()/sloppy-diff/prefs.json` |
| `resources_dir()` | the bundled resources: `SLOPPY_RESOURCES` if set; else `<exe dir>/../Resources` inside a macOS `.app`; else `<exe dir>/resources`; in debug builds, `<workspace>/resources` (`env!("CARGO_MANIFEST_DIR")/../../resources`). D6 uses `resources_dir()/lsp/node_modules` (S11). |

### 8.2 On-disk layout

```
$GUIDES_DIR/
  <path_slug(root)>/                       per repo root (worktree toplevel)
    <start>..<stop>.json                   Guide (tab JSON)                               D4 writes; D1, D5 read
    threads/<scope>.json                   ThreadsFile {version:1, threads}; temp <file>.<pid>.tmp   D5
    sessions/<threadId>.diff               ask run cwd + the change for the agent, removed after   D5
    analysis/                              detached git worktree at the head commit (LSPs)          D6
    clangd/{root|analysis}/compile_commands.json                                                   D6
  <path_slug(main)>/                       per main checkout (often the same folder)
    agent-sessions/<uuid>.json             Session (compact JSON)                         D8
    worktree-scripts.json                  Scripts {setup, run} (tab JSON)                D8
~/.sloppy-diff/
  agent-settings.json                      AgentSettings (tab JSON)                       D8
  worktrees/<basename(main)>/<branch with / → -> | pr-<n>/     worktrees the app adds    D8
$CLAUDE_CONFIG_DIR|~/.claude/projects/<path_slug(cwd)>/        read-only: <id>.jsonl, <id>/subagents/agent-<x>.{jsonl,meta.json}   D8
$TMPDIR/sloppy-diff-codex-XXXXXX/output-schema.json            per codex run, removed on exit   D4
<config_dir>/sloppy-diff/prefs.json        Prefs (tab JSON)                               C
<resources>/lsp/node_modules/…             bundled language servers (read-only)           D6
```

### 8.3 Prefs keys (`sloppy_core::prefs::keys`)

The names are the old cookie and localStorage keys, unchanged. `<…>` marks a key fn, for example `keys::theme_css(id)`. "Absent at default" means the old code removed the key instead of storing the default.

| Key | Type | Default | Was | Owner |
|---|---|---|---|---|
| `changes` | `ChangeMode` | `Tokens` | cookie | D1 |
| `layout` | `Layout` | `Split` | cookie | D3b LayoutToggle |
| `width` | `Width` | `Max` | cookie | D3b ChangesToolbar |
| `prs` | `PrView` | `All` (not written from the compact list) | cookie | D7 PrList |
| `ai-provider` | `AgentProvider` | `default_provider()` (env) | httpOnly cookie | D4 |
| `vim` | `bool` | `false`, absent at default | LS `'on'` | D3b toggle / D5 editor (`vim_keys`) |
| `sloppy-diff:theme` | `ThemeMode` | `System`, absent at default | LS | D2 |
| `sloppy-diff:theme-light` / `-dark` | `String` theme id | `"light"` / `"dark"`, absent at default | LS | D2 |
| `sloppy-diff:themes` | `Vec<CustomTheme>` | `[]` | LS | D2 |
| `sloppy-diff:theme-css:<id>` | `String` | absent | LS | D2 |
| `sloppy-diff:theme-rules:<id>` | `String` | absent | LS | D2 (§15.4) |
| `sloppy-diff:ask-model` | `String` | `"default"` | LS | D5 |
| `sloppy-diff:ask-effort` | `Effort` | `Default` | LS | D5 |
| `sloppy-diff:ask-trail` | `bool` | `false` | LS | D5 (also read by D8) |
| `sloppy-diff:compose-intent` | `"ask"` \| `"comment"` | `"ask"` | LS | D5 |
| `sloppy-diff:ask-seen:<repo>:<scope>` | `BTreeMap<String, u32>` | `{}` | LS | D5 |
| `sloppy-diff:ask-typed:<repo>:<scope>` | D5 `Typed` | absent when all empty | LS | D5 |
| `sloppy-diff:reviewed:<repo>:<start>..<stop>:<createdAt>` | `Vec<String>` | `[]` | LS | D4 |
| `sloppy-diff:step-files:<same guide key>` | `BTreeMap<String, bool>` | `{}` | LS | D4 |
| `sloppy-diff:reply:<k>` | `String` | absent when blank | LS | D7 |
| `sloppy-diff:reply-failed:<k>` | `Vec<Sent>` (D7) | absent when none | LS | D7 |
| `file-folds` | `Vec<(String, bool)>` (`"{scope}\n{path}"`, oldest first, ≤ 1000) | `[]` | LS | D3b |
| `file-list-view` | `"tree"` \| `"list"` | `"tree"` | LS | D3b |
| `sidebar-docked` / `sidebar-folded` | `bool` | `false`, absent at default | LS | D1 |
| `sidebar-width`, `pr-sidebar-width` | `f64` px | absent (natural size) | LS | D1 |
| `agents-sidebar-width` | `f64` px | absent | LS | D8 |
| `ask-panel-width` (`PANEL_KEY`) | `f64` px | absent | LS | D1 / D5 |
| `agents-terminal-width` | `f64` px | absent | LS | D8 |
| `sidebar-commits-height` | `f64` px | absent | LS | D1 |
| `worktree-tabs:<main>` | `Tabs` (D1) | absent (first look) | LS | D1 |
| `worktree-tabs-last:<main>` | `BTreeMap<String, String>` tab key → `Location::to_href()` | `{}` | LS | D1 |
| `agents-last-session` | `BTreeMap<String, String>` worktree path → session id | `{}` | LS | D8 / D1 |
| `agents-terminal` | `bool` | `false`, absent at default | LS `'open'` | D8 |

Size prefs: a value `<= 0` reads as absent. They are written when a drag ends and removed on reset.

## 9. Environment variables

All of these are read at call time with `env::var` (C-R2). Empty counts as unset.

| Var | Default | Effect | Read by |
|---|---|---|---|
| `REPO` | process cwd | repo when the location has none (`/` and `/agents`) | D1, D8 |
| `REPO_ROOTS` | home | `:`-separated scan roots, each resolved | D1 |
| `REPO_SCAN_DEPTH` | `6` | scan depth; invalid or `0` means 6 | D1 |
| `GUIDES_DIR` | `<config_dir>/sloppy-diff/guides` | root of §8.2 | C |
| `AI_PROVIDER` | `claude` | default provider when the pref is absent or invalid; any other value makes `default_provider()` fail with `AI_PROVIDER must be claude or codex` | D4 |
| `CLAUDE_BIN` | `claude` | Claude Code CLI (one-shot runs and sessions) | D4, D8 |
| `CODEX_BIN` | `codex` | Codex CLI | D4 |
| `CLANGD_BIN` | `clangd` | clangd | D6 |
| `NODE_BIN` | `node` on PATH | runs the bundled TS and Svelte language servers (S11) | D6 *(DROPPED, pack drop-map)* |
| `GUIDE_MODEL` | CLI default | Claude model for guides | D4 |
| `ASK_MODEL` | CLI default | Claude model for asks | D4/D5 |
| `CODEX_MODEL` | CLI default | Codex default model | D4 |
| `CODEX_GUIDE_MODEL` | `CODEX_MODEL` | Codex model for guides | D4 |
| `CODEX_ASK_MODEL` | `CODEX_MODEL` | Codex model for asks | D4/D5 |
| `WORKTREES_DIR` | `~/.sloppy-diff/worktrees` | where new worktrees go | D8 |
| `CLAUDE_CONFIG_DIR` | `~/.claude` | Claude Code transcripts | D8 |
| `SHELL` | `/bin/zsh` | login PATH (C-R1) and terminal shells (`$SHELL -l`) | C, D8 |
| `GIT_SSH_COMMAND` | `ssh -o BatchMode=yes` | passed to D8's sync git | D8 |
| `SLOPPY_RESOURCES` | see `resources_dir()` | overrides the resources dir | C, D6 |

**Not ported:**
- `ORIGIN` and `PORT`, which only served the HTTP layer
- `VITEST`, which silenced logging under tests; cargo captures test output instead (C-R8)
- `ELECTRON_RUN_AS_NODE`: the LSPs run on the user's `node` (`NODE_BIN`, S11)

**Env the domains set for their children** (their specs define it):
- `CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD=1` (D4)
- `CLAUDE_AGENT_SDK_CLIENT_APP=sloppy-diff`, `CLAUDE_AGENT_SDK_VERSION`, `CLAUDE_CODE_ENTRYPOINT=sdk-ts` (D8)
- For D8's sync git `run`: `GIT_TERMINAL_PROMPT=0`, `GIT_OPTIONAL_LOCKS=0`, `LC_ALL=C`, `GIT_EDITOR=true`, `GIT_SSH_COMMAND`
- `GIT_TERMINAL_PROMPT=0` (D7 `git_fetch`)
- PTY variables: `TERM`, `COLORTERM`, `SLOPPY_ROOT`, `SLOPPY_WORKTREE`, with terminal-app variables stripped (D8)

## 10. API surface

**How to read these tables**
- **Kind:** Q query, C command, L live (latest-wins), E live every-item, P page load, S sync fn, U UI (view fn, component or UI-thread call).
- **Signatures:** the owning spec is authoritative for exact argument passing (borrowed vs owned, positional vs struct). These tables fix the names, kinds and types.
- **Names** are the snake_case of the old remote function where one existed.
- **"→ forget_pr":** the command calls `forget_pr(root, number, main_checkout(root))` after success.
- **"→ notify":** the command calls D8's `notify(main)` after success.

### 10.1 Old remote functions and endpoints

| Old | Rust path | Kind | Input | Output | Owner |
|---|---|---|---|---|---|
| `GET /` load | `sloppy_app::page::load_page` | P/L | `DiffRequest` | `Live<PageLoadEvent>` (C-R10) | D1 |
| `GET /agents` load | `sloppy_agents::agents_page` | P | repo param, else `REPO`, else cwd | `Result<AgentsPage>` | D8 |
| `GET /theme` load | `sloppy_app::ui::visual::theme_sample` | S | — | `DiffFile` (SAMPLE: parsed, tokens-annotated, highlighted) | D2 |
| `GET /agents/terminal?id=` (SSE) | `sloppy_agents::watch_terminal` | E | `id` | `Result<impl Stream<Item = TerminalEvent>>`: `Data(replay)`, live `Data`, then `Exit`; unknown id: `"That terminal is closed"` | D8 |
| `getAgentProvider` | `sloppy_ai::get_agent_provider` | S | — | `Result<AgentProvider>` (the pref, else `default_provider()`) | D4 |
| `setAgentProvider` | `sloppy_ai::set_agent_provider` | S | `AgentProvider` | `Result<AgentProvider>`; writes the pref; the caller `set`s the query | D4 |
| `getRepos` / `rescanRepos` | `sloppy_app::repos::{get_repos, rescan_repos}` | Q / C | — | `Result<Scan>` (scan cached 10 min; rescan: the caller `set`s `get_repos`) | D1 |
| `pickRepo` | Rune `tx.open_folder` in the UI, then `sloppy_app::repos::pick_repo` | C | `folder: PathBuf` | `Result<String>` repo root; not a repo: `"{folder} is not inside a git repository"` | D1 |
| `getWholeFile` | `sloppy_diff::get_whole_file` | Q | `repo, rev ("" = worktree), path` | `Result<WholeFile>`; missing: `NotFound("{path} isn't there anymore")` | D3a |
| `getBranch` | `sloppy_ai::get_branch` | Q | `repo, branch` | `Result<BranchStatus>` | D4 |
| `getRange` | `sloppy_ai::get_range` | Q | `repo, start, stop` | `Result<RangeInfo>` (resolved shas) | D4 |
| `generateGuide` | `sloppy_ai::generate_guide` | C | `repo, start, stop, pr: Option<u64>` (provider read from prefs) | `Result<GuideRange>` (root + resolved) | D4 |
| `followGuide` | `sloppy_ai::follow_guide` | L | `repo, start, stop, cancel` | `Result<impl Stream<Item = GuideProgress>>`; no job: `NotFound("No guide is being generated for this range")` | D4 |
| `cancelGuide` | `sloppy_ai::cancel_guide` | S | `repo, start, stop` | `()` | D4 |
| `deleteSavedGuide` | `sloppy_ai::delete_saved_guide` | C | `repo, start, stop` | `Result<()>` | D4 |
| `askClaude` | `sloppy_ask::ask_claude` | C | `AskRequest {repo, from, to, pr: Option<u64>, branch, question: Question}` (provider read from prefs, S18) | `Result<AskResponse {scope, thread}>` | D5 |
| `followAnswer` | `sloppy_ask::follow_answer` | L | `repo, scope: &Scope, thread` | `Result<impl Stream<Item = Answer>>`; no job: `NotFound("The agent is not answering in this thread")` | D5 |
| `otherThreads` | `sloppy_ask::other_threads` | Q | `repo, scope` | `Result<Vec<Elsewhere>>` | D5 |
| `stopAnswer` | `sloppy_ask::stop_answer` | S | `repo, scope, thread` | `Result<()>` | D5 |
| `removeThread` | `sloppy_ask::remove_thread` | C | `repo, scope, thread` | `Result<()>` (cancels first) | D5 |
| `codeTokens` | `sloppy_ask::code_tokens` | S | `lang: &str, text: &str` | `Vec<LineToken>`: UTF-8 byte offsets into `text`, `ty: TokenType` (from D3a's `token_ranges`); unknown language or failure: empty | D5 (D3a) |
| `getChangeMap` | `sloppy_lsp::get_change_map` | Q | `MapRange {repo, start, stop}` | `Result<ChangeMap>` (memoised per root/from/to until exit, failures forgotten) | D6 |
| `expandChangeMap` | `sloppy_lsp::expand_change_map` | Q | `MapRange, way: Way, node: NodeRef` | `Result<ChangeMap>` | D6 |
| `getPullRequests` | `sloppy_gh::get_pull_requests` | Q | `repo` | `Option<Vec<PrSummary>>` (= `recent_pull_requests(main).now`; errors: None) | D7 |
| `commentOnReview` | `sloppy_gh::comment_on_review` | C | `repo, number, pr (node id), commit, suggestion: Suggestion, post: bool` | `Result<Added>` → forget_pr | D7 |
| `removeComment` | `sloppy_gh::remove_comment` | C | `repo, number, id, kind: CommentPlace` | `Result<()>` → forget_pr | D7 |
| `updateComment` | `sloppy_gh::update_comment` | C | `repo, number, id, kind: CommentPlace, body` | `Result<()>` → forget_pr | D7 |
| `addComment` | `sloppy_gh::add_comment` | C | `repo, number, pr, body` | `Result<()>` → forget_pr | D7 |
| `setResolved` | `sloppy_gh::set_resolved` | C | `repo, number, thread, resolved: bool` | `Result<()>` → forget_pr | D7 |
| `finishReview` | `sloppy_gh::finish_review` | C | `repo, number, pr, event: VerdictEvent, body` | `Result<()>` → forget_pr | D7 |
| `changePr` | `sloppy_gh::change_pr` | C | `repo, number, pr, change: PrChange` | `Result<()>` → forget_pr | D7 |
| `updatePrBranch` | `sloppy_gh::update_pr_branch` | C | `repo, number, pr, head` | `Result<()>` → forget_pr | D7 |
| `mergePr` | `sloppy_gh::merge_pr` | C | `repo, number, pr, options: MergeOptions` | `Result<()>` → forget_pr | D7 |
| `followWorktrees` | `sloppy_agents::follow_worktrees` | L | `repo, fetch: bool` | `impl Stream<Item = Result<WorktreeSnapshot>>` | D8 |
| `fetchRepo` | `sloppy_agents::fetch_repo` | C | `repo` | `Result<()>` | D8 |
| `pullWorktree` | `sloppy_agents::pull_worktree` | C | `repo, cwd` | `Result<PullOutcome>` → notify | D8 |
| `rebaseWorktree` | `sloppy_agents::rebase_worktree` | C | `repo, cwd` | `Result<RebaseOutcome>` → notify | D8 |
| `pushWorktree` | `sloppy_agents::push_worktree` | C | `repo, cwd` | `Result<()>` → notify | D8 |
| `deleteWorktree` | `sloppy_agents::delete_worktree` | C | `repo, cwd, force: bool` | `Result<()>` → notify | D8 |
| `abortWorktree` | `sloppy_agents::abort_worktree` | C | `repo, cwd` | `Result<()>` → notify | D8 |
| `startSession` | `sloppy_agents::start_session` | C | `StartSession {repo, cwd: Option, text, mode: Mode, model, effort: Effort, base: Option}` | `Result<Started>` → notify | D8 |
| `checkoutPr` | `sloppy_agents::checkout_pr` | C | `repo, number: u64` | `Result<String>` (worktree path) → notify | D8 |
| `setSessionOpen` | `sloppy_agents::set_session_open` | C | `repo, id, open: bool` | `Result<()>` → notify | D8 |
| `seeSession` | `sloppy_agents::see_session` | C | `repo, id` | `Result<()>` → notify | D8 |
| `followSession` | `sloppy_agents::follow_session` | L | `repo, id` | `impl Stream<Item = Result<Session>>` | D8 |
| `followSubagent` | `sloppy_agents::follow_subagent` | L | `repo, id, tool_use_id` | `impl Stream<Item = Result<Option<Vec<Item>>>>` | D8 |
| `sendMessage` | `sloppy_agents::send_message` | C | `repo, id, text, force: bool` | `Result<SendResult>` | D8 |
| `forkAndSendMessage` | `sloppy_agents::fork_and_send_message` | C | `repo, id, text` | `Result<String>` (fork id) → notify | D8 |
| `openClaudeCodeSession` | `sloppy_agents::open_claude_code_session` | C | `repo, cwd, claude: String` | `Result<String>` (app session id) → notify | D8 |
| `stopTurn` | `sloppy_agents::stop_turn` | C | `repo, id` | `Result<()>` | D8 |
| `stopAgent` | `sloppy_agents::stop_agent` | C | `repo, id, task_id` | `Result<()>` | D8 |
| `changeMode` / `changeModel` / `changeEffort` | `sloppy_agents::{change_mode, change_model, change_effort}` | C | `repo, id, Mode \| String (check_model) \| Effort` | `Result<()>` | D8 |
| `getModels` | `sloppy_agents::get_models` | Q | `repo` | `Result<Vec<ModelOption>>` (process-lifetime cache, dropped on failure) | D8 |
| `answerApproval` | `sloppy_agents::answer_approval` | C | `repo, id, approval, decision: Decision` | `Result<()>` | D8 |
| `getAgentSettings` | `sloppy_agents::get_agent_settings` | Q | — | `AgentSettings` (field-by-field defaults, never fails) | D8 |
| `setAgentSettings` | `sloppy_agents::set_agent_settings` | C | `AgentSettings` | `Result<AgentSettings>` (wrapper trimmed, `check_model`); the caller `set`s the query | D8 |
| `getTerminals` | `sloppy_agents::get_terminals` | Q | `repo, cwd` | `Result<Vec<TerminalInfo>>` | D8 |
| `newTerminal` | `sloppy_agents::new_terminal` | C | `repo, cwd, run: bool` | `Result<TerminalInfo>`; the caller re-issues `get_terminals` | D8 |
| `closeTerminalIn` | `sloppy_agents::close_terminal_in` | C | `repo, cwd, id` | `Result<()>`; the caller re-issues `get_terminals` | D8 |
| `typeInTerminal` | `sloppy_agents::type_in_terminal` | S | `id, data: &[u8]` | `Result<()>` (sync, so typed order is kept) | D8 |
| `sizeTerminal` | `sloppy_agents::size_terminal` | S | `id, cols: u16, rows: u16` | `Result<()>` | D8 |
| `getScripts` / `setScripts` | `sloppy_agents::{get_scripts, set_scripts}` | Q / C | `repo (, Scripts)` | `Result<Scripts>` / `Result<()>` (trimmed); the caller re-issues `get_scripts` | D8 |

**Other changes to the inputs:**
- The old `follow: string` key arguments of `followGuide` and `followAnswer`, which only defeated SvelteKit's stream cache, are dropped. Every Rust call makes a new stream.
- Old "unchecked" type validation is replaced by Rust types. Value validation (regexes, ranges, non-empty text) keeps its exact messages.

### 10.2 Cross-domain backend functions (no remote counterpart)

Every function a domain's §3 provides and another domain consumes. Shapes are the owner's §3.

| Crate (owner) | Functions | Consumers |
|---|---|---|
| `sloppy_core` (C) | `init`, `init_for_tests`, `spawn`, `live_result`; `env::{var, override_var, test_lock}`; `paths::*` (§8.1); `json::*`; `js::*` (C-R24); `log`, `logged`, `Timing`; `prefs()`, `prefs::keys`; `cache::*` (C-R22); `chunk`; `process::Cmd` (§11); the §3 helpers (`same_sha`, `time_ago`, `repo_name`, `branch_scope`, `check_scope`, `check_thread_id`, `new_thread_id`, `lines_of`, span helpers, hunks helpers, `order_sections`, `KINDS`, `check_effort`, `check_model`, `check_mode`, `next_mode`, `cycles_mode`, `modes`, `provider_label`, `role_of`) | all |
| `sloppy_git` (D3a; `worktrees.rs` = D8-WP3) | `list_worktrees`, `main_checkout` (D8-R45/R46, moved here for the gh↔agents cycle, 04 §10 G1), `git`, `repo_root`, `current_branch`, `read_diff`, `read_file_at`, `list_branches`, `list_commits`, `recent_commits`, `resolve_commit`, `resolve_start`, `default_branch`, `is_default_branch`, `merge_base`, `branch_base`, `former_tips`, `describe_branch`, `nearest_branch`, `commits_in_range`, `commit_log`, `commit_info`, `empty_tree`, `ref_state`, `error_message` | D1, D4, D5, D6, D7, D8 |
| `sloppy_diff` (D3a; `hunk_text.rs` = D5-WP1) | `hunk_text` (D5-R11, G1), `parse_diff`, `annotate_changes`, `highlight_files`, `highlight_file`, `highlight_text`, `highlight_block`, `token_ranges`, `detect_language`, `fence_language`, `Language::from_name`, `split_rows`, `file_tree`, `tree_order`, `gaps_of`, `path::{display_path, split_path, is_generated}`; re-exported hunks helpers | D1, D2, D3b, D4, D5, D6, D7 |
| `sloppy_ai` (D4) | `default_provider`, `provider_from_pref`, `model_for(provider, Purpose)`, `PROVIDER_PREF`; `run_agent(AgentOptions) -> AgentRun`, `describe_tool`; `JobQueue::{new, get, start, emit, cancel}`, `watch_job`; `load_guide`, `save_guide`, `delete_guide`, `guide_ending_at`, `list_guides`, `reconcile`, `prepare_guide`, `start_guide`, `get_job`, `cancel_job` | D1, D5 |
| `sloppy_ask` (D5) | `load_threads`, `prepare_threads`, `adopt_threads`, `parse_suggestions`, `first_line`, `straight_answer`, re-exports of `hunk_text` / `untrusted` / `cut` / `pr_context` / `pr_context_of(root, n)` (G1), `display_text`, `BLAST_QUESTION`; re-exported scope and span helpers | D1, D3b, D4, D6, D7, D8 |
| `sloppy_lsp` (D6) | `hold_checkout(root, to, &dyn Reporter, &CancellationToken) -> Result<Hold>`, `blast_radius(BlastSource, dir, &Anchor, &[DiffFile], &dyn Reporter, &CancellationToken) -> String`; `map::{layout, heat}` | D5, UI |
| `sloppy_gh` (D7; `pr_context.rs` = D5-WP2) | `pr_context`, `pr_context_of`, `untrusted`, `cut` (D5-R33/R34, G1), `check_pr_number`, `checkout_pull_request`, `load_pull_request`, `read_pull_request -> PrRead`, `list_pull_requests`, `recent_pull_requests -> Revalidated<Option<Vec<PrSummary>>>`, `github_markdown`, `comment_on`, `suggestion_for`, `place_threads`, `where_`; `images::{from_github, fetch_image}` | D1, D3b, D4, D5, D8 |
| `sloppy_agents` (D8) | `main_checkout` (re-export of `sloppy_git`'s), `check_worktree`, `busy_in`, `notify`; `steps::{fold_steps, summarize}`, `branch::slug_of`, `fuzzy::fzf`; `Mode::next` (= `next_mode`) | D1, D5, D7 |

### 10.3 Cross-domain UI entry points (`sloppy-app::ui::<domain>`)

| Owner | Items | Consumers |
|---|---|---|
| D1 `shell` | `Shell::{navigate, navigate_params, location, navigating_to, navigation_pending, page_data, restored_ask}`, `url`, `invalidate_page`, `invalidate_all`, `reload`, `ReloadDone`, `ShellEvent`, `refresh_queries` hooks (§4.3); `typing`; `worktree_strip`, `sidebar_layout`, `resize_handle`, `stored_size`, `ref_picker`, `commit_list`, `repo_list`, `list_nav`, `ScrollSpy`, `reveal_in_list`, `Slow`, `diff_width`, `close_tab`; `places::{signal, linked_pr, read_tabs, save_tabs, checked_out, in_tab_order, LAST_SESSION_KEY}`; `HEADER`, `PANEL_KEY` | D3b, D4, D5, D6, D7, D8 |
| D2 `visual` | `t()`, `begin_frame`, `Theme::{token, radius, shadow}`, `alpha`, `mix_oklab`, `ThemeStore`; `button`, `button_look`, `segmented`, `pill_select`, `popover`, `popover_panel`, `logo`, `file_icon`, `status_badge`, `change_bar`, `step_chip`, `tool_text`, `spinner`, `bone`, `icon`, `rain_orb`, `sorter`, `flash_overlay`, `theme_toggle`, `theme_editor`, `ty`, `motion` | all UI |
| D3b `diff` | `FileDiff` (builder + host API `rows`, `estimate`, `build_row`, `header`, `content_width`, `sticky_inset`, `find_source`), `DiffViewState::{index, scroll_row, scroll_to_file, reveal_line, flash, offer_key, last_copy, clear_last_copy, threads_changed}`, `RowIndex`, `file_list`, `find_bar`, `find_key`, `changes_toolbar`, `layout_toggle`, `diff_skeleton`, `diff_rows`, `page_column` (no `page_rows`: hosts concatenate `FileDiff::rows`) | D1, D4, D5, D6, D7 |
| D4 `guide` | `GuideJob`, `open_if_still`, `guide_dialog`, `guide_running`, `guide_view`, `saved_guides`, `agent_picker` | D1, D5 |
| D5 `ask`, `chat` | `Threads` (+ `configure`, `resume`, `comment`, `review`, `in_` (D5-R50), …), `ask_layer`, `ask_layer_key`, `ask_lens`, `added_lines`, `reveal`, `reveal_anchor`, `editor` + `EditorState`, `ask_field`, `lossless`, `extension_of`, `chat::markdown(md, MarkdownOpts)` with `MarkdownOpts {streaming, highlight, selectable, images, base_size}` (D7 passes `images` and a base size and skips the pre-pass), `chat::model_markdown` (the model-output pre-pass, D5 only), `chat::{chat_header, composer, step, steps, turn_meta, user_message, working, worked_for}`, `Mentionable` | D1, D3b, D4, D7, D8 |
| D6 `map` | `change_map_view(ChangeMapProps)` | D1 |
| D7 `pr` | `pr_list`, `pr_skeleton`, `pr_overview`, `review_nav`, `review_mark`, `review_card`, `unplaced_threads`, `avatar`, `gh_markdown`, `fresh::{keep_fresh, refresh, on_event}`, `jump::jump_to_thread`, `images::Images` | D1, D3b, D5 |
| D8 `agents` | `session_view`, `agent_pickers`, `band`, the agents page view | D1, D5 |

## 11. Process-spawn helper (`sloppy_core::process`)

```rust
pub struct Cmd { /* program, args, cwd, env overrides, stdin, timeout, max_output, kill_on_drop, log */ }
impl Cmd {
    pub fn new(program: impl AsRef<OsStr>) -> Cmd;
    pub fn arg(self, a) -> Cmd;  pub fn args(self, it) -> Cmd;
    /// recorded in ProcessError: `args` = what the caller asked for (git: without -C), `argv` = everything spawned
    pub fn display_args(self, args: Vec<String>) -> Cmd;
    pub fn cwd(self, dir) -> Cmd;                          // spawn cwd; default: inherit
    pub fn env(self, k, v) -> Cmd;  pub fn env_remove(self, k) -> Cmd;   // over the inherited env (no overrides = plain env)
    pub fn stdin(self, bytes) -> Cmd;                      // written by a task, then closed; default Stdio::null()
    pub fn timeout(self, d: Duration) -> Cmd;              // default none
    pub fn max_output(self, bytes: usize) -> Cmd;          // stdout cap; default 1 MiB (Node maxBuffer)
    pub fn kill_on_drop(self, on: bool) -> Cmd;            // default true
    pub fn logged(self, scope: &'static str, what: String) -> Cmd;   // C-R8 logged()
    pub async fn output(self) -> Result<Output>;           // Ok only on exit 0
    pub fn spawn(self) -> Result<Spawned>;                 // stdin/stdout/stderr piped
}
pub struct Output { pub stdout: String, pub stderr: String }
pub struct Spawned { pub child: tokio::process::Child, pub killer: Killer, pub exited: Exited }
/// Clone. kill(): SIGTERM once (unix; start_kill elsewhere), a no-op after exit.
#[derive(Clone)] pub struct Killer(/* pid + exited flag */);
/// Clone. async wait() -> Option<i32>: exit code; None = could not start or killed by a signal.
#[derive(Clone)] pub struct Exited(/* Shared future */);
/// Clone. The last `keep` chars of a child's stderr (claude, codex and LSP use 2000); optionally logs each chunk.
#[derive(Clone)] pub struct StderrTail(Arc<Mutex<String>>);
impl StderrTail { pub fn capture(stderr: ChildStderr, keep: usize, log: Option<&'static str>) -> StderrTail; pub fn get(&self) -> String; }
```

**Rules**
1. **No shell.** Arguments are passed as given. The child inherits the process env (with the login PATH from C-R1) plus any overrides. A `Cmd` without overrides is the **plain inherited env**, which D8 relies on for worktree add/remove and `branch -D` through D3a's logged `git`.
2. **Output.** Stdout and stderr are read in full and decoded with `String::from_utf8_lossy`.
   - If stdout goes over `max_output`, the child is killed and the call fails with `MaxBuffer`.
   - A non-zero exit fails with `Exit` and **keeps stdout**. `git diff --no-index` exits 1 on success, and its caller uses `err.stdout`.
3. **Spawn failures** fail with `Spawn(kind)`. `not_found()` tells callers that the program is missing:
   - gh shows `Pull requests need gh, the GitHub CLI: https://cli.github.com` (C-R6).
   - The Linux folder picker tries the next tool.
4. **Timeouts.** On timeout the child is killed and the call fails with `TimedOut`. Only these have timeouts, and nothing else gets one:
   - D8 sync git: 60 s
   - the login PATH lookup: 5 s
   - LSP shutdown: 2 s, then kill
5. **Cancellation.** `kill_on_drop(true)` is the default, so dropping an `output()` future or a `Child` kills the process.
   - The CLI runs (D4) set `kill_on_drop(false)` and stop through `Killer::kill()` (SIGTERM). Their `AgentEvents` drop kills the child if it is still running.
   - Long-lived children are owned by spawned tasks, never by a UI request future.
6. **Stdin.** Stdin is written by its own task, so a large prompt never deadlocks against stdout. `BrokenPipe` is ignored, because the exit reports the failure.
7. **Stdout streaming.** Line-oriented stdout uses `BufReader::lines()`: stream-json, JSONL and LSP framing. A line that isn't JSON is skipped by the caller.
8. **Git and gh** working dirs: C-R19.
9. **Output caps.**
   - D3a's `git()`: 256 MiB
   - D8's `run()`: 16 MiB
   - gh: no cap (D7-R1)
   - everything else: the 1 MiB default
10. **Logging** is opt-in with `.logged()`, so it happens only where C-R8 says.

## 12. Golden tests

C's own helpers, including the ports of D1's `cache.ts`, `timing.ts`, `log.ts` and `chunk.ts`, are tested here.
- Page-load tests are D1's (page.server.test.ts). They rely on C-R10, C-R11 and C-R19; the "deleted repo" case expects `/cannot change to|No such file/`.
- `hunk_id` tests are D3a's; the vectors are below.

**`same_sha`**

| a | b | result |
|---|---|---|
| `abc` | `abc` | true |
| `abcdef1` | `abcdef1234` | true |
| `1234567890ab` | `1234567` | true |
| `abcdef` | `abcdef12` | false (6 < 7) |
| `abcdef1` | `abcdef2` | false |

**`time_ago`** with `now = 2026-01-01T00:00:00.000Z`

| seconds ago | result |
|---|---|
| 0, 59 | `now` |
| 60 | `1m` |
| 3599 | `59m` |
| 3600 | `1h` |
| 86399 | `23h` |
| 86400 | `1d` |
| 604799 | `6d` |
| 604800 | `1w` |
| 2630879 | `4w` |
| 2630880 | `1mo` |
| 31570559 | `11mo` |
| 31570560 | `1y` |
| 34560000 | `1y` |
| −5 (future) | `now` |

The input `"nope"` gives `""`.

**`repo_name`**

| input | result |
|---|---|
| `/a/b/c` | `c` |
| `/a/b/c/` | `c` |
| `""` | `""` |
| `/` | `/` |

**`path_slug`**

| input | result |
|---|---|
| `/Users/me/x.y` | `-Users-me-x-y` |
| `/a/😀b` | `-a---b` |

**`branch_scope`**

| input | result |
|---|---|
| `team/topic` | `branch-team%2Ftopic` |
| `a b~!'()*-._é` | `branch-a%20b~!'()*-._%C3%A9` |

**`check_scope`**
- Accepted: `worktree`, `pr-1`, `pr-1234567890`, `branch-team%2Ftopic`, `abcd..ef01`.
- Rejected with `Invalid scope: …`: `pr-0`, `pr-12345678901`, `branch-`, `abc..def`, `../x`.
- `Scope` deserialisation of `"../x"` fails.

**Hunk ids** (vectors for D3a's tests, computed with the old JS)

| path | lines | id |
|---|---|---|
| `f.ts` | `ctx a, del b, add B, ctx c, add x, ctx d` | `h0e3coh5` |
| `src/é.ts` | `add "😀 x"` | `h0n4ch0w` |
| `a` | none | `h0ab0mvm` |

**hunks.ts.** The fixture is the diff `@@ -1,4 +1,5 @@\n a\n-b\n+B\n c\n+x\n d\n` on `f.ts`.

| call | result |
|---|---|
| `span_at(f.ts, New, 2)` | `{start 2, end 2, side New}` |
| `span_at(f.ts, Old, 2)` | `{start 1, end 1, side Old}` |
| `span_at(f.ts, New, 4, start_line 2)` | `{2, 4, New}` |
| `span_at(f.ts, New, 9)` | None |
| `span_at(g.ts, New, 2)` | None |
| `span_at(f.ts, New, 2, start_line 4)` | None |

`columns_of`:
- one line of 11 tabs plus `x`: 89
- the fixture: 80
- a 300-char line: 120

`line_stats(fixture)` is `{additions 2, deletions 1, lines 6}`.

**span.ts.** The file is `src/a.ts`; hunk `h1` has the lines `ctx keep (1,1)`, `del old (2,–)`, `add new (–,2)`.

`with_picked([{src/a.ts, h1, 1..2, "line 2"}, {src/b.ts, "whole file"}], "why?")` gives:

````
line 2 of `src/a.ts`:

```diff
-old
+new
```

The whole of `src/b.ts`, as changed here.

why?
````

| call | result |
|---|---|
| `with_picked([], "hi")` | `"hi"` |
| `split_picked(<the output above>)` | `([{src/a.ts, "line 2", code "-old\n+new"}, {src/b.ts, "whole file", ""}], "why?")` |
| `split_picked("just text")` | `([], "just text")` |
| `span_label(h1, {0, 2})` | `lines 1–2` |
| `span_label(h1, {1, 1})` | `line 2 (old)` |
| `span_label(h1, {1, 1, New})` | `no lines` |
| `in_span({0, 2, Old}, 2, add, None)` | false |
| `in_span({0, 2, Old}, 1, del, Some(New))` | false |
| `in_span({0, 2}, 2, add, Some(Old))` | true |

**`next_mode`**

| from | to |
|---|---|
| Default | AcceptEdits |
| AcceptEdits | Auto |
| Auto | Plan |
| Plan | Default |
| BypassPermissions | Default |

**`check_model`**
- ok: `default`, `claude-opus-4-1[1m]`, `gpt-5.1`
- `Not a model`: `opus 4`, the empty string

**`check_effort`**
- `xhigh` gives `Xhigh`
- `ultra` gives `Not an effort level`

**`order_sections`**: `[chore A, core B, supporting C, core D]` becomes `[B, D, C, A]`.

**`modes`**
- `modes(None)` has 4 entries, the last being `Range "Range"`.
- `modes(Some(12))` adds `Pr "PR #12"`.

**`role_of`**

| token type | role |
|---|---|
| Identifier | Variable |
| Tag | Type |
| TagName | Tag |
| Inserted | Add |
| Bold | Fg |
| Null | Constant |
| DocMarker | Comment |

`TokenType::from_name("class_name")` is `ClassName`, and its `as_str()` round-trips for all 100.

**`ProcessError`**

| stderr | failure | Display |
|---|---|---|
| `fatal: cannot change to '/x': No such file or directory\n` | any | `cannot change to '/x': No such file or directory` |
| `error: a\nfatal: b` | any | unchanged (trimmed) |
| `""` | git `Exit 128`, argv `-C /r status` | `Command failed: git -C /r status` |
| `""` | gh `Spawn(NotFound)` | `spawn gh ENOENT`, and `not_found()` is true |

**`Error`**: `NoUnpushedCommits("main").to_string()` is `main is the default branch and has nothing unpushed, pick a range instead`.

**`process`** (tests with real children)
- `sh -c 'echo out; echo err >&2; exit 3'` fails with `Exit`, code 3, stdout `out\n`, and Display `err`.
- A `sleep 5` with a 100 ms timeout fails with `TimedOut`.
- 2 MiB of stdout with the default cap fails with `MaxBuffer`.
- 8 MiB of stdin into `cat` returns without deadlocking.
- Dropping an `output()` future of `sleep 30` kills the child: its pid is gone within 1 s.
- `Killer::kill()` twice sends a single SIGTERM and never errors.

**`js`**

| call | result |
|---|---|
| `utf16_len("a😀")` | 3 |
| `slice_utf16("a😀b", 0, 2)` | `"a"` |
| `js_number(1.0)` | `"1"` |
| `js_number(0.1 + 0.2)` | `"0.30000000000000004"` |
| `js_number(1e21)` | `"1e+21"` |
| `js_number(1.5e-7)` | `"1.5e-7"` |
| `locale_cmp("a", "B", false)` | Less |
| `locale_cmp("file10", "file2", true)` | Greater |
| `locale_cmp("file10", "file2", false)` | Less |
| `js_trim("\u{FEFF} x ")` | `"x"` |
| `js_number(-0.0)` | `"0"` |
| `js_round(2.5)`, `js_round(-2.5)` | `3`, `-2` |
| `round_half_even(178.5)`, `round_half_even(179.5)` | `178`, `180` |
| `to_fixed(0.25, 1)`, `to_fixed(1.005, 2)` | `"0.3"`, `"1.00"` (1.005 is below the tie in binary) |

**`chunk`**: `chunk([1,2,3,4,5], 2)` is `[[1,2],[3,4],[5]]`; `chunk([1,2], 5)` is `[[1,2]]`; `chunk([], 3)` is `[]`.

**`Timing`**: entries `("a b/c", 1.23)` and `("x", 2.0)` give a header matching `^a_b_c;dur=1\.2, x;dur=2\.0, total;dur=\d`.

**`log`**: a 301-char message prints 300 chars followed by `…`.

**cache** (port of `cache.test.ts`; each case runs against fresh stores, and the clock is mocked with `tokio::time::pause`/`advance`)

1. Diff LRU drops the least recently used past 40 entries. Store `d0..d39` with weight 1, get `d0`, then store `d40`. Now `d1` is gone, and `d0` and `d40` are present.
2. Weight cap with the newest always kept:
   1. Store `a` (200k) and `b` (100k). `a` is present.
   2. Store `c` (1). `b` is gone.
   3. Store `huge` (1M). `a` is gone and `huge` is present.
3. Re-storing a key replaces its weight. Store `a` (299 999), then `a` again (1, value 2), then `b` (299 999). `a` is still 2.
4. `remember`:
   - It computes once per version: `("k","v1")`, `("k","v1")` and `("k","v2")` give 1, 1, 2.
   - It forgets failures: `("f","v")` with a failing compute is `Err`, and the next `("f","v")` gives 3.
5. `revalidate_pr` with `force=true`, `compute = ++calls`:
   1. The first call gives `fresh = None` and `now = 1`.
   2. The second gives `now = 1` and `fresh = 2`.
   3. The third gives `now = 2`.
   4. Then `forget_pr("/repo", 1, "/repo")`. The next call gives `fresh = None` and `now = 4`.
6. Other PRs are kept past a write, and the list is read again:
   1. `other = pr_key("/repo", 2)` is read as `"other"`, and `prs_key("/repo")` as `"list"`.
   2. `forget_pr("/repo", 1)`.
   3. `revalidate_pr(other, "next", false).fresh` is None.
   4. The list gives `now = "list"` and `fresh = "new list"`.
7. A read in flight across a write is not kept. Start a read of `pr_key("/repo", 3)` that is left pending, call `forget_pr("/repo", 3)`, then resolve it with `"before"`. The next `revalidate_pr(key, "after")` gives `now = "after"`.
8. A failed re-read keeps the last value. Read `"kept"`, then do a forced read that fails. A forced read after that gives `now = "kept"`.
9. A read under 10 s old is served without asking again, unless forced:
   1. `read()` gives `now = 1`.
   2. `read()` again gives `fresh = None` and `now = 1`.
   3. `read(force)` gives `fresh = 2`.
   4. Advance 10 001 ms. `read()` gives `fresh = 3`.
10. `recent_read` shares a read that is under 10 s old, including one still in flight:
    1. Two concurrent reads both give 1.
    2. `force` gives 2.
    3. `forget_pr` then a read gives 3.
    4. Advance 10 001 ms. The next two reads both give 4.
11. `recent_read` forgets failures: a failing read, then the next read gives `"next"`.

**`Location`**

| operation | result |
|---|---|
| `parse_href("/?repo=%2Fa+b&pr=")` | route Diff, `get("repo") == "/a b"`, `has("pr")`, `param("pr") == ""` |
| `set("commit", "x")` on `?branch=a&commits=b` after `delete("branch")` and `delete("commits")` | `?commit=x` |
| `to_href()` with no params | `/` |
| `to_href()` for Agents with params repo=/r and new="" | `/agents?repo=%2Fr&new=` |

**`DiffRequest::from_location`**

| params | mode |
|---|---|
| `{}` | Worktree |
| `{pr: ""}` | Pr |
| `{branch: x, pr: 1}` | Pr |
| `{branch: x, commit: y}` | Branch |
| `{commit: y, to: z}` | Commit |
| `{to: z}` | Range |
| `{from: a}` | Worktree |

| input | change mode |
|---|---|
| `changes=lines` | Lines |
| `changes=bogus` | Tokens |
| no param, pref `changes="lines"` | Lines |

Two requests that differ only in `force` are equal.

**`env`**
- `override_var("CLAUDE_BIN", Some("x"))` makes `var` return `Some("x")`, and the value is restored on drop.
- An override of `""` reads as `None`.

**`Prefs`**
- `get::<Layout>("layout")` over the stored `"bogus"` is None.
- After `set`, `remove`, `get` returns None.
- `keys_with_prefix("sloppy-diff:theme-css:")` returns exactly the tweak keys.
- A corrupt file is renamed to `.corrupt`, and the store starts empty.
- After `set` and `flush`, reopening returns the value.

**Serde round-trips.** Each of these old-app files loads, re-serialises and loads again, and both parses are equal:
- a guide, including one carrying `summaryHtml` and section `html`, which are dropped
- a thread file with an Anchor both with and without `hunk`, and a message with `steps`
- a session with every `Item` variant
- `agent-settings.json` containing only `{"autoPull": true}`: all the other fields take their defaults

Also:
- A session with `forkOf` serialises it, and one without it omits it.
- `Sync{conflicts: Some(vec![])}` serialises to `"conflicts":[]`.

## 13. Rune mapping and gaps

- **Backend results reach the UI only through `AppHandle::update`** (Pattern 2 in 90 §3). The bridge's one-slot mailbox makes this latest-wins. `rune::Latest` is reserved for CPU work started on the UI thread: `code_tokens`, fuzzy search, highlighting a typed fence.
- **The tokio runtime runs on its own threads.** The Rune loop stays on the main thread and never awaits.
- **`rune::prefs::Prefs` is not used,** so `sloppy-core` stays free of Rune and the keys keep their old names. `rune::dirs` is not needed; `dirs` covers it.
- **`pickRepo` uses `tx.open_folder`** (feature `native-file-dialog`), and the backend keeps only `sloppy_app::repos::pick_repo(folder)` = `repo_root(folder)` (D1-R31).
- **Window events** (§4.3): focus from the root's `.on_window_focus` (Rune answer 19); visibility by polling `AppHandle::is_visible()`, since there is no callback; no online/offline event.
- **`tx.focused()`** returns the focused element's key (Rune answer 20), which `typing()` reads (§4.4).
- **Name clash:** `sloppy_core::Live<T>` (a result stream) and `rune::Live<T>` (an animated value) are different types. Code that uses both imports them qualified.

## 14. Work packages

| WP | Content | LOC | Depends |
|---|---|---|---|
| **C-WP1** | Workspace `Cargo.toml` (all 9 crates as skeletons). `sloppy-core`: `error.rs` (Error, ProcessError, GitError, Failure), `env.rs` (var, overrides, test_lock, login_path, `init_for_tests`), `paths.rs` (incl. `resources_dir`), `json.rs`, `serde_util.rs`, runtime handle + `spawn`, `Live` + `live_result`, `log.rs`, `timing.rs`, `chunk.rs`. Tests: error, paths, env, log, timing, chunk. | ~650 | — |
| **C-WP2** | `js.rs` (C-R24: utf16 helpers, `js_trim`, `is_js_space`, `is_ascii_word`, `js_number`, `js_round`, `round_half_even`, `to_fixed`, `locale_cmp` via icu_collator; `linkify.rs`) and tests. | ~450 | WP1 |
| **C-WP3** | `types::{highlight, diff, refs, repos, ask, guide, provider}` with serde and helpers (hunks.ts fns, `same_sha`, `time_ago`, `repo_name`, `lines_of`, scope fns with the `Scope` newtype, span helpers, KINDS / `order_sections`), with the hunks.ts and span.ts goldens (30 §9.4 T-HUNK, 50 §9.9; 04 §10 G5). The `role_of` table, `TokenType::{COUNT, ALL, from_name, as_str}` and the 100 names come verbatim from 30-diff-engine.md §5. Golden tests and round-trip fixtures. | ~1300 | WP1 |
| **C-WP4** | `types::{pr (FromStr impls), map, agents, page, results, theme}` with serde, plus `MODES` / `EFFORTS`, the `check_*` fns, `next_mode`, `cycles_mode`, `modes`, `HEADER`, `DiffPayload::no_diff`, field-by-field `AgentSettings` load, round-trip fixtures. | ~900 | WP1, WP3 |
| **C-WP5** | `process.rs`: Cmd, `output` / `spawn`, max-buffer and timeout kills, kill-on-drop, stdin writer, Killer (SIGTERM once), Exited, StderrTail; tests. | ~500 | WP1 |
| **C-WP6** | `prefs.rs`: Prefs, global `prefs()`, `keys` (every §8.3 key as a const or fn), debounced flush thread, corrupt-file handling, tests. | ~350 | WP1 |
| **C-WP7** | `cache.rs` (C-R21, C-R22) with the 11 golden cases. | ~400 | WP1 |
| **C-WP8** | `sloppy-app::nav`: `Route`, `Location` (URLSearchParams semantics, href parse and format), `DiffRequest::from_location`, `PageLoadEvent`. Tests from §12. | ~300 | WP3, WP4, WP6 |
| **C-WP9** | `sloppy-app::bridge`: Query, LiveQuery, LiveHandle (token + abort), `Bridge::{query, set, command, live, every}`, one-slot mailbox, generation guard. Headless tests with `rune::Runtime` and a virtual clock: a stale query is discarded, `live` keeps only the newest, `every` keeps order, dropping cancels the token and the stream. The reload fns of §4.3 are D1's (D1-WP4). | ~450 | WP1, Rune rev |

**Ordering**
- WP1 goes first.
- WP2, WP3, WP5, WP6, WP7 and WP9 can then run in parallel.
- WP4 comes after WP3; WP8 after WP3, WP4 and WP6.

**Downstream dependencies**
- Every type-using WP depends on WP3 or WP4.
- Every spawning WP depends on WP5.
- D1 and D7 depend on WP7.
- Every UI WP depends on WP9; D1's page WPs also on WP8.

## 15. Contract notes and open questions

1. **Names fixed here.**
   - `DiffMode` (page), `ThemeMode` (theme); the agents' `Mode` stays (S12).
   - The page types: `Inputs`, `ResolvedRange`, `PageData`, `DiffPayload` (with `files_version`), `PageLoadEvent`, `DiffRequest`, `Route`, `Location`, `AgentsPage`.
   - Ask types: `ThreadsFile`, `ElsewhereAnchor`, `ElsewhereThread`, `ContextRef::{Span, Path}`, `Role`.
   - Guide, PR, agent and highlight types: `GuideDraftSection`, `StepChip`, `PrState`, `Mergeable`, `CommentPlace`, `PrIssue`, `ReviewerState`, `ReviewDecision`, `MyReview`, `ReviewTarget`, `SessionStatus`, `Decision`, `Choice`, `LineStats`, `Width`, `LineToken`, `TokenType`, `TokenRole`.
   - The §3.11 results: `WorktreeSnapshot`, `Started`, `SendResult`, `PullOutcome`, `RebaseOutcome`.
   - `Error::{BadRequest, NotFound, NoUnpushedCommits, Process, Cancelled, Other}`, `GitError`, `Revalidated`, `Live`, `ReloadDone`, `ShellEvent`.

   Domain-chosen names are kept: `RangeInfo`, `GuideRange`, `BranchStatus`, `GuideProgress` (D4), `AskRequest`, `AskResponse`, `Answer` (D5), `MapRange` (D6), `Added`, `PrRead` (D7), `Place`, `Tabs`, `LoadOutcome` (D1).
2. **Ambiguous source definitions, and how they are resolved.**
   - `Anchor` with `hunk` but no `start` / `end`: `lines_of` uses 0.
   - Session timestamps may be fractional (SDK `lastModified`): `f64`.
   - `Elsewhere.params`: an ordered `Vec`.
   - `Item.Tool.failed`: `Option<bool>`, because it is not a literal `true`.
   - An `AgentSettings` file with a mistyped field: read field by field.
   - `Question.retry` / `blast`: `Option<bool>`, as D5 asks.
   - `Source.root`: a `String`, and `Source.pr` / `AskRequest.pr`: a `u64`, not D5's `PathBuf` / `u32`; D8's `checkout_pr(number: u32)` is `u64` too. Every PR number is `u64` and every root is a `String`. D5 and D8 should adjust.
3. **Ownership moves.** Highlight types live in `sloppy-core` because `DiffLine` and `WholeFile` embed them; D3a stays authoritative for their variants and `sloppy_diff::highlight` re-exports them. `GitError` is `ProcessError`. The hunks.ts and span.ts helpers live in core and are re-exported by `sloppy_diff` and `sloppy_ask`.
4. **`sloppy-diff:theme-rules:<id>`.** It held raw CSS, which a native UI can't apply. D2 decides what the rules editor becomes; the key is kept.
5. **`invalidateAll` and queries: resolved** (D1-R60a). It did re-run queries; `keepFresh` used the page-only reload on purpose. Both are kept (§4.3).
6. **`code_tokens` returns `Vec<LineToken>`** (byte offsets into the given text, `TokenType`), replacing D5's current `(usize, usize, String)`. Offsets are relative to the whole `text`, not one line, so `start`/`end` may exceed a line. D5 should update §3.1.
7. **I1 / S13: resolved.** One renderer (rune-kit `Markdown` fed a string). The rendered PR fields are renamed to say what they hold: `PullRequest.body_html` → `body_md`, `PrComment.html` → `body_md`, both sanitised Markdown `String`s (D7 note 1 allows the rename; the types are not persisted). Each keeps its raw `body`. D7's text should be updated to the new names.
8. **`resources_dir()` layout** is the proposal in §8.1. The packaging WP must match it, or set `SLOPPY_RESOURCES`.
9. **File vectors.** `DiffPayload.files` is `Arc<Vec<DiffFile>>` + `files_version` (D1, D5). D3b's `FileDiff::new(Arc<DiffFile>)` / `file_list(&[Arc<DiffFile>])` and D6's `ChangeMapProps.files: Arc<[DiffFile]>` must move to that shape (§3.1).
10. **`SendResult.busy`** is `Option<u64>` ms (D8), not `f64`.
