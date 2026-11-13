# 30 — D3a: git reads and the diff engine

Crates `sloppy-git` and `sloppy-diff`. The source of truth is the `<old-app>` working tree.
Every golden value marked "(generated)" came from running the real TS modules under Node 26 on 2026-11-07.

## 1. Scope

D3a covers everything between `git` and the rows the viewer draws:

- shelling out to git for diffs, files, refs, commits and the "where did this branch split off" heuristics
- parsing `git diff` text into `DiffFile`s
- the intra-line token engine (LCS over tokens, reformat-only detection)
- syntax tokenising, which is the twinkleplop port
- hunk helpers
- split-row pairing
- the compacted file tree
- merging a whole file into a diff to expand context
- the test fixture repos

It does not cover the UI, which is D3b (`31-diff-viewer.md`), or caching, which is D1 (`cache.ts`).

Owned source files (✅ = read in full):

| File | Lines | ✅ |
|---|---|---|
| `src/lib/server/git.ts` | 585 | ✅ |
| `src/lib/server/git.test.ts` | 337 | ✅ |
| `src/lib/server/changes.ts` | 312 | ✅ |
| `src/lib/server/changes.test.ts` | 245 | ✅ |
| `src/lib/server/highlight.ts` | 267 | ✅ |
| `src/lib/server/highlight.test.ts` | 49 | ✅ |
| `src/lib/server/cpp.ts` | 334 | ✅ |
| `src/lib/server/cpp.test.ts` | 118 | ✅ |
| `src/lib/server/testing/fixture.ts` | 160 | ✅ |
| `src/lib/diff/types.ts` | 60 | ✅ |
| `src/lib/diff/parse.ts` + `parse.test.ts` | 245 + 133 | ✅ |
| `src/lib/diff/hunks.ts` + `hunks.test.ts` | 67 + 43 | ✅ |
| `src/lib/diff/split.ts` + `split.test.ts` | 44 + 37 | ✅ |
| `src/lib/diff/tree.ts` + `tree.test.ts` | 82 + 81 | ✅ |
| `src/lib/diff/whole.ts` + `whole.test.ts` | 49 + 35 | ✅ |
| `src/lib/diff/diff.remote.ts` | 21 | ✅ |

Also read, because the owned files use them. These belong to other domains:

- `lib/diff/path.ts` (D3b)
- `lib/chunk.ts` and `server/log.ts` (D1)
- `lib/refs.ts` (C)
- `themes.ts` TOKENS (D2)
- `node_modules/@twinkleplop/*` dist files: core 0.2.1, all language packages 0.1.4

## 2. Crates and modules

```
crates/sloppy-git/            depends on sloppy-core, tokio (process, fs), futures
  src/lib.rs                  git(), `pub use sloppy_core::GitError` (= ProcessError, S19), every read fn below
  src/branch_base.rs          branch_base, merged_base, nearest_branch, reflog helpers
  src/testing.rs              #[cfg(feature = "testing")] TestRepo, Fixture, BEFORE/AFTER, ISOLATED
  src/worktrees.rs            list_worktrees, main_checkout: specified in 80 D8-R45/R46, owned by D8-WP3, re-exported by
                              sloppy_agents (crate-cycle break gh↔agents, 04 §10 G1)

crates/sloppy-diff/           depends on sloppy-core, sloppy-git, regex, icu_collator, serde
  src/parse.rs                parse_diff, hunk ids (fnv1a)
  src/hunks.rs                widest, columns_of, find_hunk, line_stats, tinted, span_at
  src/split.rs                split_rows
  src/tree.rs                 file_tree, tree_order (ICU collation)
  src/whole.rs                gaps_of, get_whole_file (all in D3a-WP7, 04 §10 G3)
  src/path.rs                 display_path, split_path, is_generated (spec in 31; code and goldens in D3a-WP2, 04 §10 G2)
  src/hunk_text.rs            hunk_text: specified in 50 D5-R11, owned by D5-WP1 (04 §10 G1)
  src/annotate.rs             annotate_changes (port of changes.ts)
  src/highlight/mod.rs        Language, detect/fence_language, token_ranges, highlight_* , open_block
  src/highlight/token.rs      `pub use sloppy_core::types::highlight::{Language, TokenType, TokenRole, role_of, LineToken}` (S19: defined in core, variants authoritative here in §5)
  src/highlight/tp/           the twinkleplop port: compile.rs, vm.rs, reclass/*.rs, lang/*.rs
  src/testing.rs              #[cfg(feature = "testing")] run(), novel()
  assets/twinkleplop/<lang>.json   generated grammar data (see §6.6)
  tests/corpus/<lang>.json         generated conformance corpus (see §6.6)
```

Other crates' tests use the fixtures through a dev-dependency: `sloppy-git = { features = ["testing"] }` and `sloppy-diff = { features = ["testing"] }`.

## 3. Provided interface

`Result<T>` is `sloppy_core::Result<T>` (02-contracts). `root` is a canonical repo top level, as `&str` (contracts: every root is a `String`; `repo` and `cwd` are `&str` too).
Shared types (`DiffFile`, `Hunk`, `DiffLine`, `LineKind`, `FileStatus`, `FileChanges`, `ChangeMode`, `ChangeSummary`, `Layout`, `Branch`, `Commit`, `CommitInfo`, `BranchBase`, `BranchInfo`, `LineSpan`, `Side`) are defined in 02-contracts.md.

### sloppy-git (all `async`, tokio)

| Rust | TS | Used by |
|---|---|---|
| `git(cwd: &str, args: &[&str]) -> Result<String, GitError>` | `git` | D5 threads, D6 blast, D8 agents |
| `repo_root(repo: &str) -> Result<String>` | `repoRoot` | D1 D4 D5 D6 D7 D8 |
| `current_branch(root) -> Option<String>` | `currentBranch` | D1 |
| `read_diff(root, from: &str, to: &str) -> Result<String>` | `readDiff` | D1 D4 D5 D6 |
| `read_file_at(root, rev: &str, path: &str) -> Result<Option<String>>` | `readFileAt` | D3a highlight, get_whole_file |
| `list_branches(root) -> Result<Vec<Branch>>` | `listBranches` | D1 |
| `list_commits(root, rev: &str, limit: usize) -> Result<Vec<Commit>>` (TS default 200) | `listCommits` | D1 |
| `recent_commits(root, limit: usize) -> Result<Vec<Commit>>` (default 300) | `recentCommits` | D1 |
| `resolve_commit(root, rev) -> Result<String>` | `resolveCommit` | D1 D4 D5 D6 D7 |
| `default_branch(root) -> Option<String>` | `defaultBranch` | D1 D4 |
| `merge_base(root, a, b) -> Result<Option<String>>` | `mergeBase` | D7 |
| `branch_base(root, name, default_base: Option<&str>) -> Result<Option<BranchBase>>` | `branchBase` | D1 |
| `former_tips(root, name) -> Result<Vec<String>>` | `formerTips` | D1 |
| `is_default_branch(name, default_base: Option<&str>) -> bool` (sync) | `isDefaultBranch` | D1 |
| `describe_branch(root, name, default_base) -> Result<BranchInfo>` | `describeBranch` | D1 D4 |
| `nearest_branch(root, rev, default_base, prefer: &[&str]) -> Result<Option<String>>` | `nearestBranch` | D1 |
| `commits_in_range(root, start, stop) -> Result<Vec<Commit>>` | `commitsInRange` | D1 D4 |
| `commit_log(root, start, stop) -> Result<String>` | `commitLog` | D4 D5 |
| `commit_info(root, rev) -> Result<CommitInfo>` | `commitInfo` | D1 |
| `empty_tree(root) -> Result<String>` | `emptyTree` | D1 |
| `resolve_start(root, rev) -> Result<String>` | `resolveStart` | D1 D4 D5 D6 |
| `ref_state(root) -> Result<String>` | `refState` | D1 cache |
| `error_message(e: &Error) -> String` (sync) | `errorMessage` | D1 D4 D8 |

### sloppy-diff (sync unless marked; CPU-bound, so callers run them in `spawn_blocking`)

| Rust | TS | Used by |
|---|---|---|
| `parse_diff(patch: &str) -> Vec<DiffFile>` | `parseDiff` | D1 D2 D4 D5 D6 D7 |
| `annotate_changes(files: &mut [DiffFile], mode: ChangeMode) -> ChangeSummary` | `annotateChanges` | D1 D2 |
| `async highlight_files(root, from, to, files: &mut [DiffFile])` | `highlightFiles` | D1 |
| `highlight_file(file: &mut DiffFile, sources: Option<&Sources>)` | `highlightFile` | D2 theme page |
| `highlight_text(path: &str, lines: &[String]) -> Vec<Vec<LineToken>>` | `highlightText` | get_whole_file |
| `highlight_block(lang: Language, text: &str) -> Option<Vec<(usize, usize, TokenType)>>` | `highlightBlock` | D5 markdown, D7 github-markdown |
| `token_ranges(lang: Language, text: &str) -> Result<Vec<(usize, usize, TokenType)>, HighlightError>` | `tokenRanges` | D5 `code_tokens` |
| `detect_language(path: &str) -> Option<Language>` | `detectLanguage` | D7 |
| `fence_language(name: &str) -> Option<Language>` | `fenceLanguage` | D5 D7 |
| `Language::from_name(&str) -> Option<Language>` (= `isLanguage`), `Language::as_str()` | `isLanguage` | D7 |
| `open_block(source: Option<&str>, line: u32) -> String` | `openBlock` | internal, tested |
| `TokenType`, `TokenRole`, `role_of(TokenType) -> TokenRole`, `LineToken` | (new) | D2 colours, D3b, D5, D7 |
| `widest(lines: &[DiffLine]) -> usize`, `columns_of(files: &[DiffFile]) -> usize` | `widest`, `columnsOf` | D3b, D4 GuideView, D6, D1 |
| `find_hunk(files, id) -> Option<(&DiffFile, &Hunk)>` | `findHunk` | D1 D5 D6 D7 |
| `line_stats(hunks: &[Hunk]) -> LineStats{additions, deletions, lines}` | `lineStats` | D1 D3b D4 D5 |
| `tinted(line: &DiffLine) -> bool` | `tinted` | D3b |
| `span_at(files, path, side: Side, line: u32, start_line: Option<u32>) -> Option<LineSpan>` | `spanAt` | D5 D7 |
| `split_rows(hunk: &Hunk) -> Vec<SplitRow>` | `splitRows` | D3b |
| `file_tree(files: &[DiffFile]) -> Vec<TreeNode>`, `tree_order(files) -> Vec<usize>` | `fileTree`, `treeOrder` | D3b FileList |
| `gaps_of(hunks: &[Hunk], file: &WholeFile) -> Option<Gaps>` | `gapsOf` | D3b |
| `async get_whole_file(repo: &str, rev: &str, path: &str) -> Result<WholeFile>` | `getWholeFile` (remote query) | D3b FileDiff, D6 ChangeMapView |

## 4. Consumed interface

- **02-contracts (C):**
  - the shared types listed in §3
  - `sloppy_core::Error` / `Result`
  - `sloppy_core::log::logged(scope, what, fut)`, which is D1's `log.ts`. It logs `HH:MM:SS [git] <what> (<n>ms)` on success and `… failed (<n>ms): <first line of message>`. It is silent under tests, and a message is cut at 300 chars plus `…`.
- **D3b (31-diff-viewer.md), `lib/diff/path.ts`.** The code lives in `sloppy_diff::path`. Its exact definition:
  - `display_path(f)` = `f.old_path` if `status == Deleted`, else `f.new_path`.
  - `split_path(p)` = `(dir: p[..=last '/'], name: rest)`.
  - `is_generated(f)` = regex `(^|/)(pnpm-lock\.yaml|package-lock\.json|yarn\.lock|bun\.lockb?|Cargo\.lock|go\.sum)$` tested against `f.new_path`.
- **D1:** nothing else. Repo choice, caching and invalidation (`refState` → `repoVersion`) stay in D1.

## 5. Local data models

**S19:** `GitError` is `sloppy_core::ProcessError` (contracts C-R6; git errors are `Error::Process(ProcessError)`), with `args` without `-C <cwd>`, `cwd` = the `-C` dir, and `message()` = D3a-R2. `Language`, `LineToken`, `WholeFile` and `LineStats` below are **defined in `sloppy_core::types`** (contracts §3.0/§3.1) and re-exported by `sloppy_diff`; they are repeated here only because D3a is authoritative for the `Language`/`TokenType` variants. `Sources`, `SplitRow`, `TreeNode` and `Gaps` are D3a-local.

```rust
pub enum Language { Bash, Cpp, Css, Go, Html, Javascript, Json, Markdown, Python, Rust, Sql, Svelte, Toml, Tsx, Typescript, Yaml }
// as_str(): "bash","cpp","css","go","html","javascript","json","markdown","python","rust","sql","svelte","toml","tsx","typescript","yaml"

pub struct LineToken { pub start: u32, pub end: u32, pub ty: TokenType }  // byte offsets within one line
pub struct Sources { pub old: Option<String>, pub new: Option<String> }    // whole old/new file texts
pub struct SplitRow { pub left: Option<usize>, pub right: Option<usize> }  // indices into hunk.lines
pub enum TreeNode {
    Dir  { name: String, path: String, children: Vec<TreeNode>, additions: u32, deletions: u32 },
    File { name: String, file: usize },                                    // index into the files slice
}
pub struct WholeFile { pub text: Vec<String>, pub tokens: Vec<Vec<LineToken>> }
pub struct Gaps { pub before: Vec<Vec<DiffLine>>, pub after: Vec<DiffLine> }
pub struct LineStats { pub additions: u32, pub deletions: u32, pub lines: u32 }
```

### TokenType

Every name the TOKENS map in `themes.ts` knows, spelled exactly; `as_str()` / `from_name()` use these strings:

