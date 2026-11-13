# 90 — Rune platform notes

Source: https://github.com/anomalyco/rune. Read at `dev` @ `bca4713` (2026-11-07). Quotes are from
`README.md`, `crates/rune/README.md` (the main API doc, ~2.8k lines), `crates/rune-kit/README.md`,
`PLAN.md`, `examples/` and `crates/*/src`. "UNVERIFIED" means I did not find it in source or docs, or
found it only in planning notes. Nothing was built or run.

## 1. What it is

- **What it is:** a native, GPU-rendered Rust UI framework from Anomaly, the team behind OpenCode. Its stated
  flagship goal is to recreate OpenCode Desktop, which is Electron with a Solid UI. That target is very close to
  our app: a coding-agent UI with a transcript, markdown, a composer, a diff view and a sidebar.
- **Stack:** winit 0.30.13 for windowing, wgpu ~30 for the GPU, plus Rune's own native Metal backend, which is the
  default on macOS (`metal-backend` feature). Layout is Taffy 0.15. Text uses Parley 0.12 and swash, with its own
  glyph atlas that matches CoreText and DirectWrite. AccessKit provides accessibility. Rendering is one instanced
  "uber-quad" draw per frame. Animation uses analytic springs (`rune-motion`).
- **Platforms:**
  - macOS is the most complete.
  - Windows and Linux (X11 and Wayland) are claimed first-class.
  - The web (WebGPU, optional WebGL2) is "experimental M5".
  - iOS is milestone M6. Some code paths mention it, but treat iOS as not ready.
  - CI only runs on ubuntu, and only for the docs site. **UNVERIFIED:** how stable Windows and Linux are in practice.
- **Maturity:**
  - `version = "0.0.1"`, with no releases and no crates.io publish. The README says "Rune is pre-release. Pin a rev
    of `dev`; `dev` is never rewritten."
  - The repo was created 2026-10-22, so it is about two weeks old, and has about 3.1k stars.
  - Changes are very frequent, and the CHANGELOG is 285 KB of entries that move output.
  - "We don't take pull requests". You file issues instead.
  - It pins toolchain `1.99.1` and uses edition 2024. **UNVERIFIED:** the MSRV for downstream apps.
- **License:** MIT (© Anomaly).
- **Workspace crates we care about:**
  - `rune`: the core.
  - `rune-kit`: components. Features `markdown` and `mermaid`.
  - `rune-motion`.
  - `themes/opencode` (`rune-theme-opencode`): the OpenCode theme, fonts and icons, usable as a reference theme.
  - `rune-mac`: macOS relaunch and frame-restore helpers.
  - `procwatch`.

```toml
rune     = { git = "https://github.com/anomalyco/rune", rev = "bca47138e9c31a7870a79272ee2523b592b1248d", features = ["native-file-dialog"] }
rune-kit = { git = "https://github.com/anomalyco/rune", rev = "bca47138e9c31a7870a79272ee2523b592b1248d", features = ["markdown"] }
```

**Default features of `rune`:** `accessibility`, `dbus`, `embedded-fonts`, `metal-backend`, `ogg-audio` and `svg`.

**Opt-in features:** `native-file-dialog` (rfd on macOS and Windows, XDG portal on Linux) and `hot` (subsecond
hot-patching).

## 2. App, window, event loop

### Minimal app

From `examples/hello`. `view` and `init` are plain `fn` pointers, and there is one state type `S` per window:

```rust
use rune::{AppSpec, Cx, El, col, el, text, tok::{self, motion, type_}};
#[derive(Default)] struct State { on: bool }

fn view(s: &State, _: &mut Cx<State>) -> El {
    let t = tok::theme(true);
    let switch = el().key("switch").role("switch").label("Lights").checked(s.on).focusable(true)
        .size(38.0, 22.0).radius(11.0).fill(if s.on { tok::accent(0, true) } else { t.control_off })
        .motion(motion::SNAPPY).on_press(|s: &mut State| s.on = !s.on);
    col().w_full().h_full().center().gap(16.0).fill(t.bg).child(text("Lights")).child(switch)
}
fn main() {
    rune::run(AppSpec::<State> { ..AppSpec::new("Hello", (320.0, 200.0), State::default, view) });
}
```

### `AppSpec<S>` fields

`AppSpec<S>` is in `crates/rune/src/tooling.rs`. Its fields are:

| Field | Meaning |
| --- | --- |
| `title` | Window title |
| `size` | Initial window size |
| `min_size` | Smallest window; default 420×400 |
| `init` | `fn() -> S` |
| `view` | `fn(&S, &mut Cx<S>) -> El` |
| `scenes` | Named states for headless snapshots |
| `fonts` | `&[&[u8]]` of font files |
| `families` | `(ui, mono)` family names, as CSS lists |
| `setup` | `fn(&mut S, Waker)`, called once |
| `poll` | `fn(&mut S, f64, &mut Tx) -> bool`, called before every frame |
| `on_key` | `fn(&mut S, &KeyEvent, &mut Tx) -> bool` |

Build the struct with `..AppSpec::new(..)`, because new fields are added through builders.

### `rune::App` builder

`rune::App` covers lifetime and chrome:

```rust
let app = rune::App::new(spec)
    .init(move || Ui::new(host))       // closure-based init (captures allowed here)
    .keep_running().on_close(|s, tx| ..).standard_menus()
    .chrome(Chrome { full_size_content: true, traffic_lights: Some((16.0, 17.0)), drag_regions: true })
    .titlebar(Titlebar::new(48.0))     // app-drawn titlebar; Windows gets Rune-drawn caption buttons
    .modifier_keys();                  // needed for Shift-click in DiffView
let handle = app.handle();             // AppHandle<S>: Clone + Send + Sync
std::thread::spawn(move || handle.update(|s, tx| { /* runs on UI thread, commits next frame */ }));
app.run();
```

### Event loop

- There is one winit loop on the main thread.
- Handlers are queued and run between frames with `&mut S`. The view then re-runs, and the retained keyed tree
  is diffed.
- `poll` runs before each frame. Return `true` only when visible state changed. An idle window draws nothing.
- `tx.wake_after(Duration)` schedules a poll.
- `on_ready` (per native window creation) is where slow startup work goes.
- Call `rune::prewarm_gpu()` first in `main`.

### Multiple windows

- `run_windows(|displays| Vec<WindowSpec<S>>)` gives independent trees on one loop, sharing one GPU device.
- `App::window(WindowSpec)` adds a titled window with its **own state type**:

  ```rust
  let (settings, settings_window) = app.window(rune::WindowSpec::new("settings", settings_spec).options(hidden));
  settings.update(|ui: &mut SettingsUi, _| ui.load());
  settings_window.open();
  ```

- Other window features:
  - Overlays (HUDs) via `App::overlay`.
  - `WindowOptions` covers min and max size, resizable, borderless, always_on_top and transparent.
  - `tx.resize_window`, `tx.center_window`, `tx.set_title` and `tx.toggle_maximized`.
  - `.window_drag()` drag regions.

### Menus

- **The native menu bar (`App::menu_item`, `handle.set_menu`) is macOS only.** On Windows and Linux it returns
  `MenuError::Unsupported`:

  ```rust
  App::new(spec)
      .menu_item(MenuItem::new("New Window", new_window).menu("File").key_equivalent("cmd+n".parse()?))
      .menu_item(MenuItem::separator().menu("File"))
      .menu_item(MenuItem::new("Preferences", prefs).menu("Tools"));
  // actions are fn(&mut S, &mut Tx)
  ```

  `standard_menus()` adds Edit (undo, redo, cut, copy, paste, select all) and Window (minimize, close) on macOS.
  There is no Quit; winit's default app menu provides it.
- **Native popup and context menus (`tx.popup_menu`) work on macOS and Windows.** Elsewhere
  `popup_menu_supported()` is false and `on_pick` gets `None`, so you need an in-app fallback. rune-kit's
  `context_menu(..)` / `Menu` is a drawn, cross-platform menu.

  ```rust
  .on_secondary_press(|_: &mut S, press, tx: &mut Tx| {
      let menu = PopupMenu::new().item(PopupItem::new("copy", "Copy").key_equivalent("cmd+c".parse().unwrap()))
          .separator().submenu("Share", PopupMenu::new().item(PopupItem::new("mail", "Mail")));
      tx.popup_menu(menu, press, |s: &mut S, picked, _| { /* Option<id> */ });
  })
  ```

### Native dialogs

- File, save and folder dialogs need the `native-file-dialog` feature and are asked for from a handler. There is
  one dialog at a time, and the result arrives on a later frame:

  ```rust
  .on_press_tx(|_: &mut App, tx: &mut Tx| {
      tx.open_folder(FileDialogOptions { title: "Open repository".into(), ..Default::default() },
          |s: &mut App, result, _tx| if let Ok(Some(path)) = result { s.open_repo(path) });
  })
  // also tx.open_file(opts.filter("JSON", &["json"]), cb), tx.save_file(opts, cb)
  ```

