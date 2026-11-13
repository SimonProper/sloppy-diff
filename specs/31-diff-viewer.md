# 31 — D3b Diff viewer: FileDiff, FileList, FindBar, toolbars, folds, find

Spec for the viewer half of D3. The engine half (parse, annotate, highlight, split, whole) is `30-diff-engine.md` (D3a). Shared types are referenced by TS name and live in `02-contracts.md`.

## 1. Scope

FileDiff renders one file's diff, as a card or as rows in a virtualised page. It covers the header, unified and split rows, token and reformat marks, the whole-file expansion, folds, the find highlights, the ask-line picking and offer popup, the AI question markers, PR review marks and the slots for D7's review card. Around it sit the sidebar file list, the in-app find bar and store, the "View" menu, the layout toggle, the loading skeleton and the minimal excerpt rows.

Owned source files (all ✅ read in full):

| File | Lines | |
|---|---|---|
| `src/lib/components/FileDiff.svelte` | 1373 | ✅ |
| `src/lib/components/DiffRows.svelte` | 119 | ✅ |
| `src/lib/components/DiffSkeleton.svelte` | 73 | ✅ |
| `src/lib/components/FileList.svelte` | 281 | ✅ |
| `src/lib/components/FindBar.svelte` | 131 | ✅ |
| `src/lib/components/ChangesToolbar.svelte` | 90 | ✅ |
| `src/lib/components/LayoutToggle.svelte` | 37 | ✅ |
| `src/lib/find.svelte.ts` | 136 | ✅ |
| `src/lib/find.svelte.test.ts` | 14 | ✅ |
| `src/lib/diff/folds.ts` | 37 | ✅ |
| `src/lib/diff/path.ts` | 18 | ✅ |

I also read these in full for exact behaviour. They are not owned here:
- `lazy.ts`, `LazyBlock.svelte`, `chunk.ts`, `scroll-spy.svelte.ts`, `prefs.ts` (D1)
- `vim.svelte.ts` (owned by C: `vim` pref + `vim_keys`, contracts §4.4; see §12 note 9)
- `diff/{hunks,split,whole,types,tree}.ts`, `server/highlight.ts` (D3a)
- `pr/marks.ts`, `pr/jump.ts` (D7)
- `ask/rows.ts`, `ask/span.ts`, and the parts of `ask/threads.svelte.ts` that FileDiff calls (D5)
- `ChangeBar`, `StatusBadge`, `StepChip`, `SegmentedControl`, `Button` (D2)
- `layout.css` §page-column, `.flash`, `.bone` (D2/D1)
- the FileDiff, FileList, FindBar and toolbar call sites in `+page.svelte`, `GuideView.svelte`, `ChangeMapView.svelte` and `theme/+page.svelte`

## 2. Crates and modules

| Path | Contents |
|---|---|
| `sloppy-diff/src/path.rs` | `split_path`, `display_path`, `is_generated`. Pure. It lives in D3a's crate because tree order and annotate (D3a) use it. D3b owns the spec; the code and its goldens are D3a-WP2 (04 §10 G2). |
| `sloppy-app/src/ui/diff/mod.rs` | `DiffViewState` (all viewer state for one window), re-exports |
| `ui/diff/folds.rs` | `Folds` store (`file-folds` pref) |
| `ui/diff/find.rs` | `occurrences`, `FindState`, `FindSource`, `Match`, search, step and reveal |
| `ui/diff/column.rs` | `page_column()`, the column width and offset formula |
| `ui/diff/model.rs` | the row model: `RowItem`, `RowAddr`, flattening, widths, estimates, question/draft mark maps |
| `ui/diff/rows.rs` | the row renderer: line rows, gap rows, hunk tops, notes, fillers, marks |
| `ui/diff/file_diff.rs` | the `FileDiff` component: header, states, whole-file, virtual host glue |
| `ui/diff/select.rs` | gutter drag picking, text-selection → span, the offer popup, `RowIndex` for D5 |
| `ui/diff/file_list.rs` | `FileList` |
| `ui/diff/find_bar.rs` | `FindBar` |
| `ui/diff/toolbar.rs` | `ChangesToolbar`, `LayoutToggle` |
| `ui/diff/skeleton.rs` | `DiffSkeleton` |
| `ui/diff/diff_rows.rs` | `DiffRows` |

## 3. Provided interface

Rune handlers are `'static` closures over `&mut S`, as the platform notes describe. Components therefore take **lenses**, which are `fn(&S) -> &T` and `fn(&mut S) -> &mut T`, plus owned props. Callbacks are `Rc<dyn Fn(&mut S, ..)>` and may capture owned ids. `S` is the window state type.

```rust
// sloppy-diff::path
pub fn split_path(path: &str) -> (/*dir incl. trailing '/'*/ &str, /*name*/ &str);
pub fn display_path(file: &DiffFile) -> &str;      // old_path when status == Deleted, else new_path
pub fn is_generated(file: &DiffFile) -> bool;      // tested on new_path, see D3b-R2

// ui::diff
pub type Lens<S, T> = (fn(&S) -> &T, fn(&mut S) -> &mut T);

/// One per window. It holds per-file viewer state, folds, find and the flash timers.
pub struct DiffViewState {
    pub files: HashMap<FileKey, FileViewState>,   // keyed by FileDiff key (anchor ?? file.id)
    /// Bumps on any change that alters some file's row list or row heights (R74).
    /// The host memoises its concatenated rows on (its files version, layout, this).
    pub version: u64,
    pub folds: Folds,
    pub find: FindState,
    pub flashes: HashMap<RowAddr, Instant>,       // row → flash start (D5-triggered)
}
pub type FileKey = String;

/// Internal row key (what the old DOM put in data-hunk / data-index / data-side). D5 sees `RowRef`.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct RowAddr { pub file: FileKey, pub hunk: String, pub index: usize, pub side: Option<Side> }

pub struct FileDiff<S> { /* props, see below */ }
impl<S: 'static> FileDiff<S> {
    /// Contracts §3.1 file identity: the host's `DiffPayload.files` + index + `files_version` (caches key on (files_version, file.id)).
    pub fn new(files: Arc<Vec<DiffFile>>, index: usize, files_version: u64, state: Lens<S, DiffViewState>) -> Self;
    pub fn only(self, hunk_ids: Vec<String>) -> Self;            // guide sections, map
    pub fn also(self, steps: Vec<StepChip>) -> Self;             // contracts StepChip (D2 step_chip props)
    pub fn reviewed(self, reviewed: bool, on: Rc<dyn Fn(&mut S, bool)>) -> Self; // checkbox shows only when set
    pub fn notes(self, notes: Vec<GuideNote>) -> Self;
    pub fn anchor(self, id: String) -> Self;                     // default file.id
    pub fn href(self, target: String) -> Self;                   // in-app link (D1 router), "View file"
    pub fn sticky(self, on: bool) -> Self;                       // default true
    pub fn in_section(self, on: bool) -> Self;                   // default false
    pub fn floating(self, on: bool) -> Self;                     // default false
    pub fn expanded(self, on: bool) -> Self;                     // default false
    pub fn layout(self, l: Layout) -> Self;                      // default Unified
    pub fn virtualize(self, on: bool) -> Self;                   // default false
    pub fn threads(self, t: Lens<S, Threads>) -> Self;           // D5; ask features off when absent
    pub fn section(self, id: String) -> Self;                    // guide section id, ask context
    pub fn remember(self, scope: String) -> Self;                // fold persistence scope
    pub fn review(self, threads: Arc<[ReviewThread]>) -> Self;   // D7
    pub fn source(self, repo: String, rev: String) -> Self;      // enables whole-file

    /// Flattened rows for a host's single virtual list (files page, guide).
    pub fn rows(&self, s: &S) -> Vec<RowItem>;
    pub fn estimate(&self, s: &S, item: &RowItem) -> f32;        // px before measured
    pub fn build_row(&self, s: &S, cx: &mut Cx<S>, item: &RowItem) -> El;
    /// Everything in one El, for small non-virtual hosts (map side panel, theme page).
    pub fn build(&self, s: &S, cx: &mut Cx<S>) -> El;
    /// The live header, built again for the host's sticky overlay (R30).
    pub fn header(&self, s: &S, cx: &mut Cx<S>, overlay: bool) -> El;
    /// R22 widths: the largest unified hunk or gap width in this file (column width in split).
    pub fn content_width(&self, ch: f32) -> f32;
    /// The R30 sticky inset for this file: 136 | 152 | 184.
    pub fn sticky_inset(&self) -> f32;
    /// Its find source (hunks after `only`), in page order as the host lists it.
    pub fn find_source(&self) -> FindSource;
}

/// For D5 (ask/rows.ts, AskComposer, editor paste) and D7 (pr/jump.ts).
/// This replaces every DOM query on data-* attributes. Names follow 50-ask.md §4.
#[derive(Clone)]
pub struct RowRef { pub hunk: String, pub index: usize, pub side: Option<Side>, pub kind: LineKind, pub file: FileKey }
pub enum Align { Nearest, Center }

pub trait RowIndex {
    /// Line rows of open files in page order (gap rows excluded); with `side`, only that side's cells.
    /// Model order, so it does not stop at unmounted rows (old DOM: rendered rows only).
    fn rows(&self, side: Option<Side>) -> Vec<RowRef>;
    /// Old rowOf: the row on `side` if given and present, else any row of that line.
    fn row(&self, hunk: &str, index: usize, side: Option<Side>) -> Option<RowRef>;
    /// Window coords, None when not mounted.
    fn row_rect(&self, hunk: &str, index: usize, side: Option<Side>) -> Option<Rect>;
    /// Any rendered row carries a side (old `document.querySelector('main [data-side]')`).
    fn is_split(&self) -> bool;
    /// The other cell's index in the same split row (old switchSide), None when that side is a filler or not split.
    fn split_partner(&self, hunk: &str, index: usize, side: Side) -> Option<usize>;
    /// The section rect of the file holding `path` (new_path), and of the file holding a row (old `row.closest('section')`).
    fn card_rect(&self, path: &str) -> Option<Rect>;
    fn card_rect_of(&self, hunk: &str) -> Option<Rect>;
    /// The bottom of that file's header as drawn now: the overlay copy while stuck (R30), else the in-list header row.
    fn card_header_bottom(&self, path: &str) -> Option<f32>;
    /// Old selectedSpan(main): the native text selection's end points as a span, plus its bounding rect (R40).
    /// `within`: limit it to one file (FileDiff's own use), None = anywhere in the diffs.
    fn selected_span(&self, within: Option<&FileKey>) -> Option<(LineSpan, Rect)>;
}
/// What a page that hosts FileDiffs gives them (D1 FilesHost, D4 guide host, small non-virtual hosts).
pub trait DiffHost {
    /// The page column from `page_column(avail, left, right, cap)` (D1-R133), viewport coords.
    /// FileDiff pins its chrome, the overlay header and the marker slot to it (R24, R30).
    fn column(&self) -> (/*margin_left*/ f32, /*width*/ f32);
    /// The FileDiffs on the page, in page order (find sources, `RowIndex::rows`).
    fn files(&self) -> &[FileKey];
    /// Mounted-row rects from the last commit, by row key (`row_rect`, `row_at`, card rects).
    fn rect(&self, row_key: &str) -> Option<Rect>;
}

impl DiffViewState {
    pub fn index<'a>(&'a self, host: &'a dyn DiffHost) -> impl RowIndex + 'a;
    /// Scrolls a row into view, honouring the 194/40 px margins (R33).
    pub fn scroll_row(&self, tx: &mut Tx, hunk: &str, index: usize, side: Option<Side>, align: Align);
    /// Old scrollIntoView on [data-path]: the file's section top to the viewport top (block start).
    pub fn scroll_to_file(&self, tx: &mut Tx, path: &str);
    /// find.ts revealLine: opens the file, builds the line's row, scrolls to it (R50). None when no source has the hunk.
    pub async fn reveal_line(&mut self, hunk: &str, index: usize) -> Option<RowRef>;
    /// The 900 ms wash on every row of span.hunk with index in [start, end], side-filtered (R34).
    pub fn flash(&mut self, span: &LineSpan);
    // (no open_review: the review card's open state is D7's `PrUi.card`; D7-R59a opens it via the `rv:<id>` marker)
    /// R44; the page key router calls this before AskLayer's keys.
    pub fn offer_key(&mut self, threads: &mut Threads, ev: &KeyEvent) -> bool;
    /// The last copy made from diff code (R73): {text as copied, path = the file's new_path}.
    pub fn last_copy(&self) -> Option<&DiffCopy>;
    /// Called by any non-diff copy path in the app (old: every `copy` event resets it).
    pub fn clear_last_copy(&mut self);
    /// D5 calls this when `Threads.list`, `drafts` or `adding` change; bumps `version` (R74).
    pub fn threads_changed(&mut self);
}
pub struct DiffCopy { pub text: String, pub path: String }

pub fn file_list<S>(files: &[DiffFile], current: Option<&str>, state: Lens<S, FileListState>,
                    on_pick: Rc<dyn Fn(&mut S, &str /*file id*/)>) -> El;
pub fn find_bar<S>(state: Lens<S, DiffViewState>) -> El;             // + find_key() in on_key
pub fn find_key<S>(s: &mut S, lens: Lens<S, DiffViewState>, ev: &KeyEvent, tx: &mut Tx) -> bool;
pub fn changes_toolbar<S>(mode: ChangeMode, summary: Option<&ChangeSummary>,
                          on_mode: Rc<dyn Fn(&mut S, ChangeMode)>,
                          layout: Layout, on_layout: Rc<dyn Fn(&mut S, Layout)>,
                          width: Width, on_width: Rc<dyn Fn(&mut S, Width)>,
                          open: Lens<S, bool>) -> El;
pub fn layout_toggle<S>(layout: Layout, on_layout: Rc<dyn Fn(&mut S, Layout)>) -> El;
pub fn diff_skeleton<S>(layout: Layout, sticky_top: Option<f32>, panel_top: Option<f32>, toolbar: Option<El>) -> El;
pub fn diff_rows<S>(rows: &[(Arc<DiffLine>, usize)], asked: impl Fn(usize, &DiffLine) -> bool,
                    dimmed: impl Fn(&DiffLine) -> bool, first: Option<usize>) -> El; // first asked row keyed "asked"
pub fn page_column(avail: f32, left: f32, right: f32, cap: Cap) -> (/*margin_left*/ f32, /*width*/ f32);
// `Width` (Full | Max) is the contracts type (§3.1).
```