`boolean comment identifier keyword number operator punctuation regex string template attribute builtin class_name
constant decorator lifetime namespace parameter property type variable variant function attr_name doctype entity
tag_name css_variable selector selector_class selector_id selector_pseudo unit changed changed_marker deleted
deleted_marker hash heading inserted inserted_marker label autolink bold code code_block code_language italic
link_text strike url url_link url_title autolink_open autolink_close bold_open bold_close code_open code_close
italic_open italic_close link_text_open link_text_close strike_open strike_close blockquote_marker code_fence
front_matter_marker heading_marker hr list_marker task_marker escape hard_break expression svelte_block
svelte_directive output prompt prompt_prefix raw_code_block raw_front_matter raw_json raw_markup raw_script
raw_shell raw_style raw_svelte_expression string_escape format attr_sigil bit array_table_header datetime
block_scalar_header directive doc_marker plain_scalar tag null` (100).

### TokenType emitted per grammar (generated)

This is each tokenizer's vocabulary, so colouring and the token diffs depend on it:

| Lang | Types |
|---|---|
| bash | operator comment string punctuation variable keyword builtin identifier number regex string_escape boolean function |
| cpp | comment directive string number operator punctuation keyword boolean type identifier string_escape function constant |
| css | comment string keyword punctuation selector_id selector_class selector_pseudo operator selector number css_variable identifier property attribute unit string_escape function |
| go | comment string number operator punctuation keyword boolean function identifier string_escape namespace parameter constant |
| html | comment doctype punctuation tag_name operator string attr_name raw_script raw_style (raw_* are replaced by the embedded JS/CSS tokens) |
| javascript | comment string template number operator keyword boolean regex punctuation function identifier string_escape constant property class_name parameter namespace |
| json | string boolean keyword punctuation number string_escape |
| markdown | front_matter_marker raw_front_matter code_block code_fence heading_marker hr blockquote_marker list_marker hard_break escape link_text_open autolink_open entity code_open bold_open strike_open italic_open heading bold_close bold italic_close italic strike_close strike code_close code link_text_close link_text url_link url_title url property autolink_close autolink task_marker code_language raw_code_block |
| python | comment string number keyword operator punctuation identifier string_escape expression format boolean builtin constant class_name namespace parameter function |
| rust | comment string attr_sigil punctuation operator keyword number identifier builtin string_escape lifetime attribute class_name boolean constant namespace variant parameter function |
| sql | comment string identifier operator variable number punctuation string_escape bit keyword boolean type function |
| svelte | comment doctype punctuation expression svelte_block tag_name keyword operator string svelte_directive attr_name raw_script raw_style raw_svelte_expression (raw_* replaced by embedded tokens) |
| toml | comment property operator punctuation array_table_header string boolean keyword string_escape number datetime |
| tsx | comment string template number operator keyword boolean type decorator regex punctuation function identifier string_escape tag_name attr_name entity constant namespace property class_name parameter |
| typescript | comment string template number operator keyword boolean decorator regex punctuation function identifier string_escape constant namespace type property class_name parameter |
| yaml | comment string punctuation variable operator identifier keyword number string_escape boolean null property |

### TokenRole

**Colours are per `TokenType`, not per role.** D2 holds `Theme.syntax: [Option<Color>; TokenType::COUNT]` and draws with `visual::t().token(ty) -> TokenStyle` (D2 §6.6). There are two reasons:

- The two defaults take their colours per token from twinkleplop theme-github, which does not follow TOKENS. For example, `list_marker` there is #953800, while its role keyword is #cf222e.
- Copied themes override `--twp-<token>` one token at a time.

`role_of` is used only by D2 to build the per-token table for the 14 role-based themes.

The `TokenType` API D2 needs:

- `COUNT` (100)
- `ALL: [TokenType; COUNT]` in the order listed above, which is TOKENS order
- `ty as usize` = the index in `ALL`
- `from_name(&str) -> Option<TokenType>`
- `as_str()`

TokenRole variants:

`Boolean Comment Variable Keyword Number Operator Punct Regex String Attribute Builtin Type Constant Decorator Namespace Parameter Property Function Escape Tag Heading Fg Add Del Mod`

`role_of` is a verbatim copy of `TOKENS` in `src/lib/themes/themes.ts:14-115`:

| Role | Token types |
|---|---|
| Boolean | boolean |
| Comment | comment, doctype, hash, label, blockquote_marker, code_fence, front_matter_marker, hr, hard_break, doc_marker |
| Variable | identifier, variable, css_variable |
| Keyword | keyword, lifetime, selector_pseudo, unit, list_marker, expression, svelte_block, prompt_prefix, attr_sigil, block_scalar_header |
| Number | number, bit, datetime |
| Operator | operator |
| Punct | punctuation |
| Regex | regex |
| String | string, template, autolink, code, code_block, link_text, url, url_link, url_title, autolink_open, autolink_close, code_open, code_close, link_text_open, link_text_close, plain_scalar |
| Attribute | attribute, attr_name, svelte_directive |
| Builtin | builtin |
| Type | class_name, type, selector_class, code_language, tag |
| Constant | constant, variant, selector_id, null |
| Decorator | decorator, directive |
| Namespace | namespace |
| Parameter | parameter |
| Property | property |
| Function | function |
| Escape | entity, escape, string_escape, format |
| Tag | tag_name, selector |
| Heading | heading, heading_marker, array_table_header |
| Fg | bold, italic, strike, bold_open, bold_close, italic_open, italic_close, strike_open, strike_close, output, prompt, raw_code_block, raw_front_matter, raw_json, raw_markup, raw_script, raw_shell, raw_style, raw_svelte_expression |
| Add | inserted, inserted_marker, task_marker |
| Del | deleted, deleted_marker |
| Mod | changed, changed_marker |

Text outside any token, such as whitespace and gaps, inherits the row's text colour (`Fg`).

Styles beyond colour come from theme-github's CSS, through D2's `TokenStyle { color, bold, italic, underline, strike }`, and D3b applies all of them:

- `bold`, `heading`, `heading_marker` and `hr` are bold
- `italic` is italic
- `strike` is line-through
- `autolink` is underlined

In practice this only shows in markdown.

## 6. Behaviour

### 6.1 Process runner and shared rules

- **D3a-R1 `git(cwd, args)`.** It spawns `git -C <cwd> <args…>`.
  - No shell is used. The environment is inherited unchanged, stdin is null, and stdout and stderr are captured.
  - **Success:** exit code 0 returns stdout, decoded as lossy UTF-8 with no BOM stripping.
  - **Failure:** any other exit, or a spawn failure, gives `GitError`.
  - **Output cap:** stdout is capped at **256 MiB** (`maxBuffer`). Going over kills the child and fails with the message `stdout maxBuffer length exceeded`.
  - **Logging:** every call goes through `logged("git", format!("{} in {}", args.join(" "), cwd), …)`.
  - **Timeouts:** none.