- Other dialogs:
  - **No native alert or message-box API was found** (grep for NSAlert and MessageBox: nothing).
  - Use rune-kit `Dialog` (an in-app modal with a focus trap, Escape and inert background).
  - Or use `rfd::MessageDialog` directly. **UNVERIFIED:** whether rfd works alongside Rune's loop.

### Clipboard

- **Writing:** `tx.copy(text)`, `tx.copy_rich(ClipboardContent::new(..).with_html(..))` and
  `tx.copy_secret(text, ttl)`.
- **Reading:** `tx.read_clipboard(|s, content, tx| ..)`, `.on_paste(..)` / `.on_paste_content(..)` on the root, and
  `.on_input_paste` on fields.
- **Images:** pasting an image gives PNG bytes (`content.image()`). Copying images is not supported yet.
- **Formats:** plain text, HTML and RTF (RTF on macOS). arboard is used underneath on Windows and Linux.

### Drag and drop

- **Dropping files in:** `.on_drop_files(|s, files: &[PathBuf], tx| ..)` with `.accepts_extensions(..)`,
  `.on_drop_hover` and `tx.drop_point()`. This works on macOS, Windows and X11. **It does not work on Wayland**
  (a winit 0.30 limitation).
- **Dragging out to other apps:** `.drag_out(|s| Some(DragItem::new().file(path)))`, **macOS only**.
- **Drag inside the app:** `.on_drag(|s, drag, tx| ..)` with a per-gesture scratch value. rune-kit has drag to
  reorder (`SidebarRow::reorder`, and the tab strip reorders and tears out).

### Other platform features

- `rune::prefs::Prefs` stores settings as JSON in the config dir.
- `rune::dirs::AppDirs` gives the config, data, cache, state and logs folders.
- `El::open_url` / `tx.open_url` open links.
- Global shortcuts: `App::global_shortcut("cmd+shift+space", ..)`.
- Tray icons work on Windows and Linux only (**not macOS yet**).
- `App::on_open_url` handles `myapp://` deep links on macOS.

## 3. View model, state and reactivity

### Model

- There is a single app state struct per window, `S`. The view is a pure function
  `fn(&S, &mut Cx<S>) -> El`, and it builds the **whole** tree each time.
- The runtime keeps a retained, keyed scene and diffs targets. Changed properties animate on springs.
- There are no signals or observables. **Any handler, or `poll` returning true, re-runs the entire view.**
- `.key("id")` gives an element identity across commits. Keys form one namespace, so use paths or prefixes.

### Event handlers

Handlers are `'static` closures that receive `&mut S`, with no captured borrows:

- `.on_press(|s: &mut S| ..)`
- `.on_press_tx(|s, tx| ..)`
- `.on_drag(..)`
- `.on_secondary_press(..)`
- `.on_double_press(..)`
- `.on_key(..)`
- `.on_edit(|s| &mut s.field)`, which binds a `TextEdit`

### `Tx` (inside handlers)

`Tx` is the side-effect channel. It covers:

- motion (`tx.motion(spring)`, `tx.instant()`, `tx.settle()`)
- scrolling (`scroll_into_view`, `scroll_to`, `scroll_to_bottom`, `scroll_page`, `scroll_center`)
- the clipboard
- dialogs and menus
- `wake_after`
- `quit` and `close_window`
- focus (`blur`, `focused()`)
- `live_only()`, which skips the re-run when only live values changed

### `Cx` (inside the view)