`on_layout` and `on_width` persist the pref themselves (R60). The host only stores the value. This mirrors the Svelte `$bindable` and `remember()` pair.

## 4. Consumed interface

| From | What |
|---|---|
| `02-contracts.md` | `DiffFile`, `Hunk`, `DiffLine`, `LineKind`, `FileStatus`, `FileChanges`, `ChangeMode`, `ChangeSummary`, `Layout`, `LineSpan`, `Side`, `Anchor`, `Thread`, `ReviewThread`, `GuideNote`, `Prefs` |
| `30-diff-engine.md` (D3a) | `split_rows(&Hunk) -> Vec<SplitRow>`, `line_stats`, `tinted(&DiffLine)`, `widest(&[DiffLine])`, `gaps_of(&[Hunk], &WholeFile) -> Option<Gaps>`, `file_tree(&[DiffFile]) -> Vec<TreeNode>`, `sloppy_diff::get_whole_file(repo, rev, path) -> Result<WholeFile{text: Vec<String>, tokens: Vec<Vec<LineToken>>}>`, and `DiffLine.tokens: Vec<LineToken{start, end, ty: TokenType}>`, which replaces `DiffLine.html` (§12) |
| `50-ask.md` (D5) | `Threads` with: `list`, `in_(hunks)` (D5-R50), `status(&Thread) -> Status`, `cursor: Option<Cursor{hunk,head,anchor,side}>`, `draft: Option<Draft>`, `drafts`, `adding() -> Vec<Added>`, `review() -> Option<..>`, `replying()`, `peek`, `select(span, section, fresh)`, `select_whole(path, section, at_key)`, `set_intent`, `open_lens(id)`, `reopen(&Draft)`; also `lines_of(&Anchor)`, `in_span(span, index, line, side)` (contracts §3.3, re-exported by `sloppy_ask`), `span(hunk, a, b, side)` (D5-R84) |
| `70-pr.md` (D7) | `place_threads(file, hunks, review, layout) -> Placed{marks: HashMap<String, ReviewMark>, unplaced}` (D7 §3.3); view fns `review_mark(s, &ReviewMark, open_ids)` (gutter bar + count bubble, keyed `rv:<first thread id>`), `unplaced_threads(s, threads)`; `review_card(s)` is rendered once at app level by D7 and its open state is D7's `PrUi.card` (D7 §3.5, §7.16) |
| `20-visual.md` (D2) | tokens (names in §7) via `t()`, `mix_oklab(a, pct_a, b)` / `alpha(c, pct)` (the `mix(x N%[, y])` notation in §7 means these), `button`, `segmented`, `popover`, `status_badge`, `change_bar`, `step_chip(&StepChip, on_press)` (contracts `StepChip`), `bone(w, h, radius)` skeleton fill |
| `10-shell.md` (D1) | the page's scroll viewport and virtual list host, `HEADER` (92), the scroll spy (`current` file id), `SidebarLayout` (for the skeleton), app-state `vim_keys` (contracts §4.4), the router for `href` |

## 5. Local data models

```rust
pub struct FileViewState {
    pub open: Option<bool>,            // local override of the derived default, R4
    pub show_whole: bool,
    pub whole: Option<WholeLoad>,      // { file_version: u64, gaps: Option<Gaps>, error: Option<String> }
    pub drag: Option<Drag>,            // { hunk, side: Option<Side>, anchor: usize }
    pub dragged: Option<LineSpan>,
    pub offer: Option<Offer>,          // { span: LineSpan, top: f32, left: f32 } page coords
    pub near: bool,                    // virtualised file-level near/far (R26)
    pub measured: Option<(f32, Layout)>,
    pub revealing: Option<(String, usize)>,   // (hunk, row) forced built
    pub hscroll: HashMap<String, Live<[f32; 2]>>, // only for R24 option B (UNVERIFIED); unused with option A
    pub peek_timer: Option<TimerId>,
}
pub enum RowItem {
    Header,
    Message(Msg),                      // Binary | NoChanges | WholeError(String)
    Gap { before: Option<usize> /*None = after last*/, n: usize },  // whole-file context line
    Note { hunk: usize, n: usize },
    HunkTop { hunk: usize },           // 28 px header, or 0 px marker when whole
    Line { hunk: usize, row: usize },  // unified: line index; split: split-row index
    Unplaced,                          // D7 UnplacedThreads
    End,                               // floating card's rounded bottom
}
pub struct Mark { status: Status, first: bool, last: bool, dot: Option<String /*thread id*/> }
pub struct FindState { pub open: bool, pub query: String, pub matches: Vec<Match>, pub at: Option<usize>,
                       pub sources_version: u64, pub focus_field: bool }
pub struct FindSource { pub file: FileKey, pub files: Arc<Vec<DiffFile>>, pub index: usize, pub only: Option<Vec<String>> /* hunk ids after `only` */ }
pub struct Match { pub file: FileKey, pub hunk: String, pub index: usize, pub nth: usize }
pub struct FileListState { pub query: String, pub view: ListView /*List|Tree*/, pub folded: HashSet<String>,
                           pub search_folded: HashSet<String> }
pub enum Cap { Narrow /*960*/, Wide /*1920*/, Full }
```

## 6. Behaviour

### path.ts

- **D3b-R1 `split_path`.** Split at the last `/`. `dir` is everything up to and including it, and `name` is the rest. With no slash, `dir` is empty.
- **D3b-R2 `is_generated`.** The regex is `(^|/)(pnpm-lock\.yaml|package-lock\.json|yarn\.lock|bun\.lockb?|Cargo\.lock|go\.sum)$`, tested on `new_path` (even for deleted files). `display_path` is `old_path` for deleted files and `new_path` otherwise.

### Folds (folds.ts)

- **D3b-R3 Fold store.** Prefs key `file-folds` holds an ordered map from `"{scope}\n{path}"` to `bool` (open), oldest first. `path` is `display_path(file)`.
  - It loads lazily, once per process.
  - `stored_open(scope, path) -> Option<bool>`.
  - `store_open(scope, path, open, starts_open)`:
    1. remove the key;
    2. re-insert it at the end **only if** `open != starts_open`;
    3. evict from the front while `len > 1000`;
    4. write the whole list.
  - On disk it is the old JSON format, an array of `[key, bool]` pairs.

### FileDiff: open state and header

- **D3b-R4 Initial open state.**
  - `starts_open = expanded || (!is_generated(file) && !file.changes.formatting_only)`.
  - `open = !reviewed && (remember.and_then(stored_open(remember, display_path)) ?? starts_open)`.
  - A local override (`FileViewState.open`) wins until `file` (its identity or version), `reviewed`, `remember` or `expanded` changes. Then it is cleared.
  - `reveal` (R50) sets `open = true` without storing it.