- **D3a-R2 `GitError.message`.**
  - On a non-zero exit, the message is `Command failed: git -C <cwd> <args joined by ' '>\n<stderr>`.
  - On a spawn failure, it is `spawn git ENOENT` (or the OS error's text).
  - **`error_message(e)`:** if `e` is a git error with non-empty trimmed stderr, return that stderr with one leading `fatal: ` removed. Otherwise return the error's display message.
- **D3a-R3 `check_rev(rev)`.**
  - It fails with `Invalid revision: <rev>` when `rev` is empty, starts with `-`, or contains any whitespace (JS `\s`, see D3a-R60).
  - It runs before every rev reaches git. This stops `--output=<file>` injection from URL params.
- **D3a-R4 field separator.** Record formats use the unit separator `\x1f` (written `US` below) between fields, with one record per `\n` line. Output is split on `\n` and empty lines are dropped.
- **D3a-R5 parallelism.** Where the TS uses `Promise.all`, run the futures concurrently with `join`. `chunk(items, 16)` becomes sequential runs of at most 16 items, each run concurrent. Result order is always input order.
- **D3a-R6 stable sorts.** Every sort in this spec is stable (`sort_by`), as JS `Array.prototype.sort` is. Ties keep git's output order, which is refname-ascending for `for-each-ref`.
- **D3a-R7 minimum git: 2.41.**
  - `%(ahead-behind:<ref>)` in `for-each-ref`, used by `branch_base` and `nearest_branch`, was added in Git 2.41.
  - `rev-parse --path-format=absolute` needs 2.31.
  - There is no version check, the same as today. Older git fails with `fatal: unknown field name: ahead-behind:…`, which reaches the UI through `error_message`.
  - The README states the requirement.

### 6.2 Reads

- **D3a-R10 `repo_root(repo)`.** `rev-parse --show-toplevel`, trimmed.
- **D3a-R11 `current_branch(root)`.**
  - `rev-parse --abbrev-ref HEAD`, trimmed.
  - Any error returns `None`, for example an unborn HEAD.
  - A detached HEAD returns `"HEAD"`.
- **D3a-R12 `read_diff(root, from, to)`.**
  - `revs = [from or "HEAD", to]`, with empty strings dropped. Each rev is checked with `check_rev`.
  - **Tracked:**
    `git -C root -c core.quotePath=false diff --no-color --no-ext-diff --src-prefix=a/ --dst-prefix=b/ --find-renames <revs…> --`
  - The four `DIFF_FLAGS` always force `a/` and `b/`, whatever `diff.noprefix` or `diff.mnemonicPrefix` say.
  - If `to` is non-empty, return the tracked output; errors propagate.
  - If `to` is empty, this is the working tree: run tracked and `untracked(root)` concurrently and return `tracked + untracked`, as plain concatenation. That is `git diff HEAD`, so it covers staged and unstaged changes, plus untracked files.
- **D3a-R13 `untracked(root)`.**
  - **Listing:** run `ls-files --others --exclude-standard -z`, split on `\0`, drop empties, and keep the first **500** (`MAX_UNTRACKED`). There is no message for the rest.
  - **Per path:** in runs of 16, run
    `git -C root -c core.quotePath=false diff --no-index --no-color --no-ext-diff --src-prefix=a/ --dst-prefix=b/ -- /dev/null <path>`.
    - Exit code **1** is the normal case: `--no-index` exits 1 whenever the files differ. Use its stdout.
    - Any other failure gives `""`.
  - Join everything in path order.
  - Output shape (generated with git 2.54). A text file:
    ```
    diff --git a/new file.txt b/new file.txt
    new file mode 100644
    index 0000000..ce01362
    --- /dev/null
    +++ b/new file.txt\t          <- git appends a TAB when the path holds a space
    @@ -0,0 +1 @@
    +hello
    ```
  - A binary file gives `Binary files /dev/null and b/b.bin differ`.
  - An empty file gives the header lines only, with no `---`/`+++` lines.
- **D3a-R14 `read_file_at(root, rev, path)`.**
  - **Validation:** fail with `Invalid path: <path>` if `path` is absolute or any `/`-separated segment is `..`. If `rev` is non-empty, run `check_rev`.
  - **Working tree** (empty `rev`): read `root/path` as lossy UTF-8. Any IO error returns `Ok(None)`.
  - **At a rev:** run `cat-file blob <rev>:<path>`. Any git error returns `Ok(None)`.
  - Symlinks are followed, as today.
- **D3a-R15 `list_branches(root)`.**
  - Command:
    `for-each-ref --sort=-creatordate --format=%(refname)US%(refname:short)US%(objectname:short)US%(HEAD)US%(creatordate:iso-strict)US%(contents:subject) refs/heads refs/remotes refs/tags`
  - **Parse per line:**
    - `kind`: `local` if the ref starts with `refs/heads/`, `tag` if it starts with `refs/tags/`, else `remote`.
    - `current`: `HEAD == "*"`.
    - `name`, `sha`, `date` and `subject` come straight from the fields.
  - Drop refs whose full refname ends in `/HEAD`; `origin/HEAD` is a pointer, not a branch.
  - Errors propagate. D1 turns them into `[]`.
- **D3a-R16 commit log format.**
  - `log --format=%hUS%sUS%anUS%cIUS%DUS%p <args…> --`.
  - **Any error gives `[]`.** The error is swallowed.
  - **Parse per line into `Commit`:**
    - `sha`, `subject`, `author`, `date`: straight from the fields.
    - `parents`: `p.split(' ')`, or `[]` when empty.
    - `refs`: `D.split(", ")`. Strip a leading `HEAD -> ` and a leading `tag: `. Drop entries equal to `HEAD` or ending in `/HEAD`. An empty `D` gives `[]`.
- **D3a-R17 listing commits.**
  - `list_commits(root, rev, limit)` runs `check_rev(rev or "HEAD")`, then the log with `-n<limit> <rev or HEAD>`.
  - `recent_commits(root, limit=300)` runs the log with `-n<limit> --date-order HEAD --branches --tags --remotes`.
- **D3a-R18 `resolve_commit(root, rev)`.**
  - Runs `check_rev`, then `rev-parse --short=12 --verify <rev>^{commit}`, trimmed.
  - Errors propagate.
  - It can return more than 12 characters when a short sha is ambiguous.
- **D3a-R19 `default_branch(root)`.**
  1. `symbolic-ref --short refs/remotes/origin/HEAD`. On any error, treat the output as `""`. If the trimmed output is non-empty, return it, e.g. `origin/main`.
  2. Otherwise, for `main`, `master`, `trunk` in that order, return the first name where `rev-parse --verify --quiet refs/heads/<name>` succeeds.
  3. Otherwise `None`.
  - The result is a remote-qualified name when origin/HEAD exists, else a bare local name.
- **D3a-R20 `merge_base(root, a, b)`.** `merge-base a b`. Success gives `resolve_commit(trimmed)`; a git error gives `None`.
- **D3a-R21 `empty_tree(root)`.**
  - `hash-object -t tree /dev/null`, trimmed. That is `4b825dc642cb6eb9a060e54bf8d69288fbee4904` for SHA-1 repos.
  - It is not cached.
  - `is_empty_tree(root, rev)` = `rev` matches `^[0-9a-f]{40,64}$` and `rev == empty_tree(root)`.
- **D3a-R22 `commits_in_range(root, start, stop)`.**
  - Runs `check_rev` on both.
  - `range` = `stop` if `is_empty_tree(start)`, else `"<start>..<stop>"`.
  - Returns `list_commits(range, 500)` reversed, so oldest first.
- **D3a-R23 `commit_log(root, start, stop)`.**
  - Runs `check_rev` on both and builds the same `range` as R22.
  - Then `log --reverse --format=commit %h%n%s%n%n%b --stat=100 <range> --`.
  - Errors propagate.
- **D3a-R24 `commit_info(root, rev)`.**
  - Runs `check_rev`, then `show -s --format=%hUS%sUS%anUS%cIUS%pUS%HUS%PUS%b <rev>^{commit}`.
  - Any error fails with `No commit named <rev>`.
  - **Parse:** split on US. The first seven fields are `sha subject author date parents hash parentHashes`. `body` = the remaining fields re-joined with US, then trimmed; this drops the trailing newline. `parents` and `parentHashes` are split on `' '`, or `[]` when empty.
- **D3a-R25 `resolve_start(root, rev)`.**
  1. Run `check_rev`.
  2. If `is_empty_tree(rev)`, return `rev`.
  3. Return `resolve_commit(rev)` if it succeeds.
  4. On failure: if `rev` ends with `^`, `commit_info(rev minus the ^)` succeeds, and that commit has no parents, return `empty_tree(root)`. So `<root commit>^` means "from nothing".
  5. Otherwise return the **original** resolve error.
- **D3a-R26 `ref_state(root)`.**
  - Runs concurrently:
    - `refs` = `for-each-ref --format=%(objectname) %(refname) %(symref)`; errors propagate.
    - `head` = `rev-parse -q --verify HEAD`, or `""` on error.
    - `branch` = `symbolic-ref -q HEAD`, or `""` on error.
  - Returns `head + branch + refs`, with the raw outputs unmodified.
  - `%(symref)` catches origin/HEAD moving.
- **D3a-R27 `former_tips(root, name)`.**
  - Runs `check_rev`, then `log -g --format=%H <name> --`; any error gives `""`.
  - Returns the non-empty lines, de-duplicated and keeping the first occurrence, newest first.
- **D3a-R28 `is_default_branch(name, default_base)`.** `name == default_base || default_base.ends_with("/" + name)`.

### 6.3 Branch base, branch description and nearest branch

These are heuristics, so transcribe them exactly. "ref list" below means:

```
for-each-ref --format=%(refname)US%(refname:short)US%(ahead-behind:<X>) refs/heads refs/remotes [--contains=<X>]
```

- `ahead` (first number) = commits the ref has that `X` lacks.
- `behind` (second number) = commits `X` has that the ref lacks. So `behind == 0` means the ref contains `X`.
- `part` = the refname with `^refs/heads/` stripped, else `^refs/remotes/[^/]+/` stripped. So `feature` stands for both `refs/heads/feature` and `refs/remotes/origin/feature`.
- `local` = the refname starts with `refs/heads/`.
- Refs whose refname ends in `/HEAD` are dropped.
- Order is git's, which is refname ascending, so locals come before remotes.

**D3a-R30 `branch_base(root, name, default_base)`.**

1. Run `check_rev(name)` and build the ref list for `X = name`, without `--contains`. Errors propagate.
2. `self` = the first ref whose `short == name`. If there is none, fail with `<name> isn't a branch`.
3. `main` = the `part` of the first ref whose `short == default_base`, or `None`.
4. `order(a, b)` compares by these keys in turn:
   1. `a.behind - b.behind`
   2. the ref with `part == main` first
   3. `local` first
   4. `a.ahead - b.ahead`
5. **The default branch itself.** If `self.part == main`:
   - `upstream` = refs with `part == main`, `!= self` and `behind > 0`, stable-sorted by `order`. Take the first.
   - If there is none, return `None`.
   - Otherwise `point = merge_base(upstream.short, name)`. Return `{name: upstream.short, merge_base: point, merged: false}`, or `None` if there is no point.
6. **Already merged.** `into` = the first ref with `part == main && behind == 0`. If there is one, return `merged_base(name, into.short)` (R31).
7. `candidates` = refs with `part != self.part && behind > 0`, stable-sorted by `order`.
8. `common` = `rev-parse --path-format=absolute --git-common-dir`, trimmed.
9. `started` = the earliest `created_at(common, r.ref)` over `copies` = refs with `part == self.part`, which includes `self`.
   - Drop the `None`s, then stable-sort by `time` ascending and take the first.
   - The result may be `None`.
10. `line` = the set of lines of `rev-list --first-parent -n5000 <name>`. These are full shas.
11. **Tiers.** Take the first **25** candidates (`MAX_CANDIDATES`) and group them by `behind`, keeping first-seen order; with the sort above, that is ascending `behind`. For each tier in order:
    1. Set `fallback = None`.
    2. For each candidate in the tier:
       1. If `started` is set, compute `other = created_at(common, candidate.ref)`. If `other` is set and `taken_off(other, started)`, skip the candidate.
       2. `point` = `merge-base <candidate.short> <name>`, trimmed. On error, `""`. If it is empty, skip the candidate.
       3. If `line` contains `point`, return `{name: candidate.short, merge_base: resolve_commit(point), merged: false}`.
       4. Else, if `candidate.part == main` and `fallback` is unset, set `fallback = (candidate.short, point)`.
    3. After the tier, if `fallback` is set, return `{name, merge_base: resolve_commit(point), merged: false}` from it.
12. Return `None`.

- **`created_at(common, ref)`.**
  1. Read `<common>/logs/<ref>` as a string; on any error use `""`.
  2. Take the text **before the first `\t` anywhere**. If there is no tab, drop the last char, as JS `slice(0, -1)` does.
  3. Split on `' '`.
  4. `old = f[0]`, `sha = f[1]`, `time = f[len-2]` parsed as a number.
  5. Return `{sha, time}` only if all of these hold:
     - `old` matches `^0+$`
     - `sha` matches `^[0-9a-f]{40,64}$`
     - `time` is finite
  6. Otherwise return `None`.
  - Reftable repos have no `logs/` directory, so this is always `None` there and the reflog checks are skipped.
- **`taken_off(other, started)`.**
  - If `other.sha == started.sha`, the result is `other.time > started.time`.
  - Otherwise it is `merge-base --is-ancestor <started.sha> <other.sha>`: success means true, any error means false.

**D3a-R31 `merged_base(root, name, into)`.**

1. `after` = the non-empty lines of `rev-list --first-parent --ancestry-path <name>..<into>`. Errors propagate.
2. Concurrently:
   - `point` = `merge_base("<last of after>^1", name)` if `after` is non-empty, else `None`.
   - `tip` = `resolve_commit(name)`.
3. **Nothing of its own.** If `point` is `None` or `point == tip`, the branch was fast-forwarded, or is just behind:
   - `previous` = `resolve_commit("<tip>^")`, or `empty_tree()` on error.
   - Return `{name: into, merge_base: previous, merged: false}`.
4. Otherwise return `{name: into, merge_base: point, merged: true}`.

**D3a-R32 `describe_branch(root, name, default_base)`.**

1. Run `branch_base` and `resolve_commit(name)` concurrently; errors propagate. The result is `(base, tip)`.
2. **No base found:**
   - If `is_default_branch(name, default_base)`, fail with `NoUnpushedCommits(name)`. Its message is exactly `<name> is the default branch and has nothing unpushed, pick a range instead`. Callers must be able to tell it apart: D4's `getBranch` maps it to `{status: 'no-unpushed-commits', name}`.
   - Otherwise fail with `Couldn't tell which branch <name> was taken from, pick a range instead`.
3. `commits` = `commits_in_range(base.merge_base, tip)`.
4. Return `BranchInfo{name, base: base.name, merge_base, merged, tip, commits}`.

**D3a-R33 `nearest_branch(root, rev, default_base, prefer)`.**

1. Run `check_rev`.
2. `all` = the ref list for `X = rev` **with `--contains=<rev>`**. Each entry takes only `ahead`, which is the distance from `rev` to the ref's tip.
3. `locals` = the set of `part`s of local refs. `refs` = `all` minus the remote refs whose `part` is in `locals`; the local copy stands for both.
4. `main` = the `part` of the first ref in **`all`** whose `name` (short) `== default_base`.
5. `mainline` = the first ref in `refs` with `part == main`. If there is one and `on_first_parent_line(rev, mainline.name)`, return `mainline.name`.
6. `rank(name)` = the index of `name` in `prefer`, or `prefer.len()` if absent.
7. Stable-sort `refs` by `ahead` ascending, then `rank` ascending, then local first.
8. Return the first `name`, or `None`.

- **`on_first_parent_line(rev, branch)`:**
  1. Concurrently run `rev-parse --verify <rev>^{commit}` and `rev-parse --verify <branch>^{commit}`. If either errors, return false.
  2. If the trimmed shas are equal, return true.
  3. `after` = `rev-list --first-parent --ancestry-path --parents <sha>..<branch>`; on error `""`.
  4. `oldest` = the last line of the trimmed output, split on `' '`.
  5. Return `oldest[1] == sha`. When `after` is empty, `oldest[1]` doesn't exist and the result is false.

### 6.4 Parsing (`parse_diff`)

- **D3a-R40 lines.** Split the patch on `\n` only. A `\r` stays in the text (see Q1).
- **D3a-R41 main loop**, per line `i`:
  1. `diff --git <rest>`: start a new file. `(old_path, new_path) = git_header_paths(rest)`, `status = Modified`, `binary = false`, the counts are 0, `language = None`.
  2. Lines before the first `diff --git` are skipped.
  3. `@@…` (prefix `@@`): parse a hunk (R42), then continue at the index it returns.
  4. `--- <raw>`: `p = header_path(raw)`. `None` means `status = Added`, else `old_path = p`.
  5. `+++ <raw>`: `None` means `status = Deleted`, else `new_path = p`.
  6. The prefix `new file mode` sets `Added`. The prefix `deleted file mode` sets `Deleted`.
  7. `rename from <p>` sets `Renamed` and `old_path = unquote(p)`. `rename to <p>` sets `new_path = unquote(p)`.
  8. `copy from <p>` sets `Copied` and `old_path = unquote(p)`. `copy to <p>` sets `new_path`.
  9. The prefixes `Binary files ` and `GIT binary patch` set `binary = true`.
  10. Anything else is ignored: `index`, `similarity index`, `old mode`, `new mode`, base85 lines.
- **D3a-R42 hunk.**
  - **Header:** first remove one trailing `\r` from the line, if there is one. Then match against `^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@ ?(.*)$`, where `.` is Rust's: anything but `\n`.
    - **Deliberate deviation (lead decision, Q1).** The JS regex's `.` fails on `\r`, so the old app silently dropped every hunk with a section heading in CRLF files. The port keeps them (golden T-PARSE-25).
    - No match: return `i + 1` without adding a hunk.
    - `old_lines` and `new_lines` default to 1 when absent.
    - `section` = group 5, or `""`, with no `\r`.
    - `header` = the line with its trailing `\r` removed.
    - Content lines are not changed: their `text` keeps any `\r` (R40).
  - **Lines:** set `old_left = old_lines`, `new_left = new_lines`, `o = old_start`, `n = new_start`. Then for each following line:
    1. If the first char is `\`, set `no_newline = true` on the last pushed line, if any. This is checked **before** the count check, so a trailing `\ No newline` is always consumed.
    2. Else, if `old_left <= 0 && new_left <= 0`, stop.
    3. `+text`: push `{Add, text, old: None, new: n}`, then `n += 1`, `additions += 1`, `new_left -= 1`.
    4. `-text`: push `{Del, text, old: o, new: None}`, then `o += 1`, `deletions += 1`, `old_left -= 1`.
    5. ` text`, **or an empty line**: push `{Ctx, text[1..], old: o, new: n}`, then both counters advance and both `_left` decrease. The empty-line case covers tools that strip the space from empty context lines.
    6. Anything else: stop.
  - The counts may go negative; a `+` is still taken while `old_left > 0`.
  - Return the index of the first unconsumed line.
  - Because the header counts decide where the hunk ends, a deleted line `--- a/x` stays content.
- **D3a-R43 `header_path(raw)`.**
  1. `p` = `unquote(raw)` if `raw` starts with `"`, else `unquote(raw` up to the first `\t)`. The tab is the one git appends after names with spaces.
  2. `/dev/null` gives `None`.
  3. Otherwise strip one leading `a/` or `b/`.
- **D3a-R44 `git_header_paths(rest)`.** `strip(p)` removes one leading `a/` or `b/`.
  1. **Starts with `"`:**
     - `end` = `closing_quote(rest)`, which scans from index 1 and skips the char after each `\`. It returns the index of the next `"`, else `len-1`.
     - Return `(strip(unquote(rest[..=end])), strip(unquote(rest[end+2..])))`.
  2. **Ends with `"`:** `at` = the last index of ` "`. Return `(strip(rest[..at]), strip(unquote(rest[at+1..])))`.
  3. **Neither:** `half = (len - 5) / 2`. If `half` is an integer, `rest` starts with `a/`, `rest[2+half .. 5+half] == " b/"` and `rest[2..2+half] == rest[5+half..]`, return both halves. This settles paths that themselves contain ` b/`.
     - Byte lengths work, because the halves are equal strings.
     - Any slice that is not on a char boundary counts as "no match".
  4. **Otherwise** (a rename): `at` = the first index of ` b/`. If there is none, return `(strip(rest), strip(rest))`. Else return `(strip(rest[..at]), rest[at+3..])`. The second half is **not** stripped again.
- **D3a-R45 `unquote(p)`.**
  - If `p` does not both start and end with `"`, return it unchanged.
  - Otherwise walk the inner chars and build bytes:
    - A non-`\` char adds its UTF-8 bytes.
    - After a `\`:
      - If the next three chars are `[0-7]{3}`, add that octal byte and skip them.
      - Else add the escape byte for `a b t n v f r` (7 8 9 10 11 12 13).
      - Else add the char itself; JS adds its UTF-16 code unit, and git only emits ASCII here.
  - Decode the bytes as lossy UTF-8.
- **D3a-R46 finishing.**
  1. For each file: an empty `old_path` takes `new_path`, and an empty `new_path` takes `old_path`.
  2. Files are reordered by `tree_order` (R51). This puts untracked files and a folder's own files in tree order, not git's byte order.
  3. Then `id = "file-<index>"` in the new order.
  4. Then hunk ids.
- **D3a-R47 hunk ids (persisted, compat-critical).** Guides and threads store them.
  1. `content` = for each line, `kind_letter + text` (`c`, `a` or `d`), joined with `\n`.
  2. `base` = `"h" + fnv1a(new_path + "\n" + content)`.
  3. If the file already has `base`, try `base-2`, `base-3`, … until one is unused.
  4. **`fnv1a`:**
     - Start with `h: u32 = 0x811c9dc5`.
     - For each **UTF-16 code unit** `u` of the string (`encode_utf16()`): `h ^= u; h = h.wrapping_mul(0x01000193)`.
     - Output: lowercase base-36 of `h`, left-padded with `0` to 7 chars.
  - The id uses content only, not line numbers, so a hunk keeps its id when edits above shift it.

### 6.5 Hunk helpers, split rows, tree, whole file

- **D3a-R50 hunk helpers.**
  - **`widest(lines)`:** the max over lines of `text` length, with each tab counted as 8 columns. Length counts `char`s; JS counts UTF-16 units, so the two differ only for astral chars.
  - **`columns_of(files)`:** `clamp(max widest over every hunk, 80, 120)`.
  - **`find_hunk(files, id)`:** the first file and hunk with that id.
  - **`line_stats(hunks)`:** `lines` = the total line count; `additions` and `deletions` count by kind.
  - **`tinted(l)`:** `kind != Ctx && spans.map_or(true, |s| s.is_empty()) && !reformatted`.
  - **`span_at(files, path, side, line, start_line = line)`:**
    1. `file` = the first file with `new_path == path || old_path == path`.
    2. For each hunk, find `start` = the index of the first line whose number on `side` (`old` for Old, `new` for New) equals `start_line`, and `end` = the same for `line`.
    3. If both are found and `start <= end`, return `{hunk: id, start, end, side}`.
    4. Otherwise `None`.
- **D3a-R51 `split_rows(hunk)`.**
  - Keep `dels` and `adds` buffers. `flush` emits `max(len)` rows `{left: dels[i], right: adds[i]}`, with `None` past either end, then clears both.
  - For each line:
    - **Ctx:** flush, then push `{left: line, right: line}`.
    - **Del:** if `adds` is non-empty, flush first (a removal after an addition starts a new run), then push to `dels`.
    - **Add:** push to `adds`.
  - Flush at the end.
- **D3a-R52 `file_tree(files)`.**
  - **Building:** for each file in input order:
    1. Split `display_path(file)` on `/`. `name` is the last segment.
    2. Walk from the root. In each dir, look for a child `Dir` whose `name == segment`, compared exactly and case-sensitively. Create it if absent, with `path` = `parent.path + "/" + segment`, or just `segment` at the root.
    3. Push `File{name, file}`.
  - **`finish(dir)`**, depth first:
    1. Finish the child dirs.
    2. Sum the `additions` and `deletions` of all children into the dir.
    3. Stable-sort the children: dirs first, then by `collate(a.name, b.name)`.
    4. If the dir is not the root (`path != ""`) and has exactly one child, which is a `Dir`, replace the dir with that child, renamed to `"<dir.name>/<child.name>"`. It keeps the child's `path`, children and counts.
  - Return the root's children.
  - **`collate`** = JS `a.localeCompare(b, undefined, {numeric: true})` in the en-US locale. Use ICU4X `icu_collator` (compiled data, locale `en`, numeric ordering on, all other options at their defaults). Do **not** hand-roll a natural sort: case, accents and punctuation must order as ICU does (golden T-TREE-4).
- **D3a-R53 `tree_order(files)`.** Depth-first walk of `file_tree`; returns the file indices in display order.
- **D3a-R54 `gaps_of(hunks, file)`.**
  1. **Fit check.** If any hunk line with `new == Some(n)` has `file.text[n-1] != line.text`, return `None`; the working tree changed since the diff was read. An out-of-range index counts as a mismatch.
  2. `first(start, count)` = `start` if `count > 0`, else `start + 1`. Git numbers an empty side by the line before it.
  3. `run(from, to, shift)`: the lines `file.text[from-1 .. to-1]`, empty if `to <= from`. Each becomes `{Ctx, text, old: from+i+shift, new: from+i, tokens: file.tokens[from-1+i]}`.
  4. Start with `old = 1`, `now = 1`. For each hunk:
     - `gap = run(now, first(new_start, new_lines), old - now)`
     - then `old = first(old_start, old_lines) + old_lines` and `now = first(new_start, new_lines) + new_lines`.
  5. `after = run(now, text.len() + 1, old - now)`.
- **D3a-R55 `get_whole_file(repo, rev, path)`** replaces the `getWholeFile` remote query.
  1. `root = repo_root(repo)`.
  2. `text = read_file_at(root, rev, path)`. `None` fails with NotFound `"<path> isn't there anymore"`.
  3. `lines = text.split('\n')`. If `text` ends with `\n`, drop the last element. So `""` gives `[""]`.
  4. `tokens = highlight_text(path, &lines)`.
  5. Return `WholeFile{text: lines, tokens}`.
  - Invalid path and invalid revision errors are bad-request errors, mapped by contracts. Old: `badRequestOnError` gave HTTP 400 with `errorMessage`.
  - `rev = ""` means the working tree.

### 6.6 Highlighting

- **D3a-R60 offsets and whitespace.**
  - **Offsets:** every offset this crate returns (`LineToken`, `token_ranges`, `DiffLine.spans`) is a **UTF-8 byte offset**, which fits Rune's `rich()` byte ranges. JS used UTF-16 indices; nothing stores these offsets on disk.
  - **Whitespace:** "whitespace" is always the **JS `\s` set**: `\t \n \v \f \r`, space, U+00A0, U+1680, U+2000–U+200A, U+2028, U+2029, U+202F, U+205F, U+3000 and U+FEFF. Define it once as `is_js_space(char)`. It is used for `trim`, `trim_start`, the `\s` regex classes and `check_rev`.
  - **Regexes:** build them with the explicit class `[\t\n\x0B\x0C\r \u{A0}\u{1680}\u{2000}-\u{200A}\u{2028}\u{2029}\u{202F}\u{205F}\u{3000}\u{FEFF}]`. Rust's `\s` adds U+0085 and drops U+FEFF.
- **D3a-R61 languages.**
  - **`from_name`:** the 16 `as_str` names, case-sensitive.
  - **`detect_language(path)`:**
    1. `name` = the text after the last `/`.
    2. Exact-filename map first: `.bashrc`→Bash, `.zshrc`→Bash, `.prettierrc`→Json.
    3. `dot` = the last index of `.`. If `dot <= 0`, return `None`; so `Makefile` and `.gitignore` give `None`.
    4. Look up `name[dot+1..]` lowercased in the extension map:

    | Language | Extensions |
    |---|---|
    | Bash | sh, bash, zsh |
    | Cpp | c, h, cc, cpp, cxx, hh, hpp, hxx |
    | Css | css, scss, pcss |
    | Go | go |
    | Html | html, htm |
    | Javascript | js, mjs, cjs |
    | Json | json, jsonc |
    | Markdown | md, markdown |
    | Python | py |
    | Rust | rs |
    | Sql | sql |
    | Svelte | svelte |
    | Toml | toml |
    | Tsx | jsx, tsx |
    | Typescript | ts, mts, cts |
    | Yaml | yml, yaml |

  - **`fence_language(name)`:** `from_name(name)`, else `detect_language("code." + name)`.
- **D3a-R62 `token_ranges(lang, text)`.**
  - Returns every token the twinkleplop port emits, as `(start, end, TokenType)`: in order, non-overlapping, and only for non-whitespace text. Whitespace between tokens is not a token.
  - Tokens inside comments and strings can contain spaces and newlines, e.g. `"/* a\nb "`.
  - Adjacent punctuation coalesces into one token: `((`, `)}`, `):`, `]}`, `);`.
  - The grammar for each language is built once, lazily, behind a `OnceLock`.
  - A failing tokeniser returns `Err`, and every caller treats `Err` like "no grammar".
- **D3a-R63 `highlight_lines(lines, lang, lead)`** is internal.
  - Empty `lines` gives `Some(vec![])`.
  - Otherwise tokenise `lead + lines.join("\n")`. Cut each token at every `\n` into per-line pieces, re-based to the line start, and drop empty pieces. Adjacent pieces of the same type stay separate. Drop the lead's line, which is the first line when `lead` is non-empty.
  - The result is one `Vec<LineToken>` per input line; `Err` gives `None`.
  - Multi-line tokens, such as block comments and template strings, colour every line they cover. This is why a block is highlighted in one go.
- **D3a-R64 `open_block(source, line)`.**
  1. `None` or `""` gives `""`.
  2. `before` = the first `line - 1` lines of `source` (split on `\n`). If `line == 0`, use **all** lines; this mirrors JS `split('\n', -1)` and is unreachable in practice.
  3. Scan `before` with the case-insensitive regex `<(/?)(?:script|style)(?-u:\b)[^>]*>`. The ASCII `\b` matches JS.
  4. The last match decides:
     - a closing tag gives `""`
     - an opening tag gives that tag with each run of whitespace collapsed to one space, plus `"\n"`.
- **D3a-R65 `highlight_file(file, sources)`.**
  1. Set `lang = detect_language(new_path)` and `file.language = lang.map(as_str)`.
  2. For each hunk:
     - `old_side` = lines with `kind != Add`; `new_side` = lines with `kind != Del`.
     - `old_lead = open_block(sources.old, old_start)` and `new_lead = open_block(sources.new, new_start)`.
     - If `lang` is set, run `highlight_lines` on both sides.
  3. **Del** lines take their tokens from the old side. **Ctx and Add** lines take theirs from the new side.
  4. With no grammar or on failure, `tokens = []` (plain).
  - Each side is tokenised separately, so the tokenizer only sees code that really existed.
- **D3a-R66 `highlight_files(root, from, to, files)`.** In runs of 16 files, concurrently:
  - **Non-embedding files:** if `lang` is not Svelte or Html, or the file is binary, call `highlight_file(file, None)`.
  - **Svelte and Html:** read both sides concurrently, then call `highlight_file(file, Some(Sources{old, new}))`:
    - `old` = `None` if Added, else `read_file_at(root, from or "HEAD", old_path)`
    - `new` = `None` if Deleted, else `read_file_at(root, to, new_path)`; `to = ""` is the working tree.
  - `read_file_at` errors count as `None`.
- **D3a-R67 `highlight_text(path, lines)`.** `highlight_lines(lines, detect_language(path)?, "")`, or one empty `Vec` per line when there is no grammar or it fails.
- **D3a-R68 `highlight_block(lang, text)`.**
  - `token_ranges(...).ok()`.
  - Consumers render it: D5 and D7 through `rune_kit::Markdown::highlight`.
  - D5 `codeTokens` = `fence_language(lang).and_then(|l| token_ranges(l, text).ok()).unwrap_or_default()`.
- **D3a-R69 limits.**
  - Highlighting has **no size cap**, the same as today. A 10.7k-line, 382 KB TS file tokenises in 33 ms in V8; the native port should be at least as fast.
  - Do **not** use `rune_kit::syntax`. It has a 32 KiB and 8192-run cap per block, a different token set, and no coalescing.
  - The other ceilings in this domain:
    - `MAX_UNTRACKED` 500
    - git stdout 256 MiB
    - `MAX_CANDIDATES` 25
    - `rev-list -n5000`
    - `list_commits` 200
    - `commits_in_range` 500
    - `recent_commits` 300
    - `--stat=100`
    - token LCS `MAX_CELLS` 2 500 000
  - Viewport virtualisation is D3b's.

#### The twinkleplop port (recommendation and its rules)

**Recommendation.** Port twinkleplop itself: its tokenizer VM, the grammar compiler, the reclassifier runtime and each language's reclassifiers. Feed it the grammars dumped from the npm packages as JSON. Reject the alternatives:

- **tree-sitter or syntect.** Different token boundaries (no punctuation coalescing; comment and string splits differ) and different token roles. They would change which pieces the token LCS compares, so spans and "formatting only" verdicts would drift from the old app. Every grammar would also need a role-mapping layer.
- **rune_kit::syntax.** Same problem, plus the 32 KiB cap.

What the port involves:

- **Grammar data.** `raw_grammar` is exported by every language package, and it is plain JSON-serialisable data with no functions. Sizes are 2–28 KB per language and 93 states at most (toml). It is a state machine of rules:
  - `match` (string or string list) and `range` (char ranges)
  - `keyword` (with `boundary`)
  - `match_within {start, end}`
  - `any`
  - `on` (consume without a token)
  - `fallback`
  - the actions `enter` (push), `leave` (pop), `goto` (replace) and `exit`
  - `mode: "probe"` states with a `fallback` state
- **Core runtime.** Core 0.2.1 is about 4.9k lines of JS (`dist/twinkleplop.debug.js`):
  - tokenizer VM: about 460 lines (`function i`, lines 4–464)
  - compiler and verify: about 245 lines (`verify-DBxR1CjA.js`)
  - the rest is the reclassifier machinery:
    - `tag`, `rewrite_types` (a pattern bytecode over `type`, `seq`, `any_of`, `optional`, `not`, `capture`, `repeat`, `balanced_parens`, `params`, `type_span`, precedence-merged claims)
    - `frame_track`, `make_token_view`, `as_claim_producer`
    - the `promote_*` helpers: `function_calls`, `upper_snake_case`, `pascal_case`, `text_set`
    - `merge_adjacent`, `compound_compose`, `matched_bracket`
    - `embed_grammars` and `embed_interleaved`
  - Skip `to_html` and the introspector.
- **Embedding.** html and svelte retokenise their `raw_script`, `raw_style` and `raw_svelte_expression` tokens with javascript and css. markdown fences stay `raw_code_block` and are **not** retokenised (generated).

Port rules:

1. **Grammar assets.** `tools/dump-twinkleplop.mjs`, run with Node ≥ 22.6 from a guided-diff checkout, imports each `@twinkleplop/<lang>/dist/index.js` and `src/lib/server/cpp.ts`. It writes `JSON.stringify(raw_grammar)` to `crates/sloppy-diff/assets/twinkleplop/<lang>.json`, and these are embedded with `include_str!`. Regenerate the assets only from the pinned versions: core 0.2.1, languages 0.1.4.
2. **Code units.** The VM works on **UTF-16 code units** (`text.encode_utf16()`), because the JS reads `charCodeAt` and `NON_ASCII` ranges. Token offsets are converted to UTF-8 byte offsets at the API boundary. That gives identical boundaries for every input, astral chars included.
3. **Reclassifiers** are ported per language from the upstream TS source (github.com/pngwn/twinkleplop, MIT, `lib/core` and `languages/<lang>`, at tags matching core 0.2.1 / languages 0.1.4; UNVERIFIED that the tags exist). The minified `dist` is the fallback reference. Pipeline order and claim precedence must match `create_language(compile(grammar), reclassifiers)`.
4. **cpp** (from `cpp.ts`) is grammar data plus two reclassifiers:
   - `tag(promote_function_calls('identifier','function'), ['function'])`
   - `tag(promote_by_upper_snake_case('identifier','constant'), ['constant'])`

   Its grammar facts, for review:
   - Keywords: C++20 plus C11/C23.
   - The alternative operators (`and`, `bitor`, …) are `operator`. `defined` and `__has_include` are `directive`.
   - The type list includes `size_t` and `uint64_t`.
   - Operators are matched longest first.
   - `#` starts a directive. `include`, `include_next` and `import` take `<…>` or `"…"` as `string`.
   - Raw strings `R"(…)"` and `R"d(…)d"`. A delimited one ends at the first `)<delim>"`, even when the delimiter differs; this is a known ponytail ceiling.
   - pp-numbers with `'` separators and exponents. A number is always one token.
   - Line comments continue across `\`-newline.
5. **Conformance corpus.** `tools/twinkleplop-corpus.mjs` runs in the old repo. For each language, the inputs are:
   - every file of that language under `guided-diff/src`, plus at least 5 hand-picked snippets per language (strings, comments, templates, embedded blocks, unterminated constructs)
   - every row of the cpp table (§9.5)

   It writes `crates/sloppy-diff/tests/corpus/<lang>.json` = `[{input, lexed, final}]`, with **UTF-8 byte offsets**:
   - `lexed` = core `tokenize(input, grammar)`, the compiled grammar with no reclassifiers
   - `final` = the package's `tokenize()(input)`, as `tokenRanges` returns it

   Rust tests assert exact equality: lexer WPs against `lexed`, reclassifier WPs against `final`.
6. **Stopgap.** Until a language's reclassifiers land, `token_ranges` returns the lexer-only stream for it. Boundaries and string/comment types are already right in that stream, so the token diff works; only roles like function, parameter and constant are missing. If the native port slips, the documented stopgap is to run the same JS bundle under `rquickjs`, behind the same API. That would be about 30× slower than V8.

### 6.7 Token annotation (`annotate_changes`, port of changes.ts)

The constants:

- `MAX_CELLS = 2_500_000`
- `WORD = [\p{L}\p{N}_$]+|[^S\p{L}\p{N}_$]` and `WORD_OR_SPACE = [\p{L}\p{N}_$]+|S+|[^S\p{L}\p{N}_$]`, where `S` is the JS-space class (R60)
- `INDENT_SENSITIVE = {python, yaml, markdown}`
- `VERBATIM = {string, template, regex}`
- `WHITESPACE_MATTERS = {bash, markdown, python, yaml}`

Requirements:

- **D3a-R70 `annotate_changes(files, mode)`.**
  - In `Lines` mode, return `{mode, formatting_only: 0}` and touch nothing; `changes` stays `None`.
  - In `Tokens` mode, the targets are files with `!binary && !hunks.is_empty() && !is_generated(f)`. For each target:
    1. Set `lang = detect_language(new_path)`.
    2. For every hunk, for every block (R71) that has both dels and adds, run `compare` (R72).
    3. `fo = only_whitespace(file, lang)` (R77). If true, `settle(line, [])` every changed line of the file.
    4. Set `file.changes = Some({formatting_only: fo})`, and count it in the summary.
  - Returns `{mode, formatting_only: count}`.
- **D3a-R71 blocks.** These are maximal runs of consecutive non-Ctx lines in a hunk. Each run is split into `dels` and `adds`, each in order.
- **D3a-R72 `compare(dels, adds, lang)`.**
  1. `indent` = `lang ∈ INDENT_SENSITIVE`.
  2. `a = pieces(dels, lang, indent)` and `b = pieces(adds, …)`.
  3. `(ma, mb) = lcs_match(a.texts, b.texts)`.
  4. `la = line_of(dels, a)` and `lb = line_of(adds, b)`.
  5. `full_a = complete(dels.len(), la, ma)` and `full_b` likewise.
  6. `assign(dels, a, la, ma, lb, full_b)`, then `assign(adds, b, lb, mb, la, full_a)`.
- **D3a-R73 `pieces(lines, lang, indent)`.**
  1. `text` = the line texts joined with `\n`.
  2. `ranges = token_ranges(lang, text)` when `lang` is set; `Err` or no `lang` gives `[]`.
  3. Walk the ranges with `pos = 0`. For each range:
     - If `start < pos`, skip it.
     - `words(pos, start, WORD)`.
     - If the token text contains whitespace, `words(start, end, WORD_OR_SPACE if its type ∈ VERBATIM else WORD)`.
     - Else, if the token is non-empty, push the whole token as one piece.
     - Set `pos = end`.
  4. Then `words(pos, len, WORD)`.
  - `words(s, e, re)` pushes one piece `{start, end, text}` per regex match in `text[s..e]`, with offsets in the joined text.
  - **If `indent`**, for each line push a piece:
    - `start` = the line offset, `end` = `start + width`, where `width` = the line's length minus its `trim_start` length
    - `text` = `"\0" + the indentation`
    - Every line gets one, even with zero width. Then stable-sort all pieces by `(start, end)`.
- **D3a-R74 `lcs_match(a, b)`** gives partner arrays `ma` and `mb`, initialised to -1.
  1. Pair the common prefix while `a[s] == b[s]`.
  2. Pair the common suffix from both ends while it stays above `s`.
  3. `n` and `m` are the middle lengths. If `n == 0 || m == 0 || n*m > MAX_CELLS`, stop. This is what keeps lockfiles fast.
  4. **DP table:** `dp[i][j]` for `i` in `n-1..=0` and `j` in `m-1..=0`. `dp[i][j]` = `dp[i+1][j+1] + 1` if `a[s+i] == b[s+j]`, else `max(dp[i+1][j], dp[i][j+1])`. Use one `u32` vec of `(n+1)*(m+1)`.
  5. **Walk** from `i = j = 0`:
     - If equal, pair and advance both.
     - Else, if `dp[i+1][j] >= dp[i][j+1]`, then `i++`. **Ties advance `a`.**
     - Else `j++`.
- **D3a-R75 `line_of` and `complete`.**
  - `line_of` gives each piece its line index. Walk the pieces in order, advancing the line while `start >= next_line_start`. A piece starting exactly at a line start belongs to that line.
  - `complete[l]` = every piece on line `l` has a partner. A line with no pieces is complete.
- **D3a-R76 `assign(lines, pieces, line, partner, other_line, other_full)`.**
  1. **Counts.** For each line, keep an **insertion-ordered** map from other-line to the number of its matched pieces that sit on that other line.
  2. **`main[l]`:**
     - `None` if the line maps to fewer than 2 other lines, or if all of those other lines are complete; that is a re-wrap.
     - Otherwise, the other line with the highest count. The first maximum in insertion order wins ties.
  3. **Spans.** For each piece, add `[start - line_start, end - line_start]` to its line's spans if either:
     - it has no partner, or
     - `main[l]` is set and the partner's line is not `main[l]`.
     This is "stitched from several lines": only the main counterpart counts.
     The end is cut at the line's end: a space run inside a multi-line string piece crosses the line break (JS `slice` clamped it).
  4. Run `settle(line, spans)` on every line.
- **D3a-R77 `only_whitespace(file, lang)`.**
  - `false` if there is no `lang` or `lang ∈ WHITESPACE_MATTERS`.
  - Otherwise, **every** hunk must pass:
    - `before` = lines with `kind != Add`, and `after` = lines with `kind != Del`. Context counts.
    - If either is empty, return `false`.
    - The `pieces(before, lang, false)` texts must equal the `pieces(after, lang, false)` texts, with the same length and element-wise.
- **D3a-R78 `settle(line, spans)`.**
  1. Set `line.spans = None`.
  2. If `text.trim()` is empty, return. `reformatted` is untouched.
  3. Stable-sort the spans by start. Merge each span into the previous one when the text between `last.end` and `start` trims to empty: `last.end = max(last.end, end)`. Overlaps merge too.
  4. If the merged list is empty, set `reformatted = true`.
  5. Else, if the count of non-whitespace chars covered by the merged spans is less than the count in the whole text, set `line.spans = merged`.
  6. Otherwise leave `spans = None`: the whole line is new, and the row colour already says so.
  - Zero-width spans survive, e.g. `[0,0]` from an unindented python line's indent piece (golden T-ANN-15).

## 7. UI

None. D3a has no UI. D3b renders `DiffLine.tokens` (style = `visual::t().token(ty)`, D2 §6.6) and draws `spans` as the "novel" overlay. The overlay uses exact byte ranges and splits tokens at its edges, which matches the old `<span class="tok novel">` overlay (generated: `// the <novel>slow</novel> brown fox`).

