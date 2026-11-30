# 03 — Integration report

Integrator pass over 00–90 against `05-supervisor-log.md`. Every fix below has been **applied in the specs**. Edits are surgical, and each cites its decision ID (U*/S*/I*) or says "integrator". The source tree (`guided-diff`) was read only.

## A. Coverage

**Method.**
- Took `git ls-files` plus untracked files (`--others --exclude-standard`), excluding `node_modules`, `build`, `dist`, `.svelte-kit` and `.guides`. That gives **274 files**.
- Matched each one against the "owned files" part of every domain spec's §1. "Also read / not owned" lists don't count.
- `(+test)` notation counts the test file as owned with its subject.

**Result.** Every file is owned by exactly one spec or explicitly excluded, after the fixes below.

| File(s) | Before | Resolution |
|---|---|---|
| `src/lib/vim.svelte.ts` | **unowned** (31 §1 said "assigned to D3", but no spec listed it as owned) | Owned by **C** as the `vim` pref plus app-state `vim_keys: bool` (contracts §4.4). Added to 02 §1; the 31 §1 pointer was fixed. |
| `.gitignore`, `.npmrc`, `.prettierignore`, `prettier.config.js`, `pnpm-lock.yaml`, `pnpm-workspace.yaml`, `tsconfig.json`, `.vscode/*`, `static/robots.txt` | **unowned** (structure map gave them to D1; 10 §1 didn't list them) | **Excluded:** tooling with no Rust equivalent. Listed in 10 §1 under "dropped". `package.json` → the workspace `Cargo.toml` (C-WP1). |
| `lib/explainer/*` (6), `server/explainers.ts` (+test), `ExplainerView.svelte` | excluded | **Excluded (U1)**, listed in 40 §1 and 10 §1. |
| `src/app.html` | 10 + 20 | **Intended split** (structure map §9): D1 owns the shell; D2 owns the theme pre-paint script. |
| `vite.config.ts` | 10 + 20 | **Intended split:** D1 owns the config; D2 owns the `themes()` plugin. Neither has a Rust equivalent beyond D2's `themes.json` generation. |
| `server/cache.ts`, `timing.ts`, `log.ts`, `requests.ts`, `errors.ts`, `storage.ts`, `prefs.ts`, `chunk.ts` | 10 (owner) | C fully specifies their ports (`sloppy-core`). 10 consumes them and does not re-specify them. This is ownership plus specification, not a double owner. |
| `agents/types.ts`, `ask/types.ts`, `pr/types.ts`, … | domain (owner) | Types live in 02, behaviour lives in the domain (index rule). Not a double owner. |

There are no double-owned files. The earlier multi-hits from the automated match were "also read" mentions or substring false positives (`Editor.svelte` ⊂ `CommentEditor.svelte`, `layout.ts` ⊂ `+layout.ts`).

## B. Interface mismatches and fixes

Each spec's §4 was checked against its provider's §3 or contracts §10. Three passes ran (10/20/30/31, 40/50/60, 70/80) plus integrator fixes. Fixes were made in the consumer unless the provider was clearly wrong; those are marked **(P)**.

**10-shell (consumer).**
- `list_commits` now takes an explicit limit.
- Fixtures renamed to `sloppy_git::testing::{TestRepo, Fixture}`.
- `chat::chat_header`, `change_map_view(ChangeMapProps)`, `session_view`, `pr_list` / `pr_skeleton` / `review_card` now use the providers' names.
- `HEADER` / `modes` are `pub use` from contracts (they were defined twice).
- `page_rows` removed in 3 places (I5).
- `Shell::invalidate()` → `invalidate_page`.
- Prefs come from `sloppy_core::prefs`, not `rune::prefs`.
- `FileDiff::new(files, index, files_version, ..)`.
- The D2 row was PascalCase components; it is now `button(Look{..})`, `segmented`, `popover`, `logo`, `theme_toggle`, `status_badge`, plus `t()`, `begin_frame` and `PopoverStack` (I11).

**20-visual.**
- Prefs `get_text` / `set_text` → `get_str` / `set_str` / `remove`.
- `highlight_file(&mut f, None)`.
- `file_diff(FileDiffOpts)` → the `FileDiff::new(..).sticky(false).expanded(true).build()` builder.
- `ThemeMode` and `CustomTheme` re-exported from C.
- Local `Side` → `ThemeSide`, so it no longer clashes with the shared ask `Side`.
- **(P)** Added `mix(a, b, t)` to §3.1, which D6 consumes. Two passes both added it; the duplicate was removed.

**30-diff-engine (P).**
- Roots and `repo` are `&str` / `String`, per the contracts rule "every root is a String".
- `get_whole_file(repo: &str, ..)`.

**31-diff-viewer.**
- `FileDiff::new(files: Arc<Vec<DiffFile>>, index, files_version, lens)` and `file_list(&[DiffFile])`.
- `FindSource` no longer holds `Arc<Hunk>`; the local `Width` was dropped (contracts note 9).
- D5 names: `in_`, `lines_of`, `in_span`, `span`.
- D2 names: `mix_oklab`, `alpha`, `step_chip(&StepChip)`, `bone(w, h, radius)`.
- **Review card ownership → D7.** `open_review` / `review_open` removed; R51 delegates drawing to D7's `review_mark`. Knock-on edits in 02 §10.3 and 70.
- `vim` is a `bool` (app-state `vim_keys`).
- Per-role colouring → `t().token(ty)`.

**40-ai-guides.**
- `reload_page()` → `invalidate_all(s, b) -> ReloadDone` (awaited in SavedGuides delete, as in the source).
- `typing(s, tx)`; `diff_width(layout, chars, char_px)`.
- `sidebar_layout(s, SidebarProps)`, `ref_picker`, `commit_list`, `ScrollSpy`.
- The modal helper → `AppState.modal_depth`.
- FileDiff `reviewed(bool, on)`.
- `KINDS`, `order_sections`, `AGENT_PROVIDERS` and `provider_label` re-exported from C.
- `check_pr_number(&str) -> Result<u64>`; `Threads::in_hunks` → `in_`.
- Integrator: `describe_tool` and `pr_context_of` roots are `&str`.

**50-ask.**
- **(P)** `code_tokens` → `Vec<LineToken>`. Added `pr_context_of` and `display_text` to §3.1.
- **(P)** Added `ask_field(lens, AskFieldOpts)` and `stream_text(StreamText)`; `MarkdownOpts` gets `images` and `base_size`. D7 and D8 consume these.
- Job queue → `static LazyLock<JobQueue<AskEvent>>` with the real `Job` API.
- `blast_radius` returns `String`, not `Result`.
- `comment_on_review` loses `avatar`, which the source ignores. **(P)** Removed from 02 §10.1 as well.
- `fresh::refresh`, `avatar(src, size)`, `typing(s, tx)`, `Shell::navigate_params`, `restored_ask`.
- `agent_pickers(PickersProps{..})`.
- I4 checked: every `RowIndex` / `DiffViewState` name matches 31 §3.

**60-lsp-blast-map.**
- `ChangeMapProps.files: Arc<Vec<DiffFile>>`.
- `on_jump` = D1 `jump_to_hunk`.
- The D3b builder chain and `layout_toggle(layout, on_layout)`.
- Span helpers attributed to C.
- `typing(s, tx)`; `mix` is sRGB with round-half-even.

**70-pr.**
- `span_numbers -> Option<(Side, u32, u32)>`.
- Rows moved to their real owners:
  - `repo_root` / `error_message` → D3a;
  - the cache port and `time_ago(iso, now_ms)` → C.
- Page reload (I3) is now `invalidate_page` / `invalidate_all -> ReloadDone`, `navigation_pending()`, `ShellEvent → fresh::on_event`, and `navigate_params`.
- `is_language` → `Language::from_name`; added `highlight_block`.
- `reveal_span` → D5 `reveal(span)`; `diff_rows(..)`.
- Editor props → `editor(lens, EditorOpts)` / `ask_field(lens, AskFieldOpts)`; D2 props → builder fns.
- **(P)** Added `fresh::on_event` to §3.5, which 10 and 02 consumed.
- `Revalidated<T>` owner → C.
- Integrator: `load` / `read` / `list` / `recent_pull_requests` roots are `&str`.

**80-agents.**
- `log(scope, message)` + `logged`; `process::Cmd`, `paths::repo_dir`, `repo_name` from C. The D4 row was removed (`repo_dir` is C's).
- `ask_field(lens, AskFieldOpts{.., on_tab})`; chat components snake_case.
- `worktree_strip(s, main, &Place::Tree{path}, true)`, `stored_size`, `places::in_tab_order`, `ShellEvent::FocusGained`.
- `page_column` comes from D3b; Button "default" → `Outline`; `Theme::shadow` / `radius`.
- The local `Decision` duplicate was removed.
- `UserMessage(html=…)` → `user_message(UserMessage{text})`, under S3.
- Integrator: `checkout_pr(number: u64)`.

**Contracts-finisher follow-ups** (all verified applied): D5 `AskRequest` without provider, `pr: u64`, `code_tokens -> Vec<LineToken>`, `pr_context_of` in §3; D8 `checkout_pr(u64)`; D7 `body_md`, `comment_on_review -> Result<Added>`; D3b/D6 `Arc<Vec<DiffFile>>` + `files_version`; D1 bridge call `b.live(s, slot, move |_| load_page(req))` (fixed in 10 D1-R60a, the only stale call); `SLOPPY_QUIET` dropped (10 note 5).

**02-contracts (P).**
- §10.3: removed `open_review` and `page_rows`; `in_hunks` → `in_`.
- §10.1: dropped `avatar`.
- Added `linkify::find` (C-R24, I14) and the I9 copy rule.

**Approximate fix counts (all passes):**

| 00 | 02 | 10 | 20 | 30 | 31 | 40 | 50 | 60 | 70 | 80 |
|---|---|---|---|---|---|---|---|---|---|---|
| 3 | 9 | 24 | 34 | 9 | 31 | 21 | 29 | 10 | 42 | 16 |

## C. Decision compliance (U*/S*)

| ID | Result |
|---|---|
| U1 | **Fixed.** 20-visual still had explainer-only icons (`maximize`/`minimize`, `cube`), spinner kinds (`Line`, `AccentRing`), the `hero` type role and an "Explainer only" motion note. All removed. 00-index's crate and UI-folder lists dropped "explainer". The remaining mentions are exclusion notes only (02 §0, 10 §1/R64, 40 §1/§6.11). |
| S1 | Compliant. There is no migration anywhere; 40 note 12 and 20 N3 say so. See open question Q4. |
| S2 | Compliant: contracts `path_slug`, 40 note 6, 80 `repo_dir`. |
| S3 | **Fixed.** 70 still used `body_html` / `html` everywhere: §5.4, R55, the read mappers, §7 views, golden `comments[2]`, note 1. Renamed to `body_md` per contracts note 7. 80 `UserMessage(html=…)` fixed by the 70/80 pass. 50 role-colour wording → `t().token(ty)`. No `DiffLine.html`, `summaryHtml`, `Message.html` or `GhDoc` remains, except in "old files may carry …" compatibility notes. |
| S4 | **Fixed.** 50 §7 StreamText still specified the 240 ms word fade "as a gap", and 20's motion table listed `.word-enter`. Both now say "not ported (S4)". |
| S5 | Compliant (50-R… paste, golden note). |
| S6 | Compliant (31 R24 option A; option B is marked UNVERIFIED and unused). |
| S7 | Compliant (30 R42, Q1, T-PARSE-25). |
| S8 | Compliant. tree-sitter and syntect appear only as rejected alternatives. |
| S9 | Compliant (80 R33, `Session.fork_of`). |
| S10 | **Fixed.** 20 RainOrb used tiny-skia. It now uses an own ~30-line anti-aliased disc fill into `Pixels`; the §10 row was updated. 60 note 11 said "supersedes S10" but agrees with it; reworded. tiny-skia appears nowhere as a dependency. |
| S11 | Compliant (60 §6, NODE_BIN, `resources_dir`). |
| S12 | Compliant. There is no `CompareMode`, `PageMode` or stray theme `Mode`. |
| S13 | Compliant after the I14 fix. Note: S13's "shared PR types carry `body: String` (sanitised)" is superseded by contracts note 7, which keeps the raw `body` and adds `body_md`. Specs follow contracts. |
| S14 | Compliant (50 WP8 / WP9a spike / WP11 optional; 70 and 80 consume `editor` and `ask_field`). |
| S15 | Compliant (70 ReviewCard `anchor_rect` + `.absolute`; 20 popovers). |
| S16 | Compliant. `reqwest` + `ImageCache::load`; no direct `image` crate. Rune itself links `image` 0.25 (png, jpeg) internally. |
| S17 | Compliant (10 references C for nav and page-load; owns `Place` / `Tabs` / `LoadOutcome`). |
| S18 | **Fixed.** 50 `AskRequest` had `pr: Option<u32>` and `provider: AgentProvider`. Changed to `u64`, with no provider: `ask_claude` reads `sloppy_ai::get_agent_provider()` from `prefs()`. Also fixed: 50 `ThreadsConfig.pr`, `Review.number`, note 2 `Source{root: String, pr: Option<u64>}`, and the D4 provider row; 80 `checkout_pr(u64)`; 40 note 8. Public cross-domain fns that took `root: &Path` (50 `load_threads` / `adopt_threads` / `pr_context_of`, 70 reads, 40 `describe_tool`) now take `&str`. D4's internal `AgentOptions` keeps `PathBuf`, since it is not shared. **Provider argument decision:** read from prefs everywhere (S18). Contracts §10.1 already said so; internal `ask()` / `start_guide()` still take the provider as a parameter, for tests. |
| S19 | **Fixed.** 30 §2/§5 still defined `GitError` as its own struct, put `TokenType` and friends in `sloppy_diff`, and §12 asked for `Error::Git`. Now `GitError = sloppy_core::ProcessError`, the highlight types are defined in core and re-exported, and the notes are updated. |

## D. I* resolutions

| ID | Resolution |
|---|---|
| I1 | Resolved by S13 + I14 (below). |
| I2 | Resolved by S14; the editor API is in 50 §3.2 (`editor`, `ask_field`, `EditorState`). 70 and 80 consume exactly that. |
| I3 | Consistent. Contracts §4.3 / 10 §3: `invalidate_page`, `invalidate_all -> ReloadDone`, `navigation_pending`, `ShellEvent`. 40 and 70 updated; 70 note 6 marked resolved. Grep is clean of `reload_page` and `invalidate('app:page')` (outside "old …" notes). |
| I4 | Consistent. D5 and D7 use 31's final names (`rows`, `row`, `row_rect`, `scroll_row`, `scroll_to_file`, `split_partner`, `flash`, `card_rect*`, `selected_span`, `last_copy`). `open_review` was removed (the card is D7 state). |
| I5 | Resolved: **no `page_rows`**. The D1 files host and the D4 GuideView each concatenate `FileDiff::rows`, own `scroll_xy`, `on_visible_rows` and the overlay header, and pass `content_width` (31 note 12, 40 note 13, 10 §4). |
| I6 | Rechecked by grep for every forwarded gap named in 05 (I3, I4, I5, I9, I10, I11, I15, I16, S18, S19, `body_md`, `code_tokens`). Four were not applied: S18 in 50/80, S19 in 30, I11 in 10, S4 in 50/20. They are fixed now. |
| I7 | See §E. |
| I8 | Resolved in contracts C-R6: `Error::{BadRequest, NotFound, NoUnpushedCommits, Process, Cancelled, Other}`. It is `Clone`; gh-missing is distinct (D7-R1); `error_message` strips `fatal: `. |
| I9 | **Fixed.** Added the missing explicit copy sites: D2 "Copy LLM prompt" and the D8 terminal ⌘C now call `clear_last_copy()`. Native selection copies from non-diff text (kit Markdown) have no hook. They are covered because D5-R116 only uses `last_copy` when the pasted text equals it (ignoring whitespace). Documented in contracts §4.4 as an accepted edge. |
| I10 | **Fixed.** D6 `text.rs` re-implemented `utf16`, `js_trim`, `js_num` and `locale_cmp`. Now: use `sloppy_core::js` (C-R24); only `group_by` stays local; note 1 resolved. |
| I11 | **Fixed.** 10 now: calls `begin_frame` first in every window; routes Esc and pointer-down to `PopoverStack` first; drops the title-bar drag region while a title-bar popover is open; reserves the 12 px page gutter (10 §4, §7.1). The per-TokenType colouring is confirmed in 30 §5 and 20 §6.6. |
| I12 | **Fixed in 20.** Changes: `Curve::tween` replaces the Tween helper (§7.12, WP3, G1); shadows OK (only >4 is UNVERIFIED); `system_reduced_motion` (G10); `selection_color`; `scroll_bar` with a fixed pill radius (G2); fonts (`Family::Named("System Font")` on macOS, mono set explicitly, `features("'tnum' 1")`, G7). Focus, visibility, `tx.focused()` and pinned rows were already fixed in 10, 70 and 80. |
| I13 | **Marked.** 40 §9 header: rows tagged `(added)` / `(re-homed)` are UNVERIFIED and must be checked against Node first. The plan agent should carry this into each D4 WP. |
| I14 | **Decided: `pulldown-cmark` 0.13** (`default-features = false` + `html`). It is the version rune-kit's `Markdown` already uses (`crates/rune-kit/Cargo.toml`), so there is one parser in the binary. It covers D7: event-stream passes replace comrak's AST passes (fences, task boxes, alerts, refs/emoji), `SoftBreak → HardBreak` gives `breaks`, tables and strikethrough are options, and `push_html` gives the internal HTML that html5ever re-parses. pulldown-cmark has no GFM autolink-literal extension, so autolinks come from a new shared `sloppy_core::linkify::find` (C-R24), which D5-R100 rule 4 also uses (both old renderers were linkify-it). **`fancy-regex` is rejected:** D7's REF look-arounds become manual boundary checks with `find_at` retry. 70 §2, R51 and WP2 were updated; comrak is gone. |
| I15 | Resolved in contracts §3.3 (`Message.display`, derived) and 50 §3.1 `display_text`. |
| I16 | Resolved: a repo pick is `force = false`, following `RepoButton.svelte:17` (`goto`). Contracts and 10 agree; 10's text was updated. |

## E. Third-party crates (deduped)

The workspace pins one version of each. "core" means `sloppy-core`, and others reuse that version.

| Crate | Used by (spec / WP) | Why |
|---|---|---|
| `rune`, `rune-kit`, `rune-motion` (one pinned rev; features `markdown`, `svg`, `native-file-dialog`) | all UI WPs | UI. Pin the rev; Rune is pre-release (90 §7). |
| `tokio` (rt-multi-thread, process, io-util, fs, time, sync, macros, signal) | C-WP1/5; D3a, D4, D5, D6, D7, D8 | Runtime and processes |
| `tokio-util` | C, D4, D5, D6 | `CancellationToken` |
| `futures` | C, D1, D3a, D4, D6 | `Shared`, `join`, streams |
| `async-stream` | C-WP1 | `Live<T>` streams |
| `serde`, `serde_json` (feature `preserve_order`, workspace-wide) | all | JSON. `preserve_order` (D6) matches JS object order everywhere. |
| `thiserror` | C-WP1 | `Error` |
| `regex` | C, D3a, D4, D5, D6, D7 | The only regex crate, with ASCII `(?-u:\w)` |
| `icu_collator` (compiled data) | C-WP2 (`locale_cmp`) → D3a, D4, D6 | `localeCompare` |
| `indexmap` | C, D6, D7 (marks), D8 (terminal list) | JS `Map` order |
| `chrono` | C, D4 | ISO timestamps |
| `dirs` | C (`paths`) | home / config dirs |
| `uuid` (v4) | C, D8 | ids |
| `rand` | C, D8 (control request ids) | random ids (`fastrand` rejected) |
| `libc` (unix) | C (`Killer` SIGTERM), D8 (SIGHUP) | signals. D4 uses `Killer`, not `libc`. |
| `form_urlencoded` | C-WP8 (`nav`) | `URLSearchParams` semantics |
| `tempfile` | D3a (`testing` feature), D4 (Codex temp cwd, schema file) | temp dirs |
| `pathdiff` | D4 (`describe_tool` `../`), D6 | Node `path.relative` |
| `url` | D6 | `file://` URIs |
| `which` | D6 | language-server lookup on the login PATH (handles Windows PATHEXT) |
| `pulldown-cmark` 0.13 (`html`) | D5-WP1/5/8, D7-WP2 (and rune-kit) | the one markdown parser (I14) |
| `scraper` (html5ever) | D7-WP2 | nests raw comment HTML with markdown before the allowlist walk |
| `reqwest` (rustls) | D7-WP5 | the only HTTP client: images and avatars (S16) |
| `notify` | D8-WP4 | file watching (no debouncer crate) |
| `portable-pty` | D8-WP6 | PTYs |
| `alacritty_terminal` (brings `vte`) | D8-WP7 | terminal grid and VT parsing for our own widget |
| `csscolorparser` | D2-WP1 | CSS colour strings in theme tokens (Rune and rune-kit have no CSS colour parser) |
| `resvg` (the 0.45 Rune links via `svg`) | D2-WP6 | hairline sorter raster at 60 fps (not `ImageCache`, which caches by content) |
| `unicode-segmentation` (already in Rune) | D5-WP11 (optional, later) | custom editor graphemes |

**Rejected:**
- `comrak` → pulldown-cmark (I14)
- `fancy-regex` → regex plus manual look-around (I14)
- `tiny-skia` → Rune canvas `Shape` for D6 (S10), own disc fill for D2
- `image` → `ImageCache` (S16)
- `sha1` → std `DefaultHasher` for D1's in-memory `repo_version`
- `fastrand` → rand
- `tree-sitter` / `syntect` → S8
- `nucleo` → the exact fzf port (D8)
- `notify-debouncer-full` → D8 settle
- `ureq` → reqwest only
- `rune::prefs` → own `Prefs` (C)
- `wry` → U1

## F. UNVERIFIED and Rune-risk register

| # | What | Blocked WP | Fallback |
|---|---|---|---|
| R1 | Doc ↔ TextEdit: do size/weight `.decorations` spans reflow (headings), and do `replace_text` / `set_blocks` make undo steps? | **D5-WP9a spike (first)**, then D5-WP9/10, D7 comment UI, D8 AskField | Headings stay plain (D5-R108). Insert sessions may undo in several steps. A custom Parley editor (D5-WP11) only if the product is blocked. |
| R2 | TextEdit undo-history boundary for vim mode changes | D5-WP10 | Coarser undo |
| R3 | Kit Markdown shows `&lt;` vs `\<` literally | D5-WP5 (headless check) | Switch the escape in the pre-pass |
| R4 | Kit Markdown: strikethrough, task items without `on_task`, image placeholder and reflow while loading | D7-WP5 | Accept kit behaviour |
| R5 | `ImageCache`: GIF and WebP on native | D7-WP5 | Shown as failed |
| R6 | Does a scroll alone re-run the view, so ReviewCard follows its marker? Does `anchor_rect` + `.absolute` follow sticky or scrolled triggers (90 answer 17)? | D7-WP8, D2-WP3 popovers | The D3b scroll handler requests a re-run while a card or popover is open |
| R7 | `sticky_left` with a non-zero inset | D3b-WP3 | A column-wide transparent frame with `sticky_left(0)` |
| R8 | Rounded `bg` corners on `rich` spans | D3b-WP2 | Square corners |
| R9 | `Pixels` image repeat (filler stripes) | D3b-WP2 | Diagonal lines in a clipped canvas |
| R10 | Per-hunk horizontal scroll (option B) | none (option A chosen, S6) | Option A |
| R11 | `on_visible_rows` firing on a height change without scroll | D4-WP7a, D1 files host | The host recomputes in the handler that changed the height |
| R12 | Rune text skew (GuideRunning) | D4-WP6 | Draw unskewed |
| ~~R13~~ | ~~`Kit::from_palette` field names~~ **Cancelled** (20 §10: no `Kit` adapter) | ~~D2-WP1/3~~ | ~~Per-field overrides~~ |
| R14 | More than 4 shadows render | D2-WP3 | Overlay children for the extras |
| R15 | `Family::Named("System Font")` outside macOS; greyscale AA | D2-WP3 | Inter; default AA |
| R16 | Rotation `LoopSpec` on non-icon elements (90 answer 22) | D2-WP3 spinners | Icon quads or a `Sequence` |
| R17 | Wheel line-delta normalisation; Grab/Grabbing cursors; can a press on a box's non-button area reach the canvas `on_drag`? | D6-WP7/8 | ×40 line deltas; default cursor; drags start only from empty canvas, lines and bands |
| R18 | `group_opacity` reacting to focus (hover-only buttons) | D8-WP9/10 | Always show at low opacity |
| R19 | `KeyEvent` text and IME commit field names (terminal input) | D8-WP7 | none stated. Read the Rune source first. |
| R20 | Linux portal honours `FileDialogOptions.directory` | D1-WP2/7 | Harmless |
| R21 | Twinkleplop upstream TS at matching tags | D3a-WP4–6 | Port from `dist/*.js`; the Node corpus is the spec |
| R22 | `Killer` on Windows | D4-WP1 | `start_kill` |
| R23 | D4 golden tests marked `(added)` / `(re-homed)` (I13) | D4-WP1–4 | Verify against Node before porting |
| R24 | **Rune API churn**: pre-release, very frequent output-changing commits | every UI WP | Pin one rev and wrap Rune behind thin `ui::visual` helpers |

**Top risks:**
1. R1, the editor spike, gates D5, D7 and D8 composer UIs.
2. R24, Rune churn.
3. The D8 terminal widget (built from scratch on `alacritty_terminal`, with R19).
4. D3a's twinkleplop VM port (R21; conformance is by corpus only).
5. R6, popovers and the ReviewCard following scroll.

## G. Deliberate behaviour deviations (for user review)

**Shell (10)**
- 10 §6 / §10.2 #7: Zoom (⌘+ / ⌘− / ⌘0) is not ported.
- 10 D1-R74: hover preloading of links (`data-sveltekit-preload-data`) is dropped.
- 10 D1-R31: `picker.ts` (osascript / zenity / kdialog) is replaced by Rune's native folder dialog.
- 10 D1-R60b: the `online` refresh trigger is dropped (no event in Rune). Same in 70 D7-R61.
- 10 note 16: Location param order is ignored when comparing hrefs.
- 10 note 15: the commit-mode prefetch warms both neighbours but holds no preloaded result.
- 10 D1-R64: an old `view=explainer` falls back to `files` (U1).
- 10 §1: the cross-site request refusal, `ssr=false` and `ORIGIN` are dropped (no HTTP server).

**Visual system (20)**
- 20 G2: scrollbar thumb is always a pill; no NeXT/CDE bevels, track colour or inset.
- 20 G3: user theme CSS rules: only `::selection` and scrollbar rules apply. Rules are still stored and edited.
- 20 G4: non-custom-property tweaks (`color: red`) are dropped.
- 20 G5: `--spacing` tweaks are unsupported.
- 20 G6: an invalid token value falls back to the built-in default.
- 20 G7: on Windows and Linux the UI font is Inter, not the system font (unless embedded).
- 20 G8: a NaN radius shows 0.
- 20 G9: the focus ring approximates Chromium's.
- 20 G11: the skeleton sheen may not sweep as one band.

**Diff engine and viewer (30, 31)**
- 30 D3a-R42 / S7: CRLF hunks with a section header are kept. The old app dropped them.
- 30 Q2: `widest` / `settle` count chars, not UTF-16 units (emoji lines only).
- 31 D3b-R24 / S6: one page-wide horizontal scroll offset, instead of per hunk.
- 31 D3b-R30: no push-out animation for the sticky file header.
- 31 §10: novel-span background corners may be square.
- 31 D3b-R65: FileList "stuck" styling is optional.
- 31 note 10: a second ⌘F is a no-op (old: native find).
- 31 note 6: `RowIndex::rows` follows model order and no longer stops at unrendered blocks.
- 31 D3b-R45 / R27: the ask offer is dismissed when its rows unmount (rows can't be pinned).

**Guides (40)**
- 40 §7.1: the AgentPicker tooltip drops "and explainers".
- 40 note 10: a malformed guide draft gives "`<label>` stopped without a guide". The old app crashed.
- 40 note 11: `guide_ending_at` sorts directory names, not readdir order.
- 40 note 12 / S1: reviewed and step-file state (localStorage) is not migrated.
- 40 §10: GuideRunning text may be unskewed (R12); the GuideDialog reveal approximates 220 ms cubic-out.

**Ask (50)**
- 50 D5-R95 / S4: no per-word fade while streaming.
- 50 S5: VS Code clipboard paste is not supported.
- 50 §5.1 / note 13c: lengths are counted in chars, not UTF-16 (except `MAX_BODY`, which stays UTF-16).
- 50 D5-R108 v1 editor limits:
  - headings show as paragraphs;
  - no task checkboxes;
  - ordered lists start at 1;
  - nesting is capped at level 3 display;
  - undo grouping is TextEdit's;
  - IME limits in vim normal mode.
- 50 D5-R8x: the line cursor walks rows in model order, not DOM order.

**LSP, blast radius and Change Map (60)**
- 60 note 10: diagnostics are keyed by decoded path.
- 60 note 10: a dangling `node_modules` symlink is repaired.
- 60 note 10: a 160-unit slice never leaves a lone surrogate.
- 60 note 10: readdir is sorted when looking for `compile_commands.json`.
- 60 §7: drags may not start on a box's non-button areas (R17).
- 60 §7: the label halo is a backing rect.
- 60 §7: no per-line opacity transition.
- 60 §7.5 / S10: line opacity is baked into opaque colours.
- 60 §7: the dot grid is in world space.
- 60 §6: `ELECTRON_RUN_AS_NODE` is dropped; servers run on the user's `node` (S11).

**PR review (70)**
- 70 D7-R51: autolinks no longer link bare domains (`a.example`). The same holds for model output (D5-R100).
- 70 D7-R53: GitHub alerts become a quote with a bold title (no colour or icon).
- 70 D7-R53: `<details>` is always expanded.
- 70 D7-R53: `kbd` loses its key-cap look.
- 70 D7-R53: `u`, `mark`, `sub`, `sup` and `small` render as plain text.
- 70 D7-R54: relative hrefs are dropped.
- 70 D7-R54: an uploaded video becomes a `▶ Video` link.
- 70 D7-R54: image width and height are dropped and each image is its own block, so badge rows stack.
- 70 D7-R54: suggestion boxes use a `diff` tint, not language colours.
- 70 §10: GIF and WebP show as failed.
- 70 §10: SVG badge text doesn't draw.
- 70 §10: the long-comment fade is a gradient overlay.
- 70 §10: table colspan and rowspan are flattened.
- 70 §7.5: MergeForm keeps typed values across background reloads (by intent).

**Agents (80)**
- 80 D8-R33 / S9: fork uses `--resume X --fork-session` and adds `Session.fork_of`.
- 80 D8-R18: no per-session sidecar title file.
- 80 D8-R21: no `getSessionMessages` fallback.
- 80 §12.6: `list_claude_sessions` has no worktree-relocation filter.
- 80 D8-R107: the terminal is our own widget on `alacritty_terminal`, not xterm.js; SGR mouse reporting is optional in v1.
- 80 §10: hover-only buttons may be always visible at low opacity (R18).

**Cross-cutting (02, 20, 70, S13, S1)**
- 02 §4.4 / I9: pasting text that was copied outside the diff, but equals the last diff copy, still pastes as a code reference.
- 20 G2/G7 and 70 §10 (above) are Rune-limit deviations. S13 removes the second renderer.
- S1: no cookies or localStorage are migrated. Theme picks, custom themes, panel sizes and drafts all start fresh.

## H. Open questions for the user

1. **`/theme` placement (20 N9):** keep it as a route in the main window (the specs assume this), or open a separate settings window?
2. **Fonts off macOS (20 G7):** accept Inter as the UI font on Windows and Linux, or embed a system-like font? This also raises the question of whether Windows and Linux are targets for v1 at all. Several fallbacks (R15, R20, R22, the Linux file dialog) only matter if they are.
3. **Zoom (10 §10.2 #7):** dropping ⌘+ / ⌘− / ⌘0 is the one user-visible shortcut removal. OK?
4. **S1 consequences:** custom themes and theme picks (Electron localStorage) are lost on switching. Is a one-time import from Electron's LevelDB wanted (20 N3, 40 note 12)?
5. **Second ⌘F (31 note 10):** a no-op, or should it fall back to anything?
6. **The PR markdown deviations (70 D7-R53/R54):** alerts, `<details>`, video and badges. Acceptable for v1, or should rune-kit wishes be filed for alerts and disclosure?

Internal (no user input needed; the plan agent should carry them):
- D7 should confirm that `review_card` is mounted once at D1's root.
- D5-WP9a must run before any D7 or D8 composer WP.
- The 05 log's S13 wording (`body`) is superseded by contracts note 7 (`body_md` + raw `body`).

## I. Plan §10 review (04-implementation-plan.md)

- **G1 confirmed + applied.** Three placements break crate cycles:
  - `hunk_text` goes to `sloppy-diff/src/hunk_text.rs` (D5-WP1).
  - `pr_context`, `pr_context_of`, `untrusted` and `cut` go to `sloppy-gh/src/pr_context.rs` (D5-WP2).
  - `list_worktrees` and `main_checkout` go to `sloppy-git/src/worktrees.rs` (D8-WP3). `list_worktrees` moves too, because `main_checkout` is defined in terms of it.

  The spec crates re-export them. Edited: 00, 02 §10.2, 30, 40, 50, 60, 70 and 80. D6's own `main_checkout` (the `--git-common-dir` form) is a different, D6-private function and is now labelled as such.
- **G2–G5 confirmed + applied:**
  - G2: `path.rs` belongs to D3a-WP2.
  - G3: all of `whole.rs` belongs to D3a-WP7.
  - G4: all of `find.rs` belongs to D3b-WP6.
  - G5: the hunks.ts and span.ts goldens run in C-WP3; `with_picked` / `split_picked` stay in D5-WP1.
- **Plan §2.3 vs §E:** they match. Every kept crate is present, every rejected crate is absent, and D4 has no `libc`. One nit: `scraper` says "latest". P0 should pin it like the rest.