- **D3b-R5 Toggle.** Clicking the chevron toggles `open`. When `remember` is set it also calls `store_open(remember, display_path, open, starts_open)`. This runs inside **keep-header**:
  1. read the header's window `y` before the change;
  2. apply the change and lay out;
  3. if the header moved by `d`, scroll the page by `d` instantly (no animation).

  The reviewed checkbox also runs `on_reviewed(next)` inside keep-header. A reviewed file is closed, because `open` derives `!reviewed`, and it can still be opened again by hand.
- **D3b-R6 Header contents**, left to right:
  1. Chevron button: aria-expanded; label "Collapse file" or "Expand file".
  2. `StatusBadge(status)`.
  3. The path: for renamed or copied files, `old_path` (muted), then `→` (faint, 4 px each side), then `dir` (muted) and `name` (medium weight). The path truncates at the end.
  4. When `file.changes.formatting_only`: a pill "formatting only", tooltip "Only reformatted: the same code with different whitespace or line breaks".
  5. When `only` is set and `shown < total` hunks: "`{shown}/{total}`", tooltip "`{shown} of the file's {total} hunks are in this step`".
  6. When `also` is non-empty: "also in" followed by one `StepChip` per step.
  7. A right-aligned group with 12 px gaps:
     - **Ask** (threads only): ghost sm, key `ask-{anchor}`, tooltip "Ask AI about this whole file". Click → `threads.select_whole(file.new_path, section, "ask-{anchor}")`. D5 anchors the composer under the element keyed `ask-{anchor}`.
     - **Question count** (when `header_threads` is non-empty): a speech-bubble icon followed by the count. Tooltip "`{n} question to AI in this file, open the first`" when n = 1, "`{n} questions to AI …`" otherwise. Click → `open_lens(header_threads[0].id)`. `header_threads` is the whole-file threads first, then the line threads:
       - whole-file threads: `threads.list` where `!outdated && anchor.hunk.is_none() && anchor.path == file.new_path`;
       - line threads: `threads.in(shown hunk ids)`.
     - **Whole-file toggle** (R18): only when `can_show_whole && open`.
     - **Language**: `file.language` when set.
     - **Counts**: `+{additions}` (add colour) and `−{deletions}` (U+2212, del colour), from `line_stats(shown hunks)`.
     - **`ChangeBar(additions, deletions)`**.
     - **"View file" link** when `href` is set: tooltip "View the file in the diff".
     - **Reviewed checkbox** when `on_reviewed` is set: label "Reviewed".
- **D3b-R7 Path display uses `display_path`.** `dir` and `name` come from `split_path(display_path(file))`.

### FileDiff: body states

- **D3b-R8 Body order.** The body is built only when `open`. In order:
  - `binary` → the message "Binary file not shown".
  - Otherwise, when there are no shown hunks → "No content changes".
  - Otherwise:
    1. the whole-file error banner (R19) when applicable;
    2. for each shown hunk `h`: `gap(before[h])`, then the notes whose `note.hunk == hunk.id` (in order), then the hunk top, then the rows;
    3. `gap(after)`;
    4. `UnplacedThreads(unplaced, reply)` when there are unplaced threads and `only` is not set.
- **D3b-R9 Added, deleted and empty files** render as ordinary hunks. There is no special state. An added file is all `add` rows, and a deleted file is all `del` rows, with the path shown from `old_path`. The whole-file toggle is hidden for added files (R17).
- **D3b-R10 Hunk top.**
  - Without whole-file: a 28 px bar with the text `@@ -{oldStart},{oldLines} +{newStart},{newLines} @@`, followed by `hunk.section.trim()` when it is non-empty. It carries a 1 px top border when `h > 0`.
  - With whole-file active: a zero-height marker. It stays addressable (`hunk_top(hunk)`) for R20.
- **D3b-R11 Notes** (guide notes): an info icon followed by the text, with whitespace preserved. A note has a top border when `h > 0` or the leading gap is non-empty.

### FileDiff: rows

- **D3b-R12 Unified rows.** There is one row per hunk line, and its index is the line's index in the hunk. The row contains:
  - the gutter: the review mark, the draft mark, the old number (48 px) and the new number (48 px);
  - the code;
  - the question-marker slot, 14 px, present only when `threads` is set.
  - The code does not wrap (`white-space: pre`). Long lines scroll sideways (R24).
- **D3b-R13 Split rows.**
  - Rows come from `split_rows(hunk)`. Each row is two equal columns, old then new.
  - Each cell holds a gutter (48 px, one number for its side) with the review and draft marks, then the code, then the marker slot.
  - The code **wraps** at any character (`break-all`, `pre-wrap`), so both sides stay aligned. There is no horizontal scroll.
  - A side with no line becomes a **filler** cell with diagonal stripes (R70).
  - A line's `index` is its index in the hunk. A context line appears in both cells with the same index, with `side = Old` and `side = New`.
- **D3b-R14 Row state.**
  - The line kind (`ctx`, `add`, `del`).
  - `tinted(line)`: the kind is not `ctx`, there are no spans, and the line is not reformatted.
  - `reformatted`: tooltip "Reformatted, nothing in this line is new".
  - `picked`, `added` (when not picked) and `cursor` (R36).
  - The gutter tooltip is "Drag to pick lines to ask AI about, shift-click to extend" when `threads` is set.
- **D3b-R15 Code rendering.**
  - The code is drawn from `line.text` and `line.tokens`. Token offsets are **bytes**, relative to the line. Tokens are sorted and non-overlapping; the gaps between them, and lines with an empty `tokens`, draw as plain `fg` text. Each token is styled by `t().token(ty)` (D2 §3.1: per `TokenType`, not per role; colour plus bold/italic/underline/strike).
  - `line.spans` (byte ranges, the "novel" pieces) are an overlay: split tokens at span edges and give the covered pieces the novel background, keeping the syntax colour underneath. A zero-width span (e.g. `[0,0]` on a re-indented Python line) draws nothing, but it still counts as "has spans" for `tinted()`, so the row is not tinted.
  - Find matches (R53) are drawn on top of that.
  - When `line.no_newline` is set, a non-selectable note "no newline" follows: sans 10 px, faint, 8 px left margin, tooltip "No newline at end of file".
  - Lines without tokens draw plain text in `fg`.
- **D3b-R16 Tabs.** Tabs render at **8-column** tab stops, as the browser does by default (no `tab-size` is set anywhere).
  - Rune's mono text uses 4-column stops, so expand tabs to 8-column stops at render time and remap the token, span and match byte offsets (pure `expand_tabs(text, &[ranges]) -> (String, Vec<ranges>)`, with a unit test).
  - The width computation keeps the source rule: each tab counts as 8 columns flat (`widest`).
  - Copy restores the original tabs. The code text's `selection_copy` hook maps each selected expanded byte range back to the original `line.text` (and joins lines with `\n`). The "no newline" note is marked `uncopied`.

### Whole file (expand context)

- **D3b-R17 When it can show.** `can_show_whole = source.is_some() && only.is_none() && !binary && hunks non-empty && status != Added`.
- **D3b-R18 The toggle.** A 24 px round button:
  - aria-pressed is `show_whole`; aria-label is always "Show the whole file".
  - Tooltip: "Show only the changed lines" when `show_whole` is on, "Show the whole file" when it is off.
  - The icon is arrows apart when off and arrows together when on (paths in §7).
  - While loading (`show_whole && !whole_here`) it pulses (opacity 1 → .5 → 1, 2 s cubic-bezier(.4,0,.6,1), infinite) and is aria-busy.
- **D3b-R19 Loading.**
  - Turning the toggle on with no load for this `file` version calls `get_whole_file(repo, rev, file.new_path)` (D3a), where `rev = source.rev`. The page passes `selection.range.to`, which is empty for the working tree.
  - On success: `gaps = gaps_of(file.hunks, &whole)`. On error: `gaps = None, error = Some(error_text(e))`.
  - The result is cached per file **version**. A reloaded diff (a new `files_version`) reads again the next time the toggle is on.
  - Toggling off and on with the same file reuses the cache.
  - `whole_here = show_whole && can_show_whole && cached.version == file.version`.
  - When `whole_here` is set but `gaps` is `None`, a banner shows `error` or "The file changed since the diff was read, reload to see it whole", and the rows show as plain hunks.
  - The gap rows are context lines: no tint, no data address, no picking, no marker slot and no find highlight.
- **D3b-R20 Folding back keeps the reading position.** This only applies when switching the toggle **off** while the header is stuck (header top > section top + 1 px).
  1. `line` = the header's bottom.
  2. `below` = the first line row whose bottom > `line`.
  3. `row` = `below`, or the last line row if there is none.
  4. `between` = `below` is none, or `row.top > line`.
  5. `offset` = `row.top − line`.
  6. Re-lay out, then scroll by `moved`:
     - if `between`: `hunk_top(row.hunk).top − line`, which brings the hunk that follows up under the header, or the last hunk when past it;
     - otherwise: `row.top − line − offset`, which keeps the row where it was.

  Switching the toggle on never adjusts the scroll.

### Widths and layout

- **D3b-R21 Fonts.** Code is mono 12.5 px with a 20 px line height. Gutter numbers are 11 px with tabular figures.
- **D3b-R22 Unified width.**
  - Each hunk's content min-width is `max(viewport_width, widest(hunk.lines) × ch + 154 px)`, where 154 = 96 gutter + 12 + 32 padding + 14 marker slot and `ch` is the advance of `0` in the mono font. This is computed once per hunk, so the scroll width does not jump as rows mount and unmount.
  - Gap runs use `widest(gap_lines)` in the same way.
- **D3b-R23 Page column.** The section has `page-column` with cap `Narrow` (960 px) in unified and `Wide` (1920 px) in split. The `Width::Full` pref makes the cap `Full`. Given `avail` (the width between the panels), `left` and `right` (the panel widths):
  ```
  free   = max(0, avail − cap)              // Full: 0
  slack  = min(free, max(0, 2·free − 64))
  gutter = min(128, slack / 2)
  width  = avail − slack
  margin_left = clamp(gutter, (slack + right − left)/2, slack − gutter)   // CSS clamp: min wins if min > max
  ```
  The view toolbar's nav (D1) uses the plain page column, cap `Wide` (1920 px) in every layout. The old toolbar has `page-column` without `narrow`; only FileDiff sections get `Narrow` in unified.
