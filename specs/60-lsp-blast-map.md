# 60 — D6: LSP client, Blast radius, Change Map

> **DROPPED (user ruling 2026-11-13, pack drop-map).** The Change Map, the blast radius question, `sloppy-lsp` and the bundled language servers are removed from the port. Kept for history only.

Spec for domain D6. It follows the template in `00-index.md`. Shared types (`ChangeMap`, `MapNode`, `MapEdge`, `NodeStatus`, `UseKind`, `Way`, `NodeRef`, `DiffFile`, `Hunk`, `DiffLine`, `Anchor`, `LineSpan`, diff `Layout`) are defined in `02-contracts.md` and are referred to here by their TS names. This file owns how they behave.

---

## 1. Scope

D6 asks a language server where declarations are used, at the change's head commit, and turns the answers into two things:

1. **Blast radius**: prompt text for a D5 "blast radius" Ask thread. It lists the uses and callers of the declarations under the selected lines, plus the files that change together with this one in git history. Progress is reported along the way.
2. **Change Map**: a graph of the declarations the change touches and what uses them. It can be expanded on request, is laid out as columns and bands, and is drawn as a pan/zoom canvas with a code panel beside it.

Owned source files (✅ = read in full):

| File | Lines | |
|---|---|---|
| `src/lib/server/lsp.ts` | 211 | ✅ |
| `src/lib/server/lsp.test.ts` | 27 | ✅ |
| `src/lib/server/blast.ts` | 1022 | ✅ |
| `src/lib/server/blast.test.ts` | 211 | ✅ |
| `src/lib/server/changemap.ts` | 759 | ✅ |
| `src/lib/server/changemap.test.ts` | 143 | ✅ |
| `src/lib/map/types.ts` | 62 | ✅ |
| `src/lib/map/layout.ts` | 829 | ✅ |
| `src/lib/map/layout.test.ts` | 327 | ✅ |
| `src/lib/map/heat.ts` | 116 | ✅ |
| `src/lib/map/heat.test.ts` | 127 | ✅ |
| `src/lib/map/state.svelte.ts` | 37 | ✅ |
| `src/lib/map/map.remote.ts` | 45 | ✅ |
| `src/lib/components/ChangeMapView.svelte` | 1476 | ✅ |

I also read these consumers and helpers so the interfaces match: `server/ask.ts` (its blast parts), `routes/+page.svelte` (where the map is mounted and `jumpToHunk`), `diff/hunks.ts` (`columnsOf`, `findHunk`), `ask/span.ts`, `ask/types.ts` (`Anchor`, `linesOf`), `SidebarLayout.svelte` (`diffWidth`), `guides.ts` (`repoDir`), `git.ts` (`git`, `resolveCommit`, `resolveStart`), `log.ts`, `themes.ts` (`mix`), and `package.json` (the language-server packages).

## 2. Crates and modules

```
crates/sloppy-lsp/
  src/lib.rs            re-exports; global state (holds, queues, yielders, warm readers, map memo)
  src/lsp.rs            JSON-RPC client over stdio (D6-WP1)
  src/launch.rs         server discovery: typescript / svelte / clangd, move_compile_commands (D6-WP3)
  src/session.rs        Session: initialize, open, symbols, errors, stall-on-timeout ask (D6-WP3)
  src/checkout.rs       hold_checkout, the analysis worktree, borrow_build_inputs, analysis lock (D6-WP2)
  src/symbols.rs        DocumentSymbol, symbols_at, declarations_at, KINDS, find_symbol (D6-WP4)
  src/blast.rs          Where, uses_of, co_change, blast_radius (D6-WP4)
  src/changemap.rs      changed_lines, head_end, signature_changed, wholly, use_kind, imported_names,
                        Reader, Part, with_reader, ask (D6-WP5)
  src/api.rs            get_change_map, expand_change_map (+ memo) (D6-WP5)
  src/map/layout.rs     merge, fold, layout, rounded  — pure, no IO (D6-WP6)
  src/map/heat.rs       heat_of, ranked              — pure, no IO (D6-WP6)
  src/text.rs           D6-only helpers: slice160, secs, group_by; everything else re-used from `sloppy_core::js` (C-R24, I10) (D6-WP1)
  assets/lsp/package.json, package-lock.json   bundled Node language servers (see §8)
crates/sloppy-app/src/ui/map/
  state.rs              MapState, map_state()
  view.rs               ChangeMapView (toolbar, legend, boxes, rows, cards, panel)  (D6-WP8)
  canvas.rs             camera pan/zoom, edge Shapes, dot grid, hit-testing          (D6-WP7)
  gutter.rs             in-file arcs in the side panel                              (D6-WP8)
```

`layout`/`heat` sit in `sloppy-lsp::map` even though only the UI uses them. That way they are unit-tested without building the Rune binary. They do no IO.

## 3. Provided interface

```rust
// ---- for D5 (ask flow) ----
pub trait Reporter: Send + Sync {
    fn status(&self, text: &str);                        // transient progress line
    fn step(&self, text: &str, detail: Option<&str>);    // kept step, shown in the thread's trail
}
pub struct Hold { pub dir: PathBuf, /* private */ }
impl Hold { pub fn release(&self); }                     // idempotent; Drop also releases
pub async fn hold_checkout(root: &str, to: &str, report: &dyn Reporter, cancel: &CancellationToken)
    -> Result<Hold, Error>;
pub struct BlastSource<'a> { pub root: &'a str, pub from: &'a str, pub to: &'a str }
/// Never fails: every failure becomes prompt text (and a step).
pub async fn blast_radius(source: BlastSource<'_>, dir: &Path, anchor: &Anchor, files: &[DiffFile],
    report: &dyn Reporter, cancel: &CancellationToken) -> String;

// ---- for D1 (page) / the map UI ----
pub struct MapRange { pub repo: String, pub start: String, pub stop: String }
pub async fn get_change_map(range: MapRange) -> Result<ChangeMap, Error>;          // memoised
pub async fn expand_change_map(range: MapRange, way: Way, node: NodeRef) -> Result<ChangeMap, Error>;

// ---- pure, for ui/map ----
pub mod map { pub mod layout { merge, fold, layout, rounded, NODE_W, NODE_H, HEAD_H, ROW_H, GAP_X, .. }
              pub mod heat   { heat_of, ranked, Heat, Reason } }

// ---- UI component (sloppy-app/src/ui/map) ----
pub fn change_map_view(s: &S, cx: &mut Cx<S>, props: ChangeMapProps) -> El;
pub struct ChangeMapProps { repo: String, start: String, stop: String, files: Arc<Vec<DiffFile>> /* DiffPayload.files, 02 note 9 */,
    layout: diff::Layout /* default Unified */, on_jump: fn(&mut S, hunk_id: &str) }
```

D1 mounts the view only for the `map` tab when there is a `range`. The view is keyed by `[repo, range.from, range.to]`, so it remounts on change. `on_jump` is D1's `jump_to_hunk(id)` (D1 §6, old `jumpToHunk`): switch to the files view and reveal the whole hunk.

`Error` is C's error type. For `get_change_map` and `expand_change_map`, the UI shows `error.to_string()` (old: `badRequestOnError` → `query.error.body.message`).

## 4. Consumed interface

| From | What |
|---|---|
| C (`02-contracts.md`) | `ChangeMap`, `MapNode`, `MapEdge`, `NodeStatus`, `UseKind`, `Way`, `NodeRef`, `DiffFile`, `Anchor`, `LineSpan`, `Layout`; `paths::repo_dir(root)` (= `GUIDES_DIR/<root with [^a-zA-Z0-9] → '-'>`); env `CLANGD_BIN`, new `NODE_BIN`; the resources dir; log facility (`log(scope, msg)`, `logged`); process-spawn helper; `CancellationToken` (see §12) |
| D3a `30-diff-engine.md` | `sloppy_git::git(cwd, args)` (= `git -C cwd …`, 256 MiB buffer, logged), `repo_root`, `resolve_commit` (`rev-parse --short=12 --verify X^{commit}`), `resolve_start`, `read_diff(root, from, to)`, `sloppy_diff::parse_diff`, `hunks::find_hunk`, `hunks::columns_of`, `get_whole_file(repo, rev, path)` (whole file text + highlighted lines) |
| D3b `31-diff-viewer.md` | `FileDiff::new(files, index, files_version, state_lens).only(..).anchor(..).sticky(false).expanded(true).layout(..).source(repo, rev)` drawn with `build()` (small non-virtual host); the keyed rows it draws (see §7.9); `layout_toggle(layout, on_layout)` |
| C `02-contracts.md` §3.3 (re-exported by `sloppy_ask`) | `span_lines(hunk, span)`, `lines_of(anchor)` |
| D1 `10-shell.md` | `diff_width(layout, chars, char_px)` (old `SidebarLayout.diffWidth`), `typing(s, tx)` guard, `jump_to_hunk` (passed in as `on_jump`) |
| D2 `20-visual.md` | tokens `canvas surface subtle line fg muted faint control accent add mod del ink ink-soft`, `shadow.raised`, radius scale, `mix(a, b, t)` (sRGB, round-half-even; D2 §3.1), `Button` (ghost, sm, icon), mono/sans font stacks |

## 5. Local data models

The Rust names differ from TS where a TS name would collide: `Box` with `std::boxed::Box`, and `Layout` with the diff `Layout`. These types are local, so the naming rule for shared types does not apply.

| TS | Rust | Fields |
|---|---|---|
| `Node` (layout) | `FoldedNode` | `MapNode` + `folded: u32` |
| `Row` | `Row` | `FoldedNode` + `y: f64` (from the top of its box) |
| `Box` | `MapBox` | `FoldedNode` + `x, y, h: f64`, `open: bool`, `rows: Vec<Row>`, `hidden: u32`, `users: u32` |
| `Line` | `MapLine` | `from, to, from_box, to_box: String`, `d: String`, `segs: Vec<PathCmd>` (new, the parsed `d`), `mid: [f64;2]`, `count: u32`, `added: bool`, `use_: UseKind`, `sample: String`, `inner: bool`, `secondary: bool`, `at: f64` (∞ when unknown), `broken: Option<String>` |
| `Group` | `Group` | `x, y, w, h`, `label`, `lone: bool`, `ids: Vec<String>` |
| `Dot` | `Dot` | `x, y`, `owner`, `lines: Vec<String>` (`from>to` keys) |
| `Trunk` | `Trunk` | `box_: String`, `arrives: bool`, `lines`, `d`, `segs`, `x, y` |
| `Head` | `Head` | `x, y`, `dir: i8 (±1)`, `added: bool`, `lines` |
| `Layout` (map) | `MapLayout` | `boxes, lines, heads, dots, trunks, groups`, `columns: u32`, `width, height` |
| `Reason` | `Reason` | `text`, `level: u8 (1\|2)`, `ids` |
| `Heat` | `Heat` | `level`, `reasons` (worst first) |
| LSP wire | `Position{line, character}`, `Range`, `Location{uri, range}`, `DocumentSymbol{name, kind: i32, range, selection_range, children, location: Option<Location>}`, `CallItem{name, uri, range, selection_range}` (round-trip: keep the raw JSON `Value` to send back as `item`), `IncomingCall{from, from_ranges}`, `OutgoingCall{to, from_ranges}`, `Diagnostic{range, severity: Option<i32>, message}`, `Progress{title, message, percentage}` |
| `Server` | `enum Server { Typescript, Svelte, Clangd }` | |
| `Session` | `Session` | `ask`, `indexed`, `open`, `symbols`, `errors`, `close` |
| `Launch` | `enum Launch { Run{command, args, init: Option<Value>, notes: Vec<String>}, Missing(String) }` | |

`CallItem` must go back to the server exactly as received, so deserialise it as `serde_json::Value` and read fields from that.

### 5.1 JS-semantics helpers. Every algorithm below depends on these.

**I10 (integrator):** `utf16_to_byte`, `byte_to_utf16`, `slice_utf16`, `js_trim`, `is_ascii_word`, `js_number` (= `js_num` below), `js_round`, `to_fixed` and `locale_cmp` are **`sloppy_core::js`** (contracts C-R24) and are not re-implemented here. `slice160(s)` = `slice_utf16(s, 0, 160)`; `secs` = `to_fixed(ms/1000, 1) + "s"`. Only `group_by` lives in D6's `text.rs`. The descriptions below define the semantics C-R24 implements.

