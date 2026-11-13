# 10 — D1 App shell, window, routing and page orchestration

Source: `<old-app>` working tree. Shared types are referenced by their TS names and are defined only in `02-contracts.md`, which did not exist yet when this spec was written. Where a name used here differs from the one in contracts, the contracts name wins.

---

## 1. Scope

D1 covers the following:

- The native window and its app lifecycle.
- The menu and ⌘W.
- Startup environment: the login-shell PATH and GUIDES_DIR.
- The router: `/`, `/agents` and `/theme`, plus the query-string `Location`.
- The main page load (`+page.server.ts`) and its caches.
- The main page orchestrator (`+page.svelte`): mode bar, view toolbar, view tabs, body selection, ask-panel host and keyboard shortcuts.
- The worktree tab strip (title bar).
- The sidebar layout and the resize handle.
- The repo, ref and commit pickers.
- Small UI utilities: list navigation, scroll spy, slow flag, lazy thresholds and chunk.

Owned source files, all read in full (✅):

| File | | File | |
|---|---|---|---|
| `electron/main.ts` | ✅ | `src/lib/refs.ts` | ✅ |
| `electron/server.ts` | ✅ | `src/lib/repos.ts` | ✅ |
| `src/app.html` (minus theme script) | ✅ | `src/lib/repos.remote.ts` | ✅ |
| `src/hooks.server.ts` | ✅ | `src/lib/agents/places.ts` (+test) | ✅ |
| `src/routes/+layout.svelte`, `+layout.ts` | ✅ | `src/lib/agents/tabs.svelte.ts` | ✅ |
| `src/routes/+page.server.ts` | ✅ | `src/lib/server/cache.ts` (+test) | ✅ |
| `src/routes/+page.svelte` | ✅ | `src/lib/server/timing.ts` | ✅ |
| `src/routes/no-diff.ts` | ✅ | `src/lib/server/log.ts` | ✅ |
| `src/routes/page.server.test.ts` | ✅ | `src/lib/server/requests.ts` | ✅ |
| `src/lib/tabs.ts` | ✅ | `src/lib/server/discover.ts` (+test) | ✅ |
| `src/lib/keys.ts` | ✅ | `src/lib/server/picker.ts` | ✅ |
| `src/lib/modal.ts` | ✅ | `components/WorktreeStrip.svelte` | ✅ |
| `src/lib/storage.ts` | ✅ | `components/RepoButton.svelte` | ✅ |
| `src/lib/prefs.ts` | ✅ | `components/RepoList.svelte` | ✅ |
| `src/lib/errors.ts` | ✅ | `components/RefPicker.svelte` | ✅ |
| `src/lib/slow.svelte.ts` | ✅ | `components/CommitList.svelte` | ✅ |
| `src/lib/lazy.ts` | ✅ | `components/CommitCard.svelte` | ✅ |
| `src/lib/list-nav.ts` (+test) | ✅ | `components/SidebarLayout.svelte` | ✅ |
| `src/lib/scroll-spy.svelte.ts` (+test) | ✅ | `components/ResizeHandle.svelte` | ✅ |
| `src/lib/chunk.ts` (+test) | ✅ | `components/LazyBlock.svelte` | ✅ |
| `package.json`, `README.md`, `vite.config.ts` | ✅ (config only) | | |

The following are **dropped with no replacement**:

- `hooks.server.ts`'s cross-site refusal. No HTTP server exists any more.
- The `+layout.ts` `ssr=false` setting.
- `server.ts`'s Vite/adapter-node boot.
- `ORIGIN`.
- `data-sveltekit-preload-data="hover"` (see D1-R74).
- Build and editor tooling with no Rust equivalent (integrator, 03 §A): `.gitignore`, `.npmrc`, `.prettierignore`, `prettier.config.js`, `pnpm-lock.yaml`, `pnpm-workspace.yaml`, `tsconfig.json`, `.vscode/*`, `static/robots.txt`. The workspace `Cargo.toml` (C-WP1) replaces `package.json`.

The Visual explainer (3D, D4) is **out of the port** by user decision. That removes the `explainer` view tab, `ExplainerView` and the CSP `frame-src 'self'` rule (it only governed the explainer frame). An old `view=explainer` in a stored href is read as `files` (D1-R64).

---

## 2. Crates and modules

| Where | What |
|---|---|
| `sloppy-core` (C, **consumed, not re-specified**) | `cache` (C-R21, C-R22: `remember`, diff LRU, `revalidate_pr`, `recent_read`, `forget_pr`, `pr_key`, `prs_key`), `Timing` (C-R9), `log` / `logged` (C-R8), `Error` and its display (C-R6, C-R7; replaces `errors.ts` and `requests.ts`), `chunk`, `refs::{same_sha, time_ago}`, `repos::repo_name`, `prefs` (C-R13), login PATH (C-R1), env and `GUIDES_DIR` (§9 of contracts) |
| `sloppy-app::repos` | `scan_repos`, `get_repos`, `rescan_repos`, `pick_repo` (old `discover.ts`, `repos.remote.ts`; fs only, no git during a scan) |
| `sloppy-app::page` | the body of `load_page` (C-R10): `select`, `lane_of`, `guide_for`, `repo_version`; plus `url()`, `navigate`, `invalidate_page`, `invalidate_all` (contracts §4.3, §5) |
| `sloppy-app::ui::shell` | `main.rs` startup, `router`, `menu`, `page` (orchestrator), `strip` (WorktreeStrip), `places` (pure tab logic), `sidebar` (SidebarLayout), `resize` (ResizeHandle), `pickers/{repo_button, repo_list, ref_picker, commit_list, commit_card}`, `list_nav`, `scroll_spy`, `slow`, `keys`. |

---

## 3. Provided interface

### 3.1 Backend (async, on the tokio runtime)

```rust
// sloppy-app::page   (the event contract is C-R10..R12; D1 owns the body, §6.3)
pub fn load_page(req: DiffRequest) -> Live<PageLoadEvent>;   // DiffRequest::from_location is C's (contracts §5)
pub async fn repo_version(root: &str) -> Result<String>;     // old: hex SHA-1 of ref_state(root). In-memory memo key only, never shown or stored, so the port uses a std `DefaultHasher` u64 as hex (no sha1 crate; integrator, I7)

// sloppy-app::repos  (contracts API table: getRepos / rescanRepos / pickRepo)
pub async fn scan_repos() -> Scan;
pub async fn get_repos() -> Result<Scan>;                    // cached_scan(false), shared 10 min
pub async fn rescan_repos() -> Result<Scan>;                 // cached_scan(true); the caller Bridge::set()s the get_repos slot
pub async fn pick_repo(folder: PathBuf) -> Result<String>;   // the dialog runs in the UI (D1-R31); this is repo_root(folder)
```

Everything in `sloppy-core` that the old D1 files held (`cache.ts`, `timing.ts`, `log.ts`, `errors.ts`, `requests.ts`, `storage.ts`, `prefs.ts`, `chunk.ts`) is specified once, in `02-contracts.md`, and consumed here. D1 keeps only how it **uses** them: the cache keys (D1-R25, R27, R33, R35, R37) and the timing step names (§6.3).

### 3.2 UI (in `sloppy-app::ui::shell`)

```rust
pub use sloppy_core::types::page::{HEADER, modes};   // defined in contracts §3.9 (92.0 = 48 strip + 44 mode bar); re-exported here
pub const PANEL_KEY: &str = "ask-panel-width";
pub const PANEL_DEFAULT: f32 = 440.0;
pub fn diff_width(layout: Layout, chars: u32, char_px: f32) -> f32;
// page_column is NOT defined here: D1 consumes D3b's `ui::diff::page_column(avail, left, right, cap) -> (margin_left, width)` (D3b-R23).

// navigation on top of contracts' sloppy_app::nav::{Route, Location} (§5 of contracts)
pub const COMPARE_KEYS: [&str; 7] = ["from", "to", "branch", "commits", "commit", "on", "pr"];
pub fn url(s: &AppState, next: &[(&str, Option<&str>)], reset: bool) -> Location;   // D1-R12
impl Shell {
    pub fn navigate(&mut self, to: Location, opts: Nav, b: &Bridge<AppState>, tx: &mut Tx);   // goto
    pub fn navigate_params(&mut self, next: &[(&str, Option<&str>)], reset: bool, opts: Nav,
                           b: &Bridge<AppState>, tx: &mut Tx);  // url() + navigate; D5 (Elsewhere links, ?ask), D7
    pub fn location(&self) -> &Location;                        // page.url
    pub fn navigating_to(&self) -> Option<&Location>;           // navigating.to
    pub fn navigation_pending(&self) -> bool;                   // navigating_to.is_some(); D7-R62
    pub fn page_data(&self) -> Option<&PageData>;               // page.data
    pub fn restored_ask(&mut self) -> Option<String>;           // D1-R14a, D5-R69 (taken once)
}
// contracts §4.3 names; D1 adds the awaitable return D7 needs (D1-R60a)
pub fn invalidate_page(s: &mut AppState, b: &Bridge<AppState>) -> ReloadDone;   // old invalidate('app:page')
pub fn invalidate_all(s: &mut AppState, b: &Bridge<AppState>) -> ReloadDone;    // old invalidateAll()
pub fn reload(s: &mut AppState, b: &Bridge<AppState>, force: bool);              // View ▸ Reload (force = true)
pub type ReloadDone = futures::future::Shared<futures::channel::oneshot::Receiver<()>>;
pub enum ShellEvent { FocusGained, BecameVisible }                                // D1-R60b, delivered to D7 keep_fresh
pub struct Nav { pub replace: bool, pub no_scroll: bool }            // keepFocus is always on

// components (view fns; state lives in AppState sub-structs owned by D1)
pub fn worktree_strip(s: &AppState, main: &str, place: &Place, fetch: bool) -> El;
pub fn sidebar_layout(s: &AppState, p: SidebarProps) -> El;          // used by D3b DiffSkeleton, D4 GuideView, D8 agents page
pub fn resize_handle(key: &str, p: ResizeProps) -> El;               // used by D8 agents page (TERMINAL_KEY)
pub fn stored_size(key: &str) -> Option<f32>;
pub fn ref_picker(id: &str, p: RefPickerProps) -> El;               // used by D4 GuideDialog
pub fn commit_list(id: &str, p: CommitListProps) -> El;             // used by D4 GuideDialog
pub fn repo_list(id: &str, p: RepoListProps) -> El;
pub fn list_nav(key: &KeyEvent, nav: ListNav) -> bool;               // used by D7 PrList
pub fn current_index(tops: &[f32], line: f32, end: Option<(f32, i32)>) -> i32;
pub struct ScrollSpy { .. }  impl ScrollSpy { pub fn current(&self) -> Option<&str>; }  // D4 GuideView, D3b FileList
pub fn reveal_in_list(list_key: &str, row_key: &str, top_inset: f32, tx: &mut Tx);    // scroll-spy.ts `reveal`
pub fn typing(s: &AppState, tx: &Tx) -> bool;                        // keys.ts, used by D4 GuideView, D5 AskLayer, D6 ChangeMapView
pub struct Slow;  impl Slow { pub fn update(&mut self, busy: bool, tx: &mut Tx); pub fn current(&self) -> bool; }

// places.rs (pure, used by D8 agents page)
pub enum Place { Prs, Tree { path: String }, Pr { number: u64, root: String } }
pub struct Tabs { order: Vec<String>, closed: Vec<String>, prs: Vec<u64>, preview: Option<u64> }
pub fn linked_pr(...), worktree_of_pr(...), signal(&SessionSummary) -> Signal, loudest(...),
       ordered(...), tab_keys(...), first_tabs(...), move_tab(...), reordered(...);
pub const LAST_SESSION_KEY: &str = "agents-last-session";
pub fn read_tabs(main) -> Option<Tabs>; pub fn save_tabs(main, &Tabs); pub fn checked_out(main, number, path); pub fn in_tab_order(main, trees);
```

`closeTab` is the old `window.closeTab`. It is `fn close_tab(s: &mut AppState, tx) -> bool`. The File ▸ Close Tab (⌘W) menu action calls it.

### 3.3 Signal (places.ts SIGNALS)

`Signal { glyph: Dot | Check, class_token: &'static str, title: &'static str }`. Callers use this from D1. D8 also uses it, on the agents page.

---

## 4. Consumed interface