- **D3b-R24 Horizontal scroll (unified).**
  - **Old behaviour:** each hunk, and each gap run, scrolls sideways on its own. The gutter stays pinned to the left edge and the marker slot to the visible right edge.
  - **Rust, chosen (option A, documented, as rune-kit `DiffView` does):** one horizontal offset for the whole diff list. This is a deliberate behaviour change, because Rune virtual rows are vertical only and nested per-row-group scrollers are not documented.
    - The page's diff viewport is `scroll_xy()`. The row list gets `min_w(content_width)`, where `content_width` is the largest R22 width over every unified hunk and gap run on the page. Compute it once per (files version, layout), not from mounted rows, so the scroll width never jumps.
    - Everything that is not code is pinned with `sticky_left(0)` and sized to the column width. That covers the file header (and its overlay copy, R30), hunk tops, notes, messages, `UnplacedThreads`, each row's gutter, and the card frame: background, left border and right border.
    - The marker slot is pinned to the column's visible right edge (`sticky_left(column_width − 14 − 1)`). An opaque pinned strip at the card's right edge, in `surface`, carrying the border, covers code that runs past the card. UNVERIFIED: whether `sticky_left` takes a non-zero inset. If not, pin a column-wide transparent frame with `sticky_left(0)` and put the slot and strip inside it, right-aligned.
    - Split layout wraps, so there `content_width` = the column width and nothing scrolls sideways.
    - Scrollbar: the viewport's own horizontal scrollbar. Thumb `mix(fg 22%)`, or 40% on hover, 4 px thick in a 10 px track, rounded.
  - **Option B, UNVERIFIED (keeps the old per-hunk behaviour exactly):** a per-hunk `Live<[f32; 2]>` cloned into the row build closure and applied with `.live_offset(&h)` to a clipped code child in each of that hunk's rows. `on_wheel` with horizontal deltas (or shift+wheel) over any row of the hunk sets it, clamped to `[0, hunk_width − column_width]`, calling `tx.live_only()`. Clamping, momentum and the scrollbar are then ours to write. Try it only if option A reads badly in review: one long line widens every hunk on the page.
- **D3b-R25 Layout fallback.** The page (D1) shows unified when split is picked, the agent panel is docked, and `window_width − panel < 1200`, unless split was picked again since. FileDiff takes whatever `layout` it is given.

### Virtualisation (lazy rendering)

- **D3b-R26 What the old app does.**
  - **File level** (`virtualize`): a file far from the viewport (more than 3 screens) is replaced by an empty box. Its height is the measured height if it was measured in the same layout, otherwise `estimate = 42 + (open ? Σ_h (28 + rows_h × 20) : 0)`, where `rows_h` is the split-row count in split and the line count in unified. A file comes back when it is within 1.5 screens.
  - A file that is **busy** (a review card is open, an offer is shown, or a drag is in progress) is never put away.
  - It stays registered for find and links even while away.
  - **Block level**: the rows of each hunk come in blocks of 100. Each block is mounted only near the viewport, with estimate `rows × 20`.
  - A newly mounted block is checked against the viewport at once (1.5-screen margin), so it is never blank for a frame.
  - `revealing = (hunk, block)` forces that one block to be built.
  - The page always passes `virtualize = true` on the files view. GuideView passes its own flag. The map and theme pages use non-virtual cards.
- **D3b-R27 What the Rust app does.**
  - The host has **one** `virtual_rows` list for the whole page. Each file contributes `FileDiff::rows()`, and the host concatenates them, with keys `"{file_key}/{item}"`.
  - Height estimates:
    - header 42;
    - hunk top 28 (0 when whole);
    - line 20 (split rows also start at 20 and are measured once they wrap);
    - note 44;
    - messages 72;
    - gap line 20.
  - Measured heights are kept by the virtual list.
  - `memo(row_key, version)` covers each row, where `version` hashes the file version, layout, row state bits (picked, added, cursor, mark, review mark, draft, flash, find generation) and the theme.
  - Handlers inside rows look the row up by `RowAddr`, never by position.
  - `revealing` becomes `scroll_into_view(row_key)`. The virtual list reaches any row.
  - A busy file's rows (an open review card, an offer or a drag) cannot be pinned: Rune has no row-pinning API (answer 21). Their state lives in app state (`FileViewState`, D7 `PrUi.card`) keyed by row id, and `scroll_into_view` / `Tx::keep_on_screen` re-mount on demand.
- **D3b-R28 Performance targets.**
  - A diff of 2,000 files and 200,000 lines, with tokens and syntax runs, shows its first screen within 100 ms of the data arriving. It scrolls at display refresh, with view builds under 8 ms.
  - A single hunk of 50,000 lines scrolls smoothly in both layouts.
  - Toggling layout or theme rebuilds only mounted rows.
  - `widest`, the mark maps and the review placement are computed once per (file version, layout, threads version), not per row.

### Folds, noise files and sticky headers

- **D3b-R29 Default fold.** Noise files (R2) and formatting-only files start collapsed unless `expanded` is set. A folded file shows only its header.
- **D3b-R30 Sticky header.** When `sticky` is set, the header sticks to the top of the page viewport:
  - `in_section` → 184 px (page header 92 + view bar 44 + guide step title 48);
  - `floating` → 152 px;
  - otherwise 136 px.

  It sits above the rows (z 10). The header lets go when the file's last row scrolls past.

  **Rust (overlay header, as rune-kit `DiffView` does).** `sticky_top` does not survive inside `virtual_rows` (a header in its own row vanishes when that row unmounts).
  1. The host's row list has `.on_visible_rows(|s, range| ..)`. From the first visible row it records the **top file**: the file owning the first row whose bottom is below the sticky line. It returns `true` only when that file changes, so ordinary scrolling does not re-run the view.
  2. When the top file has `sticky` set, its header row is above the sticky line, and the file is open with rows still below that line, the host draws an **overlay copy** of that file's header. The copy is built by the same `FileDiff` header builder, keyed `"sticky"`, `.absolute(column_left, sticky_y)`, column width, z above the rows. `sticky_y` is the R30 inset converted to viewport coordinates.
  3. The overlay is a live header: every button works on the same `FileViewState`. In floating style it carries its 16 px `canvas` band above it and its own rounded top border (R32).
  4. There is no "pushed out by the next header" motion. The overlay swaps to the next file when that file's header row reaches the sticky line, and it disappears when the top file has no rows left below the line.
  - A file is **stuck** (for R5 keep-header and R20) exactly while its overlay is shown. "Header top/bottom" in those rules means the overlay's rect while stuck and the in-list header row's rect otherwise.
  - The guide (D4) stacks the step title (48 px) above, so its sticky line is 184 px. The host passes the inset per file from `in_section`/`floating`.
- **D3b-R31 Scroll target when jumping to a file** (FileList click, `href`, `scroll_to_file`): the section top lands at `in_section` 200 px, `floating` 172 px, otherwise 156 px from the viewport top.
- **D3b-R32 Floating card style.** The header and the body are separate boxes, so a stuck header keeps its full border and corners. Above the header, a 16 px band in `canvas` colour covers the rows scrolling under it. Closed, the header box is fully rounded. Open, the body box has rounded bottom corners, and the section reserves a bottom padding of `radius-2xl` that the body takes back with a negative margin. Non-floating: one rounded bordered box, with the header separated by a bottom border when open.

### Scroll margins, flash

- **D3b-R33 Scroll margins.** Scrolling a line row into view (cursor, find, reveal) keeps it at least 194 px below the viewport top and 40 px above the bottom.
- **D3b-R34 Flash.** `flash(span)` marks each line row of that hunk with index in `[start, end]`. On split rows only `span.side` counts, when it is set. Each marked row gets an inset wash that animates from `mix(fg 14%, transparent)` to none over 900 ms ease-out. Re-flashing restarts it. D5 calls this after `reveal`.

### Ask: picking lines

- **D3b-R35 Picked span.** `picked` is the first that is set of:
  1. `dragged`;
  2. `offer.span`;
  3. `span(cursor.hunk, cursor.anchor, cursor.head, cursor.side)` when `threads.cursor` is set;
  4. `threads.draft.span`.

  A row is picked when `picked.hunk == hunk && in_span(picked, index, line, side)`. A row is "added" (to the panel chat) when it is not picked and it is in any `lines_of(a)` for `a ∈ threads.adding()`. The cursor row has `cursor.hunk == hunk && cursor.head == index`, and in split also `(cursor.side ?? New) == side`.
- **D3b-R36 Hover.** Hover styles apply only while nothing is picked (the old `.unpicked`) and only for a fine pointer. The gutter is a pointer cursor whenever `threads` is set.
- **D3b-R37 Gutter drag.**
  - A primary-button press on a line row's gutter (with `threads` set) starts a pick, without starting a text selection. Let `draft = threads.draft.span`:
    - `extend = shift && draft.hunk == hunk && draft.side == side` (in unified both sides are None);
    - `from = extend ? (index < draft.start ? draft.end : draft.start) : index`.

    Set `drag = {hunk, side, anchor: from}` and `dragged = span(hunk, from, index, side)`.
  - Moving: `row = row_at(pointer)`, the line row under the pointer. It is ignored unless `row.hunk == drag.hunk` and, if `drag.side` is set, `row.side == drag.side`. Then `dragged = span(drag.hunk, drag.anchor, row.index, drag.side)`.
  - Release:
    - On a PR (`threads.review()` is set) with the last row found: offer at `{bottom: rect(row(dragged.end, dragged.side)).bottom, right: pointer_x + 40}` (R41).
    - Otherwise: `threads.select(dragged, section, false)`.

    Then clear `drag` and `dragged`.
  - Review and draft mark buttons inside the gutter stop the press from starting a pick.
  - `row_at` is implemented from the last committed layout rects of the mounted line rows (`cx.layout(key)`) in this file.

### Ask: selection offer popup

- **D3b-R38 Text selection.** The code text is selectable. The row list has `selection_group(true)`, as `DiffView` does, so a selection runs across rows. Gutters, the "no newline" note and the marks are not selectable. The native selection is only for copying and for the offer, both of which concern visible text.
  - A native selection drops when its rows unmount (Rune virtual-list limit). Ask **picking** therefore never relies on it: the gutter drag (R37), the keyboard cursor (D5) and the draft span are our own line model (`drag`, `dragged`, `Threads.cursor`, `Threads.draft`), keyed by `RowAddr` and independent of mounting.
  - When the offer's selection is dropped by an unmount, `on_selection_change` reports `cleared` and the offer goes (R45). Rows can't be pinned (R27), so scrolling the offer's rows two viewports away dismisses it; this is an accepted minor deviation.
- **D3b-R39 Showing the offer after a selection.** On pointer release inside the file (with `threads` set and no drag in progress), on the next tick: clear `offer`, then if `selected_span()` returns a span, offer it.
- **D3b-R40 `selected_span`** is a port of `rows.ts selectedSpan`, kept here because it needs the selection internals. Read it with `tx.text_selection()`: each `SelectedText` has a `key()`, which maps to a `RowAddr` (the code text of a line row is keyed `"{file_key}/code/{hunk}/{index}/{side?}"`), and a byte `range()`. Start = the first text, end = the last, in `texts()` order; `backward()` does not matter. Texts with keys that are not line-row code (gap rows, notes) mean "not in a line row".
  - The selection's start and end must both be in line rows of this file, in the same hunk and on the same side (both None in unified).
  - If the selection ends at offset 0 of a row other than the start row (the last `SelectedText` has an empty range starting at 0, as after a triple click), the end moves to the previous line row on that side.
  - It returns `span(hunk, start.index, end.index, side)` and the selection's bounding rect.