## 8. Persistence

Nothing is written to disk. Compatibility constraints:

- **Hunk ids (R47).** Guide sections and thread anchors stored by the old app reference them, so the algorithm must be bit-identical.
- **File ids.** `file-N` follows tree order (R46, R52), so the collation must match ICU.

## 9. Golden tests

### 9.1 Test support (spec of `testing/fixture.ts` and the test graph)

**`sloppy_git::testing`** (feature `testing`):

- **`ISOLATED`** = env `GIT_CONFIG_GLOBAL=/dev/null`, `GIT_CONFIG_NOSYSTEM=1`.
- **`TestRepo::new(prefix)`.** A temp dir from `tempfile`, `canonicalize`d. This is the `realpath` step: on macOS `/var` becomes `/private/var`, which `repo_root` returns. It is removed on `Drop`. Methods:
  - `git(&[..]) -> String`: runs `git -c user.name=t -c user.email=t@t <args>` in the root with `ISOLATED`, and returns trimmed stdout. Panics on failure.
  - `at(seconds, &[..])`: same, plus `GIT_COMMITTER_DATE="@<seconds> +0000"`. Reflogs record this time.
  - `commit(msg)`: `commit -q --allow-empty -m <msg>`.
  - `async sha(rev)`: `resolve_commit(root, rev)`.
  - `TestRepo::graph()`: builds the graph below with `init -q -b main`.