- **UTF-16 positions.** Every LSP `character` and every "string index" in the TS (`line.slice(0, start)`, `importedNames` offsets, `headEnd`'s `i`) counts UTF-16 code units. Text is kept as Rust `String`. Provide `utf16_to_byte(line, u16_col) -> usize`, which clamps to the line's end, and `byte_to_utf16`. All scanning in `head_end`, `use_kind` and `imported_names` converts at the boundaries. The characters these scanners look at (`( [ < ) ] > { = ' "`) are ASCII, so scanning bytes is fine.
- **`js_trim(s)`** trims the JS whitespace set: Unicode White_Space plus U+FEFF.
- **`slice160(s)`**: the first 160 UTF-16 code units of `s`. If the cut would split a surrogate pair, drop the lone high surrogate. (JS keeps a lone surrogate; that is the one deliberate difference.) Use `slice_units(s, n)` for 200 too.
- **`js_num(f64) -> String`** formats numbers inside SVG `d` strings and labels. Integral values with `|v| < 1e21` print as integers (`-0` → `0`). Anything else uses Rust's shortest round-trip `{}`, which gives the same digits as JS `Number#toString` in this range. Goldens in §9 depend on this.
- **`secs(since)`** replaces `((Date.now()-since)/1000).toFixed(1)+'s'`. Take integer elapsed ms and compute `tenths = (ms + 50) / 100`. Print `format!("{}.{}s", tenths/10, tenths%10)`. JS `toFixed` rounds ties up; Rust's `{:.1}` would round half-to-even.
- **`locale_cmp(a, b)`** replaces `String#localeCompare`, which is ICU collation with the root/en locale. Use `icu_collator` (ICU4X, default tertiary strength). Byte order is wrong for ordering such as `B.ts` and `a.ts`. It is used by layout `byPlace` (which is visible) and reference sorting (which shows up in the prompt). See the contract note in §12.
- **Ordered maps.** JS `Map` and `Map.groupBy` keep first-insertion key order, and setting an existing key keeps its position. Use `indexmap::IndexMap` everywhere the TS uses a `Map` that is iterated. `group_by(iter, key) -> IndexMap<K, Vec<V>>` keeps element order.
- **Sorts.** JS `Array#sort` is stable. Use `sort_by` (stable), never `sort_unstable_by`. Comparators chain like `a || b`, which in Rust is `.then_with`.
- **`Math.min/max` over empty lists**: `min` of nothing is `+∞`, `max` of nothing is `-∞`. f64 infinities behave as in JS.
- **Regexes.** Port with the `regex` crate. JS `\w`, `\b` and `\d` are ASCII, so write `(?-u:\w)`, `(?-u:\b)` and `[0-9]`. JS `\s` is Unicode, which matches Rust's default `\s`. `regex` has no lookahead, so `=(?!=)` and the `moveCompileCommands` pattern are rewritten in code. Each place is noted.

## 6. Behaviour

### 6.1 LSP client (`lsp.ts` → `lsp.rs`)

**D6-R1 Spawn.** `start_lsp(command, args, cwd, root, on_progress?, on_diagnostics?) -> Lsp`.
- Spawn through C's helper with the login-shell `PATH`. `ELECTRON_RUN_AS_NODE` is no longer needed; leave it out.
- stdin, stdout and stderr are all piped.
- Log `[lsp] starting {command} {args joined ' '} in {cwd}`.
- `name` is the command's basename, used in log lines.
- Keep the **last 2000 bytes** of stderr.
- Ignore errors writing to stdin (EPIPE).

**D6-R2 Framing (write).** Each message is `{"jsonrpc":"2.0", ...message}`, serialised to UTF-8. The header is `Content-Length: {byte length}\r\n\r\n` followed by the body. There is no Content-Type header. Write the header and body as one buffer.

**D6-R3 Framing (read).** Keep a byte buffer and append each stdout chunk. Then loop:
1. Find `\r\n\r\n`. If it is absent, wait for more bytes.
2. In the header text before it, match `/Content-Length: *(\d+)/i`.
3. **No match:** drop everything up to and including the `\r\n\r\n` and loop. This skips non-message log lines such as `X-Log: starting`.
4. **Match:** if fewer than `length` body bytes have arrived, wait. Otherwise take exactly `length` **bytes**, so a body can be split inside a multi-byte character, and decode them as UTF-8.
5. Parse the JSON. A body that does not parse is silently dropped.

**D6-R4 Dispatch**, in this order:
1. **The message has both `method` and `id`.** It is a server request. Reply `{id, result}` with:
   - `workspace/configuration`: an array of `{}`, one per `params.items` entry (`[]` when there are none).
   - `workspace/workspaceFolders`: `[{uri: file_url(root), name: "root"}]`.
   - anything else (`window/workDoneProgress/create`, `client/registerCapability`, …): `null`.
2. **`textDocument/publishDiagnostics`.** Call `on_diagnostics(params.uri, params.diagnostics ?? [])`.
3. **`$/progress` with `params.value`.** `token` is a string or a number.
   - `kind == "begin"`: set `working[token] = title ?? ""` and log `{name}: {title || 'working'}…`.
   - `kind == "end"`: log `{name}: {title || 'work'} done` (with title from `working`), remove the token, and if `working` is now empty, fire the idle waiter.
   - any other kind, including `begin`: call `on_progress({title: working[token] ?? "", message, percentage})`.
4. **The message has an `id` but no `method`.** It is a response. Look up the pending entry by `Number(id)`; a string id `"3"` matches 3. With `error`, reject with `error.message`. Otherwise resolve with `result`, which may be absent, so treat it as `null`.
5. Anything else is ignored.

**D6-R5 Exit and failure.**
- A spawn error fails the client with `Couldn't start {command}: {os error}`.
- When the process closes:
  - log `{name} exited with code {code}`, where `code` is `null` when killed by a signal;
  - fail the client with `{command} exited with code {code}`, followed by `: {stderr trimmed}` when stderr is non-empty.
- Only the first failure is kept. Failing rejects every pending request with that error, clears the pending map, and fires the idle waiter.
- After failure, `request` rejects at once with the stored error, and `notify` is a no-op.

**D6-R6 `request<T>(method, params)`.**
- Ids start at 1 and increase.
- The request is logged when it settles, through `logged('lsp', …)`:
  - success: `{name}: {method}[ {basename of params.textDocument.uri}] ({ms}ms)`;
  - failure: `… failed ({ms}ms): {first line}`.
- The raw client has **no timeout**; timeouts live in `Session.ask` (D6-R12).

**D6-R7 `settled(grace_ms, timeout_ms) -> bool`.**
1. Sleep `grace_ms`.
2. If nothing is working, or the server has exited, return `true`.
3. Otherwise race the idle waiter (true) against `timeout_ms` (false).

There is a single idle-waiter slot. Work that starts after the grace period is not waited for (a deliberate shortcut).

**D6-R8 `close()`.**
1. If the server has not exited: send `shutdown` with params `null` and wait at most **2000 ms** for the reply, ignoring errors. Then notify `exit` with params `null`.
2. Always kill the child afterwards.

### 6.2 Server choice and launch (`launch.rs`)

**D6-R9 `server_for(path)`** takes the first match:

| Pattern | Server |
|---|---|
| `/\.[cm]?[jt]sx?$/` | `typescript` |
| `/\.svelte$/` | `svelte` |
| `/\.(c\|cc\|cpp\|cxx\|c\+\+\|h\|hh\|hpp\|hxx\|h\+\+\|ipp\|inl\|tpp\|m\|mm\|cu)$/i` | `clangd` |

Anything else gives `None`.

`NAMES`: typescript → `the TypeScript language server`, svelte → `the Svelte language server`, clangd → `clangd`. `capitalize` uppercases the first character only.

`language_id(path)` looks at the extension, lowercased:

| Extension | languageId |
|---|---|
| `ts`, `cts`, `mts` | `typescript` |
| `tsx` | `typescriptreact` |
| `js`, `cjs`, `mjs` | `javascript` |
| `jsx` | `javascriptreact` |
| `svelte` | `svelte` |
| `c` | `c` |
| `m` | `objective-c` |
| `mm` | `objective-cpp` |
| anything else | `cpp` |

**D6-R10 Node-based servers: discovery (new, since the Rust app has no Node).**

The old app ran the bundled npm packages under Electron's Node. The Rust app finds things in this order:

1. **`node`.** Use `NODE_BIN` if set, otherwise `node` on the login-shell `PATH`, resolved with the `which` crate.
   - If not found → `Missing("{Capitalized NAME} needs Node.js, and there's no node on the PATH (NODE_BIN picks another).")`.
2. **`lsp_dir`** is `<resources>/lsp`. It is the bundled `node_modules` built from `assets/lsp/package.json` (§8).
3. **typescript.**
   - **Server:**
     - First choice: `{lsp_dir}/node_modules/typescript-language-server/lib/cli.mjs`, run as `command = node`, `args = [cli.mjs, "--stdio"]`.
     - Otherwise: `typescript-language-server` on `PATH`, run as `command = that bin`, `args = ["--stdio"]`.
     - Otherwise → `Missing("There's no TypeScript language server here: the app's copy is missing and typescript-language-server isn't on the PATH.")`.
   - **tsserver:** the repo's own `{dir}/node_modules/typescript/lib/tsserver.js` if it exists, since it is what the code is written against. Otherwise `{lsp_dir}/node_modules/typescript/lib/tsserver.js` if it exists. Otherwise leave the option out.
   - **Plugin:** if `{lsp_dir}/node_modules/typescript-svelte-plugin` exists, add the plugin entry below. The old `location` was "the folder containing `node_modules/typescript-svelte-plugin`", which is `lsp_dir`.
   - **`init`:**
     ```json
     {"tsserver": {"path": "<tsserver>"},
      "plugins": [{"name": "typescript-svelte-plugin", "location": "<lsp_dir>", "languages": ["svelte"]}]}
     ```
     Leave out each part that was not found.
   - **`notes`:** `tsserver: {path}` and `plugin: {plugin dir}`. Use `tsserver: its own` or `plugin: none, uses in .svelte files are missed` when not found.
4. **svelte.**
   - **Server:**
     - First choice: `{lsp_dir}/node_modules/svelte-language-server/bin/server.js`, run as `command = node`, `args = [server.js, "--stdio"]`.
     - Otherwise: `svelteserver` on `PATH` with `["--stdio"]`.
     - Otherwise → `Missing("There's no Svelte language server here: the app's copy is missing and svelteserver isn't on the PATH.")`.
   - There is no `init`, and `notes` is empty.

**D6-R11 clangd** (`launchFor` for clangd). The code is a lot shorter than this description.

1. **Find `compile_commands.json`.** Look in `root` first (`compile_commands(root)`). If none is found and `main_checkout(root)` exists, look there; the `built` folder becomes `main`.
   - `compile_commands(r)` checks `r/compile_commands.json`. Failing that, it checks `r/<entry>/compile_commands.json` for each directory entry, in `readdir` order (sort the names to make this deterministic), skipping names that start with `.` and `node_modules`.
   - `main_checkout(root)` (D6-private, old `blast.ts`; not `sloppy_git::main_checkout`, which is D8-R46's worktree-list form) runs `git -C root rev-parse --path-format=absolute --git-common-dir` (an error gives `''`). If the basename isn't `.git`, it returns `None`. It returns the parent when that parent differs from `root`, and `None` otherwise.
2. **None found** → `Missing(...)`, with this text exactly:
   `clangd needs the compile_commands.json a build writes, and there's none at the top of the repo or in a folder one down{main ? ", here or in the main checkout " + main : ""} (CMake writes one with -DCMAKE_EXPORT_COMPILE_COMMANDS=ON).`
3. **Write the moved copy.**
   - `folder = repo_dir(root)/clangd/{dir == root ? "root" : "analysis"}`, created with mkdir -p.
   - `text = move_compile_commands(read(found), built, dir)`.
   - Write `folder/compile_commands.json` only if its content differs.
4. **Launch.**
   - `command = CLANGD_BIN || "clangd"`
   - `args = ["--background-index", "--log=error", "--compile-commands-dir={folder}"]`
   - `notes = ["compile_commands.json: {found}, moved to the checkout in {target}"]`

**`move_compile_commands(text, root, dir)`**:
- If `root == dir`, return `text` unchanged, byte-identical.
- Otherwise:
  1. Parse a JSON array of objects.
  2. Compute `inside = relative(root, common_dir(all entry.directory strings))`.
  3. Replace every occurrence of `root` that is **followed by** `/`, whitespace, `"`, `'` or end-of-string, and that is *not* `root/{inside}` followed by the same boundary when `inside` is non-empty and not `..`-prefixed, with `dir`.
     - The left side has no boundary, so `/mnt/src/repo` matches for `/src/repo`. That is a known shortcut.
     - `regex` lacks lookahead, so implement this as a manual scan: find `root`, check the following character, check the build-folder exclusion, then replace.
  4. Apply the replacement to `directory`, `file`, `command` (if present), every string in `arguments` (if it is an array), and `output` (if present).
  5. Re-serialise with **1-space indentation** (`JSON.stringify(x, null, 1)`). serde_json's `PrettyFormatter::with_indent(b" ")` matches, and keys keep their original order (`preserve_order`).
- `common_dir(paths)` is the longest shared prefix of `/`-split components, joined with `/`, or `/` when empty.

### 6.3 Session (`startSession` → `session.rs`)

**D6-R12** `start_session(server, root, dir, first, report, cancel) -> Result<SessionOrMissing>`.

1. `launch_for(server, root, dir)`. On `Missing` → return it.
2. If cancelled → `Err(cancelled)`. This happens when the session was stopped while waiting behind another analysis.
3. `report.status("Starting {NAME}")`.
4. Start the LSP with `cwd = dir` and `root = dir`.
   - `on_diagnostics`: store `found[uri] = list` and wake every waiter for that uri.
     - Key by the decoded file path when the scheme is `file:`, otherwise by the uri. This is a deliberate robustness fix: servers may re-encode URIs.
   - `on_progress`: `report.status(join_nonempty([title || "Working", message ?? (percentage.map(|p| js_num(p) + "%") ?? "")], " "))`.
5. On cancel, kill the child immediately. Stop listening to the cancel token on close.
6. **`ask`.** Every request goes through a **120 000 ms** timeout.
   - On timeout, the error text is `the language server took over 120s to answer` (kind `Late`).
   - Once one `Late` happens, the session is **stalled**: every later `ask` rejects at once with that same error. The server is busy with the unanswered question, so the rest would wait too.
   - Other errors pass through without stalling.
7. **`open(path)`** is memoised per path, including a failed result.
   - Read `dir/path` as UTF-8.
   - Then `notify textDocument/didOpen {textDocument: {uri: file_url(dir/path), languageId, version: 1, text}}`.
   - Return the uri.
8. **`initialize`**, through `ask`, with these params:
   ```json
   {"processId": <std::process::id()>,
    "rootUri": "<file_url(dir)>",
    "workspaceFolders": [{"uri": "<file_url(dir)>", "name": "root"}],
    "initializationOptions": <init, key omitted when none>,
    "capabilities": {
      "window": {"workDoneProgress": true},
      "workspace": {"configuration": true, "workspaceFolders": true},
      "textDocument": {"references": {}, "callHierarchy": {}, "publishDiagnostics": {},
                       "documentSymbol": {"hierarchicalDocumentSymbolSupport": true}}}}
   ```
   Then `notify initialized {}`, then `open(first)`, then `indexed = settled(1500, 600_000)`.
9. **Step.**
   - Text: `Started {NAME} · ` followed by `ready in {secs}` or `still indexing after 10 minutes`.
   - Detail: `{command} {args joined ' '}`, then each note, joined with `\n`.
10. **Methods.**
    - `symbols(path)` → `ask("textDocument/documentSymbol", {textDocument: {uri: open(path)}})`. A `null` result gives `[]`.
    - `errors(path)`:
      1. If no diagnostics have been seen for the uri, wait for the first publish, at most **8000 ms**, then a further **300 ms** settle. A server may publish syntax first, then types.
      2. Return the diagnostics with `(severity ?? 1) == 1`.
    - `close()`.
11. Any error during steps 8–9 → `close()` and return the error.

`file_url(path)` is `Url::from_file_path(path)`. A `file:` uri becomes a path again through `Url::to_file_path`; an invalid one is treated as "not a file".

### 6.4 Declarations at lines (`symbols.rs`)

Constants:

- `CONTAINERS = {1,2,3,4,5,10,11,19,23}` (file, module, namespace, package, class, enum, interface, object, struct).
- `SCOPES = {1,2,3,4,15}`. The 15 is "string": clangd shows a macro that expands to declarations that way.
- `COMPONENT = -1`.

`KINDS` maps a SymbolKind number to its name:

| Kind | Name |
|---|---|
| -1 | component |
| 1 | file |
| 2 | module |
| 3 | namespace |
| 4 | package |
| 15 | macro |
| 5 | class |
| 6 | method |
| 7 | property |
| 8 | field |
| 9 | constructor |
| 10 | enum |
| 11 | interface |
| 12 | function |
| 13 | variable |
| 14 | constant |
| 22 | enum member |
| 23 | struct |
| 26 | type parameter |

**D6-R13 `symbols_at(tree, lines0, wrapper, trace?, outermost=false)`.**

1. **Flatten.** Walk the tree pre-order: each node, then its children. A node with a `location` (flat SymbolInformation) is copied with `range = selection_range = location.range`. Each flattened entry keeps a reference to its original node, because `wrapper` tests identity: in Rust, give each node an index-path id.
2. **`size(r)`** is `(end.line − start.line)·1e6 + end.character − start.character`.
3. **For each line, in order:**
   - `around` = the flat symbols with `start.line ≤ line ≤ end.line`, stable-sorted by size descending.
   - Walk `around`. Skip `wrapper(s)` and kinds in `SCOPES`. Otherwise set `pick = s`, and **break** if `outermost` or `kind ∉ CONTAINERS`.
   - If a pick was made, `picked[name + ":" + selection.start.line] = pick` (ordered map; an existing key keeps its place and gets the new value).
   - Trace line: `{line+1}: ` followed by the `around` entries, each formatted `{name} ({KINDS[kind] ?? "kind " + kind})` with ` ✓` appended to the pick, joined with ` › `. Write `no declaration` when `around` is empty.
4. Return `picked.values()`.

**D6-R14 `declarations_at(tree, lines0, server, path, trace?)`.**
- **Svelte:**
  - `scripts` = the **top-level** symbols named `script`; `script = scripts[0]`.
  - `in_script(s)` is true when some `t` in `scripts` has `t.start.line ≤ s.start.line` and `s.end.line ≤ t.end.line`.
  - `wrapper(s) = script.is_some() && (scripts ∋ s || !in_script(s))`. Markup elements and the script wrapper are looked into; they are never picked.
- **Others:** `wrapper` always returns false.
- Call `symbols_at`. If `script` exists and nothing was picked:
  - push the trace line `none of them in the script: the component itself`;
  - return `[script with name = basename(path), kind = COMPONENT]`.

**`find_symbol(tree, line0, ch)`** does a pre-order DFS and returns the first symbol whose `selection_range.start == (line0, ch)`.

### 6.5 Where (`blast.rs`)

**D6-R15 `Where::new(dir, files)`.** `added` is the set of `"{f.newPath}:{l.new}"` for every `add` line.

- **`path(uri) -> Option<String>`.**
  1. If `uri` doesn't start with `file:`, return `None`.
  2. Take the file path; its relative path to `dir` must not start with `..` (`pathdiff`-style lexical relative).
  3. Check it against `kept`. `kept` is listed once, lazily: `git -C dir ls-files -z --cached --others --exclude-standard`, split on NUL with empties dropped. If git fails, `kept` is `None` and every path counts.
  4. Return the path if `kept` is `None` or contains it.
- **`line(path, line1) -> String`.**
  - Read the text of `dir/path` once per path (an error gives `[]`) and split on `\n`.
  - `code = slice160(js_trim(lines[line1-1] ?? ""))`.
  - Result: `{path}:{line1}`, then `` ` `{code with every ` replaced by '}` `` if `code` is non-empty, then ` (changed in this diff)` if `"{path}:{line1}" ∈ added`.

### 6.6 Blast radius (`blast.rs`)

Constants:

| Constant | Value |
|---|---|
| `INDEX_TIMEOUT_MS` | 600 000 |
| `INDEX_GRACE_MS` | 1500 |
| `REQUEST_TIMEOUT_MS` | 120 000 |
| `DIAGNOSTICS_MS` | 8000 |
| `DIAGNOSTICS_SETTLE_MS` | 300 |
| `MAX_SYMBOLS` | 5 |
| `MAX_REFERENCES` | 80 |
| `MAX_CALLERS` | 20 |
| `MAX_CALLERS_UP` | 8 |
| `CO_CHANGE_COMMITS` | 100 |
| `CO_CHANGE_MAX_FILES` | 40 |

**D6-R16 `blast_radius(source, dir, anchor, files, report, cancel)`** runs two things concurrently (`join!`):

- **statics** = `locked(root, uses(...))`. One analysis per repo at a time, FIFO. Use a per-root `tokio::sync::Mutex<()>` in a global map; tokio's Mutex is fair. If `uses` errors, call `report.step("The static analysis couldn't run", Some(msg))` and yield `The static analysis couldn't run: {msg}. Search for the uses yourself.`
- **together** = `co_change(root, to, anchor.path, files, report)`. An error yields `""`.

The result is `statics`, plus `\n\n` + `together` when `together` is non-empty.

**D6-R17 `uses(...)`.**

`nothing(why, then = "Search for the uses yourself.")` calls `report.step("Nothing looked up", Some(why))` and returns `"{why} {then}"`. This text is **not** wrapped in `<static-analysis>`.

1. **Pre-checks.**
   - `server_for(anchor.path)` is `None` → `nothing("There's no language server for {anchor.path} here.")`.
   - `span = lines_of(anchor)`; `found = find_hunk(files, span.hunk)`. Either is `None` → `nothing("The selected lines aren't in the diff anymore.")`.
   - `selected = span_lines(found.hunk, span)`; `lines` = their `new` numbers that are non-null.
   - `lines` is empty → `nothing("The selected lines were all removed, so there is nothing at the head commit to look up.", "Search for what still uses them yourself.")`.
2. **Start the session.** `session = start_session(server, root, dir, anchor.path, …)`. On `Missing(m)` → `nothing(m)`.
3. Everything from here on runs with `session.close()` guaranteed at the end (finally).
4. **What the lines declare.**
   - `report.status("Finding what the lines declare")`.
   - `uri = open(path)`; `tree = symbols(path)`; `symbols = declarations_at(tree, lines − 1, server, path, &mut trace)`.
   - `removed = selected.len − lines.len`. If it is non-zero, push the trace line `{removed} removed line` (or `lines`) `left out`.
   - Step text:
     - start: `Line {l0} is` for a single line, or `Lines {l0}–{lN} are` (en dash) for several;
     - then: ` in {symbol names joined ', '}`, or ` in no declaration` when there are none.
   - Step detail: the trace joined with `\n`.
5. **Header section.**
   `{Capitalized NAME} read the repository at {to ? "commit {to}, checked out in {dir}" : "its working tree, {dir}"}.`
   If not indexed, append ` It hadn't finished indexing after 10 minutes, so uses may be missing.`
6. **No symbols.** Add the section `The selected lines aren't inside a declaration it knows, like a function, class or field. Search for what they affect yourself.`
7. **For each of the first 5 symbols:**
   1. `report.status("Finding uses of {name} with {NAME}")`.
   2. Run `uses_of(symbol, uri, ask, where)`.
   3. **On error:** if cancelled, rethrow. Otherwise add the section ``Couldn't find the uses of `{name}`: {msg}.`` and call `step("Couldn't find the uses of {name}", Some(msg))`. Then continue with the next symbol.
   4. **On success:**
      - Step text: `Found {count} use|uses of {name} · {secs}`.
      - Step detail: `text`, plus (when `left` is non-empty) `\n\nLeft out, generated or outside the repo:\n` followed by `- {p}` lines joined with `\n`.
      - Push `text` as a section.
8. **More than 5 symbols.**
   - `rest` = the remaining names, each as `` `{name}` ``.
   - Section: `Not looked up, there were too many: {rest joined ', '}.`
   - Step: `Left out {rest.len} more`, with `rest joined ', '` as the detail.
9. **Return** `<static-analysis>\n{sections joined "\n\n"}\n</static-analysis>`.

**D6-R18 `uses_of(symbol, uri, ask, where)`.**

1. **Set up.** `at = {textDocument: {uri}, position: symbol.selection_range.start}`.
2. **Head line.** `declared = where.path(uri)`. When it is `None`, print `null`, as the old app did. Then:
   ``head = "### `{name}`, {KINDS[kind] ?? 'declaration'} at {declared}:{sel.start.line+1}"``.
3. **Ask the server.** Concurrently:
   - `references = ask("textDocument/references", {...at, context: {includeDeclaration: false}})`. An error here propagates.
   - `items = ask("textDocument/prepareCallHierarchy", at)`. An error gives `None`.
4. **Callers.** `callers`: for each item, **sequentially**, `ask("callHierarchy/incomingCalls", {item})`. An error gives `[]`. Concatenate; there is no dedupe.
5. **Caller lookup.** `inside["{call.from.uri}:{r.start.line}"] = call.from.name` for every `from_range`. A later entry overwrites an earlier one.
6. **Sort and dedupe the references.**
   - Stable-sort by `locale_cmp(uri)`, then `start.line`.
   - Walk them in order:
     - `path = where.path(uri)`.
     - If `None`, add to `left` (ordered set): the lexical relative of the file path to `where.dir` for `file:` uris, otherwise the uri itself.
     - Skip `None` paths, and keys `"{path}:{line}"` already seen.
     - Push the site line: `- {where.line(path, line+1)}`, plus `` in `{caller}` `` when `inside["{uri}:{line}"]` is found.
   - `shown` = the first 80 sites. If there are more, add `- … and {n−80} more`.
7. **Who calls the callers.** For each of the first 20 `callers`:
   - Skip the caller if `where.path(call.from.uri)` is `None`.
   - `up = ask("callHierarchy/incomingCalls", {item: call.from})`, where `call.from` is the raw Value. An error gives `[]`.
   - `names`: for each `c` in `up` with a path `p`, ``"`{c.from.name}` ({p}:{c.from.sel.start.line+1})"``. Keep the first 8; if there are more, add `and {n−8} more`.
   - `reached` line: ``- `{from.name}` ({path}:{from.sel.start.line+1}) ← {names joined ', ' or 'nothing found'}``.
8. **Text.** Join with `\n`, keeping only the non-empty parts:
   - `head`
   - `{n} use|uses:\n{shown joined \n}`, or `No uses found.` when there are no sites
   - `Who calls the callers:\n{reached joined \n}`, only when `reached` is non-empty
9. Return `count = sites.len` and `left` in insertion order.

**D6-R19 `co_change(root, to, path, files, report)`.**

1. **Read history.** If `path` is empty, return `""`. Otherwise run `git -C root log {to || "HEAD"} -100 --full-diff --name-only --format=%x1f -- {path}`.
2. **Split into commits.** Split on `\x1f`. Split each chunk on `\n` and drop the empties. Keep the chunks with `1 ≤ len ≤ 40`.
3. **Count.** `counts`, an ordered map in first-seen order, counts each file in each kept commit, except `path` itself.
4. **Pick the frequent files.**
   - Keep entries with `n ≥ 3` and `n / commits.len ≥ 0.2`.
   - Stable-sort by `n` descending and take 8.
   - Format each as `- {file}: {n} of {commits.len}`, plus `, also in this change` when `file` is the `newPath` of any diff file.
5. **Step.**
   - Text: `{often.len || 'No'} {often.len == 1 ? 'file changes' : 'files change'} along in git history`.
   - Detail: `{commits.len} commits touching {path} looked at, of its last 100, ones over 40 files left out. A file counts when it's in at least 3 of them and 20%.`, followed by each `often` line, joined with `\n`.
6. **Return.**
   - `""` when `often` is empty.
   - Otherwise `<co-change>\nFiles that changed in the same commits as {path}, in its last {commits.len} commits:\n{often joined \n}\n</co-change>`.

**Reporter event order** (for D5's trail):
- `hold_checkout` (D6-R20): `status Waiting…`*, `status Checking out abc1234` (new hold only), `step Checked out abc1234 · 1.2s` (on every successful hold, shared or not).
- `blast_radius`, statics: `status Starting …`, progress `status`*, `step Started …`, `status Finding what the lines declare`, `step Line(s) … in …`, then per symbol `status Finding uses of …` and `step Found …` or `step Couldn't find …`, and possibly `step Left out N more`.
- `blast_radius`, co-change: its single step can come at any point, because the two run concurrently.

### 6.7 Head-commit worktree (`checkout.rs`)

**D6-R20 `hold_checkout(root, to, report, cancel) -> Hold`.**

If `to` is empty, the change is uncommitted: return `Hold{dir: root}` with a no-op release.

Global state, which lives for the process: `holds: Mutex<HashMap<root, Arc<HoldEntry{to, count, ready: Shared<Result<PathBuf>>, freed: Notify/watch}>>>`.

Loop:
1. If cancelled → `Err(cancelled)`.
2. **A hold exists for another `to`:**
   - `report.status("Waiting for a blast radius at {held.to[..7]} to finish")`.
   - Call `yielders[root]()` if registered. This lets a warm change map let go (D6-R33).
   - Await `freed` **or** cancellation; cancellation → `Err`.
   - `continue`.
3. **No hold:**
   - `report.status("Checking out {to[..7]}")`.
   - Insert a new entry with `count 0` and `ready = checkout_at(root, to)`, shared.
4. `count += 1`. `release()` is idempotent per `Hold`: it decrements, and when the count reaches 0 it removes the map entry and signals `freed`.
5. Await `ready`.
   - **Ok:** `report.step("Checked out {to[..7]} · {secs}", Some(dir))` and return.
   - **Err:** release, then return the error. Concurrent holders of the same failed entry each fail and release.

`Hold` implements `Drop` → `release()`, so a cancelled D5 job never leaks a hold. The old code released in `finally`.

**D6-R21 `checkout_at(root, to)`.** There is **one analysis worktree per repo**, at `repo_dir(root)/analysis`, moved from commit to commit so the servers' indexes stay mostly valid.

1. `top = git -C {dir} rev-parse --show-toplevel` (trimmed; an error gives `""`).
2. **If `top` is non-empty and equals `realpath(dir)`**, reuse the worktree:
   `git -C {dir} -c advice.detachedHead=false checkout -q --detach --force {to}`.
3. **Otherwise** (missing, or not a worktree any more, e.g. a plain folder inside another repo), create it fresh:
   1. `rm -rf dir`;
   2. `mkdir -p parent(dir)`;
   3. `git -C {root} worktree add -q --detach --force {dir} {to}`. `--force` takes over a stale registration.
4. `borrow_build_inputs(root, dir)`.
5. Return `realpath(dir)`.

**Cleanup:** none. The worktree and `repo_dir(root)/clangd/` persist and are reused. A broken one is replaced by step 3.

**D6-R22 `borrow_build_inputs(root, dir)`.**
- `packages` = the parent folder (`.` for the top) of every path in `git -C root ls-files -- package.json */package.json`. A git pathspec `*` matches across `/`, so this is any depth.
- For each package:
  1. Skip it if `dir/pkg` doesn't exist.
  2. If `root/pkg/node_modules` exists and `dir/pkg/node_modules` doesn't, **symlink** `dir/pkg/node_modules` → `root/pkg/node_modules`.
     - Deliberate fix: check the target with `symlink_metadata`. A dangling link there is removed and re-linked; the old code threw EEXIST and failed the checkout.
  3. If `root/pkg/.svelte-kit` exists, copy it recursively into `dir/pkg/.svelte-kit`, overwriting, and skip every path that starts with `root/pkg/.svelte-kit/output`. These are SvelteKit's generated types; its tsconfig points at sources beside them.

**D6-R23 Yielders.** `yielders: Mutex<HashMap<root, Arc<dyn Fn() + Send + Sync>>>` holds callbacks for "let go when asked". Only the change map registers one (D6-R33).

### 6.8 Change map build (`changemap.rs`)

Constants:

| Constant | Value |
|---|---|
| `MAX_TOUCHED` | 60 |
| `MAX_REFERENCES` | 100 |
| `MAX_MEMBERS` | 30 |
| `IDLE_MS` | 180 000 |
| `HEAD_LINES` | 30 |

Sets and patterns:

- `OPENS = {COMPONENT, 5, 10, 11, 23}`.
- `TYPEISH = {10, 11, 23, 26}`.
- `IMPORT = ^\s*(import(?-u:\b)|export\s*(\*|\{[^}]*\}\s*from)|#\s*include(?-u:\b))`.
- `markup(path) = /\.(svelte|[jt]sx)$/`.

The map has no progress UI. Its reporter `to_log` sends `status` to `log("map", text)` and drops `step`.

**D6-R24 `changed_lines(file)`** → `{touched: IndexMap<u32 line0, hunk_id>, added: Set<line0>, removed: IndexMap<line0, count>}`. For each hunk:

1. `last = None`.
2. For each line:
   - If `new` is set: `last = new − 1`.
   - **`add` with `new`:** `touched[new−1] = hunk.id` and add `new−1` to `added`.
   - **`del`:** `at = last ?? max(hunk.newStart − 1, 0)`; `touched[at] = hunk.id`, which overwrites the value but keeps the key's position; `removed[at] += 1`.

**D6-R25 `head_end(text, from, last) -> line`.**
1. `depth = 0`.
2. Scan lines `n` from `from.line` to `min(last, from.line + 30)`. On the first line, start at column `from.character` (UTF-16 → byte); on later lines, start at column 0.
3. For each character:
   - `( [ <` → `depth += 1`.
   - `) ]`, or `>` not preceded by `=` → `depth = max(0, depth − 1)`.
   - At `depth == 0`, a `{`, or a `=` followed by `>` → return `n`.
4. Nothing found → return `from.line`.

**D6-R26 `signature_changed(symbol, touched_lines, text)`.** Here `hit(a, b)` means "any touched line in `[a, b]`".
1. **`kind == COMPONENT`:** return true when a child named `Props` has its range hit, or when any touched line's text matches `\$props\s*\(`.
2. **Type-like:** when `kind ∈ TYPEISH`, or `text[start]` matches `^\s*(export\s+)?(declare\s+)?(type|interface|enum)\s` → `hit(range.start.line, range.end.line)`.
3. **Otherwise:** `outside(symbol) || (kind == 5 && children.any(outside))`, where `outside(s) = hit(s.range.start.line, head_end(text, s.selection.start, s.range.end.line))`.

**D6-R27 `wholly(range, lines)`** is true when every line in `[start.line, end.line]` is in `lines`.

**D6-R28 `use_kind(line, start16, end16, markup) -> UseKind`.** `before = line[..start]` and `after = line[end..]`, in UTF-16 units. The first rule that matches wins:
1. `markup` and `before` matches `<\/?\s*$` → `render`.
2. `markup`, `before` matches `<[A-Z][\w.]*\s[^<>]*$` (with `\w` ASCII), and `after` matches `^\s*[=}]` → `prop`.
3. `after` matches `^\s*\(`, or `before` matches `\bnew\s+$` → `call`.
4. `after.trim_start()` starts with `+=`, `-=`, `++` or `--`, or with `=` not followed by a second `=` → `write`.
5. Any of:
   - `before` matches `(:|\bextends|\bimplements|\bas|\bsatisfies|\||&)\s*$`;
   - `line` matches `^\s*(export\s+)?(type|interface)\b`;
   - not `markup` and `count('<', before) > count('>', before)`

   → `type`.
6. Otherwise → `read`.

**D6-R29 `imported_names(text_lines) -> Vec<Position>`.**
1. `source = lines joined '\n'`.
2. For each match of `(?-u:\b)import\s+(type\s+)?([\s\S]*?)\s+from\s+['"]` (leftmost-first, lazy, global):
   - `clause` = group 2.
   - `offset = m.start + m.text.find(clause, from = m.text.find("import") + 6)`.
3. For each match `n` of `([A-Za-z_$][\w$]*)(\s+as\s+([A-Za-z_$][\w$]*))?` in `clause`:
   - Skip it if group 1 is `type` or `as`.
   - Otherwise `name = group3 ?? group1`, and its position is `offset + n.start + (group3 ? n.text.rfind(name) : 0)`.
4. Convert each byte offset into `{line, character (UTF-16)}`.

The side-effect-import quirk is kept on purpose: `import './x.css'` lazily runs on to the next `from`, and its words become names. The `regex` crate's leftmost-first semantics give the same matches as JS here.

**D6-R30 Reader.** `Reader::new(root, dir, files, cancel)`. It is created once per change and kept warm (D6-R33).

Fields:
- `notes: Vec<String>`: reader-level and persistent; included in every answer.
- `sessions: Server → Shared<Result<Session|Missing>>`.
- `trees: path → Shared<Vec<DocumentSymbol>>`: errors give `[]`.
- `texts: path → Shared<Vec<String>>`: a read error gives `[]`; split on `\n`.
- `where_`, `lines: newPath → changed_lines(f)`.
- `added_files`: the `newPath` of files with status `added`.

Helpers:
- **`session(path)`:**
  - `server_for(path)`, or `None`.
  - Start that server's session once, with `first = path` and the `to_log` reporter.
  - On `Missing(m)`: push `m` to `notes` once and return `None`.
- **`check_path(p)`:** normalise lexically (`a/../b` → `b`, `''` → `.`). If it is absolute or starts with `..` → `Err("{p} isn't in the repo")`.
- **`node(path, symbol, parent?, text?) -> MapNode`:**
  - `at = symbol.selection.start`.
  - `id = "{path}:{at.line}:{at.character}"` (0-based).
  - `name`.
  - `kind`: `"type"` when `text[range.start.line]` matches `^\s*(export\s+)?(declare\s+)?type\s` (the TS server lists type aliases as variables); otherwise `KINDS[kind] ?? "declaration"`.
  - `path`, `line = at.line + 1`, `char = at.character`.
  - `hunks`: each distinct hunk id in `touched`, in insertion order, for touched lines within `[range.start.line, range.end.line]`.
  - `status`: no hunks → `affected`. Otherwise `added` when the file is in `added_files` or `wholly(range, lines.added)`, else `modified`.
  - `signature` = true only when `hunks` is non-empty, `text` was given, and `signature_changed(symbol, touched keys, text)`.
  - `plus`/`minus`, only when `hunks` is non-empty: `plus` is the count of `added` lines in range; `minus` is the sum of the `removed` counts at lines in range.
  - `newFile` when the file is in `added_files`.
  - `parent` when given.
  - `members` when `kind ∈ OPENS` and the symbol has children.
- **`at(path, line0) -> Option<Found{node, top}>`:**
  1. `session(path)`, or `None`.
  2. Load `tree` and `text`. If `IMPORT` matches `text[line]` → `None`.
  3. Pick `top` and `inner`:
     - **Svelte:** `top = component(path, tree, text)`; `inner` = the first of `declarations_at(tree, [line], svelte, path)` whose kind isn't `COMPONENT`.
     - **Others:** `top = symbols_at(tree, [line], none, None, outermost=true)[0]`; `inner = symbols_at(tree, [line])[0]`.
  4. No `top` → `None`.
  5. `outer = node(path, top, None, text)`.
  6. `node` = `outer` when `inner` is none or has the same `selection.start` as `top`; otherwise `node(path, inner, outer.id, text)`.
  7. Return `{node, top: outer}`.
- **`component(path, tree, text)`:**
  - `range = (0,0)–(max(len−1, 0), 0)`.
  - `selection = script.selection ?? range`, where `script` = the first top-level symbol named `script`.
  - `children = script.children ?? []`.
  - `name = basename(path)`, `kind = COMPONENT`.
- **`touches(path, ref) -> bool`:**
  - `false` when there are no touched lines or no session.
  - `true` for Svelte: a component's file is touched, so whatever is in it might be.
  - Otherwise `symbol = find_symbol(tree, ref.line−1, ref.char)`. Return `symbol.is_none() || any touched line in symbol.range`.

**`Part`** collects nodes and edges for one answer, each once.
- `nodes`: an IndexMap by id. The first node wins.
- `edges`: an IndexMap keyed by `"{from}>{to}"`. Adding an existing key merges: `count +=`, `added ||=`. The first edge's `use`, `sample`, `at` and `broken` are kept.
- `add(map)`: merge in another map's nodes and edges, copying edges, and append its notes uniquely.
- `done(reader_notes)`: `{nodes, edges, notes: unique([...reader_notes, ...part.notes])}`.

**`map()`** builds the first map:
1. **Collect what the change touches.** For each file, in diff order:
   - Skip binary files.
   - **Deleted file:** add the node `{id: "{oldPath}:file", name: basename(oldPath), kind: "file", path: oldPath, line: 1, char: 0, status: "removed", hunks: all hunk ids}` and continue.
   - **Otherwise:** for each touched line of `newPath`, in insertion order: `found = at(newPath, line)`. If found and its `top.id` isn't in the part yet, add `top` and push it to `touched`.
2. **Cap.** When `touched.len > 60`, push to the **reader** notes: `Uses of {n−60} more declarations weren't looked up.`
3. **Look up uses.** For each of the first 60: `part.add(users(node))`. If `node.members` and `kind != "component"`, also `part.add(members(node))`.
4. Return `part.done(notes)`.

**`users(target)`** finds where `target` is used:
1. If cancelled → `Err`. `path = check_path(target.path)`. No session → empty.
2. `refs = ask("textDocument/references", {textDocument: {uri: open(path)}, position: {line: target.line−1, character: target.char}, context: {includeDeclaration: false}})`. An error gives `[]`.
3. **For each of the first 100 refs:**
   1. `at = where.path(uri)`. Skip when `None`.
   2. `line = start.line`; `user = at(at, line)`. Skip when it is `None`, or when `user.node.id` or `user.top.id` equals `target.id`.
   3. Add `user.top` and `user.node`.
   4. Add the edge `{from: user.node.id, to: target.id, count: 1, added: lines[at].added ∋ line, use: use_kind(text[line], start.char, end.char, markup(at)), sample: slice160(js_trim(text[line])), at: line+1}`.
   5. Record the site.
4. **Broken uses.** When there are sites and `touches(path, target)`:
   - Get `errors(at)` for each distinct site path, concurrently. No session gives `[]`.
   - For each site, take the first error with `start.line ≤ site.line ≤ end.line`.
   - If that error exists, and the edge `site.from>target.id` exists without `broken`, set `broken = slice_units(first line of message, 200)`.
5. If `refs.len > 100`, push to the part notes: `Only the first 100 uses of {target.id} were followed.`
6. Return `part.done(notes)`.

**`uses(source)`** finds what `source` uses:
1. If cancelled → `Err`. `path = check_path(source.path)`. No session → empty.
2. Open the file and load its text.
3. **`link(from, to{uri, line}, use, sample, site?)`:**
   - `at = where.path(uri)`. Skip when `None`.
   - `target = at(at, to.line)`. Skip when it is `None`, or when `target.top.id` or `target.node.id` equals `source.id`.
   - Add `target.top` and `target.node`.
   - Add the edge `{from, to: target.node.id, count: 1, added: false, use, sample, at: site+1 when site is set}`.
4. **Svelte, or `source.kind ∈ {"file", "tests"}`:**
   - For each name in `imported_names(text)`: `def = first(locations(ask("textDocument/definition", {textDocument: {uri}, position: name})))`. An error gives none.
   - If there is a `def`: `link(source.id, def, "import", slice160(js_trim(text[name.line])), name.line)`.
   - Then return.
5. **Others:**
   1. `symbol = find_symbol(tree, source.line−1, source.char)`.
   2. `callers` = the symbol's children when `symbol.kind ∈ OPENS`; `[symbol]` otherwise; `[]` when there is no symbol.
   3. For each of the first 30 callers:
      1. `items = ask("textDocument/prepareCallHierarchy", {textDocument: {uri}, position: caller.selection.start})`. An error gives `[]`.
      2. For each item, `calls = ask("callHierarchy/outgoingCalls", {item})`. An error gives `[]`.
      3. For each call, `site = call.fromRanges[0]?.start.line`, and `from = site.map(|s| at(path, s))`.
      4. Run `link(from?.node.id ?? source.id, {uri: call.to.uri, line: call.to.selection.start.line}, "call", site ? slice160(js_trim(text[site])) : "", site)`.
   4. If `callers` is empty, push to the part notes: `Couldn't find what {source.id} uses.`

**`members(parent)`** finds what is in `parent`:
1. If cancelled → `Err`. `path = check_path(parent.path)`. No session → empty.
2. `symbol` = `component(...)` for Svelte, `find_symbol(tree, parent.line−1, parent.char)` otherwise.
3. `members` = the symbol's children whose `text[child.selection.start.line]` doesn't match `IMPORT`, each built with `node(path, child, Some(parent.id), text)`. Add them all.
4. For the first 30 members whose status isn't `affected`: `part.add(users(member))`.

**`close()`** awaits each started session and closes it, ignoring errors.

**`locations(answer)`** accepts what a definition answer can be: an array, a single value, or null. Each element becomes:
- `{uri: targetUri, line: targetSelectionRange.start.line}` for a LocationLink;
- `{uri, line: range.start.line}` for a Location;
- nothing otherwise.

**`ask(reader, way, node)`** dispatches: `users` → `users`, `uses` → `uses`, `members` → `members`.

### 6.9 Warm readers and memo (`changemap.rs`, `api.rs`)

**D6-R33 `with_reader(root, from, to, use)`.** Global `warm: Mutex<HashMap<root, Arc<Warm>>>`, with **one warm reader per repo**. `key = "{from}..{to}"`.

1. **Entry for another key:** `close()` it and drop it.
2. **No entry:** create one.
   - `stop` is a new token.
   - `reader` is a shared future that does three things in order:
     1. `files = parse_diff(read_diff(root, from, to))`;
     2. `hold = hold_checkout(root, to, to_log, stop)`, storing `release`;
     3. `Reader::new(root, hold.dir, files, stop)`.
   - Register `warm[root] = entry` and `yielders[root] = yield_now`.
     - `yield_now`: set `wanted = true`, and if `busy == 0`, close.
   - If `reader` fails → `close()`.
3. **Use it.**
   - Clear the idle timer, then `busy += 1`.
   - `result = use(reader.await?)`.
   - Finally: `busy -= 1`. When it reaches 0: if `wanted` → `close()`; otherwise schedule `close()` after **180 000 ms**.
4. **`close()`:**
   - cancel the timer;
   - remove `warm[root]` and `yielders[root]` only if they are still this entry's;
   - cancel `stop`;
   - await `reader.close()`, ignoring errors;
   - release the hold.

Quirk, kept on purpose: when the reader's own `hold_checkout` has to wait for a blast hold at another commit, it calls the map's *own* `yield_now`. `wanted` becomes true, so the reader closes as soon as this first use completes.

**D6-R34 `get_change_map(range)`.**
1. `root = repo_root(repo)`; then `from = resolve_start(root, start)` and `to = resolve_commit(root, stop)`, concurrently.
2. `key = "{root}\0{from}\0{to}"`.
3. The process-lifetime memo `maps: Mutex<HashMap<key, Shared<Result<ChangeMap>>>>` holds the in-flight or done future: `with_reader(root, from, to, |r| r.map())`. Concurrent callers share it.
4. A failure removes the key, so a retry asks again.
5. A commit's map never changes, and there is no other invalidation.

**`expand_change_map(range, way, node)`** resolves the same way and calls `with_reader(..., |r| ask(r, way, node))`. It is not memoised.

### 6.10 Layout (`map/layout.rs`, pure)

Constants:

| Constant | Value | Exported |
|---|---|---|
| `MAX_PER_FILE` | 6 | |
| `MAX_USERS` | 5 | |
| `NODE_W` | 212 | ✓ |
| `NODE_H` | 46 | ✓ |
| `HEAD_H` | 40 | ✓ |
| `ROW_H` | 26 | ✓ |
| `GAP_X` | 84 | ✓ |
| `GAP_Y` | 14 | |
| `LOOP` | 36 | |
| `WAY_H` | 8 | |
| `BAND_PAD` | 14 | |
| `BAND_TOP` | 36 (= 22 + 14) | |
| `BAND_GAP` | 40 | |
| `STUB` | 12 | |
| `LANE` | 6 | |
| `RADIUS` | 6 | |
| `LONE` | `""` | |

Derived: `W = NODE_W + GAP_X = 296`. `TEST = (\.|_)(test|spec)\.[^/]+$|(^|/)(tests?|__tests__)/`. `touched(n) = n.status != affected`.

**D6-R35 `merge(maps…)`.**
- **Nodes** by id: `{...earlier, ...later}`. Fields absent in a later node keep their earlier values; for example `parent` survives. A node keeps the position of its first occurrence.
- **Edges** by `from>to`: a later edge replaces the whole value, at the first position.
- **Notes:** unique, in order.

**D6-R36 `fold(map) -> Vec<FoldedNode>`.**
1. `nodes` = an IndexMap of `{...n, folded: 0}` in map order.
2. `tops` = the nodes without `parent`, grouped by `path` in first-seen order.
3. For each path group:
   - `changed = touched(list)`; `test = TEST.matches(path)`.
   - `many = changed.len > 6 || (changed.len > 1 && changed.all(newFile))`.
   - `folding = test ? list : many ? changed : []`. Skip the group when `folding.len < (test ? 1 : 2)`.
4. For a folded group, insert or overwrite `id = "{path}:file"`. An overwrite happens when it already exists, e.g. a deleted file's node, and keeps the original position. The node:

   | Field | Value |
   |---|---|
   | `name` | the last path segment |
   | `kind` | `tests` or `file` |
   | `path`, `line`, `char` | `path`, `1`, `0` |
   | `status` | `added` when all folded nodes are added; else `modified` when any is touched; else `affected` |
   | `hunks` | the concatenation of the folded nodes' hunks |
   | `members` | true |
   | `signature` | set when any folded node has it |
   | `plus` / `minus` | sums of `plus ?? 0` / `minus ?? 0`, only when any folded node has `plus` |
   | `folded` | `folding.len` |

   There is no `newFile` and no `parent`.
5. Set `parent = file id` on each folded node.
6. Return `nodes.values()`.

**D6-R37 `layout(map, open, prev) -> MapLayout`.** Port it step by step. Every "ordered" collection is an IndexMap or a Vec in insertion order.

**Ends and drawn uses**

1. `nodes = fold(map)`; `by_id`.
2. `chain(id)`: the node, then its parent while that parent exists in `by_id`, and so on up.
3. `end_of(id)`, memoised:
   - `box = chain.last.id`;
   - `anchor = (open ∋ box && chain.len > 1) ? chain[len−2].id : box`.
4. **`drawn`**, keyed by `"{a.anchor}>{b.anchor}"`. For each `map.edges` entry with both ends in `by_id`:
   - Skip it if `a.anchor == b.anchor`, or if `a.box == b.box && open ∌ a.box`.
   - Existing key: `count +=`, `added ||=`, `at = min(at, e.at ?? ∞)`, `broken ??= e.broken`.
   - New key: `{from: a.anchor, to: b.anchor, from_box: a.box, to_box: b.box, count, added, use, sample, at: e.at ?? ∞, broken: e.broken if non-empty}`.
5. `lines = drawn.values()`.

**Boxes and crowds**

6. `boxes` = an IndexMap of the nodes that have no parent, or whose parent isn't in `by_id`, in node order.
7. **Crowds.** For `users` in `[true, false]`, in that order:
   - `links = lines` with `from_box != to_box`.
   - `outs` = `links` grouped by `users ? from_box : to_box`; `ins` = grouped by `users ? to_box : from_box`; `other(l) = users ? l.to_box : l.from_box`.
   - `lone` = the boxes, in box order, that:
     - are `affected`;
     - are not open;
     - are not in `ins`;
     - have exactly **one** distinct `other()` over `outs[id] ?? []`.
   - For each `(near, crowd)` in `lone` grouped by `other(outs[b.id][0])`:
     1. `id = "{near}:{users ? 'users' : 'uses'}"`.
     2. Work out `rest`:
        - **With `prev`:**
          - `counted = prev ids ∋ id`;
          - `shown` = the crowd members in prev ids;
          - `room = counted ? 0 : max(0, 4 − shown.len)`;
          - `rest` = the crowd members **not** in prev ids, after dropping the first `room` of them;
          - if `!counted && rest.len < 2`, skip this crowd.
        - **Without `prev`:** skip the crowd if `crowd.len ≤ 5`; otherwise `rest = crowd[4..]`.
     3. Skip if `rest` is empty.
     4. Insert the box `{id, name: "{rest.len} more {users ? 'users' : 'used'}", kind: "more", path: "{distinct rest paths} files", line: 0, char: 0, status: affected, hunks: [], folded: rest.len}`.
     5. Remove `rest` from `boxes`.
     6. `side(l) = users ? from_box : to_box`. `merged` = the lines whose `side` is in `rest`. Remove them from `lines`, then **push** `{...merged[0], (users ? from/from_box : to/to_box) = id, count: Σ count, added: any}`.
8. `links = lines` with `from_box != to_box`.

**Sizes and users**

9. **Sizes.**
   - `members` = the nodes with a `parent` in `open`, grouped by parent.
   - `linked` = every `from` and `to` in `lines`.
   - For each box:
     - **Closed:** `h = 46`, no rows, `hidden 0`, `users 0`.
     - **Open:**
       - `rows` = the members that are touched or in `linked`, stable-sorted by `(line, char)`; row `i` gets `y = 40 + 26·i`.
       - `hidden = members.len − rows.len`.
       - `h = 40 + (rows.len + (hidden > 0 ? 1 : 0))·26 + 6`.
10. **Users.** For `links` grouped by `to_box`: `box.users` = the number of distinct `from_box` values.

**Groups**

11. **Union-find.**
    - `parent[id] = id` for every box.
    - For each link where both boxes are known: `parent[find(from_box)] = find(to_box)`. There is no path compression.
    - Group the box keys by `find`.
    - `group_of[id]` = `find(id)` when the group has more than one box, `LONE` otherwise.
12. **Helpers.** `changed_in(ids)` counts the touched boxes. `by_place(a, b) = locale_cmp(a.path, b.path).then(a.line − b.line)`.

**One band: `tree_band(ids)`**

Global maps used from here on: `col`, `ys` (ordered), `tree`, `routes`. Both boxes and waypoints have `col` and `ys` entries.

13. **Kids and ups.** For each link with both boxes in the band, `key = "{from_box}>{to_box}"`:
    - the first time a key is seen, push `to_box` onto `kids[from_box]` and `from_box` onto `ups[to_box]`;
    - `at[key] = min(at[key] ?? ∞, l.at)`.
14. **Order the kids.** Stable-sort each `kids[from]` by `at["from>k"]`, then `by_place`.
15. **Roots.**
    - `order` = `ids` sorted by touched first, then `by_place`.
    - `roots` = the ids in `order` with no `ups`.
16. **Back edges.**
    1. Run a DFS from each root in turn. Mark a node `open` on entry and `done` on exit. For each kid `k`: if it is `open`, add `"n>k"` to `back`; else if it is unvisited, visit it.
    2. Then go through `order`, stable-sorted by `outward = kids.len − ups.len` descending. Each id that is still unvisited is pushed onto `roots` and visited. This is a loop that nothing outside uses.
    3. `forward(a, b) = back ∌ "a>b"`.
17. **Depth.** `depth(n)` = `max(−1, depth of each forward up) + 1`, memoised. Compute it for every id.
18. **Pull roots right.** For each `r` in `ids` with no `ups`:
    - `next` = the depths of its forward kids;
    - if `next` is non-empty, `depth[r] = max(0, min(next) − 1)`.
    - Then `col[id] = depth[id]` for every id.
19. **Place.** `floor`: per-column map; `cursor = 0`; `seen`.
    - `place(n)`:
      1. `mine` = the forward kids not yet seen. Mark them all seen and set `tree[k] = n` **before** recursing.
      2. Recurse `place(k)` for each `k` in `mine`, in order.
      3. `h = size(n).h`, `c = depth[n]`.
      4. `want` = `(ys[mine[0]] + ys[last] + h(last)) / 2 − h/2` when `mine` is non-empty, `cursor` otherwise.
      5. `y = max(want, floor[c] ?? 0)`; `ys[n] = y`; `floor[c] = y + h + 14`; `cursor = max(cursor, y + h + 14)`.
    - For each root not yet seen: mark it seen, then `place(root)`.
20. **Waypoints.** Call `ways(ids)`:
    1. `taken[c]` = the `[y, y+h]` spans of the band's boxes, per column.
    2. `centre(id) = ys[id] + (size(id)?.h ?? 8)/2`.
    3. For each link in the **global** `links`, in order, whose `from_box` is in the band and whose `key` isn't in `routes` yet:
       - `a = col[from_box]`, `b = col[to_box]`, `step = b > a ? 1 : −1`.
       - For `c` from `a + step` up to, but not including, `b`, and only when `a != b`:
         1. `id = "{key}@{c}"`; `t = (c − a)/(b − a)`.
         2. `want = centre(from) + (centre(to) − centre(from))·t − 4`.
         3. `busy = taken[c]`, sorted by top.
         4. `best = want`, `off = ∞`, `above = −∞`.
         5. For each `[top, bottom]` in `busy` followed by `[∞, ∞]`:
            - `lo = above + 7`, `hi = top − 7 − 8`;
            - if `hi ≥ lo`: `y = clamp(want, lo, hi)`, and if `|y − want| < off`, then `best = y` and `off = |y − want|`;
            - `above = max(above, bottom)`.
         6. `col[id] = c`; `ys[id] = best`; push `[best, best + 8]` onto `taken[c]`; append `id` to the way.
       - `routes[key]` = the way, which is `[]` when `a == b`.

**Grid for lone boxes: `grid_band(ids, per)`**

21. Sort `ids` by `by_place`. Item `i` goes in column `c = i % per`, at `ys = floor[c] ?? 0`; then `floor[c] = y + h + 14`.

**Stacking the bands**

22. **Parts.**
    - `parts` = the box keys grouped by `group_of`, in first-seen order. Take `lone = parts.remove(LONE)`.
    - `bands` = `parts.values()`, stable-sorted by `changed_in` descending, then `len` descending.
    - `top = 36`, `widest = 1`.
    - `stack(ids, lay)`:
      1. `before` = the current `ys` keys; run `lay()`.
      2. `placed` = the new `ys` keys, in insertion order. These are boxes **and** waypoints.
      3. `least = min ys`; `most = max(ys + (size?.h ?? 8))`.
      4. Shift each placed entry: `ys −= least − top`.
      5. `top += most − least + 14 + 40 + 36`.
      6. `widest = max(widest, max(col[id] + 1 for the box ids))`.
    - Stack each band with `tree_band`, then, if there are lone boxes, `stack(lone, grid_band(lone, max(2, widest)))`.
23. **Boxes** in `boxes` key order: `{...size, x: col·296, y: ys}`.

**Routing the lines**

24. **`y_of(anchor, box)`.**
    - For a row: `b.y + row.y + 13`.
    - Otherwise: `b.y + (open ? 40 : 46)/2`.
25. **Runs.** For each line `i`:
    - `a = col[from_box]`, `b = col[to_box]`. If they are equal, the plan is `None`.
    - Otherwise:
      - `dir = sign(b − a)`; `way = routes["{from_box}>{to_box}"] ?? []`; `heights = [y_of(from)]`.
      - For `c = a, k = 0` while `c != b`:
        - `next = (c + dir == b) ? y_of(to, to_box) : ys[way[k]] + 4`;
        - push `Run{line: i, gap: 2·min(c, c+dir) + 1, owner: from_box, last: c + dir == b, from: heights.last, to: next}`;
        - push `next` onto `heights`.
26. **Arriving together.** Group the `last` runs by `"{gap}|{line.to}"`. For each `last` run in a group with more than one run, `owner = "→{line.to}"`. Then `owner_of["{line}|{gap}"]` = the run's owner.
27. **Lanes.** For each gap, in first-seen order:
    1. `spans` = the runs grouped by `owner`. Each span is `{lo: min of from/to, hi: max, start: first run's from}`.
    2. Stable-sort `spans` by `lo`, then `start`.
    3. Assign lanes greedily. `ends = []`. For each span, `i` = the first index with `ends[i] + 6 < span.lo`; if there is none, push `−∞` and use the new index. Then `ends[i] = span.hi` and `index[owner] = i`.
    4. `middle = ((gap−1)/2)·296 + 212 + 42`; `step = min(6, 52 / max(1, ends.len − 1))`.
    5. `lane["{gap}|{owner}"] = middle + (i − (ends.len − 1)/2)·step`.
28. **Shaped lines.** `secondary = from_box != to_box && tree[to_box] != from_box`.
    - **No plan** (same column): a loop.
      - `ya = y_of(from)`, `yb = y_of(to)`, `x1 = from_box.x + 212`, `x2 = to_box.x + 212`.
      - `d = "M{x1},{ya} C{x1+36},{ya} {x2+36},{yb} {x2+12},{yb} L{x2},{yb}"`.
      - `mid = [x1 + 27, (ya + yb)/2]`; `inner = from_box == to_box`.
    - **Plan:**
      1. Start `points` with `[a·296 + (dir > 0 ? 212 : 0), heights[0]]`.
      2. For each crossing `k`, with `x = lane["{gap}|{owner_of[i|gap]}"]`:
         - push `[x, y0]` and `[x, y1]`;
         - push `[x, (y0+y1)/2]` onto `spines`;
         - when it is not the final crossing, with `cx = (c+dir)·296`, push the far and near box edges at `y1`: `[cx, y1], [cx+212, y1]` when `dir > 0`, `[cx+212, y1], [cx, y1]` otherwise.
      3. End with `[b·296 + (dir > 0 ? 0 : 212), heights.last]`.
      4. `d = rounded(points)`; `mid = spines[floor(len/2)]`; `inner = false`.

**Dots, trunks and heads**

29. **Dots and trunks.** Group the runs by `"{gap}|{owner}"`, skipping groups with fewer than 2 runs.
    - Setup:
      - `x = lane[key]`; `keys` = the `"{from}>{to}"` of each run's line;
      - `heights` = every run's `from` and `to`; `lo`, `hi` = their min and max;
      - `starts` = the set of the runs' `from` values.
    - **Dots.** For each distinct height `y`, in first-seen order: emit a `Dot{x, y, owner, lines: keys}` when either
      - `lo < y < hi`, or
      - `starts ∋ y`, some run has `to == y`, and some run has `to != y`.
    - **Arriving trunk** (owner starts with `→`):
      - `to` = the first run's line; `box = to.to_box`; `y = rs[0].to`;
      - `edge = gap < 2·col[to_box] ? box.x : box.x + 212`;
      - `Trunk{box: to_box, arrives: true, lines: keys, d: "M{x},{lo} L{x},{hi} M{x},{y} L{edge},{y}", x, y}`.
    - **Leaving trunk** (otherwise):
      - `side` is `right` when `gap == 2·col[owner] + 1`, `left` when `gap == 2·col[owner] − 1`, and none otherwise.
      - When there is a side and `starts.len == 1`:
        - `from = rs[0].from`; `edge = right ? box.x + 212 : box.x`;
        - `Trunk{box: owner, arrives: false, lines: keys, d: "M{edge},{from} L{x},{from} M{x},{lo} L{x},{hi}", x, y: from}`.
30. **Heads.** For each shaped line:
    - `end` = the point after the last `L` in `d`, i.e. the last point.
    - `dir = col[to_box] > col[from_box] ? 1 : −1`, so same-column loops get −1.
    - `key = "{to}|{dir}"`. The first line with a key creates the `Head` at `end`.
    - `added &&= l.added`; push `"{from}>{to}"` onto `lines`.

**Group bands and size**

31. **Groups.** These are emitted only when `parts.len + (lone ? 1 : 0) > 1`. Go over `parts`, in parts order (**not** the sorted band order), then lone.
    - `way_ys` = the ys of every route whose key starts with `"{box.id}>"`, for the group's boxes.
    - `top = min(box y, way_ys) − 36`.
    - `bottom = max(box y + h, way_ys + 8) + 14`.
    - `left = min box x − 14`; `right = max box x + 212 + 36`.
    - `files` = the distinct basenames of the touched boxes.
    - `label`:
      - lone: `Linked to nothing else here`;
      - otherwise `files[..3]` joined with ` · `, plus ` +{n−3}` when there are more than 3;
      - when that is empty, the first box's `path`.
    - `w = right − left`, `h = bottom − top`.
32. **Size.**
    - `columns = max(0, all col values) + 1`.
    - `width = columns·296 − 84 + 36`.
    - `height = max(0, top − 40 − 36)`.

**D6-R38 `rounded(points)`.** It draws right-angle paths with rounded corners.
1. Drop consecutive duplicate points.
2. Start with `d = "M{p0}"`.
3. For each interior point `b`, with neighbours `a` and `c`:
   - `turns = (a.y == b.y) != (b.y == c.y)`;
   - `r = min(6, |b−a|/2, |c−b|/2)`;
   - if it doesn't turn, or `r < 0.5`: append ` L{b}`;
   - otherwise: append ` L{toward(b,a,r)} Q{b} {toward(b,c,r)}`, where `toward(p, q, r) = p + (q − p)·r/|q − p|`.
4. End with ` L{last}`.

Points format as `{js_num(x)},{js_num(y)}`.

Also emit `segs: Vec<PathCmd>` (`M`, `L`, `Q`, `C`) for every `d`, for drawing and hit-testing. A `MapLine` carries both, and the `d` string stays the golden.

### 6.11 Heat (`map/heat.rs`, pure)

**D6-R39 `heat_of(boxes, lines) -> (heat: IndexMap<id, Heat>, warm: Set<"from>to">)`.** `MANY = 5`. `between` = the lines with `from_box != to_box`. `plural(n, one, many) = "{n} {n==1 ? one : many}"`.

1. **For each `(to, into)` in `between` grouped by `to_box`:**
   - Skip a missing box, an `affected` box, and a box of kind `tests`.
   - Setup:
     - `users` = the distinct `from_box` boxes, in first-seen order;
     - `tests` = the users of kind `tests`; `others` = the rest;
     - `count` = Σ over `others` of `kind == "more" ? folded : 1`;
     - `ids` = the ids of `others`.
   - **Broken.** `broken` = the distinct `from_box` of the lines with `broken`. If non-empty, add `{2, "{plural(broken.len, 'use', 'uses')} no longer type-check", broken}`.
   - **Signature.** If `box.signature && count > 0`, add `{tests.is_empty() ? 2 : 1, "Signature changed, {plural(count, 'user', 'users')}" + (tests.is_empty() ? ", no test" : ""), ids}`.
   - **Unchanged tests.** If `box.signature`, `tests` is non-empty, and every test is `affected`, add `{1, tests.len == 1 ? "Its test is unchanged" : "Its tests are unchanged", test ids}`.
   - **Many users.** If `count ≥ 5`, add `{1, "Used by {count}", ids}`.
2. **For each line in `between`, with `user = from_box` and `used = to_box`:** skip it if either box is missing or `user.kind == "more"`.
   - **Broken line:** add to `user` `{2, "Its use of {used.name} no longer type-checks: {broken}", [used.id]}`, and add `"{from}>{to}"` to `warm`.
   - **Else**, when `used.signature`, `used` isn't affected, `user` is affected, and `user.kind != "tests"`: add to `user` `{1, "{used.name}'s signature changed, this use wasn't", [used.id]}`, and add to `warm`.
3. **Per id**, in first-reason order: stable-sort the reasons by level descending. `Heat{level: reasons[0].level, reasons}`.

**D6-R40 `ranked(heat, limit = 5)`.**
1. Stable-sort the heat entries, from heat-map order, by:
   1. `level` descending;
   2. then the number of level-2 reasons descending;
   3. then the reason count descending.
2. Take `limit` ids.

The heat colour is `HEAT = mix(del, fg, 0.7)`. This is D2's `mix`, sRGB with round-half-even, equivalent to CSS `color-mix(in srgb, var(--del) 70%, var(--fg))`. It is computed per theme.

## 7. UI: ChangeMapView (`ui/map`)

### 7.1 State

`MapState` (the old `state.svelte.ts`) lives in the app state as `map_states: HashMap<String, MapState>`, keyed `"{repo}\0{start}\0{stop}"` (the page's repo string and `range.from`/`range.to`). There is one per change looked at, never evicted, and none survive a restart.

`MapState` fields:

| Field | Type | Meaning |
|---|---|---|
| `open` | `IndexSet<String>` | box ids opened into members |
| `asked`, `asking` | `HashSet<String>` | `"{id}:{way}"` |
| `more` | `Vec<ChangeMap>` | the answers to expansions |
| `failure` | `String` | |
| `view` | `{x, y, k}` | initially `{0, 0, 1}` |
| `origin` | `{x, y}` | initially `{0, 0}` |
| `selected` | `Option<String>` | |
| `previous` | `Option<MapLayout>` | |
| `fitted` | `bool` | |
| `query` | `Loading \| Ready(ChangeMap) \| Failed(String)` | new: the old code kept this in SvelteKit's query cache |

Answers arriving while another tab is shown are applied to the `MapState` all the same, so they are never lost.

View-local state is reset when the view is remounted:

| Field | Type |
|---|---|
| `found` | `String` |
| `flash` | `Set` |
| `hovered` | `Option<id>` |
| `line` | `Option<line key>` |
| `tip` | `Option<{x, y, text, left}>` |
| `pick` | `Option<diff Layout>` |
| `char` | `f32`, default 7.5 |
| `legend_lit`, `bundle` | `Option<Focus>` |
| `card`, `peek` | `Option<id>` |
| `lit_hover` | `Option<Set>` |
| `pinned` | `Option<{key, ids}>` |
| `first_open` | `bool` |
| `dragging` | `bool` |
| `size` | `{w, h}` |

**Derived on each view build**, cheap except for `layout`:

- `map = merge(query, ...st.more)`.
- `drawn = layout(map, st.open, st.previous)`. Then `st.previous = drawn`.
  - Recompute it only when `map` or `open` changed. Keep a `layout_version` that bumps on each recompute. Old Svelte `$derived` did the same.
  - The new layout's lines fade in: `opacity 0→1`, **180 ms**, **160 ms** delay, ease-out; none under reduced motion.
- `hot = heat_of(drawn.boxes, drawn.lines)`.
- `broken` = the `from_box` of every line with `broken`.
- `line_by_key`.
- `focus`, `preview`, `labels`, `shown`, `within`. See below.

### 7.2 Constants

- `PAD = 28`.
- Zoom: `MIN_ZOOM = 0.15`, `MAX_ZOOM = 2.5`; the buttons step ×1.25 / ÷1.25.
- `W = 296`.

Status styles:

| Status | Border | Fill | Other |
|---|---|---|---|
| added | `add` | `add` at 12 % | |
| modified | `mod` | `mod` at 12 % | |
| removed | `line` | `subtle` at 40 % | name struck through, whole box opacity 0.7 |
| affected | `line` at 80 % | none (the canvas and lines show through) | |

`DOT` (8 px circles on rows):

| Status | Style |
|---|---|
| added | fill `add` |
| modified | fill `mod` |
| removed | fill `faint` |
| affected | 1 px `faint` ring, no fill |

`USES`:

| UseKind | Label |
|---|---|
| call | `calls` |
| render | `renders` |
| prop | `passes` |
| type | `as a type` |
| write | `writes` |
| read | `reads` |
| import | `imports` |

Line tones and weights:

- **Tone:** `heat` when `l.broken` is set, or when `warm ∋ l`, `focus` is set and `in_branch(l)`. Otherwise `new` when `added`, else `old`.
- **Stroke colour by tone:** heat → `HEAT`, new → `fg`, old → `faint`.
- **Weight:** `min(1 + log2(count), 3) + (added ? 0.5 : 0)`, in map units.

Box predicates:

- `made_up(n)` = kind ∈ {file, tests, more}.
- `imports(n)` = kind ∈ {component, file, tests}.
- `opens(n) = (members || made_up) && kind != more`.
- `can_ask(n, way) = status != removed && kind != more && (way == uses || !made_up) && asked ∌ "{id}:{way}"`.

### 7.3 Layout tree and dimensions

Sizes are in px. Rounded radii use D2's scale, where R = theme `--radius` (default 10): md = 0.75R, xl = 1.5R, 2xl = 2R, full = pill.

```
column (fills the tab body)
├─ [query Failed]  centred block, padding 96px 16px:
│     "Couldn't map the change"  13px medium fg
│     {error}                    mono 12px muted, margin-top 4
├─ [Loading]       centred column, padding 96px 16px:
│     spinner 16px (2px ring ink-soft at 40 %, top arc ink, 1 s linear spin)
│     "Reading the change with the language servers"   13px medium, margin-top 12
│     "Finding what it changes and what uses it, at the head commit. A first run indexes the repo."
│                                                      12px muted, max-width 384, margin-top 4
└─ [Ready]
   ├─ toolbar strip  row, gap 16, padding 8px 16px, bottom border line, 11.5px muted; above the canvas
   │   ├─ summary(map)
   │   ├─ found (fg)  |  else hint (faint):
   │   │    "click to focus · ▸ or double-click opens · ‹ what uses it · › what it uses · ⤢ in the diff · esc clears"
   │   ├─ legend (margin-left auto, gap 4): 6 buttons, each row gap 4, radius 4, padding 2px 4px, hover bg subtle + fg
   │   │    ▪ added      10×10 radius sm, 1px add border, add 12 % fill
   │   │    ▪ modified   same with mod
   │   │    ▪ unchanged  10×10 radius sm, 1px line border
   │   │    ▪ needs attention  4×12 pill, HEAT
   │   │    ▪ new use    16×1.5 fg
   │   │    ▪ broken call 16×1.5 HEAT
   │   ├─ [hot non-empty] "Look here first" button: row gap 6, radius md, 1px line border, control bg,
   │   │    padding 2px 8px; 4×12 HEAT pill before the text; fg while open
   │   │    └─ [first_open] dropdown under it, right-aligned, margin-top 6, width 288, radius 2xl,
   │   │        1px line border, surface, padding 6, shadow raised, above everything (z 50)
   │   │        each ranked id → row button gap 8, radius xl, padding 4px 6px, hover subtle:
   │   │          bar 4×24 pill (level 2 filled HEAT, else 1px HEAT ring)
   │   │          name mono 11.5 fg truncate / reasons[0].text 10.5 muted truncate
   │   └─ zoom group: radius md, 1px line border, control bg, clipped:
   │        "−" (padding 2px 8px, tooltip "Zoom out")
   │        "{round(k·100)}%" (width 48, line borders left and right, tabular numerals, tooltip "Actual size")
   │        "+" ("Zoom in")
   │        "Fit" (left border, "Fit the map in the window")
   ├─ each note: padding 6px 16px, bottom border line, 11.5px muted
   ├─ [failure]: same, mono 11.5px del
   ├─ [no boxes] centred, padding 96px 16px, 12px muted:
   │    "Nothing here a language server reads: TypeScript, JavaScript, Svelte, or C and C++ with a compile_commands.json."
   └─ canvas viewport: grows to the window's bottom, clips, no text selection, cursor grab / grabbing
       └─ world (one element under the camera: live_offset(view.xy) + live_scale(k), §7.5)
       │   ├─ dot grid shape (§7.5)
       │   ├─ odd-column shading rects
       │   ├─ group bands (elements)
       │   ├─ edge shapes: lines, pointed line, dots, heads (one canvas(Shape) per §7.5)
       │   ├─ line labels (absolute text elements)
       │   ├─ boxes (absolute elements)
       │   └─ tip
       └─ side panel (outside the camera, screen space, §7.8)
```

**World space → screen:** `screen = view.xy + w·k`, where world coordinates are `w = p + PAD + origin` for a layout point `p`.
- Everything in the world scales with `k`: sizes, borders, font sizes and stroke widths. This is what the old CSS `scale(k)` did.
- Rune's camera does this natively: `live_offset` + `live_scale` on the world element. Text re-rasterises crisp once the scale stops changing.
- Pointer coordinates from `on_pointer_move_local` and `Drag` on the world element arrive in **unzoomed world points**, so hit-testing needs no conversion.

**Odd-column shading.** For every odd `c < columns`: a world rect at `(c·W − 42 + PAD + origin.x, origin.y)`, size `W × (drawn.height + 2·PAD)`, `subtle` at 30 %. It is not offset by PAD vertically; this matches the old code.

**Dot grid.** The old CSS grid was in screen space, but it is equivalent to world dots:
- Base spacing is 20 world units, doubled while `20·k·2ⁿ < 8`.
- Centres at world `(s/2 + i·s, s/2 + j·s)`, with no PAD or origin offset.
- Screen radius `0.5 + 0.5·min(1, k)`, so world radius `r = that / k`. Colour `line`, hard-edged.
- Draw it as one `Shape` of small filled polygons (8-gons are enough at these sizes). It covers the visible world rect plus one viewport of margin on every side.
- Rebuild the dot grid, through a normal view re-run, when one of these happens:
  - the zoom settles, 120 ms after the last zoom event (this updates the spacing and radius);
  - a pan carries the view outside the margin;
  - a drag ends.
- Between rebuilds, the camera scales the dots, as the old CSS did between frames.

**Group band.**
- Map rect `(g.x + PAD + origin.x, g.y + PAD + origin.y, g.w, g.h)`, radius 2xl.
- Lone: 1 px **dashed** `line` border, no fill. Others: 1 px `line` border with `subtle` at 25 %.
- Label at top 8, left 14: 11px medium muted, truncated to `w − 24`, showing `group_label(g)`.
- Bands move with the boxes (§7.6).

**Box.**
- Map position `(box.x + PAD + origin.x, box.y + PAD + origin.y)`, size `212 × box.h`, radius md, 1 px border and fill by `STATUS`.
- **Opacity:** 0.3 when `focus` is set, `focus.boxes ∌ id` and `preview.box != id`.
- **Raised above other boxes** while it is `hovered`, `card` or `peek`.
- **Ring**, outside the border; the first that applies wins:
  1. `broken ∋ id` → 2 px HEAT;
  2. `flash ∋ id` → 2 px `accent`;
  3. selected → 2 px `fg` at 40 %;
  4. `pointed == box.path && hovered != id` → 1 px `muted`. Here `pointed = box_of(hovered)?.path`.
- **Header row**, height `open ? 40 : 46`, items centred:
  - **Select button** (grows; column, vertically centred; padding-left 10; tooltip `"{path}:{line}"`, with `:{line}` left out when `line == 0`):
    - name: mono 12px truncate. Colour `muted` when affected or removed; `mod` when `signature && modified`; `fg` otherwise.
    - `sub(box)`: 10.5px muted truncate.
    - press → `select(id)`. Double-press → `selected = id`, then `toggle(box)` if `opens(box)`.
  - **⤢ "to diff" button**, only when `hunks` is non-empty and only while the box is hovered or has focus inside:
    - 24×24 pill, muted; hover bg `subtle` + `fg`.
    - Icon 12px: stroke 1.5, round caps and joins, viewBox 16, path `M9.5 2.5h4v4M13.5 2.5 9 7M6.5 13.5h-4v-4M2.5 13.5 7 9`.
    - Accessible label `Show {name} in the diff`.
    - Press → `on_jump(hunks[0])`.
    - Hint (right): `Show in the diff` / `Opens the Diff tab at {n == 1 ? 'its change' : 'the first of its n changes'}; the map stays as it is`.
  - **▸ / ▾ button**, when `opens(box)`:
    - margin-right 6, 24×24 pill, 11px muted, hover subtle + fg.
    - Shows a 12px spinner while asking `members`, otherwise `▾` when open and `▸` when closed.
    - Accessible label `Close` or `Show what's in {name}`; expanded = `open`.
    - Press → `toggle(box)`. Hint (right): `says(box, members)`.
- **Rows** (open boxes). Each row:
  - height 26; top border `line` at 60 %; padding 0 10; gap 6.
  - Background: `accent` at 15 % when flashed, `subtle` when selected.
  - Opacity 0.4 when `focus.rows` is set, doesn't contain it, and `preview.row != id`.
  - Contents, in order:
    1. 8px status dot (`DOT`).
    2. Name button: mono 11.5px truncate; `muted` when affected, else `fg`; tooltip `{kind} · {path}:{line}`; press → `select(row.id)`.
    3. On row hover only: ⤢ (20×20).
    4. `‹`, when `can_ask(row, users)`: 11px muted, hover fg. Visible on row hover or while asking (10px spinner). Label `Show what uses {name}`; hint (right).
    5. `›`, when `can_ask(row, uses)`: the same, label `Show what {name} uses`.
  - Hover: entering a row sets `hovered = row.id`; leaving it sets `hovered = box.id`.
- **Hidden row**, when `hidden > 0`: height 26, top border `line` at 60 %, padding 0 10, 10.5px faint: `{hidden} more, unchanged and unused here`.
- **Heat bar**, when `heat[id]` exists and (level 2, or hovered, or selected, or `card == id`):
  - A 12px-wide hit strip on the left edge, full height.
  - The bar inside: 4px wide, inset 6 top and bottom, at left 4; a pill, filled HEAT at level 2, otherwise a 1px HEAT ring.
  - Accessible label `Needs attention: why` or `Worth a look: why`; expanded = `card == id`.
  - Press → `open_card(card == id ? None : id)`.
  - Hover → `peek = id`. Leave → `peek = None`, `lit_hover = None`.
- **"Why" card**, while `card == id || peek == id`. It hangs below the box, left-aligned, margin-top 6: width 288, radius 2xl, 1px line border, surface, padding 6, shadow raised.
  - Header: 10.5px medium, wide tracking, uppercase, faint: `Needs attention` or `Worth a look`.
  - Each reason is a button: gap 8, radius xl, padding 4px 6px, 11.5px, hover `subtle`, `subtle` while pinned. Pressed state = pinned.
    - An 8px dot (filled HEAT at level 2, else a HEAT ring), then the text in `fg`.
    - Hover or focus → `lit_hover = {id} ∪ reason.ids`; leave or blur → `None`.
    - Press → toggle `pinned = {key: "{id}:{i}", ids}`.
  - If `users > 1`: a top border `line` at 60 %, padding 4px 6px 0, 10.5px muted, `Used by {users}`.
- **`‹` / `›` ask buttons** at the box's sides, when `can_ask(box, users|uses)`:
  - Vertically centred on the whole box, 10px outside the left or right edge.
  - 20×20 pill, 1px line border, control fill, shadow raised, 11px muted, hover fg.
  - Visible on box hover or focus-within, and while asking (12px spinner).
  - Labels `Show what uses {name}` / `Show what {name} uses`.
  - Hint placement: users → left, uses → right.
- **Hint tooltip** (`says`):
  - Placed beside its button, centred vertically, 8px gap; max width 240; radius md; 1px line border; surface; padding 4px 8px; sans 11px, snug leading; shadow raised; not hit-testable.
  - Fades in (150 ms) after a **100 ms** delay, on hover or keyboard focus.
  - Title: medium `fg`. Detail: `muted`.

`says(n, way)` gives `[title, detail]`:

| Way | State | Title | Detail |
|---|---|---|---|
| users | loading | `Finding what uses it…` | `Asking the language server for every use of {name}` |
| users | otherwise | `What uses this` | `Adds what calls, renders or refers to {name}, on the left` |
| uses | loading | `Finding what it uses…` | `Asking the language server for {what}` |
| uses | otherwise | `What this uses` | `Adds {what}, on the right` |
| members | open | `Close` | `Back to one box for {name}` |
| members | loading | `Opening…` | `Finding what's in {name}` |
| members | otherwise | `What's inside` | `Opens {name} into its members, the changed ones and those linked to the map` |

`what` is `what {name} imports` when `imports(n)`, else `the functions {name} calls`.

`sub(n)`:
- `where`:
  - `tests · {path}` for tests;
  - `{folded} declarations · {path}` when `folded > 0`;
  - `{path}` for a component;
  - `{kind} · {basename}` otherwise.
- Result:
  - kind `more` → `in {path}`;
  - affected → `where`;
  - removed → `removed · {where}`;
  - otherwise `how · tail`:
    - `how`: added → `new · {plus ?? 0} line|lines`; else `{signature ? 'signature' : 'body'} · +{plus ?? 0} −{minus ?? 0}` (U+2212 minus);
    - `tail`: `path` for a component, a folded box or tests; `basename` otherwise.

`group_label(g)`:
- lone → `g.label`;
- otherwise join the non-empty parts with ` · `: `{files} file|files`, `{changed} changed`, and (when non-zero) `{n} needs|need attention`, where `n` counts the boxes with heat level 2.

`summary(map)` → `{changed} changed · {fresh} new use|uses`.
- `changed`: the raw merged nodes that aren't affected and have no parent.
- `fresh`: the edges with `added`.

**Tip.**
- Map position `(tip.x + PAD + origin.x, tip.y + PAD + origin.y)`, vertically centred on that point.
- Placement: `left` → right-aligned with an 8px gap; otherwise an 8px gap to the right.
- Max width 448; radius sm; 1px line border; surface; padding 4px 8px; mono 11px; `\n` breaks lines; muted; shadow raised; above the boxes; not hit-testable.

**Line labels.**
- One label per head whose lines include any line that is: the pointed `line`, or related to `hovered`, or related to `selected`. `related(l, id)` means `id` is any of `from`, `to`, `from_box`, `to_box`.
- Text `kinds(list)`, at map `(h.x − dir·11, h.y − 5)`. That point is the **baseline**. The label is right-aligned when `dir > 0`, left-aligned otherwise.
- 10.5px muted, with a 2px `canvas` halo.
  - Rune has no stroked text. Use a `canvas`-filled rect behind the text (padding 2, radius 2).
  - This is a known visual deviation.
- Push apart: group the labels by `(x, end)`, sort by `y`, and set `y[i] = max(y[i], y[i−1] + 13)`.
- Hover → tip at the label's edge (left edge when `end`, right edge otherwise; vertical middle). Text: the first 4 lines' `sample || USES[use]`, joined `\n`. `left = end`.

### 7.4 Focus, selection, preview (exact semantics)

- `box_of(id)` = the drawn box whose `id` equals `id`, or whose rows contain it.
- `focus_of(target)`:
  - `box = box_of(target)?.id ?? target`.
  - **A row** (`box != target`):
    - `own` = the lines with `from == target || to == target`;
    - `boxes = {box} ∪ own.from_box ∪ own.to_box`;
    - `lines = keys(own)`;
    - `rows = {target} ∪ own.from ∪ own.to`.
  - **A box:** `boxes` = the box, plus the transitive closure upward (into `to_box` from `from_box`) and downward over the `between` lines. `lines` and `rows` are none.
- `branch = selected ? focus_of(selected) : focus_of(hovered)`.
- `focus` takes the first that is set:
  1. `lit_hover` → `{boxes: lit_hover}`;
  2. `legend_lit`;
  3. `bundle`;
  4. `pinned` → `{boxes: pinned.ids}`;
  5. `branch`.
- `in_branch(l)`: true when `focus` is none. Otherwise `focus.lines ∋ key(l)` when `focus.lines` is set, else both `from_box` and `to_box` are in `focus.boxes`.
- `preview` applies only when `selected`, `hovered` and `hovered != selected`:
  - `box = box_of(hovered)?.id ?? hovered`;
  - `own` = the lines with `from == hovered || to == hovered`, plus, when `box == hovered`, those with `from_box == box || to_box == box`;
  - `{box, row: box == hovered ? None : hovered, lines: keys(own)}`.
- `select(id)` toggles `selected`. `open_card(id)` sets `card = id` and `pinned = None`.
- **Escape** (window key, ignored while `typing()`, and only when `selected` or `card` is set) → `selected = None`, `open_card(None)`.
- **Legend `light_up(kind)`:**
  - `new` / `broken`: take the lines with `added` / `broken`. `boxes` = their ends; `lines` = their keys.
  - Otherwise: the boxes where (`attention` → heat level 2, else `status == kind`), with `lines = {}`. An empty set means no line is in the branch.
  - Hover or focus sets it; leave or blur clears it.
- **Trunk hover:**
  - `bundle = {boxes: {t.box} ∪ others, lines: t.lines}`, where `others` is each line's `from_box` (arriving trunk) or `to_box` (leaving trunk).
  - Tip text: `"{kinds(list)} {arrives ? '←' : '→'} {names(others)}"`.
- **Head hover:** tip `"{n} use|uses from {names(from_boxes)}"`, with `n = Σ count`.
- **Line hover:** `line = l`; tip `sample || USES[use]`.
- **`say` tip position:** the pointer in map coordinates is `((client − viewport.left − view.x)/k − PAD − origin.x, …)`, and the tip goes at `{x + 6, y}`.
- **Pointer away** from a line, trunk, head or label → `line`, `bundle` and `tip` all `None`.
- `kinds(list)`: sums `count` by `use`, in first-seen order, formatted `{USES[use]}` + ` ×{n}` when `n > 1`, joined ` · `.
- `names(ids)`: the distinct ids mapped to box names (or the id itself); the first 4 joined `, `, plus ` +{n−4}` when there are more.

### 7.5 Canvas drawing in Rune (no SVG DOM)

This follows `90-rune-platform-notes.md`, "Answers to spec questions" §5. The reference code is `crates/rune/examples/canvas_input.rs` and `crates/rune-mermaid/src/canvas.rs`.

**Edges are vector shapes under the camera.**
- Use `canvas(Shape)` in world coordinates. Convert each `segs` list into a `rune::Path`:
  - `M` → `move_to`
  - `L` → `line_to`
  - `Q` → `quad_to`
  - `C` → `cubic_to`
- Draw it with `Shape::stroke_path(&path, width, color)`, using `LineCap::Butt`, which is SVG's default.
- Arrowheads use `Shape::fill(vec![[x,y], [x−dir·8, y−4], [x−dir·8, y+4]], color)`. Dots use a filled 12-gon of radius 3.
- Widths are in world units; the camera scales them, as SVG did.
- A `Path` only needs rebuilding when the layout changes. Cache it per line, keyed by `layout_version`.

**When to rebuild the shapes.** The edge `Shape`s are rebuilt in the view whenever any of these change:
- `layout_version`
- `focus` or `preview`
- `line`
- `hot`
- the theme

Panning and zooming never rebuild them, because the camera moves them.

**Opacity without double blending.** Translucent strokes double-blend where segments join, so never draw a line with alpha.
- Bake the opacity into an opaque colour instead: `mix(color, canvas, opacity)`, using D2's `mix`.
- Over the `subtle`-tinted bands and columns this comes out a touch lighter than true alpha. This deviation is accepted.
- Dots and heads are single polygons, so they may use real alpha.

**Paint order** (painter's algorithm):
  1. **Each line, in `drawn.lines` order.**
     - Colour by tone; width `weight + (preview ∋ l && in_branch(l) ? 1 : 0)`.
     - Opacity:
       - when `!in_branch(l)`: 0.5 if `preview ∋ l`, else 0.15;
       - otherwise 0.6 when a pointed `line` exists, isn't `l`, and shares `from_box`;
       - otherwise 1.
  2. **The pointed line, again on top**, at `weight + 0.5`. Its colour is `muted` when its tone is `old`, otherwise the tone's colour.
  3. **Dots:** circles r = 3, filled `muted`. Opacity 0.15 when `focus` is set and none of the dot's lines is `in_branch`.
  4. **Heads:** the triangle `M x,y L x−dir·8,y−4 L x−dir·8,y+4 Z`.
     - Fill: HEAT when any of its lines has tone heat; else `fg` when `added`; else `faint`.
     - Opacity 0.15 when `focus` is set and none of its lines is `in_branch` or in `preview`.
- **Fade-in.** After each layout recompute, the edge-shape element's `live_opacity` goes 0→1 over 180 ms, after a 160 ms delay, ease-out. Drive it with a `wake_after` poll, or with `.motion` if it accepts a delay.
  - Applied this way, the opacity covers the whole layer as one group, so it doesn't double-blend.
  - Under reduced motion it is set to 1 immediately.
- **No per-line transition.** The old CSS 150 ms opacity transition on individual lines is dropped. This deviation is accepted.
- **Text never goes inside a Shape.** Labels and the tip are `text()` elements placed with `.absolute(x, y)` in the world (as in rune-mermaid's `label_at`).
- **Fill polygons** are ear-clipped, and every polygon here (triangles and n-gons) is simple.

**Hit-testing.** Rune hit-tests element rectangles only.
- Boxes, rows and their buttons are ordinary elements, with `on_press`, `.hover`, `.cursor`, and hover-change handlers that set `hovered`.
- Edges need our own test. It runs in the world element's `on_pointer_move_local`, with points already in world units, and only when no box element is under the pointer (check with `tx.element_at(..)`, or keep the `hovered` box).
- A hit sets state, and so re-runs the view, only when the hit target changes.

Topmost first:
1. **Labels:** these are Rune text elements with their own hover handlers.
2. **Heads:** a circle of radius **7** (map units) centred at `(h.x − dir·4, h.y)`.
3. **Trunks:** distance from the pointer to the trunk's flattened `segs` ≤ **3.5** map units.
4. **Lines:** the same test against each line's `segs`, ≤ **3.5**. The later line in `drawn.lines` wins.

Flatten `Q` into 8 segments and `C` into 16. These are the old invisible 7-unit-wide hit strokes, scaled with zoom like the original.

### 7.6 Pan, zoom, drag, fit

- **Wheel** on the viewport, but not over the side panel, which scrolls itself:
  - **⌘ or ctrl held:** `zoom_at(k·exp(−dy·0.01), pointer)`. A trackpad pinch arrives as ctrl+wheel in browsers; in Rune use `.on_magnify(m)` → `zoom_at(k·exp(m), pointer)`, which is the same mapping as Chromium's `dy = −100·m`.
  - **Otherwise:** pan, `view.x −= dx`, `view.y −= dy`.
  - Use pixel deltas. Line deltas ×40 (UNVERIFIED: whether Rune already normalises). The sign is browser-like: scrolling down moves the map up.
  - Off macOS, Rune delivers Ctrl+wheel as `on_magnify`.
- **Camera updates skip the view.**
  - In the wheel, magnify and drag handlers, write the camera `Live` values, update the `%` label (a `LiveText`), mirror the result into `st.view` (plain state, read on the next re-run), and call `tx.live_only()`. Panning and zooming then never re-run the view.
  - The only exceptions are the dot-grid refresh above, and the tip: the tip is hidden while a drag is in progress.
- **Button and jump updates go through state.** `zoom_by`, `fit` and `go_to` run from button handlers and set `st.view` plus the `Live` values.
  - `go_to` also opens the card.
  - The old app moved the view instantly, without animation.
- **`zoom_at(k, px, py)`:** clamp `k` to `[0.15, 2.5]`. Then `x = px − (px − x)·k'/k` and the same for `y`.
- **`zoom_by(f)`:** `zoom_at` at the viewport centre.
  - The `%` button calls `zoom_by(1/k)`, back to 100 %.
- **Drag.** A primary-button press anywhere on the viewport that isn't a button, the "why" card or the panel starts a pan.
  - Remember `on_empty` = the press is not inside a box or row.
  - `dragging = true`; cursor grabbing.
  - Move → `view = start + Δpointer`.
  - Release or cancel → if `on_empty` and the total movement is < 4 px, it was a click: `selected = None` and `open_card(None)`. Then `dragging = false`.
  - **Rune caveat:** if a press on a box's non-button area can't reach the canvas's `on_drag`, drags start only from empty canvas, lines and bands. That is an acceptable deviation.
- **`fit()`:**
  - `k = max(0.15, min(1, vw/size.w, vh/size.h))`;
  - `x = (vw − size.w·k)/2 − origin.x·k`;
  - `y = max(0, (vh − size.h·k)/2) − origin.y·k`.
  - `size = (drawn.width + 56, drawn.height + 56)` is refreshed whenever the layout's size changes. It runs **once** per `MapState`, the first time the canvas is shown (`fitted`), and on the Fit button.
- **`go_to(id)`** (from the Look-here-first dropdown, which first closes):
  - keeps `k`;
  - `x = vw/2 − (b.x + PAD + origin.x + 106)·k`;
  - `y = vh/2 − (b.y + PAD + origin.y + b.h/2)·k`;
  - then `open_card(id)`.
- **`keeping(id, change)`** keeps the clicked box still while everything else moves:
  1. `was = box_of(id)` in the current layout.
  2. Apply `change`, and **recompute the layout now**.
  3. `now` = the box with `was.id`.
  4. `origin += was.xy − now.xy`.
- **Motion:** boxes and bands animate to new positions over 200 ms, `cubic-bezier(0.77, 0, 0.175, 1)`, and not under reduced motion. In Rune, give box and band elements a `.motion(..)` spring tuned to settle in about 200 ms with no overshoot.

### 7.7 Expansions

**`expand(node, way)`.**
1. Skip it if `asked` or `asking` already contains the key.
2. Add the key to `asking` and clear `failure`.
3. Spawn `expand_change_map(range, way, NodeRef{id, path, line, char, kind})`. When it is back, through `AppHandle::update`:
   1. `before` = the ids of the current map's nodes.
   2. `keeping(node.id, { more.push(part); if way == members { open.insert(id) } })`.
   3. If `way != members`, call `tell(node, way, part, before)`.
   4. Add the key to `asked`.
4. On error: `failure = msg`.
5. Either way, remove the key from `asking`.

**`tell`** says what ‹ or › found:
- `ends` = the distinct `e.from` (users) or `e.to` (uses) of `part.edges`.
- `there` = how many of `ends` are in `before`.
- `what` = `What uses {name}` or `What {name} uses`.
- `found`:
  - `"{what}: nothing found"` when there are no ends;
  - otherwise `"{what}: {n} found, " + (there ? "{there} of them already on the map, outlined" : "all new, outlined")`.
  - It stays until the next `tell`.
- `flash` = each end id, plus its node's `parent`, plus `"{node.path}:file"`.
- After **2500 ms**, clear `flash` if it is still the same set.

**`toggle(node)`:**
- open → `keeping(close it)`;
- else, when it is `made_up`, or `asked ∋ "{id}:members"`, or some map node has `parent == id` → `keeping(open it)`;
- else `expand(node, members)`.

### 7.8 Side panel

`shown` is computed from `selected`:
- `box = box_of(id)`.
- `node` = the box when `box.id == id`; else the row with that id; else the raw map node with that id.
- `by_file`: the `find_hunk(files, h)` of each of `node.hunks`, grouped by file in first-seen order.

The panel is shown when there is a `node`.

**Position and size.**
- Screen space, inside the viewport: top, right and bottom 8; max width `viewport − 16`.
- Width `diff_width(by_file non-empty ? panel_layout : Unified, columns_of(files), char) + 54`.
  - `panel_layout = pick ?? props.layout`.
  - `char` = the measured width of `"0"×100` in mono 12.5px, ÷ 100 (`rune::text::measure`), falling back to 7.5.
- Column; radius 2xl; 1px line border; `canvas` bg; shadow raised; clipped; default cursor.
- Wheel and press inside the panel never reach the map.

**Header:** row gap 8, bottom border, padding 8px 12px.
- `node.name` (mono 12.5px fg truncate) over `{path}:{line}` (11px muted truncate).
- `LayoutToggle`, only when `by_file` is non-empty. It is bound to `pick`; its first change sets `pick`.
- `Open in the diff` (Button ghost sm), when `hunks` is non-empty → `on_jump(hunks[0])`.
- `✕` (Button ghost icon, label `Close`) → `selected = None`.

**Body:** scrolls both ways; padding 8, padding-left 36.
- **Changed node:** for each `(file, only)` in `by_file`, a `FileDiff{file, only, anchor: "map-{file.id}", sticky: false, expanded: true, layout: panel_layout, source: {repo, rev: stop}}`.
- **Unchanged node:** `get_whole_file(repo, stop, node.path)`:
  - loading: `Reading the file…` (padding 12, 12px muted);
  - error: `The file couldn't be read.` (same style);
  - done:
    - `Unchanged, as the head commit has it` (padding 0 8 8, 11px faint);
    - then mono 12px with 20px line height, scrolling horizontally. One row per line: a 40px right-aligned line number with padding-right 12, not selectable, `faint` (`muted` on the node's line), then the highlighted code with whitespace preserved.
    - The node's line has a `subtle` background. When the file first shows, scroll the panel, and only the panel, so that line's top is 48px below the panel body's top.
    - Each row is keyed `"map-line:{n}"` for the gutter.

### 7.9 In-file arcs (gutter)

`within`, when `shown` is set:
- `near = {selected} ∪ {n.id : n.parent == selected}`.
- For each map edge whose `from` and `to` nodes exist, share a `path`, have `at` set with `at != to.line`, and have `near ∋ from || near ∋ to`: produce `{path, from: e.at, to: to.line, broken: e.broken.is_some()}`.

`row_at(path, line)`:
1. The whole-file row `map-line:{line}`.
2. Otherwise, for the `by_file` files with `newPath == path`: the first hunk with a line `l.new == line`, at index `i`. Use D3b's row `(hunk.id, i, side=new)`, else `(hunk.id, i, any side)`.

**Contract with D3b:** FileDiff keys its rows so `cx.layout(key)` can find them.

Placement:
1. `ya`/`yb` = the vertical middles of the two rows, relative to the scroll content's top.
2. Drop arcs where either row is missing.
3. Sort by `|ya − yb|` ascending.

Arc `i`:
- `lane = 34 − min(14 + 4i, 30)`.
- `d = rounded([[34, ya], [lane, ya], [lane, yb], [34, yb]])`, stroked 1px.
- Head `M34,yb L28,yb−3.5 L28,yb+3.5 Z`.
- Colour HEAT when broken, `faint` otherwise.

Drawing:
- Draw them as one `canvas(Shape)`, 36px wide, at the content's left and as tall as the content, so it scrolls with it. Each arc uses `stroke_path`; each head is a filled triangle.
- Re-measure after each layout pass in which a row rect changed, e.g. a hunk expanded or the file read.
- Re-render only when the computed arcs differ from the last ones.

### 7.10 Keyboard and focus

- The only map shortcut is **Escape** (§7.4). The map consumes no other keys. Global keys (⌘1–9, `q`, `a`…) stay with D1 and D5.
- Tab order follows build order:
  1. the toolbar: legend → Look here first → its dropdown rows → zoom buttons;
  2. then, per box in layout order: select → ⤢ → ▸ → rows (name → ⤢ → ‹ → ›) → heat bar → ‹ → ›;
  3. then the panel.
- ‹, › and ⤢ become visible when focus is within their box or row, the same as on hover. Hints show on keyboard focus.
- Accessibility: boxes and rows have role group. Every button has the label given above. Pressed or expanded states as given.

## 8. Persistence

- **On disk.** These directories are reused across runs and never cleaned:
  - `GUIDES_DIR/<repo slug>/analysis/`: the detached git worktree. It is registered in the repo's `git worktree list`, so D8's worktree list shows it too, as the old app did.
  - `GUIDES_DIR/<repo slug>/clangd/{root|analysis}/compile_commands.json`: the moved copies. clangd keeps its index next to each.
- **In memory** (process lifetime):
  - the checkout holds;
  - the per-root analysis locks;
  - the yielders;
  - the warm readers (180 s idle);
  - the change-map memo;
  - the UI `map_states`.
- **No prefs.** The panel's layout `pick` is not persisted.
- **Bundled servers (new asset).** `crates/sloppy-lsp/assets/lsp/package.json` and `package-lock.json` pin exactly:
  - `typescript@6.0.3`
  - `typescript-language-server@6.0.2`
  - `svelte-language-server@0.18.4`
  - `typescript-svelte-plugin@0.3.52`

  The build runs `npm ci --omit=dev` there, and packaging copies `node_modules` to `<resources>/lsp/node_modules`. This replaces the old `asarUnpack` list. The packages are copied unmodified.

## 9. Golden tests

Rust tests are written from this section.

### 9.1 lsp (`lsp.test.ts`)

| Input | Expected |
|---|---|
| The framer is fed the bytes `X-Log: starting\r\n\r\n` + `Content-Length: {N}\r\n\r\n` + the body `{"jsonrpc":"2.0","id":1,"result":"café 🎉"}`, as two chunks cut 4 bytes before the end (inside the emoji). | One response for id 1, with result `"café 🎉"`. |
| Integration test: spawn `sh -c` with a script that waits for one stdin line, prints chunk 1, sleeps 0.02 s, then prints chunk 2. | `request("echo", {})` resolves to the same `"café 🎉"`, then `close()` returns. |

### 9.2 symbols_at / server_for / move_compile_commands / holds / Where (`blast.test.ts`)

**`symbols_at`** fixture. Ranges run `(start, 0)–(end, 1)` and the selection is `(start, 0)–(start, 1)`. Kinds: class 5, method 6, field 8, function 12, variable 13, namespace 3.

```
Cart (5) 0–20
├─ total (6) 2–8
│  └─ sum (13) 3–3
└─ items (8) 10–10
free (12) 22–25
```

| Lines (0-based) | Names |
|---|---|
| [3] | [total] |
| [9] | [Cart] |
| [4, 10, 23] | [total, items, free] |
| [21] | [] |
| [22, 23, 24] | [free] |

- Wrapped in `fmt` (namespace 3, range 0–30), lines [21, 3] give [total].
- The same, with `wrapper = is fmt`, lines [21] give [].
- Trace for lines [3, 21]:
  - `4: Cart (class) › total (method) ✓ › sum (variable)`
  - `22: no declaration`
- Flat SymbolInformation `[{Cart, 5, location 0–20}, {total, 6, location 2–8}]`, line [5] → [total].

**`server_for`:**

| Path | Server |
|---|---|
| a.ts | typescript |
| b.tsx | typescript |
| c.mjs | typescript |
| d.svelte | svelte |
| e.cpp | clangd |
| f.h | clangd |
| g.py | None |

**`move_compile_commands`**, with `root = /src/repo` and `dir = /guides/repo/analysis`:
1. **Sources move; the build folder and other repos stay.**
   - Entry `{directory: /src/repo/build, command: "/usr/bin/c++ -I/src/repo/include -I/src/repo/build/gen -I/src/repo-other/include -c /src/repo/src/a.cc", file: /src/repo/src/a.cc, output: CMakeFiles/a.o}`
   - → `{directory: /src/repo/build, command: "/usr/bin/c++ -I/guides/repo/analysis/include -I/src/repo/build/gen -I/src/repo-other/include -c /guides/repo/analysis/src/a.cc", file: /guides/repo/analysis/src/a.cc, output: CMakeFiles/a.o}`
2. **Arguments move too.**
   - `{directory: /out, arguments: [c++, -I/src/repo/include, /src/repo/a.cc], file: /src/repo/a.cc}`
   - → arguments `[c++, -I{dir}/include, {dir}/a.cc]`; directory stays `/out`.
3. **The build folder is where the commands run.**
   - Two entries `directory /src/repo/core/build/{a,b}`, `command "c++ -I/src/repo/core/build/gen -c /src/repo/core/{n}.cc"`, `file /src/repo/core/{n}.cc`.
   - → entry 0 is `{directory /src/repo/core/build/a, command "c++ -I/src/repo/core/build/gen -c {dir}/core/a.cc", file {dir}/core/a.cc}`.
4. **`root == dir`** → the output is byte-identical to the input.

**`hold_checkout`** against a fixture repo (D3a `testing/fixture`, branches `main` and `change`), with `GUIDES_DIR` set to a temp dir:
1. Two holds at `change` share one `dir`.
2. A hold at `main` stays pending after the first release (checked after 50 ms), and the checkout's `HEAD` still starts with `change`.
3. After the second release, the `main` hold resolves, and `HEAD` starts with `main`.
4. A hold at `change` whose token is cancelled while it waits returns `Err`.

**`Where`** on a temp repo with `.gitignore: build/`, committed `kept.ts`, untracked `new.ts` and `build/out.js`:

| Uri | Path |
|---|---|
| `kept.ts` | `Some("kept.ts")` |
| `new.ts` | `Some("new.ts")` |
| `build/out.js` | `None` |
| `file:///elsewhere/x.ts` | `None` |

### 9.3 changemap (`changemap.test.ts`)

**`use_kind`.** The name is located with the first `find` of the name in the line.

| Line | Name | markup | Kind |
|---|---|---|---|
| `\tconst x = columnsOf(files);` | columnsOf | no | call |
| `\tconst w = new Where(dir, files);` | Where | no | call |
| `\tnode.hunks = [];` | hunks | no | write |
| `\tnode.added \|\|= true;` | added | no | read |
| `\tlet files: DiffFile[] = [];` | DiffFile | no | type |
| `\tconst m = new Map<string, MapNode>();` | MapNode | no | type |
| `export type Line = Omit<MapEdge, "d">;` | MapEdge | no | type |
| `\tif (open.has(box)) return;` | box | no | read |
| `\t<FileDiff {file} reviewed={done} />` | FileDiff | yes | render |
| `\t<FileDiff {file} reviewed={done} />` | reviewed | yes | prop |
| `\t<FileDiff {file} reviewed={done} />` | file | yes | prop |
| `\t</SidebarLayout>` | SidebarLayout | yes | render |

**`imported_names`** on these lines:
```
import { tick } from 'svelte';
import {
	layout,
	type Box as Shown
} from '$lib/map/layout';
import FileDiff from './FileDiff.svelte';
const x = 1;
```
The word at each position is `[tick, layout, Shown, FileDiff]`.

**`signature_changed`.** Ranges run `(s, 0)–(e, 0)` and the selection is `(s, 0)–(s, 1)`.
1. Function (12) 0–6, text:
   ```
   export function changeMap(
   	root: string,
   	files: DiffFile[]
   ): Promise<ChangeMap> {
   	const map = new Map();
   	return map;
   }
   ```
   Touched [2] → true; [3] → true; [4, 5] → false.
2. Arrow (13) 0–1, text:
   ```
   const label = ({ name, kind }: Box) =>
   	`${kind} ${name}`;
   ```
   [0] → true; [1] → false.
3. Interface (11) 0–3, text `interface P {`, ` a: 1;`, ` b: 2;`, `}`, touched [2] → true.
4. Variable (13) 0–2, text `export type Way =`, `\t| 'users'`, `\t| 'uses';`, touched [1] → true.
5. Class `Reader` (5) 0–4 with the method `users` (6) 1–3, text:
   ```
   class Reader {
   	users(target: NodeRef) {
   		return 1;
   	}
   }
   ```
   [1] → true; [2] → false.
6. Component (−1) `View.svelte` 0–6 with child `Props` (11) 1–3, text:
   ```
   <script lang="ts">
   	interface Props {
   		open: boolean;
   	}
   	let { open }: Props = $props();
   	let shown = $state(false);
   </script>
   ```
   [2] → true; [4] → true; [5] → false.

**`changed_lines`** on the hunk `h1`, `newStart 1`, with lines ctx(1,1), del(2,−), del(3,−), add(−,2), ctx(4,3):
- `added = [1]`;
- `removed = [(0, 2)]`;
- the sorted touched keys are `[0, 1]`.

### 9.4 layout (`layout.test.ts`)

Fixture helpers:
- `node(path, name, status = modified, extra)` = `{id: "{path}:{name}", name, kind: function, path, line: 1, char: 0, status, hunks: affected ? [] : ["h-{name}"], ...extra}`.
- `uses(a, b, use = call)` = `{from: a.id, to: b.id, count: 1, added: false, use, sample: ""}`.

1. **Fold.**
   - `fold` of `a` (src/a.ts), tests `t1` (added) and `t2` (affected) in `src/a.test.ts`, and `n0`, `n1` (added, newFile) in `src/new.ts`.
   - The parentless nodes `(name, status, folded)` are `[(a, modified, 0), (a.test.ts, modified, 2), (new.ts, added, 2)]`.
   - The parent of `n1` is `src/new.ts:file`.
2. **Closed and open boxes.**
   - Nodes: `View` (v.svelte, component, members), with `toggle` (added), `mark` (modified) and `idle` (affected) as its children; and `Page` (p.svelte, affected, component).
   - Map: `merge({[View, Page], [Page→View render]}, {[toggle, mark, idle], [toggle→mark]})`.
   - **Closed:** the boxes sorted by x are `[(Page, 0 rows), (View, 0 rows)]`, and the lines are `[(Page, View, render)]`.
   - **Open {View}:** the rows are `[toggle, mark]`; `hidden = 1`; the lines are `[(Page, View, inner false), (toggle, mark, inner true)]`.
3. **Crowd of callers.** `a`, `b` in src/a.ts; 8 affected callers `c0..c7` (src/c{i}.ts) all use `a`, and `c7` also uses `b`. The box names, sorted, are `{a, b, c0, c1, c2, c3, c7, "3 more users"}`.
4. **Crowd of used boxes.** `View` (component) imports 7 affected `u0..u6`. The boxes are `{View, u0..u3, "3 more used"}`, and the line to `{View.id}:uses` has `count 3`.
5. **Columns and a cycle.** `page`, `view` and `helper` are modified; `lib` and `deeper` are affected. Edges: page→view, view→helper, page→helper, helper→page, helper→lib, lib→deeper. Then `x(view) > x(page)`, `x(helper) > x(view)`, `x(lib) > x(helper)` and `x(deeper) > x(lib)`.
6. **A use past a column.** Edges a→b, b→c, a→c, d→b.
   - The `L` points of `a→c` with `x == b.x + 212`: exactly 1, and its `y` is outside `[b.y, b.y + b.h]`.
   - Both lines into `b` end with ` L{b.x},{b.y + 23}`.
   - The head with 2 lines is at `(b.x, b.y + 23)`, `dir 1`.
7. **A box from a crowd gets users.**
   - `View` imports 8 affected `u0..u7`. The first layout shows 4 of the `u` boxes.
   - Then merge in a `caller` (affected) that uses the first shown `u`, and lay out with `prev` = the first layout.
   - The same 4 `u` names are shown, and the `more` box is named `4 more used`.
8. **Bands.** `b→a` and `d→c`, where `a` and `c` are modified, `b` and `d` affected, plus a lone `e`.
   - The groups `(label, lone)` are `[(a.ts, false), (c.ts, false), (Linked to nothing else here, true)]`.
   - Sorted by y, each group starts below the previous one's bottom.
9. **A column is a depth.** page→view, view→helper, page→helper → columns `{page 0, view 1, helper 2}`, and `columns = 3`.
10. **Children in code order.** `parent→late` (at 30), `parent→early` (at 4), `parent→other` (at 50), and `other→otherKid`. Then `y(early) < y(late) < y(other)`, and `y(early) < y(parent) < y(other)`.
11. **A shared box.** `a→shared` and `b→shared`, with `shared` affected. There is one `shared` box, with `users 2`. `secondary` is `{a: false, b: true}`.
12. **Uses leave together.** parent→a, b, c. All `d` start with the same `M` token, and every line's 2nd token has that same y.
13. **Lanes.** `laneOf(d)` is the x of the first vertical step. Edges p→a, p→b, q→c, q→d, q→a. Then:
    - `lane(q,c) == lane(q,d)`;
    - `lane(p,a) == lane(q,a)`;
    - `lane(q,a) != lane(q,c)`.
14. **Many users arrive in one lane.** `Button` (component) is rendered by 4 modified `U0..U3`. At least 3 lines have a lane, and those lanes are all the same. The arriving trunk has `box = Button.id` with 4 lines.
15. **Dots and trunks.** parent→a, b, c. There is exactly 1 dot, at `y = parent.y + 23`, and 1 trunk with 3 lines.
16. **An unused box sits near what it uses.** page→view→helper, and `caller` (affected) → helper. Columns `{page 0, view 1, helper 2, caller 1}`.

**Exact goldens**, generated by running `layout.ts` under Node 26. Compare strings exactly.

**G1: parent → a, b, c** (all modified)
- Boxes:
  - `parent` at (0, 96), h 46
  - `a` at (296, 36)
  - `b` at (296, 96)
  - `c` at (296, 156)
- Lines:
  - parent→a: `M212,119 L248,119 Q254,119 254,113 L254,65 Q254,59 260,59 L296,59`, mid `[254, 89]`
  - parent→b: `M212,119 L254,119 L296,119`, mid `[254, 119]`
  - parent→c: `M212,119 L248,119 Q254,119 254,125 L254,173 Q254,179 260,179 L296,179`
- Heads: (296, 59), (296, 119), (296, 179), each `dir 1`.
- Dot: (254, 119).
- Trunk: `{box parent, arrives false, x 254, y 119, d "M212,119 L254,119 M254,59 L254,179"}`.
- Size: `columns 2`, `width 544`, `height 216`.

**G2: a→b, b→c, a→c, d→b**
- Boxes:
  - `a` at (0, 66)
  - `b` at (296, 36), users 2
  - `c` at (592, 96), users 2
  - `d` at (0, 156)
- Lines:
  - a→b: `M212,89 L245,89 Q251,89 251,83 L251,65 Q251,59 257,59 L296,59`
  - b→c (secondary): `M508,59 L544,59 Q550,59 550,65 L550,113 Q550,119 556,119 L592,119`
  - a→c: `M212,89 L251,89 Q257,89 257,95 L257,98 Q257,104 263,104 L296,104 L508,104 L544,104 Q550,104 550,110 L550,113 Q550,119 556,119 L592,119`, mid `[550, 111.5]`
  - d→b (secondary): `M212,179 L245,179 Q251,179 251,173 L251,65 Q251,59 257,59 L296,59`
- Heads: (296, 59) with 2 lines; (592, 119) with 2 lines.
- Dots: (251, 89), owner `→b.ts:b`; (550, 104), owner `→c.ts:c`.
- Trunks:
  - `{b, arrives, x 251, y 59, "M251,59 L251,179 M251,59 L296,59"}`
  - `{c, arrives, x 550, y 119, "M550,59 L550,119 M550,119 L592,119"}`
- Size: `columns 3`, `width 840`, `height 216`.

**G3: b→a, d→c, lone e**
- Boxes:
  - `a` at (296, 36)
  - `b` at (0, 36)
  - `c` at (296, 172)
  - `d` at (0, 172)
  - `e` at (0, 308)
- Lines:
  - b→a: `M212,59 L254,59 L296,59`
  - d→c: `M212,195 L254,195 L296,195`
- Groups:
  - `a.ts` (−14, 0, 558×96)
  - `c.ts` (−14, 136, 558×96)
  - `Linked to nothing else here` (−14, 272, 262×96), lone
- Size: `width 544`, `height 368`.

**G4: open box with an inner use**
- Setup:
  - `View` is open, with rows `toggle` (line 3, added) and `mark` (line 9, modified).
  - `Page` (affected) renders `View`; `toggle` → `mark`.
- Boxes: `View` at (296, 36), h 98, users 1; `Page` at (0, 62).
- Lines:
  - Page→View: `M212,85 L248,85 Q254,85 254,79 L254,62 Q254,56 260,56 L296,56`, mid `[254, 70.5]`
  - toggle→mark: `M508,89 C544,89 544,115 520,115 L508,115`, mid `[535, 102]`
- Heads: (296, 56) `dir 1`; (508, 115) `dir −1`.
- Size: `height 148`.

**`rounded`:**

| Points | d |
|---|---|
| `[[0,0],[10,0],[10,20],[30,20]]` | `M0,0 L5,0 Q10,0 10,5 L10,14 Q10,20 16,20 L30,20` |
| `[[0,0],[4,0],[4,3],[8,3]]` | `M0,0 L2.5,0 Q4,0 4,1.5 L4,1.5 Q4,3 5.5,3 L8,3` |
| `[[0,0],[0,0],[5,0],[10,0]]` | `M0,0 L5,0 L10,0` |

### 9.5 heat (`heat.test.ts`)

Each case runs `layout` and then `heat_of`, with the same node and edge helpers; `uses` takes extra edge fields. Box ids are written as `name`.

1. **A use that no longer type-checks.**
   - `parse` (lib.ts, signature) and `load` (page.ts, affected); `load→parse` has `broken "Expected 2 arguments, but got 1."`.
   - Levels `[parse 2, load 2]`.
   - `load`'s first reason: `{2, "Its use of parse no longer type-checks: Expected 2 arguments, but got 1.", [parse.id]}`.
   - `warm = ["page.ts:load>lib.ts:parse"]`.
2. **A changed outside with users and no test.** The same without `broken`.
   - `parse` reasons: `["Signature changed, 1 user, no test"]`, level 2.
   - `load`: `[(1, "parse's signature changed, this use wasn't")]`.
3. **With a test.** Add `parses` in `lib.test.ts` (affected) → `parse`.
   - `parse` level 1.
   - Reasons: `["Signature changed, 1 user", "Its test is unchanged"]`.
4. **Body-only change.** `parse` without signature, used by `load` → `heat` is empty.
5. **Ranking.**
   - `a` and `b` have signatures; `ua` (affected) → `a`; `ub` (affected) → `b`; `tb` (b.test.ts, **modified**) → `b`.
   - `ranked(heat)[0] == a.id`.
6. **Contrast.** For every built-in theme, `HEAT = mix(del, fg, 0.7)` has a WCAG contrast of **≥ 3** against each of:
   - `surface`
   - `mix(add, canvas, 0.12)`
   - `mix(mod, canvas, 0.12)`

   Luminance is sRGB with the 0.03928 threshold. This test needs D2's theme table, so it lives with D2's tests or imports `THEMES`.

## 10. Rune mapping and gaps

| Need | Rune / crate |
|---|---|
| Async LSP IO | tokio `process`, `io-util`, `sync`, `time`; `serde_json` (`preserve_order`); results reach the UI via `AppHandle::update` |
| Cancellation | `tokio_util::sync::CancellationToken` |
| Shared memo futures | `futures::future::Shared`, or `tokio::sync::OnceCell` per key |
| URIs | `url` (`from_file_path`, `to_file_path`) |
| Relative paths | `pathdiff` |
| Executable lookup | `which` |
| Collation | `icu_collator` |
| Ordered maps | `indexmap` |
| Edges, heads, dots, dot grid, gutter arcs | `canvas(Shape)`: `stroke_path`, `fill` and `Path` (`quad_to`, `cubic_to`), as in `examples/canvas_input.rs` and `rune-mermaid/src/canvas.rs`. There is no SVG DOM; translucency is baked into opaque colours |
| Boxes, rows, buttons, cards, tooltips, toolbar | plain `El` with `.absolute()`, `.border`, `.border_dash` (lone band), `.outline` (rings), `.shadow`, `.radius`, `.opacity`, `.motion` springs, `.help` for native tooltips (`title=`); hint popovers as `El::anchored` or absolute children |
| Pan / zoom | the world element under `live_offset` + `live_scale`; `.on_wheel`, `.on_magnify`, `.on_drag` calling `tx.live_only()`; `LiveText` for the `%`; `.on_pointer_move_local` (world points) for edge hit-testing; `.cursor` (Grab/Grabbing UNVERIFIED, else default) |
| Text measuring (`char`) | `rune::text::measure` |
| Labels' halo | not available; a `canvas`-filled backing rect (deviation) |
| FileDiff in the panel | D3b's component; its rows must be keyed (§7.9) |
| Whole-file highlighted rows | D3a's `get_whole_file` spans rendered with `rich()` |
| Spinner | rune-kit `Spinner` sized 10, 12 or 16, or a rotating ring element |
| Pixel-exact old look | same geometry, stroke widths and colours; boxes are exact. Differences: the label halo, per-line opacity transitions, and baked-alpha lines over tinted bands |

Performance: a large map has ~150 boxes and ~300 lines, well under `canvas_input`'s ~2,000-card `pinch_bench`. Panning and zooming don't re-run the view. Hover and selection changes do: wrap the box list and the edge shapes in `memo(layout_version, focus_version)`.

## 11. Work packages

| WP | Scope | ~LOC | Depends on |
|---|---|---|---|
| **D6-WP1** | `lsp.rs` + `text.rs` helpers: framing, dispatch, server-request answers, progress/`settled`, `close`; golden 9.1 | 450 | C (spawn, log) |
| **D6-WP2** | `checkout.rs`: `hold_checkout`, `checkout_at`, `borrow_build_inputs`, analysis lock, yielders; golden 9.2 (holds) | 350 | D3a `git`, fixture; C `repo_dir` |
| **D6-WP3** | `launch.rs` + `session.rs`: discovery (node, bundled dir, PATH fallbacks, clangd, `move_compile_commands`), `start_session` (initialize, open, symbols, errors, stall); golden 9.2 (compile commands, server_for); the `assets/lsp` package | 500 | WP1 |
| **D6-WP4** | `symbols.rs` + `blast.rs`: `symbols_at`, `declarations_at`, `Where`, `uses_of`, `co_change`, `blast_radius`; golden 9.2 (symbols, Where) | 550 | WP2, WP3; D5 span helpers |
| **D6-WP5** | `changemap.rs` + `api.rs`: pure helpers (golden 9.3), `Reader`, `Part`, `with_reader`, memo, `get_change_map` / `expand_change_map` | 750 | WP3, WP4 (pure helpers can start at once) |
| **D6-WP6** | `map/layout.rs` + `map/heat.rs` (pure): merge, fold, layout, rounded, `segs`, heat, ranked; goldens 9.4 and 9.5 | 1000 | C types only |
| **D6-WP7** | `ui/map/canvas.rs`: viewport, camera (`live_offset`/`live_scale`, `live_only` handlers), edge Shapes with baked opacity, dot grid, pan/zoom/drag/fit/go_to/keeping, distance-to-segment hit-testing, fade-in | 700 | WP6; D2 tokens + `mix` |
| **D6-WP8** | `ui/map/view.rs`, `state.rs`, `gutter.rs`: MapState store, toolbar, legend, Look-here-first, boxes/rows/cards/hints/ask buttons, expansions, side panel, in-file arcs, loading/error/empty states | 1100 | WP5, WP7; D3b FileDiff + row keys, D3a `get_whole_file`, D1 `diff_width` / `typing` |

Parallelism:
- WP1, WP2 and WP6 can start immediately.
- WP3 starts after WP1. WP5's pure helpers can start immediately, with the Reader once WP3 and WP4 are done.
- WP7 starts after WP6. WP8 starts after WP7 (it can begin with boxes alongside WP7) and needs WP5's API.

## 12. Contract notes and open questions

1. **`locale_cmp`: resolved** (I10). `sloppy_core::js::locale_cmp` (C-R24), backed by `icu_collator` (root locale).
2. **Cancellation type.** D6 takes `&CancellationToken` (tokio-util). C should fix this as the shared cancel type, matching D4's `job.stop`. The text of a cancelled blast run goes through D6-R16's catch-all, so the old `"The static analysis couldn't run: This operation was aborted…"` can appear. D5 drops it when the job is cancelled.
3. **`Reporter`.** The trait is defined in D6, §3. D5 maps `status` → its `AskEvent` status and `step` → `Step::Tool{text, detail}`, as `ask.ts` does today.
4. **New env var `NODE_BIN`** and a **resources dir** (`<resources>/lsp`) for the bundled Node language servers. C should add both to the env/paths table. `CLANGD_BIN` stays.
5. **`MapNode` serialisation.** Its optional `true` flags (`newFile`, `members`, `signature`) are `bool` with `skip_serializing_if = "is_false"`. `plus`/`minus` are `Option<u32>`, `parent` is `Option<String>`, and `MapEdge.at` is `Option<u32>`. ChangeMap is never written to disk, so the exact JSON shape only matters for tests.
6. **`MapNode.kind` values** are open strings:
   - from `KINDS`: `component`, `class`, `method`, `function`, `variable`, …;
   - from `node()`: `type`, `declaration`;
   - from fold: `file`, `tests`;
   - layout-only: `more`.

   Keep it `String`, not an enum.
7. **D3b.** FileDiff must key its rows `(anchor, hunk_id, index, side)` so the map's gutter can read their rects with `cx.layout(key)`. The panel instance uses `anchor = "map-{file.id}"`. Also needed: the props `only`, `sticky`, `expanded`, `layout` and `source`.
8. **D3a.** `get_whole_file(repo, rev, path)` must return per-line highlight spans, not HTML, that the panel can render with `rich()`. It must also return the plain lines.
9. **D8.** The analysis worktree is registered with git, so D8's `list_worktrees` shows it, as the old app did. If D8 wants to hide it, filter the paths under `GUIDES_DIR`. That would be a behaviour change, and it is D8's call.
10. **Deliberate deviations**, all invisible or bug fixes:
    - diagnostics are keyed by decoded path;
    - a dangling `node_modules` symlink is repaired;
    - a 160-unit slice never leaves a lone surrogate;
    - `readdir` is sorted when looking for `compile_commands.json`;
    - drags might not start on a box's non-button areas;
    - the label halo is a backing rect;
    - there is no per-line opacity transition;
    - line opacity is baked into an opaque colour mixed with `canvas`;
    - the dot grid is world-space and refreshed when the zoom settles.
11. **Matches S10 (as revised).** Edges are drawn with Rune canvas `Shape`s under a camera, not tiny-skia/`Pixels`, following the Rune answers §5. tiny-skia is no longer a dependency of D6.