`Cx` gives `cx.system_dark()`, `cx.layout_size(key)` / `cx.layout(key)` (layout read back on the commit's re-run),
`cx.chrome_insets()` and `cx.titlebar_inset()`.

### Cost control

- `memo(id, version, || el)` skips rebuilding a subtree while `version` (any `Hash`) is unchanged.
- `virtual_rows` builds only the mounted rows.
- Hover styling with `.hover(color)` / `.hover_group()` / `.group_opacity(..)` happens render-side and needs no
  re-run.
- `Live<T>` values (`f32`, `[f32; 2]`, `[f32; 4]`, `Color`) can be set from any thread. They drive `live_opacity`,
  `live_offset`, `live_scale`, `live_fill` and `live_rect` without re-running the view.
- `LiveText` does the same for a single-line label.
- `Pixels` is an RGBA image set from any thread.

### Background work and getting results back to the UI thread

**Pattern 1: `setup` waker plus `poll`.** This is the generic pattern:

```rust
// AppSpec { setup: Some(setup), poll: Some(poll), .. }
fn setup(s: &mut S, wake: rune::Waker) {            // Waker = Arc<dyn Fn() + Send + Sync>
    let (tx, rx) = std::sync::mpsc::channel(); s.rx = Some(rx);
    std::thread::spawn(move || { for ev in agent_events() { tx.send(ev).ok(); wake(); } });
}
fn poll(s: &mut S, _t: f64, _tx: &mut Tx) -> bool {
    let mut changed = false;
    while let Ok(ev) = s.rx.as_ref().unwrap().try_recv() { s.apply(ev); changed = true; }
    changed
}
```

**Pattern 2: `AppHandle::update(|s, tx| ..)`.** Call it from any thread. It is queued, runs on the UI thread and
commits next frame. This is the simplest way to stream agent output.

**Pattern 3: `rune::Latest<T>`.** Latest-wins requests on a pool of up to four workers, with optional debounce.
Good for fuzzy file search and path completion:

```rust
results: Latest::default().debounce(Duration::from_millis(60)),   // init
s.results.set_waker(waker);                                       // setup
s.results.request(query.clone(), |q| index.search(&q));           // handler
let Some(hits) = s.results.take() else { return false }; s.hits = hits; true   // poll
```

**Async runtimes:** there is no built-in async executor for app code. tokio appears only internally on Linux, for
D-Bus. Run your own tokio runtime on a background thread and use pattern 1 or 2. Never block the main thread:
debug builds warn when a handler or `poll` waits 8 ms or more.

## 4. Layout and styling

### Layout

- Layout is Taffy flexbox: `row()`, `col()`, `el()`, `.gap`, `.padding`/`px`/`py`/`pt`..., `.grow(g)` (=`flex: g 1 0`),
  `.shrink()`, `.w`/`.h`/`.w_full`/`.h_full`/`.min_h`/`.max_w`, `.items_center`, `.justify_between`, `.flex_wrap`
  and `.center()`.
- `.absolute(x, y)` positions an element absolutely.
- `.equal_columns(n)` / `.grid_cell(col)` give a simple equal-column grid. A general CSS grid API is **not
  exposed**, although the Taffy grid feature is compiled in. **UNVERIFIED** beyond `equal_columns`.
- Known traps (from the README):
  - A grown scroll viewport inside an auto-height column collapses to 0. Bound an ancestor's height.
  - Nested flex columns need `.min_h(0.0)` to let the inner scroll work.
  - `.virtualize` requires `.growth(GrowthSpec)` on the same element, and that element must be the first child of
    the scroll viewport.
- Overlays: `El::anchored(key, ..)` (popovers that flip and shift), `.above()`, `.modal(click_outside, close)` and
  `.raise()`.

### Styling

| Property | API |
| --- | --- |
| Fill | `.fill(Color)` |
| Gradients | `.gradient(top, bottom)`, `.linear_gradient(angle, stops)`, `.radial_gradient(..)` |
| Radius | `.radius(r)`, per-corner `.corners(..)`, `.continuous_corners()` |
| Borders | `.border(w, color)`, `.border_dash(..)`, `.border_gradient(..)`, `.outline(..)` |
| Shadows | `.shadow(y, blur, color)`, `.box_shadow(Shadow)` (CSS semantics: offset, spread, inset) |
| Other | `.opacity`, `.blur(sigma)`, `.backdrop_blur`, `.system_material` (macOS), `.clip_rounded(r)`, `.scale`, `.rotate` |
| Cursor | `.cursor(Cursor::Pointer)` |

- Colours are `Color`, with `oklch(..)` helpers. Colour changes animate in OKLab.

### Theming

- `rune::tok` holds built-in tokens: dark and light themes, accents, space, radius, `type_` and `motion`.
- `Theme::from_json(src, dark)` reads named tokens.
- rune-kit's `Kit` is the semantic token schema (`k.c.bg_base`, `k.c.text_muted`, `k.ty.mono`, `k.radius.sm`...).
  You get one from `Kit::neutral(dark)`, `Kit::from_palette(PaletteSeed { bg, fg, accent })` or
  `rune_theme_opencode::kit(dark)`.
- Light and dark mode come from `cx.system_dark()`. Theme switches animate.

### Text

- **Fonts:** Inter is embedded. Supply your own with `AppSpec::fonts` and set `families: ("Inter", "ui-monospace,
  Menlo")`. `ui-monospace` maps to SF Mono, Cascadia or Consolas, or fontconfig's monospace.
  `TextStyle::new(size, weight).family(Family::Mono | Family::SystemMono | Family::Named(..))`.
- **Monospace:** mono text disables ligatures and uses 4-column tab stops.
- **Rich text for syntax highlighting:** `rich(text, Vec<Span>)`, where a `Span` has `{start, end, weight, mono,
  size, color, bg, bg_pad, underline, italic}` with byte ranges.
  `rune_kit::syntax::highlight(Some("rust"), code)` plus `SyntaxTheme::from_kit(&k).spans(&ranges, 0)` produces
  colour-only spans.
- **Truncation and wrapping:** `.truncate()`, `.truncate_middle()` (for paths), `.truncate_head()`,
  `.truncate_fade()`, `.max_lines(n)`, `.wrap()` and `.wrap_anywhere()`.
- **Selection:** `.selectable(true)` and `.selection_group(true)` give read-only selection and copy across
  elements.
- **Measuring:** `rune::text::measure`.

### Large lists

`virtual_rows(count, est_h, key_fn, build_fn)` builds only the rows in the mounted window (the viewport plus about
two viewports on each side). It keeps measured heights, anchors the reading position and reaches any row through
`scroll_into_view(key)`. The documented chat pattern:

```rust
col().scroll(ScrollSpec { stick_bottom: true }).grow(1.0).child(
    col().key("rows").growth(GrowthSpec::default()).virtual_rows(s.messages.len(), 72.0,
        |s: &App, i| s.messages[i].id.as_str().into(),
        |s: &App, i| { let m = &s.messages[i]; memo(&m.id, m.revision, || message(m)) }));
```

Handlers inside rows must look up their item by id, never by index.

### Scrolling

| Need | API |
| --- | --- |
| Vertical, with follow-the-end for chat | `.scroll(ScrollSpec { stick_bottom })` |
| Horizontal / both axes | `.scroll_x()` / `.scroll_xy()` |
| Momentum and edge fades | `.scroll_edge_fade(w)` |
| Sticky headers | `.sticky_top(inset)` |
| Keep reading position | `El::scroll_anchor()` |
| Track the scroll position | `.on_scroll_offset(|ScrollPos| ..)`, which can only set `Live` values, not state |

- **Scroll sync:** rune-kit's split `DiffView` puts both sides in one row of one virtual list, so the two sides
  scroll together with no syncing needed.
- For two **independent** viewports, the approach would be: `on_scroll_offset` sets a `Live` value, a handler
  calls `tx.scroll_to_instant(other_key, x, y)`, or `live_offset` is applied to the content of a clipped
  non-scrolling pane. **UNVERIFIED:** there is no documented API for this, and `on_scroll_offset` has no `Tx`.
- **Scrollbars:** a rune-kit `scroll_bar` module exists. Its exact API is **UNVERIFIED**.

## 5. Input

### Keyboard

- Use `AppSpec::on_key` or `.on_key` on elements. The README's "Key routing" documents a nine-step order: IME,
  then the default button, then `on_key`, then the field, focus navigation, the editor, `on_key` again, and so on.
- Bind cross-platform shortcuts with `Chord` / `Keybind`:

  ```rust
  let reopen = Chord::parse("mod+shift+t")?;   // ⇧⌘T on macOS, Ctrl+Shift+T elsewhere
  if reopen.matches_tx(ev, tx) { /* … */ }
  reopen.label();                              // "⇧⌘T" / "Ctrl+Shift+T"
  ```

- `tx.physical_key()` and `tx.key_base()` handle keyboard layouts.
- `App::modifier_keys()` delivers bare modifier presses.
- `.on_key_up(..)` hears key releases.
- rune-kit `ShortcutRecorder` / `Keybind` display chords.

### Focus

| API | Purpose |
| --- | --- |
| `.focusable(true)`, `.tab_index(n)` | Tab order |
| `.focus_group()` | Arrow-key roving (menu, listbox, list, tree) |
| `.focus_ring(..)` | Keyboard-only focus rings |
| `.modal(..)` | Traps focus and restores it to the opener |
| `tx.blur()` | Drops focus |
| `TextEdit::focused = true` | Requests focus for a field |

### Mouse

| API | Purpose |
| --- | --- |
| `.on_press` | Fires on release inside the element |
| `.on_double_press` | Double click (no delay on the single press) |
| `Drag::clicks` | Click count during a drag |
| `.on_secondary_press(_local)` | Right click |
| `.on_pointer_move(_local)` | Pointer movement |
| `.on_wheel`, `.on_magnify` | Wheel and pinch |
| `.pointer_buttons([Middle])` | Middle-button presses and drags |
| `.cursor(..)` | Cursor shape |
| `.help("tooltip")` | Tooltip; native on macOS |

### Hover

- `.hover(color)`, `.hover_group()`, `.group_opacity(rest, hovered)` and `.group_color(c)` are render-side and
  need no state.
- `on_hover_change` exists, but it commits the view and is discouraged for rows.

### Context menus

See section 2: native `tx.popup_menu` on macOS and Windows, or rune-kit `context_menu(..)` drawn on every platform.

### Text input

- `text_input(&edit, style)` with `TextEdit` gives caret, selection, word and line motion, undo and redo, IME
  (winit), secure fields and `.on_submit`.
- rune-kit offers `TextInput`, `TextArea` (`auto_grow`, `max_height`) and `TextField`.
- Rich editing (`TextEdit::rich()`): bold, italic, underline, strike, code and link marks, list, quote and code
  blocks, and **inline pills** (`edit.insert_pill(id, label)`, `replace_with_pill`) for `@file` mentions.
- `.decorations(spans)` adds syntax highlighting in the composer.
- `Combobox` and `PopupList` cover `@` mentions and `/` commands.
- **No code editor widget** (no multi-cursor, gutter, folding or search panel). **UNVERIFIED:** whether a
  read-only code view beyond selectable rich text exists.

## 6. Markdown, syntax, diff, terminal, webview

### Markdown

`rune_kit::Markdown` (feature `markdown`, uses pulldown-cmark 0.13).

- Supports CommonMark and GFM tables, and is streaming-friendly: re-render with the longer source and earlier
  blocks stay mounted.
- Code fences are syntax-coloured.
- `diff`/`patch` fences are tinted.
- Mermaid (feature `mermaid`) is drawn natively.
- `selectable(true)` allows selection and copy.
- `markdown::find` searches the rendered text and shows highlights.
- `Markdown::highlight(|lang, code| ..)` plugs in a custom highlighter.

```rust
Markdown::new(&msg.text).streaming(msg.is_streaming).selectable(true).build(&k)
```

### Syntax highlighting

`rune_kit::syntax` uses hand-written linear-time scanners (no syntect, no tree-sitter). It covers:

- Rust
- JS/JSX
- TS/TSX
- JSON
- Python
- Go
- Swift
- shell
- SQL
- HTML/XML
- CSS
- YAML

Each block is capped at 32 KiB or 8192 runs, and the rest draws plain. It is colour only (no weight changes).
`DiffState::set_highlighter` / `Markdown::highlight` take a custom highlighter, such as syntect or tree-sitter.
`research/25-code-highlighting.md` explains why they avoided both.

### Diff viewer

`rune_kit::diff` is effectively a ready-made version of our core view. Features:

- `diff::parse(git_diff_output)` handles multiple files, renames with similarity, mode changes, binary files,
  `\ No newline` and quoted paths.
- `FileDiff::from_texts(path, old, new)` runs a Myers line diff and pairs word-level changes.
- `DiffState` plus `DiffView` give unified or split mode, wrapping, folds between hunks (20 lines up, 20 down, or
  all; only for `from_texts`), sticky file headers, `header_actions`, annotations (review comments) under lines,
  line-range selection with an `on_comment` "+" button, and Cmd-C copy of one side.
- Keys: `j`/`k` move between hunks, `]`/`[` between files.
- `scroll_to_file`/`scroll_to_line` and `on_visible_file` keep it in sync with a file tree.
- It is virtualised: two 50k-line texts diff in about 40 ms.

```rust
let mut diff = DiffState::new(diff::parse(&patch));
DiffView::new(|s: &App| &s.diff, |s: &mut App| &mut s.diff)
    .annotation(|s: &App, a: &Annotation| comment(&s.comments[&a.id]))
    .on_comment(|s: &mut App, lines: LineRange, _| s.draft = Some(lines))
    .on_visible_file(|s: &mut App, f| s.tree.reveal(f))
    .build(s, &k)
// on_key: s.diff.key(ev, tx)
```

### Other ready-made rune-kit pieces

| Component | What it gives |
| --- | --- |
| `shell::SplitView` | Sidebar, toolbar and inspector panes that resize and collapse. Also `Sidebar`/`SidebarRow` (virtual rows, rename in place, reorder) and `shell::Page` |
| `shell::tab_strip` | Tabs that reorder, tear out and close with a middle click |
| `Tree` / `FileTree` | Virtualised, with `.changes(+n, −m)` badges and `reveal` |
| `Table` | Virtualised, sortable, resizable columns |
| Controls | `Button`, `IconButton`, `Select`, `Combobox`, `Menu`, `Popover`, `Tooltip`, `Toast`, `Dialog`, `Switch`, `Checkbox`, `SegmentedControl`, `Spinner`, `Progress`, `Accordion`, `Collapsible`, `Badge`, `Keybind` |

### Terminal

**There is no terminal widget or PTY support.** The research notes only cite Alacritty and Ghostty as performance
references.

### Webview

- **There is no webview.** `research/11-platform-shells.md` proposes a future "NativeOverlay" slot for `WKWebView`,
  but it is not implemented.
- A possible workaround is `App::on_window(|w| w.with_raw_handle(..))` with `wry::WebViewBuilder::build_as_child`.
  **UNVERIFIED** whether that works: compositing and focus with the Metal layer have not been tested.
- `NativeSurface` exists for video and IOSurface frames. It is not a general way to embed views.

### Headless testing and agent tooling

This is a strong point. Every app binary accepts these flags:

| Flag | Purpose |
| --- | --- |
| `--snap out.png --scene X --theme dark --size WxH` | Render a PNG |
| `--tree tree.json` | Dump the element tree: roles, rects, text |
| `--script s.json` | Drive scripted input: click, type, key, paste, scroll, drop_files, menu-pick, file-dialog |
| `--video` | Record a video |

`Runtime::new(state, view, size, env)` supports unit tests with a virtual clock.

## 7. Gaps for a diff viewer + Claude/Codex chat app

| Need | Rune status | Suggested crate(s) |
| --- | --- | --- |
| Git access (status, diff, log, branches, blame) | None | `gix` (pure Rust) or `git2` (libgit2). Shelling out to `git` and feeding `rune_kit::diff::parse` is the closest match to the Electron behaviour |
| Text diffing beyond kit Myers (patience/histogram, word diff for our own models) | Kit has line Myers and word pairing | `imara-diff` (fast, histogram) or `similar` (simple API, inline word diffs) |
| Accurate or extra-language highlighting | Built-in scanners, 12 language families, 32 KiB cap | `syntect` (TextMate grammars, matches VS Code/Shiki more closely) or `tree-sitter` + `tree-sitter-highlight`, through `set_highlighter` / `Markdown::highlight` |
| Markdown | Provided (pulldown-cmark inside kit) | Only use `pulldown-cmark` directly for non-UI processing |
| Spawning Claude Code / Codex CLIs, streaming JSONL | None | `tokio` (process, io-util, sync) on a background runtime, plus `serde`/`serde_json`, back to the UI via `AppHandle::update` or waker + `poll` |
| Embedded terminal | None | `portable-pty` (PTY), `alacritty_terminal` or `vte` (VT parsing and grid), drawn as rows of `rich()` mono spans in `virtual_rows`, or `canvas` |
| Webview (if the Electron app renders any HTML) | None | `wry` as a child window (UNVERIFIED with Rune) |
| Native menu bar on Windows/Linux | macOS only | `muda` (tauri's menu crate) attached via `on_window` raw handle (UNVERIFIED), or a drawn in-app menu bar from kit `Menu` |
| Native message boxes / confirm dialogs | None (file dialogs only) | rune-kit `Dialog`, or `rfd::MessageDialog` |
| Context menus on Linux | Native popup is macOS/Windows only | rune-kit `context_menu` as a fallback everywhere |
| Drag-out on Windows/Linux, file drop on Wayland | macOS only / missing on Wayland | Accept it, or wait on upstream |
| File watching (auto-refresh diff) | None | `notify` (+ `notify-debouncer-full`) |
| Fuzzy file finder | Kit `Combobox` has its own fuzzy ranking | `nucleo` (the fuzzy matcher Helix uses) or `fuzzy-matcher`, via `rune::Latest` |
| Ignore-aware repo walking | None | `ignore` (ripgrep's walker) |
| Settings persistence | `rune::prefs::Prefs` (JSON) + `rune::dirs` | Fine as is, plus `serde` |
| HTTP (if any direct API calls) | None | `reqwest` (+ `eventsource-stream` for SSE) |
| Secrets / API keys | None | `keyring` |
| Single instance / CLI path open on Windows and Linux | Not provided (macOS deep links only) | `single-instance` or a local socket (`interprocess`) |
| Auto-update, packaging, code signing | `scripts/mac-app` (dev bundles) only | `cargo-bundle` / `cargo-packager`, Sparkle via a shim, `self_update` |
| Independent two-pane scroll sync | Not documented (split DiffView already syncs) | Custom code via `on_scroll_offset` + `Live`, UNVERIFIED |
| General CSS grid | Only `equal_columns` | Nested flex rows/cols |
| Stability, API churn | Pre-release, about 2 weeks old, very frequent output-changing commits, no PRs accepted | Pin one rev, vendor or fork if needed, wrap Rune behind thin app-level view helpers |

## 8. Porting recommendations

- **Use as is:**
  - Use `rune_kit::diff` and `rune_kit::shell` as the backbone. Read their source (`crates/rune-kit/src/diff/`,
    `shell/`) before re-implementing anything.
  - Use `Markdown` with `.streaming(true)` inside `virtual_rows` + `memo` for the chat transcript.
  - Use `TextArea` with a rich `TextEdit`, pills and `Combobox`/`PopupList` for the composer.
- **Map the Svelte stores:** fold all Svelte stores into one `S` per window. Map Svelte `$derived` to plain
  functions called from `view`, and expensive derivations to `memo` versions.
- **Map Electron IPC and main-process work:** run a tokio runtime on a background thread, and send results back
  with `AppHandle::update`.

## Answers to spec questions

These answers come from the source at `bca4713`. Code is cited by file.

### 1. Reading back a native text selection across elements and rows

**Answer:** yes, the app can read it back. Rune's own selection model is enough. The exception is a selection that
has to survive its rows scrolling out of a virtual list.

- **Reading:** `tx.text_selection()` returns a `TextSelection` (`crates/rune/src/runtime/selection/text_selection.rs`):
  - `.text()` is the copied string.
  - `.backward()` says whether it was made dragging up or left.
  - `.texts()` lists one `SelectedText` per selectable text, each with `path()`, `key()`, a byte `range()`,
    `len()` and `is_whole()`.
- **Writing:** `tx.select_text(key, range)`, `tx.select_all_text(key)` and `tx.clear_text_selection()`.
- **Spanning elements:** `El::selection_group(true)` joins several elements into one selection. It joins texts with
  a newline, and with a tab between texts side by side.
- **Watching changes:** `El::on_selection_change(|s, change, tx| ..)` reports `started`, `cleared` and `dragging`.
- **Custom copy:** `El::selection_copy(|sel| Option<String>)` decides what Cmd+C copies.
- **Excluding bytes:** `El::uncopied(range)` keeps bytes out of the copy.
- **Virtual-list limit:** selections only span **built** rows. README: "a virtual row scrolling out drops the
  selection it holds." A selection running over thousands of diff lines, beyond the mounted window (about the
  viewport plus two viewports either side), needs our own model. rune-kit does this: `DiffState::selection()` /
  `LineRange` holds a line-number selection, and `selected_text()` reads it. `DiffView` also sets
  `selection_group(true)` on its row list (`crates/rune-kit/src/diff/view.rs:133`).

### 2. `sticky_top` inside `virtual_rows`, and DiffView's sticky file headers

**Answer:** `sticky_top` only works within a single virtual row. DiffView instead overlays a header it computes
itself.

- **README rule:** "In `virtual_rows`, put the header and its section in the same row: a header in a separate row
  disappears when that row is unmounted." For a diff with one row per line, `sticky_top` on the header row does not
  work.
- **How DiffView does it** (`diff/view.rs:139-157`, `diff/state.rs:615-655`):
  1. `.on_visible_rows(|s, range| ..)` records which rows are visible, and from that the file at the top.
  2. `DiffState::sticky()` returns that file when its header row is above the viewport.
  3. The view then draws a copy of that file's header as an overlay:

     ```rust
     if let Some(f) = st.sticky() {
         root = root.child(v.file_header(s, st, f, true).key("sticky").absolute(0.0, 0.0).w_full());
     }
     ```

- **Cost:** `on_visible_rows` returns `true` only when the sticky file changes, so most scrolling does not re-run
  the view.
- **Drawback:** the overlay swaps without a CSS-style "pushed out by the next header" animation.
- **Horizontal:** DiffView keeps line-number gutters and file headers pinned with `sticky_left(0.0)`, which works
  per row.

### 3. Mono tab stops

**Answer:** **not configurable. The 4 columns are hard-coded.**

- `crates/rune/src/text.rs:223` `mono_tab_stops` computes `let fill = 4 - column % 4;`.
- There is no style field, builder method or `AppSpec` option for it.
- Parley has no tab stops, so Rune shapes each tab as a space and widens it through word spacing.
- **Option A:** expand tabs to spaces ourselves before building `rich(..)`, using 8-column logic. This shifts span
  byte offsets, so remap them. It also changes what gets copied; restore the original with
  `El::selection_copy(|sel| ..)`, or use our own copy path.
- **Option B:** patch the constant in a fork. It is a one-line change, but upstream doesn't take PRs, so file an
  issue asking for a `TextStyle::tab_width`.

### 4. Per-row horizontal scroll with a shared offset inside a virtual list

**Answer:** use the documented pattern (option A). Option B is a possible but UNVERIFIED workaround.

- **Option A, documented (what DiffView does):** make the **whole viewport** `scroll_xy()` and give the row list a
  `min_w(content_width)`. All rows then share one horizontal offset, owned by the runtime. Pinned parts such as
  gutters and headers use `sticky_left(0.0)`, sized to the viewport width (`diff/view.rs:133-152, 400, 455`). In
  split mode the code wraps instead. There is one horizontal scroller for the list, not one per row.
- **Option B, `Live` offset per row (UNVERIFIED, not used anywhere in the repo for this):**
  - A `Live<[f32; 2]>` can be cloned into the `virtual_rows` build closure and bound with `.live_offset(&h)` on a
    clipped child in each row.
  - Setting it from a wheel handler (`on_wheel` plus `tx.live_only()`) moves every mounted row without re-running
    the view. Hit tests follow the drawn rects.
  - Clamping, momentum and scroll bars are then ours to write.
  - Nested `scroll_x()` viewports per row are not documented inside virtual lists. README: "Virtual rows are
    vertical only".
- **Recommendation:** use option A.

### 5. Canvas / custom paint for a pan/zoom graph view

**Answer:** yes for drawing and camera. Hit testing is per element only.

- **Paint** (`crates/rune/src/shape.rs`):
  - `canvas(Shape)` or `El::shape(Shape)`.
  - `Shape::new().stroke(points, w, color)`, `.stroke_with(points, closed, w, LineCap, color)`, `.line(a, b, ..)`,
    `.fill(polygon, color)`, `.stroke_path(&Path, ..)`, `.fill_path(&Path, ..)`, `.view_box(w, h)`.
  - `.drawn(t)` and `.trimmed(a, b)` animate drawing a path.
  - `Path::new().move_to().line_to().quad_to().cubic_to().close()` flattens Béziers.
  - Arrowheads are filled triangles: the repo's own test uses
    `.fill(vec![[36.0, 90.0], [44.0, 90.0], [40.0, 96.0]], ..)`.
  - There are no dashed strokes in `Shape`. rune-mermaid's internal `Canvas` builds dashes itself.
- **Text:** shapes have no text. Place `text()` elements with `.absolute(x, y)` over the canvas. rune-mermaid
  draws node and edge labels this way (`crates/rune-mermaid/src/canvas.rs`, `label`/`label_at`). It is a working
  reference for nodes, routed edges, arrowheads and edge hover.
- **Pan and zoom:**
  - Put the world under `live_offset` + `live_scale` (the camera).
  - `.on_wheel`, `.on_magnify` (pinch; Ctrl+wheel off macOS), `.pointer_buttons([Middle])` and `on_drag` handle
    input. Call `tx.live_only()` in them so panning doesn't re-run the view.
  - Hit tests and `Drag` / `PointerEvent` coordinates are in the element's own unzoomed points.
  - `crates/rune/examples/canvas_input.rs` is exactly this case, with about 2,000 cards benchmarked in
    `pinch_bench`. Text under a still scale re-rasterises crisp.
- **Hit testing:**
  - It is **rectangle-based per element**. A `Shape` has no path or stroke hit test.
  - Make nodes ordinary elements (`absolute` + `on_press`, `.hover(..)`, `.cursor(..)`).
  - For edges, do our own distance-to-segment test in `on_pointer_move_local` / `on_secondary_press_local`, using
    local points. Alternatively, lay thin invisible hit elements along edges.
  - `tx.element_at(..)` can also query which element is at a point.
- **Caveats:**
  - Translucent strokes double-blend at joints.
  - Fills must be simple polygons, because they are ear-clipped.

### 6. Window focus / raise, single instance, Dock reopen

**Answer:** yes to focusing and raising, and yes to the reopen hook. Single-instance detection is not provided.

- **Focus and raise.** `AppHandle<S>` is `Clone + Send + Sync`, so any thread can call it (`crates/rune/src/app.rs`):

  | Method | What it does |
  | --- | --- |
  | `handle.open()` | Shows or recreates the window, un-minimizes it and activates the app with the window in front |
  | `handle.show()` | Shows the window without focusing it |
  | `handle.focus()` | Activates a window that's already visible, and un-minimizes it |
  | `handle.activate(token)` | Uses a forwarded `XDG_ACTIVATION_TOKEN` / `DESKTOP_STARTUP_ID`; on Wayland, focus without a token only requests attention |

  Other calls: `hide()`, `minimize()`, `close()` and `quit()`. Per window, `WindowHandle` has show, hide, focus and
  placement.
- **Single instance.** Rune **doesn't detect a second launch** on Windows or Linux. The README says those platforms
  "pass a link to a new process as a launch argument … read it from the arguments, with your own single-instance
  forwarding if you need one." Use a lock plus a local socket (`interprocess` / `single-instance`) and call
  `handle.open()` when the second launch pings. On macOS, LaunchServices itself keeps one instance per app bundle.
- **Dock reopen.** Use `App::on_reopen(fn(&mut S, has_visible_windows: bool, &mut Tx) -> bool)` (`app.rs:367`).
  Rune adds `applicationShouldHandleReopen:hasVisibleWindows:` to winit's app delegate.
  - The default behaviour brings back a minimized or hidden window, else the main window.
  - Returning `true` skips that default.
  - It is macOS only, and headless scripts can trigger it with `{"reopen": true}`.
  - `App::on_open_url` (`app.rs:382`) receives `myapp://` links on macOS.

### 7. Starting directory in `FileDialogOptions`

**Answer:** yes. The struct is (`crates/rune/src/file_dialog.rs:31`):

```rust
pub struct FileDialogOptions { pub title: String, pub directory: Option<PathBuf>, pub file_name: Option<String>, pub filters: Vec<(String, Vec<String>)> }
// FileDialogOptions { directory: Some(repo.clone()), ..Default::default() }.filter("Patch", &["diff", "patch"])
```

`file_name` is the suggested name for a Save dialog. Filters and the file name don't apply to `open_folder`.
**UNVERIFIED:** whether the Linux portal backend honours `directory`, because portal support for a starting folder
varies.

### 8. ⌘W and Close Tab

**Answer:** yes on both counts, macOS only. Source: `crates/rune/src/shortcuts/README.md`, "Standard menus".

- **Default binding.** `App::standard_menus()` adds Window → Minimize ⌘M and Close ⌘W. A regular, non-accessory app
  gets them automatically if its menu bar is still winit's default.
- **Close Tab works two ways:**
  - **By key.** ⌘W reaches Rune first, through `on_key` and fields, as `Key::Command('w')`. "An app that binds ⌘W
    itself keeps it." Return `true` from `on_key` and the window doesn't close. If nothing handles it, the window
    closes as its close button would, and `on_close` runs.
  - **By menu item.** "A custom item with a standard item's equivalent (Close Tab ⌘W) takes it: the standard item
    shows none until the custom one goes."

  ```rust
  App::new(spec).menu_item(MenuItem::new("Close Tab", close_tab).menu("File").key_equivalent("cmd+w".parse()?))
  ```

- **Windows and Linux.** There is no native menu bar (`MenuError::Unsupported`), so bind Ctrl+W in `on_key` with
  `Chord::parse("mod+w")`.

### 9. Reading and setting scroll offsets

**Setting:** fully supported, from `Tx` (`crates/rune/src/el/tx/scroll.rs`).

| Call | What it does |
| --- | --- |
| `tx.scroll_to(key, x, y)` | Glides to the offset on a spring, clamped |
| `scroll_to_with(.., spring)` | Same, with a chosen spring |
| `scroll_to_instant` / `scroll_to_x` / `scroll_to_y` | Jump to the offset |
| `scroll_into_view(key)` | Reveals an element; also reaches unbuilt virtual rows and `"row/mark"` paths |
| `scroll_center(key)` | Centres the element |
| `scroll_to_bottom(_instant)` | Goes to the end |
| `scroll_page(key, pages)` | Pages the view |
| `keep_on_screen(key)` | Holds an element in place during one commit |

`DiffState::scroll_to_file` and `scroll_to_line` wrap these calls.

**Reading:** there is **no direct getter** into state. `Cx` has no scroll offset, and the only runtime getter is
`scroll_at_bottom(key)` (`runtime/scroll/bottom.rs:304`). The options are:

- `El::on_scroll_offset(|p: ScrollPos| ..)`. `ScrollPos` has `offset`, `max`, `viewport` and `drawn`, and the
  callback runs every frame the view scrolls. It **can't change state**. It's an `Fn + 'static`, so it can write
  into a captured `Rc<Cell<..>>` or `Live`, which `poll` or a `wake_after` timer then copies into state.
  For example, save the scroll position once it has been still for a moment, as the README recommends.
- `.on_visible_rows(|s, range| -> bool)` on virtual lists gets `&mut S`. It's a good way to save "first visible row
  key" rather than pixels, and to restore with `scroll_into_view(key)`.
- `.on_at_bottom(|s, bool| ..)` and `.on_far_from_bottom(min, |s, bool| ..)` get `&mut S`, firing only when the
  value changes.
- `El::scroll_anchor()` keeps the reading position when content above it changes.

**Restoring after reopen:** scroll offsets live in the `Runtime`, so they survive a window hide and reopen without
extra code. After an app restart, restore them through `scroll_to_instant` or `scroll_into_view` in `on_ready` or
the first `poll`. **UNVERIFIED:** that a restore issued on the first frame lands before virtual rows have measured
their heights. `scroll_to` says it is "rechecked as virtual rows measure", which suggests it does.

### 10. Zoom, fullscreen and title

| Need | API |
| --- | --- |
| Zoom / maximize | `tx.toggle_maximized()` (`el/tx.rs:223`). macOS zooms; elsewhere it maximizes or restores. A double press on a `.window_drag()` region does the same, and on macOS follows the user's titlebar double-click setting |
| Fullscreen | `tx.toggle_full_screen()` (`el/tx.rs:231`). Native full screen on macOS; a borderless window over the display on Windows and Linux |
| Query fullscreen | `rune_mac::is_full_screen()` / `rune_mac::toggle_full_screen()`, macOS only |
| Title | `tx.set_title("…")` (`el/tx.rs:246`), from a handler or `AppHandle::update`. It persists across close and reopen, and `--tree` shows it as `"title"`. The initial title is `AppSpec::title` (`&'static str`) |
| Resize / centre | `tx.resize_window((w, h))`, `tx.center_window()`, `tx.minimize()` |

- **Gap:** there is no fullscreen query off macOS. **UNVERIFIED:** whether `Cx::chrome_insets()` changing gives
  enough signal.
- **Titlebar band:** `cx.titlebar_inset()` is 0 in full screen.

### 11. Driving the rich editor from our own document model

**Answer:** partly. Content and inline marks map well. Three of our block types don't map, and edits come back as a
whole new model rather than as operations.

- **Model and API.** `rune::TextEdit` lives in `crates/rune/src/edit.rs` and `edit/*.rs`, and the kit's
  `TextArea` / `TextInput` wrap it. The model is:
  - `text: String` (public);
  - sorted `MarkRange { start, end, mark }` byte ranges;
  - one `Block` per `\n` line.
- **Setting content:**
  - `TextEdit::from_parts(text, marks, blocks).rich()`, or `set_marks(..)` / `set_blocks(..)` /
    `replace_text(..)` on an existing edit.
  - `.with_soft_breaks(..)` / `set_soft_breaks`.
  - `from_html` / `to_html`.
  - `clear_history()` drops undo.
- **Inline marks** (`edit/model.rs:14`): `Bold`, `Italic`, `Underline`, `Strike`, `Code`, `Link(url)` and
  `Pill(id)`.
  - Pills are true atoms: the caret steps over them, delete removes them whole, undo keeps their id. Create them
    with `insert_pill` / `replace_with_pill` and list them with `pills()`.
  - Use pills for mentions and for code tokens that must be atomic. Use `Mark::Code` for editable inline code.
- **Blocks** (`edit/model.rs:97`): only `Paragraph`, `Bullet(level)`, `Numbered(level)`, `Quote` and `Code`, with
  levels 0..=3.
  - There is **no `Heading`**.
  - There is **no task item / checkbox**.
  - There is **no ordered-list start**. Numbering always counts from 1 per run
    (`runtime/paint/helpers.rs:106`, `list_counts[l] += 1`).
- **Workarounds for the missing blocks (all UNVERIFIED):**
  - Headings: `.decorations(spans)` paints per-frame `Span`s, and `Span` has `size` and `weight`. Whether a size
    change in decorations reflows the editor is UNVERIFIED; the docs only show colour.
  - Tasks: a leading pill such as `[ ]`.
  - List start: no workaround.
- **Edits back:**
  - `.on_input_change(|s, tx| ..)` runs after the text changes, with the updated model. There is **no edit-op or
    delta API**.
  - Get operations by diffing old against new `text` (common prefix and suffix gives one replaced range), then
    re-read `marks()`, `blocks()` and `pills()`. TextEdit already shifts and splits marks across insertions.
  - `on_input_paste` lets us take a paste ourselves.
  - `allow_marks` / `allow_blocks` restrict what the field may hold.

### 12. Cursor, selection and visual lines

**Byte offsets: yes.**

| Need | API |
| --- | --- |
| Read anchor and focus | `edit.anchor` / `edit.focus` (public fields) |
| Ordered range | `edit.range()` |
| Move the caret | `edit.set_caret(byte)` |
| Select | `edit.set_selection(anchor, focus)`, clamped to character boundaries; grows over pills |
| Selected text | `edit.selected()`, `selected_html()` |
| Logical lines | `line_of_byte(byte)`, `line_range(idx)`, split on `\n` |

**Visual (wrapped) lines: no query API.** The editor computes them internally with Parley (`text/cursor.rs`:
`line_edge`, `move_line`, `cursor_from_point`), but those functions are `pub(crate)`. From outside we have:

- `Cx::caret(key) -> Option<[f32; 4]>`, the caret rect in window points, as last drawn.
- Synthesized keys through `tx.send_key(KeyEvent)`, which uses the same visual-line logic:
  - **vim `j`/`k`:** send `Key::Down` / `Key::Up`, which move by visual line (`edit/input.rs:231`).
  - **vim `0`/`$`:** send ⌘←/⌘→ on macOS, which go to the visual line edge (`input.rs:90, 215-221`). On Windows and
    Linux, Home and End go to the visual line edge (`input.rs:228`). On macOS, Home and End go to the text's ends.
  - Afterwards, read the new offset from `edit.focus`. Because the key is delivered after the handler finishes,
    the result shows up in the next `on_input_change` / `on_input_key`. **UNVERIFIED:** that this round trip is
    good enough for vim counts (`5j`). It would need five sent keys.

### 13. Intercepting keys before the widget (vim normal mode, IME)

**Answer:** keys yes, IME only partly.

- **Key order** (README "Key routing"): the field's `on_input_key` (step 4) runs **before** focus navigation
  (step 5) and before the field's editor (step 6). Returning `true` consumes the key, so normal mode can swallow
  `h`, `j`, `k`, `l`, `x` and `d`.
- **Earlier hooks:** `El::on_physical_input` gets physical keys before logical editing, app shortcuts and focus
  navigation (`input/physical_input.rs:14`). The kit's `TextInput::on_key` wraps `on_input_key`.
- **Plain typing:** an ASCII character arrives as a key (`Key::Text`) before any insertion, so normal mode sees it.
- **IME limits:**
  - "Return and Escape while a field composes (IME preedit) … go to the composition and no further" (step 1), so
    Esc can't leave insert mode while composing.
  - Composed text (CJK, dead keys) arrives as `Ime::Commit` straight to the focused field. `on_input_key` doesn't
    see it.
  - The only documented way to turn the IME off for a field is `secure()`, which isn't usable here.
- **IME workaround** (UNVERIFIED): in normal mode, blur the field (`tx.blur()`) and handle keys in the window's
  `on_key`. The IME then turns off because no field has focus and no `.ime_cursor()` is drawn. Refocus on `i`/`a`.

### 14. Size of the widget, and building our own editor

**Size** (non-test lines):

| Part | Location | Lines |
| --- | --- | --- |
| TextEdit model | `edit.rs` + `edit/{display, history, html, ime, input, keys, marks, model}.rs` | about 3,900 |
| Kit `text_input.rs` | rune-kit | 669 |
| Caret, selection and decoration painting | runtime (`runtime/paint`, `text/cursor.rs`) | not counted |

The field's drawing lives inside the `rune` runtime. Changing it means forking `rune` itself, not just copying a kit
file.

**Building our own: realistic.** Rune explicitly supports an "editor the app draws itself". The primitives:

- **Layout and hit testing:**
  - `rune::text::TextSystem::layout_rich_with(text, spans, style, scale, max_width, RichLayoutOptions) ->
    Rc<parley::Layout<Ink>>` (`text/rich_layout.rs:62`). It returns Parley's public layout, so Parley's own
    `Cursor::from_point`, cursor geometry, `layout.lines()` (visual lines with byte ranges and metrics) and
    selection geometry are all available.
  - We would reimplement the about 250 lines of `text/cursor.rs`: the inline-offset fix for indented paragraphs,
    line edges and moves, and selection boxes.
  - Caveat: the runtime's own `TextSystem` isn't reachable from views. We would create our own
    (`TextSystem::default()`) with the same `families`. **UNVERIFIED:** whether it is pixel-identical to what
    `rich()` draws. Using the same Parley, fonts and width should match; check with headless `--tree` rects.
- **Drawing:**
  - One `rich(text, spans)` element per block. `Span` sets colour, weight, size, mono, background, underline and
    italic, which covers headings, inline code chips and syntax colours.
  - Task checkboxes and list markers are separate elements.
  - The caret and selection rects are `absolute(..)` elements.
- **Input:**
  - `on_key` / `on_physical_input` for keys.
  - `on_drag` with `Drag::clicks` for click, double-click, triple-click and drag selection, using local points.
  - `on_secondary_press_local` for right clicks.
  - `on_paste_content` / `tx.read_clipboard` for paste, and `tx.copy_rich` for copy.
- **IME:** mark our drawn caret `.ime_cursor()` and handle `App::on_ime(|s, Ime, tx| ..)` (`Preedit(text, range)`,
  `Commit`, `Enabled` / `Disabled`). Rune places the candidate window at the caret.
- **Not provided:** undo and redo (TextEdit's history isn't reusable on its own), word boundaries (use
  `unicode-segmentation`, which is already in rune-kit's dependencies), and accessibility for a custom editor
  (`.role("textbox")` / `.label`, but not full AccessKit text ranges).

**Recommendation:**

1. **Start with `TextArea` + `TextEdit::rich()`.** Treat our document model as the source of truth, project it into
   it with `from_parts`, and diff back in `on_input_change`. Vim goes through `on_input_key` + `send_key`.
2. **Accept or approximate the gaps:** headings, task items and list start numbers.
3. **Budget a custom editor** on `layout_rich_with` → `parley::Layout` + `ime_cursor` / `on_ime` **only if** those
   gaps are product-blocking, or vim needs exact visual-line control. That is a multi-week piece of work (rough
   estimate: 3-5k lines), but every primitive it needs is public.
4. **Spike first:** headless-test whether `decorations` spans with `size` reflow the field, which would make
   headings feasible without a custom editor.

### 15. Rendering a pre-built document / AST with rune-kit Markdown

**Answer:** no. `Markdown::new(src: impl Into<String>)` only takes source text (`markdown.rs:208`).

- The AST is public: `markdown::parse(src) -> Vec<Block>` and `parse_cached`, where `Block` is `Para`, `Heading`,
  `Code`, `List { start, items }`, `Quote`, `Rule`, `Table`, `Diff`, `Mermaid` and `Image`, and `Inline` is text,
  styled spans and links. But the renderer (`markdown/render.rs`) has no public entry that takes `&[Block]`.
- **Option A, simplest:** serialize our AST to Markdown and pass the string. Streaming keeps earlier blocks mounted.
  We keep `code_frame`, `on_link`, `images`, `highlights`, `selectable`, `on_task` and mermaid.
- **Option B, custom renderer.** Emit this element tree:
  - `col().gap(..).selection_group(true)` as the root;
  - one `rich(text, Vec<Span>)` per paragraph or heading (`Span` weight, size, mono, bg/bg_pad for inline code,
    underline, italic, colour), with `.wrap()` and `.selectable(true)`;
  - links via `.link(Link::new(range, id))` + `.on_link(..)`;
  - code blocks as `rich` with mono and `syntax::highlight` spans inside `.scroll_x()`;
  - lists as `row()` (marker `text`, then `col()` of children);
  - quotes as `row()` with a bar element;
  - tables via the kit `Table`, or `row`/`col` with `MarkdownStyle::table_like`;
  - images via `ImageCache` + `.pixels_fit(..)`;
  - `memo(block_id, rev, ..)` per block.

  This loses the kit's tuned spacing and streaming behaviour unless copied.
- **Recommendation:** option A, unless we need node types Markdown can't express.

### 16. Pressable links inside rich text

**Answer:** yes.

- **Core:** `text(..)` / `rich(..)`, then `.link(Link::new(byte_range, id))` (repeat for several links), then
  `.on_link(|s, id: &str, tx| ..)` (`el/text.rs:329, 341`).
  - Only the range's glyph boxes take the pointer, and they show a hand.
  - Each link is a Tab stop that Enter or Space presses.
  - `Link::hover` / `pressed` / `focused(LinkPaint)` style it.
- **Kit Markdown:** `.on_link(|s, url| ..)` / `.on_link_tx(..)` and `.on_link_secondary(|s, url, press, tx| ..)` for
  a right-click menu (`markdown/links.rs`). Without a handler, links are styled text only.
- `El::open_url(..)` / `tx.open_url(..)` open the system browser.

### 17. Keeping an anchored popover on the side it opened on

**Answer:** no built-in option. `anchor_position` (`runtime/anchor.rs:20`) runs on every layout with no memory.

- It flips to the opposite side whenever the requested side doesn't fit and the other does. It then flips the
  alignment and clamps 8 pt inside the window.
- `Anchor` has only `key`, `side`, `align`, `gap`, `fit` and `unscaled`. There is no lock or hysteresis field.
- **Workarounds:**
  - `El::anchored_fit(..)`: when the popover fits on neither side, it goes to the side with more room and is
    capped to that room. Making the content scrollable (`.shrink().min_h(0.0)`) reduces flipping, but doesn't stop
    it when the original side merely gets tight.
  - Decide the side once in app state when opening, from `Cx::window_layout(trigger_key)` + the public
    `rune::anchor_rect(trigger, size, side, align, gap, window)`. Then place the popover ourselves at the root with
    `.absolute(x, y)`, recomputing x and y from the stored side each view run. **UNVERIFIED:** whether this keeps
    the "follows a sticky or scrolled trigger" behaviour.

### 18. Decoding SVG and PNG from bytes; HTTP image loading

**Decoding from bytes: yes.** Create `rune::ImageCache::new(waker)` once in `setup`.

| Call | What it does |
| --- | --- |
| `cache.load(bytes)` | PNG, JPEG (EXIF-rotated), PNG-backed ICNS, or SVG sniffed by content, rasterized at twice its own size |
| `cache.svg(bytes, size_pt, scale)` | Rasterizes an SVG for the size it draws at |
| `cache.load_mime(bytes, "image/svg+xml", size, scale)` | Picks the decoder from a MIME type |
| `cache.rgba(w, h, bytes)` | Straight-alpha sRGB pixels |
| `cache.file(path, ..)` | Reads and decodes a file on the worker |

- Decoding happens on a worker, deduplicated by content, with mipmaps. Completion wakes the app.
- Draw with `el().size(..).radius(..).pixels(img.pixels())` or `.pixels_fit(.., SurfaceFit::Fill)`. A
  `radius(w/2)` gives round avatars.
- Inspect with `Image::is_ready()` and `Image::error()`.
- SVG needs the default-on `svg` feature (resvg). SVG `<text>` won't render, because it has no fonts.
- **Not supported:** GIF and WebP on native (UNVERIFIED). The README lists PNG, JPEG, ICNS and SVG.
- **HTTP: none on native.** README: "On native `cache.url` takes a path or `file:` URL only: Rune has no HTTP client,
  so fetch remote bytes yourself and call `load`."
  - On the web build, `cache.url` / `cache.file` use the browser's fetch.
  - On native, fetch avatars with `reqwest` (or `ureq` on a worker) and call `cache.load(bytes)`. Cache bytes on
    disk under `AppDirs::cache()`.
  - Kit Markdown takes images through `.images(|src| Option<Image>)` (`markdown/image.rs:45`) and favicons through
    `.link_favicon(|url| Option<Pixels>)`. Resolve `src` against our own fetch and cache layer.

### 19. Window focus and visibility callbacks; raw window access

**Focus: yes.** Put `.on_window_focus(|s: &mut S, focused: bool, tx| ..)` on the **root** element.

- It reports native activation and deactivation in order, for windows and interactive overlays.
- It is independent of which text field has focus.
- Headless tests use `Runtime::window_focus(bool)`.

**Occlusion and visibility: no callback.** The runtime handles it itself:

- A hidden, minimized or fully covered window keeps running updates, `poll`, timers and `on_close`. It skips the
  view and layout, and draws nothing.
- macOS and X11 report a covered window. Wayland reports neither covered nor minimized.
- To read it, `AppHandle::is_visible()` (`app.rs:633`) says whether the window is on screen, but there is no
  event. Poll it with `wake_after` if we need it.
- `App::on_frame_encoded(|f| f.outcome())` reports `Drawn`, `Unchanged` or `Skipped`. `Skipped` covers a covered,
  minimized or occluded window.
- Per element, `El::on_visible(|s, bool, tx| ..)` is an IntersectionObserver equivalent inside the window.

**Raw access: no raw winit event stream.** What exists:

- `App::on_window(|w: &WindowHandle| ..)` (`app.rs:399`) runs after each native window creation.
  `WindowHandle::with_raw_handle` gives the raw-window-handle, for native styles or for subclassing the
  window ourselves.
- `WindowSpec::on_created` gives a weak `WindowHandle`.

### 20. `tx.focused()`

**Answer:** yes. `Tx::focused(&self) -> Option<&str>` (`el/tx/keys.rs:52`).

- In the window's `on_key` it names the focused element (or link) by its key. It is `None` when nothing has focus.
- Per the key-routing order, `on_key` runs first with `focused()` `None` when nothing has focus. It runs again after
  the focused control passes a key on.
- Text fields expose focus through `TextEdit::focused` (runtime-maintained).
- `.focus_within_ring(..)` exists for styling. **UNVERIFIED:** whether there is a "focus within" query.

### 21. Pinning rows in `virtual_rows`

**Answer:** no API to pin chosen rows. The mounted window is the viewport plus up to two viewports either side
(`virtual_list.rs:161`). Built-in exceptions:

- "A focused field in a row that scrolls out keeps its focus and typing (its row is built for that, not mounted)."
- `Tx::keep_on_screen(key)` holds one element in place during a commit.
- `scroll_into_view(key)` mounts any row on demand.

Anything that must survive off-screen (row-local UI state, an open editor's draft, an expanded comment) has to live
in app state keyed by row id. That is also what the docs require ("Handlers in a row must find their item by its key
or id"). For a few always-present rows, put them outside the virtual list: as siblings above or below it inside the
same scroll viewport, or as `sticky_*` overlays. **UNVERIFIED:** whether siblings of the growth stack are allowed;
`virtual_rows` says the element "holds no other children", which constrains the stack, not the viewport.

### 22. Animation model

**Both springs and tweens.**

- **Springs.** `rune_motion::Spring::new(duration, bounce)` is the default. Tokens: `tok::motion::{SNAPPY, DEFAULT,
  CALM, SNAP, REFLOW}`.
- **Tweens with CSS easing.** `rune_motion::Curve::tween(seconds, Easing)`, where `Easing` (`rune-motion/src/easing.rs`)
  is one of:
  - `Linear`;
  - `CubicBezier` (`Easing::cubic(x1, y1, x2, y2)`, "solved exactly like browsers do");
  - `Steps(n, StepPosition)`;
  - `Piecewise` (CSS `linear()`);
  - the constants `EASE`, `EASE_IN`, `EASE_OUT`, `EASE_IN_OUT`, `ENTER`, `EXIT`.

  Kit tokens include `CSS_ENTER` (150 ms) and `CSS_EXIT` (110 ms).
- **What springs and tweens attach to.** Changes are declarative: change a property in the view, and the diff
  animates it.

  | Scope | API |
  | --- | --- |
  | Whole element (layout, fill, border, shadow, corners, blur) | `el.motion(Spring)` |
  | Opacity | `el.opacity_motion(anim)` |
  | Offset | `el.offset_motion(anim)` |
  | Scale | `el.scale_motion(anim)` |
  | Rotation | `el.rotate_motion(anim)` |
  | Blur | `blur_motion` |
  | Element-level curve | `El::motion_curve` |
  | One commit's layout | `tx.motion(spring)` or `tx.motion_curve(Curve::tween(0.35, Easing::cubic(..)))` |
  | One commit's colours | `tx.color_motion(spring)` |
  | Jump with no animation | `tx.instant()` |
  | Land everything | `tx.settle()` |

  `anim` is anything that converts to `Anim`: a `Spring` or a `Curve`.
- **Properties:**
  - `.opacity(f)`;
  - transforms: `.offset(x, y)`, `.scale(s)`, `.rotate(rad)` about `.origin(x, y)`;
  - colours: `.fill`, `.color`, `.border`, which animate in OKLab;
  - presence: `.transition(Transition::..)` for enter and exit.
- **Hover:** `.hover_motion(enter, exit)`.
- **High frequency:** `Live<T>` + `.live_opacity`, `live_offset`, `live_scale`, `live_fill`, `live_rect`, optionally
  `.smooth(spring)`. `Tween::linear(from, to, duration)` + `.live_rect(&tween)` makes a timed bar.
- **Loops (spinners):** `.looping(LoopSpec::..)`, clock-driven with no view re-runs (`rune-motion/src/looping.rs`):

  | Spec | Effect |
  | --- | --- |
  | `LoopSpec::rotation(period)` | Spinner |
  | `LoopSpec::opacity(period, delay, low, high)` | Pulse |
  | `LoopSpec::slide(period, from, to).easing(..)` | Shimmer or indeterminate bar |
  | `LoopSpec::cycle(Cycle)` | Piecewise opacity at a capped fps |
  | `LoopSpec::sequence(Sequence)` | Finite keyframes |

  - The kit spinner is `icon(&ARC, size).looping(LoopSpec::rotation(0.9))` (`rune-kit/src/feedback.rs:89`).
  - The README says rotation loops apply to "icon quads". **UNVERIFIED** for arbitrary elements; use an icon or
    `.rotate` with a `Sequence` otherwise.
- **Finite keyframes:** `El::sequence(Sequence::new(&[Beat::new(0.0).opacity(0.0).scale(0.96), ..]).delay(0.1))`.
  It covers only opacity and scale, per-beat `Beat::easing`. The lower-level `rune_motion::Keyframes<T>` also
  exists.
- **Reduced motion:** loops hold a still pose.

### 23. Shadows

**Multiple shadows: yes.** `.box_shadow(Shadow { x, y, blur, spread, color, inset })` (`el.rs:253`,
`el/visuals.rs:89`) appends, so call it repeatedly for CSS-style shadow lists.

- **Inset: yes** (`inset: true`), rendered as analytic Gaussian shadows, outer and inset.
- `blur` follows CSS: `blur = 2σ`.
- "The first four shadows spring". **UNVERIFIED:** whether more than four render; they would at least not animate.
- `.shadow(y, blur, color)` is shorthand for an outer drop shadow.
- `.stuck_shadow(Shadow)` gives shadows that appear while a sticky header is stuck.
- rune-kit parses CSS `box-shadow` strings for theme data (`css.rs`).

### 24. Scrollbar styling

The core draws no scrollbars. rune-kit's `scroll_bar` draws one (`rune-kit/src/scroll_bar.rs`):

```rust
scroll_bar(&k, "rows-area", "scroll", viewport)   // or Kit::scroll_bar / ScrollBar::scroll_bar on a sized viewport
```

| Option | API |
| --- | --- |
| Thumb colours | `.thumb(color)`, `.thumb_hover(color)` |
| Width | `.width(w)`, `.hover_width(w)` |
| Horizontal bar | `.horizontal()` |
| Presets | `from_kit(&k)` (6 pt, 10 pt when hovered), `scroll_view(&k)` (always-overlay 4 pt pill), `native(thumb, hover)`, `neutral(dark)` |

- **Gutter reservation:** the `native` preset draws in an 8 pt strip beside the viewport (`gutter: true`), and the
  caller leaves that room.
- **Behaviour:** it follows the system "show scroll bars" setting (`rune::ScrollBars`: `Automatic`,
  `WhenScrolling`, `Always`; `Cx::scroll_bars()`). It handles dragging and paging and runs on live values.
- **Not configurable:**
  - Thumb radius is always half the widest width, a pill (`scroll_bar.rs:717`).
  - The track's inset, edge gap and minimum thumb length live in a private `Track`, with values fixed per preset.
  - There is no track colour.

  Custom values need a fork or our own bar. Ours could use `on_scroll_offset` + `Live` and `tx.scroll_to_instant`.

### 25. Selection highlight colour

**Answer:** yes, it's themable.

- `El::selection_color(Color)` (`el/text.rs:465`) applies to `selectable` text and text fields alike.
- The kit's colour is `k.selection()` (`kit.rs:262`).
- For Markdown, use `MarkdownStyle::selection`.
- It is set per element, so apply it at each selectable root, or through our own helper.

### 26. OS reduced motion

**Answer:** yes.

| Call | What it does |
| --- | --- |
| `cx.system_reduced_motion()` | The OS setting (`runtime/cx.rs:205`): macOS accessibility, Windows client-area animation, Linux GNOME/KDE settings. Refreshed on window focus changes |
| `cx.is_reduced_motion()` | The effective value |
| `cx.reduced_motion(bool)` | Overrides it for the current commit only; call it on every view run |

- Rune applies it automatically: travel snaps, opacity and colour use a 0.15 s fade, loops hold still, and
  `press_scale` is off.
- Tests use `rt.set_system_reduced_motion(..)`.

### 27. Fonts

- **Embedded default:** Inter 4.1 (Regular, Medium, SemiBold; `crates/rune/assets/`) on native.
  - IBM Plex Mono is bundled as a web fallback (`embedded-fonts`).
  - The default `families` are `("Inter", "Inter")`, so **mono defaults to Inter**. Set it, for example
    `families: ("Inter", "ui-monospace, Menlo")`.
  - The kit diff example uses `("Inter", "ui-monospace, Inter")`.
- **System fonts:**
  - `ui-monospace` in a `families` list, or `Family::SystemMono`, resolves to SF Mono on macOS, Cascadia Mono then
    Consolas on Windows, and fontconfig `monospace` (then DejaVu, Liberation, Noto) on Linux.
  - **There is no `system-ui`.** The font collection is created with `system_fonts: false` (`text.rs:263`), and
    only mono, symbol and script-fallback files are loaded.
  - On macOS, "System Font" (SF) is loaded as a symbol fallback, so `Family::Named("System Font")` likely works
    there. The source comment says `Family::Named("System Font").italic()` gets the real face. **UNVERIFIED**
    elsewhere.
  - For a system UI font on Windows or Linux (Segoe UI, Cantarell), embed it with `AppSpec::fonts`, or accept Inter.
  - Fonts can be swapped at runtime with `tx.set_font_families(sans, mono)`.
- **Font features:**
  - `TextStyle::features("'tnum' 1, 'ss01' 1")` (CSS `font-feature-settings` syntax).
  - `.variations("'wght' 500, 'opsz' 14")`.
  - `.optical_size(..)` / `.optical_sizing(..)`.
  - Kit Markdown tables use `tnum` by default (`table_tabular_figures`).
  - Mono text turns off `liga`, `clig` and `calt`.