- **`Fixture::create()`** (= `createFixture`). A temp dir with prefix `sloppy-diff-smoke-`, canonicalised. Git calls use `-c user.name=smoke -c user.email=smoke@test -c commit.gpgsign=false` plus `ISOLATED`. Steps:
  1. `init -q -b main`.
  2. Write `BEFORE` and run `add -A` and `commit -q -m before`.
  3. `checkout -q -b change`.
  4. Write `AFTER` and run `add -A` and `commit -q -m after`.
  - If setup fails, it deletes the dir and re-panics.
  - Methods: `root`, `write(path, content)` (creates parent dirs), and `commit(msg)` (`add -A`, then `commit -q -m`). Cleanup happens on `Drop`.
  - It is used by the D1, D4, D5 and D6 tests too.
- **`BEFORE` / `AFTER`** are verbatim assets, below.

**`sloppy_diff::testing`** (feature `testing`):

- **`async run(&Fixture, mode, to = "change") -> RunResult`.**
  1. `parse_diff(read_diff(root, "main", to))`
  2. `annotate_changes(mode)`
  3. `highlight_files(root, "main", to)`
- **`RunResult`:**
  - `files`, `summary`
  - `file(path)`: by `new_path`; panics with `<path> is not in the diff`
  - `line(path, kind, text)`: the first line of that kind whose text contains `text`; panics with `no <kind> line containing "<text>" in <path>`
- **`novel(line) -> Vec<String>`:** the text of each span.

Test graph (git.test.ts `graph()`), built in this order:

```
m1(tag m1) ; branch feature: f1(tag f1) f2 ; branch stacked off f1: k1 ; branch done off main: d1 ;
main: m2(tag m2) ; branch sibling off m2: s1 ; main: merge --no-ff -m "merge done" done ; m3

main ── m1 ── m2 ── merge(done) ── m3
         │  └─ sibling ─ s1    │
         ├─ feature ─ f1 ── f2 │
         │           └─ stacked ─ k1
         └─ done ─ d1 ─────────┘
```

### 9.2 Git (port of git.test.ts; each test builds a fresh `graph()` unless it says "shared")

