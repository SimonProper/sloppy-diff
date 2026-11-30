# 04 — Implementation plan

Inputs: 00, 02, 03 (in full), 05, 90, and §2/§3/§4/§9/§11 of every domain spec. Nothing here changes a spec. Wherever this plan has to decide something that the specs leave open or contradict, it says so in §10 ("Planning decisions") so the integrator can confirm it.

**Numbers.**
- 97 scheduled WPs:
  - P0;
  - 7 spikes;
  - 8 skeleton WPs;
  - 80 domain WPs;
  - X-PKG.
- D5-WP11 is optional and not scheduled.
- 7 waves (W0–W6), then integration wave W7, in which milestones M1–M8 are checked in order.
- Critical path: **P0 → C-WP2 → D3a-WP2 → D3b-WP1 → D3b-WP2 → D3b-WP3 → D7-WP8**. That is 7 WPs and about 9.6k LOC.
- The twin path is P0 → C-WP3 → C-WP4 → C-WP8 → D1-WP4 → D1-WP5 → D1-WP8.

Max parallelism per wave:

| W0 | W1 | W2 | W3 | W4 | W5 | W6 |
|---|---|---|---|---|---|---|
| 8 | 15 | 21 | 17 | 18 | 9 | 9 |

User decisions U2–U6 (05) are applied throughout. v1 is macOS only, and the Windows/Linux sub-tasks sit in the §9 post-v1 bucket, outside the waves.

Path shorthand used below: `core:` = `crates/sloppy-core/`, `git:` `diff:` `ai:` `ask:` `lsp:` `gh:` `agents:` likewise, `app:` = `crates/sloppy-app/src/`, `ui:` = `crates/sloppy-app/src/ui/`. Source tree for copies and Node checks: `<old-app>` (working tree).

---

## 1. Ground rules (every WP)

1. **One owner per file.**
   - The WP table (§5) lists the **final** owner of every file.
   - Phase 0 and the W1 skeleton WPs *create* files as stubs and then hand them over. At any moment exactly one WP may edit a file.
   - Each `.rs` file starts with `//! owner: <WP-ID> — <spec § / R range>`.
2. **Frozen wiring files.** P0 or the skeleton WPs write these. After W1 only the integrator (INT) edits them:
   - every `Cargo.toml` and `rust-toolchain.toml`;
   - every `lib.rs`;
   - every `fake.rs` and `fake/`;
   - `core:src/types/mod.rs`;
   - `app:{lib.rs, state.rs, scenes.rs, testing.rs}`;
   - `ui:mod.rs` and `ui:stub.rs`;
   - every `ui:<domain>/mod.rs` whose folder is shared by several WPs;
   - `ui:ask/editor/mod.rs` and `ui:chat/mod.rs`;
   - `scripts/ci.sh`.

   A `mod.rs` inside a folder owned by a single WP belongs to that WP, for example `gh:src/markdown/mod.rs` → D7-WP2.
3. **Relocations.** Some specs put real code into a wiring file. That code moves to a named file:

   | Spec location | Moves to | Owner |
   |---|---|---|
   | sloppy-git `lib.rs` (git(), reads) | `git:src/{run,reads}.rs` | D3a-WP1 |
   | sloppy-core `lib.rs` (init, spawn, Live) | `core:src/runtime.rs` | P0 |
   | sloppy-ask `lib.rs` (public API) | `ask:src/api.rs` | D5-WP2 |
   | sloppy-agents `lib.rs` (API, `Agents` service) | `agents:src/api.rs` | D8-WP5 |
   | sloppy-lsp `lib.rs` (global state) | statics in the module that uses them | D6-WP2 / WP5 |
   | `ui/diff/mod.rs` (DiffViewState) | `ui:diff/view_state.rs` | D3b-WP1 |
   | `ui/visual/mod.rs` (t(), begin_frame) | `ui:visual/current.rs` | D2-WP2 |
   | `ui/pr/mod.rs` (PrUi, dispatch) | `ui:pr/state.rs` | D7-WP7 |