- **D3b-R41 Offer position.**
  - `width = review ? 200 : 116`.
  - `top = under.bottom + 4`, in page coordinates, so it scrolls with the page.
  - `left = max(box.left + 8, min(under.right − 40, box.right − 24 − width))`, where `box` is the file section's rect.
- **D3b-R42 Offer content.**
  - Buttons: `["ask"]`, or `["ask", "comment"]` on a PR. Labels "Ask AI" and "Comment", each followed by a key hint `a` or `c`.
  - "Ask AI" has the tooltip "⇧ for a new chat".
  - Pressing a button does not clear the selection.
  - A click calls `accept(review ? Some(intent) : None, shift)`.
- **D3b-R43 Accepting the offer.** `accept(intent, fresh)`:
  1. if `intent` is set, `threads.set_intent(intent)`;
  2. `threads.select(offer.span, section, fresh)`;
  3. clear `offer`;
  4. clear the text selection.
- **D3b-R44 Offer keys.** These are handled **before** D5's AskLayer keys, and only while an offer is shown and no ⌘, Ctrl or Alt is held:
  - `Esc` → clear the offer;
  - `a` → accept(review ? Ask : None, false);
  - `A` → the same with fresh = true;
  - `c` on a PR → accept(Comment, false).

  Any other key passes through. A handled key is consumed.
- **D3b-R45 Dismissing the offer.** The offer is also cleared when the text selection collapses or is cleared (`on_selection_change` → `cleared`), and on any pointer press outside the offer. The offer is triggered from `on_selection_change` when a selection stops `dragging`, as well as from pointer release (R39).

### Ask: question markers (right edge)

- **D3b-R46 Shown keys.** `shown_keys(a: LineSpan) -> Vec<String>`:
  - Returns empty when `a.hunk` is not among the shown hunks.
  - `side = a.side ?? (any line in a.start..=a.end has new != None ? New : Old)`.
  - For each `i` in `start..=end` where the line exists and `in_span(a, i, line, None)`:
    - in split, skip `side == Old && kind == Add` and `side == New && kind == Del`;
    - push the key: `"{hunk}:{i}:{side}"` in split, `"{hunk}:{i}"` in unified.
- **D3b-R47 Building the mark map.**
  - Iterate `threads.in(shown hunk ids)` in list order, skipping threads whose `lines_of(anchor)` is None.
  - `status = threads.status(t)` with `RANK = {Live: 3, Error: 2, Unread: 1, Seen: 0}`.
  - For each key `n`, merged with `before`:
    - `status = before.status if RANK[before] > RANK[status] else status`;
    - `first = n == 0 || before.first`;
    - `last = n == len−1 || before.last`;
    - `dot = n == 0 ? Some(t) : before.dot`.
- **D3b-R48 Draft marks.** For each `d` in `threads.drafts` with a span, map the **last** key of `shown_keys(d.span)` to `d`. Later drafts win.
- **D3b-R49 Dot interactions.**
  - Hover on the dot: after 300 ms, set `threads.peek = {id, x: dot.left, y: dot.top}`.
  - Leaving cancels the timer and sets `peek = None`.
  - Click → `open_lens(id)`.
  - aria-label "Open the question about {anchor.label}".
  - The timer is cleared when the file is dropped.

### Find source and reveal

- **D3b-R50 Reveal a line.** `reveal(hunk, index)` for the find registry:
  1. Set `open = true` and near.
  2. `row = layout == Split ? (index of the split row whose left or right is that line) : index`.
  3. Scroll it into view.
  4. Return the row address. In split this is the **new** side cell if one exists, else the old.

  `reveal_line(hunk, index)` asks each source in page order and uses the first whose shown hunks contain `hunk`. It returns None if no source matches.

### PR review marks (D7 slot)

- **D3b-R51 Placement.** `place_threads(file, shown_hunks, review, layout)` (D7) gives `marks` keyed like R46 (split by `review.side`) and `unplaced`.
  - For each mark: a hairline down the gutter shows **only while** one of `mark.ids` is open in the card.
  - On the thread's last line, a count bubble shows the comment total across `mark.threads`. It shows "9+" above 9.
  - The label is "`{n} comment on GitHub`" for n = 1, "`{n} comments on GitHub`" otherwise, with ", some pending in your review" appended when any comment is pending.
  - States:
    - `pending` when any comment is pending (adds a dot);
    - `resolved` when every thread is resolved (outline only);
    - `open` when any of them is in the open card.
  - The bar and bubble are drawn by D7's `review_mark(s, mark, open_ids)` in the marker slot. Click opens D7's card (`PrUi.card`, D7 §7.16); D3b only stops the press from starting a line drag.
  - `ReviewCard` is rendered once at app level by D7 (`review_card(s)`), anchored to the bubble key `rv:<first thread id>`. jump.ts's marker click is D7-R59a step 3.
- **D3b-R52 Draft button.** Text "Draft". aria-label "Your comment, not sent: {first line of text.trim()}", tooltip "Not sent: {…}". It is placed at 4 px from the left, or 24 px when a review bubble is on the same line. Click → `threads.reopen(draft)`.

### Find (find.svelte.ts + FindBar)

- **D3b-R53 Occurrences.** `occurrences(text, query) -> Vec<usize>`:
  - Empty query → `[]`.
  - The search is caseless when `query == query.to_lowercase()`; then both sides are lowercased.
  - Matches never overlap: after a match at `i`, the next search starts at `i + query.len()`.
  - Offsets are **byte** offsets into the original `text`, the same unit as tokens and spans. Compare char by char using the first char of each char's `to_lowercase()`, so a match maps back to original byte ranges even where lowercasing would change the byte length. The tests below are ASCII, so their byte and char offsets coincide.
  - It is a plain substring search, with no regex and no whole-word option.
- **D3b-R54 Search.**
  - Iterate the sources in page order, then each shown hunk, then each line by index.
  - For each line, push one `Match{file, hunk, index, nth}` per occurrence in `line.text`.
  - Gap (whole-file) lines are not searched and not highlighted.
- **D3b-R55 Re-searching.** Recompute when `query`, `open` or `sources_version` changes. The host bumps `sources_version` whenever its list of FileDiffs changes (files reloaded, view switched).
  1. `matches = open && !query.is_empty() ? search(query) : []`.
  2. Clear the current match.
  3. Go to the first match whose file section's bottom is below the window top (y > 0), else index 0.

  Typing therefore scrolls to the first match from the screen onwards.
- **D3b-R56 Going to a match.** `go(i)`: `at = matches.is_empty() ? None : Some(i)`. When a match is set: `reveal_line`, mark it as **current**, and scroll its row to the vertical centre.
  - `step(by)`: `go((at + by + len) % len)`. When `at` is None this behaves as `at = −1`.
  - Close: `open = false` and clear the current match. The query is **kept**.