| ID | Setup | Call | Expected |
|---|---|---|---|
| T-GIT-1 | shared graph | `branch_base(feature, "main")` | `{name:"main", merge_base: sha(m1), merged:false}` |
| T-GIT-2 | shared | `branch_base(stacked, "main")` | `{feature, sha(f1), false}` |
| T-GIT-3 | shared | `branch_base(feature,"main").name`; `branch_base(sibling,"main")` | `"main"`; `{main, sha(m2), false}` |
| T-GIT-4 | shared | `branch_base(done,"main")` | `{main, sha(m1), merged:true}` |
| T-GIT-5 | shared + `branch fresh main`, `branch old m2` | `branch_base(fresh)`; `branch_base(old).merge_base` | `{main, sha(main^), false}`; `sha(m1)` |
| T-GIT-6 | shared | `branch_base(main,"main")` | `None` |
| T-GIT-7 | `update-ref refs/remotes/origin/main main` | `describe_branch(main, "origin/main")` | Err NoUnpushedCommits, message `main is the default branch and has nothing unpushed, pick a range instead` |
| T-GIT-8 | `update-ref refs/remotes/origin/main m2` | `describe_branch(main,"origin/main")` | `name main, base "origin/main", merge_base sha(m2), tip sha(main)`, commit subjects contain `m3` |
| T-GIT-9 | `checkout -q --orphan unrelated`; commit u1 | `describe_branch(unrelated,"main")` | Err, not NoUnpushedCommits, message `Couldn't tell which branch unrelated was taken from, pick a range instead` |
| T-GIT-10 | `branch root-only m1` | `resolve_start("root-only^")`; `resolve_commit(root-only)`; `commits_in_range(start, stop)` subjects | `== empty_tree()`; `!= sha(HEAD)`; `["m1"]` |
| T-GIT-11 | `checkout -q -b combined f1`; `merge -q --no-ff -m "merge sibling" sibling` | `branch_base(combined,"main")` | `{feature, sha(f1), false}` |
| T-GIT-12 | `checkout -b catchup m2`; c1; checkout main; m4; checkout catchup; `merge --no-ff -m "merge main" main`; c2 | `branch_base(catchup,"main")` | `{main, sha(main), false}` |
| T-GIT-13 | remotes graph: `update-ref refs/remotes/origin/main m2`, `refs/remotes/origin/feature f1` | `branch_base(feature,"origin/main").name` | `"main"` |
| T-GIT-14 | remotes graph | `branch_base(main,"origin/main")` | `{origin/main, sha(m2), false}` |
| T-GIT-15 | `at(1, update-ref refs/remotes/origin/sibling sibling)`; `at(2, branch next origin/sibling)`; `branch -D sibling`; `at(3, checkout -q -b sibling origin/sibling)`; commit s2 | `branch_base(sibling,"main")` | `{main, sha(m2), false}` |
| T-GIT-16 | `at(1, update-ref …/origin/sibling sibling)`; `at(2, checkout -q -b next origin/sibling)`; n1; `at(3, update-ref refs/remotes/origin/next next)`; checkout sibling; `branch -D next`; s2 | `branch_base(sibling,"main")` | `{main, sha(m2), false}` |
| T-GIT-17 | `checkout -b theirs main`; t1; `at(1, update-ref refs/remotes/origin/theirs theirs)`; checkout main; `branch -D theirs`; `at(2, checkout -q -b mine origin/theirs)`; y1 | `branch_base(mine,"main")` | `{origin/theirs, sha(origin/theirs), false}` |
| T-GIT-18 | remotes graph | `branch_base(stacked,"origin/main").name` | `"feature"` |
| T-GIT-19 | remotes graph | `nearest_branch(f1,"main",["feature"])`; `(…,["stacked"])` | `"feature"`; `"stacked"` |
| T-GIT-20 | remotes graph | `nearest_branch(m1,"origin/main",[])` | `"main"` |
| T-GIT-21 | graph; `before = rev-parse feature`; `rebase -q main feature` | `former_tips(feature)` | `[0] == rev-parse feature`, contains `before` |
| T-GIT-22 | shared graph | `nearest_branch(m1,"main")`, `(m2,"main")` | `"main"`, `"main"` |
| T-GIT-23 | shared | `nearest_branch(feature)`, `(stacked)`, `(done)` (default "main") | `"feature"`, `"stacked"`, `"done"` |
| T-GIT-24 | shared | `nearest_branch(f1,"main",["stacked"])` | `"stacked"` |
| T-GIT-25 | root = canonical tmpdir | `read_file_at(root,"","../etc/passwd")`; `(root,"","/etc/passwd")`; `(root,"--output=x","a")` | Err `Invalid path…`; Err `Invalid path…`; Err `Invalid revision…` |

Extra unit goldens:

- **T-GIT-26 `error_message`:** stderr `"fatal: bad revision 'x'\n"` gives `bad revision 'x'`. Empty stderr falls back to the error message.
- **T-GIT-27 `check_rev`:**
  - `""`, `-x`, `a b`, `a\tb` are rejected with `Invalid revision: <rev>`.
  - `HEAD~3`, `a..b`, `main^{commit}` are accepted.
- **T-GIT-28 `is_default_branch`:**
  - `("main","main")` → true
  - `("main","origin/main")` → true
  - `("origin/main","main")` → false
  - `("main",None)` → false
- **T-GIT-29 `read_diff` on a working tree.** Starting from `Fixture` on `change`, write `x.txt` = `hi\n` (untracked). `read_diff(root,"","")` ends with:
  ```
  diff --git a/x.txt b/x.txt
  new file mode 100644
  index 0000000..45b983b
  --- /dev/null
  +++ b/x.txt
  @@ -0,0 +1 @@
  +hi
  ```

### 9.3 Parser (parse.test.ts plus generated extras)