4. **Crate DAG, with two cycles broken (§10 G1).**
   - The DAG: `core ← git ← diff ← {lsp, gh} ← ai ← ask ← agents ← app`. In addition, `ask` depends on `lsp`, and `agents` depends on `gh`.
   - Moved fns keep their spec owner, and the spec's crate re-exports them so spec paths keep working:
     - `hunk_text` → `diff:src/hunk_text.rs` (D5-WP1), re-exported by `sloppy_ask`;
     - `pr_context`, `pr_context_of`, `untrusted`, `cut` → `gh:src/pr_context.rs` (D5-WP2), re-exported by `sloppy_ask`;
     - `list_worktrees` + `main_checkout` (with D8's run settings) → `git:src/worktrees.rs` (D8-WP3), re-exported by `sloppy_agents`. D6's `--git-common-dir` `main_checkout` is a separate D6-private fn (03 §I).
5. **Dependencies are frozen.** P0 declares every third-party dependency (§2.3). A WP that needs a new one files a gap (rule 8).
6. **Tests.**
   - Unit tests go inline in owned files.
   - Integration tests go in `<crate>/tests/<wp-id-lowercase>_<topic>.rs`, for example `diff/tests/d3a_wp2_parse.rs`, and are owned by that WP.
   - Milestone tests are `app/tests/mN_*.rs` (INT).
7. **Signatures are frozen after W1.** The §3 API that the skeletons write is the contract. Changing a public signature is a gap, not an edit.
8. **Gaps.** Append to `gaps/<WP-ID>.md`, which the WP owns, and message the lead. Work around the gap locally with a private helper or a `// GAP(<id>)` stub. Never edit another WP's file. INT triages gaps at each wave boundary.
9. **Branches and merges.**
   - Each WP works on branch `wp/<id>`.
   - Before merging: rebase on `main`, `scripts/ci.sh` is green, and INT checks that the diff only touches owned files.
   - A WP starts as soon as its hard dependencies are merged. Waves are for planning, not barriers.

---

## 2. Phase 0: bootstrap (one agent, W0, ~3.3k LOC)

P0 absorbs **C-WP1** (the bodies of error/env/paths/json/serde_util/runtime/Live/log/timing/chunk) and the **D3a skeleton** (the sloppy-git and sloppy-diff §3 API with fakes), because everything depends on them.

### 2.1 Layout

```
Cargo.toml                 [workspace] members = ["crates/*"], exclude = ["spikes"]; edition 2024; [workspace.dependencies]; [workspace.lints.rust] dead_code/unused_variables = "allow" (X-PKG flips to warn)
rust-toolchain.toml        channel = "1.99.1"   (Rune's pin, 90 §1)
crates/sloppy-{core,git,diff,ai,ask,lsp,gh,agents,app}/
tools/                     node scripts (owners: P0 fixture dump, D2-WP1, D3a-WP3)
resources/                 debug resources_dir (02 §8.1); lsp/ filled by X-PKG
spikes/                    standalone cargo projects, NOT workspace members
gaps/                      per-WP gap notes
scripts/ci.sh
```

P0 creates **every file named in every spec §2** (after the §1 relocations), with `mod` wiring and an owner header. The bodies are empty, except where the file is P0's own.

### 2.2 Crate dependencies (internal)

| Crate | Depends on |
|---|---|
| sloppy-core | — (no Rune) |
| sloppy-git | core (+ `testing` feature: tempfile) |
| sloppy-diff | core, git |
| sloppy-lsp | core, git, diff |
| sloppy-gh | core, git, diff |
| sloppy-ai | core, git, diff, gh |
| sloppy-ask | core, git, diff, ai, lsp, gh |
| sloppy-agents | core, git, gh, ask |
| sloppy-app | all + rune, rune-kit, rune-motion |

Dev-dependencies: `sloppy-git = { features = ["testing"] }` and `sloppy-diff = { features = ["testing"] }` wherever fixtures are used.

### 2.3 Third-party dependencies (deduped from 03 §E; one version workspace-wide)

Rule: P0 resolves each requirement to the newest compatible release. For crates that Rune also links (pulldown-cmark, resvg), use exactly the version in Rune's `Cargo.lock` at the pinned rev.

| Crate | Req | Features | Crates |
|---|---|---|---|
| rune, rune-kit, rune-motion | git `https://github.com/anomalyco/rune`, rev `bca47138e9c31a7870a79272ee2523b592b1248d` | rune: default + `native-file-dialog`; rune-kit: `markdown` | app |
| tokio | 1 | rt-multi-thread, process, io-util, fs, time, sync, macros, signal | core, git, diff, ai, ask, lsp, gh, agents, app |
| tokio-util | 0.7 | — (CancellationToken) | core, ai, ask, lsp |
| futures | 0.3 | | core, git, diff, ai, lsp, app |
| async-stream | 0.3 | | core |
| serde / serde_json | 1 / 1 | derive / **preserve_order** | all |
| thiserror | 2 | | core |
| regex | 1 | | core, diff, ai, ask, lsp, gh |
| icu_collator | 2 | compiled data | core |
| indexmap | 2 | serde | core, lsp, gh, agents |
| chrono | 0.4 | serde | core, ai |
| dirs | 6 | | core |
| uuid | 1 | v4 | core, agents |
| rand | 0.9 | | core, agents |
| libc | 0.2 | (unix) | core, agents |
| form_urlencoded | 1 | | app (nav) |
| tempfile | 3 | | git (`testing`), ai |
| pathdiff | 0.2 | | ai, lsp |
| url | 2 | | lsp |
| which | 8 | | lsp |
| pulldown-cmark | 0.13 (= rune-kit's) | `default-features = false`, `html` | ask, gh, app |
| scraper | =0.23.1 (exact) | | gh |
| reqwest | 0.12 | `default-features = false`, `rustls-tls` | gh |
| notify | 8 | | agents |
| portable-pty | 0.9 | | agents |
| alacritty_terminal | 0.25 | | app |
| csscolorparser | 0.7 | | app |
| resvg | = Rune's (0.45) | | app |

The rejected crates are listed in 03 §E. `unicode-segmentation` is added only if D5-WP11 is ever scheduled.

### 2.4 sloppy-core

- **C-WP1 fully implemented:**
  - `error.rs` (C-R6, C-R7);
  - `env.rs` (C-R1, C-R2: `var`, `override_var`, `test_lock`, `login_env`, `init_for_tests`);
  - `paths.rs` (§8.1, C-R4, S2 slug quirk);
  - `json.rs` (C-R15, C-R16, C-R23);
  - `serde_util.rs`;
  - `runtime.rs` (`init`, `spawn`, `Live`, `live_result`);
  - `log.rs` (C-R8);
  - `timing.rs` (C-R9);
  - `chunk.rs`.

  Tests: 02 §12 `ProcessError`, `Error`, `path_slug`, `env`, `log`, `Timing`, `chunk`.
- **Every shared type of 02 §3.0–3.11 compiles.** That covers fields, serde attributes as written, `Default` where the spec gives one, and the 100 `TokenType` variants in 30 §5 order. Every helper fn has its signature with a `todo!()` body.

  C-WP3 and C-WP4 then own `types/*.rs`, finish the helpers and fix serde with round-trip fixtures.
- `js.rs`, `linkify.rs`, `process.rs`, `prefs.rs` and `cache.rs` get their 02 §10/§11 signatures with `todo!()` bodies. C-WP2 and C-WP5–7 own them.

### 2.5 sloppy-git / sloppy-diff skeleton

- **The API.** Every 30 §3 fn, plus `path`, `whole`, `hunk_text` and `worktrees` (`list_worktrees`, `main_checkout`), gets its exact signature with a `todo!()` body.
- **lib.rs** re-exports the types (always) and the API through an explicit two-list switch:

  ```rust
  #[cfg(not(feature = "fake"))] pub use crate::reads::{repo_root, read_diff, /* … */};
  #[cfg(feature = "fake")]      pub use crate::fake::{repo_root, read_diff, /* … */};
  ```

- **The fakes** (§4):
  - `git:assets/fixture/main..change.diff`, generated once by P0 by running the Fixture;
  - `diff:src/fake/files.json`, a hand-written `Vec<DiffFile>` with 2 files, 3 hunks and tokens on.
- **The highlight tree.** `highlight/mod.rs` contains `pub(crate) mod tp; pub mod token;`. `highlight/tp/mod.rs` exists but is empty, so D3a-WP3 can start in W1.

### 2.6 sloppy-app skeleton

- **`main.rs`:**
  - builds the tokio runtime;
  - calls `sloppy_core::init`;
  - runs `rune::App` on an `AppSpec` whose view is `ui::stub::placeholder("App")`;
  - reads `REPO`.

  D1-WP4 owns `main.rs` afterwards.
- **`state.rs`:** `pub struct AppState`, composed of one sub-struct per domain:

  | Field | Type |
  |---|---|
  | `shell` | `ui::shell::Shell` |
  | `page` | `PageState` |
  | `theme` | `ui::visual::ThemeStore` |
  | `diff` | `ui::diff::DiffViewState` |
  | `file_list` | `FileListState` |
  | `guide` | `ui::guide::GuideUi` |
  | `threads` | `ui::ask::Threads` |
  | `map` | `ui::map::MapUi` |
  | `pr` | `ui::pr::PrUi` |
  | `agents` | `ui::agents::AgentsUi` |
  | `modal_depth` | `u32` |
  | `vim_keys` | `bool` |

  Each sub-type starts as an empty `#[derive(Default)]` struct in its domain folder. **Domains add fields only to their own sub-struct.**
- **`ui/stub.rs`:** `placeholder(name) -> El`, a bordered box showing the name.
- **`bridge.rs` and `nav.rs`:** 02 §4.2 and §5 signatures with `todo!()` bodies. They are owned by C-WP9 and C-WP8.
- **`scenes.rs`:** an empty scene registry (INT).

### 2.7 Test harness

- **`sloppy_git::testing`** (feature `testing`) is fully implemented per 30 §9.1:
  - `ISOLATED`;
  - `TestRepo` (`new`, `git`, `at`, `commit`, `sha`, `graph()`);
  - `Fixture` (`create`, `root`, `write`, `commit`);
  - `BEFORE` / `AFTER` from the copied assets.

  `sha` calls `git rev-parse --short=12 --verify <rev>^{commit}` directly, so it doesn't wait for D3a-WP1.

  Smoke test: `Fixture::create()` gives a `change` branch with the 5 paths.
- **`sloppy_app::testing::Headless`** (`cfg(any(test, feature = "testing"))`) wraps `rune::Runtime::new(state, view, size, env)` with a virtual clock and provides:
  - `key(chord)`, `click(key)`, `type_text(s)`, `scroll(key, dy)`;
  - `tree() -> serde_json::Value`, plus `find_text` / `find_key`;
  - `settle()`, which runs the runtime and frames until `Bridge::pending() == 0`. This is C-WP9's test hook (§10 G8).

  **P0 must verify:**
  1. whether `Runtime` accepts injected input;
  2. whether `--script` / `--tree` wait for queued `AppHandle::update`s.

  If (1) fails, `Headless` drives the binary with `--script` / `--tree` instead. Record both answers in `spikes/p0/RESULT.md`.
- The stub-CLI helpers stay with their domains: D4-WP1 (`ai:tests/support/`) and D8-WP1.

### 2.8 CI (`scripts/ci.sh`; macOS runner only, U2)

```sh
cargo fmt --all --check
cargo build --workspace --all-targets
cargo build -p sloppy-app --features fake            # stub/fake surface must compile
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p sloppy-app --features fake -- -D warnings
cargo test --workspace                               # never --all-features: it would turn fakes on under real tests
```

Tests that need `git` assume it is on PATH. Tests that need `node` (corpus regeneration, M6) are `#[ignore]` unless `NODE_BIN` and the bundled servers are present. Generated files are committed.

### 2.9 Verbatim and derived assets (every source → target in the specs)

**Copied byte-for-byte by P0:**

| Source (guided-diff) | Target | Spec |
|---|---|---|
| `src/lib/server/testing/fixture.ts` `BEFORE` / `AFTER`. Dumped with `tools/dump-fixture.mjs`: import the module and write each value, with template literals evaluated. | `git:assets/fixture/{before,after}/<path>`, embedded in this key order: `src/cart.ts, src/format.ts, src/label.ts, NOTES.txt, src/util.ts` | 30 §9 |
| `src/lib/themes/nextstep.custom.css` | `crates/sloppy-app/assets/themes/nextstep.custom.css` | 20 §8 |
| `src/lib/themes/solaris-cde.custom.css` | `crates/sloppy-app/assets/themes/solaris-cde.custom.css` | 20 §8 |
| `src/routes/theme/+page.server.ts`: the `SAMPLE` literal, from `diff --git` (line 6, after the backtick) through the newline ending line 30, with literal tabs | `crates/sloppy-app/assets/theme/sample.diff` | 20 §8 |
| `src/lib/hairline/kernel.js`, `sorter.js` | `crates/sloppy-app/assets/hairline/` (reference only) | 20 §8 |
| `electron/icon.svg`, `electron/icon.png`, `electron/icon.icns`, `src/lib/assets/favicon.svg` | `crates/sloppy-app/assets/icon/` | 20 §8 |
| `src/lib/server/gh.ts` lines 84–140: the text between the backticks of `const QUERY` | `gh:assets/pull_request.graphql` | 70 §8.1 |
| `src/lib/server/testing/pr.json` | `gh:tests/fixtures/pr.json` | 70 §8.1 |

**Generated by the owning WP:**

| Asset | Target | Owner |
|---|---|---|
| `themes.ts` + `@twinkleplop/theme-github` tokens | `crates/sloppy-app/assets/themes/themes.json`, made by `tools/gen-themes-json.mjs` (20 §8 script). Must match SHA-256 `ab7caf13…ce7c`, 25 464 bytes. | D2-WP1 |
| `@twinkleplop/<lang>` raw grammars (15) + `cpp.ts` | `diff:assets/twinkleplop/<lang>.json`, made by `tools/dump-twinkleplop.mjs` | D3a-WP3 |
| Conformance corpus | `diff:tests/corpus/<lang>.json`, made by `tools/twinkleplop-corpus.mjs` | D3a-WP3 |
| `cpp.test.ts` rows | `diff:tests/cpp.rs` (port) | D3a-WP3 |
| The 20 §7.9 icon table | `crates/sloppy-app/assets/icons/<name>.svg` | D2-WP3 |
| npm pins (60 §8) | `lsp:assets/lsp/{package.json,package-lock.json}` | D6-WP3 |

**Written byte-exact from spec text:**

| Text | Target | Owner |
|---|---|---|
| 40 App. A | `ai:assets/guide-prompt.txt` (no trailing newline) | D4-WP4 |
| 40 App. C | `GUIDE_SCHEMA` const | D4-WP4 |
| 50 §6.4 prompt blocks | `ask:assets/prompts/<name>.txt` | D5-WP2 |

### 2.10 Done when

1. `scripts/ci.sh` is green.
2. `cargo run -p sloppy-app` opens a window, and `--tree` dumps it.
3. The C-WP1 tests and the fixture smoke test pass.
4. Every §2 file exists with an owner header.
5. `spikes/p0/RESULT.md` answers the two `Headless` questions.

---

## 3. Spikes (W0, parallel with P0, time-boxed)

Each spike is a standalone cargo project in `spikes/<id>/` on the pinned rev. It produces `RESULT.md` with YES/NO per question, evidence (`--tree` JSON or PNG) and the path chosen. **When the time box runs out without an answer, the fallback is taken.**

| ID | Box | Questions (03 §F) | Gates | Fallback if NO |
|---|---|---|---|---|
| **D5-WP9a** editor | 1 d | R1: do size/weight `.decorations` spans reflow (line heights, caret, wrap)? Do `replace_text` / `set_blocks` create undo steps? R2: is there a history-boundary API? | D5-WP9 → D5-WP10, D7-WP8, D8-WP9 | Headings stay plain (D5-R108). Multi-step undo is accepted. D5-WP11 only if the product is blocked. |
| **SP-CANVAS** | 0.5 d | S10: do 500 edge `Shape`s under `live_offset` + `live_scale` hold 60 fps? R17: wheel line-delta units; Grab/Grabbing cursors; can a press on a box's non-button area reach the canvas `on_drag`? | D6-WP7 | ×40 line deltas; default cursor; drags start only from empty canvas, lines and bands |
| **SP-MD** | 0.5 d | R3 (moved from WP9a, §10 G7): kit Markdown `&lt;` vs `\<`. R4: strikethrough, task items without `on_task`, image placeholder reflow. R5: GIF/WebP in `ImageCache`. | D5-WP5, D7-WP5 | Switch the escape in the pre-pass; accept kit behaviour; GIF/WebP show as failed |
| **SP-POP** | 0.5 d | R6: does a scroll alone re-run the view? Does `anchor_rect` + `.absolute` follow sticky or scrolled triggers? | D2-WP3 (popovers), D7-WP8 | The scroll handler requests a re-run while a card or popover is open |
| **SP-ROWS** | 0.5 d | R7: `sticky_left` with a non-zero inset. R8: rounded `bg` on `rich` spans. R9: `Pixels` repeat. R11: does `on_visible_rows` fire on a height change without a scroll? | D3b-WP2, D1-WP9, D4-WP7a | Column-wide frame + `sticky_left(0)`; square corners; clipped diagonal canvas; the host recomputes in the handler that changed the height |
| **SP-VIS** | 0.5 d | R12: text skew. ~~R13: `Kit::from_palette` field names~~ (cancelled, 20 §10). R14: more than 4 shadows. R15 (macOS part only, U2): `Family::Named("System Font")`, greyscale AA. R16: rotation `LoopSpec` on non-icons. | D2-WP3 (→ D4-WP6) | Unskewed; per-field overrides; overlay children; Inter / default AA; icon quads |
| **SP-TERM** | 0.5 d | R19: `KeyEvent` text and IME commit field names (read the Rune source first). R18: does `group_opacity` react to focus? | D8-WP7, D8-WP10 | (R19 has no fallback, so this spike must answer it); hover-only buttons always shown at low opacity |

The rest of 03 §F needs no spike:
- **R10:** option A is chosen.
- **R20, R22:** Linux/Windows only, so post-v1 (U2, §9 PV4, PV7).
- **R21:** D3a-WP3's first task is to check the upstream TS.
- **R23:** I13 (§5).
- **R24:** handled by the rev pin plus domain-local wrappers.

---

## 4. Stub strategy (W1)

- **Backend fakes.** Every backend crate (git, diff, ai, ask, lsp, gh, agents, plus `app::{page, repos}`) gets a `fake` feature:
  - `lib.rs` switches its *API fns* (never the types) between `real` and `fake::*` with explicit name lists (§2.5), so a missing fake fails to compile.
  - Fakes:
    - do no IO and spawn no processes;
    - return contract types, built from `fake/*.json` or the P0 fixture diff;
    - make live fns emit a scripted sequence with `tokio::time::sleep`, for example `follow_answer` → 5 growing `Answer`s 120 ms apart; `follow_session` → items then idle; `watch_terminal` → `Data("$ ")` then nothing; `load_page` → `Page`, `Diff`, `Fresh`.
- **The app flag.** `sloppy-app/fake` turns on every crate's `fake`. Running `cargo run -p sloppy-app --features fake` must never reach a `todo!()`.
- **UI stubs.** Every 3.x view fn returns `ui::stub::placeholder("<name>")` until its owner lands. Every state type and lens signature is real from W1, so mounting WPs (D1-WP8, D5-WP7, D8-WP9) compile against the final API.
- **Ownership.** Skeleton WPs own `fake.rs` / `fake/` permanently; INT owns them after W1. Real WPs never touch fakes. If a real WP finds a fake that lies about the contract, it files a gap.
- **Skeleton WPs (W1, ~0.5 d each).** Each **creates** the §3 surface in every file of its domain, then hands each file to its §5 owner.

  | WP | Creates (then hands over) | LOC |
  |---|---|---|
  | D1-WP0 | `app:{page,repos}.rs` (+ fake `load_page`), `ui:shell/**` | 400 |
  | D2-WP0 | `ui:visual/**` (incl. the full `Theme` struct of 20 §5.1 and `Theme::light()` as the `t()` stub) | 350 |
  | D3b-WP0 | `ui:diff/**` (the `RowIndex` / `DiffHost` traits, the `FileDiff` builder) | 350 |
  | D4-WP0 | `ai:src/**` (except `guide/` internals) + fake, `ui:guide/**` (the `AgentEvent` type is real) | 350 |
  | D5-WP0 | `ask:src/**` + fake, `ui:ask/**`, `ui:chat/**` (the `EditorState` / `editor()` / `ask_field()` API of 50 §3.2) | 450 |
  | D6-WP0 | `lsp:src/**` + fake, `ui:map/**` | 300 |
  | D7-WP0 | `gh:src/**` + fake, `ui:pr/**` (`PrUi` composed of per-file sub-structs) | 400 |
  | D8-WP0 | `agents:src/**` + fake, `ui:agents/**` | 450 |

  **Done when:** `cargo build -p sloppy-app --features fake` passes; every §3 item exists with the exact signature; and M0 passes.

---

## 5. Work packages

**Generic definition of done** (applies to every row):
1. The listed goldens are ported **first**, as failing tests, and then pass.
2. `scripts/ci.sh` is green.
3. No `todo!()` is left in owned files.
4. The fake build still compiles.
5. User-facing strings are copied verbatim from the spec.
6. Deviations are only those listed in 03 §G (U3 makes the PR Markdown ones final).
7. macOS only (U2): skip post-v1 items (§9).
8. Gaps are filed.

UI WPs also need one `Headless` test per state the spec's §7 lists (loading/empty/error/…), asserting on tree text or keys.

**UNV** = I13 goldens that are UNVERIFIED: the first task is to run that case against the Node source (or confirm it by inspection) and correct the expectation. **NEW** = derived goldens with no old test: confirm by inspection or a Node run where one exists.

### C (02-contracts)

| ID | Title | Owns | LOC | Hard deps | Soft (stub OK) | Read | Goldens | W |
|---|---|---|---|---|---|---|---|---|
| C-WP2 | JS helpers, linkify | `core:src/{js,linkify}.rs` | 450 | P0 | — | 02 C-R24, §6 "JS-semantics" | 02 §12 `js`, linkify | 1 |
| C-WP3 | Types A + helpers | `core:src/types/{highlight,diff,refs,repos,ask,guide,provider}.rs` | 1300 | P0 | — | 02 §3.0–3.4, §3.8, C-R20; 30 §5 | 02 §12 `same_sha`, `time_ago`, `repo_name`, `branch_scope`, `check_scope`, hunk ids, hunks.ts, span.ts, `order_sections`, `role_of`, round-trips (A); 30 §9.4 T-HUNK; 50 §9.9 span rows | 1 |
| C-WP4 | Types B | `core:src/types/{pr,map,agents,page,results,theme}.rs` | 900 | C-WP3 | — | 02 §3.5–3.7, §3.9–3.11 | 02 §12 `next_mode`, `check_model`, `check_effort`, `modes`, round-trips (B) | 2 |
| C-WP5 | process | `core:src/process.rs` | 500 | P0 | — | 02 §11, C-R18, C-R19 | 02 §12 `process` | 1 |
| C-WP6 | Prefs | `core:src/prefs.rs` | 350 | P0 | — | C-R13, C-R14, §8.3; 20 N4 | 02 §12 `Prefs` | 1 |
| C-WP7 | cache | `core:src/cache.rs` | 400 | P0 | — | C-R21, C-R22, §6 "Async semantics" | 02 §12 cache (11 cases) | 1 |
| C-WP8 | nav | `app:nav.rs` | 300 | C-WP3, C-WP4, C-WP6 | — | 02 §5, C-R10–R12 | 02 §12 `Location`, `DiffRequest::from_location` | 3 |
| C-WP9 | bridge | `app:bridge.rs` | 450 | P0 | — | 02 §4.1–4.2; 90 §3 "Background work" | stale query dropped; `live` newest-only; `every` keeps order; drop cancels; `pending()` hook | 1 |

### D3a (30-diff-engine)

| ID | Title | Owns | LOC | Hard deps | Soft | Read | Goldens | W |
|---|---|---|---|---|---|---|---|---|
| D3a-WP1 | sloppy-git reads | `git:src/{run,reads,branch_base}.rs` | 1200 | C-WP5 | — | 30 §6.1–6.3 R1–R33; 02 C-R19 | 30 §9.2 T-GIT-1..29 | 2 |
| D3a-WP2 | diff model | `diff:src/{parse,split,tree,path,hunks}.rs` (`hunks.rs` only re-exports core) | 900 | C-WP2 | — | 30 §6.4–6.5 R40–R55 (not whole), C-R20; 31 path.ts R1–R2 | 30 §9.3 T-PARSE-*, §9.4 T-SPLIT, T-TREE; 31 §9 `split_path`, `is_generated` | 2 |
| D3a-WP3 | twinkleplop lexer | `diff:src/highlight/tp/{mod,compile,vm,grammar}.rs`, `tools/twinkleplop/*.mjs`, `diff:assets/twinkleplop/`, `diff:tests/{corpus/,cpp.rs}` | 1500 | P0 | — | 30 §6.6 R60–R69, Q3; S8 | the `lexed` corpus for all 16 languages; T-CPP-1, T-CPP-3. First task: R21 upstream check. | 1 |
| D3a-WP4 | reclassifier runtime + 9 languages | `diff:src/highlight/tp/reclass/**`, `tp/lang/{mod,cpp,json,toml,html,svelte,markdown,yaml,sql,bash}.rs` (creates identity stubs for WP5/6's files) | 1500 | D3a-WP3 | — | 30 §6.6 | the `final` corpus for those 9; T-CPP-2 | 2 |
| D3a-WP5 | JS-family reclassifiers | `tp/lang/{javascript,typescript,tsx}.rs` | 1500 | D3a-WP4 | — | 30 §6.6 | `final` js/ts/tsx | 3 |
| D3a-WP6 | other reclassifiers | `tp/lang/{python,rust,go,css}.rs` | 1000 | D3a-WP4 | — | 30 §6.6 | `final` py/rust/go/css | 3 |
| D3a-WP7 | highlight API + whole file | `diff:src/highlight/{mod,token}.rs`, `diff:src/whole.rs` | 500 | D3a-WP1, WP2, WP3 | D3a-WP4 (the lexer-only stopgap, §6.6 rule 6) | 30 §6.5 (whole), §6.6 | 30 §9.5 T-HL-*, §9.4 T-WHOLE-1..4 | 3 |
| D3a-WP8 | annotate + `testing::run` | `diff:src/{annotate,testing}.rs` | 500 | D3a-WP1, WP2, WP7 | D3a-WP4 (T-ANN-14 stays `#[ignore]` until it lands) | 30 §6.7 R70–R78 | 30 §9.6 T-ANN-1..26 | 4 |

### D3b (31-diff-viewer)

| ID | Title | Owns | LOC | Hard deps | Soft | Read | Goldens | W |
|---|---|---|---|---|---|---|---|---|
| D3b-WP1 | core model | `ui:diff/{view_state,folds,column,model}.rs` | 900 | D3b-WP0, D3a-WP2, C-WP3, C-WP6 | — | 31 §3, §5, R3, R12–R16, R21–R32 | 31 §9 folds, `shown_keys`, mark merge, `page_column`, estimate, `expand_tabs` (NEW) | 3 |
| D3b-WP2 | row renderer | `ui:diff/rows.rs` | 1300 | D3b-WP1, SP-ROWS | D2-WP1, D3a-WP7 | 31 R12–R16, R46–R49, R69–R72, the colour-state table, §7 | Headless rows per `LineKind` × layout | 4 |
| D3b-WP3 | FileDiff container | `ui:diff/file_diff.rs` | 1200 | D3b-WP2 | D7-WP4, D1-WP9 | 31 R4–R11, R17–R34, R50–R52; 10 §6.15 | Headless header states, whole-file expand on the Fixture | 5 |
| D3b-WP4 | selection layer, `RowIndex` | `ui:diff/select.rs` | 900 | D3b-WP3 | D5-WP3 | 31 R35–R45, R73; 02 §4.4 | 31 §9 offer position (NEW) | 6 |
| D3b-WP5 | FileList | `ui:diff/file_list.rs` | 500 | D3b-WP1 | D2-WP3 | 31 R62–R66 | Headless tree/flat views | 4 |
| D3b-WP6 | Find | `ui:diff/{find,find_bar}.rs` | 400 | D3b-WP3 | — | 31 R50, R53–R59, note 10 (second ⌘F = no-op, U6) | 31 §9 `occurrences` | 6 |
| D3b-WP7 | toolbars, skeleton, DiffRows | `ui:diff/{toolbar,skeleton,diff_rows}.rs` | 500 | D3b-WP2 | D2-WP3, D1-WP6 | 31 R60–R61, R67–R68 | Headless | 5 |

### D2 (20-visual)

| ID | Title | Owns | LOC | Hard deps | Soft | Read | Goldens | W |
|---|---|---|---|---|---|---|---|---|
| D2-WP1 | token engine | `ui:visual/{css,theme}.rs`, `assets/themes/themes.json`, `tools/gen-themes-json.mjs` | 1200 | D2-WP0 | — | 20 §5.1, §6.1–6.6, §6.8–6.9, §8 | 20 §9.1, §9.4 (NEW); themes.json SHA | 2 |
| D2-WP2 | theme store | `ui:visual/{store,current}.rs` | 450 | D2-WP1, C-WP6 | — | 20 §6.7 R7–R22 | 20 §9.2 | 3 |
| D2-WP3 | primitives, icons, type, motion | `ui:visual/{primitives/**,icons,type_,motion}.rs`, `assets/icons/*.svg` | 1400 | D2-WP0, SP-VIS, SP-POP | D2-WP1 | 20 §7.1–7.6, §7.9, §7.12, §7.15, R35–R38 | 20 §9.6 (NEW) | 2 |
| D2-WP4 | ThemeToggle | `ui:visual/toggle.rs` | 200 | D2-WP2, WP3 | — | 20 §7.7 | Headless | 4 |
| D2-WP5 | theme editor (`/theme`) | `ui:visual/editor/**` | 900 | D2-WP2, WP3, D3a-WP8, D3b-WP3 | — | 20 §6.10 R25–R34, §7.8 | 20 §9.3, §9.5 (NEW) | 6 |
| D2-WP6 | animations | `ui:visual/anim/**` | 1100 | D2-WP0 | D2-WP1 | 20 §7.10–7.11 | 20 §9.7 (NEW) | 2 |

### D1 (10-shell)

| ID | Title | Owns | LOC | Hard deps | Soft | Read | Goldens | W |
|---|---|---|---|---|---|---|---|---|
| D1-WP2 | repos | `app:repos.rs` | 300 | D1-WP0, C-WP7 | D3a-WP1 | 10 §6.6 | 10 §9.3 | 2 |
| D1-WP3 | `load_page` | `app:page.rs` | 750 | D1-WP0, C-WP7, C-WP8, D3a-WP1, WP2 | D3a-WP7/8, D4-WP4, D5-WP1, D7-WP1, D8-WP3 | 10 §6.3 R20–R42; 02 C-R10–R12 | 10 §9.1; §9.6 `url()` (NEW) | 4 |
| D1-WP4 | startup, router, reload | `app:main.rs`, `ui:shell/{router,menu,slow,keys}.rs` | 650 | D1-WP0, C-WP8, C-WP9 | D1-WP3 | 10 §6.1–6.2 R1–R19, R60–R61; 02 §4.3 | 10 §9.6 Reload (NEW) | 4 |
| D1-WP5 | places + WorktreeStrip | `ui:shell/{places,strip}.rs` | 1000 | D1-WP4 | D2-WP3, D8-WP4, D7-WP3 | 10 §6.7, §6.10 R94–R103, §7.2 | 10 §9.4 | 5 |
| D1-WP6 | SidebarLayout, ResizeHandle | `ui:shell/{sidebar,resize}.rs` | 850 | D1-WP0, D3b-WP1 | D2-WP3 | 10 §6.12–6.13 R111–R123, §7.5 | the D1-R118 consistency test | 4 |
| D1-WP7 | pickers, list_nav, ScrollSpy | `ui:shell/{pickers/**,list_nav,scroll_spy}.rs` | 1000 | D1-WP2 | D2-WP3 | 10 §6.11 R104–R110, §6.14 R124–R130 | 10 §9.5 | 3 |
| D1-WP8 | page orchestrator | `ui:shell/page.rs` | 1300 | D1-WP3, WP4, WP5, WP6, WP7 | every component in 10 §11's seam table | 10 §6.8–6.9 R59–R93, §7.1, §7.3–7.4, §7.10; I11 | Headless key routing, body selection | 6 |
| D1-WP9 | files-page host | `ui:shell/files_host.rs` | 600 | D1-WP6, D3b-WP3, SP-ROWS | D1-WP8 | 10 §6.15 R131–R138; 31 note 12 | Headless scroll spy, overlay header | 6 |

### D4 (40-ai-guides)

D4-WP5 does not exist (explainers, U1).

| ID | Title | Owns | LOC | Hard deps | Soft | Read | Goldens | W |
|---|---|---|---|---|---|---|---|---|
| D4-WP1 | runner core + Claude | `ai:src/{provider,agent,claude}.rs`, `ai:tests/support/**` (stub CLI) | 900 | D4-WP0, C-WP5 | — | 40 §6.1–6.3 R1–R20, R73 | 40 §9.2 L1–L9 (**UNV** L3–L9), §9.3 | 2 |
| D4-WP2 | Codex runner | `ai:src/codex.rs` | 650 | D4-WP0, C-WP5 | D4-WP1 | 40 §6.4 R21–R27 | 40 §9.1 C1–C20 (**UNV** C16–C20) | 2 |
| D4-WP3 | jobs | `ai:src/jobs.rs` | 300 | D4-WP0 | — | 40 §6.6 R28–R34 | 40 §9.4 J1–J7 (**UNV** J5–J7) | 2 |
| D4-WP4 | guide backend | `ai:src/guide/**`, `ai:assets/guide-prompt.txt` | 1000 | D4-WP1, WP3, D3a-WP1, WP2, D5-WP1 | D5-WP2, D7-WP1 | 40 §6.7–6.9 R35–R54, App. A, App. C | 40 J8–J11, §9.5 G1–G10, A1–A2, §9.6 X1–X3, §9.7 S1–S12, R1–R6, §9.10 (**UNV** J8–J11, G4–G10, A1–A2, S9–S12, §9.10) | 4 |
| D4-WP6 | guide UI: job, dialog, running, saved, picker | `ui:guide/{job,dialog,running,saved,agent_picker}.rs` | 1200 | D4-WP0, D2-WP3, D1-WP7 | D4-WP4, D2-WP6 | 40 §6.10 R55–R59, §7.1–7.4, §7.6 | Headless | 4 |
| D4-WP7a | GuideView row host | `ui:guide/view_rows.rs` | 900 | D4-WP0, D3b-WP3, D1-WP6, D1-WP7, SP-ROWS | D4-WP4 | 40 §7.5 (rows, overlays), note 13 | Headless | 6 |
| D4-WP7b | GuideView chrome | `ui:guide/view.rs` | 1000 | D4-WP0, D5-WP3, D5-WP5, D2-WP3 | D4-WP7a | 40 §7.5 | Headless | 5 |

### D5 (50-ask)

| ID | Title | Owns | LOC | Hard deps | Soft | Read | Goldens | W |
|---|---|---|---|---|---|---|---|---|
| D5-WP1 | thread storage, pure helpers | `ask:src/{threads,span,suggest,groups,markdown,answer,mentions}.rs`, `diff:src/hunk_text.rs` | 900 | D5-WP0, C-WP3, D3a-WP1, WP2 | — | 50 §5, §6.1 R1–R18, §6.5 | 50 §9.3, §9.4, §9.8, §9.9 (`with_picked`/`split_picked`), §9.10 | 3 |
| D5-WP2 | ask backend | `ask:src/{api,ask,prompt}.rs`, `ask:assets/prompts/*.txt`, `gh:src/pr_context.rs` | 1100 | D5-WP1, D4-WP1, WP3 | D6-WP4, D7-WP1 | 50 §6.2–6.5 R20–R45 | 50 §9.1, §9.2; 70 §9.7 | 4 |
| D5-WP3 | Threads state | `ui:ask/threads.rs` | 700 | D5-WP1, C-WP6 | — | 50 §5.3, §6.6 R50–R71 | 50 §9.5 | 4 |
| D5-WP4 | line picking, AskLayer | `ui:ask/{rows,layer}.rs` | 300 | D5-WP3 | D3b-WP4 (fake `RowIndex`), D1-WP4 | 50 §6.7 R80–R89, §7.1 | fake-`RowIndex` tests | 5 |
| D5-WP5 | reveal + Markdown | `ask:src/reveal.rs`, `ui:chat/markdown.rs`, `ui:ask/stream_text.rs` | 700 | D5-WP0, SP-MD, C-WP2 | D3a-WP7 | 50 §6.8 R90–R95, §6.9 R100–R102 | 50 §9.7, §9.7a | 2 |
| D5-WP6 | chat components | `ui:chat/{header,composer,step,steps,turn_meta,user_message,working}.rs` | 600 | D5-WP0, D2-WP3 | D2-WP6 | 50 §7.10 | Headless | 3 |
| D5-WP7 | lens / panel UI | `ui:ask/{lens,conversation,question_list,composer,peek,hunk_excerpt,added_lines,lines_chip,trail}.rs` | 1500 | D5-WP3, WP5, WP6 | D5-WP9, D3b-WP7, D8-WP10, D7-WP4/5 | 50 §7.2–7.9 | Headless | 5 |
| D5-WP8 | editor core (Doc) | `ui:ask/editor/{doc,markdown,rules,keys,clipboard,mentions}.rs` | 1400 | D5-WP0 | — | 50 §6.10 R105–R122 (model) | 50 §9.6 #1–13, #18 | 2 |
| D5-WP9 | Doc ↔ TextEdit adapter, Editor, AskField | `ui:ask/editor/{adapter,field}.rs` | 1300 | D5-WP8, D5-WP9a | — | 50 §3.2, R105–R108, §7.6; the WP9a RESULT | Headless adapter tests. **Freeze the §3.2 API on day 1.** | 3 |
| D5-WP10 | vim | `ui:ask/editor/vim.rs` | 800 | D5-WP9 | — | 50 §6.11 R130–R138 | 50 §9.6 #14–17 | 4 |
| D5-WP11 | custom Parley editor | — | 3–5k | D5-WP9 | — | S14 step 3 | — | **unscheduled** |

### D6 (60-lsp-blast-map)

| ID | Title | Owns | LOC | Hard deps | Soft | Read | Goldens | W |
|---|---|---|---|---|---|---|---|---|
| ~~D6-WP1~~ **DROPPED** | LSP client | `lsp:src/{lsp,text}.rs` | 450 | D6-WP0, C-WP2, C-WP5 | — | 60 §6.1 R1–R8 | 60 §9.1 | 2 |
| ~~D6-WP2~~ **DROPPED** | checkout holds | `lsp:src/checkout.rs` | 350 | D6-WP0, D3a-WP1 | — | 60 §6.7 | 60 §9.2 holds | 3 |
| ~~D6-WP3~~ **DROPPED** | launch + session | `lsp:src/{launch,session}.rs`, `lsp:assets/lsp/*` | 500 | D6-WP1 | — | 60 §6.2–6.3 R9–R12, §8; S11 | 60 §9.2 compile commands, `server_for` | 3 |
| ~~D6-WP4~~ **DROPPED** | symbols + blast | `lsp:src/{symbols,blast}.rs` | 550 | D6-WP2, WP3, C-WP3 | — | 60 §6.4–6.6 R13–R20 | 60 §9.2 symbols, Where | 4 |
| ~~D6-WP5~~ **DROPPED** | change-map build | `lsp:src/{changemap,api}.rs` | 750 | D6-WP3, WP4 | — | 60 §6.8–6.9 | 60 §9.3 | 5 |
| ~~D6-WP6~~ **DROPPED** | layout + heat (pure) | `lsp:src/map/**` | 1000 | D6-WP0, C-WP2 | — | 60 §6.10–6.11 R35–R40 | 60 §9.4, §9.5 | 2 |
| ~~D6-WP7~~ **DROPPED** | map canvas | `ui:map/canvas.rs` | 700 | D6-WP6, SP-CANVAS | D2-WP1 | 60 §7 (canvas), §7.5, §10 | Headless pan, zoom, hit-test | 3 |
| ~~D6-WP8~~ **DROPPED** | map view | `ui:map/{view,state,gutter}.rs` | 1100 | D6-WP7, D3b-WP3 | D6-WP5, D3a-WP7, D1-WP6 | 60 §7 | Headless loading/error/empty | 6 |

### D7 (70-pr)

| ID | Title | Owns | LOC | Hard deps | Soft | Read | Goldens | W |
|---|---|---|---|---|---|---|---|---|
| D7-WP1 | gh runner + reads | `gh:src/{cli,read,list}.rs` | 900 | D7-WP0, C-WP5, C-WP7 | D3a-WP1, D7-WP2 | 70 §6.1–6.3 R1–R24 | 70 §9.1, §9.2, §9.6, §9.3 `check_pr_number` | 2 |
| D7-WP2 | GitHub Markdown sanitiser | `gh:src/markdown/**` | 900 | D7-WP0, C-WP2, C-WP3, D3a-WP7 | — | 70 §6.6 R50–R55; I14 | 70 §9.8 | 4 |
| D7-WP3 | writes + commands | `gh:src/{write,commands}.rs` | 700 | D7-WP1 | D8-WP3 | 70 §6.4–6.5 R30–R41 | 70 §9.3–9.5 | 3 |
| D7-WP4 | pure diff helpers | `gh:src/{comment,marks}.rs` | 250 | D7-WP0, D3a-WP2, C-WP3 | — | 70 §6.7 R56–R59 | 70 §9.9, §9.10 | 3 |
| D7-WP5 | Markdown config, images, avatar | `gh:src/images.rs`, `ui:pr/{doc,images,avatar}.rs` | 300 | D7-WP0, SP-MD, D5-WP5 | D3a-WP7, D2-WP1 | 70 §3.4, §7.19; S16 | Headless | 3 |
| D7-WP6 | PR list + skeleton | `ui:pr/{list,skeleton}.rs` | 550 | D7-WP0, D2-WP3, D1-WP7 | D7-WP1 | 70 §7.2–7.3 | Headless | 4 |
| D7-WP7 | overview, actions, merge, freshness | `ui:pr/{state,overview,actions,merge,fresh}.rs` | 1100 | D7-WP3, WP5, D1-WP4 | D7-WP8 | 70 §7.0, §7.4–7.6, §6.8 R60–R63 | Headless | 5 |
| D7-WP8 | review threads UI | `ui:pr/{comments,comment_editor,comment_field,comment_menu,resolve,started,unplaced,hunk_peek,review_card,review_nav,jump}.rs` | 1500 | D7-WP3, WP4, WP5, D5-WP9, D3b-WP3, SP-POP | D5-WP3, D3b-WP7 | 70 §7.7–7.18, R52, R59a | Headless; `review_card` mounted once at D1's root | 6 |

### D8 (80-agents)

| ID | Title | Owns | LOC | Hard deps | Soft | Read | Goldens | W |
|---|---|---|---|---|---|---|---|---|
| D8-WP1 | CLI control protocol | `agents:src/claude/**` | 700 | D8-WP0, C-WP5 | — | 80 §6.1 R1–R11 | 80 §9.6 fake-CLI (NEW) | 2 |
| D8-WP2 | transcripts | `agents:src/{transcript,describe}.rs` | 700 | D8-WP0 | D5-WP1 | 80 §6.2 R12–R21 | 80 §9.1 describe/from_transcript/stitch/subagent; §9.6 slug (NEW) | 2 |
| D8-WP3 | worktrees + sync | `agents:src/{worktrees,sync,branch}.rs`, `git:src/worktrees.rs` (`list_worktrees`, `main_checkout`) | 700 | D8-WP0, D3a-WP1 | D7-WP1 | 80 §6.4–6.5 R45–R63 | 80 §9.1 worktree, push | 3 |
| D8-WP4 | watch bus + `follow_worktrees` | `agents:src/{watch,follow}.rs` | 400 | D8-WP3 | D8-WP5 | 80 §6.6 R68–R72 | 80 §9.2 | 4 |
| D8-WP5 | session manager | `agents:src/{api,sessions,settings}.rs` | 1300 | D8-WP1, WP2, WP3 | D8-WP6 | 80 §6.3 R22–R44, R64–R67 | 80 §9.1 follow_task/background; §9.6 pump (NEW) | 4 |
| D8-WP6 | PTY terminals | `agents:src/terminals.rs` | 300 | D8-WP0, C-WP5 | — | 80 §6.7 R73–R76 | 80 §9.3 | 2 |
| D8-WP7 | terminal widget | `ui:agents/terminal_view.rs` | 1000 | D8-WP0, SP-TERM | D8-WP6, D2-WP1 | 80 §7.6 R107; I9 | Headless grid / input | 2 |
| D8-WP8 | fuzzy (fzf port) | `agents:src/fuzzy.rs` | 550 | D8-WP0 | — | 80 §6.8 R77 | 80 §9.5 | 2 |
| D8-WP9 | agents page | `ui:agents/{page,sidebar,composer,settings,palette,terminal_panel}.rs` | 1400 | D8-WP8, WP10, D5-WP9, D1-WP5, D1-WP6, D2-WP3 | D8-WP4, WP5, WP6, WP7 | 80 §7.1 R81–R94, §7.5–7.6 R105–R106 | Headless | 6 |
| D8-WP10 | SessionView + steps | `agents:src/steps.rs`, `ui:agents/{session_view,subagent,pickers,band}.rs` | 1100 | D8-WP0, D5-WP6, D2-WP3, SP-TERM | D8-WP5 | 80 §6.9–6.10 R78–R80, §7.2–7.4 R95–R104 | 80 §9.4 | 4 |

### Cross-cutting

| ID | Title | Owns | LOC | Hard deps | Read | Done when | W |
|---|---|---|---|---|---|---|---|
| X-PKG | packaging | `scripts/bundle-mac.sh`, `packaging/**`, `resources/**` | 300 | D1-WP4, D6-WP3 | 02 §8.1 + note 8; 60 §8 (`npm ci --omit=dev` → `resources/lsp/node_modules`); 20 §7.9 icons | A built `.app` launches, `resources_dir()` resolves inside it, and `--tree` works; then flip the lints to warn | 5 *(lsp/`resources/lsp` parts DROPPED, pack drop-map.)* |

**INT** (the integrator, not a WP):
- owns the frozen wiring files, `app/tests/m*_*.rs` and `scenes.rs`;
- triages `gaps/`;
- merges;
- runs the milestones.

---

## 6. Waves and critical path

Wave = the longest chain of hard dependencies. Each WP starts the moment its hard deps are merged.

| W | n | WPs |
|---|---|---|
| 0 | 8 | P0 · D5-WP9a, SP-CANVAS, SP-MD, SP-POP, SP-ROWS, SP-VIS, SP-TERM |
| 1 | 15 | D1-WP0, D2-WP0, D3b-WP0, D4-WP0, D5-WP0, D6-WP0, D7-WP0, D8-WP0 · C-WP2, C-WP3, C-WP5, C-WP6, C-WP7, C-WP9 · D3a-WP3 |
| 2 | 21 | C-WP4 · D1-WP2 · D2-WP1, D2-WP3, D2-WP6 · D3a-WP1, D3a-WP2, D3a-WP4 · D4-WP1, D4-WP2, D4-WP3 · D5-WP5, D5-WP8 · D6-WP1, D6-WP6 · D7-WP1 · D8-WP1, D8-WP2, D8-WP6, D8-WP7, D8-WP8 |
| 3 | 17 | C-WP8 · D1-WP7 · D2-WP2 · D3a-WP5, D3a-WP6, D3a-WP7 · D3b-WP1 · D5-WP1, D5-WP6, D5-WP9 · D6-WP2, D6-WP3, D6-WP7 · D7-WP3, D7-WP4, D7-WP5 · D8-WP3 |
| 4 | 18 | D1-WP3, D1-WP4, D1-WP6 · D2-WP4 · D3a-WP8 · D3b-WP2, D3b-WP5 · D4-WP4, D4-WP6 · D5-WP2, D5-WP3, D5-WP10 · D6-WP4 · D7-WP2, D7-WP6 · D8-WP4, D8-WP5, D8-WP10 |
| 5 | 9 | D1-WP5 · D3b-WP3, D3b-WP7 · D4-WP7b · D5-WP4, D5-WP7 · D6-WP5 · D7-WP7 · X-PKG |
| 6 | 9 | D1-WP8, D1-WP9 · D2-WP5 · D3b-WP4, D3b-WP6 · D4-WP7a · D6-WP8 · D7-WP8 · D8-WP9 |
| 7 | — | integration: M1 → M8 in order; owners fix the failures |

**Critical path (7 WPs, ~9.6k LOC):** P0 (3.3k) → C-WP2 (450) → D3a-WP2 (900) → D3b-WP1 (900) → D3b-WP2 (1300) → D3b-WP3 (1200) → D7-WP8 (1500).
- D3b-WP4, D3b-WP6, D1-WP9, D4-WP7a, D6-WP8 and D2-WP5 hang off D3b-WP3 and are one step from critical.
- The twin chain is P0 → C-WP3 → C-WP4 → C-WP8 → D1-WP4 → D1-WP5 → D1-WP8.
- **Protect D3b-WP1..3.** Give them the strongest agents and review them first; any slip moves M1.

**With fewer agents than ready WPs**, pick in this order:
1. on the critical path;
2. the lowest milestone in §7;
3. the most dependants;
4. the largest LOC.

Spikes and P0 always come first.

Total LOC is about 73k. A spike result can only *remove* work: it picks the fallback, never adds a WP. The exception is D5-WP11, which needs a user decision.

---

## 7. Integration milestones (vertical slices)

Every check is a headless cargo test, `app/tests/mN_*.rs` on `sloppy_app::testing::Headless`, run in CI. It also produces a review artefact with `REPO=$FIX target/debug/sloppy-diff --script tests/milestones/mN.json --tree out/mN.json --snap out/mN.png --size 1440x900`.

`$FIX` is `sloppy_git::testing::Fixture::create()`. Under full parallelism every slice completes in W6; the slices set the **priority** order and the **W7 acceptance** order.

| M | Slice | WPs (beyond the ones before it) | Headless acceptance check |
|---|---|---|---|
| M0 | Skeleton boots on fakes (end of W1) | P0, all Dx-WP0 | `cargo run -p sloppy-app --features fake -- --tree out/m0.json`: no panic, no `todo!()` reached, and the tree contains the placeholder name of every component in 10 §11's seam table. |
| M1 | Open a repo; Uncommitted diff renders with highlighting | C-WP2..9, D3a-WP1/2/3/7, D2-WP1/2/3, D3b-WP1/2/3, D1-WP2..9 | `$FIX` plus one unsaved edit to `src/cart.ts`, `REPO=$FIX`, then `settle()`. Then assert: the title is `"<repo_name> · sloppy diff"` (D1-R5); Uncommitted mode is active; the `src/cart.ts` header is in the tree; the edited text is an add row; in state, every `.ts` `DiffLine` has non-empty `tokens`; theme colours come from `t().token`. Also: a `GUIDES_DIR` holding old-app files does not crash. |
| M2 | Branch / commit / range + FileList + find | D3a-WP4/5/6/8, D3b-WP5/6/7 | Navigate `?branch=change`, `?commit=<after sha>`, `?from=main&to=change`. Each time, the FileList count equals `parse_diff(read_diff(..)).len()`. ⌘F then `total`: the FindBar count equals the sum of `occurrences`, and Enter/⇧Enter step. `[` / `]` step commits. In Tokens mode the novel spans equal T-ANN for the Fixture. Every highlighted language matches the `final` corpus. |
| M3 | Guides | D4-WP1..4/6/7a/7b, D5-WP1/3/5, D2-WP6 | `CLAUDE_BIN` = the D4 stub playing 40 §9.5 G1. Open GuideDialog → Generate for main..change → GuideRunning shows → GuideView shows the stub's section titles in `order_sections` order. Check `repo_dir/<start>..<stop>.json` is tab-indented with the 40 §8 key set. After a restart it loads. An old-app guide file renders. j/k/Esc work. |
| M4 | Ask | D5-WP2/4/6/7/8/9, D3b-WP4, D6-WP1..4 | `CLAUDE_BIN` stub answer. Gutter-drag two lines → offer → ask → the answer streams (text grows over at least 3 frames) → `threads/<scope>.json` is `{"version":1,…}` tab-indented. Reopening restores it, and an old-app threads file loads. In AskField, typed Markdown round-trips through `value()`. Pasting a diff copy becomes a code reference; after any non-diff copy it does not. The blast question without `NODE_BIN` gives prompt text and never an error. |
| M5 | PR review | D7-WP1..8 | The gh runner is injected with `pr.json`. `?pr=<n>` → the overview shows the title and sanitised `body_md` (70 §9.8 sample). Threads are placed as `rv:<id>` markers. ReviewCard opens on click and stays anchored after a scroll (R6). Posting calls the runner with the exact D7-R38 mutation and then `invalidate_all`. PrList filters persist in pref `prs`. |
| ~~M6~~ **DROPPED** | Change map / blast | D6-WP5..8, X-PKG (lsp servers) | `#[ignore]` unless `NODE_BIN` and `resources/lsp/node_modules` exist. `?view=map` on `$FIX` shows boxes for the changed `src/*.ts` symbols. Wheel and drag move the camera (`live_offset` changes). Clicking an edge hits the right one. `on_jump` switches to files with the hunk flashed. Without node, the error/empty string from 60 §7 shows. |
| M7 | Agents tab | D8-WP1..10, D5-WP9, D1-WP5 | `CLAUDE_BIN` = the D8 fake CLI. On `/agents`, the composer starts a session, the transcript items render as steps, a permission prompt can be approved, and ⇧⇥ cycles the mode. Typing `echo hi⏎` in a new terminal puts `hi` in the grid. The worktree strip lists the `$FIX` worktrees. ⌘K finds a session by fuzzy query. |
| M8 | Themes, editor polish, packaging | D2-WP4/5, D5-WP10, X-PKG | On `/theme`, pick each of the 16 built-ins → snap; the sample diff shows token colours. ThemeToggle cycles System/Light/Dark, and the pref persists. A custom theme survives a restart. With pref `vim` on, j/k/0/$ and the mode switch work in AskField. Reduced motion is honoured. The bundled `.app` launches. |

---

## 8. Agent brief template

```
You implement <WP-ID> "<title>" of the sloppy-diff Rust + Rune port. Work only from the specs in specs/.

READ (in this order, nothing else unless it is referenced from these):
  1. specs/00-index.md; specs/05-supervisor-log.md (decisions U*/S*); specs/03-integration-report.md §B (your domain's
     fixes), §F (risks), §G (allowed deviations).
  2. specs/04-implementation-plan.md §1 (rules), your row in §5, §4 (fakes/stubs).
  3. specs/02-contracts.md: §3 for every shared type you use, §4 conventions, the C-R requirements your row cites.
  4. Your spec: §2, §3, §4, then exactly <sections / requirement range>, then §9 rows <goldens>, §10, §12.
  5. specs/90-rune-platform-notes.md answers your spec cites, and spikes/<id>/RESULT.md for each spike you depend on.
  6. For UNV goldens: the Node source at <old-app>.

YOU OWN exactly: <file list>. You may create test files <crate>/tests/<wp-id>_*.rs.
  - Never edit any other file, even to fix an obvious bug: Cargo.toml, lib.rs, mod.rs wiring, state.rs, fakes,
    other WPs' files. Never add a dependency. Never change a public signature written in W1.
  - Your domain state lives in your sub-struct only. Element keys follow 02 §4.4 (#field, ask-dock/, modal_depth).
  - macOS only (U2): implement only the macOS branch of OS-specific behaviour; skip anything in 04 §9 post-v1
    (PVn) and leave // POST-V1(PVn) at that spot. No settings migration (U4).

METHOD:
  1. Port every listed golden into failing tests first; commit ("<WP-ID>: goldens").
     UNV/NEW rows: first run the case against the Node code (or confirm by reading it); fix the expectation and
     note each change in gaps/<WP-ID>.md under "golden corrections".
  2. Implement until they pass. Copy user-facing strings, prompts and CLI args byte-for-byte from the spec.
  3. UI: one Headless test per state in your spec §7 (loading/empty/error/hover/selected/…); keyboard shortcuts tested.
  4. Rune: read the source at the pinned rev (~/.cargo/git/checkouts/rune-*/bca4713*) before guessing an API.
     If a spike chose a fallback, implement the fallback.

CONTRACT GAPS: if something you need is missing, wrong or ambiguous in another domain or in the contracts, do NOT
  edit it. Write it in gaps/<WP-ID>.md (what, where, proposed fix, your workaround), message the lead, and keep going
  with a private local workaround marked // GAP(<WP-ID>-n).

DONE WHEN: goldens pass; scripts/ci.sh green (incl. the --features fake build); no todo!() left in owned files;
  only owned files changed (git diff --name-only main...); branch wp/<WP-ID> rebased on main.

REPORT (final message, ≤ 25 lines): files changed; goldens ported (n, of which UNV/NEW verified and corrected);
  deviations from spec (each mapped to 03 §G or new); gaps filed; anything left as a stub and why.
```

---

## 9. User decisions (U2–U6, 05-supervisor-log) and the post-v1 bucket

No open user decisions remain. Here is how each decision applies:

| ID | Decision | Effect on the plan | WPs |
|---|---|---|---|
| U2 | v1 targets macOS only | Implement only the macOS branch wherever a spec branches by OS. Mark each skipped spot `// POST-V1(PVn)`. CI runs on a macOS runner only. Other OSes need not compile in v1. The items below leave the waves. | D1-WP4, D1-WP7, D2-WP3, C-WP5, D4-WP1, D8-WP4, X-PKG |
| U3 | PR Markdown deviations accepted | No extra renderer WP. The 03 §G "PR review" deviations are the spec. | D7-WP2, D7-WP5 |
| U4 | No migration of Electron settings | No import WP. Prefs start empty. On-disk guides, threads and sessions still load (M1, M3, M4 check this). | C-WP6, D2-WP2, D4-WP7b |
| U5 | `/theme` is a route in the main window; zoom is dropped | `Route::Theme` in the main window. No ⌘+ / ⌘− / ⌘0 menu items or keys. | D1-WP4, D1-WP8, D2-WP5 |
| U6 | A second ⌘F does nothing | `find_key` consumes the second ⌘F as a no-op. | D3b-WP6 |

**Post-v1 bucket.** These are not scheduled and are not in any wave. Each is a sub-task cut from a v1 WP, so no WP count changes.

| PV | What | Spec | Cut from |
|---|---|---|---|
| PV1 | Non-mac Close Tab / Close Window (`on_key` `mod+w`, `mod+shift+w`), since there is no menu bar off macOS | 10 D1-R9 | D1-WP4 |
| PV2 | Single-instance socket and handoff on Windows (no Unix socket) and Linux | 10 D1-R3 | D1-WP4 |
| PV3 | Windows title bar (Rune caption buttons) and drag regions | 10 §7.2, 90 §2 | D1-WP4, D1-WP5 |
| PV4 | Linux folder dialog via the XDG portal or zenity/kdialog (R20) | 10 D1-R31, §10 | D1-WP7 |
| PV5 | UI font off macOS: Inter, or an embedded system-like font (R15, G7) | 20 §10, G7 | D2-WP3 |
| PV6 | Native-select fallback (~~rune-kit `Menu`~~ our own; kit cancelled, 20 §10) and context-menu fallback on Linux | 20 §7.4/§10; 90 §7 | D2-WP3 |
| PV7 | `Killer` / SIGTERM equivalent on Windows (R22); login PATH (C-R1) off macOS | 40 §10; 02 C-R1, §11 | C-WP5, D4-WP1 |
| PV8 | Linux watcher branch (non-recursive inotify, focus-refresh reliance) and its "except on Linux" goldens | 80 D8-R68–R72, §9.2 | D8-WP4 |
| PV9 | Packaging and CI for Windows and Linux | 02 §8.1 | X-PKG |

Internal items carried from 03 §H:
- `review_card` is mounted once at D1's root (D1-WP8, D7-WP8 DoD).
- D5-WP9a runs before every composer WP (encoded as hard deps).
- The S13 `body` wording is superseded by `body_md` (contracts note 7).

---

## 10. Planning decisions (INT-reviewed; G1–G5 applied to the specs)

| ID | Issue | Decision |
|---|---|---|
| G1 | **Crate cycles** that the specs imply: sloppy-ai ↔ sloppy-ask (D4 needs `hunk_text` and `pr_context_of`; D5 needs the runner, jobs and `load_guide`), and sloppy-gh ↔ sloppy-agents (D7 needs `main_checkout`; D8 needs `checkout_pull_request`) | Move the fns as in §1 rule 4. The owner WP and the spec text are unchanged, and the spec crate re-exports them. **INT: confirmed + applied** (50 §2/§3.1/WP1–2, 70 §2, 30 §2, 80 §2/WP3, 40 §4, 02 §10.2, 00 crate table). Two notes: (a) `main_checkout` = D8-R46 needs `list_worktrees` (R45), so **both** move to `git:src/worktrees.rs` (D8-WP3), run with D8's `run` settings (60 s, 16 MiB, unlogged). (b) D6's `main_checkout` (60 §6, `--git-common-dir`, from `blast.ts`) is a different, D6-private fn; it stays in sloppy-lsp, now labelled so in 60. Add `pr_context.rs` / `hunk_text.rs` / `worktrees.rs` to the Owns columns of D5-WP2 / D5-WP1 / D8-WP3. |
| G2 | `path.rs` is claimed by D3a-WP2 (30 §11) and D3b-WP1 (31 §11) | D3a-WP2, the first consumer, owns it; the code lives in sloppy-diff. The 31 §9 path goldens move with it. **INT: confirmed + applied** (30 §2/WP2, 31 §2/WP1). |
| G3 | `whole.rs` is split across D3a-WP2 (`gaps_of`) and WP7 (`get_whole_file`) | All of it goes to D3a-WP7, with T-WHOLE-1..4. **INT: confirmed + applied** (30 §2, WP2/WP7). Nothing needs `gaps_of` before D3b-WP3 (W5), so there is no delay. |
| G4 | `find.rs` is split across D3b-WP1 (occurrences, step math) and WP6 (FindState) | All of it goes to D3b-WP6, with the `occurrences` goldens. **INT: confirmed + applied** (31 WP1/WP6). D3b-WP2 draws find spans from a stub `FindState` until WP6 lands. |
| G5 | The hunks.ts and span.ts helpers are implemented in core (02 §2), but their goldens are listed under D3a and D5 | The goldens run in C-WP3. `sloppy_diff::hunks` and `sloppy_ask::span` only re-export (except `with_picked` / `split_picked`). **INT: confirmed + applied** (02 C-WP3, 30 WP2, 50 WP1). |
| G6 | Code placed in wiring files (lib.rs/mod.rs) | Relocated per §1 rule 3. |
| G7 | R3 (kit Markdown escapes) was part of D5-WP9a | Moved to SP-MD with R4/R5, so WP9a is purely the editor. |
| G8 | Headless milestones need to know when async work has settled | C-WP9 adds a `Bridge::pending()` test hook (`cfg(test or testing)`), used by `Headless::settle()`. |
| G9 | C-WP1 and the D3a skeleton overlap with the bootstrap | Both are absorbed into P0. There is no C-WP1 and no D3a-WP0 row. |
| G10 | Several WPs list "D3a git/parse" as hard deps for code that only needs types | Downgraded to soft (fakes) where no golden needs the real output (see the Soft column). |