- **D3b-R57 Highlighting.** While `open && !query.is_empty()`, every occurrence in a rendered hunk line's code gets a background `mix(mod 30%, transparent)`. The current one gets `mix(mod 70%, transparent)` on top. The current match is identified by (file, hunk, index, nth).
- **D3b-R58 Keys (window-level, only while the FindBar is mounted, i.e. on the files view and the guide view with a guide):**
  - **⌘F or Ctrl+F (no Alt):**
    - if the find field is already focused, do nothing (the old app fell through to the browser's find, which Rune does not have);
    - otherwise open the bar, focus the field and select its text. This works even while another text field is focused.
  - **⌘G or Ctrl+G** while open → step +1; with ⇧ → −1.
  - **In the field:** `↵` → +1, `⇧↵` → −1, `Esc` → close. Esc is consumed so nothing else on the page also closes.
- **D3b-R59 Count text.** Shown only when the query is non-empty: "`{at+1} of {n}`", or "No results" when there are no matches. It is announced politely for accessibility.

### Toolbars and prefs

- **D3b-R60 Layout toggle.** A `SegmentedControl` labelled "Layout" with two options:
  - Unified, tooltip "Old and new lines in one column";
  - Split, tooltip "Old on the left, new on the right".

  Each option has an icon. Choosing one stores Prefs `layout`. The default when absent is **split**: anything other than `unified` reads as split.
- **D3b-R61 ChangesToolbar ("View" menu).**
  - The trigger is a Button with a sliders icon and the label "View", pressed while open. It opens a Popover aligned to the end.
  - The popover has a 2-column grid of rows:
    - **Layout**: `LayoutToggle`.
    - **Width**: Max, tooltip "Centred, as wide as a 100-column line"; Full, tooltip "As wide as the window". It stores Prefs `width` (`max` | `full`). The default is max: anything other than `full` reads as max.
    - **Changes**: Lines, tooltip "Whole lines, as git reports them"; Tokens, tooltip "Highlight the changed tokens inside lines, and find reformatted code". When `summary.formatting_only > 0`, the Tokens tooltip has "`. {n} formatting only`" appended. Choosing one calls `on_mode` (the page stores Prefs `changes` and reloads the diff with `changes=` in the URL). The default is tokens.
    - **Keys**: Off, tooltip "Text fields type as usual"; Vim, tooltip "Vim's normal mode in text fields, Esc to it. j and k move by the line on screen". It sets app-state `vim_keys` and stores Prefs `vim` = `true`, or removes the key (contracts §4.4, §8.3).

### FileList

- **D3b-R62 View.** Prefs `file-list-view`: `"list"` gives the list view; anything else, including absent, gives the tree view. Choosing writes `"list"` or `"tree"`. A `SegmentedControl` (sm, icon only) labelled "File list view" offers "Flat list" and "Folder tree".
- **D3b-R63 Filter.**
  - `filter = query.trim().to_lowercase()`.
  - `matching` = the files where `new_path` or `old_path` lowercased contains `filter`, in input order.
  - Typing replaces the query and clears `search_folded`.
  - `Esc` in the field (outside IME composition) clears the query and is consumed.
  - The clear button (×), aria "Clear file search", shows when the query is non-empty. It clears the query and refocuses the field.
  - While filtering, a status line shows "`Showing {m} of {n} files`".
- **D3b-R64 Rows.**
  - The header shows "`Files · {files.len()}`" (the total, not the matches), uppercase.
  - Empty states: "`No files match “{query}”.`" with the raw query in curly quotes, or "No changed files." when there is no filter.
  - **List view:** one row per matching file, with `name` and `dir` from `split_path(display_path)` and the `/` trimmed from the end of `dir`. Depth 0.
  - **Tree view:** `file_tree(matching)` (D3a: folders first, then files, alphabetical, single-child folders compacted to `a/b`).
    - A folder row has a chevron, the name, and `+adds −dels` at 70% opacity. Tooltip `node.path`, aria-expanded.
    - A folder is open unless its path is in `folds`. `folds` is `search_folded` while filtering and `folded` otherwise. Both are per visit and not persisted.
    - A click toggles the folder's membership in `folds`.
    - A file row in the tree shows `node.name` with an empty `dir`, at the tree depth.
  - **File row:** `StatusBadge`, the name (medium weight), a space, then `dir` (11 px faint, list view only), then `+{file.additions} −{file.deletions}`. The counts are the file totals, not `only`. Tooltip `display_path`.
  - A click calls `on_pick(file.id)`. The host scrolls the page to the file (R31) and records it as the jump target that the scroll spy (D1) prefers at the page end.
- **D3b-R65 Sticky folders.** Folder rows at depth < 3 stick at `depth × 28` px from the top of the list, with z-order `3 − depth`. A folder's sticky row lets go when its contents end.
  - While stuck, the row has square corners and a 1 px `line` bottom edge.
  - In the old app this was Chrome-only CSS (`scroll-state`). In Rust it is optional, and it is the first thing to drop.
- **D3b-R66 Current file.**
  - `current` is the scroll spy's file id (D1, line `HEADER + 88`). The current row gets `subtle` and a 2 px `accent` bar at the left edge, inset 6 px top and bottom, radius 1.
  - When `current` changes, scroll **only the list** so the row is visible: clear of `min(depth, 3) × 28` px of stuck folders at the top, and with no margin at the bottom. Scroll the minimum distance.
  - aria-current is "location".

### DiffRows, DiffSkeleton

- **D3b-R67 DiffRows.** `rows: [(line, index)]` draws each row in the unified style, but **wrapping** (`break-all`, `pre-wrap`).
  - The gutter has both numbers.
  - The code uses `tokens` and `spans` as R15 describes. Lines that are only GitHub's text have empty `tokens` and draw plain.
  - A 14 px mark slot shows a 2 px `ink-mark` line at 6 px from the right when `asked(index, line)` is true.
  - An asked row gets the picked wash and gutter colours.
  - A row is dimmed (opacity .38) when `dimmed(line)` is true.
  - The first asked row with `index == first` is keyed `"asked"`, so the host (D5 HunkExcerpt, D7 HunkPeek) can scroll it into view.
  - No interaction.
- **D3b-R68 DiffSkeleton.** Fixed shapes, so they never jump. It is wrapped in D1's `SidebarLayout` with the given `layout`, `sticky_top`, `panel_top` and `toolbar`, and has a11y status "Loading the diff", busy.
  - **Aside:** in a column with 10 px gaps and 16 px padding (x and top), a bone 10×48 (rounded full), then 6 rows (20 px high, 8 px gap). Each row has a 14 px square bone (rounded-sm) and a 10 px bar. The bar widths are 128, 160, 112, 144, 176 and 96 px.
  - **Rail:** 6 bones of 16 px (rounded-sm).
  - **Main:** a column with 16 px gaps, 8 px padding (x and top), 96 px bottom padding.
    - First a 44 px bar with a bottom border: bone 24×160 (rounded-lg) at the left, bone 24×96 at the right.
    - Then 3 file cards (rounded-2xl, `line` border, `surface`). Each has a 40 px header with a bottom border, 12 px padding and 10 px gaps, holding a 14 px bone and a 12 px path bone of 192, 256 and 160 px. The body has 4 px vertical padding.
    - Card line widths in percent (negative = removed): `[62,48,−75,−30,54,68,40,22,58]`, `[45,70,36,−60,28,52]`, `[55,34,66,47,−72,25,50,38]`.
    - Each line is 20 px high. Its background is `del` at 6% when negative; otherwise `add` at 6% when `j % 4 == 1`.
    - Each line has a 96 px number column (right-aligned, 12 px gap, 16 px right padding) holding two bones of 8×16, then a 10 px bar at `|w| × 0.8 %` of the remaining width.
  - **Bone (D2):** `line` fill with a sheen band (subtle at 50%, transparent at 40% and 60%, 100°). The sheen sweeps from +100vw to −100vw over 1.6 s ease-in-out, infinite. It is pinned to the window so every bone shines in step. It is static under reduced motion.

### Colour states (row renderer)

- **D3b-R69 Row colours.**
  - Gutter: `surface`, with a 1 px `line` right edge.
  - `add` rows: gutter `add-gutter`, numbers `add-number`, a 3 px solid `add` bar overlapping the gutter's right edge (right −1 px), and row tint `add-bg` when tinted.
  - `del` rows: the same with the `del-*` tokens; the bar is **dashed** (1 px on, 1 px off).
  - `novel` spans: `add-novel` / `del-novel`, radius `radius-sm − 1`.
  - Reformatted rows: gutter `add-quiet` / `del-quiet`, no bar, code at opacity .5.
  - Hover, unpicked only:
    - plain gutter `mix(fg 4%, surface)`, numbers `muted`;
    - add/del gutter `mix(fg 4%, gutter-bg)`, numbers keep the kind's number colour;
    - the row's empty marker slot shows the dotted line at .5 opacity.
  - Picked: the whole row gets an inset wash `ink-wash` over everything. Gutter `mix(fg 10%, surface)` with numbers `fg`; on add/del `mix(fg 8%, gutter-bg)`.
  - Added (to chat): the picked gutter colours, without the wash.
  - Cursor: gutter `mix(fg 16%, surface)` (add/del `mix(fg 14%, gutter-bg)`), numbers `fg`, and a 1 px `fg` line on the gutter's left edge.
- **D3b-R70 Split extras.** The old cell has a 1 px `line` right edge. Filler cells use 45° stripes from a 10 px tile with stops `subtle 0–12.5%`, `surface 12.5–50%`, `subtle 50–62.5%`, `surface 62.5–100%`. The tile is anchored to the list, so the stripes of stacked empty cells join up.
- **D3b-R71 Marker slot (`mk`).**
  - The slot is 14 px wide, with a 2 px line at 5 px from the right, running the row's full height.
    - On the first line it starts 3 px down, with top corners radius 1.
    - On the last line it ends 3 px up, with bottom corners radius 1.
  - Line colour by status:
    - unread `ink-mark`;
    - seen `ink-mark-seen`;
    - error `mix(del 60%, transparent)`;
    - live: `ink-mark-seen` with a moving highlight, a 40 px-period gradient (transparent → `ink` → transparent) that moves down 40 px per 1.1 s, linear, infinite.
  - Picked lines with no mark show the dotted line: a 2 px `ink-soft` dot every 5 px, phase-locked to the list so the dots run on unbroken across rows.
  - **Dot:** a 16 px hit area at top 2, right −2. Inside it is an 8 px circle with a 2 px `surface` ring.
    - unread or live fill: `ink`;
    - seen: `surface` fill with a 2 px `ink-mark` border;
    - error: `del` fill;
    - live pulse: the ring grows to 5 px `ink-soft` at 50%, 1.2 s ease-in-out, infinite.
    - Hover scales it to 1.35 over 120 ms.
- **D3b-R72 Review marks.**
  - **Hairline:** 1 px `ink-mark-seen` at 3 px from the gutter's left. It is inset 4 px top on the first line and 4 px bottom on the last.
  - **Bubble:**
    - Position and size: top 3, left 4, min-width 15, height 14, padding 0 4, radius 5/5/5/1.5 (squared bottom-left tail).
    - Fill `mix(fg 10%)`. Text: sans semibold 9.5 px, line height 14, tabular, letter-spacing −0.01em, `muted`.
    - Transitions: background and colour 150 ms ease; transform 100 ms ease-out. Pressed scale is .94.
    - Hover or open: `mix(fg 18%)`, text `fg`.
    - Resolved: transparent with an inset 1 px `mix(fg 14%)` ring, text `faint`.
    - Pending: a 5 px `ink` dot at top −2, right −2, with a 1.5 px ring in the gutter's colour.
  - **Draft button:** height 14, padding 0 3, the same radius, an inset 1 px `mix(fg 30%)` ring, fill = the gutter colour, sans semibold 9 px, `muted`. Hover: text `fg`, ring `mix(fg 55%)`. Pressed .94.

- **D3b-R73 Last copy from the diff** (old `editor.ts listenForCopies`; D5 uses it to paste copied diff code as a code block in that file's language).
  - Every copy whose selection starts in diff code (hunk rows and whole-file gap rows; the old test was "anchor inside `.twinkleplop`") records `DiffCopy{text, path}`. `text` is exactly what went to the clipboard (after the R16 tab restore). `path` is the owning file's `new_path` (old `section[data-path]`).
  - Record it from the code text's `selection_copy` hook. The same hook does the tab restore.
  - A copy that does not start in diff code clears it. Rune only calls our hook for our own elements, so every other copy path in the app (D5 transcript copy buttons, `tx.copy` callers, other `selection_copy` hooks) must call `clear_last_copy()`. Contract note 13.
  - Memory only, one per window.

- **D3b-R74 Version counter.** `DiffViewState.version` is incremented by `DiffViewState` methods (never by the host) whenever a file's `rows()` result or row height could change:
  - open/fold toggles, `reveal` opening a file, reviewed folds (R4, R5, R50);
  - whole-file on/off and a whole-file load finishing or failing (R18, R19);
  - `near`/`measured` changes under file-level virtualisation (R26);
  - a threads change seen by FileDiff (D5 bumps it through `DiffViewState::threads_changed()` when `list`, `drafts` or `adding` change, because `UnplacedThreads` and the mark slots can change row content);
  - (D7's review card open state only changes row drawing — the gutter hairline — so it goes through the row `memo` version, not this counter.)
  Row **state** that does not change the list (picked, cursor, hover, flash, find highlight) does not bump it; those go through each row's `memo` version (R27). Wrapping arithmetic; equality is all that matters.

## 7. UI

### FileDiff layout tree (dimensions in px)

```
section  key=anchor  [page-column: Narrow(unified)/Wide(split)]  radius-2xl, shadow-card
│  non-floating: border 1 line, bg surface, clip.  floating: no border; pb=radius-2xl when open
├─ header  sticky top 136|152|184, z10
│   non-floating: bg surface, shadow-strip, border-b line when open
│   floating: bg canvas + 16px canvas band above; inner bar: rounded-t-2xl (+b when closed), border line, bg surface, shadow-strip
│   └─ bar h40, px12, gap10, items-center, 13px
│       ├─ Button ghost sm icon 24, ml −4: chevron 14 (path "m4 6 4 4 4-4"), rotate −90° when closed, 150ms ease (.4,0,.2,1)
│       ├─ StatusBadge 16
│       ├─ path: mono 12.5, min-w 0, truncate
│       ├─ "formatting only": radius-md, bg mod@10%, px6 py2, 10.5 medium, mod
│       ├─ "{n}/{m}": 11 faint tabular
│       ├─ "also in" 11 faint + StepChip×n (gap 4)
│       └─ right group (ml-auto, gap 12)
│           Ask (Button ghost sm, h24 px10 11.5px) · count (ghost sm, bubble icon 12 "M3 3.5h10v7H7.5L4.5 13v-2.5H3z" + n)
│           whole toggle 24 round: hover subtle/fg; on: subtle/fg; off: muted; icon 14
│              off: "M3 8h10M8 5.5v-4M5.5 4 8 1.5 10.5 4M8 10.5v4M5.5 12 8 14.5 10.5 12"
│              on:  "M3 8h10M8 1.5v4M5.5 3 8 5.5 10.5 3M8 14.5v-4M5.5 13 8 10.5 10.5 13"
│           language 11 faint · "+a" add / "−d" del mono 11 tabular · ChangeBar
│           View file 24 round muted, hover subtle/fg, icon "M9.5 2.5h4v4M13.5 2.5 9 7M6.5 13.5h-4v-4M2.5 13.5 7 9"
│           Reviewed: h24, gap 6, 11.5 muted, checkbox 14 accent=add
├─ body (open)   floating: border 1 line (no top), rounded-b-2xl, bg surface, clip, mb −radius-2xl
│   message: px16 py24 center 12px muted
│   whole error banner: border-b line, px16 py8, 12px muted
│   per hunk: gap rows · notes · hunk top · rows
│     note: border-l 2 accent, bg accent@6%, px16 py10, 12.5px leading 1.625, gap 10; icon 14 accent mt2
│            (circle r6 + "M8 7.5v3.5M8 5v.01"); border-t line if h>0 or lead
│     hunk top: h28 bg subtle mono 11.5 muted, border-t line if h>0;
│            "@@ …" accent@80%, pl 116 (unified) | 68 (split); section: pl12 pr24, truncate, pre
│     unified row (h20): gutter 96 [marks, old w48 pr8, new w48 pr8 right-aligned 11 faint tabular]
│            │ code pl12 pr32 pre │ slot 14 (sticky right)
│     split row: 2 equal cols; cell: gutter 48 pr8 │ code pl12 pr16 wrap │ slot 14
│   UnplacedThreads (D7)
├─ (ReviewCard: D7, app level, anchored at the bubble key `rv:<id>`)
└─ offer popup at (top,left) page coords, gap 4
    button: h26, radius full, border line, bg surface, pl10 pr8, 12px medium fg, shadow-float, hover border muted
            label + kbd mono 10.5 faint
gap rows: unified: gutter 96 (border-r line, bg surface, 11 faint) | code pl12 pr32 pre (no slot)
          split: per side gutter 48 pr8 (border-r line, bg surface) | code pl12 pr16 wrap; old cell border-r line
```

Tokens used:
- colours: `canvas`, `surface`, `subtle`, `line`, `fg`, `muted`, `faint`, `accent`, `add`, `del`, `mod`, `ink`, `ink-soft`, `ink-wash`, `ink-mark`, `ink-mark-seen`, `add-bg`, `del-bg`, `add-gutter`, `del-gutter`, `add-number`, `del-number`, `add-quiet`, `del-quiet`, `add-novel`, `del-novel`, plus the per-`TokenType` syntax styles `t().token(ty)` (D2 §3.1);
- shadows: `card`, `strip`, `float`;
- radii: `radius-sm`, `radius-md`, `radius-lg`, `radius-2xl`;
- fonts: `font-mono`, `font-sans`.

Values are in `20-visual.md`.

### FindBar

The bar is placed at the right edge of the view toolbar's page column, 8 px below it (absolute, z 20). It is a 36 px pill with a 1 px `line` border, `surface` fill and `float` shadow, padded 14 px left and 4 px right, with 2 px gaps.

Contents:
- the field: 208 px wide, 12.5 px `fg`, placeholder "Find in the diffs" in `faint`, also its accessible label; no spellcheck;
- the count: min-width 64, right-aligned, 11 px `faint`, tabular, 4 px right margin;
- three ghost sm icon buttons (24 px, icon 14):
  - "Previous match", tooltip "Previous match  ⇧↵" (two spaces), path `m4 10 4-4 4 4`;
  - "Next match", tooltip "Next match  ↵", path `m4 6 4 4 4-4`;
  - "Close", tooltip "Close  esc", path `m4.5 4.5 7 7m0-7-7 7`.

Previous and Next are disabled when there are no matches.

### FileList

- **Header row:** px 16, pt 12, pb 4. The label is 10.5 px medium, wide tracking, uppercase, `faint`. It sits beside the sm segmented control with icons 12 px:
  - list icon: `M3 4h10M3 8h10M3 12h10`;
  - tree icon: `M3 3.5h5M6 8h7M6 12.5h7M4.5 3.5v9H6M4.5 8H6`.
- **Search block:** px 12, pt 4, pb 8.
  - The field is 32 px high, fully rounded, with a 1 px `line` border (`muted` when focused) on `canvas`, px 10 and gap 8.
  - It starts with a magnifier icon (12 px, circle r4 at 7,7 plus `m10 10 3 3`), then the input (12 px `fg`, placeholder "Find file…", accessible label "Find a changed file by name or path"), then the clear button (ghost xs icon 20, × path `m4 4 8 8M12 4l-8 8`).
  - The status line has 4 px x and 6 px top padding, 10.5 px `faint`.
- **List (scrolls):** px 8, pb 8, 1 px gaps, accessible label "Changed files". The empty message is px 12, py 20, 12 px `muted`.
- **Folder row:**
  - 28 px high, radius `radius-2xl − 8`, `sidebar` fill, pr 8, pl `8 + depth×12`, 12.5 px `muted`.
  - Hover: `subtle` fill and `fg` text.
  - The chevron is 12 px `faint` and rotates −90° when folded.
  - The stats are mono 10.5 px.
- **File row:**
  - The same radius, py 6, pr 8, pl `8 + depth×12`, gap 8, 12.5 px.
  - Hover is `subtle`; the current row is `subtle` with the accent bar.
  - The stats are mono 10.5 tabular.

### ChangesToolbar

- The trigger is a Button md (28 px) with a 14 px icon: `M2.5 4.5h6M11.5 4.5h2M2.5 11.5h2M7.5 11.5h6` plus circles r1.5 at (10,4.5) and (6,11.5).
- The popover has radius-2xl, a 1 px `line` border, `surface`, 12 px padding and the `float` shadow.
- The grid has auto/auto columns, 16 px column gap and 8 px row gap. Labels are 11.5 px `muted`.
- LayoutToggle icons (14 px): a rect at 2,3 sized 12×10 with r2, plus `M8 3v10` for split or `M4.5 6.5h7M4.5 9.5h7` for unified.

### Interaction states and animations

| Thing | Timing |
|---|---|
| Fold chevron | rotate, 150 ms |
| Whole-file button pulse | 2 s loop |
| Live marker run | 1.1 s linear loop |
| Live dot pulse | 1.2 s loop |
| Dot hover scale | 120 ms |
| Review bubble | 150 ms colour, 100 ms press |
| Flash | 900 ms ease-out |
| Skeleton sheen | 1.6 s loop |

Under reduced motion, the loops stop. No other transitions.

### Focus and keyboard summary

| Key | Where | Action |
|---|---|---|
| ⌘F / Ctrl+F | page (FindBar mounted) | open find, focus and select the field |
| ⌘G / ⇧⌘G | page, find open | next / previous match |
| ↵ / ⇧↵ | find field | next / previous |
| Esc | find field | close find (consumed) |
| Esc | file filter | clear the filter (consumed) |
| a / A / c / Esc | offer shown | ask, ask in new chat, comment (PR), dismiss (R44) |
| click / shift-click / drag | line-number gutter | pick lines (R37) |

The FileDiff buttons are focusable and use the D2 focus ring. Rows themselves are not focusable; D5's keyboard cursor moves through `RowIndex`.

## 8. Persistence

| Key (Prefs) | Old store | Values | Default |
|---|---|---|---|
| `layout` | cookie | `unified` \| `split` | split |
| `width` | cookie | `max` \| `full` | max |
| `changes` | cookie (+ URL `changes=`) | `lines` \| `tokens` | tokens |
| `vim` | localStorage | `bool` `true` or absent (contracts §8.3; old LS `"on"`) | off |
| `file-folds` | localStorage | JSON `[["{scope}\n{path}", bool], …]`, oldest first, ≤ 1000 | `[]` |
| `file-list-view` | localStorage | `"list"` \| `"tree"` | tree |

Fold scopes:
- full diff: the repo path (`data.repo`);
- guide step: `"{guideKey}:{section.id}"`.

Nothing else here is persisted. The FileList folds, `show_whole` and the find query are per visit.

## 9. Golden tests

From `find.svelte.test.ts`, `occurrences(text, query)`:

| text | query | expected |
|---|---|---|
| `Foo foo FOO` | `foo` | `[0, 4, 8]` |
| `Foo foo FOO` | `Foo` | `[0]` |
| `aaaa` | `aa` | `[0, 2]` |
| `abc` | `` | `[]` |

These cases are not from source tests. They are derived from the code and should be added to the Rust suite:

- **`split_path`:**
  - `src/lib/a.ts` → (`src/lib/`, `a.ts`)
  - `README.md` → (``, `README.md`)
- **`is_generated`:**
  - true: `pnpm-lock.yaml`, `web/package-lock.json`, `bun.lockb`, `bun.lock`, `Cargo.lock`, `go.sum`
  - false: `mypnpm-lock.yaml`, `Cargo.lock.bak`
- **Folds:**
  - `store_open(s, p, false, true)` then `stored_open(s, p)` → `Some(false)`.
  - Then `store_open(s, p, true, true)` → `None`, and the key is gone.
  - After 1001 distinct stores that each differ from the default, the first is evicted.
- **`shown_keys` (unified):** for the hunk `[ctx, del, add]` id `h`:
  - span `{h, 0..2, side None}` → `["h:0","h:1","h:2"]`.
  - In split: `["h:0:new","h:2:new"]`, because the side is inferred as new and the del line is skipped.
  - Only the del line `{h,1..1}` in split → `["h:1:old"]`.
- **Mark merge:**
  - thread A (unread) covers h:0–1 and thread B (live) covers h:1–2 → h:1 has `status Live, first true, last true, dot B`.
  - With A live and B seen → h:1 is Live.
- **`page_column`:**
  - avail 1000, cap 960, no panels → free 40, slack 16, gutter 8, width 984, margin 8.
  - avail 2000, cap 960 → free 1040, slack 1040, gutter 128, width 960, margin 520.
  - cap Full → width = avail, margin 0.
- **Estimate:** an open unified file with hunks of 3 and 5 lines → `42 + (28+60) + (28+100) = 258`. Closed → 42.
- **Offer position:** box `[100, 900]`, under `{bottom: 300, right: 500}`, ask only → top 304 (+scroll), left `max(108, min(460, 760)) = 460`.
- **`expand_tabs`:** `"\tx"` with span `[1,2]` → `"        x"`, span `[8,9]`; `"ab\tc"` → `"ab      c"` (to column 8).

## 10. Rune mapping and gaps

**Decision: build our own FileDiff. Do not host it in rune-kit `DiffView`.** `DiffView` has its own parse and model (`diff::parse`, its own `FileDiff`), its own folds (between hunks, only with `from_texts`) and its own comment affordance. Our port needs:

- our hunk ids (persisted in threads and guides);
- the token `spans` and reformatted lines from our engine, and D3a's highlighting;
- three kinds of gutter and edge marks with exact drawings;
- drag picking in the gutter with shift-extend;
- the offer popup;
- guide notes between hunks;
- `only` subsets;
- whole-file gaps fetched from git;
- the floating card and stuck-header geometry;
- the split filler and per-hunk horizontal scroll.

Bending `DiffView` to all of that would mean forking it. **Do** read `crates/rune-kit/src/diff/` first and copy its techniques: sticky file headers inside a virtual list, both split sides in one virtual row (no scroll sync), copying one side, and `scroll_to_line`.

| Need | Rune piece | Gap or approach |
|---|---|---|
| Page virtualisation | `virtual_rows` + `growth` + `memo` | Flatten all files (R27). Replaces `lazy.ts` / `LazyBlock` (D1) for diffs. |
| Sticky file header | `on_visible_rows` + overlay header `.absolute(..)` (DiffView pattern) | `sticky_top` doesn't survive in `virtual_rows`. Overlay chosen (R30). No push-out animation. |
| Horizontal scroll with a pinned gutter and slot | viewport `scroll_xy()` + list `min_w` + `sticky_left(0)` (DiffView pattern) | One shared offset for the page (R24 option A). Per-hunk `Live` offset is option B, UNVERIFIED. |
| Syntax colours + novel + find highlights | `rich(text, Vec<Span>)` (colour, bg, bg_pad) | Rounded `bg` corners for novel spans are UNVERIFIED; square is acceptable. |
| 8-column tabs | Rune mono stops are hard-coded at 4 (`text.rs mono_tab_stops`) | `expand_tabs` with offset remap (R16). `selection_copy` restores the tabs on copy. Optionally file an upstream issue for `TextStyle::tab_width`. |
| colour-mix | none | D2's `mix_oklab` / `alpha`, precomputed at theme load. |
| Dashed bar, dotted marker, filler stripes, live gradient | quads, `linear_gradient` | Dashed and dotted: stacks of 1–2 px rects per row. Stripes: a 10 px `Pixels` tile if image repeat exists (UNVERIFIED), else draw diagonal lines in a clipped `canvas`. Live run: animate a gradient's offset with `Live` + `tx.wake_after`. |
| Text selection → span (offer) | `tx.text_selection()` (keys + byte ranges), `on_selection_change`, `selection_group`, `selection_copy`, `uncopied` | Native read-back is enough for the offer (R40). It drops when rows unmount, so ask picking keeps its own line model (R38). |
| Element under the pointer during a drag | `tx.element_at(..)` or `cx.layout(key)` | `row_at` via `tx.element_at` on the line-row keys, falling back to the committed rects (R37). |
| Hover dots on the marker slot when the gutter is hovered | `.hover_group()` + `group_opacity` | Render-side, no re-run. |
| Offer popup, review card anchor | `El::anchored(key, ..)`, `.absolute` | Anchor to the row key. Offset per R41. |
| Peek timer 300 ms | `tx.wake_after` | |
| Find highlight API | n/a | Plain spans (R57). |
| FileList sticky folders | `.sticky_top` | The stuck styling (R65) is optional. |
| Tooltips | `.help(..)` | |
| Popover / segmented / buttons | D2 wrappers over rune-kit | |

## 11. Work packages

| WP | Content | ~LOC | Depends on |
|---|---|---|---|
| **D3b-WP1** Core model | Includes these tests (§9): `folds.rs`, `column::page_column`, `expand_tabs`, `model.rs` (RowItem flattening for both layouts, widths, estimates, `shown_keys`, the mark and draft-mark maps, RowAddr mapping, split-row ↔ index) | 900 | C types/Prefs; D3a `split_rows`/`widest`/`tinted`/`line_stats` |
| **D3b-WP2** Row renderer | Unified, split and gap rows, fillers, hunk tops, notes, messages, the colour states of R69–R72, token + novel + find spans, flash, the marker slot/dot/review bubble/draft drawings, per-hunk h-scroll | 1300 | WP1; D2 tokens/mix; D3a token runs |
| **D3b-WP3** FileDiff container | Header (R6), open state + keep-header, whole-file load + R20, overlay sticky header + `on_visible_rows` top-file tracking (R30), page-wide horizontal scroll with pinned chrome (R24 A), floating geometry, `rows()`/`build_row()`/`build()`, find source + reveal, review-mark/UnplacedThreads slots | 1200 | WP2; D1 virtual host; D7 components (stubs OK) |
| **D3b-WP4** Selection layer | Gutter drag + shift-extend, `row_at`, `selected_span` over `tx.text_selection()`, `selection_copy` tab restore + `last_copy` (R73), card rects, offer popup + keys + dismissal, peek timer, the `RowIndex` impl for D5 | 900 | WP3; D5 `Threads` |
| **D3b-WP5** FileList | Views, filter, tree folds, sticky folders, current reveal, `on_pick` | 500 | WP1; D3a `file_tree`; D2 controls |
| **D3b-WP6** Find | all of `find.rs` (04 §10 G4): `occurrences` + `search` ordering + `step` math (with their §9 goldens), `FindState` re-search rules, FindBar UI, keys, `go`/`step`/`show`, `sources_version` contract with hosts | 400 | WP1, WP3 |
| **D3b-WP7** Toolbars, skeleton, DiffRows | ChangesToolbar, LayoutToggle, prefs writes, DiffSkeleton, DiffRows | 500 | D2 controls; D1 SidebarLayout; WP2 (shared row drawing) |

WP1 starts first. WP5 and the toolbar and skeleton parts of WP7 can run alongside WP1 against its interfaces. WP2 follows WP1. WP3 follows WP2. WP4 and WP6 run in parallel after WP3.

## 12. Contract notes and open questions

1. **Resolved with D3a: no HTML in Rust.** D3a gives `DiffLine.tokens: Vec<LineToken{start, end, ty}>` (byte offsets, sorted, non-overlapping, empty without a grammar) and `WholeFile{text, tokens}`. `gaps_of` fills the context lines' tokens. `spans` stay as byte ranges and may be zero-width. FileDiff composes tokens + spans + find into `rich()` spans. C must carry `LineToken` and `TokenType` in contracts, since D2 maps `TokenType` to colours.
2. **`Width` (`max` | `full`): resolved.** Contracts §3.1 defines it next to `Layout`.
3. **File versioning: resolved** (contracts §3.1). Hosts pass `Arc<Vec<DiffFile>>` + index + `files_version`; per-file caches key on `(files_version, file.id)`.
4. **`Step` (StepChip): resolved.** Contracts' `StepChip` (guide.rs); D4 builds the values.
5. **`Threads` surface used by FileDiff** (D5 must keep it): `list`, `in_`, `status`, `cursor`, `draft`, `drafts`, `adding`, `review`, `replying`, `peek`, `select`, `select_whole(path, section, at_key)`, `set_intent`, `open_lens`, `reopen`. `select_whole`'s `at` is now an element **key** (`ask-{anchor}`), not a DOM id.
6. **D5's `ask/rows.ts` is replaced by D3b's `RowIndex`.** `startCursor`'s "COVERED = HEADER + 92 = 184 px" and the visible filter stay in D5 and use `row_rect()`. `moveCursor` should walk `rows(side)`, which is the model order of rows in open files. That matches the old DOM order of rendered rows within the viewport, and it no longer stops at unrendered blocks. `selectedSpan` moves into D3b (R40).
7. **D7's `jump.ts`** uses `reveal` (D5), then opens D7's own card on the `rv:<id>` marker (D7-R59a), else `scroll_to_file(thread.path)`.
8. **`page_column`** (R23) is used by D1's view toolbar and SidebarLayout as well. D3b provides it, and D1 should consume it rather than duplicate it. D1's `diffWidth` (`CHROME` 156 unified / 182 split) must stay consistent with §7.
9. **`vim.svelte.ts`: resolved** (contracts §4.4). App-state `vim_keys: bool` read from the `vim` pref at start; ChangesToolbar writes both, D5's Editor reads it.
10. **Open: native find fallback.** A second ⌘F in the field used to open the browser's find, for non-code text. Rune has none, so this spec makes it a no-op. Confirm.
11. **Resolved (Rune answers):** native selection read-back exists, so WP4 has no own-selection fallback. `sticky_top` → overlay header (R30). Tabs → `expand_tabs` + `selection_copy`. Horizontal scroll → one shared offset (R24 option A), with per-hunk `Live` kept as UNVERIFIED option B.
12. **D1 host contract.** The files-page host (D1) and the guide host (D4) own the `scroll_xy` viewport, the `on_visible_rows` callback and the overlay slot. They must call FileDiff's header builder for the overlay and pass `content_width` (R24) to the list's `min_w`. Resolved: no `page_rows` helper; each host concatenates `FileDiff::rows` and takes the max `content_width` (D1-R131..R138).
13. **`last_copy` reset.** In the old app every `copy` event on the page reset or replaced the record. In Rune, other copy paths must call `DiffViewState::clear_last_copy()` explicitly (D5's transcript and suggestion copy buttons at least), or paste-as-code can match a stale diff copy.
14. **Renamed to D5's names:** `rows_in_order` → `rows` (returns `RowRef` with `kind`), `row_of` → `row`, `rect` → `row_rect(hunk, index, side)`, `scroll_to` → `scroll_row`, `scroll_to_path` → `scroll_to_file`, `split_partner` now returns the index. Added: `is_split`, `card_rect`, `card_rect_of`, `card_header_bottom`, `selected_span(within)`, `last_copy` / `clear_last_copy` (R73). `flash` takes only the span.