| From | What |
|---|---|
| C `02-contracts` | `Bridge`, `Query`, `LiveQuery`, `Live<T>` (§4); `nav::{Route, Location}`, `DiffRequest::from_location` (§5); `page::{DiffMode, Inputs, Selection, ResolvedRange, BranchSelection, Lane, PageData, DiffPayload, PageLoadEvent, Width, Tab}` (§3.9); `Place`, `Tabs` (§3.7, D1-owned behaviour); `cache`, `Timing`, `log`, `Error` (C-R6..R9, C-R21, C-R22); `Prefs` + `prefs::keys` (C-R13, §8.3); env (§9); `same_sha`, `time_ago`, `repo_name`, `chunk`; shared types `Branch`, `Commit`, `CommitInfo`, `FoundRepo`, `Scan`, `DiffFile`, `ChangeSummary`, `ChangeMode`, `Layout`, `Guide`, `GuideListing`, `Scope`, `Thread`, `PullRequest`, `PrSummary`, `PrView`, `ReviewThread`, `Anchor`, `WorktreeStatus`, `SessionSummary`, `BranchInfo` |
| D3a `30-diff-engine` | `sloppy_git::{repo_root, ref_state, current_branch, default_branch, is_default_branch, branch_base, resolve_commit, resolve_start, list_branches, list_commits(root, rev, limit /* TS default 200, passed explicitly */), recent_commits, commit_info, nearest_branch, describe_branch, commits_in_range, empty_tree, read_diff, former_tips, error_message}`, `sloppy_diff::{parse_diff, line_stats, annotate_changes, highlight_files, columns_of, find_hunk}`, test fixtures `sloppy_git::testing::{TestRepo, Fixture}` (feature `testing`) |
| D3b `31-diff-viewer` | `FileDiff` builder used through its virtual-host API: `rows()`, `estimate()`, `build_row()`, `header(.., overlay)`, `content_width(ch)`, `sticky_inset()` (136 / 152 / 184), `find_source()` (no `page_rows`: the host concatenates `FileDiff::rows`); `DiffViewState` (+ `index(host)` → `RowIndex`, `offer_key`), `DiffHost`; `file_list`, `find_bar` + `find_key`, `changes_toolbar`, `diff_skeleton`; `page_column` + `Cap`, `Width`; `display_path` |
| D2 `20-visual` | `t()`, `begin_frame(store, cx)` (called first in every window's view), `ThemeStore`, `PopoverStack` (Escape and pointer-down routed to it before any other handler; `any_open_in(title bar)` drops the drag region, D2 N8); `button(Look{variant: Tint \| Solid \| Danger \| Ghost, size: Xs \| Sm \| Lg, icon, pressed})`, `segmented`, `popover`, `logo`, `theme_toggle`, `status_badge`; tokens: `canvas surface subtle line fg muted faint sidebar accent add del mod ink ink-soft`; shadows `raised pressed float strip`; radius scale |
| D4 `40-ai` | `sloppy_ai::{list_guides, load_guide, prepare_guide, guide_ending_at, get_range}`; `GuideJob` store (`covers`, `running`, `done`, `failure`, `cancel`, `follow`) + `open_if_still`; components `GuideDialog`, `GuideRunning`, `GuideView`, `SavedGuides`, `AgentPicker` (no `ExplainerView`: out of the port) |
| D5 `50-ask` | `sloppy_ask::{adopt_threads, load_threads, prepare_threads}`, `branch_scope`; `Threads` + `ThreadsConfig` (`configure`, `resume`; fields `panel expanded open into running list attached`; `show close back replying`); `reveal`, `reveal_anchor`, `with_picked`; `Mentionable`, `people_on`; `ask_layer(s)` + `ask_layer_key`, `ask_lens(.., docked: true, sessions, on_session, on_show)`, `added_lines(threads, id, on_jump)`, `chat::chat_header` |
| D6 `60-lsp` | `change_map_view(ChangeMapProps)` |
| D7 `70-pr` | `sloppy_gh::{check_pr_number, read_pull_request, recent_pull_requests}`, `get_pull_requests`, `fresh::{keep_fresh, on_event}` (fed by D1-R60b), `jump::jump_to_thread`; view fns `pr_list`, `pr_skeleton`, `pr_overview`, `review_nav`, `review_card` (app level) |
| D8 `80-agents` | `sloppy_agents::{main_checkout, follow_worktrees, checkout_pr}`; `session_view`; the agents page view (`Route::Agents`) |

---

## 5. Local data models

```rust
// Location, Route, DiffRequest, PageData, DiffPayload and PageLoadEvent are contracts' types.
// The `ask` param (D1-R14a) is an ordinary Location param; it is not part of DiffRequest, so it never reloads.

pub struct ShownDiff { pub payload: DiffPayload, pub mode: DiffMode }

pub enum View { Overview, Guide, Map, Files }

/// The files page's one virtual list (D1-R131..R138). Rebuilt when `files_version` or `layout` changes.
pub struct FilesHost {
    rows: Vec<HostRow>,                 // CommitCard, Spacer, (file_index, RowItem), NoChanges
    file_rows: Vec<Range<usize>>,       // each file's row range in `rows`, page order
    content_width: f32,                 // D3b-R24, computed once per (files_version, layout)
    built_for: (u64 /*files_version*/, Layout),
    top_file: Option<usize>,            // D3b-R30 overlay owner
    viewport: Live<[f32; 2]>,           // scroll offset of the scroll_xy viewport
}
pub enum HostRow { CommitCard, Spacer, File { file: usize, item: RowItem }, NoChanges }

pub struct PageState {               // the old +page.svelte locals
    diff: ShownDiff, ready: bool, pending: bool, held: View,
    load: LiveQuery<PageLoadEvent>,   // the current load_page stream; replacing it drops (cancels) the old one
    request: Option<DiffRequest>,     // what `load` is loading (equality ignores force)
    loaded_at: Option<Location>,      // replaces `awaitedAt`
    scrolled: HashMap<View, f32>, after_switch: Option<(View, AfterSwitch)>,
    last_sessions: HashMap<String, String>, in_session: bool,
    checking_out: Option<u64>, checkout_failure: Option<(String /*href*/, String)>,
    seen_prs: Option<(String, Vec<PrSummary>)>,
    dialog: Option<GuideDialogMode /* Pick | OnScreen */>, asked_running: String,
    layout: Layout, width: Width, pr_view: PrView, side_view: PrView,
    split_anyway: bool, commits_height: Option<f32>, panel_width: Option<f32>,
    loading: Slow, reading: ScrollSpy, jumped: Option<String> /* old location.hash */,
    threads_version: u64,             // D1-R87, bumped per applied diff payload
    reload_waiters: Vec<oneshot::Sender<()>>,  // D1-R60a, resolved on the next Diff event or when `load` is replaced
}

pub struct StripState { dragging: Option<DragState>, choosing: bool, opened_for: String }
pub struct SidebarState { docked: bool, folded: bool, opened: bool, instant: bool, moving_until: Option<Instant>,
                          tip: Option<(String, f32)>, tip_hidden_at: Option<Instant>, char_px: f32, total: f32, stored: Option<f32> }
pub struct Signal { pub glyph: Glyph, pub class_token: &'static str, pub title: &'static str }
pub struct ListNav<'a> { pub active: usize, pub count: usize, pub list_key: Option<&'a str>, pub on_move: &'a mut dyn FnMut(usize), pub on_enter: &'a mut dyn FnMut() }
```

---

## 6. Behaviour

### 6.1 Startup, window, lifecycle (electron/main.ts)

- **D1-R1 Login PATH.** C-R1 (`sloppy_core::init` runs it first in `main`). Not re-specified here.
- **D1-R2 GUIDES_DIR.** Contracts §9: the default `<config_dir>/sloppy-diff/guides` is `~/Library/Application Support/sloppy-diff/guides` on macOS, which is exactly where the packaged Electron app kept guides, so old guides are found. D1 sets nothing.
- **D1-R3 Single instance.** A second launch focuses the first window and exits. Implement it with a Unix socket at `<AppDirs.state>/sloppy-diff.sock`:
  - Startup tries to connect. On success it writes `focus\n` and exits 0.
  - Otherwise it binds the socket. A stale socket file is removed first.
  - A background thread accepts connections, and each one calls `handle.open()`. That shows or recreates the window, un-minimizes it and brings the app to the front (Rune answer 6).
  - Rune has no single-instance detection of its own. On macOS LaunchServices already keeps one instance per bundle, so the socket matters mostly for running the binary directly and for Linux.
- **D1-R4 Window.**
  - Size, title and minimum: 1440×900, initial title `sloppy-diff`. The min size is Rune's default (420×400); Electron had none.
  - Chrome: `full_size_content: true`, `traffic_lights: Some((16.0, 17.0))`, `drag_regions: true`, and `Titlebar::new(48.0)`. This is the old `hiddenInset` style: the traffic lights are centred in the 48 px strip.
- **D1-R5 Window title.** Every time the main route's repo changes, call `tx.set_title(..)` with `"{repo_name(data.repo)} · sloppy diff"`. "sloppy diff" here has a space, not a hyphen. This is the old `<svelte:head><title>`, which Electron mirrored into the window title. The `/agents` and `/theme` titles are D8's and D2's.
- **D1-R6 Lifecycle.**
  - Use `keep_running()`: closing the window does not quit on macOS, and on other platforms closing the last window quits.
  - The Dock icon reopens the window when none is open. Use `App::on_reopen` (macOS only) and return `false`, so Rune's default runs: it brings back a minimized or hidden window, else the main window. The route and page state survive, because Rune keeps the window state (a small deviation: Electron reloaded `/`).
  - Quit runs `shutdown()`, which cancels the tokio runtime. Each domain kills its own children (agents, LSPs, ptys) on drop or through its shutdown hook.
- **D1-R7 Startup failure.** If the runtime cannot start, show an error dialog titled `sloppy-diff could not start` with the error text, then quit. There is no server any more, so the old "server stopped" dialog has nothing to replace.
- **D1-R8 External links.** Every link that the old app opened with `target=_blank`, or that pointed outside ORIGIN, goes through `tx.open_url`. This includes "Open on GitHub ↗" and the PR links in D7.
- **D1-R9 Menu.** The menu is macOS only through Rune; elsewhere there is no menu bar. On Windows and Linux, `on_key` binds `Chord::parse("mod+w")` to `close_tab` (and consumes it even when it returns false) and `mod+shift+w` to `tx.close_window()`.
  - **App menu:** winit's default (About, Hide, Quit ⌘Q).
  - **File:**
    - `Close Tab`: `MenuItem::new("Close Tab", close_tab).menu("File").key_equivalent("cmd+w")`. A custom item with a standard item's key equivalent takes it, so the standard Window ▸ Close then shows no shortcut (Rune answer 8). Runs `close_tab(s)`, and nothing happens when it returns false. In particular the window does not close: on the main checkout's tab, the PR list, or `/theme`.
    - `Close Window`, `cmd+shift+w`, runs `tx.close_window()`.
  - **Edit:** Undo, Redo, Cut, Copy, Paste, Select All (`standard_menus` Edit).
  - **View:**
    - `Reload`, `cmd+r`, runs `shell.reload(force: true)` (D1-R60).
    - `Toggle Full Screen`, `ctrl+cmd+f`, runs `tx.toggle_full_screen()`.
    - Page zoom (⌘+ / ⌘− / ⌘0) is not ported; Rune has no UI scale (§10.2).
  - **Window:** `standard_menus()` (Minimize ⌘M, Close, which loses ⌘W to Close Tab as above), plus `Zoom`, which runs `tx.toggle_maximized()`.

### 6.2 Router and Location

- **D1-R10 Routes.** Contracts §5: `Route::{Diff, Agents, Theme}` with the params listed there, plus `ask` on `Diff` (D1-R14a). `Agents` is rendered by D8, `Theme` by D2. Startup opens `Location { route: Diff, params: [] }`.
- **D1-R11 Href format.** `Location::to_href` / `parse_href` are contracts'. D1 uses them for `worktree-tabs-last` values (D1-R96).
- **D1-R12 `url(next, reset)`.**
  - Start from `navigating_to` if a navigation is still loading, else the current Location. This way a second pick doesn't undo the first.
  - If `reset` is set, `delete` every key in `COMPARE_KEYS`.
  - Apply `next` in order: a non-empty value is `set` (in place if present, else appended), `None` or `""` is `delete`d.
  - `pr=` (present and empty) only comes from strip links, never from `url()`.
- **D1-R13 `navigate(loc, opts)`** is `goto(loc, {keepFocus, noScroll: opts.no_scroll})`. Without `no_scroll` the page scrolls to 0 once the `Page` event has landed, which is before the diff streams in. `opts.replace` adds no history entry; there is no history UI in the app, so it only matters to D5's intent.
- **D1-R14 What reloads.** Contracts §5: `load_page` re-runs only when `DiffRequest::from_location(new) != current request` (repo, inputs, mode, change_mode). A navigation that changes only `view` and/or `ask` swaps the location and loads nothing. Invalidation always re-runs it. `layout`, `width` and the PR view are client state and never reload (D1-R59).
- **D1-R14a The `ask` param** (D5-R69).
  - D5 owns its meaning and writes it with `navigate_params(&[("ask", v)], reset=false, Nav { replace: true, no_scroll: true })`. A replace navigation adds no history entry, and since `ask` is not a load input nothing reloads and `held` is not touched.
  - `url(.., reset)` keeps `ask`, as the old `url()` did: it is not in `COMPARE_KEYS`. D5-R68 drops a thread id that no longer exists.
  - D5 reads it on "the first settle after D1 restores a route that has `ask`". D1 signals this with `Shell::restored_ask() -> Option<&str>`, which is `Some` once, after the first diff payload of a route opened from a stored href (a strip tab, View ▸ Reload), and None after D5 takes it.
  - Across app restarts the route is not persisted, matching Electron, which always reopened `/`. This answers D5 open question (a).

### 6.3 Page load (`load`, old `+page.server.ts`)

`load_page(req)` yields the events of C-R10 in order: at most one `Redirect`, else `Page`, `Diff`, and at most one `Fresh`. `force` is C-R11's. The step names below are the `Timing` names (C-R9); the page.server tests match on them.

**Repo pick is `force = false`** (I16, resolved; contracts §4.3 agrees): the old `RepoButton` did an in-app `goto(?repo=…)`, a data request.

- **D1-R20 Request.** `DiffRequest::from_location(loc, prefs, force)` (contracts §5) gives `repo`, `inputs`, `mode: DiffMode` and `change_mode`. The rules (repo fallback `REPO` → cwd; mode by `has("pr")` → branch → commit → to → worktree; `changes` param → pref → tokens, invalid → tokens) are contracts'.
- **D1-R23 Client prefs.** `layout`, `width` and `pr_view` are not in `PageData`. The page reads them from Prefs when `PageState` is created (C-R12, D1-R59): `layout` default split, `width` default max, `prs` default `all` when absent or not one of `PR_VIEWS`.
- **D1-R24 Guides.** `guides = timing.measure("guides", list_guides())`: all repos' saved guides, whatever state the current repo is in.
- **D1-R25 Root and version.**
  - `root = measure("root", remember("root\0{repo}", "", repo_root(repo)))`. The version string is empty, so the entry is never invalidated except when it fails.
  - `version = measure("version", repo_version(root))`.
  - If either fails, yield `Page { repo: requested repo, mode, inputs, change_mode, guides, main: None, branch: None, default_base: None, branches: [], commits: [] }`, then `Diff(DiffPayload::no_diff(Some(err.to_string())))`, and end (C-R10). This also covers a repo that moved or was deleted since it was opened.
- **D1-R26 Main checkout.** `main = main_checkout(root).unwrap_or(root)`.
- **D1-R27 `cached(name, compute, detail="")`** = `timing.measure(name, remember("{root}\0{name}\0{detail}", version, compute))`.
- **D1-R28 Head.** `head = cached("head", (current_branch(root), default_branch(root)))`. It is shared by everything below. Start it at once and don't await it yet.
- **D1-R29 The redirect rule** (old 307, C-R10 `Redirect`). Applies only in `branch` mode.
  - `[_, default_base] = head`. `name = inputs.branch`.
  - `base = is_default_branch(name, default_base) && cached("base", branch_base(root, name, default_base).ok_or(Undefined), name)`. A failed `branch_base` counts as "unknown" and does not redirect.
  - If `base` is exactly "no base" (`Ok(None)`), return `Redirect`. The redirected Location is the current one with `branch` and `commits` removed, `commit` set to `resolve_commit(root, name)` (12-char short sha) and `on` set to `name`. Every other param is kept (repo, view, changes…).
  - The UI follows a `Redirect` by replacing the location and loading again (D1-R61).
- **D1-R30 Meta lists.**
  - `rev = commit ? "" : branch ? inputs.branch : inputs.to`.
  - `meta = join(`
    - `cached("branches", list_branches(root).unwrap_or([])),`
    - `cached("commits", mode == commit ? recent_commits(root) : list_commits(root, rev), detail = "{mode==commit}\0{rev}")`
    - `)`

    `{mode==commit}` is written as `true` / `false`.
  - These run at the same time as the diff and are not awaited before it. If `meta` fails, use `([], [])`.
- **D1-R32 `select(root, mode, inputs, current, default_base) -> Selection`.** Here `none = {branch: None, commit: None, on: None, pr: None}`.
  - **worktree:**
    - `from = inputs.from` or, if empty, `"HEAD"` when `resolve_commit(root, "HEAD")` succeeds, else `empty_tree(root)`.
    - Returns `{from, to: "", range: None, ..none}`. A repository without commits compares its files against nothing.
  - **commit:**
    - `commit = commit_info(root, inputs.commit)` and `to = commit.hash[..12]`.
    - In parallel:
      - `from = commit.parent_hashes[0][..12]`, or `empty_tree(root)` when there are no parents. A merge is shown against its first parent.
      - `on = inputs.on` (non-empty), or `nearest_branch(root, commit.hash, default_base, [current]).ok()` (failure gives `None`).
    - Returns `{from, to, range: {from, to}, branch: None, commit, on, pr: None}`.
  - **pr:** `{pr, from, to} = read_pull_request(root, check_pr_number(inputs.pr)?)`. Returns `{from, to, range: {from, to}, ..none, pr}`.
  - **range:**
    - `from = inputs.from || "HEAD"`.
    - In parallel: `from_sha = resolve_start(root, from)` and `to_sha = resolve_commit(root, inputs.to)`.
    - Returns `{from, to: inputs.to, range: {from_sha, to_sha}, ..none}`. The unresolved names stay in `from` / `to`.
  - **branch:**
    1. `about = describe_branch(root, inputs.branch, default_base)` and `commits = about.commits` (oldest first).
    2. Split `inputs.commits` on the first `..` into `[a, b]`.
    3. `index(sha)`: for an empty sha, -1. Otherwise the first `i` where `commits[i].sha.starts_with(sha) || sha.starts_with(commits[i].sha)`, or -1.
    4. `i = index(a)`, `j = index(b or a)`. If `i > j`, swap them.
    5. If `i >= 0`:
       - `from = resolve_commit(root, "{commits[i].sha}^")` and `to = resolve_commit(root, commits[j].sha)`, run in parallel.
       - Returns `{from, to, range: {from, to}, branch: {..about, first: commits[i].sha, last: commits[j].sha}, commit: None, on: None, pr: None}`.
    6. Otherwise: `range = {from: about.merge_base, to: about.tip}`. Returns `{..range, range, branch: {..about, first: None, last: None}, ..}`.
    7. An index that doesn't match, such as `commits=abc`, falls through to the whole branch.
- **D1-R33 `selection()` caching.**
  - `pr` mode with a number uses D1-R37.
  - `worktree` mode calls `select` directly, uncached, because the working tree changes without any ref moving.
  - Every other mode uses `cached("select", select(..), detail = "{stable serialisation of inputs in the order from,to,branch,commits,commit,on,pr}\0{current}\0{default_base}")`.
- **D1-R34 `lane_of(root, name, default_base) -> Lane`.**
  - `base = branch_base(root, name, default_base)`.
  - If `base` is None: `{name, base: None, commits: list_commits(root, name, 100).reversed(), earlier: []}`. Commits are oldest first.
  - Otherwise, in parallel: `commits = commits_in_range(root, base.merge_base, name)` and `earlier = list_commits(root, base.merge_base, 50)`, which is newest first. Returns `{name, base: Some(base.name), commits, earlier}`.
- **D1-R35 `work(selection, default_base)`.** This is the diff.
  1. **Lane.** If `selection.on` is set, `lane = cached("lane", lane_of(root, on, default_base).ok(), on)`. A failure gives `None`.
  2. **Diff cache.**
     - `key = range ? "{root}\0{range.from}\0{range.to}\0{change_mode}" : None`.
     - On a hit in `cached_diff::<(files, changes)>(key)`, return `{selection, lane, files, changes}`. Nothing below runs, so the `diff`, `changes-*` and `highlight` timing entries are absent.
  3. **Read and annotate.**
     - `(from, to) = range ? (range.from, range.to) : (selection.from, selection.to)`. Resolved shas are used whenever there are some, so a ref that has moved is never cached under its old commits.
     - `files = parse_diff(measure("diff", read_diff(root, from, to)))`.
     - `changes = measure("changes-{change_mode}", annotate_changes(&mut files, change_mode))`. This must run before highlighting, because the spans become overlays.
     - `measure("highlight", highlight_files(root, from, to, &mut files))`.
  4. **Store.** If there is a key, `store_diff(key, (files, changes), line_stats(all hunks).lines)`.
- **D1-R36 `described(work_result)`.**
  1. `range_scope = range ? "{from}..{to}" : None`.
  2. Scope, first that applies:
     - `pr` → `"pr-{number}"`
     - a branch with `first == None` → `branch_scope(name)`
     - otherwise `range_scope ?? "worktree"`
  3. If `range_scope` exists and differs from the scope, `adopt_threads(root, range_scope, scope)` (D5) before reading.
  4. In parallel:
     - `guide = measure("guide", guide_for(root, range, files, branch_whole_name))`
     - `threads = measure("threads", prepare_threads(load_threads(root, scope), files))`
  5. Return `{..DiffPayload::no_diff(None), selection, lane, files, changes, guide, scope, threads}`.
  6. `guide_for(root, range, files, branch)`:
     - No range → None.
     - `g = load_guide(root, range.from, range.to)`. If found, return `prepare_guide(g, files)`.
     - Otherwise, with no branch → None.
     - Otherwise `earlier = guide_ending_at(root, former_tips(root, branch))`. If found, return `{..prepare_guide(earlier, files), earlier: true}`.
- **D1-R37 PR selection.** Only in `pr` mode with a non-empty `inputs.pr`.
  - `pr = head.then(|(current, db)| revalidate_pr(pr_key(root, inputs.pr as number), || select(..), force))`.
  - `selection()` is `measure("pr", pr.now)`.
  - When `force` is set, also fire and forget `recent_pull_requests(main, true)`, so the list beside it is warm.
- **D1-R38 PR list.** Only in `pr` mode with an empty `inputs.pr`. `listed = recent_pull_requests(main, force)`.
- **D1-R39 Event order and concurrency** (C-R10).
  1. The diff work (`described(work(selection()))`, or the list read) is started at once, in parallel with `meta` and `head`.
  2. Await `meta` (`[[], []]` on failure) and `head`, then yield `Page { repo: root /* the toplevel, not the input */, mode, inputs, change_mode, guides, main, branch, default_base, branches, commits }`. Log `timing.header()` at scope `page`; this replaces the HTTP Server-Timing header.
  3. Yield `Diff(payload)`:
     - PR list: `measure("prs", listed.now)` → `no_diff(None)` with `prs`.
     - otherwise the described payload.
     - Any error → `no_diff(Some(err.to_string()))`.
     - `payload.timing = timing.header()` when it finished.
- **D1-R40 `Fresh`** (C-R11).
  - PR with a number: await `pr.fresh`; if it is `Some(next)` and `next != now` (derived `PartialEq`), yield `Fresh(described(work(next)))`.
  - PR list: await `listed.fresh`; if it differs from `now`, yield `Fresh(no_diff(None) with prs)`.
  - Errors and equal values yield nothing. Other modes have no `Fresh`. Then the stream ends.
- **D1-R42 Dev.** The old app cleared the diff cache on module reload in dev. With the Rune `hot` feature, call `clear_diffs()` when a hot patch lands. Otherwise skip it.

### 6.4 Caches, timing and log

Specified in contracts (C-R21/R22 cache, C-R9 `Timing`, C-R8 `log`/`logged`), with their golden tests there. D1 only uses them:
- memo keys: `root\0{repo}` (version `""`), `{root}\0{name}\0{detail}` for `head`, `base`, `branches`, `commits`, `select`, `lane` (version = `repo_version`);
- diff LRU key `{root}\0{from}\0{to}\0{change_mode}`, weight `line_stats(all hunks).lines`;
- PR: `revalidate_pr(pr_key(root, n), select, force)` and `recent_pull_requests(main, force)` (D7, on top of `prs_key`).

### 6.6 Repos: discover, picker

- **D1-R51 Roots.** Split `REPO_ROOTS` on `:` and drop empties. If any remain, resolve each to an absolute path. Otherwise use `[home_dir]`.
- **D1-R52 Scan.**
  - Limits: `depth = REPO_SCAN_DEPTH as number || 6`; `MAX_FOLDERS = 200_000`; `BUDGET = 10 s`; `CONCURRENCY = 32`.
  - The walk is breadth first. The queue starts as the roots at level 0.
  - While the queue is non-empty:
    1. If the elapsed time exceeds the budget or `folders > MAX_FOLDERS`, set `truncated = true` and stop.
    2. Take up to 32 entries and read them concurrently, `folders += 1` each.
  - For one folder:
    1. List its entries, without following symlinks. Use the `file_type()` of the dir entry, so a symlink to a dir is not a dir.
    2. An entry named `.git`, of any type, marks the folder a repo.
    3. Skip non-directories and names that start with `.`.
    4. Skip names in `SKIP`, and names in `SKIP_IN_HOME` when the folder is the home dir.
    5. Queue each remaining child at `level + 1` if `level + 1 <= depth`.
    6. If the folder is a repo, record it and queue **no** children.
    7. An unreadable folder yields nothing.
  - `SKIP` = `node_modules bower_components vendor target dist build out coverage venv __pycache__ site-packages Pods DerivedData`.
  - `SKIP_IN_HOME` = `Library Applications Movies Music Pictures Public go`.
- **D1-R53 Describe.**
  1. `git_dir = path/.git`. If that is a file containing a line `^gitdir: (.+)$`, `git_dir = resolve(path, trimmed)`.
  2. `branch`: from the `^ref: refs/heads/(.+)$` line of `git_dir/HEAD`, trimmed, else None.
  3. `active` = the max mtime of `logs/HEAD`, `index`, `HEAD` and `FETCH_HEAD`. A missing file counts as 0, and an overall 0 gives None. Otherwise it is an ISO-8601 UTC string with milliseconds (`2024-01-01T00:00:00.000Z`).
  4. `remote` = the `config` regex `\[remote "origin"\][^\[]*?url\s*=\s*(.+)`, group 1 trimmed.
  5. `name = repo_name(path)`, the last non-empty `/` segment, or the path itself.
- **D1-R54 Scan result.**
  - Sort repos by `active` descending as strings, None as `""`, so it goes last. The sort is stable.
  - `Scan { home, roots, repos, scanned_at: now ISO, ms, folders, truncated }`.
- **D1-R55 `cached_scan(refresh)`.**
  - Return the stored shared future if `!refresh` and it is under 10 min old.
  - Otherwise start a new scan, store `{at: now, scan}` and clear the store if it fails.
  - `rescan_repos = cached_scan(true)`. Any open RepoList that later calls `get_repos` then sees the new scan, because the store was replaced.
- **D1-R31 Pick a folder (`pickRepo`).**
  - Use Rune's `tx.open_folder(FileDialogOptions { title: "Choose a git repository".into(), directory: Some(start), ..Default::default() })`. This needs the `native-file-dialog` feature. `directory` exists (Rune answer 7); whether the Linux portal honours it is UNVERIFIED and harmless.
  - `start` is the first existing path among `parent(near)`, `near` and home. `near` is the current main.
  - On cancel, nothing happens.
  - On a pick, call `pick_repo(folder)`, which is `repo_root(folder)`. A folder inside a repo opens the whole repo. If that fails, the error is `"{folder} is not inside a git repository"`.
  - Dialog errors show their message.
  - `picker.ts` (osascript, zenity, kdialog) is not ported. §10.2 keeps its exact behaviour as a fallback note, only for the case where the native dialog fails on some platform.

### 6.7 Places and tab strip logic (places.ts, tabs.svelte.ts)

- **D1-R56 `linked_pr(tree, prs)`.**
  - `made` = the digits from the regex `/pr-(\d+)$` on `tree.path`.
  - Return the first PR where `number.to_string() == made`, or where `tree.branch` is set, `pr.head_ref_name == tree.branch` and `head_ref_name != base_ref_name`.
  - `worktree_of_pr(n, trees, prs)` = the first tree whose `linked_pr` has number `n`.
  - Known corner: only the name is compared, so a fork's branch with the same name as a branch here also matches.
- **D1-R57 Signals.** Ordered loudest first; the first match wins:

  | # | Test | Glyph | Class token | Title |
  |---|---|---|---|---|
  | 0 | `waiting` | dot | `bg-mod` | `Needs you` |
  | 1 | status `running` or `starting` | dot | `bg-accent animate-pulse` | `Working` |
  | 2 | `unread && failed` (truthy) | dot | `bg-del` | `Stopped or failed, not looked at yet` |
  | 3 | `unread` | check | `text-accent` | `Done, not looked at yet` |
  | 4 | always | dot | `bg-muted/50` | `Idle` |

  - `loudest(sessions)`: among the sessions with `open`, take the one with the lowest rank. The sort is stable, so ties keep input order. Return it if its rank is under 4, else None.
- **D1-R58 Tabs.**
  - `ordered(trees, order)` sorts stably by `at(t)`:
    - main → -1
    - in `order` → its index
    - else → `order.len()`
  - `tab_keys(tabs, trees, prs)`:
    - `open` = `ordered(trees, tabs.order)`, filtered to main or not in `tabs.closed`. Push each path.
    - Then `read` = `tabs.prs`, plus `tabs.preview` if it is set and not already in `prs`. Push `"#{n}"` for each `n` that has no `worktree_of_pr`.
  - `first_tabs(trees, prs)` = `{order: [], closed: [paths of quiet trees], prs: [], preview: None}`. A tree is quiet when it is not main, has no open session and has no `linked_pr`.
  - `move_tab(keys, key, over)`:
    - Return `keys` unchanged when `key` or `over` is missing, when they are equal, or when exactly one of them starts with `#`.
    - Otherwise remove `key` and insert it at `over`'s **original** index.
  - `reordered(tabs, keys)` keeps every other field of `tabs` and sets:
    - `order = [tree keys in new order] ++ [old order entries not in them]`
    - `prs = [# keys as numbers]`
    - `preview = (preview set and in prs) ? None : preview`
  - Persistence is in the pref `worktree-tabs:{main}` as JSON `{order, closed, prs, preview}`.
    - `read_tabs` returns None when the pref is missing, unparseable, or `closed` is not an array. An earlier format counts as a fresh start.
    - `save_tabs` writes the pref and bumps a version counter in `AppState`, so the view rebuilds.
  - `checked_out(main, n, path)` runs after a PR checkout. If tabs exist, save:
    - `order = order − path + [path]`
    - `closed = closed − path`
    - `prs = prs − n`
    - `preview = preview == n ? None : preview`
  - `in_tab_order(main, trees) = ordered(trees, read_tabs(main).order or [])`.

### 6.8 Page orchestrator state machine (+page.svelte)

**Navigation and streaming**

- **D1-R59 Client prefs.**
  - `layout`, `width` and `pr_view` are read from Prefs when `PageState` is created (C-R12). After that they are local state, not reset by later loads.
  - `side_view` starts as `All`.
  - `ChangesToolbar` (D3b) and `PrList` (D7) persist these.
- **D1-R60 Load driver.**
  - `navigate(loc)`:
    1. `held = view`. This happens for every navigation, the old `beforeNavigate`.
    2. `req = DiffRequest::from_location(&loc, prefs, false)`. If `Some(req) == request`, swap the location and stop (D1-R14).
    3. Otherwise set `navigating_to = loc`, `request = req`, and `b.live(s, |s| &mut s.page.load, move |_cancel| load_page(req))` (contracts §4.2: `open: FnOnce(CancellationToken) -> Live<T>`). Replacing the `LiveQuery` drops the old stream, which cancels it, so a later navigation always wins (C-R12).
  - `invalidate_page` re-runs `load_page` for the current request with `force = false`; `invalidate_all` does the same, then calls every domain's `refresh_queries(s, b)` in the order D3, D4, D5, D6, D7, D8 (contracts §4.3), and D1's own: re-request `get_pull_requests(main)`.
  - `reload(force)` re-runs it with the given `force` (View ▸ Reload: `true`). First open: `force = true`.
  - Each event is applied by D1-R61.
- **D1-R60a Background reload for D7** (replaces `invalidate('app:page')`, `invalidateAll` and `page.data.diff` awaiting; D7 contract note 6).
  - `invalidate_page` and `invalidate_all` return `ReloadDone`, a shared `oneshot` receiver. It resolves once the new `Diff` event has been applied (D1-R61), or once the stream was replaced by a later navigation or ended without one. It never errors, so D7's `refresh()` can await it from its write task and then clear its busy state through `bridge.command`'s `done`.
  - `invalidate_page` is the page-only reload (D7-R62 ticks). `invalidate_all` is D7-R60's `refresh()`: it also runs every domain's `refresh_queries` (non-live queries only, live streams are not restarted). The page-only one never does, because a query left over from another range would close language servers the visible one uses. This answers contracts open question 6: yes, the old `invalidateAll` re-ran queries too, and `keepFresh` deliberately used `invalidate('app:page')` to avoid that.
  - `Shell::navigation_pending()` = `navigating_to.is_some()`.
  - A background reload (`invalidate_page` / `invalidate_all`) is always an `again` reload (D1-R61): nothing shows itself loading, and **no client state is reset**. `PageState`, D7's `MergeForm`, comment drafts, the open sidebar, the ask panel and the scroll position all stay; only the data swaps (`same()` keeps the files when the range is unchanged).
- **D1-R60b Window events for D7's `keep_fresh`.**
  - D1 delivers `ShellEvent::FocusGained` and `ShellEvent::BecameVisible` (un-minimized or un-occluded) to `sloppy_app::ui::pr::fresh::on_event` (D7-R61). D1 also runs `keep_fresh` for every page mode with `poll = mode == pr` and `also = refresh the PR list query`, toggling D7's `fresh_enabled` as the Main route is entered and left.
  - Source of the events (resolved, Rune answer 19, contracts §4.3): the root's `.on_window_focus(|s, focused, tx| ..)` gives `FocusGained`; a poll of `AppHandle::is_visible()` going false → true gives `BecameVisible` (no callback exists). No online/offline event, so the old `online` trigger is dropped.
  - The 30 s poll and the 5 s skip window are D7's (D7-R61, R62); D1 only provides the events, the reload and `navigation_pending`.
- **D1-R61 On each `PageLoadEvent`** (C-R12).
  - **`Redirect(loc2)`:** replace the location with `loc2` (no history entry) and load it with the same `force`.
  - **`Page(data)`:**
    1. Set `page_data`.
    2. Clear `navigating_to`.
    3. Apply the scroll rule (D1-R13).
    4. `at = current location` (including `view` and `ask`); `again = ready && loaded_at == Some(at)`; `loaded_at = at`; if `!again`, `pending = true`.
  - **`Diff(payload)`:**
    - `diff = again ? same(payload) : ShownDiff { payload, mode: data.mode }`; `ready = true`, `pending = false`.
    - `threads_version += 1`, `threads.configure(..)` (D1-R87), then `threads.resume()` when `asking`.
    - Resolve every `reload_waiters` entry.
  - **`Fresh(next)`:** `diff = same(next)` with `timing` kept from the `Diff` it follows; `threads_version += 1` and configure again.
  - A tab switch (D1-R14) updates `loaded_at` to the new location without reloading. A later `invalidate_page` therefore counts as `again`.
- **D1-R62 `same(next)`.** If both the current and the next `selection.range` exist and their `from` and `to` are equal, return `next` with `files` and `mode` taken from the current diff. That way nothing reading the files redoes its work. Otherwise return `next` with `mode` from the current diff.
- **D1-R63 Busy and slow.**
  - `loading = Slow(navigating_to.is_some() || pending)`, with a 250 ms delay.
  - `Slow` semantics:
    - When busy goes true, record `since` and `tx.wake_after(250ms)`.
    - `current` is true once busy has held for at least 250 ms.
    - It resets to false at once when busy goes false.
- **D1-R64 View.**
  - `default_view = mode == pr ? Overview : Files`.
  - `url_view`:
    - `guide`, `map` and `files` are taken as they are
    - `explainer` (out of the port, still in old stored hrefs) gives `Files`
    - `overview` is taken only in pr mode
    - anything else gives `default_view`
  - `view = pending ? held : url_view`.
- **D1-R65 Tabs (view tabs).**
  - `[Overview "Overview" if pr]`
  - `+ Files "Diff"`
  - `+ (if range) [Guide "Guide", Map "Map"]`

  There is no "Visual explainer" tab.

  The control renders only when there are more than one. The Guide tab shows a 6 px `accent` dot (title `A guide exists for this range`) when `diff.guide` is set. The control's value is `url_view`, not `view`.
- **D1-R66 `switch_view(to, then?)`.**
  1. `scrolled[view] = scroll_y`.
  2. `after_switch = (to, then or restore scroll to scrolled[to] or 0)`.
  3. `navigate({view: to == default_view ? None : to}, reset=false, no_scroll=true)`.
  4. Each frame: if `after_switch` is set, `view == to` and `!pending`, take it and run `then` after the next commit (use `tx.settle()` or a one-frame `wake_after`).
- **D1-R67 Jumps.**
  - `jump_to_hunk(id)`: find the hunk with `find_hunk(files, id)`. If found, `switch_view(Files, reveal(span(id, 0, hunk.lines.len()-1)))`.
  - `jump(thread)`:
    - In Files: `jump_to_thread(thread, files)`.
    - Otherwise: `switch_view(Files, jump_to_thread)`.
  - `show_in_diff(anchor)`:
    - In Files or Guide: `reveal_anchor(anchor)`.
    - Otherwise: `switch_view(Files, reveal_anchor)`.

**Worktree, PR and agent context**

- **D1-R68 Shared live data.**
  - `main = data.main ?? data.repo`.
  - `prs`, from one `get_pull_requests(main)` query shared with the strip:
    - `Undefined` until it answers
    - `Null` on error, or with no gh, sign-in or GitHub remote
    - otherwise the list

    `keep_fresh` (D7) refreshes it through its `also` callback.
  - `trees` = `follow_worktrees({repo: main, fetch: false}).worktrees`. There is one subscription per `(main, fetch)` in `AppState`, shared by the strip and the page. The agents page uses `fetch: true`.
  - `keep_fresh(poll = mode == pr, also = refresh prs)` is active while the Main route is shown.
- **D1-R69 Place.**
  - `mode != pr` → `Tree { path: data.repo }`.
  - `inputs.pr` matches `^[1-9]\d*$` → `Pr { number, root: data.repo }`.
  - Otherwise → `Prs`.
- **D1-R70 `own_pr`.**
  - `tree = trees.find(path == data.repo)`.
  - Returns `linked_pr(tree, prs).number`, or `place.number` when `place` is Pr and `data.repo != main`, or None.
  - `read_only = place is Pr && own_pr != Some(place.number)`.
- **D1-R71 Agent panel session.**
  - `tree` = `trees.find(path == data.repo)`, unless `place` is Prs or `read_only` is set.
  - `speaking = loudest(tree.sessions)`.
  - `last_sessions` comes from the pref `agents-last-session` (JSON `{path: id}`).
  - `follow(id)` re-reads the pref, sets `[data.repo] = id` and writes it.
  - `open_sessions` = the tree's sessions with `open`.
  - `followed` is the first of:
    1. the open session with `id == last_sessions[data.repo]`
    2. `speaking`
    3. `open_sessions[0]`
    4. None
  - `in_session` starts true. Whenever `threads.open` becomes true, set `in_session = false`.
  - `docking = in_session ? followed : None`.
  - Every frame, `threads.into = docking.map(|d| "session:{d.id}")`.
- **D1-R72 PR moves to its worktree.** When `place` is Pr and `data.repo == main`, and `worktree_of_pr(number)` gives a tree whose path differs from main, `navigate(url({repo: tree.path}), replace)`.
  - `pr_url(n)` = `url({repo: worktree_of_pr(n).path ?? main, pr: n, view: None}, reset=true)`.
  - `worktree_name(n)` = `worktree_of_pr(n).branch`.
- **D1-R73 Check out.**
  1. `at = href`, `checking_out = n`, `checkout_failure = None`.
  2. `path = checkout_pr({repo: main, number})`, then `checked_out(main, n, path)`. If the href is still `at`, navigate to `url({repo: path})`.
  3. On error, `checkout_failure = (at, error text)`.
  4. Always clear `checking_out` at the end.
  - The failure shows only while `href == at`.
- **D1-R74 PR picker choices.**
  - If `pr` is shown and is not in `prs`, prepend a summary built from it, with `updated_at: ""`, `review_decision: None`, `mine: false`, `requested: false`, `reviewed: None`.
  - Otherwise use `prs ?? []`.
  - `seen_prs`: every frame where `list = diff.prs ?? prs` is `Some` and `!pending`, set `seen_prs = (data.repo, list)`.
  - Hover preloading of links is dropped. In-app navigation is already cache-warm.

**Commit lane**

- **D1-R75 Sequence.**
  - `sequence = lane.earlier.reversed() ++ lane.commits`, oldest first.
  - `at` = the index of the shown commit in `sequence` by `same_sha`, or -1.
  - `position`: `own = at - earlier.len()`. If `own >= 0`, `{index: own+1, total: commits.len()}`, else None.
- **D1-R76 Older and newer.**
  - `older`:
    - `at > 0` → `sequence[at-1].sha`
    - otherwise `commit.parents[0]`, which also applies at `at == 0`
  - `newer`:
    - no commit → None
    - `at >= 0` → `sequence[at+1].sha` or None
    - otherwise the first commit whose `parents[0]` same-shas `commit.sha`, searched in `sequence` when there is a lane, else in `data.commits`

    A commit past the lane's listed commits only leads back onto that lane, never onto whichever other branch last committed on top of it.
  - `commit_params(sha)` = `{commit: sha, on: lane.name ?? inputs.on (non-empty) ?? None}`.
- **D1-R77 Neighbour prefetch.** In commit mode, whenever `newer` or `older` changes, spawn `load_page(DiffRequest::from_location(url(commit_params(x)), prefs, false))` for each of them, drain it and drop the events (contracts open question 7). This warms `remember` and the diff LRU so that `[` and `]` are instant.
- **D1-R78 Span.** For a branch with both `first` and `last` set: `{first: index of first + 1, last: index of last + 1, total}`.
- **D1-R79 Sidebar commits.**
  - With `branch_sel`: `{name, commits, first, last, whole: true}`.
  - With a lane and a commit: `sha` = the lane commit that same-shas the commit, or None. Then `{lane.name, lane.commits, first: sha, last: sha, whole: lane.base.is_some()}`.
  - Otherwise None.
- **D1-R80 `pick_commits(first, last)`.**
  - Either missing → `navigate({branch: name, view: None}, reset)`.
  - Equal → `navigate({commit: first, on: name, view: None}, reset)`.
  - Not `whole` → sort the two by index in the sidebar commits, `[a, b]`, then `navigate({from: "{a}^", to: b, view: None}, reset)`.
  - Otherwise → `navigate({branch: name, commits: "{first}..{last}", view: None}, reset)`.

**Mode switch and guide**

- **D1-R81 Tab and branch suggestion.**
  - `tab = mode == commit ? Branch : mode`.
  - `suggested_branch()`, first that applies:
    1. `data.branch`, if set, not `HEAD` and not `default_base`
    2. the first local branch whose name is not `default_base`
    3. `data.branch`
    4. `"HEAD"`
- **D1-R82 `set_mode(m)`.** Does nothing if `m == tab`. Otherwise:
  - `agents` → `Route::Agents{repo: main, cwd: data.repo}`.
  - `branch` → `{branch: suggested, view: None}`, reset.
  - `pr` with `own_pr` set → `{pr: own_pr, view: None}`, reset.
  - `range` → `{from: range.from ?? "HEAD~1", to: range.to ?? "HEAD", view: None}`, reset.
  - Otherwise → `{view: None}`, reset.
- **D1-R83 `set_changes(m)`.** `prefs["changes"] = m`, then `navigate({changes: m}, false, no_scroll)`. The value is always written explicitly in the URL.
- **D1-R84 `open_guide(start, stop)`.**
  - If `range` is shown and both ends same-sha: `navigate(url({view: guide}))` with a forced reload, the old `invalidateAll`. It uses `force=false` and goes through D1-R61's `again` rule.
  - Otherwise: `navigate({from: start, to: stop, view: guide}, reset)`.
- **D1-R85 Guide dialog.**
  - `dialog` is `Pick`, `OnScreen` or None.
  - `guide_here()` sets `dialog = range ? OnScreen : Pick`.
  - `guiding_here = range && guide_job.covers(data.repo, range.from, range.to)`.
  - `dialog_initial`:
    - `on_branch = branch_sel ?? (lane if lane.base)`
    - `sha` = the lane commit matching the shown commit
    - `tab: on_branch || !range ? branch : range`
    - `branch: on_branch.name ?? suggested`
    - `first: branch_sel.first ?? sha`
    - `last: branch_sel.last ?? sha`
    - `start: range.from ?? "HEAD~1"`
    - `stop: range.to ?? "HEAD"`
- **D1-R86 Resume a running guide.**
  - When `view == Guide`, `!diff.guide`, `range` is set and `!guide_job.running`:
    1. `key = "{repo}\0{from}..{to}"`. If it equals `asked_running`, stop.
    2. Set `asked_running = key` and call `get_range({repo, start: from, stop: to})`.
    3. If the result has `running` and `!guide_job.running`, call `guide_job.follow({repo, start, stop}, commits.len(), open_if_still(open_guide))`.
  - Errors are ignored.

**Ask**

- **D1-R87 Threads config** (D5 `ThreadsConfig`; D1 calls `threads.configure(cfg)` after every change to `page_data` or `diff`):
  - `repo`: `data.repo`
  - `from`: `range.from ?? selection.from ?? ""`
  - `to`: `range.to ?? ""`
  - `scope`: `diff.scope ?? "worktree"`
  - `threads`: `Arc<Vec<Thread>>` of `diff.threads`
  - `threads_version`: `PageState.threads_version`, bumped by 1 on each `Diff` and `Fresh` event (D1-R61, `again` reloads included), since each payload carries freshly loaded threads. A tab switch or an `ask` change does not bump it. D5 replaces its saved list only when this changes (D5-R60).
  - `files`: `Arc<Vec<DiffFile>>` of `diff.files`
  - `pr`: `pr.number`
  - `branch`: `branch.first ? None : branch.name`
  - `pr_id`: `pr.id`
  - `pending`: `pr.pending_review_id.is_some()`
  - `avatar`: `pr.viewer_avatar`

  `asking = scope && selection ? Some(threads) : None`.
  - `docked = asking.panel && !asking.expanded`.
  - `panel_width` starts from `stored_size("ask-panel-width")`.
  - `dock = docked ? panel_width ?? 440 : 0`.
  - After each diff payload is applied, if `asking` is set (scope and selection both present), call `threads.resume()` (D5-R61).
  - The stale-draft rule (a draft whose hunk left the files) is D5's now (D5-R70), run inside `configure`.
  - At load time D1 calls D5's `adopt_threads` (D1-R36 step 3) and `prepare_threads(load_threads(..), files)` (D1-R36 step 4).
- **D1-R88 Split beside the panel.**
  - `SPLIT_BESIDE_PANEL = 1200`. It is a knob for small screens.
  - `shown_layout = layout == split && dock > 0 && !split_anyway && window_w - dock < 1200 ? unified : layout`.
  - When `dock == 0`, `split_anyway = false`.
  - The toolbar's layout setter does `layout = next; split_anyway = next == split`.
- **D1-R89 Mentions.** D1 sets D5's `Mentionable` getter (the old `setMentions` context) to `{files: files.new_path, people: pr ? people_on(pr) : []}`.

**Keyboard (page level)**

- **D1-R90 `[` and `]`.**
  - These keys apply only in commit mode, with no ⌘, Ctrl or Alt, and when `!typing`.
  - `[` with `older` → `navigate(commit_params(older))`.
  - `]` with `newer` → the same for `newer`.
  - Match on the logical character, so this works across keyboard layouts.
  - The other shortcuts on this page belong to their owners:
    - `s` / Esc: SidebarLayout, D1-R112
    - ⌘1–9: strip, D1-R101
    - `a` `A` `c` `q` Esc: AskLayer, D5
    - `j` `k` Esc: GuideView, D4
    - ⌘F ⌘G: FindBar, D3b
    - ⌘W: D1-R9
  - **Routing order** in the page's `on_key` (first one that consumes wins):
    1. ⌘W / ⌘⇧W (D1-R9), then ⌘1–9 (strip)
    2. `find_key` (D3b: ⌘F, ⌘G, and the FindBar's own keys)
    3. `DiffViewState::offer_key` (D3b-R44: `a` / `A` / `c` / Esc on an open offer). D3b requires it before AskLayer
    4. AskLayer (D5)
    5. GuideView `j` / `k` (D4), when in Guide view
    6. SidebarLayout `s` / Esc
    7. `[` / `]` (this requirement)
- **D1-R91 `typing(s, tx)`** is true when one of these holds:
  - the focused key is a text field (key convention: it ends with `#field`; every domain's text inputs and editors use it)
  - the focused key starts with `ask-dock/` (the docked panel's subtree)
  - `s.modal_depth > 0` (a modal dialog is open; D2 Dialog and every `.modal` increment it)

  This replaces `closest('input, textarea, [contenteditable], dialog, [data-ask-dock]')`.

`requests.ts` callers, which show git's own words on error: `guides.remote`, `ask.remote`, `agents.remote`, `terminals.remote`, `diff.remote`, `pr.remote` and `map.remote`.

### 6.9 Body selection (which body shows in which state)

- **D1-R92.** Derived values:
  - `picking_pr = mode == pr && inputs.pr == ""`.
  - `headed` = `pr` of (`navigating_to ?? current`) parsed as a number. 0, NaN and missing all give None.
  - `loading_list` = `(navigating_to ?? current).pr == Some("")`, combined with `picking_pr ? pending : navigating_to.is_some()`.
  - `keep_pr_list = view == Overview && pr.is_some() && headed.is_some()`.
  - `opening_pr = headed.is_some() && diff.mode == pr && pr.is_none() && (navigating || pending)`.
  - `has_view_nav = ready && !picking_pr && !loading_list && diff.error.is_none()`.
  - `sticky_top = has_view_nav ? 136 : 92`.
- **D1-R93.** The first rule that applies wins:

| # | Condition | Body |
|---|---|---|
| 1 | `loading_list \|\| (picking_pr && !opening_pr && (pending \|\| diff.error.is_none()))` | `PrList { prs, view: &mut pr_view, href: pr_url, worktree: worktree_name }`. `prs` is `seen_prs.prs` when `loading_list` and `seen_prs.repo == data.repo`, else None while loading the list. When not `loading_list`, it is None while `pending`, else `diff.prs`. |
| 2 | `opening_pr` | Padded 16 px: `PrSkeleton { summary: seen_prs (same repo).find(number == headed) }` |
| 3 | `loading.current && (!ready \|\| !keep_pr_list)` | `DiffSkeleton { layout: shown_layout, sticky_top, panel_top: 92, toolbar: has_view_nav ? view_toolbar : None }` |
| 4 | `!ready` | nothing at all, rather than a skeleton that is gone at once |
| 5 | `diff.error` | Error card (§7.6). With no branches it includes RepoList, then saved guides. |
| 6 | `diff.mode == pr && pr.is_none()` | band + `PrList { prs: diff.prs, view: pr_view, .. }` |
| 7 | `view == Map && range` | band + `ChangeMapView { repo, start, stop, files, layout: shown_layout, onjump: jump_to_hunk }` keyed by `[repo, from, to]` |
| 8 | `view == Guide && diff.guide` | `GuideView { guide, files, sticky_top, panel_top: 92, toolbar: view_toolbar, layout: shown_layout, virtualize: true, threads: asking, review: pr.threads, panel: docked ? ask_panel : None, onpanelclose: asking.close, panel_width: &mut, onregenerate: guide_here }`. GuideView is its own D3b virtual host (D4), with sticky line 184 |
| 9 | `view == Guide && guiding_here && (job.running \|\| job.done)` | band + the guide-running block (§7.6) |
| 10 | `view == Guide` | band + no-guide block (§7.6) |
| 11 | `files.is_empty() && sidebar.is_none()` | band + "No changes" (§7.6) + saved guides |
| 12 | otherwise | `SidebarLayout` (§7.5) holding the files view (the D1 virtual host, §6.15) or the PR overview |

The old row for `view == Explainer` is gone; `view` can no longer be Explainer (D1-R64).

"Keyed by" means that when the key changes, the subtree and its component state are dropped. D6 must key its per-view state by `[repo, from, to]`.

Always present once `asking` is set: `AskLayer { threads: asking, files, guide: view == Guide ? diff.guide : None }`. When `dialog` is set: `GuideDialog { repo, initial: dialog_initial, guides: data.guides, branches, commits, can_generate: commits.len() > 0, onopen: open_guide, onscreen: dialog == OnScreen, pr: OnScreen ? pr.number : None, onclose: dialog = None }`.

### 6.10 Strip behaviour (WorktreeStrip)

Props: `main`, `place`, `fetch` (default false).

- **D1-R94 `here`.**
  - `Prs` → `"prs"`.
  - `Tree` → its path.
  - `Pr` → `root` if `root != main`. Otherwise `main` if `worktree_of_pr(n).path == main`, else `"#{n}"`.
- **D1-R95 Tabs and keys.**
  - `saved = read_tabs(main)`.
  - `tabs = saved ?? (trees ? first_tabs(trees, prs) : None)`.
  - `keys = tabs && trees ? tab_keys(tabs, trees, prs) : []`.
  - `label(t) = t.branch ?? "detached {head[..7]}"`.
- **D1-R96 Remember and open.** On every route change while the strip is shown:
  1. Write `href` (pathname + search) into the pref `worktree-tabs-last:{main}` (JSON `{key: href}`) at `[here]`, if it changed.
  2. Then, once per href, and only when `tabs`, `trees` and `prs != Undefined` are all available:
     - If `here` is `#n`, n is not in `tabs.prs` and `preview != n`: save with `preview = n`.
     - Else if `closed` contains `here`: save with `here` removed from `closed`.
     - Else if `saved` is None: save `tabs`. This persists the first-look tabs.
- **D1-R97 `href_of(key)`.**
  - If a last href is stored for `key`: parse it, drop `new`, and drop `session` when the tree at `key` has no open session with that id. Return it.
  - Else:
    - `"prs"` → `/?repo={main}&pr=`
    - `#n` → `/?repo={main}&pr={n}`
    - a tree with any open session → `/agents?repo={main}&cwd={key}`
    - otherwise → `/?repo={key}`
- **D1-R98 Go and close.**
  - `go(key)`: `choosing = false`; if `key != here`, navigate to `href_of(key)`.
  - `closable(key) = keys.contains(key) && key != main`. `"prs"` is never in `keys`.
  - `close(key)`:
    1. If `tabs` is None or the key is not closable, do nothing.
    2. `next = keys[i+1] ?? keys[i-1] ?? "prs"`.
    3. Save: for `#n`, remove n from `prs` and clear `preview` if it is n; for a tree, append the path to `closed`.
    4. If `key == here`, `go(next)`.
  - `keep(n)`, on a double-click of the preview: if `preview == n`, save `prs += n` and `preview = None`.
  - `close_tab()`: false if `here` is not closable, else `close(here)` and true.
- **D1-R99 Drag to reorder.** This is browser-tab style, not drag-and-drop. The main tab is not draggable. A press on the close button doesn't start a drag.
  1. On a left-button press: `group` = the keys other than main of the same kind (`#` or not). Measure each one's rect, `from = group.index(key)` and `own = rects[from]`.
     `room = own.w + (group.len() > 1 ? rects[1].left - rects[0].right : 0)`.
  2. Movement under 4 px is still a click. At 4 px the drag starts: `dragging = key`, and the pointer is captured.
  3. Each move:
     - `dx = clamp(pulled, rects[0].left - own.left, rects.last.right - own.right)`, and the dragged tab is offset by `dx`.
     - `middle = own.left + own.w/2 + dx`.
     - `to` = the number of rects other than `from` whose centre is less than `middle`.
     - Every other tab `i` shifts by `-room` when `from < to && from < i <= to`, by `+room` when `to < from && to <= i < from`, else 0. The shift animates over 150 ms ease-out.
     - The dragged tab is drawn above the others.
  4. On release after a drag: animate the dragged tab over 150 ms ease-out to `to > from ? rects[to].right - own.right : rects[to].left - own.left`.
  5. After 150 ms:
     - `next = move_tab(keys, key, group[to])`. If it differs, `save(reordered(tabs, next))`.
     - Clear every offset with no animation (`tx.instant()`), and set `dragging = None`.
  6. The press's click must not reach the tab button when a drag happened.
- **D1-R100 Wheel.** A vertical wheel with `deltaX == 0` over the tabs scrolls them horizontally by `deltaY`.
- **D1-R101 ⌘1–9.**
  - Needs ⌘ or Ctrl, with no Alt and no Shift. The key must be a digit 1–9 and `keys` must be non-empty.
  - 9 → the last key. 1–8 → `keys[n-1]`, if it exists.
  - Consume the event and `go(key)`.
  - The `typing` guard does **not** apply.
  - Shortcut hint in titles:
    - the last key → `"  ⌘9"`
    - else index < 8 → `"  ⌘{i+1}"`
    - else `""`

    The two leading spaces are intentional.
- **D1-R102 Keep in view.** When `keys.len()` changes, scroll the `here` tab into view (nearest) within the tab scroller.
- **D1-R103 Chooser counts.**
  - `others` = the trees whose path is not in `keys`.
  - `unseen` = the `loudest` session of each, where there is one.
  - `needing` = the unseen sessions with `waiting`.
  - `done` = the unseen sessions with `!waiting && unread`.

### 6.11 Pickers

- **D1-R104 RefPicker data.**
  - Tabs: `only ?? [branches, commits, tags]`, with `tags` removed when there are no tag refs. Labels: Branches, Tags, Commits, PRs.
  - Items for each tab:
    - **prs:** `{value: n, title, detail: "#{n} · {author} · {base} ← {head}{ · draft}", date: updated_at, kind: pr}`
    - **commits:** `commits`, then `more`. Each is `{value: sha, title: subject, detail: "{sha} · {author}", date, kind: commit, refs}`. `more[0]` gets `group: more_label`, and an empty label means no heading.
    - **branches / tags:** the refs that are not tags, or only the tags. Each is `{value: name, title: name, detail: "{sha} · {subject}", date, kind, current}`.
  - Filtering: `q = query.trim().to_lowercase()`. Keep the items where `"{title} {detail} {value}"` lowercased contains `q`. The group heading moves to the first remaining item whose value is a sha in `more`.
- **D1-R105 RefPicker display.**
  - Empty value → `{title: fallback, sha: ""}`.
  - A PR match → `{pr.title, "#{n}"}`.
  - A same-sha match in `commits ++ more` → `{subject, sha}`.
  - Otherwise → `{value, ""}`.
  - `full_label = "{label}: {sha · }{title}"`.
  - `shown_sha` = the first 7 chars when `compact` is set and the sha matches `^[0-9a-f]{8,64}$`.
- **D1-R106 RefPicker interaction.**
  - **Opening:**
    - Set `query = ""` and `active = 0`.
    - The starting tab is a guess: prs if the value is a PR, commits if it is a commit (same-sha), tags if it is a tag, else branches. If the guess is not offered, use the first tab offered.
    - The filter field takes focus.
  - **Keys** (`list_nav`):
    - Enter chooses `items[active]`, or with no items, the trimmed query.
    - Escape is consumed (it doesn't propagate, so it doesn't close a dialog around the picker), closes the picker and refocuses the button.
  - **Choosing:**
    - `choose(v)` closes the picker, then calls `onselect(v)` if `v != value`.
    - Switching tabs keeps the filter field focused and resets `active` to 0.
  - **Closing:**
    - Focus leaving the popover, other than to the trigger, closes it.
    - A click outside closes it.
  - **Inside the popover:**
    - A press on anything that is not a button or input keeps focus in the filter.
    - Moving the pointer over a row sets `active` to that row.
  - **Selected mark:** commit rows use `same_sha(item, value)`; other rows use equality.
- **D1-R107 list_nav(event, nav).**
  - Enter → consume, `on_enter()`.
  - ArrowDown or ArrowUp → consume. If `count == 0`, stop. Otherwise `on_move((active ± 1 + count) % count)`, then after the commit `scroll_into_view` the active row, nearest.
  - Any other key → not consumed.
  - Returns whether it consumed the key.
- **D1-R108 CommitList.**
  - **Filter:**
    - `filter = query.trim().to_lowercase()`.
    - `matching` keeps the original index of every commit where `"{subject} {sha}"` lowercased contains the filter.
    - Numbering and the selected span use the original indices.
  - **Span:**
    - `first_index` and `last_index` come from `first` and `last` by exact sha.
    - `narrowed = first_index >= 0`.
    - A row is selected when `narrowed && first_index <= i <= last_index`.
  - **Click:**
    1. `current = anchor if anchor is first or last, else None`.
    2. `from = current ?? first`.
    3. Shift held and `from` set → `onselect(from, sha)`, and stop.
    4. Otherwise `anchor = sha`.
    5. If `first == last == sha` and `can_show_all`: `anchor = None` and `onselect(None, None)`.
    6. Else `onselect(sha, sha)`.
  - **Show all** sets `anchor = None` and calls `onselect(None, None)`.
  - **Escape in the filter**, with a non-empty query and no IME composition: clear the query and consume the key.
  - **Clear button:** clears the query and refocuses the field.
  - **Auto-reveal:**
    - Whenever `matching` changes, scroll the row for `last || first` into view within the list only, never the page.
    - Top if it is above the list or taller than it, else bottom if it is below.
    - After that, follow list resizes and keep the row visible, but only if it was fully visible (±1 px) after the last scroll.
- **D1-R109 RepoList.**
  - On mount, `refresh()`: `scanning = true`, `problem = ""`, `scan = get_repos()`. On error `problem = text`. `scanning = false` at the end.
  - Rescan is `refresh(force)`, which calls `rescan_repos()`.
  - `short(p)`: if `p` starts with `home + "/"`, it becomes `~` plus the rest.
  - Filter: `q` trimmed and lowercased. Keep the repos where `"{name} {short(path)}"` lowercased contains `q`. Typing resets `active = 0`.
  - Enter:
    - `repos[active]` → pick it.
    - Otherwise, if the trimmed query starts with `/` or `~`: pick it, with `~` expanded to `scan.home` if there is a scan. Without a scan, `~…` is passed through as it is.
  - Choose folder: `picking = true`, `problem = ""`, D1-R31 with `near = current`, then `onpick` on success, `problem = text` on error, and `picking = false`.
- **D1-R110 RepoButton.** The popover holds a RepoList with `current = main`. `pick(path)` closes it, and if `path != main` navigates to the fresh `Location { repo: path }`. A new repo starts from a clean comparison.

### 6.12 Sidebar layout behaviour

Constants:
- `MIN = 200`
- `PANEL_MIN = 360`
- `PANEL_DEFAULT = 440`
- `RAIL = 48`
- `GAP = 8`
- `PROBE = 100`
- `CHROME = {unified: 156, split: 182}`
- `COLUMN = {unified: 960, split: 1920}`

Props and their defaults:

| Prop | Default |
|---|---|
| `sticky_top` | 92 |
| `panel_top` | `sticky_top` |
| `chars` | 100 |
| `size_key` | `"sidebar-width"` |
| `default_width` | 272 |
| `panel_key` | `"ask-panel-width"` |

The other props are `toolbar`, `layout`, `aside`, `rail`, `children`, `aside_class`, `panel`, `panel_width` (bound) and `onpanelclose`.

- **D1-R111 Geometry.** `total` is the layout's width, read back with `cx.layout_size`.
  - `char_px` = the width of 100 `0` characters in mono 12.5 px, divided by 100. Default 7.5. Measure it with `rune::text::measure`.
  - `diff_width = min(char_px * chars * (split ? 2 : 1) + CHROME, COLUMN)`.
  - `diff_min = diff_width + 16`.
  - `crowded = total > 0 && total - diff_min - 360 < 200`.
  - `keep_open = docked && !(panel && crowded)`.
  - `panel_max = max(360, total - diff_min - (aside ? (keep_open ? 200 : 48) : 0))`.
  - `panel_size = min(max(panel_width ?? 440, 360), panel_max)`.
  - `right = panel ? panel_size : 0`.
  - `room = total - right`.
  - `narrow = total > 0 && room - diff_min < 200`.
  - `max = max(200, room - diff_min)`.
  - `width = min(max(stored ?? default_width, 200), max)`.
  - `rail = narrow ? !keep_open : folded`.
  - `expanded = min(max(stored ?? default_width, 200), room - 48)`.
  - `open = rail && opened`.
  - `collapsed = rail && !open`.
  - `left = aside ? (rail ? 48 : width) : 0`.
  - The layout is three columns: `left | flex 1 (min 0) | right`.
  - `stored` is read again from the pref `size_key` whenever `size_key` changes. Dragging sets it until then.
- **D1-R112 Keys.**
  - Only when `rail` is set, with no ⌘, Ctrl or Alt, and `!typing`.
  - `s` toggles `open`.
  - Escape closes it when open.
  - Opening or closing from the keyboard does not animate. Set `instant` for two frames.
- **D1-R113 `set_open(next)`.** Does nothing if `next == open`. Otherwise it hides the tip and sets `opened = next`. When closing with focus inside the panel, focus moves to the rail toggle.
- **D1-R114 `dock(next)`.** This is the "Keep open" or "Fold" button, called with `next = rail`.
  - If `narrow`:
    - `docked = next`. Write the pref `sidebar-docked` as `"true"`, or remove it.
    - If `next`: `folded = false`, remove the pref `sidebar-folded`, and if there is a panel and the layout is crowded, call `onpanelclose()`.
  - Otherwise: `folded = !next`. Write the pref `sidebar-folded` as `"true"`, or remove it.
  - Then, in both cases:
    - `opened = false`.
    - `moving = true` for 220 ms. Meanwhile the sidebar floats (z 18) so its width can ease.
  - `floating = rail || moving`.
- **D1-R115 Click-away and jump.**
  - While open, a pointer press outside the aside closes it. That press is swallowed together with its click. A later press releases the swallow, so a drag never leaves a click swallowed.
  - A click on a jump link (a file or step anchor) inside the aside also closes it.
- **D1-R116 Rail tooltips.**
  - Only while `collapsed`, and not for touch input.
  - Hovering an item with a `tip` shows the tip after 400 ms. It shows at once if a tip is already showing or one hid less than 300 ms ago.
  - Position: `x = 54`, `y` = the item's centre.
  - Leaving or scrolling hides it and records `tip_hidden_at`.
- **D1-R117 FLIP of the middle column.**
  - Triggers: the panel opening or closing, the aside appearing or disappearing, or `rail` changing. Never while an edge is being dragged.
  - Record the left x of the middle column's page column before the change.
  - After it, if the shift is at least 1 px and reduced motion is off, animate a `live_offset` from the shift to 0 over 200 ms with easing `cubic-bezier(0.23, 1, 0.32, 1)`.
  - The columns' widths change at once and are never animated.
- **D1-R118 Page column.** D1 does not implement the `.page-column` maths. It calls D3b's `page_column(avail, left, right, cap) -> (margin_left, width)` (D3b-R23). The return order is margin first. D1's job is to supply the inputs:
  - `avail` = the middle column's width minus its 16 px of side padding (8 + 8).
  - `left` and `right` = SidebarLayout's `left` and `right` column widths (D1-R111).
  - `cap`:
    - `Width::Full` (the View setting) → `Cap::Full`
    - otherwise unified → `Narrow` (960), split → `Wide` (1920), for FileDiff rows, the CommitCard and the overlay header
    - the view toolbar: see D1-R118a
  - **Consistency with `diff_width`:** `CHROME` and `COLUMN` in D1-R111 must match D3b. They do:
    - unified `CHROME` 156 = D3b-R22's 154 (96 gutter + 12 + 32 padding + 14 marker slot) + 2 card border
    - split `CHROME` 182 = 2 × (48 + 12 + 16 + 14) + 2
    - `COLUMN` unified 960 = `Cap::Narrow`, split 1920 = `Cap::Wide`

    A change to either side's numbers must change both. A unit test asserts `diff_width(unified, n, ch) - 2 == n*ch + 154` for small `n`.
- **D1-R118a Toolbar column cap.** In the old source the view toolbar's nav uses plain `page-column`, which is always the 120rem (1920) cap and never `narrow`. (An earlier D3b draft said `Narrow` when unified; D3b-R23 now agrees.) **The source is followed: the toolbar uses `Cap::Wide`, or `Cap::Full` with `Width::Full`.** Flagged to D3b in §12.

### 6.13 Resize handle behaviour

- **D1-R119 Props.**

  | Prop | Default |
  |---|---|
  | `orientation` | `horizontal` (resizes the height of the panel above) |
  | `min` | 72 |
  | `max` | none |
  | `reserve` | 96 |
  | `reverse` | false |
  | `line` | true |
  | `key` | none |

  Bound values: `size: Option<f32>` and `dragging`.
- **D1-R120 Limit.** `limit(px) = round(max(min, min(px, max ?? parent_extent - reserve)))`, where `parent_extent` is the parent's width for vertical handles and its height for horizontal ones.
- **D1-R121 Drag.**
  - Left button only. On press, record `origin` (pointer x for vertical, y for horizontal) and `from` = the panel's current laid-out size (or `size`, or `min`).
  - Each move: `size = limit(from ± moved)`, with the sign inverted when `reverse` is set.
- **D1-R122 Keys.**
  - Step 16 px, or 64 px with Shift.
  - Arrows, with `reverse` swapping less and more:
    - vertical: Left = less, Right = more
    - horizontal: Up = less, Down = more
  - Home → `limit(min)`. End → `limit(∞)`.
  - Enter or Escape → `size = None`.
  - Double-click → `size = None`.
  - Consumed only when one of these keys matched.
- **D1-R123 Persist.**
  - Whenever `size` changes and `!dragging`, and `key` is set, write the pref (a decimal string) or remove it when None. A drag therefore persists once, when it ends, and keyboard changes persist at once.
  - `stored_size(key)` = the pref parsed as a number if it is > 0, else None.

### 6.14 Scroll spy, lazy, chunk, refs

- **D1-R124 `current_index(tops, line, end)`.**
  - `index` = the last `i` with `tops[i] <= line`. NaN never matches.
  - If none matches, `index` = the first non-NaN index, or -1.
  - If `end` is given and `index >= 0`: return `target` when `target > index` and `tops[target] < height`, else `index`.
- **D1-R125 ScrollSpy(ids, line).**
  - `line` defaults to `HEADER + 72 = 164`. The page uses `HEADER + 88 = 180`, and `ids` = the file ids in the Files view, else none. Both are window coordinates.
  - Recompute, at most once per frame, on scroll, resize, a jump, or a content height change:
    - `tops` = each id's top relative to the window (see below).
    - `at_end = scroll_y + viewport_h >= content_h - 2`.
    - `target = ids.index(jumped)`.
    - `current = ids[current_index(tops, line, at_end ? (viewport_h, target) : None)]`.
  - `jumped` is the last file or step id jumped to (the old `location.hash`).
  - **Tops in a virtual list.** In the old DOM every file was in the page, so every top was known. In a `virtual_rows` host, most header rows are not mounted, and reading them as NaN would pick the wrong file (a file whose header scrolled far above would be skipped). So a virtual host feeds `tops` from the row ranges it knows (`FilesHost.file_rows`):
    - a file whose header row index is before the first mounted row → `-∞`
    - a file whose header row index is after the last mounted row → `+∞`
    - otherwise → its header row's window top (`RowIndex::rect` or the list's layout readback)

    `current_index` then needs no change and its golden tests (9.5) still hold. D4's GuideView feeds its sections the same way.
  - In the files page this runs in the same `on_visible_rows` callback as the top-file tracking (D1-R134).
- **D1-R126 `reveal_in_list(el, top)`.** Find the nearest scrolling ancestor list. If the row is above `view.top + top`, scroll by `row.top - view.top - top`. If it is below `view.bottom`, scroll by `row.bottom - view.bottom`. Only that list moves.
- **D1-R127 Lazy thresholds** (from `lazy.ts` and LazyBlock).
  - **Near:** an element counts as near when it is within 1.5 viewport heights above or below the viewport. That is when it renders.
  - **Far:** an element counts as far when it is more than 3 viewport heights away. It then stops rendering and its measured height replaces the estimate.
  - Mount check: an element mounted near the screen is checked at once, in one batch with the others, never a frame late.
  - **Rune:** `lazy.ts` and LazyBlock are not ported. `virtual_rows`, with about 2 viewports each side, covers this. The files page host keeps one list for the whole page (D1-R131), with each row's height estimate from `FileDiff::estimate()` (D3b-R27).
- **D1-R128 `chunk(items, size)`** returns runs of `size`, with the last one shorter. Empty input gives `[]`.
- **D1-R129 `same_sha(a, b)`.** True when `a == b`, or when both are at least 7 chars and one is a prefix of the other.
- **D1-R130 `time_ago(iso, now)`.**
  1. Start with `v = max(0, (now - t)/1000)`.
  2. Walk the units `[(60,s), (60,m), (24,h), (7,d), (4.35,w), (12,mo), (∞,y)]`. At each one, if `v < size`, return `"now"` for `s`, else `"{floor(v)}{unit}"`. Otherwise divide `v` by `size` and move on.
  - CommitCard appends `" ago"`, so it shows `now ago`. Keep it.

### 6.15 Files-page host (the D3b virtual host contract)

This is body row 12 outside Overview: the old `<main>` with a `CommitCard` and one `FileDiff` per file. In Rust the page is the **host** in D3b's sense (D3b-R24, R27, R30, R31, R55 and §12.12). GuideView (D4) is the other host and follows the same rules with a 184 px sticky line.

- **D1-R131 One row list.** The middle column holds one `virtual_rows` list for the whole page. Its rows, in order:
  1. `CommitCard`, when a single commit is shown, keyed `commit-card`.
  2. For each file in `diff.files` order, its `FileDiff::rows(s)`, keyed `"{file_key}/{item}"` (D3b-R27). Between two files, a 16 px `Spacer` keyed `gap/{i}` (the old `gap-4`).
  3. With no files (the sidebar is still shown, so an empty commit is one step on the way), a `NoChanges` row keyed `no-changes`: the "No changes" block (§7.6), padding y 64, centred.
  - The list has padding top 8, x 8, bottom 96.
  - Estimates: `FileDiff::estimate(s, item)` for file rows. `CommitCard` 120, `Spacer` 16, `NoChanges` 160.
  - Each file is a `FileDiff::new(diff.files.clone(), index, diff.files_version, diff_view_state)` with:
    - `layout(shown_layout)`, `virtualize(true)`, `floating(true)`, `sticky(true)` (the default), `in_section(false)`
    - `threads(asking)` when set, `review(pr.threads)` when there is a PR
    - `remember(data.repo)`
    - `source(data.repo, range.to or "")` when there is a selection
    - its anchor is the default `file.id`. Jumps, the rail and the scroll spy rely on it.
  - The rows are computed in `FilesHost` and reused while `(files_version, layout, diff_view_state version)` is unchanged, using `memo`. The version bumps on a file opening or folding, whole-file loads and threads changes. The host concatenates each file's `FileDiff::rows` itself (no `page_rows` helper) and adds the CommitCard, Spacer and NoChanges rows around them.
  - Busy files (an open review card, an offer, a drag) are never put away (D3b-R27). Rune has no row pinning (answer 21), so their state lives in app state keyed by row id and `scroll_into_view` re-mounts a row on demand.
- **D1-R132 Two-axis viewport.**
  - The list sits in a `scroll_xy()` viewport keyed `files-viewport`, below the 44 px toolbar band, growing to fill the middle column (min height 0).
  - The list gets `.min_w(content_width)`. `content_width` = the largest `FileDiff::content_width(ch)` over all files (D3b-R24): in unified the widest hunk or gap run, in split the column width, so nothing scrolls sideways. `ch` is SidebarLayout's measured `char_px` (D1-R111). It is computed once per `(files_version, layout)`, never from the mounted rows, so the scroll width never jumps.
  - Rows that are not code (`CommitCard`, `Spacer`, `NoChanges`) are pinned with `sticky_left(0)` and given the column's width. FileDiff pins its own chrome (D3b-R24).
  - The scroll offset is tracked into `FilesHost.viewport` (`on_scroll_offset` → `Live`, §10.2 item 4). `switch_view` (D1-R66) saves and restores the vertical offset of this viewport and keeps the horizontal one.
- **D1-R133 Column geometry.** `(margin_left, width) = page_column(avail, left, right, cap)` (D1-R118), where `avail` is the viewport's visible width minus 16. The host hands it to FileDiff through its `DiffHost` implementation, and uses it itself for the pinned rows and the overlay. It is recomputed whenever the viewport's width, `left`, `right`, the layout or the width pref change.
- **D1-R134 Visible rows.** The list has `.on_visible_rows(|s, range| ..)`. All positions are converted to viewport coordinates: `y_vp = y_window - viewport_top`, with `viewport_top = sticky_top = 136` on this body. The callback does two things and returns `true` only when either result changed, so plain scrolling never re-runs the view.
  1. **Top file** (D3b-R30 step 1): the file owning the first row whose bottom is below that file's sticky line. The sticky line is `file.sticky_inset() - viewport_top`, which is 16 here, because the files page uses `floating` (152).
  2. **Scroll spy** (D1-R125): `reading.current`, with line `180 - viewport_top = 44` and tops fed from `file_rows`.
- **D1-R135 Overlay sticky header** (D3b-R30 steps 2–4).
  - When the top file has `sticky` set, its header row is above its sticky line, and it is open with rows still below that line, the host draws `file_diff.header(s, cx, overlay: true)`. It is keyed `sticky`, positioned `.absolute(margin_left, sticky_y)` with `sticky_y = sticky_inset - viewport_top` (16), and given the column width.
  - It is a sibling layer over the viewport, not inside the scrolled content, so it never moves sideways. Its z is above the rows (z 10) and below the toolbar's 16 px fade (z 15).
  - D3b's header builder draws the floating style's 16 px `canvas` band above it.
  - It swaps to the next file when that file's header row reaches the line, and disappears when the top file has no rows below the line. There is no push-out motion.
- **D1-R136 Jumping to a file.** This covers a FileList `on_pick(id)`, a rail link, and D3b's `href`/`scroll_to_path`.
  - Scroll the viewport so that the file's first row top lands at 172 px from the window top (D3b-R31 `floating`), which is viewport y 36.
  - Set `jumped = id`. The horizontal offset is kept.
  - Line-level jumps (find, reveal, threads) go through D3b's `RowIndex::scroll_to`, which applies the 194 / 40 px margins of D3b-R33.
- **D1-R137 Row index and find.**
  - `FilesHost` implements D3b's `DiffHost`. D5 (the cursor, `reveal`, `reveal_anchor`) and D7 (`jump_to_thread`) reach rows through `diff_view_state.index(&files_host)`.
  - The host bumps `find.sources_version` whenever its list of FileDiffs changes: new files, a layout switch, a view switch (D3b-R55). Its find sources are each file's `find_source()` in page order.

---

## 7. UI

All sizes are in px. The rem base is 16. Tokens are the D2 names. Text sizes are given exactly. `mono` is the mono stack; anything else uses the sans stack.

### 7.1 Layout tree (Main route)

**Every window's root (I11, D2 N8):** the view starts with `begin_frame(&s.theme, cx)`. The root's `on_key` and pointer-down go to D2's `PopoverStack` first (Escape closes the top popover; a press outside closes the stack). While a popover anchored in the title bar is open, the title bar is not a `window_drag` region. The page's vertical scrollbar reserves a 12 px gutter (D2 `page_scrollbar`).

```
root col  w_full h_full fill(canvas)  [full-width flag → page_column cap = avail]
├─ header (fixed, z 20, fill canvas)
│  ├─ WorktreeStrip                                 48
│  └─ mode bar row                                  44   px 12 gap 6 (≥1351 wide: px 16 gap 8), items_center
│     ├─ [if branches.len()>0] SegmentedControl modes(own_pr)   (if !read_only && place != Prs) label "Agents and comparisons"
│     ├─ [if branches.len()>0] mode pickers row  grow, min_w 0, gap 6   (§7.3)
│     └─ right cluster  ml_auto gap 8: [speaking link] [file count] [Guides button] AgentPicker
├─ body (§6.9), the scroll viewport for everything below the header
│  └─ e.g. SidebarLayout { aside: file_sidebar | pr_sidebar, rail: file_rail, toolbar: view_toolbar, panel: ask_panel, children: main }
├─ AskLayer overlay (D5)
├─ [if PR shown] review_card(s) (D7 §7.16: one app-level popover, absolute at the root)
└─ GuideDialog modal (D4)
```

Rune mapping of the sticky model:
- The header stays outside the scroll viewport.
- SidebarLayout's side columns are full-height fixed columns.
- Only the middle column scrolls.
- `panel_top` becomes 0 within the body. `sticky_top - panel_top` (44) is the toolbar band at the top of the middle column, **outside** its scroll viewport, so the two-axis viewport never moves it. The 16 px fade is overlaid on the viewport's top edge (z 15).
- In the files view the middle column's viewport is the `scroll_xy` one from D1-R132. Sticky offsets in window coordinates (136 / 152 / 184, and the 180 scroll-spy line) are converted to viewport coordinates by subtracting `sticky_top` (D1-R134).
- The `band()` used by full-width bodies is a 44 px row, `sticky_top(0)`, z 19. It holds `view_toolbar`, followed by a 16 px gradient `canvas → transparent` overlaid below it, not taking layout space.

### 7.2 Window title bar (WorktreeStrip)

```
row h48 items_center gap 4 px 12 (≥1351: px 16) border_b(1, line) shadow(strip)  [macOS: pad_left 92 for traffic lights; window_drag on the row and spacer]
├─ Logo (D2)
├─ RepoButton
├─ divider  w1 h20 mx 6 fill(line)
├─ "Pull requests" pill (on when here=="prs") + count (faint, tabular) if prs.len()>0
├─ divider
├─ tabs scroller  row gap 2 min_w 0 scroll_x, no scrollbar
│  └─ per key: pr tab | main tab | worktree tab
├─ chooser Popover trigger
├─ spacer  grow min_w 40  (drag room)
└─ ThemeToggle (D2)
```

**Pill** (used for tabs and the PR button):
- 32 px tall, full radius, 1 px border, padding x 12, gap 6, text 12.5, no wrap.
- Tabs: `min_w 80`, shrink, not selectable. The PR button does not shrink.
- On: `border line`, `fill surface`, `fg`, `shadow raised`.
- Off: border transparent, `muted`. Hover: `fill subtle`, `fg`.

**Tab contents:**

- **PR tab (`#n`):**
  - Dashed border; when off, the border is `faint` at 60%. A preview is italic.
  - Content: `#n` (mono 11.5 faint), then the title (max 160, truncated), then the closer.
  - Help: `"#{n} {title}, not checked out"`. A preview adds `". Double-click to keep the tab"`. Then the shortcut hint.
- **Main tab:**
  - Content: the status, then the name (mono 12, truncated).
  - No closer and no drag.
  - Help: `"{path}, the main checkout{hint}"`.
- **Worktree tab:**
  - Content: the status, then the name (mono 12, max 176, truncated), then `#n` of the linked PR (mono 11 faint), then `+a −r` (mono 10.5 faint, tabular) when either is non-zero, then the closer.
  - Medium weight in `fg` when it is not `here` and its loudest session is unread or waiting.
  - Help: `"{path}{hint}"`.

**Status glyph:**
- `check` → a 12 px check icon in the signal's colour token.
- Otherwise → a 6 px round dot filled with the signal's colour (`bg-accent animate-pulse` pulses opacity).
- Plus an accessibility label `"{title}:"`.

**Closer:**
- A 20 px circle with margin-right −6 and a 10 px × icon, coloured `faint`. Hover: `fill subtle`, `fg`.
- Visible on the `here` tab. On other tabs it appears only while the tab is hovered or the closer has keyboard focus (`group_opacity(0, 1)`).
- Label `"Close the tab of {name}"`, help `"Close the tab, the worktree stays  ⌘W"`.

**Chooser trigger:**
- 32 px tall, full radius, padding x 8, `muted`. Hover: `fill subtle`, `fg`; it stays in that state while open.
- Content: a 14 px chevron, and a badge when `needing || done`.
- Badge: 16 px tall, min width 16, full radius, padding x 4, text 10 medium in `surface` colour, filled `mod` when `needing`, else `muted`.
- Badge help: `"{needing} without a tab need you"`, or `"{done} without a tab done, not looked at yet"`.
- Trigger help: `"All worktrees"`. Label: `"All worktrees"` plus `", {needing} without a tab need you"` when `needing` is set.

**Chooser popover:**
- 416 wide, radius 2xl, border `line`, `fill surface`, padding 4, `shadow float`.
- Two sections:
  - `Open`: `keys` mapped to trees.
  - `Not in a tab`: `ordered(others, tabs.order)`.
- Section headings: 10.5 medium, uppercase, tracking wide, `faint`, padding 12/8/4.
- Rows: full width, padding x 12, y 6, radius xl, text 12.5. Hover: `fill subtle`; the `here` row also has `fill subtle`. Help: the path.
- Row content:
  - a 12 px status cell
  - a column: `label` (mono 12, truncated) and `#n` (mono 11 faint), with a subtitle line (11 `muted`, truncated): `"{session title} · {signal title lowercased}"`, or the linked PR's title
  - on the right, mono 11 `muted`: `↑{ahead}`, `↓{behind}` and `+a −r`, each only when non-zero
- Footer: margin-top 4, border-top `line`, padding 4 (top 8), gap 4. It holds two 28 px pill links, padding x 12, text 12 `muted`, with hover `fill subtle` and `fg`:
  - `New worktree` → `Agents{repo: main, new: true}`
  - `Pull requests` → `go("prs")`

**Drag visuals** follow D1-R99. The dragged tab is raised (`.raise()`). The other tabs' offsets are `Live<f32>` driven with a 150 ms ease-out.

### 7.3 Mode bar

**Branch mode:**
- `RefPicker` (compact) with:
  - label `branch`, the branch as value, fallback `""`
  - `only: [branches]`, placeholder `Filter branches`
  - `onselect`: `navigate({branch, commits: None})`
- Then, when there is a branch selection, an info span: 32 px tall, padding x 4, gap 6, text 11.5 `muted`. Its contents are `from` (faint), the base (mono `fg`, truncated) and the merge base's first 7 chars (mono `accent`). A merged branch adds a badge: radius sm, border `line`, padding x 4, text 10 medium `muted`, reading `merged`.
  - Help when merged: `"Merged into {base}, shown against where it split off before the merge"`.
  - Help otherwise: `"Where {name} split off {base}, found from the history"`.
- Then, when a span is set, a `Button tint sm`:
  - label `commit {first}` when `first == last`, else `commits {first}–{last}` (with an en dash), followed by ` of {total}` and a 12 px ×
  - help `Show the whole branch`
  - action: `navigate({commits: None})`

**Commit mode:**
1. `RefPicker` with:
   - label `branch`, value `lane.name` or `""`, fallback `on no branch`
   - `only: [branches]`, placeholder `Filter branches`
   - `onselect`: `navigate({branch, view: None}, reset)`
2. The older button: `Button lg icon` with a 14 px chevron, label `Older commit`, disabled when there is no older commit. Help:
   - `Older commit  [` when there is an older commit
   - else `This is the first commit` when a commit is shown
   - else `Pick a commit first`
3. `RefPicker` with:
   - label `commit`, value `inputs.commit`
   - `commits`: the lane's commits newest first, or `data.commits` without a lane
   - `more`: `lane.earlier`; `more_label`: `Earlier on {lane.base}` when the lane has a base, else `""`
   - `only`: `[commits]` with a lane, else `[commits, branches, tags]`
   - placeholder: `Filter commits on {lane.name}` with a lane, else `Filter commits, or pick a branch or tag`
   - `onselect`: `navigate(commit_params(sha))`
4. The newer button, built like the older one. Help:
   - `Newer commit  ]` when there is a newer commit
   - else, when a commit is shown: `The newest commit on {lane.name}` with a lane, or `No newer commit on any branch` without one
   - else `Pick a commit first`
5. When there is a lane and `at >= 0`, a label: `commit {i} of {n}` when there is a position, else `before {lane.name}, on {lane.base}`.
   - With a lane base, it is a `Button tint sm`, tabular, with a ×. Help `Show the whole branch`; action `navigate({branch: lane.name, view: None}, reset)`.
   - Without one, it is plain text at 11.5 `muted`, tabular, padding x 4.

**PR mode:**
- When a PR is shown, a `RefPicker` with:
  - label `PR`, `prs = pr_choices`, `only: [prs]`
  - placeholder `Filter pull requests, or type a number`
  - `onselect`: `navigate(pr_url(n as number))`. A typed non-number gives `pr=NaN`, and the load reports the error.
- When `read_only` and the place is a PR, a `Button lg`:
  - help `A worktree of its own with gh pr checkout, set up as a new one is`
  - disabled while checking out
  - label `Checking out…` with a 12 px spinner (1.5 px border, transparent top), else `Check out`
- Then, while it applies, the failure text: 11.5 `del`, truncated, an alert role, with the full text as help.

**Range mode:**
- `RefPicker` with label `from`, fallback `HEAD`.
- The swap button: `Button lg icon`, label and help `Swap from and to`. Action: `navigate({from: inputs.to, to: inputs.from || "HEAD"})`.
- `RefPicker` with label `to`, fallback `""`.

**Worktree mode:**
- `RefPicker` with label `vs`, value `inputs.from`, and fallback `HEAD · {branch}`, or `HEAD` when the branch is unset or detached.

**Right cluster:**

- **Speaking link.** Shown when `speaking` is set. Styled as `Button lg`.
  - Action: `Agents{repo: main, cwd: data.repo, session: id}`.
  - Content: a 6 px dot, filled `accent` when the glyph is `check`, else the signal's colour; then the title (max 192, truncated).
  - Help: `"{title}: {signal title}"`.
- **File count.** Shown when there are files. Mono 11 `muted`, tabular, gap 12: `{n} file`, or `{n} files`; then `+{additions}` in `add` and `−{deletions}` in `del` (U+2212).
- **Guides button.**
  - Shape: 32 px tall, full radius, border `faint`, fill `accent` at 8% (14% on hover), padding x 14, text 12 medium in `accent`, `shadow raised` (`pressed` while pressed).
  - Help: `Writing a guide, open to follow or cancel it` while a guide is running, else the job failure, else `Generate or open review guides`.
  - Content:
    1. While running, a 14 px spinner with label `Writing a guide`; otherwise a 14 px sparkle icon.
    2. `Guides`.
    3. A 6 px `del` dot with label `The last guide failed`, when there was a failure and nothing is running.
    4. A count badge when this repo has saved guides: 16 px tall, min width 16, padding x 4, filled `accent`, text 10 in `surface`, tabular. Help `"{n} saved for this repo"`.
  - Action: `dialog = Pick`.
- **AgentPicker** (D4).

### 7.4 View toolbar (`view_toolbar`)

The toolbar is 44 px tall, filled `canvas`, with padding x 8. Inside it sits a row (relative position, full height, centred items) placed by `page_column` with cap `Wide`, or `Full` with `Width::Full` (D1-R118a).

1. **View tabs:** `SegmentedControl` (label `View`), shown when there is more than one tab.
2. **FindBar** (D3b): in Files, or in Guide when a guide exists.
3. **Right block** (margin-left auto):
   - In Overview with a PR: the link `Open on GitHub ↗`, 12 `muted` (hover `fg`), opening `pr.url`.
   - Otherwise, in Files or in Guide when a guide exists, `ChangesToolbar`:
     - `mode = data.change_mode`, `summary = diff.changes`, `onchange = set_changes`
     - `layout` bound with the getter `shown_layout` and the setter D1-R88
     - `width` bound
4. **ReviewNav** (D7), `{threads: pr.threads, files}`: in Files when `pr.threads` is non-empty.
5. **Agent button**: `Button`, margin-left 12, `pressed = threads.panel`.
   - Shown when `asking` is set and the view is Files, Overview, or Guide when a guide exists.
   - Help: `"{Close|Open} the agent panel  q"`.
   - Content:
     - While `threads.running`: a 12 px spinner (1.5 px border, `ink-soft` at 40%, `ink` top, rotating linearly every 0.8 s) and `{n} answering`.
     - Otherwise: `Agent`, plus the list length in `faint` (tabular) when non-zero.
   - Action: `threads.panel ? close() : show()`.

### 7.5 Files view inside SidebarLayout

| Prop | Overview | Otherwise |
|---|---|---|
| `layout` | `unified` | `shown_layout` |
| `aside` | `pr_sidebar` | `file_sidebar` |
| `rail` | none | `file_rail` |
| `size_key` | `pr-sidebar-width` | default (`sidebar-width`) |
| `default_width` | 340 | 272 |

The remaining props are the same in both views:
- `chars = columns_of(files)`
- `sticky_top`
- `panel_top = 92`
- `toolbar = view_toolbar`
- `panel = docked ? ask_panel : None`
- `onpanelclose = asking.close`
- `panel_width` bound

**`file_sidebar`:**
- When `sidebar` is set:
  - A commits panel, a column that never shrinks below its content.
    - Height when `commits_height` is unset: sized to content, max 40% of the sidebar.
    - Height when set: `commits_height`, max `100% - 96`.
    - It holds a `CommitList` with `fill`, the sidebar's commits, first, last and name, `can_show_all = whole` and `onselect = pick_commits`.
  - A `ResizeHandle` with key `sidebar-commits-height`, label `Resize the commit and file lists`, and horizontal orientation.
- Then a column (grow, min height 0) with `FileList { files, current: reading.current }`.

**`file_rail`:** one link per file, in a column with gap 6.
- Each is a circle with padding 4 holding a `StatusBadge`. Hover: `fill subtle`.
- The current file also gets `fill subtle` and a 1 px `muted` ring, and the current-location role.
- Label and tip: `display_path(file)`.
- Action: scroll to `file.id`, set `jumped`, and close the open rail (D1-R115).

**`pr_sidebar`:** `PrList { compact, prs, current: headed ?? pr.number, view: &mut side_view, href: pr_url, worktree: worktree_name }`.

**Children (middle column):**
- In Overview with a PR: a plain vertical scroll column (gap 16, padding top 8, x 8, bottom 96) with `PrSkeleton` while `loading.current`, else `PrOverview { pr, onjump: jump, reply: threads.replying, files }`.
- Otherwise: the files-page host (§6.15).

```
middle column  col grow min_w 0
├─ toolbar band  h44 (view_toolbar)                              outside the viewport
└─ files-viewport  scroll_xy grow min_h 0                        D1-R132
   ├─ rows list  virtual_rows, min_w(content_width), pt 8 px 8 pb 96
   │  ├─ commit-card      (sticky_left 0, column width)
   │  ├─ {file}/{item}…   FileDiff::build_row     ┐ per file
   │  ├─ gap/{i}  16      (sticky_left 0)         ┘
   │  └─ no-changes       (when there are no files)
   ├─ overlay "sticky"  absolute(margin_left, 16), column width, z 10   D1-R135
   └─ fade  16 px canvas→transparent at the top, z 15
```

**`ask_panel`** (only when `asking` is set):

- **With `docking`**, an aside column with keys under `ask-dock/`, labelled `Agent`.
  - Escape inside it: if a text field has focus, blur it; otherwise `threads.close()`. Either way the key is consumed.
  - `ChatHeader`:
    - `title`: the session title
    - `detail`: the tree's branch and the signal title, joined with `" · "` and skipping empties
    - `onback`: set `in_session = false`, then `threads.back()`
    - `expand`: titled `Open it on the Agents page`, linking to `Agents{repo: main, cwd: data.repo, session}`
    - `onclose`: `threads.close()`
  - `SessionView`, keyed by the session id:
    - `docked: true`, `repo: main`, `id`
    - `branch`: the tree's branch, or `data.repo`
    - `review: ""`
    - `attach(text)`: `with_picked(files, threads.attached["session:{id}"] or [], text)`, then remove that key from `attached`
    - `onfork: follow`, `onjump: show_in_diff`
    - `attached` slot: `AddedLines { threads, id: "session:{id}", onjump: show_in_diff }`
- **Otherwise**, `AskLens`:
  - `threads`, `files`, `guide`: `diff.guide` in Guide view, else none
  - `docked: true`
  - `sessions`: the open sessions, each mapped to `{id, title, status: signal title, dot: check → "bg-accent" else signal class}`
  - `onsession(id)`: `follow(id)`, then `in_session = true`
  - `onshow: show_in_diff`

### 7.6 Body strings

**Error card.** Padding x 16, y 96, centred, max width 448.
- The card: radius 2xl, border `line`, `fill surface`, padding 20.
- Contents:
  - A 6 px `del` dot and `Couldn't read a diff` (13 medium).
  - The error text (mono 12 `muted`, wraps anywhere, margin-top 6).
  - With no branches, `Pick one of the repositories on this machine:` (12 `faint`, margin-top 12).
- With no branches, a second card follows (margin-top 12, same shape, no padding, clipped): `RepoList { current: data.repo, height: 384, onpick: navigate fresh Location{repo} }`.
- Then the saved guides.

**Saved guides.** Shown when `data.guides` is non-empty, which covers every repo.
- A card: margin-top 24, max width 448, radius 2xl, border `line`, `fill surface`, padding 8, left-aligned.
- Heading `Saved guides`: 10.5 medium, uppercase, tracking wide, `faint`, padding 8/4/6.
- `SavedGuides { guides, repo }` (D4).

**No changes.** `No changes` (13 medium). Then, at 12 `muted` with margin-top 4, the first that applies:
- with a branch: `{name}` (mono) ` has no changes since ` `{base}` (mono) `.`
- with a commit: `{sha}` (mono) ` changes no files.`
- in worktree mode: `Nothing uncommitted.`
- otherwise: `The two revisions are identical.`

The full-page variant has padding x 16, y 96, centred text.

**Guide running:**
- A centred column, 576 wide (`max_w` full), padding x 16, y 48, gap 16.
- It holds `GuideRunning` (D4), then a row (justify between, gap 8):
  - `It keeps going while you look elsewhere.` (11.5 `faint`)
  - `Button danger lg` medium, `Cancel`, which calls `guide_job.cancel()`

**No guide:**
- With a PR:
  - `No guide for this pull request yet`
  - `Your selected agent can split its changes into sections to review in order.`
- Without one:
  - `No guide for this range yet`
  - `Your selected agent can split these changes into sections to review in order. Guides are saved per commit range, a branch keeps its guide through new commits and rebases.`
- Then `Button solid lg` (margin-top 16) `Generate a guide`, which calls `guide_here()`.
- When `guiding_here` and the job failed, the failure on a 6 px `del` dot line (12 `del`, margin-top 12).
- Without a PR, the saved guides follow.

### 7.7 SidebarLayout visuals

**Sidebar column:**
- Full body height.
- Padding 8/0/8/8 when an aside is set.
- z 18 while floating.
- Without an aside, the column is kept as an empty, invisible cell.

**Aside card:**
- Radius 2xl, border `line`, `fill sidebar`, `shadow float`, clipped.
- Its width is `(rail ? (open ? expanded : 48) : width) - 8`.
- While floating it is absolute, inset 8/auto/8/8, and its inner content keeps a fixed width of `expanded - 8`. Opening the rail therefore moves only the edge, and scroll position and state survive.

**Aside header row:**
- 44 tall, border-bottom `line`, `shadow strip`, padding right 8, left 4, justify between. In rail mode the padding bottom is 5.
- In rail mode, the toggle sits absolute at 3/3: a `Button ghost lg icon` with a 16 px sidebar icon.
  - Label `Close the sidebar` or `Open the sidebar`.
  - Tip `Open the sidebar · S`.
  - Expanded state set; `aria-keyshortcuts="s"`.
- When not collapsed, a `Button ghost sm` with a 14 px icon:
  - When not in rail mode: label `Fold`, icon a chevron (`m11 6-2 2 2 2`).
  - In rail mode: label `Keep open`, icon a thick bar (`M4 5v6`, stroke 2.5).
  - Help, in order:
    1. `Keep the sidebar open, closing the question panel` (rail, narrow, panel and crowded)
    2. `Keep the sidebar open, long lines wrap` (rail and narrow)
    3. `Keep the sidebar open` (rail)
    4. `Fold into a rail`

**Aside content:**
- A column (grow, min height 0) with the extra class `aside_class`.
- Hidden, but still laid out, while collapsed.

**Rail content:**
- Shown when collapsed and a rail is given.
- Absolute, from top 44 to the bottom. Items centred, gap 6, scrolling vertically with no scrollbar, padding top 4, bottom 16.

**Rail width animation:**
- Closing: 140 ms `cubic-bezier(0.23, 1, 0.32, 1)`.
- Opening or `moving`: 200 ms.
- Shadow: 150 ms ease.
- `instant`: none.
- Reduced motion: width snaps, shadow only.

**Middle column:**
- When there is a toolbar: a toolbar band (z 17) of height `sticky_top - panel_top`, then a 16 px fade (z 15, margin-bottom −16), then `children`.

**Right panel column:**
- Width `right`.
- Inner box absolute, inset 8/8/8/auto, width `panel_size - 8`.
- When a panel is given:
  - It slides in over 200 ms `quintOut`, as `translateX((1-t)*100% + (1-t)*16)`, and slides out the same way reversed. There is no slide under reduced motion.
  - Its left edge holds a `ResizeHandle`:
    - vertical, `reverse`, no line
    - min 360, max `panel_max`
    - key `panel_key`, label `Resize the question panel`
    - bound to `panel_width`
  - The card: radius 2xl, border `line`, `fill sidebar`, `shadow float`, clipped.

**Sidebar edge handle:**
- Shown when an aside is set and not in rail mode.
- Absolute at x `width - 1`, full height.
- `ResizeHandle` vertical, no line, min 200, max `max`, key `size_key`, label `Resize the sidebar`, bound to `stored`.

**Tip:**
- Fixed at x 54, y = the item's centre, centred vertically, z 19, max width 320, truncated.
- Radius md, border `line`, `fill surface`, padding x 8, y 4, text 11.5 `fg`, `shadow float`.
- Ignores the pointer.

### 7.8 ResizeHandle visuals

- The line is 1 px. It is filled `line` when `line` is set, else transparent.
- The grab area extends 4 px on each side.
- A 3 px indicator is centred on the line, with a colour transition:
  - while dragging: `accent`
  - on hover: `accent` at 50%
  - on keyboard focus: `accent`
- Cursor: col-resize for vertical, row-resize for horizontal.
- Focusable, with the separator role. Value: `size ?? shown ?? min`, plus min and max. Help `Drag to resize, double-click to reset`.

### 7.9 Pickers visuals

**RefPicker trigger:** `Button lg`, left-aligned, pressed while open. Help and label are `full_label`, and it declares a listbox popup.
- Width:
  - compact: preferred 176, min 128, max 224, flex 1 1 176; on windows 1350 px wide or less, max 176 and padding x 8
  - otherwise: 224
- Content:
  1. `label` (11 `faint`)
  2. `shown_sha` (mono 11.5 `accent`), when there is one
  3. the title (12 `fg`, grows, truncated; mono when there is no sha)
  4. a 12 px chevron (`faint`)

**RefPicker popover:** 448 wide, radius 2xl, border `line`, `fill surface`, `shadow float`, clipped.
- Header (border-bottom `line`, padding 8, gap 8):
  - the filter input: 28 tall, padding x 6, text 12.5, placeholder `faint`, takes focus on open, no spellcheck or autocomplete, combobox role
  - when there is more than one tab, a `SegmentedControl` (`text sm`, label `Show`, `keep_focus`)
- List: max height 352, scrolls, padding 4, listbox role.
- Group heading: margin-top 4, border-top `line`, padding x 10, top 10, bottom 4, text 10.5 medium, uppercase, tracking wide, `faint`.
- Row: padding x 10, y 6, radius xl, gap 10, top-aligned; the active row has `fill subtle`.
- Row content:
  - A 14 px icon (`faint`, margin-top 2): commit, PR, tag or branch. Remote branches use the branch icon.
  - The title: 12.5, truncated. Mono for branches, remotes and tags. Remotes are `muted`.
  - For the current branch, a `HEAD` badge: radius sm, fill `accent` at 12%, padding x 4, text 10 medium `accent`.
  - Ref badges: radius sm, border `line`, padding x 4, mono 10 `muted`.
  - The detail: 11 `faint`, truncated.
  - Right side (11 `faint`, tabular, gap 8): `time_ago(date)` and a 14 px `accent` check when selected.
- Empty list: `Press ↵ to use {query}` when there is a query (`↵` in a kbd box: radius sm, border `line`, padding x 4, mono 11; the query in mono `fg`), else `Nothing here`. 12 `muted`, padding y 24, centred.

**CommitList:**
- Outer: padding y 8. With `fill` it is a column that grows (min height 0); otherwise it has a border-bottom `line`.
- Header: padding x 16, top 4, bottom 6, justify between.
  - `Commits · {n}` (10.5 medium, uppercase, tracking wide, `faint`), plus ` on ` and `{name}` (normal case, the name in mono).
  - `Show all` (11 `accent`, underlined on hover) when narrowed and `can_show_all`.
- Search box (padding x 12, top 4, bottom 8):
  - 32 tall, full radius, border `line` (`muted` while focused), fill `canvas`, padding x 10, gap 8, `faint`.
  - Content: a 12 px search icon; the input (12 `fg`, placeholder `Find commit…`, with a hidden label `Find a commit by subject or SHA`); when there is a query, a `Button ghost xs icon` with a 12 px × and label `Clear commit search`.
  - While filtering: `Showing {m} of {n} commits` (10.5 `faint`, status role, padding x 4, top 6).
- List: padding x 8, not text-selectable, so shift-click extends the span. It scrolls; with `fill` it grows (min height 0), otherwise it is capped at 256.
- Row: padding x 8, y 4, radius `2xl - 8`, gap 8, text 12, left-aligned. Help: `"{subject}\n{author} · {sha}"`.
  - Selected row: top-aligned, fill `accent` at 8%, a 2 px `accent` bar at the left inset 4 top and bottom (full radius), the subject clamped to 2 lines with snug leading, then the short sha (mono 10.5 `faint`, margin-top 2).
  - Unselected row: centred, `fill subtle` on hover, and 55% opacity when the list is narrowed.
  - Content: the 1-based index (width 16, right-aligned, 10.5 `faint`, tabular), then the subject (truncated), then `time_ago` (10.5 `faint`, tabular).
- Empty: padding x 8, y 12, 12 `muted`.
  - With a filter: `No commits match “{query}”.` followed by `Try a commit subject or short SHA.` (11 `faint`).
  - Otherwise: `No commits on this branch yet`.
- Footer, when there are more than one commit: `Click to see one commit, shift-click to select a span` (10.5 `faint`, padding x 16, top 6).

**CommitCard:**
- A `page_column` card: radius 2xl, border `line`, `fill surface`, padding x 16, y 14.
- The subject: 14.5 semibold, tight tracking, snug leading.
- The body, when present: 12.5, relaxed leading, wrapped with whitespace kept, `muted`, max width 768, margin-top 8.
- The meta row: margin-top 12, wraps, gaps x 8 and y 4, 11.5 `faint`. It holds:
  - the author (`muted`)
  - ` · `
  - `{time_ago} ago`, with the date in the local format as help
  - ` · `
  - the sha chip: radius sm, `fill subtle`, padding x 4, mono 11 `accent`
  - for a commit with more than one parent: ` · merge commit, compared against its first parent`
  - for a commit with no parents: ` · first commit, compared against an empty tree`

**RepoButton:**
- Trigger: `Button lg`, max width 176, pressed while open, help = the repo path. Content: a 14 px folder icon (`faint`) and the name (12.5 medium `fg`, truncated).
- Popover: 512 wide, radius 2xl, border `line`, `fill surface`, `shadow float`, clipped.

**RepoList:**
- Header: border-bottom `line`, padding 8, gap 8. A 14 px search icon (margin-left 4, `faint`), then the input:
  - placeholder `Filter repositories, or type a path`, label `Repository`
  - 28 tall, text 12.5, takes focus on open
- List: max height = the `height` prop (default 320; the error page uses 384). It scrolls, padding 4, listbox role `Repositories`.
  - While loading (no scan yet and scanning): `Looking for git repositories…` with a 12 px `accent` spinner, 12 `muted`, padding y 32, centred.
- Row: padding x 10, y 6, radius xl, gap 10; the active row has `fill subtle`. Help: the remote, else the path.
  - A 14 px folder icon, `accent` when selected, else `faint`.
  - The name (12.5 medium, truncated).
  - A branch badge: radius sm, border `line`, padding x 4, mono 10 `muted`.
  - The path, `short(path)` (mono 10.5 `faint`, truncated).
  - On the right: `time_ago(active)`, or `no commits` (11 `faint`, tabular).
  - A 14 px `accent` check when selected.
- Empty (12 `muted`, padding y 24, centred), the first that applies:
  - the query starts with `/` or `~`: `Press ↵ to open {query}`
  - there is a query: `No repository matches`
  - otherwise: `No git repositories found`
- Problem: when set, a 6 px `del` dot and the text, 12 `del`, padding x 12, bottom 8.
- Footer: border-top `line`, padding x 12, y 8, gap 8, 11 `faint`. When a scan exists:
  - `{n} found in {roots short, joined ", "}`, plus ` (stopped early)` when truncated. Help: `Scanned {roots}`.
  - The `Rescan` link (`muted`, `accent` on hover; disabled and at 50% while scanning, when it reads `Scanning…`).
- On the right, a `Button ghost xs`: `Choose folder…`, or `Waiting for the dialog…` with a spinner while picking (disabled). Help: `Open your system's folder dialog`.

### 7.10 Focus rules

- A RefPicker or RepoList popover focuses its filter field on open.
- Closing a RefPicker returns focus to its trigger.
- Navigations keep focus where it was (the old `keepFocus`).
- Closing the sidebar rail with focus inside it moves focus to the rail toggle.
- Every `typing()` caller ignores page shortcuts while a field, a modal or the ask dock has focus (D1-R91).

---

## 8. Persistence

The C `Prefs` store is shared by the old cookies and localStorage. Old browser storage is not migrated, because it lives in Chromium's store. All keys are strings.

| Key | Value | Writer |
|---|---|---|
| `changes` | `lines` \| `tokens` | `set_changes` |
| `layout` | `split` \| `unified` | D3b LayoutToggle (read here) |
| `width` | `full` \| `max` | D3b ChangesToolbar (read here) |
| `prs` | a `PrView` | D7 PrList (read here) |
| `worktree-tabs:{main}` | JSON `Tabs` `{order, closed, prs, preview}` | strip |
| `worktree-tabs-last:{main}` | JSON `{tabKey: href}`; the keys are `prs`, a path or `#n`, and an href is `"/?…"` or `"/agents?…"` | strip |
| `agents-last-session` | JSON `{worktreePath: sessionId}` | page, D8 agents page |
| `sidebar-docked` | `"true"` or absent | SidebarLayout |
| `sidebar-folded` | `"true"` or absent | SidebarLayout |
| `sidebar-width` | a number | sidebar resize |
| `pr-sidebar-width` | a number | sidebar resize (Overview) |
| `ask-panel-width` | a number | panel resize |
| `sidebar-commits-height` | a number | commit/file split |

Prefs never fail. A read error behaves as "absent", and a write error is ignored. This is `storage.ts`'s contract. The process-global caches (memo, diffs, scan) are in memory only.

---

## 9. Golden tests

Run every git test with `GIT_CONFIG_GLOBAL=/dev/null` and `GIT_CONFIG_NOSYSTEM=1`, and with `GUIDES_DIR` set to a temporary dir. Use D3a's `fixture`: the branches `main` and `change`, where `change` has one commit `after` on top of `main`'s commit `before`. It has methods `write`, `commit` and `cleanup`.

### 9.1 page load (page.server.test.ts)

`run(root, query)` builds `Location { route: Diff, params: [repo=root, ..query] }`, calls `load_page(DiffRequest::from_location(&loc, &empty_prefs, false))` and collects the events until `Diff`. Its result is `data = Page ∪ Diff` (or the `Redirect`). Tests run under `sloppy_core::init_for_tests()` (C-R2).

| # | Setup / query | Expect |
|---|---|---|
| 1 | each of `{}`, `{branch: change}`, `{commit: change}`, `{from: main, to: change}` | `error == None`; `timing` matches `total;dur=\d` |
| 2 | `{commit: change}` run twice | 2nd run: the sorted `new_path`s are `[NOTES.txt, src/cart.ts, src/format.ts, src/label.ts, src/util.ts]`; `timing` contains `total;dur=` and does **not** match `\bdiff;` |
| 3 | `{commit: change}` | `selection.on == "change"`; `lane.name == "change"`, `lane.base == Some("main")`; lane commits' subjects are `[after]`; `lane.earlier[0].subject == "before"` |
| 4 | `{branch: main, commits: abc}` | first event `Redirect(loc)`, and nothing after it: `loc.commit == git rev-parse --short=12 main`, `loc.on == main`, `loc.repo == root`; no `branch` and no `commits` |
| 5 | `{commit: main}` | `lane == {name: main, base: None, earlier: []}` |
| 6 | `{commit: main, on: change}` | `lane.name == "change"` |
| 7 | `{from: "{first}^", to: first}`, with `first = git rev-list --max-parents=0 main` | `error == None`; the paths include `src/cart.ts` |
| 8 | new repo `{branch: change}` → 1 commit; then write `extra.txt` and commit `another`; run again | `selection.branch.commits.len()` goes 1 → 2 |
| 9 | `git branch team/topic change`; `{branch: team/topic}` → 1 commit; then `git branch -f team/topic main`; run again | the commits' shas are `[git rev-parse --short=7 main]` |
| 10 | `git branch moving change`; `{from: main, to: moving}` includes `src/cart.ts`; then `checkout -q -b other main`, write `only-here.txt`, commit, `branch -f moving other`; run again | the paths are exactly `[only-here.txt]` |
| 11 | `git config diff.mnemonicPrefix true`; write `src/cart.ts` and `brand-new.ts`; `{}` | the paths are `[brand-new.ts, src/cart.ts]`; `brand-new.ts` has status `added` |
| 12 | load once, then `cleanup()` the repo, then load `{}` | `error` matches `cannot change to\|No such file`; `files == []` |

### 9.2 cache, timing, same_sha, time_ago, chunk

Ported in `02-contracts.md` §10 (golden tests of `cache.test.ts`, `chunk.test.ts`, `Timing::header`, `same_sha`, `time_ago`, `repo_name`). Not repeated here.

### 9.3 discover (discover.test.ts)

Set `REPO_ROOTS=<tmp>` and `REPO_SCAN_DEPTH=4`. A fake repo is a `.git/` dir with `HEAD = "ref: refs/heads/{branch}\n"`, a `config` (with `[remote "origin"]\n\turl = {remote}` when there is a remote) and an empty `logs/HEAD`. Its mtimes (HEAD, config, logs/HEAD) are set to `active`.

The fixture tree:

| Path | Kind |
|---|---|
| `code/app` | remote `git@github.com:me/app.git`, active now − 60 s |
| `code/old` | branch `legacy`, active 2024-01-01 |
| `code/app/packages/vendored` | junk: nested inside another repo |
| `code/site/node_modules/some-dep` | junk: inside `node_modules` |
| `.cargo/registry/src/crate` | junk: hidden folder |
| `code/tool/target/generated` | junk: build output |
| `a/b/c/d/too-deep` | junk: beyond the scan depth |
| `gitdirs/wt-target` | branch `feature` |
| `code/worktree/.git` | a **file** holding `gitdir: <tmp>/gitdirs/wt-target/.git` |

Expected:
- The sorted relative paths found are `[code/app, code/old, code/worktree, gitdirs/wt-target]`, and `truncated == false`.
- `app`: branch `main`, remote `git@github.com:me/app.git`. `old`: branch `legacy`. `worktree`: branch `feature`.
- Ordering: `app` comes before `old`, and `old` is last.

### 9.4 places (places.test.ts)

The helpers below fill in fields the case does not mention:
- `pr(n, head, base=main)`
- `session({id: x, open: true, waiting: false, unread: false, status: idle, ..})`
- `tree(path)`: branch = the path without its leading `/`, `main: false`, no sessions

**linked_pr**, with `prs = [pr(1, fix-login), pr(2, main, main)]`:

| Tree `{branch, path}` | Result |
|---|---|
| `{fix-login, /w/fix-login}` | 1 |
| `worktree_of_pr(1, [tree(/other), tree(/fix-login)])` | path `/fix-login` |
| `{main, /w/pr-2}` | 2 |
| `{None, /w/pr-1}` | 1 |
| `{None, /w/x}` | None |
| `{main, /w/main}` | None |

**loudest:**
- `[done (unread), working (running), waiting]` → `waiting`.
- `[done, working]` → `working`.
- `[session({}), session({waiting, open: false})]` → None.

**Tabs**, with `main = tree(/main, main)`, `busy = tree(/busy)` holding one open session, `quiet = tree(/quiet)`, `trees = [main, quiet, busy]` and `none = {[], [], [], None}`:

| Input | Expect |
|---|---|
| `tab_keys(first_tabs(trees, []), trees, [])` | `[/main, /busy]` |
| `tab_keys(first_tabs(trees, [pr(3, quiet)]), trees, [])` | `[/main, /quiet, /busy]` |
| `tab_keys({..none, order: [/busy]}, trees, [])` | `[/main, /busy, /quiet]` |
| `tabs = {..none, prs: [5, 6], preview: 7}`, `tab_keys(tabs, [main], [])` | `[/main, #5, #6, #7]` |
| `tab_keys(tabs, [main, tree(/w/pr-6)], [pr(6, x)])` | `[/main, /w/pr-6, #5, #7]` |
| `keys = [/main, /a, /b, #1, #2]`, `move_tab(keys, /a, /b)` | `[/main, /b, /a, #1, #2]` |
| `move_tab(keys, /b, /a)` | `[/main, /b, /a, #1, #2]` |
| `move_tab(keys, #1, /a)` | the same `keys` (unchanged) |
| `reordered({..none, order: [/c], prs: [1], preview: 2}, move_tab(keys, #2, #1))` | `{order: [/main, /a, /b, /c], closed: [], prs: [2, 1], preview: None}` |

### 9.5 list_nav, scroll spy

**list_nav**: `press(key, active, count)` returns `(moved, entered, consumed)`.

| Call | `moved` | `entered` | `consumed` |
|---|---|---|---|
| `(Down, 0, 3)` | 1 | | |
| `(Down, 2, 3)` | 0 | | |
| `(Up, 0, 3)` | 2 | | |
| `(Down, 0, 0)` | −1 (none) | | true |
| `(Enter, 0, 0)` | | true | true |
| `("a", 0, 3)` | −1 | false | false |

**current_index:**

| Call | Result |
|---|---|
| `([-800, -100, 110, 600], 120)` | 2 |
| `([-800, -100, 400, 900], 120)` | 1 |
| `([300, 900], 120)` | 0 |
| `([NaN, 300], 120)` | 1 |
| `([NaN, NaN], 120)` | −1 |
| `([], 120)` | −1 |
| `([-400, 100, 500, 700], 120, end (900, 2))` | 2 |
| same tops, `end (900, 0)` | 1 |
| same tops, `end (900, −1)` | 1 |
| `([-400, 100, 500, 1000], 120, end (900, 3))` | 1 |

### 9.6 New tests (pure logic with no old test)

**`url()`** over contracts' `Location`:
- `url({commits: None}, false)` keeps the other params in their order.
- `reset` deletes all 7 compare keys and keeps `repo`, `changes`, `view` and `ask`.
- With a navigation in flight, `url()` starts from `navigating_to`.

**Reload:** an `invalidate_page` while a `Diff` is shown keeps `pending == false` throughout and resolves its `ReloadDone` when the new `Diff` lands; a navigation in between resolves it too.

---

## 10. Rune mapping and gaps

### 10.1 Mapping

| Old | Rune |
|---|---|
| BrowserWindow + `hiddenInset` + traffic lights | `App::new(spec).chrome(Chrome{full_size_content, traffic_lights: Some((16.0, 17.0)), drag_regions}).titlebar(Titlebar::new(48.0))`; `.window_drag()` on the strip row and spacer; interactive children are not drag regions. While any header popover is open, drop `window_drag` so a click closes the popover. |
| Menu | `App::menu_item(MenuItem::new("Close Tab", close_tab).menu("File").key_equivalent("cmd+w"))` and the like; Edit via `standard_menus()` (see the ⌘W caveat in D1-R9) |
| `window.closeTab` via `executeJavaScript` | a direct `fn(&mut AppState, &mut Tx)` |
| Utility-process server, HTTP, remote functions | a tokio multi-thread runtime on a background thread; UI calls `rt.spawn(..)` and results come back through `AppHandle::update` |
| `query.live` (`followWorktrees`) | D8 stream drained into `AppState.worktrees[(main, fetch)]` via `handle.update` |
| SvelteKit `goto` / `invalidate` / `navigating` / `page.url` | `Shell::navigate` / `invalidate_page` + `invalidate_all` / `navigating_to` / `location` (D1-R60) |
| Promise identity for stale results | replacing the `LiveQuery` drops the old `load_page` stream (C-R12) |
| `$derived` | plain fns called from `view`; expensive ones (`tab_keys`, `sequence`) via `memo(key, version, ..)` |
| `slow()` | `Slow` + `tx.wake_after(250ms)` |
| Popover (D2) | `El::anchored(key, ..)` + `.modal(click_outside_closes)` |
| ResizeHandle drag | `.on_drag` with a scratch `{origin, from}`; `.cursor(ColResize/RowResize)`; `.focusable(true).role("separator")`; `.on_key` |
| Tab drag | `.on_drag` with a per-gesture scratch; `Live<f32>` per tab for offsets (`live_offset`), so dragging re-runs no view; on release the offsets snap with `tx.instant()` |
| Sidebar rail width ease | `.motion(spring)`, a spring tuned close to 140 / 200 ms; `instant` gives `tx.instant()` |
| FLIP of the middle column | `Live<[f32; 2]>` offset animated to 0 |
| `content-visibility` / LazyBlock, one FileDiff per file | one page-wide `virtual_rows` list of `FileDiff::rows()` in a `scroll_xy` viewport (D1-R131, R132) |
| sticky file headers (`position: sticky`) | `on_visible_rows` top-file tracking + an absolute overlay copy of the header (D1-R134, R135) |
| scroll spy | header rects from the visible rows, ±∞ for unmounted files above or below (D1-R125), run in `on_visible_rows` |
| `title=` attributes | `.help(text)` |
| `aria-*` | `.role(..).label(..).checked/.expanded` (AccessKit) |
| Folder dialog | `tx.open_folder(FileDialogOptions{..})` |
| localStorage and cookies | C `Prefs` (`sloppy_core::prefs`; `rune::prefs::Prefs` is not used, contracts §13) |

### 10.2 Gaps and fallbacks

1. **Single instance.** Rune has none. Keep the Unix socket from D1-R3 and call `handle.open()` on a ping. Resolved.
2. **Dock reopen.** `App::on_reopen` (macOS). Resolved (D1-R6).
3. **Folder dialog.** `FileDialogOptions.directory` exists. Resolved. **Fallback note only**, if the native dialog fails on some platform, the old `picker.ts` behaviour was:
   - **macOS:** `osascript` with `-e` per line:
     ```
     on run argv
     tell <owner>
     activate
     set chosen to choose folder with prompt "Choose a git repository" default location (POSIX file (item 1 of argv) as alias)
     end tell
     return POSIX path of chosen
     end run
     ```
     The start folder is the final argument, never spliced into the script. Owners in order: `application (path to frontmost application as text)`, then `me`. Output trimmed, trailing `/` stripped, empty = None. Stderr `-128` = cancelled; `-1743` retries with `me`; anything else is an error with its stderr.
   - **Linux:** `zenity --file-selection --directory --filename={start}/ --title=Choose a git repository`, then `kdialog --getexistingdirectory {start} --title "Choose a git repository"`. A missing binary tries the next; exit code 1 = cancelled; neither installed → `Install zenity or kdialog for a native folder dialog, or type the path instead`.
   - **Other:** `No native folder dialog on {platform}, type the path instead`.
4. **Reading scroll offsets** (Rune answer 9): there is no getter. The files host reads what it needs in `on_visible_rows` (it gets `&mut S`). The pixel offset for `switch_view` comes from `on_scroll_offset` writing a `Live<[f32; 2]>` (or `Rc<Cell<..>>`), copied into state in `poll`. Setting uses `tx.scroll_to_instant(key, x, y)` / `scroll_into_view(key)`. Resolved.
5. **Restoring scroll per view** (D1-R66): `tx.scroll_to_instant("files-viewport", x, y)`, which Rune rechecks as virtual rows measure. Resolved.
6. **`typing()`** relies on the key convention `#field` and `ask-dock/`. Resolved (Rune answer 20, contracts §13): `tx.focused()` returns the focused element's key.
7. **Zoom (⌘+ / ⌘− / ⌘0)** from Electron's View menu: Rune has no UI scale. Not ported.
8. **Fullscreen and Zoom (maximize):** `tx.toggle_full_screen()` and `tx.toggle_maximized()`. Resolved.
9. **Back and forward history.** Electron gave none in the desktop app, so none is ported.
10. **The `hot` dev feature** replaces `--dev` HMR. It is optional.

---

## 11. Work packages

| WP | Content | LOC | Depends on | Parallel |
|---|---|---|---|---|
| **D1-WP2** | `sloppy-app::repos`: `scan_repos`, `get_repos` / `rescan_repos` / `pick_repo`; test 9.3 | ~300 | C | yes |
| **D1-WP3** | `sloppy-app::page`: `load_page` body (D1-R20–R42), `select`, `lane_of`, `guide_for`, `repo_version`, `url()`; tests 9.1 and the `url()` cases of 9.6 | ~750 | C-WP2/WP6/WP8 (types, cache, bridge), D3a git + diff, D4 guides, D5 threads, D7 (`read_pull_request`, `recent_pull_requests`, `check_pr_number`), D8 (`main_checkout`). Stub the missing ones to compile | yes, after C |
| **D1-WP4** | Shell: startup (D1-R3–R9: single-instance socket + `handle.open()`, `on_reopen`, menu with the Close Tab override, window title), navigation (`navigate`, `navigate_params`, the `ask` param, `navigation_pending`), the load driver on `Bridge::live` (D1-R60, R61), `invalidate_page` / `invalidate_all` + `ReloadDone`, `ShellEvent`s, `Slow`, `typing`; test 9.6 Reload | ~650 | C-WP8 (bridge); WP3's `load_page` signature (stub until it lands) | yes |
| **D1-WP5** | `places.rs` (pure) + tabs prefs + the WorktreeStrip view with drag, chooser and ⌘1–9; test 9.4 | ~1000 | WP4 (router), D2 primitives, D8 `follow_worktrees`, D7 `get_pull_requests` (stub them) | yes |
| **D1-WP6** | SidebarLayout + ResizeHandle + `diff_width` (with the D1-R118 consistency test against D3b) + rail tooltips + FLIP | ~850 | D2 primitives; D3b `page_column` (D3b-WP1) | yes |
| **D1-WP7** | Pickers: RefPicker, CommitList, CommitCard, RepoButton, RepoList, `list_nav`, `reveal_in_list`, ScrollSpy / `current_index`; test 9.5 | ~1000 | WP2 (repos API), D2 Popover / SegmentedControl | yes |
| **D1-WP8** | Page orchestrator: `PageState`, D1-R59–R93 (view state, streaming, jumps, PR / agent context, lane, prefetch, mode bar, view toolbar, body selection, ask-panel host, key routing, `[` `]`) | ~1300 | WP3–WP7; mounts D3b, D4, D5, D6, D7 and D8 components (§3/§6.9). It can start against stubs that render their name | last |
| **D1-WP9** | Files-page host (§6.15): `FilesHost` row concatenation and memo, `scroll_xy` viewport + `min_w(content_width)`, column geometry, `on_visible_rows` (top file + scroll spy), the overlay sticky header, jumps, `DiffHost` impl, find `sources_version` | ~600 | WP6, WP8; D3b-WP3 (FileDiff `rows`/`build_row`/`header`/`content_width`) | with WP8 |

There is no WP1: its content (cache, timing, log, chunk, refs helpers) is C's (C-WP2, C-WP6). WP2–WP7 can run in parallel once the C work packages they name exist. WP8 integrates everything, and WP9 lands alongside it once D3b-WP3 exists.

**Integration seam** (what WP8 mounts, with props as in §6.9 and §7.3–7.5):

| Component | Owner | Where mounted |
|---|---|---|
| `FileDiff` (via `rows`/`build_row`/`header`/`content_width`/`sticky_inset`), `file_list`, `find_bar`, `changes_toolbar`, `diff_skeleton`, `page_column` | D3b | files-page host (§6.15), sidebar, toolbar, loading body |
| `GuideView`, `GuideDialog`, `GuideRunning`, `SavedGuides`, `AgentPicker` | D4 | body rows 8–10, dialog, saved guides, mode bar |
| `ask_layer` (+ `ask_layer_key` in key routing), `ask_lens`, `added_lines`, `ChatHeader`, the `Threads` store fed with `ThreadsConfig` (incl. `threads_version`), `resume()` after each payload, the `ask` route param | D5 | overlay, ask panel, D1-R14a, D1-R87 |
| `ChangeMapView` | D6 | body row 7 |
| `PrList`, `PrSkeleton`, `pr_overview`, `review_nav`, `keep_fresh` / `on_event` (D1 provides `invalidate_page` / `invalidate_all` → `ReloadDone`, `navigation_pending`, `ShellEvent`s) | D7 | body rows 1, 2, 6, Overview, toolbar, D1-R60a/b |
| `SessionView`, agents page | D8 | ask panel (docking), `Route::Agents` |
| `Button`, `SegmentedControl`, `Popover`, `Logo`, `ThemeToggle`, `StatusBadge` | D2 | everywhere |

Reverse direction: D3b (DiffSkeleton), D4 (GuideView) and D8 (agents page) mount D1's `sidebar_layout` and `resize_handle`. D4 (GuideDialog) mounts `ref_picker` and `commit_list`. D7 (PrList) uses `list_nav`. D4, D5 and D6 use `typing`. D3b (FileList) and D4 (GuideView) use `ScrollSpy`.

---

## 12. Contract notes and open questions

**For C (02-contracts):**

1. ~~Page data types~~ resolved in contracts §3.9: `DiffMode`, `Inputs`, `PageData`, `DiffPayload`, `PageLoadEvent`. D1 uses those names.
2. **`force` on a repo pick: resolved (I16).** `false`, following the source (`RepoButton.svelte:17` `goto`); contracts updated.
3. **`invalidate_page` / `invalidate_all` return `ReloadDone`** (D1-R60a). This is an addition to contracts §4.3's signatures, needed by D7 contract note 6(a).
4. ~~`Place` and `Tabs`~~ resolved: defined in contracts §3.7, behaviour in D1 (§6.7).
5. ~~Error, Prefs, cache futures, logging env~~ resolved by C-R6..R9, C-R13, C-R22. D1 drops its `SLOPPY_QUIET` proposal in favour of C-R8.

**For other domains:**

9. **Text-field key convention, for every domain.** Text inputs and editors end their key with `#field`, and the docked ask panel's subtree keys start with `ask-dock/`. Modals increment `AppState.modal_depth`. This makes `typing()` work.
10. **D3b.** D1 consumes the host API as specified (§6.15). Three points to confirm:
    - `DiffHost` must carry the column geometry `(margin_left, width)` from D1-R133, since FileDiff pins its chrome to the column.
    - `DiffViewState` needs a version counter that bumps on open/fold, whole-file loads and threads changes, so the host can memo its row list (D1-R131). `DiffViewState.version` (D3b §3) is that counter.
    - ~~Toolbar cap~~ resolved: D3b-R23 now agrees the view toolbar uses `Wide` in every layout (D1-R118a).
11. **D6.** Key per-range view state by `[repo, from, to]`, since the old `{#key}` remount reset it.
12. **D4.** The Visual explainer is out of the port, so the CSP frame rule from `hooks.server.ts` is dropped. GuideView is a D3b virtual host in its own right (sticky line 184) and feeds `ScrollSpy` tops the way D1-R125 describes.
13. **D7's `keep_fresh`** must call `invalidate_page(s, b)` (D1-R60, contracts §4.3) and the `also` callback.

**From D5 and D7 (now provided):**

- D5 contract note 8: `typing` (D1-R91), the `ask` param with replace navigation (D1-R14a), `navigate_params`, `ThreadsConfig.threads_version` (D1-R87), `resume()` after each payload, `into` (D1-R71), `with_picked` for the session dock (§7.5), the Agent button (§7.4), `adopt_threads` / `prepare_threads` at load (D1-R36). D5 open question (a): the route is not persisted across restarts (D1-R14a).
- D7 contract note 6: (a) `invalidate_page` → `ReloadDone`, (b) `invalidate_all`, (c) `navigation_pending`, (d) `ShellEvent`s (D1-R60a, R60b); (e) the cache port is §6.4. A background reload never resets client state such as D7's merge form.

**Open questions:**

14. ~~⌘W vs `standard_menus()`~~ resolved: the custom Close Tab item takes ⌘W (D1-R9).
15. The number of prefetch loads in commit mode. SvelteKit preloaded `newer` fully and only warmed `older`. The port warms both through the caches, without holding a preloaded result. Upgrade path: keep one `Loaded` for `newer` and swap it in on `]`.
16. The order of Location params is ignored when comparing (D1-R61's `again`). Old SvelteKit compared hrefs, so a different order counted as a navigation. This is a negligible difference.