| ID | Input patch | Expected |
|---|---|---|
| T-PARSE-1 | `diff --git a/old.ts b/new.ts\nsimilarity index 100%\nrename from old.ts\nrename to new.ts\n` | status renamed, old `old.ts`, new `new.ts` |
| T-PARSE-2 | `diff --git a/dir b/img.bin b/dir b/img.bin\nindex 1..2 100644\nBinary files a/dir b/img.bin and b/dir b/img.bin differ\n` | binary, old = new = `dir b/img.bin` |
| T-PARSE-3 | `diff --git "a/quo\"te.bin" "b/quo\"te.bin"\nBinary files differ\ndiff --git "a/caf\303\251.txt" "b/caf\303\251.txt"\nold mode 100644\nnew mode 100755\n` | after tree order `[café.txt, quo"te.bin]`; new paths `café.txt` and `quo"te.bin` |
| T-PARSE-4 | `diff --git a/gone.ts b/gone.ts\ndeleted file mode 100644\n--- a/gone.ts\n+++ /dev/null\n@@ -1 +0,0 @@\n-bye\ndiff --git a/empty.txt b/empty.txt\nnew file mode 100644\n` | order `[empty.txt, gone.ts]`; gone: deleted, old = new `gone.ts`, deletions 1; empty: added, hunks `[]` |
| T-PARSE-5 | binary headers for `src/app.ts, src/lib/b.ts, README.md, src/lib/a.ts` | `[(file-0,src/lib/a.ts),(file-1,src/lib/b.ts),(file-2,src/app.ts),(file-3,README.md)]` |
| T-PARSE-6 | `…@@ -1,2 +1 @@\n--- a/not-a-header\n kept\n` | lines `[(del,"-- a/not-a-header"),(ctx,"kept")]` |
| T-PARSE-7 | `…@@ -1 +1 @@\n-a\n\ No newline at end of file\n+b\n` | `[(del, no_newline true),(add, false)]` |
| T-PARSE-8 | path `f`, hunks `@@ -S,1 +S,1 @@ -x +y` at S=1 and S+10=11, versus S=40 and 50 | ids equal across both; `[1] == [0] + "-2"`; (generated) ids = `["h17ge0pr","h17ge0pr-2"]` |
| T-PARSE-9 (gen) | `f.ts`, `@@ -1,4 +1,5 @@\n a\n-b\n+B\n c\n+x\n d\n` | hunk id `h0e3coh5` |
| T-PARSE-10 (gen) | `café.ts`, `@@ -1 +1 @@\n-é😀\n+e\n` | hunk id `h1mblf6z` (proves UTF-16 hashing) |
| T-PARSE-11 (gen) | `@@ -1,3 +1,3 @@\n a\n\n-b\n+c\n` (empty ctx line without space) | ctx a(1,1), ctx ""(2,2), del b(3,-), add c(-,3); id `h1yaytx4` |
| T-PARSE-12 (gen) | rename with content: `rename from a.ts`/`rename to b.ts`, `--- a/a.ts`, `+++ b/b.ts`, `@@ -1 +1 @@ -x +y` | renamed a.ts→b.ts, +1 -1, id `h1byb5tu` |
| T-PARSE-13 (gen) | `diff --git a/run.sh b/run.sh\nold mode 100644\nnew mode 100755\n` | modified, no hunks |
| T-PARSE-14 (gen) | untracked `new file.txt` (R13 sample, `+++ b/new file.txt\t`) | added, path `new file.txt`, hunk `-0,0 +1,1`, id `h1lsc512` |
| T-PARSE-15 (gen) | `diff --git "a/café/q\"t.txt" "b/café/q\"t.txt"` … `+++ "b/café/q\"t.txt"` `@@ -0,0 +1 @@ +x` | added, `café/q"t.txt`, id `h00zbetz` |
| T-PARSE-16 (gen) | `diff --git a/plain.txt "b/t\tab.txt"\nrename from plain.txt\nrename to "t\tab.txt"\n` | renamed `plain.txt` → `t<TAB>ab.txt` |
| T-PARSE-17 (gen) | `GIT binary patch` block | binary, modified, no hunks |
| T-PARSE-18 (gen) | `warning: x\n@@ -1 +1 @@\n-a\n+b\n` then a real file `g` | one file `g` with one hunk (id `h00gdh9g`) |
| T-PARSE-19 (gen) | `@@ bogus @@` | file, no hunks, +0 -0 |
| T-PARSE-20 (gen) | `-a\n\ No…\n+b\n\ No…` | both lines no_newline true |
| T-PARSE-21 (gen) | `diff --git a/x b/y b/z\nrename from x b/y\nrename to z\n` | `x b/y` → `z` |
| T-PARSE-22 (gen) | `copy from a`/`copy to b` | copied a→b |
| T-PARSE-23 (gen) | `@@ -3 +3 @@ -c +C` then `@@ -8,0 +9 @@ +i` (path `w`) | ids `h046g5gx`, `h03trafm`; second hunk old 8/0 new 9/1 |
| T-PARSE-24 (gen) | hunk `@@ -1,3 +1,3 @@` holding only ` a`,`-b`,`+c`, followed by `diff --git a/t b/t` | first hunk ends at the next `diff --git` (that's not a ` `/`+`/`-`/empty line), lines ctx a, del b, add c; file t parsed normally |
| T-PARSE-25 (**deviation**, Q1) | `diff --git a/f.c b/f.c\n--- a/f.c\n+++ b/f.c\n@@ -10,2 +10,2 @@ int main(void)\r\n a\r\n-b\r\n+c\r\n` (CRLF file) | one hunk: header `@@ -10,2 +10,2 @@ int main(void)`, section `int main(void)`, old 10/2, new 10/2; lines ctx `"a\r"` (10,10), del `"b\r"` (11,-), add `"c\r"` (-,11); +1 -1; id `h182120x` (fnv over content with the `\r`s). The old app produced no hunk here |

### 9.4 Hunks, split, tree, whole

| ID | Input | Expected |
|---|---|---|
| T-HUNK-1 | files = `f.ts @@ -1,4 +1,5 @@\n a\n-b\n+B\n c\n+x\n d\n`; `span_at(f.ts, new, 2)` | `{hunk:id, start:2, end:2, side:new}` |
| T-HUNK-2 | `span_at(f.ts, old, 2)` | `{start:1, end:1, side:old}` |
| T-HUNK-3 | `span_at(f.ts, new, 4, start 2)` | `{start:2, end:4}` |
| T-HUNK-4 | `(f.ts,new,9)`; `(g.ts,new,2)`; `(f.ts,new,2,start 4)` | all `None` |
| T-HUNK-5 | `columns_of` of one `+` line `"\t"*11 + "x"` | 89 |
| T-HUNK-6 | `columns_of(files)` (T-HUNK-1); one line of `"x"*300` | 80; 120 |
| T-HUNK-7 | `tinted`: ctx → false; add with spans `None` → true; add with `[[0,0]]` → false; reformatted add → false | as stated |
| T-SPLIT-1 | `@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n` | `a\|a`, `b\|B`, `c\|c` |
| T-SPLIT-2 | `@@ -1,3 +1,2 @@\n-x\n-y\n-z\n+X\n a\n` | `x\|X`, `y\|_`, `z\|_`, `a\|a` |
| T-SPLIT-3 | `@@ -1,1 +1,3 @@\n+new\n+lines\n a\n` | `_\|new`, `_\|lines`, `a\|a` |
| T-SPLIT-4 | `@@ -1,2 +1,2 @@\n-a\n b\n+c\n` | `a\|_`, `b\|b`, `_\|c` |
| T-TREE-1 | README.md(+1), src/lib/components/FileList.svelte(+3-1), …/FileDiff.svelte(+2), src/lib/diff/tree.ts(+5), src/app.html(+1-2) | outline: `src/ +11 -3`, `  lib/ +10 -1`, `    components/ +5 -1`, `      FileDiff.svelte`, `      FileList.svelte`, `    diff/ +5 -0`, `      tree.ts`, `  app.html`, `README.md` |
| T-TREE-2 | a/b/c/one.ts, a/b/c/two.ts | `a/b/c/ +2 -0`, `  one.ts`, `  two.ts` |
| T-TREE-3 | v10.ts, v2.ts, old/gone.ts (deleted, new_path `/dev/null`, -4) | `old/ +0 -4`, `  gone.ts`, `v2.ts`, `v10.ts` |
| T-TREE-4 | order of src/app.html, README.md, src/lib/diff/tree.ts, old/gone.ts (deleted), …/FileList.svelte, …/FileDiff.svelte | `old/gone.ts, src/lib/components/FileDiff.svelte, src/lib/components/FileList.svelte, src/lib/diff/tree.ts, src/app.html, README.md` |
| T-TREE-5 (gen, ICU) | tree_order of `B.ts a.ts _x.ts c.ts v10.ts v2.ts é.ts e.ts a/b.ts A/c.ts x/y/z.ts x/w.ts` | `a/b.ts, A/c.ts, x/y/z.ts, x/w.ts, _x.ts, a.ts, B.ts, c.ts, e.ts, é.ts, v2.ts, v10.ts` |
| T-TREE-6 (gen) | a/b/c/one.ts, a/b/d.ts, a/e/f/g.ts, z.ts | `a/ (a) +3`, `  b/ (a/b) +2`, `    c/ (a/b/c) +1`, `      one.ts`, `    d.ts`, `  e/f/ (path a/e/f) +1`, `    g.ts`, `z.ts` |
| T-TREE-7 (gen, ICU) | plain collation sort of `B.ts a.ts _x.ts c.ts v10.ts v2.ts Z z é.ts e.ts f.ts a-b a_b ab a.b 10 9 x01 x1` | `_x.ts 9 10 a_b a-b a.b a.ts ab B.ts c.ts e.ts é.ts f.ts v2.ts v10.ts x01 x1 z Z` |
| T-WHOLE-1 | diff `@@ -3 +3 @@\n-c\n+C\n@@ -8,0 +9 @@\n+i\n`, file `a b C d e f g h i` | before `[[1:1:a,2:2:b],[4:4:d,5:5:e,6:6:f,7:7:g,8:8:h]]`, after `[]` |
| T-WHOLE-2 | `@@ -0,0 +1,2 @@\n+x\n+y\n`, file `x y a b` | after `[1:3:a, 2:4:b]` (old:new:text) |
| T-WHOLE-3 | T-WHOLE-1's diff, file `a b c` | `None` |
| T-WHOLE-4 | `get_whole_file` of `"a\nb\n"` / `"a\nb"` / `""` | text `[a,b]` / `[a,b]` / `[""]`; missing file: Err `x.ts isn't there anymore` |

### 9.5 Highlight (highlight.test.ts and cpp.test.ts)

Source S = `<script lang="ts">\n\tlet a = 1;\n\tlet b = 2;\n</script>\n\n<p>{a}</p>`.

| ID | Call | Expected |
|---|---|---|
| T-HL-1 | `open_block(S,1)`, `(S,3)`, `(S,5)`, `(None,3)` | `""`, `"<script lang=\"ts\">\n"`, `""`, `""` |
| T-HL-2 | `A.svelte`, `@@ -3,1 +3,1 @@\n-\tlet b = 3;\n+\tlet b = 2;\n`, sources old = S with `= 2`→`= 3`, new = S | every line has a token `let` of type keyword |
| T-HL-3 | `highlight_text("a.ts", ["/* a","b */","let c = 1;"])` | 3 rows; row 0 = `[(0,4,comment)]`; row 1 = `[(0,2,comment),(2,4,comment)]` (the cut pieces of `"/* a\nb "` and `"*/"`, not merged; the old html merged them into `<span class="tok comment">b */</span>`); row 2 = `let`keyword `c`identifier `=`operator `1`number `;`punctuation |
| T-HL-4 | `highlight_text("notes.txt", ["<b>"])` | `[[]]` (plain) |
| T-HL-5 | `fence_language`: `typescript, ts, TS, Typescript, sh, jsx, js, cpp, c++, diff, ""` | `Typescript, Typescript, Typescript, None, Bash, Tsx, Javascript, Cpp, None, None, None` |
| T-HL-6 | `detect_language`: `a/.bashrc, .gitignore, Makefile, X.HPP, x.jsonc, .prettierrc` | `Bash, None, None, Cpp, Json, Json` |

Generated token goldens (`token_ranges`, shown as text:type). These are also the first corpus rows:

- **typescript** `export const formatPrice = (n: number) => \`$${n.toFixed(2)}\`;`:
  `export:keyword const:keyword formatPrice:function =:operator (:punctuation n:parameter ::punctuation number:type ):punctuation =>:operator` + `` `$:template ``, then `${:punctuation n:identifier .:punctuation toFixed:function (:punctuation 2:number )}:punctuation`, then `` `:template ``, then `;:punctuation`.
- **typescript** `\treturn items.reduce((total, item) => total + item.price * item.qty, 0);`:
  `return:keyword items:identifier .:punctuation reduce:function ((:punctuation total:parameter ,:punctuation item:parameter ):punctuation =>:operator total:identifier +:operator item:identifier .:punctuation price:identifier *:operator item:identifier .:punctuation qty:identifier ,:punctuation 0:number );:punctuation`
- **typescript** `const s = "a  b";`: `const:keyword s:constant =:operator "a  b":string ;:punctuation`
- **typescript** `/* a\nb */ x`: `[0,7 comment "/* a\nb "] [7,9 comment "*/"] [10,11 identifier]`
- **svelte** `<div class="relative my-2 {div_css}">\n    <label class="whitespace-nowrap">{label}</label>`:
  `<:punctuation div:tag_name class:attr_name =:operator "relative my-2 :string {:expression div_css:identifier }:expression ":string >:punctuation <:punctuation label:tag_name class:attr_name =:operator "whitespace-nowrap":string >:punctuation {:expression label:identifier }:expression </:punctuation label:tag_name >:punctuation`
- **bash** `rm -rf "$DIR"/cache`: `rm:identifier -:operator rf:identifier ":string $DIR:variable ":string /:operator cache:identifier`
- **python** `def f(a, b=1):\n    return a  # hi`: `def:keyword f:function (:punctuation a:parameter ,:punctuation b:parameter =:operator 1:number )::punctuation return:keyword a:identifier # hi:comment`
- **rust** `fn main() { let x: u32 = foo(1); }`: `fn:keyword main:function ():punctuation {:punctuation let:keyword x:identifier ::punctuation u32:class_name =:operator foo:function (:punctuation 1:number );:punctuation }:punctuation`
- **json** `{"a": 1, "b": [true, null]}`: `{ "a":string : 1:number , "b":string : [ true:boolean , null:keyword ]}:punctuation`, where unlabelled tokens are punctuation
- **markdown** `# Title\n\nSome *em* text\n\`\`\`ts\nlet a = 1;\n\`\`\``:
  `#:heading_marker " Title":heading *:italic em:italic *:italic` + `` ```:code_fence ts:code_language "\nlet a = 1;\n":raw_code_block ```:code_fence ``
- **html** `<script>let a = 1;</script><style>a { color: red; }</style>`:
  `<:punctuation script:tag_name >:punctuation let:keyword a:identifier =:operator 1:number ;:punctuation </:punctuation script:tag_name ><:punctuation style:tag_name >:punctuation a:selector {:punctuation color:property ::punctuation red:identifier ;:punctuation }:punctuation </:punctuation style:tag_name >:punctuation`

**T-CPP-1.** `verify(cpp grammar)` gives `[]`. Port `verify`: no unused states and no transition to an undefined state.

**T-CPP-2.** For each row `(src, piece, type)`: take the tokens overlapping the first occurrence of `piece`. There must be at least one, all must have type `type`, and a `number` must be exactly 1 token.

```
#include <vector>|#include|directive        #include <vector>|<vector>|string
#include "a/b.h"|"a/b.h"|string             #  include <map>  // std::map|<map>|string
#includes x|#includes|directive             #  pragma once|#  pragma|directive
#define MAX(a, b) ((a) > (b))|MAX|constant  #define ID(x) x \⏎  + 1|1|number
#if defined(FOO) && !BAR|defined|directive
int a; // trailing "quote⏎int b;|// trailing "quote|comment     int a; // trailing "quote⏎int b;|b|identifier
// spliced \⏎int b;⏎int c;|int b;|comment     // spliced \⏎int b;⏎int after;|after|identifier
/* a⏎ * b */ int x;|/* a⏎ * b */|comment    /* a */ int x;|int|type
auto s = "a\"b";|"a|string                  auto s = "a\"b";|\"|string_escape
auto s = "\x41z";|\x41|string_escape         auto s = "\0123";|\012|string_escape
auto s = "\0123";|3|string                   auto s = u8"x";|u8"x"|string
auto s = L"x";|L"x"|string                   char c = '\'';|'|string
char c = '\n'; int d;|d|identifier           auto c = u'x';|u'x'|string
auto s = "open⏎int d;|int|type               auto s = "a\␍⏎b"; int q;|b"|string
auto s = "a\␍⏎b"; int q;|int|type
auto r = R"(a "quoted" \n)";|R"(a "quoted" \n)"|string
auto r = R"sql(SELECT ")" )sql"; int z;|SELECT ")" )sql"|string   …same src…|int|type
auto r = R"(line1⏎line2)"; int z;|line2|string                     auto r = R"(a)"; int z;|z|identifier
auto r = R"x(f(a))x"; int z;|int|type        auto r = u8R"(x)";|u8R"(x)"|string
auto r = R"--(a)--";⏎int z;|int|type         auto r = R"x(a)")x";⏎int z;|)"|string   …same src…|int|type
auto n = 1'000'000;|1'000'000|number         auto n = 0xFFull;|0xFFull|number
auto n = 0b1010;|0b1010|number               auto n = 1.5e-3f;|1.5e-3f|number
auto n = .5;|.5|number                       auto n = 10uz;|10uz|number
auto n = 0xE+1;|0xE+1|number
constexpr auto x = nullptr;|constexpr|keyword   …|nullptr|keyword
bool b = true;|true|boolean                  unsigned long long n;|unsigned|type
std::uint64_t n;|uint64_t|type               co_await task();|co_await|keyword
foo(1);|foo|function                         obj.method(1);|method|function
ns::fn<int>(1);|ns|identifier                x = MAX_SIZE;|MAX_SIZE|constant
char8_t c;|char8_t|type                      int intx;|intx|identifier
int café = 1;|café|identifier
_Static_assert(sizeof(_Bool) == 1);|_Static_assert|keyword   …|_Bool|type
if (a and not b) {}|and|operator             int android;|android|identifier
auto c = a <=> b;|<=>|operator               p->*m;|->*|operator
std::vector<int> v;|::|operator              [[nodiscard]] int f();|[[|punctuation
```

In the table, `⏎` is `\n`, `␍` is `\r`, and `\` is a literal backslash (one char). These are the exact rows of `cpp.test.ts:20-93`; port them from that file.

**T-CPP-3.** Tokenise the following and require tokens with `start >= last end`, `end > start`, and final `end <= len`:

```
#include <map>
template <typename T> struct Box { T v; };
auto r = R"x(a)b)x"; auto s = "unterminated
int n = 1'0 + 0x1p-3; // done
/* open comment
```

**T-CORPUS-<lang>.** Exact equality with `tests/corpus/<lang>.json`, as described in §6.6 rule 5.

### 9.6 Annotation (changes.test.ts plus generated cases)

**Fixture runs** (`Fixture::create`, mode Lines and Tokens):

- **T-ANN-1.** In Lines mode, for each of `src/cart.ts, src/format.ts, src/label.ts, NOTES.txt, src/util.ts`:
  - `changes` is `None`
  - every line has `spans: None` and `reformatted: false`
- **T-ANN-2.** Tokens mode, full generated output. Line numbers are `old:new`; `~` = reformatted.
  - summary `{tokens, formatting_only: 1}`
  - **file-0 `src/cart.ts`:** +6 -6, `{formatting_only:false}`, lang typescript, hunk `h04duiz1` `@@ -1,15 +1,15 @@`:
    - add 3 `export function describe(items: Item[]) {` spans None; the same for adds 4, 5, 6
    - del 6 `\tqty: number;` spans `[[1,4]]` → `qty`; add 10 `\tquantity: number;` `[[1,9]]` → `quantity`
    - del 10 `\treturn items.reduce(… item.qty, 0);` `[[64,67]]` → `qty`; add 14 (`quantity`) `[[64,72]]`
    - dels 11–14 (`}`, ``, `export function describe…`, `` `\treturn \`${items.length}…` ``) spans None, not reformatted
  - **file-1 `src/format.ts`:** `{formatting_only:true}`. Hunk `h1ja0s2x` `@@ -1 +1,2 @@`: del 1, add 1 and add 2 are all `~`.
  - **file-2 `src/label.ts`:** hunk `h1hjd8c3`. del `…count = 1;` `[[58,59]]` → `1`, and add `[[58,59]]` → `2`. These are UTF-16 indices; the Rust **byte** offsets are `[[62,63]]`, because `é`, `—` and `è` add 1+2+1 bytes. `novel()` text is `1` / `2`.
  - **file-3 `src/util.ts`:** `{formatting_only:false}`, hunk `h0tqyb1y` `@@ -1,3 +1,6 @@`:
    - del 2 `\treturn Math.min(…)` `~`
    - add 2 `\tif (Number.isFinite(value)) {` not `~`, spans None
    - add 3 `\t\treturn Math.min(…)` `~`
    - add 4 `\t}` and add 5 `\treturn min;` are not `~` and have spans None
  - **file-4 `NOTES.txt`:** lang None, hunk `h07qav0z`:
    - del 1 `Release notes` and del 2 `Added discounts to the cart.` are both `~`
    - add 1 `Release notes (draft)` `[[14,21]]` → `(draft)`
    - add 2 `Added line item discounts to the cart.` `[[6,15]]` → `line item`
- **T-ANN-3** (the source asserts). The cart.ts add of `quantity` keeps its syntax token: tokens include `(1,9,property)` (INT correction, D3a-WP5: typescript 0.1.4 reclassifies an interface member as `property`; `identifier` was the lexer-only value) and `spans == [[1,9]]`. The `describe` lines have `reformatted == false`.

**Hand-written patches.** `tokens(file, body)` = parse `diff --git a/F b/F\n--- a/F\n+++ b/F\n` + body, then annotate in Tokens mode. Column numbers below are bytes, which equal the UTF-16 values here because the text is all ASCII.

| ID | File | Body | Expected (generated) |
|---|---|---|---|
| T-ANN-4 | f.ts | `@@ -1,2 +1,3 @@\n-call(first, second);\n+call(first,\n+\tsecond);\n end();\n` | fo **true**; all 3 changed lines `~` |
| T-ANN-5 | f.ts | `@@ -1,5 +1,5 @@\n-foo(a,\n+foo(\n one();\n two();\n three();\n-\tb);\n+\ta, b);\n` | fo false; del `foo(a,` `[[4,6]]`; add `foo(` `~`; del `\tb);` `~`; add `\ta, b);` `[[1,3]]` |
| T-ANN-6 | f.ts | `@@ -1,3 +1,3 @@\n-if (!user) return;\n deleteAll(user);\n+if (!user) return;\n log();\n` | fo false; both changed lines spans None, not `~` |
| T-ANN-7 | f.ts | `@@ -1 +1 @@\n-const s = "a  b";\n+const s = "a b";\n` | fo false; del `[[12,14]]`; add `[[12,13]]`; add not `~` |
| T-ANN-8 | f.sh | `@@ -1 +1 @@\n-rm -rf "$DIR"/cache\n+rm -rf "$DIR" /cache\n` | fo **false** (bash is whitespace-sensitive); both lines `~` |
| T-ANN-9 | f.txt | `@@ -1 +1 @@\n-a - -b\n+a --b\n` | fo false (no grammar); both `~` |
| T-ANN-10 | f.py | `@@ -1,3 +1,3 @@\n if cond:\n     a()\n-b()\n+    b()\n` | fo false; add `    b()` `[[0,4]]`, not `~`; del `b()` `[[0,0]]` |
| T-ANN-11 | f.py | `@@ -1,2 +1,2 @@\n x()\n-\tb)\n+\ta, b)\n` | add `[[1,3]]` → `a,`; del `~` |
| T-ANN-12 | f.ts | `@@ -1,2 +1 @@\n-if (isAdmin(user)) allow();\n-if (isGuest(user)) deny();\n+if (isAdmin(user)) deny();\n` | add `[[19,26]]` → `deny();`, not `~`; del1 `[[19,27]]` → `allow();`; del2 `[[0,18]]` → `if (isGuest(user))` |
| T-ANN-13 | f.ts | `@@ -1,2 +1,2 @@\n-const alphabetical = sortEverything(items);\n-const broadcasted = sendEverywhere(items);\n+const broadcasted = sendEverywhere(items);\n+const alphabetical = sortEverything(items);\n` | fo false; alphabetical lines `[[6,18],[21,35]]`; broadcasted lines `[[6,17],[20,34]]`; none `~` |
| T-ANN-14 | Field.svelte | `@@ -1,3 +1,5 @@` / `-<div class="relative my-2 {div_css}">` / `-    <label class="whitespace-nowrap">{label}</label>` / `+<div class="relative {div_css}">` / `+    {#if label}` / `+        <div class="flex items-center gap-1 py-1">` / `+            <label for={id} class="whitespace-nowrap">{label}</label>` / `     <slot />` | del1 `[[21,26]]` → `my-2 `; del2 `[[4,5]]` → `<`; add1 `~`; add2 spans None; add3 `[[9,50]]`; add4 `[[12,13],[19,27]]` → `<`, `for={id}`. The source asserts: novel contains `for={id}` and the joined novel text lacks `whitespace-nowrap` |
| T-ANN-15 | deps.json | 3000 groups `"pkg-i": {`,`"dev": true,`,`"engines": {`,`"node": ">=12"`,`}`,`},`; old i = 0..2999, new i = 1..3000, as one `@@ -1,18000 +1,18000 @@` hunk of `-` then `+` | finishes in **< 5 s** (in release; set the debug budget as 5 s too) |
| T-ANN-16 | f.ts | block moved: `-` [``, `export function describe(items: Item[]) {`, `\treturn items.map(format).join(", ");`, `}`], ctx `const a = 1;`…`const e = 5;`, `+` the same 4 lines; header `@@ -1,9 +1,9 @@` | fo false; every changed line: spans None, not `~` |
| T-ANN-17 | f.ts | `@@ -1 +1 @@\n-// the quick brown fox\n+// the slow brown fox\n` | del `[[7,12]]`, add `[[7,11]]` |
| T-ANN-18 | f.ts | `@@ -1 +1 @@\n-  foo(bar);\n+    foo(bar);\n` | fo **true**, both `~` |
| T-ANN-19 | f.ts | `@@ -1,2 +1,2 @@\n-x = 1;\n-\n+x = 2;\n+  \n` | `[[4,5]]` on both x lines; the blank and whitespace-only lines have spans None and are not `~` |
| T-ANN-20 | f.ts | `@@ -1 +1 @@\n-alpha();\n+beta;\n` | both spans None, not `~` |
| T-ANN-21 | pnpm-lock.yaml | `@@ -1 +1 @@\n-a: 1\n+a: 2\n` | `changes` None (generated file skipped), spans None |
| T-ANN-22 | f.yaml | `@@ -1 +1 @@\n-a: 1\n+  a: 1\n` | fo false; del `[[0,0]]`; add `[[0,2]]` |
| T-ANN-23 | f.json | `@@ -1 +1 @@\n-{"a": 1, "b": 2}\n+{"a": 1,  "b": 3}\n` | del `[[14,15]]`; add `[[15,16]]` |
| T-ANN-24 | f.rs | `@@ -1 +1 @@\n-let x: u32 = foo(1);\n+let x: u64 = foo(1);\n` | both `[[7,10]]` |
| T-ANN-25 | f.ts | `@@ -1 +1 @@\n-a(b, c, d, e);\n+a(x, y, z, e);\n` | both `[[2,3],[5,6],[8,9]]`; the commas block merging |
| T-ANN-26 | (fixture) | `annotate_changes(files, Lines)` | returns `{lines, 0}` |

### Verbatim assets

| Source | Target |
|---|---|
| `src/lib/server/testing/fixture.ts` `BEFORE` / `AFTER` maps, with the template literals evaluated, so `\${` becomes `${` and `` \` `` becomes `` ` ``; dump them with a Node one-liner that imports the module and writes each value | `crates/sloppy-git/assets/fixture/{before,after}/<path>`, embedded with `include_str!` into `BEFORE`/`AFTER: &[(&str, &str)]` in this key order: `src/cart.ts, src/format.ts, src/label.ts, NOTES.txt, src/util.ts` |
| `node_modules/@twinkleplop/<lang>` `raw_grammar` (15 langs) and `src/lib/server/cpp.ts` `raw_grammar` | `crates/sloppy-diff/assets/twinkleplop/<lang>.json`, generated by `tools/dump-twinkleplop.mjs` |
| `src/lib/server/cpp.test.ts` rows | `crates/sloppy-diff/tests/cpp.rs` |
| generated corpus | `crates/sloppy-diff/tests/corpus/<lang>.json`, from `tools/twinkleplop-corpus.mjs` |

## 10. Rune mapping and gaps

- **No Rune in the backend.** `sloppy-git` and `sloppy-diff` are plain Rust and know nothing about Rune.
- **`LineToken` fits Rune.** Its byte ranges map 1:1 onto `rune::rich(text, Vec<Span>)`, with style = `visual::t().token(ty)` (D2 §6.6: colour, bold, italic, underline, strike) and the novel overlay as `Span.bg` (D3b).
- **`rune_kit::diff::parse` / `FileDiff::from_texts`: do not use.** Their output differs from ours:
  - no stable hunk ids, so old guides and threads would break
  - no tree order or `file-N` ids
  - no untracked-as-diff
  - their own word pairing in place of the token LCS
  If D3b uses `DiffView`, it must be fed our `DiffFile`s through an adapter, and `DiffState::set_highlighter` must use our tokens.
- **`rune_kit::syntax`: do not use**, as R69 explains. Markdown fences in D5 and D7 plug `highlight_block` into `Markdown::highlight(|lang, code| …)`, with `fence_language(lang)` choosing the grammar.
- **Gaps** (things Rune does not give us, built here):
  - the git runner: tokio `Command`
  - the twinkleplop port
  - the ICU collation: `icu_collator`
  - none of this is UI

## 11. Work packages

| WP | Scope | Size | Depends on | Parallel |
|---|---|---|---|---|
| **D3a-WP1** sloppy-git | `git()` runner with GitError, the cap and logging; R10–R33 (all reads, `branch_base`, `nearest_branch`, `describe_branch`, reflog helpers); `sloppy_git::testing` (TestRepo, graph, Fixture, BEFORE/AFTER assets); tests T-GIT-1..29 | ~1200 LOC | C (sloppy-core Error, logged) | yes, day 0 |
| **D3a-WP2** diff model | `parse.rs` (R40–R47, fnv), `hunks.rs`, `split.rs`, `tree.rs` (ICU), `path.rs` + 31's path goldens; T-PARSE, T-SPLIT, T-TREE (T-HUNK runs in C-WP3, G5) | ~900 LOC | C types | yes, day 0 |
| **D3a-WP3** twinkleplop lexer | `tools/dump-twinkleplop.mjs`, `tools/twinkleplop-corpus.mjs` (both outputs), grammar JSON loading, port of `compile` + `verify` + the tokenizer VM on UTF-16 with byte-offset conversion; all 16 languages pass **`lexed`** corpus equality; T-CPP-1, T-CPP-3 | ~1500 LOC | none | yes, day 0 |
| **D3a-WP4** reclassifier runtime | pipeline (`create_language`, `tag`, claims/precedence), `rewrite_types` pattern engine, `make_token_view`, `frame_track`, `promote_*`, `merge_adjacent`, `compound_compose`, `matched_bracket`, `embed_grammars`/`embed_interleaved`; finishes cpp, json, toml, html, svelte, markdown, yaml, sql, bash to **`final`** equality; T-CPP-2 | ~1500 LOC | WP3 | after WP3 |
| **D3a-WP5** JS-family reclassifiers | javascript, typescript, tsx (10/15/15 reclassifiers: params, type_span, jsdoc, tagged templates, call sites, class names, namespaces, const bindings) to `final` equality | ~1500 LOC | WP4 | parallel with WP6 |
| **D3a-WP6** other reclassifiers | python (8), rust (10), go (4), css (1) to `final` equality | ~1000 LOC | WP4 | parallel with WP5 |
| **D3a-WP7** highlight API | `Language`, detect/fence, `TokenType`/`TokenRole`/`role_of`, `token_ranges`, `highlight_lines`/`file`/`files`/`text`/`block`, `open_block`, `whole.rs` (`gaps_of` + `get_whole_file`, G3); T-HL-*, T-WHOLE-1..4. Can merge on WP3 alone: lexer-only output is the stopgap (§6.6 rule 6) | ~500 LOC | WP2, WP3 (WP1 for file reads) | after WP3 |
| **D3a-WP8** annotate | `annotate.rs` (R70–R78), JS-space helpers, `sloppy_diff::testing::run`/`novel`; T-ANN-1..26 | ~500 LOC | WP2, WP7; WP4 for the svelte case T-ANN-14 | after WP7 |

- **Critical path:** WP3 → WP4 → WP5.
- **Who unblocks whom:** WP1 and WP2 unblock D1, D4–D8 early. WP7 with lexer-only tokens unblocks D3b and D2 rendering before the reclassifiers land.

## 12. Contract notes and open questions

### Contract notes (sent to spec-contracts, spec-visual and spec-diff-viewer)

1. **`DiffLine.html` is replaced by `DiffLine.tokens: Vec<LineToken>`.** `DiffLine.spans` becomes byte offsets. Neither is persisted.
2. **`WholeFile` = `{text, tokens}`**, replacing `{text, html}`. It is returned by `sloppy_diff::get_whole_file`.
3. **`Hunk.id` is persisted and compat-critical** (R47).
4. **`DiffFile.language`** is set to `Language::as_str()` (string) or `None`.
5. **`BranchBase` and `BranchInfo`** are shared. **`NoUnpushedCommits(branch)` must be a distinguishable error variant.** Also needed: git errors as `Error::Process(ProcessError)` (S19; `GitError` is an alias), and plain-message variants for `Invalid revision: …`, `Invalid path: …`, `<name> isn't a branch`, `Couldn't tell which branch …`, `No commit named …`, and NotFound `<path> isn't there anymore`.
6. **`TokenType`, `TokenRole`, `role_of` and `LineToken`** live in `sloppy_core::types::highlight` and are re-exported as `sloppy_diff::highlight` (S19); D3a stays authoritative for the variants (§5). D2 colours per `TokenType` (`visual::t().token(ty)`, D2 §6.6), using `TokenType::COUNT`, `ALL`, `as usize`, `from_name` and `as_str`. `role_of` only seeds the per-token table for the role-based themes. Per-token CSS-var overrides from old custom themes (`--twp-<token>`) key by `TokenType::as_str()`.
7. **`Layout`** (`Unified | Split`) comes from `split.ts` and is shared.
8. **`tree_order` returns indices.** `TreeNode::File.file` is an index into the `files` slice. These are local types used by D3b.

### Open questions

- **Q1. CRLF hunks were dropped. Decided by the lead: fix it.**
  - For CRLF files, git's hunk header section carries the function line's `\r`. The old JS regex failed on it, so every hunk with a section heading was silently dropped.
  - The port strips one trailing `\r` from the header line before matching (R42). This is a deliberate deviation, covered by T-PARSE-25.
  - Hunk ids of these hunks have no old value to match, because the old app never produced the hunks.
- **Q2. Astral characters.** The `widest` column count and `settle`'s visible-char count use `char`s; JS used UTF-16 units. They differ only for astral characters (emoji): a line of emoji may get a slightly different `columns_of`. Hunk ids still hash UTF-16, and the VM uses UTF-16, so nothing persisted changes.
- **Q3. Upstream source.** The twinkleplop upstream TS (github.com/pngwn/twinkleplop) is UNVERIFIED reachable at matching tags. Without it, WP4–WP6 port from `dist/*.js`, which is readable but has mangled names, and the corpus becomes the only spec.
- **Q4. Tests and the user's git config.** The fixtures isolate the user's git config (`ISOLATED`), but the code under test inherits the environment, the same as today. A user config such as `log.showSignature=true` would break log parsing in both apps; no guard was added.
- **Q5. Reftable.** In reftable repos (git ≥ 2.45 `--ref-format=reftable`) there are no `logs/` files, so the reflog tie-breaks in `branch_base` never fire. It behaves like today; noted only.
