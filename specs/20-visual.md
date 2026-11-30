# 20 — D2 Visual system: tokens, themes, primitives, animation, theme editor

The design-token source of truth for every other UI spec. When another spec says "`--muted`", "`text-faint`", "`rounded-2xl`", "`shadow-float`", "Button lg icon" or "the default ease", it means the exact value defined here.

---

## 1. Scope

D2 covers:
- the CSS-variable token contract and how it resolves into one Rust `Theme`;
- the 16 built-in themes and user custom themes, plus their persistence;
- syntax colours, keyed per twinkleplop `TokenType` (`Theme::token(ty)`; the token → role map only seeds the role-based themes, I11);
- the global CSS rules (scrollbars, selection, title bar, modal lock, skeleton sheen, flash, prose);
- the small primitives: Button, SegmentedControl, PillSelect, Popover, Logo, FileIcon, StatusBadge, ChangeBar, StepChip, ToolText;
- ThemeToggle;
- the `/theme` editor;
- iconography;
- the two canvas animations: RainOrb and the hairline "sorter";
- the catalogue of every CSS transition and keyframe animation in the app.

Owned source files (✅ = read in full):

| File | Lines | |
|---|---|---|
| `src/routes/layout.css` | 509 | ✅ |
| `src/lib/themes/themes.ts` | 1085 | ✅ |
| `src/lib/themes/themes.test.ts` | 34 | ✅ |
| `src/lib/themes/nextstep.custom.css` | 29 | ✅ |
| `src/lib/themes/solaris-cde.custom.css` | 29 | ✅ |
| `src/lib/theme.svelte.ts` | 159 | ✅ |
| `src/lib/theme.svelte.test.ts` | 38 | ✅ |
| `src/routes/theme/+page.svelte` | 497 | ✅ |
| `src/routes/theme/+page.server.ts` | 37 | ✅ |
| `src/routes/theme/page.server.test.ts` | 13 | ✅ |
| `src/lib/components/Button.svelte` | 82 | ✅ |
| `src/lib/components/SegmentedControl.svelte` | 129 | ✅ |
| `src/lib/components/PillSelect.svelte` | 43 | ✅ |
| `src/lib/components/Popover.svelte` | 130 | ✅ |
| `src/lib/components/Logo.svelte` | 16 | ✅ |
| `src/lib/components/ThemeToggle.svelte` | 124 | ✅ |
| `src/lib/components/FileIcon.svelte` | 52 | ✅ |
| `src/lib/components/StatusBadge.svelte` | 26 | ✅ |
| `src/lib/components/ChangeBar.svelte` | 24 | ✅ |
| `src/lib/components/StepChip.svelte` | 38 | ✅ |
| `src/lib/components/ToolText.svelte` | 24 | ✅ |
| `src/lib/components/rain-orb/RainOrb.svelte` | 160 | ✅ |
| `src/lib/components/rain-orb/rainOrbEngine.ts` | 94 | ✅ |
| `src/lib/components/rain-orb/rainOrbCore.ts` | 150 | ✅ |
| `src/lib/components/rain-orb/rainOrb.worker.ts` | 28 | ✅ |
| `src/lib/hairline/kernel.js` | 717 | ✅ |
| `src/lib/hairline/sorter.js` | 175 | ✅ |
| `src/lib/assets/favicon.svg` | 1 | ✅ |
| `electron/icon.svg` (+ `icon.png`, `icon.icns` binaries) | 1 | ✅ |
| `src/app.html`, the theme pre-paint script | 64 | ✅ |
| `vite.config.ts`, the `themes()` plugin | 52 | ✅ |

Also read, but not owned:
- `+layout.svelte` (the CSS import order);
- `node_modules/@twinkleplop/theme-github/dist/{index.css,tokens.js}`;
- `node_modules/tailwindcss/theme.css` and the compiled `build/client/_app/immutable/assets/0.*.css`, for exact utility semantics;
- `storage.ts` and `modal.ts`;
- `GuideRunning.svelte` and `chat/Working.svelte`, the consumers of the two animations;
- every component, sampled by grep for icons, transitions and typography.

---

## 2. Crates and modules

Everything lives in `sloppy-app` (UI only). No backend crate needs colours.

```
crates/sloppy-app/src/ui/visual/
  mod.rs            re-exports; thread-local current theme: t(), begin_frame()
  css.rs            CSS value subset: decl lists, var(), color-mix(in oklab), colours, lengths,
                    box-shadow lists, font stacks, rule-subset parser (scrollbars, ::selection)
  theme.rs          Theme struct, base layers, resolve(), ThemeDef + themes.json loader,
                    mix(), theme_vars(), COPIED, token→role map, TokenStyle
  store.rs          ThemeStore (mode, picks, custom CRUD, tweaks, rules, preview, broadcast)
  motion.rs         easing curves + duration constants used app-wide, reduced_motion()
  type_.rs          text-role helpers (font sizes, weights, tracking)
  icons.rs          Icon enum → embedded SVG, icon(name, px, colour) rasteriser + cache
  primitives/       button.rs segmented.rs pill_select.rs popover.rs logo.rs file_icon.rs
                    status_badge.rs change_bar.rs step_chip.rs tool_text.rs spinner.rs bone.rs
  toggle.rs         ThemeToggle
  editor/           mod.rs (the /theme page), color_picker.rs, slider.rs, prompt.rs
  anim/             thread.rs (render thread → Pixels), rain_orb.rs,
                    hairline/{kernel.rs, sorter.rs, svg.rs}
crates/sloppy-app/assets/
  themes/themes.json            GENERATED (see §8 Verbatim assets)
  themes/nextstep.custom.css    verbatim
  themes/solaris-cde.custom.css verbatim
  theme/sample.diff             extracted verbatim
  icons/*.svg                   from the §7.9 table
  icon/icon.svg, icon.png, icon.icns, favicon.svg   verbatim
  hairline/kernel.js, sorter.js verbatim, a reference for the port and golden generation only
```

---

## 3. Provided interface

All of these are in `sloppy_app::ui::visual`. `S` is the window's state type. Components return a Rune `El`, and the caller chains `.key()`, `.on_press(..)` and so on, as Rune expects.

### 3.1 Tokens

```rust
/// The theme drawing this frame. Set once per view run by the root view (D1).
pub fn t() -> Rc<Theme>;
pub fn begin_frame(store: &ThemeStore, cx: &Cx<impl Any>);   // resolves (cached) and installs t()

pub struct Theme { /* §5.1, field names = CSS variable names in snake_case */ }
impl Theme {
    pub fn token(&self, ty: TokenType) -> TokenStyle;    // syntax colour+style; TokenType is D3a's (sloppy_diff::highlight)
    pub fn radius(&self, r: Radius) -> f32;              // px, see §6.3
    pub fn shadow(&self, s: Depth) -> &[Shadow];         // float/raised/pressed/sunken/strip/card
}
pub struct TokenStyle { pub color: Option<Color>, pub bold: bool, pub italic: bool,
                        pub underline: bool, pub strike: bool }   // color None = inherit
pub enum Radius { Xs, Sm, Md, Lg, Xl, Xxl, Full, Px(f32), Fixed4 /* Tailwind bare `rounded` */,
                  Calc { base: Box<Radius>, minus: f32 } }
pub fn alpha(c: Color, pct: f32) -> Color;               // Tailwind `x/NN` = color-mix(in oklab, x NN%, transparent)
pub fn mix_oklab(a: Color, pct_a: f32, b: Color) -> Color; // CSS color-mix(in oklab, a p%, b)
pub fn mix(a: Color, b: Color, t: f32) -> Color;           // themes.ts mix(): sRGB a·t + b·(1−t), round-half-even (D6 heat/baked line opacity)
pub const TITLE_BAR_INSET_MAC: f32 = 92.0;               // html.desktop .title-bar padding-left
```

### 3.2 Theme store

`ThemeStore` keeps the TS method names in snake_case:

```rust
pub use sloppy_core::types::theme::{ThemeMode, CustomTheme};   // contracts §3 (TS `Mode` in theme.svelte.ts)
pub enum ThemeSide { Light, Dark }                     // not the shared ask `Side`
pub struct ThemeStore { .. }
impl ThemeStore {
    pub fn load(prefs: &Prefs) -> Self;
    pub fn mode(&self) -> ThemeMode;
    pub fn is_dark(&self, system_dark: bool) -> bool;
    pub fn shown(&self, system_dark: bool) -> String;     // id on screen
    pub fn all(&self) -> Vec<CustomTheme>;                // built-ins (as {id,label,from:id}) then custom
    pub fn sides(&self) -> [(ThemeSide, &'static str /*"Light"|"Dark"*/, Vec<CustomTheme>); 2];
    pub fn find(&self, id: &str) -> Option<CustomTheme>;
    pub fn side_of(&self, id: &str) -> ThemeSide;
    pub fn is_built_in(&self, id: &str) -> bool;
    pub fn picked_for(&self, side: ThemeSide) -> String;
    pub fn set_mode(&mut self, mode: ThemeMode);
    pub fn pick(&mut self, id: &str, system_dark: bool);
    pub fn create(&mut self, of: &str, system_dark: bool) -> String;   // new custom id
    pub fn rename(&mut self, id: &str, label: &str);
    pub fn remove(&mut self, id: &str);
    pub fn tweaks(&self, id: &str) -> Option<String>;  pub fn set_tweaks(&mut self, id: &str, css: Option<String>);
    pub fn rules(&self, id: &str) -> Option<String>;   pub fn set_rules(&mut self, id: &str, css: Option<String>);
    pub fn set_preview(&mut self, id: Option<String>);   // the /theme editor's on-screen theme
    pub fn resolve(&self, system_dark: bool) -> Rc<Theme>; // cached on (version, system_dark)
    pub fn version(&self) -> u64;                        // bumped on every change
}
```

### 3.3 Primitives (§7)

```rust
pub struct Look { pub variant: Variant, pub size: Size, pub icon: bool, pub pressed: bool }
pub fn button(look: Look) -> El;                 // a <button>: focusable, role button, disabled via .disabled()
pub fn button_look(look: Look, el: El) -> El;    // buttonClass(): the same look on a link / summary
pub fn segmented<T: Copy + Eq + 'static, S>(p: Segmented<T, S>) -> El;
pub fn pill_select<T: Clone + Eq + 'static, S>(p: PillSelect<T, S>) -> El;
pub fn popover<S>(p: PopoverProps<S>, trigger: impl FnOnce(TriggerProps) -> El, body: impl FnOnce() -> El) -> El;
pub fn popover_panel() -> El;                    // the standard panel look (§7.4.5)
pub fn logo() -> El;
pub fn file_icon(path: &str) -> El;
pub fn status_badge(status: FileStatus) -> El;
pub fn change_bar(additions: u32, deletions: u32) -> El;
pub fn step_chip<S>(step: &StepChip, on_press: impl Fn(&mut S) + 'static) -> El;
pub fn tool_text(text: &str) -> El;
pub fn spinner(kind: Spinner, px: f32) -> El;
pub fn bone(w: Option<f32>, h: f32, radius: Radius) -> El;   // skeleton block with the sheen
pub fn icon(name: Icon, px: f32, color: Color) -> El;        // §7.9
pub fn rain_orb(p: RainOrbProps) -> El;                      // §7.10
pub fn sorter(p: SorterProps) -> (El, [f32; 5] /* screen */); // §7.11
pub fn flash_overlay(started_at: Instant, now: Instant) -> Option<Color>; // the 0.9s "flash" (§7.12)
pub fn theme_toggle<S>(store: fn(&mut S) -> &mut ThemeStore) -> El;
pub fn theme_editor<S>(..) -> El;               // the /theme route body + header (§7.13)
pub mod ty { /* text roles, §7.15 */ }
pub mod motion { /* easings + durations, §7.12 */ }
```

### 3.4 Events

- **Theme changed.** `ThemeStore::version()` changes. Every window re-runs its view (see D2-R20).
- **Assets.** Other specs use `assets/icons/*` only through `icon()`.

---

## 4. Consumed interface

| From | What |
|---|---|
| C `02-contracts.md` | `Prefs` store (C-R13): `get_str(key) -> Option<String>`, `set_str(key, &str)`, `remove(key)` (the old `writeText(key, null)`), arbitrary dynamic keys. Shared types `CustomTheme`, `ThemeDef`, `ThemeMode`, `FileStatus`, `DiffFile`, `ChangeMode`. |
| D3a `30-diff-engine.md` | `parse_diff(&str) -> Vec<DiffFile>`, `annotate_changes(&mut [DiffFile], ChangeMode::Tokens)`, `highlight_file(&mut DiffFile, None)` (in place, no whole-file sources). These are for the theme page's sample. Also `TokenType` (100 variants, with `as_str()`, `from_name()`, `COUNT` and `ALL` in TOKENS order), `TokenRole` and `role_of`, and `LineToken { start, end, ty }` on `DiffLine.tokens`. D2 colours a `LineToken` via `Theme::token(ty)`. |
| D3b `31-diff-viewer.md` | `FileDiff::new(files, 0, files_version, lens).sticky(false).expanded(true).build(s, cx)` for the theme preview (D3b §3). |
| D1 `10-shell.md` | Route `/theme` and "back" to the previous route. Window title. The title-bar drag regions. `begin_frame` is called at the top of every window's view. Window-level `on_key` for Escape routing to the popover stack. |
| D4 | `GuideRunning` consumes `sorter()` and `tool_text()`. `StepChip` data. |
| D5 / D8 | `chat/Working` consumes `rain_orb(size 20)`. D5 Editor uses `Theme::token` for in-field code colouring (the old `highlightCss()`). |

---

## 5. Local data models

### 5.1 `Theme`, the resolved token set

The field names are the CSS variable names in snake_case. The Rust keywords `mod` and `move` are written `r#mod` and `r#move`.

```rust
pub struct Theme {
    pub id: String,                 // the theme drawn (built-in id or custom-xxxxxxxx)
    pub from: String,               // built-in it draws as (its class): light|dark|<THEMES id>
    pub dark: bool,                 // the .dark class; also color-scheme
    // base colours (layout.css :root)
    pub canvas: Color, pub surface: Color, pub subtle: Color, pub line: Color,
    pub fg: Color, pub muted: Color, pub faint: Color,
    pub sidebar: Color,             // var(--surface) unless set
    pub control: Color,             // var(--surface) unless set: a raised button's face
    pub accent: Color,              // var(--fg)
    pub add: Color, pub del: Color, pub r#mod: Color, pub r#move: Color,
    // diff tints (color-mix in oklab over --surface)
    pub add_bg: Color, pub add_gutter: Color, pub add_quiet: Color, pub add_number: Color, pub add_novel: Color,
    pub del_bg: Color, pub del_gutter: Color, pub del_quiet: Color, pub del_number: Color, pub del_novel: Color,
    // ask ink
    pub ink: Color, pub ink_soft: Color, pub ink_wash: Color, pub ink_mark: Color, pub ink_mark_seen: Color,
    // depth: lists of box-shadows, empty = flat
    pub float: Vec<Shadow>, pub raised: Vec<Shadow>, pub pressed: Vec<Shadow>,
    pub sunken: Vec<Shadow>, pub strip: Vec<Shadow>, pub card: Vec<Shadow>,
    // shape
    pub radius: f32,                // px (0.625rem = 10)
    pub font_sans: FontStack, pub font_mono: FontStack,
    // syntax: --twp-<token> for the 100 TokenTypes of §6.6, indexed by `TokenType as usize`
    // (None = inherit = the row's text colour). Keyed PER TOKEN, not per TokenRole: see §6.6
    pub syntax: [Option<Color>; TokenType::COUNT],
    // what no variable reaches: scrollbars and selection, from *.custom.css and the user's rules
    pub scrollbar: ScrollbarStyle,  // every scroller
    pub page_scrollbar: ScrollbarStyle, // the page's own (html::-webkit-scrollbar)
    pub selection: Color,           // ::selection background
    pub selection_fg: Option<Color>,// ::selection color, from rules only
}
pub struct Shadow { pub inset: bool, pub x: f32, pub y: f32, pub blur: f32, pub spread: f32,
                    pub color: Color, pub fill: bool /* inset spread ≥ 100vmax: paints the whole box */ }
pub struct FontStack(pub Vec<String>);   // family names, unquoted; generic names kept as written
pub struct ScrollbarStyle { pub width: f32, pub track: Option<Color>, pub corner: Option<Color>,
                            pub thumb: Color, pub thumb_hover: Color, pub thumb_inset: f32 /*3*/,
                            pub thumb_radius: f32 /*999*/, pub thumb_shadow: Vec<Shadow> }
```

### 5.2 `ThemeDef`, as loaded from `themes.json`

This is the shared type `ThemeDef`, and C owns it. The JSON shape is `{id, label, dark, about, credit: string|null, roles: {role: "#rrggbb"}, shape: [[key, value], …]}`. `shape` is an ordered list of pairs, and its order matters for `theme_vars`.

### 5.3 `CustomTheme`

This is shared and C owns it. It is persisted as JSON in the old format:

```json
{"id":"custom-1a2b3c4d","label":"Vesper copy","from":"vesper","vars":"--canvas: #101010; …"}
```

`vars` is optional and omitted when absent. The keys are in the order `id, label, from, vars`.

### 5.4 CSS value subset (`css.rs`)

| Type | Meaning |
|---|---|
| `Decl { name: String, value: String }` | One declaration |
| `DeclList(Vec<Decl>)` | Parsed with browser `cssText` semantics: split on `;` at paren depth 0. Each piece is `name: value`: the name is trimmed, and the value is trimmed after the first `:`. Pieces with no `:`, an empty name or an empty value are dropped. **Only `--*` names are kept** (see gap G4). A duplicate name keeps the position of its first occurrence and takes the last value. |
| `serialize()` | `name: value;` joined by a single space. This is what `CSSStyleDeclaration.cssText` produces: `"--a: 1; --b: 2;"`. |
| `set(name, value)` | Replaces the value in place, or appends. |
| `remove(name)` | Removes the declaration. |
| `Cascade` | An ordered stack of `DeclList` layers (later wins). |
| `computed_text(name)` | The winning raw value with every `var(--x[, fallback])` substituted textually and recursively. This is the computed value of an unregistered custom property, as `getComputedStyle().getPropertyValue()` returns it. A cycle, or a missing variable with no fallback, makes it `None`. |
| Evaluators over `computed_text` | `color(text)`, `length_px(text)`, `shadows(text)`, `font_stack(text)` (§6.2). |

---

## 6. Behaviour

### 6.1 Cascade, from lowest to highest precedence (D2-R1)

The old app put every token on `<html>`, so every `var()` resolves on one element against the final values. A tweak of `--add` therefore changes `--add-bg` too. The Rust resolver reproduces this with a single `Cascade`, whose layers are listed below from lowest to highest precedence.

1. **`TAILWIND`** (from `@layer theme`):
   - `--spacing: 0.25rem`
   - `--font-sans: var(--sans-stack)`
   - `--font-mono: var(--mono-stack)`
2. **`GITHUB_LIGHT`**: `--twp-<k>: <github.light[k]>` for every key in `themes.json`'s `github.light`. Two details:
   - The key `background_color` becomes `--twp-background`.
   - `inherit` stays `inherit`.
3. **`GITHUB_DARK`**: the same, from `github.dark`. Only when `dark`.
4. **`ROOT`**: layout.css `:root`, verbatim (§6.4.1).
5. **`ROOT_DARK`**: layout.css `:root.dark`, verbatim (§6.4.2). Only when `dark`.
6. **`DEF`**: `parse(theme_vars(def))`, when `from` is one of the 14 `THEMES`. It is absent for `light` and `dark`.
7. **`VARS`**: `parse(custom.vars)`, when the theme drawn is a custom one.
8. **`TWEAKS`**: `parse(prefs["sloppy-diff:theme-css:" + id])`.

Then each `Theme` field is evaluated from `computed_text("--<field-name>")`. If a field fails to evaluate (bad syntax, cycle or missing var), it takes its value from the same cascade **without** layers 6–8. This is the plain built-in light or dark default. It differs from CSS, which would make the property invalid; this is gap G6.

The radius scale is not a variable lookup. It is code (§6.3) applied to the resolved `radius`.

`dark` and `from` come from the store: `from = built_in(find(id).from)`, falling back to `light`, and `dark = from.dark`.

### 6.2 Value evaluation (D2-R2)

**Colour**
- Use the `csscolorparser` crate for:
  - `#rgb`, `#rgba`, `#rrggbb` and `#rrggbbaa`
  - `rgb()` and `rgba()`, with comma or space syntax and an optional `/ a`
  - `hsl()`, `hwb()`, `lab()`, `lch()`, `oklab()` and `oklch()`
  - named colours and `transparent`
- Plus our own `color-mix(in oklab, A [p%], B [q%])`:
  - Percentages: if only one is given, the other is 100 − it. If neither is given, both are 50%. If both are given and they don't sum to 100, normalise them, and multiply the result's alpha by the sum ÷ 100.
  - **Premultiplied interpolation:**
    - α = pA·αA + pB·αB
    - each OKLab component = (pA·αA·cA + pB·αB·cB) / α
  - `transparent` has no components, so mixing X with transparent gives X at alpha p·αX. This is also what every Tailwind opacity modifier `x/NN` means.
- **sRGB ↔ OKLab:** use Björn Ottosson's matrices. sRGB is linearised with the 0.04045 / 12.92 / 2.4 curve. The OKLab result goes back to sRGB clamped to [0, 1] (clip, no gamut mapping), and then each channel is rounded to 8 bits. The golden values in §9.4 were made this way and match Chrome to within ±1 per channel.

```
lms = M1·rgb_lin ; lms' = cbrt(lms) ; lab = M2·lms'
M1 = [[0.4122214708,0.5363325363,0.0514459929],[0.2119034982,0.6806995451,0.1073969566],[0.0883024619,0.2817188376,0.6299787005]]
M2 = [[0.2104542553,0.7936177850,-0.0040720468],[1.9779984951,-2.4285922050,0.4505937099],[0.0259040371,0.7827717662,-0.8086757660]]
inverse: lms' = [L+0.3963377774a+0.2158037573b, L-0.1055613458a-0.0638541728b, L-0.0894841775a-1.2914855480b]; lms = lms'^3
rgb_lin = [[4.0767416621,-3.3077115913,0.2309699292],[-1.2684380046,2.6097574011,-0.3413193965],[-0.0041960863,-0.7034186147,1.7076147010]]·lms
```

**Length**
- `Npx` gives N.
- `Nrem` gives N·16.
- A bare `0` gives 0.
- Anything else fails.

**Shadows**
- The value is a comma-separated list at depth 0.
- Each item is `[inset] x y [blur [spread]] color`, with the colour first or last.
- Lengths are px, or `100vmax`: an inset item with spread ≥ 100vmax becomes `Shadow { fill: true }`.
- `0 0 #0000` and `none` mean an empty list.

**Font stack**
- Split on commas at depth 0, trim, and strip surrounding `'` or `"`.
- Examples:
  - `"Inter", var(--sans-stack)` → `["Inter", "ui-sans-serif", "system-ui", "-apple-system", "Segoe UI", "sans-serif"]`
  - `Helvetica, var(--sans-stack)` → `["Helvetica", …]`

**`inherit`** for a `--twp-*` token gives `None`.

### 6.3 Shape scales (D2-R3)

**Tailwind `@theme` radius scale**, from the resolved `radius` R in px:

| Name | Value |
|---|---|
| xs | R·0.25 |
| sm | R·0.5 |
| md | R·0.75 |
| lg | R |
| xl | R·1.5 |
| 2xl | R·2 |
| full | R·999 |

Notes:
- `full` is a pill when R > 0 and **square when R = 0**. This is deliberate, for NeXTSTEP and CDE.
- `Fixed4` is the bare Tailwind `rounded` = 4 px. It does not scale with the theme.
- `Px(n)` is fixed, e.g. ChangeBar's `rounded-[2px]`.
- `Calc { base, minus }` gives max(0, base − minus). It is used for:
  - `rounded-[calc(var(--radius-2xl)-8px)]`: rows and fields 8 px inside a panel
  - `rounded-[calc(var(--radius-md)-1px)]`: small chips
  - `rounded-[calc(var(--radius)*1.25)]`: written as `Px(R*1.25)` at the call site

At the default R = 10:

| xs | sm | md | lg | xl | 2xl | full | 2xl−8 | md−1 | R·1.25 |
|---|---|---|---|---|---|---|---|---|---|
| 2.5 | 5 | 7.5 | 10 | 15 | 20 | 9990 | 12 | 6.5 | 12.5 |

Neobrutalism (R = 5): xs 1.25, sm 2.5, md 3.75, lg 5, xl 7.5, 2xl 10. NeXTSTEP and Solaris CDE: all 0.

**The corner rule** from layout.css, for every UI spec:
- Panels, cards and dialogs are `2xl` (20).
- Rows 4 px inside a popover are `xl`.
- Rows and fields 8 px inside a panel are `2xl−8`.
- Buttons and tabs are always `full`.

**Spacing:** 1 Tailwind unit = `--spacing` = 4 px, so `p-1.5` = 6 px and `p-px` = 1 px. `--spacing` tweaks are not supported (gap G5). Every spec writes px.

**Breakpoints:**

| sm | md | lg | xl | 2xl |
|---|---|---|---|---|
| 640 | 768 | 1024 | 1280 | 1536 px |

**Containers:**

| max-w-sm | md | lg | 2xl | 3xl | 4xl | 6xl |
|---|---|---|---|---|---|---|
| 384 | 448 | 512 | 672 | 768 | 896 | 1152 |

### 6.4 Base token values (D2-R4)

#### 6.4.1 `ROOT` (layout.css `:root`), verbatim declarations

```
--radius: 0.625rem
--sans-stack: ui-sans-serif, system-ui, -apple-system, 'Segoe UI', sans-serif
--mono-stack: ui-monospace, 'SF Mono', 'JetBrains Mono', Menlo, Consolas, monospace
--canvas: #fafafa      --surface: #ffffff   --subtle: #f4f4f4   --line: #e6e6e6
--fg: #0a0a0a          --muted: #6e6e6e     --faint: #a6a6a6
--sidebar: var(--surface)
--accent: var(--fg)
--add: #1a7f37   --del: #cf222e   --mod: #9a6700   --move: #8250df
--add-bg: color-mix(in oklab, var(--add) 5%, var(--surface))
--add-gutter: color-mix(in oklab, var(--add) 16%, var(--surface))
--add-quiet: color-mix(in oklab, var(--add) 7%, var(--surface))
--add-number: color-mix(in oklab, var(--add) 80%, var(--fg))
--del-bg: color-mix(in oklab, var(--del) 5%, var(--surface))
--del-gutter: color-mix(in oklab, var(--del) 15%, var(--surface))
--del-quiet: color-mix(in oklab, var(--del) 7%, var(--surface))
--del-number: color-mix(in oklab, var(--del) 80%, var(--fg))
--add-novel: color-mix(in oklab, var(--add) 26%, var(--surface))
--del-novel: color-mix(in oklab, var(--del) 24%, var(--surface))
--ink: var(--fg)
--ink-soft: color-mix(in oklab, var(--fg) 45%, transparent)
--ink-wash: color-mix(in oklab, var(--fg) 6%, transparent)
--ink-mark: color-mix(in oklab, var(--fg) 62%, transparent)
--ink-mark-seen: color-mix(in oklab, var(--fg) 34%, transparent)
--float: 0 8px 30px -12px rgb(0 0 0 / 0.25)
--raised: 0 0 #0000
--pressed: var(--raised)
--sunken: 0 0 #0000
--strip: 0 0 #0000
--card: 0 0 #0000
--control: var(--surface)
```

#### 6.4.2 `ROOT_DARK` (layout.css `:root.dark`)

```
--canvas: #080808   --surface: #0d0d0d   --subtle: #1a1a1a   --line: #1a1a1a
--fg: #ececec       --muted: #8c8c8c     --faint: #555555
--add: #3fb950      --del: #f85149       --mod: #d29922      --move: #ab7df8
--add-bg: color-mix(in oklab, var(--add) 7%, var(--surface))
--add-gutter: color-mix(in oklab, var(--add) 20%, var(--surface))
--add-quiet: color-mix(in oklab, var(--add) 9%, var(--surface))
--del-bg: color-mix(in oklab, var(--del) 7%, var(--surface))
--del-gutter: color-mix(in oklab, var(--del) 19%, var(--surface))
--del-quiet: color-mix(in oklab, var(--del) 9%, var(--surface))
--add-novel: color-mix(in oklab, var(--add) 32%, var(--surface))
--del-novel: color-mix(in oklab, var(--del) 30%, var(--surface))
--float: 0 8px 30px -12px rgb(0 0 0 / 0.8)
```

`--add-number`, `--del-number` and the ink tokens are not redefined for dark. They keep the `:root` formulas, which resolve against the dark values.

#### 6.4.3 What the tokens mean

These meanings come from layout.css comments, and every spec relies on them.
- **canvas** is the page.
- **surface** is panels and the code.
- **subtle** is hovers, code blocks and the active segment.
- **line** is borders.
- **sidebar** is the panels beside the diff.
- **control** is a raised button's face.
- **fg** is text.
- **muted** is secondary text.
- **faint** is the quietest text: line numbers and hints.
- **accent** is the UI's own chrome. It is the text colour, so every hue on screen says something about the diff.
- **add / del / mod / move** mark added, removed, modified and moved.
- **\*-gutter** carries a changed line.
- **\*-bg** is the faint code tint when no tokens are marked novel.
- **\*-quiet** is a quieter tint.
- **\*-novel** is the changed-token highlight.
- **\*-number** is line numbers on changed lines.
- **ink** is Ask-AI drawing.
- **ink-mark** is the 2 px marker down asked lines.
- **ink-mark-seen** is that marker once seen.
- **float** is popovers and menus.
- **raised** is buttons (outline, danger and solid variants).
- **pressed** is a button held down.
- **sunken** is text fields.
- **strip** is bars along the top and over panels.
- **card** is a file's card.

#### 6.4.4 Tailwind utility → token mapping (`@theme inline`)

- **Colours:**
  - `bg-/text-/border-/ring-/fill-/stroke-{canvas, surface, subtle, line, fg, muted, faint, sidebar, control, accent, add, del, mod, move, ink, ink-soft, ink-wash}` → the field of the same name.
  - `x/NN` → `alpha(x, NN)`.
  - Arbitrary `bg-(--add-bg)` etc. → that field.
- **Shadows:** `shadow-{float, raised, pressed, sunken, strip, card}` → the field.
  - Tailwind composes `box-shadow: inset-shadow, inset-ring, ring-offset, ring, shadow`. A `ring-N ring-c` is an outside spread shadow `0 0 0 Npx c` drawn **above** the depth shadow.
  - `ring` with no colour uses currentColor.
- **Fonts:** `font-sans` → `font_sans`. `font-mono` → `font_mono`.
- **The rest:** the radius scale as in §6.3. The modal scrim `bg-black/25` = black at 25%. `bg-white` and `text-white` are literal white.

### 6.5 The 16 built-in themes (D2-R5)

`BUILT_INS` has three parts, in order:
1. `{id: light, label: "Sloppy Light", dark: false}`
2. `{id: dark, label: "Sloppy Dark", dark: true}`
3. the 14 `THEMES`, in this order:
   - light ones: `catppuccin-latte`, `high-contrast-light`, `neobrutalism`, `nextstep`, `rose-pine-dawn`, `solaris-cde`, `solarized-light`
   - dark ones: `catppuccin-mocha`, `gruvbox-dark`, `high-contrast-dark`, `kanagawa-dragon`, `nord`, `tokyo-night`, `vesper`

`light` and `dark` have no `ThemeDef`. They are layers 2–5 alone.

#### 6.5.1 Resolution algorithm for a `ThemeDef`

The JS/TS functions port to Rust as follows.

**`UI`**: `[canvas, surface, subtle, line, fg, muted, faint, add, del, mod, move, sidebar]`, in this order.

**`TOKENS`**: the 100 (token, role) pairs of §6.6, in order.

**`theme_vars(def) -> String`** (themeVars). These are the declarations a theme sets, as a style attribute holds them. Concatenate, then join with `"; "` and no trailing `;`:
1. for each key in `UI` that `def.roles` has: `--{key}: {roles[key].lower()}`
2. for each `(k, v)` in `def.shape`, in order: `--{k}: {v}`
3. for each `(token, role)` in `TOKENS`: `--twp-{token}: {roles[role].lower()}`

Roles name UI keys too: `fg`, `add`, `del` and `mod` appear as roles in `TOKENS`.

**`mix(a, b, t) -> "#rrggbb"`** is "a over b at t":
- Per channel: x = a·t + b·(1 − t), rounded **half to even**, formatted as two lowercase hex digits.
- Half-to-even means: if |x mod 1| == 0.5 and round(x) is odd, use round(x) − 1. Here round() is JS `Math.round`, i.e. floor(x + 0.5).
- `mix` runs only to build the theme data, which is pre-resolved in `themes.json`. Port it anyway and test it (§9.1), because it documents the data.

**`COPIED`** is what a copy of `light` or `dark` keeps. In order:
- `--canvas, --surface, --subtle, --line, --fg, --muted, --faint, --add, --del, --mod, --move` (UI without sidebar)
- `--radius`
- `--float`
- `--twp-{token}` for the 100 tokens, in `TOKENS` order

**`themeCss` / `highlightCss` / the `themes()` vite plugin** made the `virtual:themes.css` text. That CSS text is **not ported**, because its declarations are exactly `theme_vars(def)` and are fed into layer 6 directly.
- The selector semantics carry over:
  - a light theme is `:root.<id>` over the default light theme
  - a dark one is `:root.dark.<id>`, riding on `.dark`
  - anything not set falls back to the default of its side
- The generated comment, wrapped at 88 columns, is not needed.

#### 6.5.2 Sloppy Light, fully resolved (`id light`)

| token | value | token | value |
|---|---|---|---|
| canvas | `#fafafa` | add-bg | `#f4f9f5` |
| surface | `#ffffff` | add-gutter | `#dceade` |
| subtle | `#f4f4f4` | add-quiet | `#f0f6f0` |
| line | `#e6e6e6` | add-novel | `#c7ddc9` |
| fg | `#0a0a0a` | add-number | `#1c652e` |
| muted | `#6e6e6e` | del-bg | `#fff5f4` |
| faint | `#a6a6a6` | del-gutter | `#fde1df` |
| sidebar | `#ffffff` | del-quiet | `#fef1f0` |
| control | `#ffffff` | del-novel | `#fbd0cc` |
| accent | `#0a0a0a` | del-number | `#a32328` |
| add | `#1a7f37` | ink | `#0a0a0a` |
| del | `#cf222e` | ink-soft | `#0a0a0a` α .45 |
| mod | `#9a6700` | ink-wash | `#0a0a0a` α .06 |
| move | `#8250df` | ink-mark / ink-mark-seen | `#0a0a0a` α .62 / α .34 |
| radius | 10 px | float | `0 8 30 -12 rgba(0,0,0,.25)` |
| raised, pressed, sunken, strip, card | none | selection | `#0a0a0a` α .22 |
| font-sans | system UI stack | font-mono | ui-monospace stack |

Syntax (`github.light`):

| colour | tokens |
|---|---|
| `#0550ae` | boolean, number, attribute, builtin, constant, property, type, variant, attr_name, entity, selector_class, selector_id, selector_pseudo, heading, code, code_block, code_language, code_open, code_close, heading_marker, svelte_directive, output, prompt_prefix, bit, datetime, null |
| `#6e7781` | comment, doctype, hash, label, blockquote_marker, code_fence, front_matter_marker, hr, hard_break, block_scalar_header, doc_marker |
| `#1f2328` | identifier, punctuation, variable, bold, italic, strike, bold_open, bold_close, italic_open, italic_close, strike_open, strike_close, prompt, raw_code_block, raw_front_matter, raw_json, raw_markup, raw_script, raw_shell, raw_style, raw_svelte_expression, plain_scalar |
| `#cf222e` | keyword, operator, lifetime, unit, expression, svelte_block, format, attr_sigil, directive, tag |
| `#0a3069` | regex, string, template, autolink, link_text, url, url_link, url_title, autolink_open, autolink_close, link_text_open, link_text_close |
| `#953800` | class_name, namespace, parameter, css_variable, changed, changed_marker, list_marker |
| `#8250df` | decorator, function |
| `#116329` | tag_name, selector, inserted, inserted_marker, escape, string_escape, array_table_header |
| `#82071e` | deleted, deleted_marker |
| `#1a7f37` | task_marker |
| inherit | carriage_return, newline, space, tab (not part of the 100) |

#### 6.5.3 Sloppy Dark, fully resolved (`id dark`)

| token | value | token | value |
|---|---|---|---|
| canvas | `#080808` | add-bg | `#121712` |
| surface | `#0d0d0d` | add-gutter | `#1a2a1b` |
| subtle | `#1a1a1a` | add-quiet | `#131a13` |
| line | `#1a1a1a` | add-novel | `#213d23` |
| fg | `#ececec` | add-number | `#6bc472` |
| muted | `#8c8c8c` | del-bg | `#1b1211` |
| faint | `#555555` | del-gutter | `#331b19` |
| sidebar / control | `#0d0d0d` | del-quiet | `#1f1413` |
| accent / ink | `#ececec` | del-novel | `#4b231f` |
| add | `#3fb950` | del-number | `#fb776b` |
| del | `#f85149` | ink-soft / ink-wash | `#ececec` α .45 / α .06 |
| mod | `#d29922` | ink-mark / ink-mark-seen | `#ececec` α .62 / α .34 |
| move | `#ab7df8` | float | `0 8 30 -12 rgba(0,0,0,.8)` |
| radius | 10 px | selection | `#ececec` α .22 |

Syntax (`github.dark`):

| colour | tokens |
|---|---|
| `#79c0ff` | boolean, number, attribute, builtin, constant, property, type, variant, attr_name, entity, selector_class, selector_id, selector_pseudo, heading, code, code_block, code_language, code_open, code_close, heading_marker, svelte_directive, output, prompt_prefix, bit, datetime, null |
| `#8b949e` | comment, doctype, hash, label, blockquote_marker, code_fence, front_matter_marker, hr, hard_break, block_scalar_header, doc_marker |
| `#e6edf3` | identifier, punctuation, variable, bold, italic, strike, bold_open, bold_close, italic_open, italic_close, strike_open, strike_close, prompt, raw_code_block, raw_front_matter, raw_json, raw_markup, raw_script, raw_shell, raw_style, raw_svelte_expression, plain_scalar |
| `#ff7b72` | keyword, operator, unit, expression, svelte_block, format, attr_sigil, directive, tag |
| `#a5d6ff` | regex, string, template, autolink, link_text, url, url_link, url_title, autolink_open, autolink_close, link_text_open, link_text_close |
| `#ffa657` | class_name, **lifetime**, namespace, parameter, css_variable, changed, changed_marker, list_marker |
| `#d2a8ff` | decorator, function |
| `#7ee787` | tag_name, selector, inserted, inserted_marker, escape, string_escape, array_table_header |
| `#ffa198` | deleted, deleted_marker |
| `#3fb950` | task_marker |

#### 6.5.4 The 14 `THEMES`: resolved roles

`themes.json` holds these roles, lowercase hex. A role missing from a theme falls back to its side's default: `move` keeps the default hue, and `sidebar` takes the surface.

```
catppuccin-latte (light): canvas #e6e9ef, surface #eff1f5, subtle #ccd0da, line #bcc0cc, fg #4c4f69, muted #6c6f85, faint #8c8fa1, add #40a02b, mod #1e66f5, move #ea76cb, del #d20f39, comment #7c7f93, keyword #8839ef, operator #04a5e5, punct #7c7f93, string #40a02b, escape #ea76cb, regex #ea76cb, number #fe640b, boolean #fe640b, constant #fe640b, function #1e66f5, type #df8e1d, namespace #df8e1d, property #7287fd, variable #4c4f69, parameter #e64553, builtin #d20f39, tag #1e66f5, attribute #df8e1d, decorator #df8e1d, heading #1e66f5
high-contrast-light (light): canvas #ffffff, surface #ffffff, line #0f4a85, fg #292929, muted #696969, add #374e06, mod #006bbd, del #ad0707, subtle #ececec, faint #6e6e6e, move #800080, comment #515151, keyword #0f4a85, operator #000000, punct #292929, string #0f4a85, escape #ee0000, regex #811f3f, number #096d48, boolean #0f4a85, constant #02715d, function #5e2cbc, type #185e73, namespace #185e73, property #001080, variable #001080, parameter #001080, builtin #0f4a85, tag #0f4a85, attribute #264f78, decorator #0f4a85, heading #0f4a85
neobrutalism (light): canvas #dcebfe, surface #ffffff, subtle #dcebfe, line #000000, fg #000000, muted #404040, faint #737373, add #049e55, mod #af8f00, move #7a83ff, del #ff4d50, comment #737373, keyword #4c519e, operator #000000, punct #000000, string #038c4c, escape #9e3032, regex #9e3032, number #9e3032, boolean #9e3032, constant #9e3032, function #335c9e, type #7d6600, namespace #000000, property #000000, variable #000000, parameter #000000, builtin #4c519e, tag #335c9e, attribute #4c519e, decorator #4c519e, heading #000000
nextstep (light): canvas #aaaaaa, surface #ffffff, subtle #d4d4d4, line #777777, fg #000000, muted #333333, faint #555555, add #006000, mod #806000, move #600080, del #b00000, comment #555555, keyword #000000, operator #000000, punct #000000, string #555555, escape #555555, regex #555555, number #000000, boolean #000000, constant #000000, function #000000, type #000000, namespace #000000, property #000000, variable #000000, parameter #000000, builtin #000000, tag #000000, attribute #555555, decorator #555555, heading #000000
rose-pine-dawn (light): canvas #faf4ed, surface #fffaf3, subtle #f2e9e1, line #dfdad9, fg #464261, muted #797593, faint #9893a5, add #56949f, mod #d7827e, move #286983, del #b4637a, comment #797593, keyword #286983, operator #797593, punct #797593, string #ea9d34, escape #286983, regex #907aa9, number #ea9d34, boolean #d7827e, constant #ea9d34, function #d7827e, type #56949f, namespace #464261, property #56949f, variable #464261, parameter #907aa9, builtin #b4637a, tag #56949f, attribute #907aa9, decorator #907aa9, heading #56949f
solaris-cde (light): canvas #aeb2c3, surface #dbdce4, subtle #c2c5d2, line #575962, fg #000000, muted #34353a, faint #60626b, add #1f6b35, mod #7a5a00, move #574c8f, del #a8243a, comment #60626b, keyword #574c8f, operator #000000, punct #000000, string #863a5c, escape #2c5864, regex #2c5864, number #2c5864, boolean #2c5864, constant #2c5864, function #4f5e86, type #863a5c, namespace #000000, property #000000, variable #000000, parameter #000000, builtin #574c8f, tag #574c8f, attribute #4f5e86, decorator #4f5e86, heading #574c8f
solarized-light (light): canvas #eee8d5, surface #fdf6e3, subtle #eee8d5, line #dddccf, fg #657b83, muted #93a1a1, faint #bdc3bb, add #859900, mod #b58900, move #6c71c4, del #dc322f, comment #93a1a1, keyword #859900, operator #859900, punct #657b83, string #2aa198, escape #dc322f, regex #dc322f, number #2aa198, boolean #2aa198, constant #2aa198, function #268bd2, type #b58900, namespace #cb4b16, property #268bd2, variable #268bd2, parameter #268bd2, builtin #dc322f, tag #268bd2, attribute #657b83, decorator #cb4b16, heading #cb4b16
catppuccin-mocha (dark): canvas #181825, surface #1e1e2e, subtle #313244, line #45475a, fg #cdd6f4, muted #a6adc8, faint #7f849c, add #a6e3a1, mod #89b4fa, move #f5c2e7, del #f38ba8, comment #9399b2, keyword #cba6f7, operator #89dceb, punct #9399b2, string #a6e3a1, escape #f5c2e7, regex #f5c2e7, number #fab387, boolean #fab387, constant #fab387, function #89b4fa, type #f9e2af, namespace #f9e2af, property #b4befe, variable #cdd6f4, parameter #eba0ac, builtin #f38ba8, tag #89b4fa, attribute #f9e2af, decorator #f9e2af, heading #89b4fa
gruvbox-dark (dark): canvas #1d2021, surface #282828, subtle #32302f, line #3c3836, fg #ebdbb2, muted #a89984, faint #7c6f64, add #b8bb26, mod #fe8019, move #d3869b, del #fb4934, comment #928374, keyword #fb4934, operator #fe8019, punct #fe8019, string #b8bb26, escape #fe8019, regex #b8bb26, number #d3869b, boolean #d3869b, constant #d3869b, function #b8bb26, type #fabd2f, namespace #ebdbb2, property #83a598, variable #ebdbb2, parameter #83a598, builtin #fe8019, tag #fe8019, attribute #83a598, decorator #8ec07c, heading #b8bb26
high-contrast-dark (dark): canvas #000000, surface #000000, line #6fc3df, fg #ffffff, muted #b2b2b2, add #33ff2e, mod #f38518, del #ff008f, subtle #1f1f1f, faint #7c7c7c, move #c586c0, comment #7ca668, keyword #569cd6, operator #d4d4d4, punct #ffffff, string #ce9178, escape #569cd6, regex #d16969, number #b5cea8, boolean #569cd6, constant #9cdcfe, function #dcdcaa, type #4ec9b0, namespace #4ec9b0, property #9cdcfe, variable #9cdcfe, parameter #9cdcfe, builtin #569cd6, tag #569cd6, attribute #9cdcfe, decorator #569cd6, heading #6796e6
kanagawa-dragon (dark): canvas #0d0c0c, surface #181616, subtle #282727, line #393836, fg #c5c9c5, muted #9e9b93, faint #625e5a, add #76946a, mod #dca561, move #a292a3, del #c34043, comment #737c73, keyword #8992a7, operator #c4746e, punct #9e9b93, string #8a9a7b, escape #c4746e, regex #c4746e, number #a292a3, boolean #b6927b, constant #b6927b, function #8ba4b0, type #8ea4a2, namespace #8ea4a2, property #c4b28a, variable #c5c9c5, parameter #a6a69c, builtin #c4746e, tag #949fb5, attribute #c4b28a, decorator #b6927b, heading #8ba4b0
nord (dark): canvas #2e3440, surface #2e3440, subtle #3b4252, line #434c5e, fg #d8dee9, muted #9ca2ae, faint #4c566a, add #a3be8c, mod #ebcb8b, move #b48ead, del #bf616a, comment #616e88, keyword #81a1c1, operator #81a1c1, punct #eceff4, string #a3be8c, escape #ebcb8b, regex #ebcb8b, number #b48ead, boolean #81a1c1, constant #d8dee9, function #88c0d0, type #8fbcbb, namespace #d8dee9, property #d8dee9, variable #d8dee9, parameter #d8dee9, builtin #81a1c1, tag #81a1c1, attribute #8fbcbb, decorator #d08770, heading #88c0d0
tokyo-night (dark): canvas #16161e, surface #1a1b26, subtle #292e42, line #3b4261, fg #c0caf5, muted #737aa2, faint #545c7e, add #449dab, mod #6183bb, move #bb9af7, del #914c54, comment #565f89, keyword #9d7cd8, operator #89ddff, punct #a9b1d6, string #9ece6a, escape #bb9af7, regex #b4f9f8, number #ff9e64, boolean #ff9e64, constant #ff9e64, function #7aa2f7, type #2ac3de, namespace #7dcfff, property #73daca, variable #c0caf5, parameter #e0af68, builtin #f7768e, tag #bb9af7, attribute #73daca, decorator #7dcfff, heading #7aa2f7
vesper (dark): canvas #101010, surface #161616, subtle #1c1c1c, line #282828, fg #ffffff, muted #a0a0a0, faint #505050, add #99ffe4, mod #ffc799, del #ff8080, comment #575757, keyword #a0a0a0, operator #a0a0a0, punct #a0a0a0, string #99ffe4, escape #a0a0a0, regex #a0a0a0, number #ffc799, boolean #ffc799, constant #ffffff, function #ffc799, type #ffc799, namespace #ffc799, property #ffffff, variable #ffffff, parameter #ffffff, builtin #ffc799, tag #ffc799, attribute #a0a0a0, decorator #ffffff, heading #ffc799
```

#### 6.5.5 Metadata and shapes

Metadata:
- `about` and `credit` are only provenance. No UI shows them.
- Labels in list order:
  - light: Catppuccin Latte, High Contrast Light, Neobrutalism, NeXTSTEP, Rosé Pine Dawn, Solaris CDE, Solarized Light
  - dark: Catppuccin Mocha, Gruvbox Dark, High Contrast Dark, Kanagawa Dragon, Nord, Tokyo Night, Vesper

Only three themes have a shape. The values are verbatim and in order.

**neobrutalism**
- `radius: 5px`
- `font-sans: 'DM Sans', var(--sans-stack)`
- `float: 4px 4px 0 0 #000000`
- `card: 4px 4px 0 0 #000000`
- `raised: 2px 2px 0 0 #000000`
- `pressed: 0 0 #0000`

**nextstep**
- `radius: 0px`
- `font-sans: Helvetica, var(--sans-stack)`
- `control: var(--canvas)`
- `raised: inset 1px 1px 0 #ffffff, inset -1px -1px 0 #555555, 1px 1px 0 #000000`
- `pressed: inset 1px 1px 0 #555555, inset -1px -1px 0 #ffffff`
- `sunken: -1px -1px 0 #555555, 1px 1px 0 #ffffff`
- `card: -1px -1px 0 #555555, 1px 1px 0 #ffffff`
- `strip: inset 0 1px 0 #ffffff, inset 0 0 0 100vmax var(--canvas)`
- `float: inset 1px 1px 0 #ffffff, inset -1px -1px 0 #000000`

**solaris-cde**
- `radius: 0px`
- `font-sans: Helvetica, var(--sans-stack)`
- `control: var(--canvas)`
- `raised: inset 2px 2px 0 #dbdce4, inset -2px -2px 0 #575962`
- `pressed: inset 2px 2px 0 #575962, inset -2px -2px 0 #dbdce4, inset 0 0 0 100vmax #9497a6`
- `sunken: -1px -1px 0 #575962, 1px 1px 0 #dbdce4`
- `card: -1px -1px 0 #575962, 1px 1px 0 #dbdce4`
- `strip: inset 0 1px 0 #dbdce4, inset 0 0 0 100vmax var(--canvas)`
- `float: inset 2px 2px 0 #dbdce4, inset -2px -2px 0 #575962`

**How `strip` and `pressed` paint.** An inset shadow with a 100vmax spread paints the element's whole padding box, above its background and below its content. Inset shadows are listed top first. So:
- `strip` = background canvas, with a 1 px light line along the top.
- Solaris `pressed` = face `#9497a6` with the inverted bevel on top.

The Rust `Shadow { fill: true }` must be drawn that way: a fill over the background, then the other inset shadows in reverse list order, so the first is on top.

### 6.6 Syntax: token → role map, the D3a contract (D2-R6)

D3a owns `TokenType` (100 variants: the TOKENS keys, `as_str()` = the exact snake_case name), `TokenRole` and `role_of` (a verbatim copy of TOKENS). They live in `sloppy_diff::highlight`, and C lifts them into contracts. Each `DiffLine.tokens` entry is a `LineToken { start, end, ty: TokenType }`, a byte range.

**Colours are keyed per `TokenType`, not per `TokenRole`** (`Theme.syntax[ty as usize]`). There are two reasons:
1. **The default themes don't follow the role map.** Sloppy Light and Sloppy Dark take their syntax colours from twinkleplop theme-github, which colours each token on its own. Light examples:
   - `list_marker` is `#953800`, but its role keyword is `#cf222e`
   - `tag` is `#cf222e`, but its role type is `#0550ae`
   - `parameter`, `namespace` and `class_name` are `#953800`, but variable is `#1f2328`
   - `block_scalar_header` is `#6e7781`
   - `directive` is `#cf222e`, but its role decorator is `#8250df`
   - `plain_scalar` is `#1f2328`, but its role string is `#0a3069`

   In dark, `lifetime` is `#ffa657`. Colouring by role would change both defaults.
2. **Overrides are per token.** Custom themes' frozen `vars` and the user's tweaks set `--twp-<token>` (e.g. the editor's "Class" is `--twp-class_name`, separate from `--twp-type`). These parse into `syntax[TokenType::from_name(token)]`. Unknown token names are ignored.

`role_of` is used only to build the per-token table of the 14 `THEMES`: `syntax[ty] = roles[role_of(ty)]`. That table is exactly what `theme_vars(def)` emits and `themes.json` resolves, so D2 needs no `TokenRole` → colour field at runtime. The role column below says which `ThemeDef.roles` entry colours each token in those 14 themes. For `light` and `dark`, the twinkleplop tables in §6.5.2 and §6.5.3 colour each token instead.

`Theme::token(ty)` returns:
- `color`: `syntax[ty]`. `None` means inherit, i.e. the row's own text colour (`fg` on code rows). Text outside any `LineToken` (whitespace, gaps) is also drawn in the row's text colour.
- the style flags, which are **real** and the same in every theme. theme-github's CSS applies them on `.twinkleplop` (its `*_styles` tables):
  - `bold` for `bold`, `heading`, `heading_marker` and `hr` (font-weight bold)
  - `italic` for `italic`
  - `strike` for `strike` (line-through)
  - `underline` for `autolink`

  These only appear in markdown files.

twinkleplop's whitespace tokens `space`, `tab`, `newline` and `carriage_return` are not `TokenType`s; D3a emits no token for whitespace.

| role | tokens (100 total, order in `themes.json` `tokens`) |
|---|---|
| boolean | boolean |
| comment | comment, doctype, hash, label, blockquote_marker, code_fence, front_matter_marker, hr, hard_break, doc_marker |
| variable | identifier, variable, css_variable |
| keyword | keyword, lifetime, selector_pseudo, unit, list_marker, expression, svelte_block, prompt_prefix, attr_sigil, block_scalar_header |
| number | number, bit, datetime |
| operator | operator |
| punct | punctuation |
| regex | regex |
| string | string, template, autolink, code, code_block, link_text, url, url_link, url_title, autolink_open, autolink_close, code_open, code_close, link_text_open, link_text_close, plain_scalar |
| attribute | attribute, attr_name, svelte_directive |
| builtin | builtin |
| type | class_name, type, selector_class, code_language, tag |
| constant | constant, variant, selector_id, null |
| decorator | decorator, directive |
| namespace | namespace |
| parameter | parameter |
| property | property |
| function | function |
| escape | entity, escape, string_escape, format |
| tag | tag_name, selector |
| mod | changed, changed_marker |
| del | deleted, deleted_marker |
| heading | heading, heading_marker, array_table_header |
| add | inserted, inserted_marker, task_marker |
| fg | bold, italic, strike, bold_open, bold_close, italic_open, italic_close, strike_open, strike_close, output, prompt, raw_code_block, raw_front_matter, raw_json, raw_markup, raw_script, raw_shell, raw_style, raw_svelte_expression |

`highlightCss()` coloured code inside the rich-text fields (`.ProseMirror ::highlight(twp-<token>)`, colour only, no weight). In Rust, D5's Editor maps each `(start, end, TokenType)` from `token_ranges` to a `TextEdit::decorations` span with `Theme::token(ty).color`. No other D2 work is needed for it.

### 6.7 Theme store (D2-R7 … D2-R20)

**Prefs keys.** The localStorage keys are reused as `Prefs` keys, with the same strings and values. All values are text, and writing `None` removes the key.

| Key | Value |
|---|---|
| `sloppy-diff:theme` | `"light"` or `"dark"`. Absent = system. |
| `sloppy-diff:theme-light`, `sloppy-diff:theme-dark` | the picked theme id. Absent = that side's default. |
| `sloppy-diff:themes` | JSON `CustomTheme[]` |
| `sloppy-diff:theme-css:<id>` | tweaks: declarations text |
| `sloppy-diff:theme-rules:<id>` | CSS rules text |

The requirements:

- **D2-R7 Load.**
  - `mode`: `"light"` → Light, `"dark"` → Dark, absent → System. Any other value counts as **Light**, which matches what app.html drew. The menu then marks no mode as active.
  - `picked.light` and `picked.dark` are the raw strings, or None.
  - `custom` = JSON parse of `sloppy-diff:themes`. On a parse error, or if the key is absent, it is `[]`.
- **D2-R8 `all`** = the 16 built-ins as `{id, label, from: id}`, then `custom` in stored order.
- **D2-R9 `find(id)`** = the first in `all` with that id.
  - `built_in(id)` = the built-in with that id, or else `light`.
  - `side_of(id)` = Dark if `built_in(find(id)?.from ?? "light").dark`, else Light.
  - `is_built_in(id)` = the id is one of the 16.
- **D2-R10 `is_dark(system_dark)`**: System → `system_dark`; Dark → true; otherwise false. `system_dark` comes from `cx.system_dark()`.
- **D2-R11 `picked_for(side)`**: let p = find(picked[side]). If p exists and side_of(p) == side, return p.id. Otherwise return `"light"` or `"dark"`.
  - `shown(system_dark)` = picked_for(Dark if is_dark else Light).
- **D2-R12 `sides()`** = `[(Light, "Light", all filtered by side_of == Light), (Dark, "Dark", …)]`, keeping `all` order. So each side lists its default first, then its built-ins in `THEMES` order, then its custom themes.
- **D2-R13 `set_mode(mode)`**: store it, and write `sloppy-diff:theme` = None for System, or `"light"`/`"dark"`. Then bump the version (this replaces `apply()`).
- **D2-R14 `pick(id, system_dark)`**:
  1. side = side_of(id).
  2. picked[side] = id.
  3. Write `sloppy-diff:theme-<side>` = None if id == side's name (`"light"`/`"dark"`), else id.
  4. If (side == Dark) == is_dark(system_dark), bump the version. Otherwise call `set_mode(side)`.
  So picking a dark theme while light is showing switches the mode to Dark explicitly, even from System.
- **D2-R15 `create(of, system_dark) -> id`** makes a frozen copy.
  1. source = find(of) ?? all[0].
  2. own:
     - If source.id is one of the 14 `THEMES`: `theme_vars(def)`.
     - Else if source.vars is set: source.vars.
     - Else (source is `light` or `dark`): `join_vars(COPIED.map(|n| format!("{n}: {}", cascade.computed_text(n))))`. The cascade is the one **currently on screen**, i.e. the editor's preview of `of` with its tweaks.
  3. id = `"custom-"` + the first 8 hex chars of a random UUID v4.
  4. vars = join_vars(own, tweaks(source.id)).
  5. Push `{id, label: "{source.label} copy", from: source.from, vars}` and write `sloppy-diff:themes` = JSON of custom.
  6. Write `sloppy-diff:theme-rules:<id>` = rules(source.id). If that is None, the key stays absent.
  7. The new theme gets **no** tweaks key. Bump the version. This does not pick the theme.
- **D2-R16 `join_vars(parts…)`**: drop parts that are None or whitespace-only, and join the rest with `"; "`. No trimming and no de-duplication; a trailing `;` in a part is kept.
- **D2-R17 `rename(id, label)`**: only for a custom theme. Set the label, which may be empty, and write the custom JSON. The version is **not** bumped for re-resolution, but labels are re-read every frame.
- **D2-R18 `remove(id)`**:
  1. Drop it from custom and write the custom JSON.
  2. Write `theme-css:<id>` = None and `theme-rules:<id>` = None.
  3. For each side whose pick == id, set picked[side] = None and write `theme-<side>` = None.
  4. Bump the version. Shown falls back to the side's default.
- **D2-R19 Resolve**:
  - id = preview ?? shown(system_dark).
  - Build the cascade per §6.1, using `custom.vars` of `find(id)` and `tweaks(id)`.
  - Rules apply in this order, later winning:
    1. the `*.custom.css` rules of class `from` (§6.8)
    2. the user's `rules(id)`
  - Cache by `(version, system_dark)`.
  - On a theme change, apply the new colours **instantly**. Use `tx.instant()` or equivalent; do not let Rune spring-animate the colours, because the old app switched in one frame.
- **D2-R20 Sync across windows** (this was the `storage` and `sloppy-diff:theme` events).
  - There is one `ThemeStore` per process, `Arc<RwLock<ThemeStore>>`.
  - Every mutation bumps `version` and calls `AppHandle::update` on every open window, so each re-runs its view.
  - OS appearance changes reach each window through `cx.system_dark()`.
- **D2-R21 Before first paint** (the app.html pre-paint script). `ThemeStore::load` and `resolve` run in the window's `init`, before the first frame. If Rune exposes it, the window's clear colour is set to `canvas`, so the first frame never flashes the wrong colour.
- **D2-R22 Preview** (the `/theme` editor).
  - `set_preview(Some(editing))` makes the editor's theme the one drawn everywhere while the editor is open, whatever the mode or pick.
  - `set_preview(None)` on leaving restores the picked theme.
  - An OS appearance change while previewing does not override the preview. (The old app's listener would briefly redraw the picked theme here, which was a bug.)

### 6.8 Rules subset: `*.custom.css` and the user's "CSS rules" (D2-R23)

Arbitrary CSS rules cannot apply to a native UI, so this is gap G3. Rust parses a **subset**, and the same parser handles the two shipped `*.custom.css` assets.

**Parser behaviour**
- It removes `/* … */` comments.
- It ignores `@layer …;` statements and the contents of `@supports …{}` blocks.
- It unwraps `@layer base { … }`.
- It reads the `selector { decls }` blocks in source order. Later blocks win, but only per (target, property).

**Selectors.** An optional prefix of one of these is stripped:
- `:root.<id>`
- `:root`
- `html`
- `*`
- `:where(*)`
- `:where(html)`

These targets are then recognised:

| selector | target |
|---|---|
| `::-webkit-scrollbar` | scrollbar width and height, track background |
| `::-webkit-scrollbar-thumb` | thumb colour and box-shadow |
| `::-webkit-scrollbar-thumb:hover` | thumb hover colour |
| `::-webkit-scrollbar-corner` | corner colour |
| `::selection` | `background`/`background-color` → `selection`; `color` → `selection_fg` |

- Property values go through §6.2, so they may use `var(--x)` against the theme's cascade.
- A `:root.<id>` prefix only applies when `<id>` == `theme.from`. The shipped files rely on this, and user rules have no reason to use it.
- `html::-webkit-scrollbar*` with the `html` prefix targets only `page_scrollbar`. Every other prefix targets both `scrollbar` and `page_scrollbar`. The shipped `:root.nextstep ::-webkit-scrollbar` is a descendant selector, so it matches the html element's own scrollbar too.
- Everything else is ignored, without an error.

**Base scrollbar values** from layout.css:
- Every scroller:
  - width 10, track transparent, corner transparent
  - thumb: `alpha(fg, 22)`, hover `alpha(fg, 40)`, 3 px inset on each side (a transparent border with `padding-box` background), radius 999
- The page:
  - width 12, same thumb
  - the track starts 92 px down (`margin-top: spacing·23`)
  - the strip beside the header is painted canvas, with a `line` 1 px rule at y 47–48 continuing the header's bottom border. This is the gradient: canvas from 0 to 47, line from 47 to 48, canvas from 48 to 92, transparent after.
  - The room is always reserved (`scrollbar-gutter: stable`), so locking scroll under a dialog doesn't shift the page.

**Resolved theme scrollbars** (the base inset 3 px and radius 999 still apply, because the theme rules don't reset them):
- **nextstep**: width 13 / height 13, track `faint`, corner `faint`, thumb `canvas`, thumb_shadow `inset 1px 1px 0 surface, inset -1px -1px 0 fg`.
- **solaris-cde**: width 15, track `#9497a6`, corner `canvas`, thumb `canvas`, thumb_shadow `inset 2px 2px 0 surface, inset -2px -2px 0 line`.

**`::selection`**: `selection = alpha(accent, 22)` unless a rule sets it.

### 6.9 Global rules from layout.css (D2-R24)

- **Root.**
  - background `canvas`, text `fg`
  - greyscale antialiasing (`-webkit-font-smoothing: antialiased`)
  - default line-height 1.5 (Tailwind preflight)
  - default font `font_sans` at 16 px; almost every element sets its own size
  - `color-scheme` light or dark per `theme.dark`, which controls native form controls and scrollbars
- **`html.desktop`**: macOS only (Electron on Mac in the old app; `cfg!(target_os = "macos")` here).
  - The title bar (D1's 48 px strip, class `title-bar`) is a window drag region with `padding-left: 92px` for the traffic lights.
  - Interactive descendants are not drag regions: `a, button, input, select, textarea, label, summary, [role], [tabindex], [data-tab]`.
  - While **any popover anchored in the title bar is open, the whole title bar is not a drag region**, so a click on it closes the popover. D1 implements this with `PopoverStack::any_open_in(titlebar)` (§7.4).
- **`html.modal-open`**: while any modal dialog is open (a counter, so nested modals work), the page behind cannot scroll. Rune's `.modal()` already makes the background inert, and D1 also disables page scroll.
- **`[popover]` reset**: no UA chrome, so the panel is drawn by its content's classes.
- **Flash**: lines flashed on the way back from a question (D5 `ask/rows.ts` adds the class for 900 ms). An inset overlay of `alpha(fg, 14)` fades to nothing over **900 ms, CSS `ease-out` = cubic-bezier(0, 0, 0.58, 1)**. Use `flash_overlay(started, now)`.
- **Skeleton `.bone`** (D3b DiffSkeleton, D7 PrSkeleton):
  - Fill `line`, with a sheen band: a linear gradient at 100° of transparent 40% → `subtle` 50% → transparent 60%.
  - The band is sized 200 vw and pinned to the viewport. Its x-position animates from 100 vw to −100 vw over **1.6 s, CSS `ease-in-out` = cubic-bezier(0.42, 0, 0.58, 1), infinite**, so every bone lights up in step as one sweep crosses the screen.
  - Reduced motion: no animation.
  - Rust: one global phase. Each bone offsets the gradient by its own window x, from `cx.layout(key)`.
- **`.prose`** (markdown in guides, answers and PR text; D5 and D7 configure rune-kit `Markdown` with it):
  - `overflow-wrap: anywhere`.
  - Spacing:
    - `p + p`, `ul`, `ol` and `pre` have margin-top 0.5 em.
    - `ul` is disc and `ol` is decimal, with padding-left 1.25 em.
  - Code:
    - Inline `code` is mono, 0.88 em, padding 0.1 em 0.3 em, radius sm, bg `subtle`, colour `fg`.
    - `pre` scrolls on x, with padding 0.5 em 0.75 em, radius lg and bg `subtle`. `pre code` has no padding and no background.
  - Tables:
    - `table` is a block that scrolls on x, with margin-top 0.5 em, collapsed borders and 0.95 em text.
    - `th` and `td` have padding 0.25 em 0.6 em, a 1 px `line` border, left alignment and top alignment.
    - `th` has bg `subtle` and weight 600.
  - Links and rules:
    - `a` is `accent`, underlined, with a 2 px underline offset.
    - `hr` has margin 0.9 em 0 and border `line`.
    - `.answer > :first-child:has(+ hr)` is `fg` at weight 500: an answer's first block when an hr follows it.
  - Media:
    - `img` is inline-block, max-width 100%.
    - `video` is max-width 100%, max-height 480, radius lg.
  - Emphasis and headings:
    - `strong` is 600, `fg`.
    - `h1`–`h6` have margin-top 1 em, weight 600, line-height 1.3 and colour `fg`, but margin 0 for the first child (or the first child's first child).
    - `h1` is 1.1 em.
    - `h1` and `h2` have margin-top 1.25 em.
    - Headings are not otherwise sized.
  - Quotes and details:
    - `blockquote`, `details` and `.markdown-alert` have margin-top 0.5 em.
    - `blockquote` has padding-left 0.75 em and a 3 px `line` left border.
    - `summary` has a pointer cursor and is `fg`.
  - Other elements:
    - `kbd` is mono 0.85 em, with padding 0.05 em 0.35 em, a 1 px `line` border (2 px at the bottom), radius sm and colour `fg`.
    - Task-list `li` has no bullet, and its checkbox has margin 0 0.4 em 0 −1.25 em.
  - Alerts (`> [!NOTE]` and the like):
    - Padding 0.35 em 0.75 em, a 3 px left border in the alert colour, radius `0 md md 0`, and bg `alpha(alert, 6)`. The title is 600 in the alert colour.
    - Alert colours: note = `muted`, tip = `add`, important = `move`, warning = `mod`, caution = `del`.
  - Suggestions (`.suggested`):
    - margin-top 0.5 em, a 1 px `line` border, radius lg
    - the title has padding 0.3 em 0.75 em, a bottom border, 0.9 em text and colour `muted`
    - inner `pre` has margin 0 and radius 0
    - code is a block at least 1 line high
    - old lines: bg `del_bg` with an inset 3 px left bar of `del_gutter`; new lines: `add_bg` / `add_gutter`
- **`.page-column`** (owned by D1 SidebarLayout, used by D3b; the formula is here). The column is centred on the page, not between the panels, unless that brings it within 8 rem of one.
  - Inputs:
    - **W**: the width available between the panels' outer edges, i.e. the margin's 100%
    - **cap**: 1920 px; 960 px for `.narrow`; W under `.full-width`
    - **left** and **right**: the panels' widths
  - Formula:
    - free = max(0, W − cap)
    - slack = min(free, max(0, 2·free − 64))
    - gutter = min(128, slack/2)
    - max-width = W − slack
    - margin-left = clamp(gutter, (slack + right − left)/2, slack − gutter)

### 6.10 Theme editor behaviour (`/theme`, D2-R25 … D2-R34)

The editor is local state of the `/theme` page:
- `editing: String`, initially `store.shown(system_dark)`
- `tweaks: DeclList`
- `rules: String`
- `css_buffer` (the textarea's text)
- `values: HashMap<name, String>`
- `tweaked: Vec<name>`
- `fonts: HashMap<name, String>`
- `customized: Vec<id>`
- `copied: bool`

The constants:

```
GROUPS = [
  ("Surfaces", [("--canvas","Canvas"),("--surface","Surface"),("--subtle","Subtle"),("--line","Line"),("--sidebar","Sidebar")]),
  ("Text",     [("--fg","Text"),("--muted","Muted"),("--faint","Faint")]),
  ("Changes",  [("--add","Added"),("--del","Removed"),("--mod","Modified"),("--move","Moved")]),
  ("Syntax",   [("--twp-keyword","Keyword"),("--twp-string","String"),("--twp-comment","Comment"),
                ("--twp-function","Function"),("--twp-number","Number"),("--twp-type","Type"),
                ("--twp-class_name","Class"),("--twp-property","Property"),("--twp-tag_name","Tag"),
                ("--twp-operator","Operator"),("--twp-punctuation","Punctuation")]) ]
NAMES = all names in GROUPS order
FONTS = [("--font-sans","--sans-stack","Text font",["Inter","Geist","IBM Plex Sans","Helvetica Neue"]),
         ("--font-mono","--mono-stack","Code font",["JetBrains Mono","Fira Code","Berkeley Mono","Cascadia Code","IBM Plex Mono","Menlo"])]
SHAPE = ["--radius","--font-sans","--font-mono"]
px(v) = parse_float_prefix(v) * (if v.ends_with("rem") {16} else {1})   // JS parseFloat: leading number; NaN → see G8
first_font(stack) = stack.split(',')[0] with all ' and " removed, trimmed; "System" if it starts with "ui-"
family(name) = tweaks.get(name).map(first_font).unwrap_or("")
```

The requirements:

- **D2-R25 On entering, and whenever `editing` changes:**
  1. `store.set_preview(Some(editing))`.
  2. `tweaks = DeclList::parse(store.tweaks(editing) ?? "")`.
  3. `rules = store.rules(editing) ?? ""`.
  4. `refresh()`.
- **D2-R26 `read_values()`**:
  - values[n] = `cascade.computed_text(n)` trimmed, for NAMES + SHAPE. The cascade is the previewed one, so it includes the tweaks.
  - tweaked = the names in NAMES + SHAPE that `tweaks` contains.
  - fonts[n] = family(n).
- **D2-R27 `refresh()`** = `read_values()`, then `css_buffer = tweaks.serialize().replace("; ", ";\n")`.
- **D2-R28 `store_css(text)`**: `store.set_tweaks(editing, if text.trim().is_empty() { None } else { Some(text) })`. Then `customized` = ids in `all` that have a tweaks or rules key.
- **D2-R29 `save()`** = `store_css(tweaks.serialize())`, then `refresh()`.
  - `set(n, v)` = `tweaks.set(n, v)`, then save.
  - `reset(n)` = `tweaks.remove(n)`, then save.
  - `reset_all()` = clear tweaks, then save.
  - `set_font(n, stack, picked)`: if picked.trim() is non-empty, `set(n, "\"{picked.trim()}\", var({stack})")`. Otherwise reset(n).
- **D2-R30 `edit_css(text)`**, on every keystroke:
  1. `decls = text` with every match of `` ```\w* `` removed, then the regex `^[^{]*\{|\}` replaced by "" globally. That removes everything up to the first `{` (only when one exists, at the string start) and every `}`. This lets a pasted LLM reply with a code fence or `:root { }` work.
  2. `tweaks = DeclList::parse(decls)`.
  3. `store_css(decls)`. The raw stripped text is stored, not normalised.
  4. `read_values()`.
  5. **The buffer is left as typed.**
  - On blur, `refresh()` rewrites the buffer from the normalised tweaks.
- **D2-R31 `edit_rules(text)`**: `rules = text`; `store.set_rules(editing, None-if-blank-else-text)`; recompute customized. The preview re-resolves.
- **D2-R32 `create()`**: `editing = store.create(editing, system_dark)`. The copy of `light`/`dark` reads the on-screen cascade (D2-R15). Recompute customized.
  - **`remove()`**: `from = find(editing).from ?? "light"`; `store.remove(editing)`; `editing = from`; recompute.
- **D2-R33 The LLM prompt** (`prompt()`). The `template` is each group joined by `"\n\n"`. Each group is:
  - a header line `/* {group.label} */`
  - then one line per token: `{name}: {values[name]}; /* {label} */`, joined with `"\n"`

  The full text is verbatim below. `{side}` is `light` or `dark` (`side_of(editing)`), `{label}` is `current.label`, or `theme` if that is empty or missing, and `{radius}` is `px(values["--radius"] ?? "8px")` printed as a JS number (`10`, `5`, `0`, `12.5`):

```
I'm theming a code review app, a diff viewer with syntax highlighting. Make me a {side} colour theme in the style I name at the end.

Fill in this template, its values are the current {label}'s. Reply with only the CSS declarations, one per line, every colour a 6-digit hex like #1f1f28.

{template}

What they're for:
- --canvas is the page, --surface panels and the code, --subtle hovers and code blocks, --line borders, --sidebar the panels beside the diff (the surface unless set).
- --fg is text, --muted secondary text, --faint the quietest (line numbers, hints). --fg and --muted have to stay readable on --surface.
- --add, --del, --mod and --move mark added, removed, modified and moved code. Line backgrounds are mixed from them over --surface, so pick hues that stay clear there.
- --twp-* colour the syntax. Any other --twp-<token> can be set too, such as --twp-constant, --twp-variable, --twp-parameter, --twp-builtin, --twp-attribute or --twp-regex.
- If the style has a shape of its own, --radius sets every corner ({radius}px now, 0 is square), and --font-sans and --font-mono a font, written as "Font Name", var(--sans-stack) or "Font Name", var(--mono-stack) so there's a fallback.
- It can give the page depth with box-shadows, 0 0 #0000 being none: --raised for buttons, --pressed for one held down, --sunken for text fields, --strip for the bars along the top and over panels, --card for a file's card, and --control for a button's face colour.

The theme I want: 
```

  The text ends with `"The theme I want: "`, including the trailing space and no newline.
  - "Copy LLM prompt" calls `tx.copy(prompt())` then D3b's `clear_last_copy()` (I9), ignoring failure, and sets `copied = true` for **1200 ms**.
- **D2-R34 Leaving the page**: `store.set_preview(None)`. "Back" goes to the URL the editor was entered from, or `/` if none (D1 routing). The window title while on the page is `Theme · sloppy diff`.

The sample diff (the `/theme` load):
- It is the `SAMPLE` text, a verbatim asset (`assets/theme/sample.diff`).
- `parse_diff`, then `annotate_changes(Tokens)`, then `highlight_file(&mut files[0], None)`.
- It is computed once (a `OnceLock`, held as `Arc<Vec<DiffFile>>` with one fixed `files_version`) and passed to `FileDiff::new`.

---

## 7. UI

### 7.1 Button

`Look { variant: Outline, size: Md, icon: false, pressed: false }` is the default. `type="button"`.

**Base**
- inline-flex, no shrink, centred, gap 6, radius `full`, no wrapping
- disabled: opacity 0.4, and none of the hover or active styles below

**Sizes** (height × horizontal padding × font size, or the square side when `icon`)

| size | text | icon |
|---|---|---|
| xs | h20, px 8, 11 px | 20×20 |
| sm | h24, px 10, 11.5 px | 24×24 |
| md | h28, px 12, 12 px | 28×28 |
| lg | h32, px 14, 12 px | 32×32 |

**Variants** (rest / hover / active (mouse held) / `pressed`)

| variant | rest | hover | active | pressed |
|---|---|---|---|---|
| outline | 1 px `line` border, bg `control`, text `muted`, shadow `raised` | border `muted`, text `fg` | shadow `pressed` | border `muted`, text `fg` |
| danger | 1 px `line` border, bg `control`, text `muted`, shadow `raised` | border `alpha(del, 50)`, text `del` | shadow `pressed` | — |
| solid | bg `accent`, text `surface`, weight 500, shadow `raised` | opacity 0.9 | shadow `pressed` | — |
| tint | bg `alpha(accent, 10)`, text `accent`, weight 500 | bg `alpha(accent, 15)` | — | — |
| ghost | no bg, text `muted` | bg `subtle`, text `fg` | — | bg `subtle`, text `fg` |

**Other behaviour**
- There are no transitions. Hover and press apply instantly.
- Focus: keyboard-only focus ring. The old app used the UA default; use Rune `.focus_ring()` with 2 px `accent` at 1 px offset, following the radius (gap G9).
- Icon-only buttons **must** have an accessible label.
- `button_look` applies the same look to a link-like element (`<a>`/`<summary>` in the old app).
- `title` → `.help(text)` tooltip.

### 7.2 SegmentedControl

`Segmented<T, S> { options: Vec<Opt<T>{value, label, title: Option}>, value: T, on_change: fn(&mut S, T), on_press: Option<fn(&mut S, T)>, size: Sm|Md(default)|Lg, text: Sm|Md(default), label: Option<&str> (group a11y name), ghost: bool, icon_only: bool, keep_focus: bool, before/after: Option<fn(&Opt<T>) -> El> }`

**Root**
- a relative flex row with no shrink and role `group`
- not ghost: 1 px `line` border and bg `surface`; ghost has no box
- radius `full`
- padding: sm 1 px, md 2 px, lg 2 px

**Items**
- centred, gap 6, no wrapping, radius `full`
- height: sm 20, md 24, lg 28
- text: `sm` → px 8, 11.5 px; `md` → px 10, 12 px; icon_only → px 6
- active: `fg`; inactive: `muted`, hover `fg`
- colour transition 200 ms, cubic-bezier(0.4, 0, 0.2, 1)
- `aria-pressed` = active
- tooltip = `title`, or the label when icon_only
- icon_only: the a11y name is the label, and only `before` is drawn

**Label width**
- The label is drawn in a two-layer stack: an invisible weight-500 copy and the visible label (weight 500 when active).
- So the width is always the medium width, and picking an option never shifts the others.

**Pill** (the sliding background)
- absolute, `subtle`, radius `full`
- vertical inset: sm 1, md and lg 2
- x = the active item's left edge inside the root, including the root padding; width = the active item's width
- It is measured from the last layout (`cx.layout(item_key)`). Before the first measurement, the active item draws its own `subtle` bg instead.
- Moving between options animates `translate` and `width` over 200 ms, Tailwind `ease-out` = cubic-bezier(0, 0, 0.2, 1).
- The first placement is instant: it appears where it is, and only moving slides.
- Reduced motion: no animation.
- It re-measures when item content changes width.

**Input**
- Pointer-down calls `on_press(value)`. With `keep_focus`, pointer-down does not move focus (the old `preventDefault`).
- Click calls `on_change(value)`.

### 7.3 PillSelect

This is a native select drawn as a pill. `PillSelect<T,S> { options: [{value, label, title?}], value, on_change, label (a11y name and tooltip), disabled }`.

**Look**
- h24, max-width 160, width fits the current label
- radius `full`, 1 px `line` border, bg `control`
- padding-left 10, padding-right 24, 11.5 px `muted`
- hover: border `muted`, text `fg`
- focus: border `accent`, no outline
- disabled: opacity 0.5

**Chevron**
- Icon `caret-down`, 12 px, `muted`, 6 px from the right, vertically centred, not hit-testable.

**Other behaviour**
- Tooltip: `"{label}: {current.title}"` if the current option has a title, else `label`.
- The pill shows the label of the option whose value equals `value`, not "the first option", because options can arrive later.
- Opening:
  - On macOS and Windows: `tx.popup_menu` with one item per option, the current one checked.
  - Elsewhere: ~~a rune-kit `Menu` in a Popover~~ **Cancelled (2026-11-29, §10):** no kit `Menu`; the fallback is our own. Option `title`s are not shown in the native menu.

### 7.4 Popover

`PopoverProps<S> { key, open: bool, set_open: fn(&mut S, bool), align: Start(default)|End, offset: f32 = 8, side: Bottom(default)|Left, panel: El-modifier (classes the caller gives, e.g. popover_panel().w(160)) }`. The trigger closure gets `TriggerProps { id, expanded: bool }`, and the caller spreads these onto its button. Clicking the trigger toggles open. The a11y role is `aria-haspopup=dialog`, with `aria-expanded` and `aria-controls`.

**D2-R35 Body**
- The body is built **only while open**, so it mounts fresh and can take autofocus.
- It is drawn in an overlay layer above everything: sticky headers, dialogs and the title bar. Use `.raise()`/overlay.
- On the first frame it is unplaced: opacity 0 and not hit-testable, but children can still take focus. From the next frame it sits at the measured position.

**D2-R36 Placement**, in window px with margin m = 8.

```
side == Left:
  top  = max(m, min(btn.top, win_h - box.h - m))
  left = max(m, btn.left - offset - box.w)
side == Bottom:
  top = btn.bottom + offset
  if top + box.h > win_h - m && btn.top - offset - box.h > m { top = btn.top - offset - box.h }
  left = if align == End { btn.right - box.w } else { btn.left }
  left = max(m, min(left, win_w - box.w - m))
```

Placement is recomputed when the body's size changes (a filtered list shrinks), on any scroll in any scroller, and on window resize. Rune's `El::anchored(key, ..)` (flip and shift) may be used **only if** it reproduces these numbers (§9.6). Otherwise compute it from `cx.layout(trigger_key)` and `cx.layout(body_key)`.

**D2-R37 Dismiss** (the old native `popover="auto"`). A process-wide `PopoverStack` of open popovers records each one's parent, i.e. the popover it was opened inside.
- **Escape** closes the topmost open popover only.
- **Pointer-down outside**:
  1. Find the deepest open popover whose body rect, or whose trigger rect, contains the point.
  2. Close every popover above it in the stack.
  3. If none contains the point, close them all.
  4. The pointer event still reaches whatever is under it; light dismiss does not swallow the click.
- **The trigger itself** toggles, and never counts as "outside" for its own popover.
- **Opening** a popover closes every open popover that is not its ancestor.
- **Focus**: when a popover closes while focus is inside it, focus returns to its trigger.
- **External close**: `open` can change from outside (a pick closes it), and the stack follows the state.

**D2-R38 `popover_panel()`**, the standard look:
- radius `2xl`, 1 px `line` border, bg `surface`, shadow `float`
- the caller adds padding: `p-1` (4) for menus, `p-3` (12) for forms

### 7.5 Logo

- A 24×24 icon (`logo`), coloured `fg`, with 4 px right margin.
- a11y: role img, label "sloppy diff".
- The source path is the "s" of the app icon, with a stroke width of 103 in viewBox `100 100 824 824`, so its strokes land on whole pixels at 24 px.

### 7.6 FileIcon, StatusBadge, ChangeBar, StepChip, ToolText

**FileIcon(path)**
- 14×14, coloured currentColor (the parent's text colour), aria-hidden.
- Match `path.to_lowercase()` against these marks in order. The first match wins:

| regex | mark |
|---|---|
| `\.[cm]?tsx?$` | TS |
| `\.[cm]?jsx?$` | JS |
| `\.svelte$` | S |
| `\.(h\|hh\|hpp\|hxx)$` | H |
| `\.(cc\|cpp\|cxx)$` | C+ |
| `\.c$` | C |
| `\.mm?$` | M |
| `\.json$` | {} |
| `\.md$` | MD |
| `\.(css\|scss)$` | # |
| `\.html$` | <> |
| `\.py$` | PY |
| `\.rs$` | RS |
| `\.go$` | GO |
| `\.(sh\|zsh\|bash)$` | $ |

- With a mark:
  - a 14×14 rect with radius 3, filled currentColor at opacity 0.14
  - the mark text centred at (7, 7.4) with a middle baseline, `font_sans` weight 700, size 6.5 for 2 characters and 8 for 1, filled currentColor
- Without a mark: icon `file-page`, a folded-corner page (stroke 1.2, round joins).

**StatusBadge(status)**
- 16×16 grid-centred, radius `md−1`, 1 px border.
- Text: mono 9 px, line-height 1, weight 600.
- Tooltip: the status word (`modified`, `added`, `deleted`, `renamed`, `copied`).
- Letters: M / A / D / R / C.
- Colour X: added = `add`, deleted = `del`, modified = `mod`, renamed and copied = `move`. Border `alpha(X, 40)`, bg `alpha(X, 10)`, text X.

**ChangeBar(additions, deletions)**
- Five blocks, each 7×7 with a fixed 2 px radius and a 1 px gap. aria-hidden.
- Algorithm:
  - total = a + d; filled = min(5, total); added = 0 if total == 0, else round(filled·a / total), rounding half up.
  - Block i is `add` if i < added, `del` if i < filled, and `line` otherwise.

**StepChip({n, title, href, done})**
- A 16 px circle with a 1 px border. Text 9.5 px, weight 500, tabular numerals.
- done: border and bg `add`, text `surface`, hover opacity 0.8. Shows icon `check` at 8 px with stroke 2.5.
- not done: border `line`, text `muted`, hover border `muted` and text `fg`. Shows `n`.
- Tooltip: `Step {n}: {title}` + `, reviewed` when done.
- a11y label: `Also in step {n}: {title}`.
- Activates like a link: `on_press` navigates to `href` (D4).

**ToolText(text)**
- If the text matches `^(Reading) (.+)$`:
  - "Reading", no shrink, then a gap of 6, then a chip.
  - The chip has radius `md−1`, a 1 px `line` border, bg `surface`, padding 1 / 6 / 1 / 4 (top, right, bottom, left), and a gap of 4.
  - Inside the chip: a FileIcon, then the path truncated **from its start** (`.truncate_head()`, so the file name stays visible), with the full path as a tooltip.
- Otherwise: a single line truncated at the end, with the text as a tooltip.
- min-width 0, so it can shrink in rows.

### 7.7 ThemeToggle

**Trigger**: Button `lg` icon, `pressed` while open, tooltip "Theme", a11y "Theme". The icon is the current mode's: `mode-system`, `mode-light` or `mode-dark`, at 14 px.

**Popover**
- align End, w 160, `popover_panel()` with padding 4.
- `item(active)` style: full-width row, gap 8, radius `xl`, px 10, py 6, 12 px, hover bg `subtle`. Active: weight 500, `fg`. Inactive: `muted`, hover `fg`.

**Popover contents, in order**
1. **Three mode items**, each showing its icon and label (System / Light / Dark), with `aria-pressed` set on the active one. Choosing one does `set_mode` and closes the popover.
2. **A separator**: vertical margin 4, 1 px `line` top border.
3. **"Theme" item.** This opens a nested popover: side Left, offset 6, w 160, max-h 60% of window height, scrolls on y, `popover_panel()` with padding 4. The trigger row uses `item(themes_open)` and shows:
   - icon `theme-drop`
   - "Theme"
   - right-aligned, truncated, `faint`: the label of `shown`

   Inside, for each side (Light, then Dark):
   - a header: 10.5 px, weight 500, tracking +0.025 em, `faint`, uppercase, gap 6, px 10, padding-bottom 4, with icon `mode-light` or `mode-dark` and the text "Light" or "Dark". The first header has padding-top 6. The second has margin-top 4, a 1 px `line` top border and padding-top 10.
   - then one `item(id == picked_for(side))` per theme, with its label truncated. Choosing one does `pick(id)` and closes **both** popovers.
4. **"Customize…" link** with icon `palette`. It navigates to `/theme` and closes the popover.

### 7.8 Theme editor page (`/theme`)

**Header** (sticky, z 20)
- h48, flex, centred, gap 12, 1 px `line` bottom border, bg `canvas`, px 16, shadow `strip`
- class `title-bar`: the drag region with the 92 px mac inset
- contents:
  - a Back link: `button_look(lg, icon)` with icon `chevron-left-theme` at 14 px, tooltip and a11y "Back"
  - an h1: "Customize theme", 13 px, weight 500

**Main**
- centred, max-w 1152, px 16, py 24, gap 32
- At ≥ 1024 px (lg): two columns, 288 px and fill, top-aligned. Below that: one column.

**Left column** (gap 24)

1. **Theme list.** For each side:
   - an h2 eyebrow: 11 px, weight 500, tracking +0.025 em, `faint`, uppercase, margin-bottom 6. The second side's has margin-top 20.
   - rows with a 1 px gap. Each row is a button, h32, full width, radius `lg`, px 10, 12.5 px, gap 8, `aria-pressed`.
     - Active: bg `subtle`, weight 500, `fg`. Inactive: `muted`, hover bg `subtle` and text `fg`.
     - Content: the label truncated, or "Untitled" if empty. Right-aligned: 11 px, weight 400, `faint`, made of `["In use" if id == shown, "Customized" if in customized]` joined by `" · "`.
   - Clicking a row sets `editing`.

   After the list, a "New theme" row in the same row style (inactive), with margin-top 4. It shows icon `plus` at 12 px with stroke 1.5. Its tooltip is `A copy of {current.label || 'this theme'} to make your own`. It calls `create()`.
2. **Name row**: h28, gap 12, margin-bottom −12.
   - Built-in theme: h2, 12 px `muted`: **`{label}`** (weight 500, `fg`) followed by " colours".
   - Custom theme: a text input with:
     - flex 1, h28, radius `md`, 1 px `line` border, bg `surface`, px 8, 12.5 px, weight 500, `fg`, shadow `sunken`
     - focus: border `muted`, no outline
     - placeholder "Untitled", a11y "Theme name"
     - typing calls `rename` live

     Then a "Delete" text button, 12 px `muted`, hover `del`, which calls `remove()`.
   - If `tweaked` is non-empty: "Reset all", right-aligned, 12 px `muted`, hover `fg`.
3. **Shape.** An eyebrow "Shape", then rows of h32 with gap 10:
   - **Corners**:
     - a label 64 px wide, 12.5 px (weight 500 `fg` if tweaked, else `muted`)
     - a slider (flex 1, range 0–20, step 1, value `px(values[--radius] ?? "0")`, track and thumb in `fg`, a11y "Corners"). Each change calls `set("--radius", "{v}px")`.
     - the value: 36 px wide, right-aligned, mono 11 px `faint`, `"{px}px"`
     - the reset button
   - **Text font / Code font**:
     - the label, styled the same way
     - a combobox input: flex 1, h28, radius `md`, 1 px `line` border, bg `surface`, px 8, 12 px `fg`, shadow `sunken`, placeholder in `faint` = `first_font(values[name] ?? "")`, no spellcheck, value `fonts[name]`, the suggestions from FONTS
     - committing (Enter or blur, the old `change`) calls `set_font`
     - the reset button
4. **The four colour groups.** Each has an eyebrow (the group label), then rows of h32 with gap 10:
   - a swatch button 24×24 with radius `md`, a 1 px `line` border and shadow `sunken`. The inner swatch has radius `md−1` and shows `values[name]` parsed as a colour (black if unparseable, as `<input type=color>` does). Clicking it opens the colour picker (§7.8.1) with that value. Each change calls `set(name, "#rrggbb")`. a11y = the token label.
   - the label, 12.5 px (weight 500 `fg` if tweaked, else `muted`)
   - right-aligned: `values[name]` raw, in mono 11 px `faint`
   - the reset button
5. **The reset button** (used in each row):
   - 20×20, radius `full`, `faint`, hover `fg`, icon `x` at 12 px with stroke 1.5
   - **invisible, but keeping its space,** unless the name is tweaked
   - tooltip: `Back to {label}'s` for a built-in theme, `Back to how it was copied` for a custom one
   - a11y: `Reset {label}`
   - calls `reset(name)`

**Right column** (flex column, gap 24, min-width 0; at lg it is sticky with top 72)

1. The sample `FileDiff` (not sticky, expanded).
2. **CSS block** (gap 6):
   - A header row, baseline-aligned, gap 12:
     - the label "CSS" as an eyebrow
     - right-aligned: a text button, 12 px `muted`, hover `fg`, reading "Copy LLM prompt", or "Copied" for 1200 ms after a copy. Its tooltip is "A prompt with these colours as a template: paste it into an LLM, name the theme you want after it, and paste the reply below".
   - A textarea:
     - h160, resizable vertically, radius `lg`, 1 px `line` border, bg `surface`, padding 12
     - mono 12 px, line-height 20, `fg`, shadow `sunken`, focus border `muted`, no spellcheck
     - placeholder (in `faint`): `--fg: #ececec;\n--add-bg: #12261e;\n--twp-regex: #a5d6ff;`
     - typing calls `edit_css`; blur calls `refresh`
   - A help line, 12 px `faint`: "Want a theme like Kanagawa Dragon? Make a new theme, copy the prompt, give it to an LLM with the theme's name, and paste its reply here."
3. **CSS rules block** (gap 6):
   - The eyebrow "CSS rules".
   - A textarea with the same style but h128. Placeholder `::selection {\n\tbackground: #ffc799;\n}`. Typing calls `edit_rules`.
   - A help line, 12 px `faint`: "Whole rules, for what the variables don't reach. They apply with this theme only."
   - **Deliberate deviation (G3):** a second line in the same style: "Only ::selection and scrollbar rules apply in this app."

**Focus.** Normal tab order. The textareas keep the text exactly as typed while focused (D2-R30).

#### 7.8.1 Colour picker (new; replaces `<input type=color>`)

A popover from the swatch containing:
- a 160×120 saturation/value square
- a 12 px hue strip
- a hex text field (6-digit; Enter applies it)

Dragging calls `set` live, which is the old `oninput` behaviour. The output is always lowercase `#rrggbb`.

#### 7.8.2 Slider (new)

- A 4 px track, `alpha(fg, 22)` before the thumb.
- The filled part and the 14 px round thumb are `fg` (`accent-fg`).
- Keyboard: arrows step 1, Home is 0, End is 20.

### 7.9 Iconography

The app uses **no icon library**: every icon is an inline SVG on a 16×16 grid. The Rust app keeps them the same way.

**Shipping**
- Each icon below becomes `assets/icons/<name>.svg`:
  - `viewBox` as listed
  - `fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"`
  - the default `stroke-width` as listed
- `icon(name, px, color)` substitutes `currentColor` with the hex value, rasterises at `px × scale_factor` using Rune's `svg` feature (resvg underneath), and caches by (name, px, colour, stroke).
- A call site may override the stroke width (the "sw" column). Filled icons are marked "fill".
- Icon rotation (chevrons) is done with `.rotate(deg)` and transitions as in §7.12.

| name | viewBox / sw | geometry | used by (size px) |
|---|---|---|---|
| `chevron-down` | 16 / 1.5 | `<path d="m4 6 4 4 4-4"/>` | FileDiff fold (14, rotated −90° when closed), FileList folder (12, −90°), GuideView (12, −90°; 14, rotated 180° when open), RefPicker trigger (12), FindBar next (14), WorktreeStrip "All worktrees" (14, sw 1.75) |
| `chevron-up` | 16 / 1.5 | `m4 10 4-4 4 4` | FindBar previous (14) |
| `chevron-right` | 16 / 1.75 | `m6 4 4 4-4 4` | chat Steps (12, rotate 90° when open), PrOverview details (14, 90° when open) |
| `chevron-left` | 16 / 1.75 | `M10 3.5 5.5 8l4.5 4.5` | ChatHeader back (14) |
| `chevron-left-theme` | 16 / 1.5 | `M9.5 3.5 5 8l4.5 4.5` | theme page Back (14) |
| `commit-older` / `commit-newer` | 16 / 1.75 | `m10 3.5-4.5 4.5 4.5 4.5` / `m6 3.5 4.5 4.5L6 12.5` | +page lane ‹ › (14) |
| `caret-down` | 16 / 1.5 | `m4.5 6.5 3.5 3 3.5-3` | PillSelect, AgentPicker (12) |
| `x` | 16 / 1.5 | `m4 4 8 8M12 4l-8 8` | CommitList / FileList clear filter (12), GuideDialog close (14), theme reset (12) |
| `x-small` | 16 / 2 | `m4.5 4.5 7 7M11.5 4.5l-7 7` | WorktreeStrip tab close (10, sw 2), TerminalPanel (12, sw 1.75), ChatHeader close (14, sw 1.5), +page span/lane clear (12, sw 1.75), agents close/remove (12, sw 1.75), FindBar close (14, sw 1.5, path `m4.5 4.5 7 7m0-7-7 7`) |
| `plus` | 16 / 1.75 | `M8 3.5v9M3.5 8h9` | TerminalPanel new (14), agents new session (14); theme "New theme" uses `M8 3v10M3 8h10` sw 1.5 (12) |
| `search` | 16 / 1.5 | `<circle cx="7" cy="7" r="4"/><path d="m10 10 3 3"/>` | CommitList, FileList filter (12); RepoList uses r 4.5 and `m10.5 10.5 3 3` (14) |
| `check` | 16 / 2 | `m3.5 8.5 3 3 6-7` | GuideView (12; 10 with sw 2.5), RefPicker/RepoList selected (14, `accent`), WorktreeStrip and agents unread (12), StepChip (8, sw 2.5) |
| `sliders` | 16 / 1.5 | `<path d="M2.5 4.5h6M11.5 4.5h2M2.5 11.5h2M7.5 11.5h6"/><circle cx="10" cy="4.5" r="1.5"/><circle cx="6" cy="11.5" r="1.5"/>` | ChangesToolbar "View" (14) |
| `expand-corners` | 16 / 1.5 | `M9.5 2.5h4v4M13.5 2.5 9 7M6.5 13.5h-4v-4M2.5 13.5 7 9` | FileDiff "View the file in the diff" (14), ChangeMap (12) |
| `expand-panel` | 16 / 1.5 | `M9.5 3H13v3.5M6.5 13H3V9.5M13 3 9 7M3 13l4-4` | ChatHeader expand (14) |
| `bubble` | 16 / 1.5 | `M3 3.5h10v7H7.5L4.5 13v-2.5H3z` | FileDiff questions (12) |
| `unfold` / `fold` | 16 / 1.5 | `M3 8h10M8 5.5v-4M5.5 4 8 1.5 10.5 4M8 10.5v4M5.5 12 8 14.5 10.5 12` / `M3 8h10M8 1.5v4M5.5 3 8 5.5 10.5 3M8 14.5v-4M5.5 13 8 10.5 10.5 13` | FileDiff whole-file toggle (14) |
| `info` | 16 / 1.5 | `<circle cx="8" cy="8" r="6"/><path d="M8 7.5v3.5M8 5v.01"/>` | FileDiff note (14, `accent`) |
| `list` / `tree` | 16 / 1.5 | `M3 4h10M3 8h10M3 12h10` / `M3 3.5h5M6 8h7M6 12.5h7M4.5 3.5v9H6M4.5 8H6` | FileList view switch (12) |
| `branch` | 16 / 1.5 | `<circle cx="4.5" cy="3.5" r="1.5"/><circle cx="4.5" cy="12.5" r="1.5"/><circle cx="11.5" cy="5" r="1.5"/><path d="M4.5 5v6M11.5 6.5c0 3-7 2-7 4.5"/>` | RefPicker branch (14), GuideDialog (16, sw 1.4) |
| `branch-pr` | 16 / 1.5 | `M5.5 3.5a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0` + same for (4,12.5),(12,5) + `M4 5v6M12 6.5c0 3-4 3-7 5` | PrOverview branch status (14) |
| `pr` | 16 / 1.5 | `<circle cx="4" cy="3.5" r="1.5"/><circle cx="4" cy="12.5" r="1.5"/><circle cx="12" cy="12.5" r="1.5"/><path d="M4 5v6M12 11V6.5c0-1.5-1-2.5-2.5-2.5H7m1.5-1.5L7 4l1.5 1.5"/>` | RefPicker PR (14) |
| `commit` | 16 / 1.5 | `<circle cx="8" cy="8" r="2.5"/><path d="M1 8h4.5M10.5 8H15"/>` | RefPicker commit (14) |
| `tag` | 16 / 1.5 | `<path d="M2 2h5.5L14 8.5 8.5 14 2 7.5z"/><circle cx="5" cy="5" r="0.75" fill="currentColor"/>` | RefPicker tag (14) |
| `arrow-right` | 16 / 1.5 | `M3 8h10M9.5 4.5 13 8l-3.5 3.5` | GuideDialog (14) |
| `arrow-left` | 16 / 1.5 | `M13 8H3.5M7.5 4 3.5 8l4 4` | HunkExcerpt back (14) |
| `arrow-up` | 16 / 2 | `M8 12.5v-9M4 7l4-4 4 4` | AskField send (12), CommentField send (10) |
| `stop` | 16 / fill | `<rect x="3" y="3" width="10" height="10" rx="1.5" fill="currentColor"/>` | AskField stop (10) |
| `swap` | 16 / 1.5 | `M2.5 5.5h10l-3-3M13.5 10.5h-10l3 3` | +page swap from/to (14) |
| `history` | 16 / 1.5 | `<path d="M2.5 8a5.5 5.5 0 1 0 1.6-3.9M2.5 2.5V5H5"/><path d="M8 5.5V8l1.75 1.25"/>` | GuideView outdated (14) |
| `refresh` | 16 / 1.5 | `M13 8a5 5 0 1 1-1.5-3.5M13 2.5V5h-2.5` | agents fetch (12, spins while fetching) |
| `layout-split` / `layout-unified` | 16 / 1.5 | `<rect x="2" y="3" width="12" height="10" rx="2"/>` + `M8 3v10` / + `M4.5 6.5h7M4.5 9.5h7` | LayoutToggle (14) |
| `sidebar` | 16 / 1.5 | `<rect x="2" y="2.5" width="12" height="11" rx="2"/><path d="M6 2.5v11"/>` | SidebarLayout open (16) |
| `sidebar-fold` / `sidebar-keep` | 16 / 1.5 | `sidebar` + `m11 6-2 2 2 2` / `sidebar` + `<path d="M4 5v6" stroke-width="2.5"/>` | SidebarLayout dock (14) |
| `folder` | 16 / 1.5 | `M2 4.5c0-.6.4-1 1-1h3.3l1.4 1.5H13c.6 0 1 .4 1 1V12c0 .6-.4 1-1 1H3c-.6 0-1-.4-1-1z` | RepoButton, RepoList (14) |
| `sparkle` | 16 / 1.5 | `M8 2.5 9.3 6.2 13 7.5 9.3 8.8 8 12.5 6.7 8.8 3 7.5l3.7-1.3zM12.5 11.5l.5 1.5 1.5.5-1.5.5-.5 1.5-.5-1.5-1.5-.5 1.5-.5z` | SavedGuides (14, `accent`), +page guide (14) |
| `trash` | 16 / 1.5 | `M2.5 4.5h11M6.5 4.5V3h3v1.5M4 4.5l.7 8.5h6.6l.7-8.5M6.8 7v3.5M9.2 7v3.5` | SavedGuides delete (14) |
| `trash-menu` | 16 / 1.5 | `<path d="M2.75 4.25h10.5M6.25 4.25V2.75h3.5v1.5"/><path d="M4 4.25l.6 8.4c.05.6.55 1.1 1.15 1.1h4.5c.6 0 1.1-.5 1.15-1.1l.6-8.4"/>` | CommentMenu delete (14) |
| `pencil` | 16 / 1.5 | `<path d="M10.5 2.75l2.75 2.75L5.5 13.25H2.75V10.5z"/><path d="M9 4.25l2.75 2.75"/>` | CommentMenu edit (14) |
| `kebab-v` / `kebab-h` | 16 / fill | circles r 1.4 at (8,3),(8,8),(8,13) / (3,8),(8,8),(13,8), fill currentColor | CommentMenu, PrActions "More" (12) |
| `checks` | 16 / 1.5 | `M2 4.5l1.2 1.2L5.5 3.5M2 10l1.2 1.2L5.5 9M8 4.5h6M8 10h6` | PrOverview checks (14) |
| `issue` | 16 / 1.5 | `M8 2.5a5.5 5.5 0 1 1 0 11 5.5 5.5 0 0 1 0-11M8 7.5v1` | PrOverview "Closes" (14) |
| `run-failing` / `run-running` / `run-passed` / `run-skipped` | 16 / 1.5 | `M5 5l6 6M11 5l-6 6` / `M8 2.5a5.5 5.5 0 1 1 0 11 5.5 5.5 0 0 1 0-11M8 5.5V8l1.5 1.5` / `M3.5 8.5l3 3 6-6.5` / `M4.5 8h7` | PrOverview check runs (14; `del` / `mod` / `add` / `faint`) |
| `verdict-approved` / `verdict-changes` | 12 / 2 | `M3 6.2 5 8l4-4.5` / `M3.5 3.5l5 5M8.5 3.5l-5 5` | PrOverview avatar badge (10; `add` / `del`) |
| `mode-system` | 16 / 1.5 | `<rect x="2" y="3" width="12" height="8" rx="1.5"/><path d="M6 13.5h4"/>` | ThemeToggle (14) |
| `mode-light` | 16 / 1.5 | `<circle cx="8" cy="8" r="2.75"/><path d="M8 1.75v1.5M8 12.75v1.5M1.75 8h1.5M12.75 8h1.5M3.6 3.6l1.05 1.05M11.35 11.35l1.05 1.05M3.6 12.4l1.05-1.05M11.35 4.65l1.05-1.05"/>` | ThemeToggle (14) |
| `mode-dark` | 16 / 1.5 | `M13 9.5A5.5 5.5 0 0 1 6.5 3a5.5 5.5 0 1 0 6.5 6.5z` | ThemeToggle (14) |
| `theme-drop` | 16 / 1.5 | `M8 2.25s-4 4.4-4 7.25a4 4 0 0 0 8 0c0-2.85-4-7.25-4-7.25z` | ThemeToggle (14) |
| `palette` | 16 / 1.5 | `<path d="M8 2a6 6 0 0 0 0 12c.8 0 1.2-.6 1.2-1.2 0-.9-.7-1.2-.7-2 0-.7.6-1.3 1.3-1.3H11a3 3 0 0 0 3-3C14 4.3 11.3 2 8 2z"/><circle cx="5.25" cy="7.5" r=".5"/><circle cx="7" cy="5" r=".5"/><circle cx="10" cy="5" r=".5"/>` | ThemeToggle "Customize…" (14) |
| `file-page` | 14 / 1.2 | `M3.5 1.5h4.5L10.5 4v8.5h-7zM8 1.5V4h2.5` (join round) | FileIcon fallback (14) |
| `logo` | `100 100 824 824` / 103, cap butt | `M597.83 237.33A85.83 85.83 0 0 1 512 323.17A85.83 85.83 0 0 0 426.17 409A85.83 85.83 0 0 0 512 494.83A85.83 85.83 0 0 1 597.83 580.67A85.83 85.83 0 0 1 512 666.5A85.83 85.83 0 0 0 426.17 752.33` | Logo (24, `fg`) |

**Glyph icons** (plain text):
- `‹` and `›` on ChangeMap box sides (D6)
- `▍`, a blinking caret in GuideRunning (`accent`, animate-pulse)
- `⌘` and keyboard labels in tooltips

**Status dots** (WorktreeStrip and agents, from `places.ts signal()`) are small round fills, not icons:
- `bg-mod`
- `bg-accent` with animate-pulse
- `bg-muted/50`

**Spinners** (`spinner(kind, px)`): a circle with a full border, one side recoloured, rotating 360° linearly forever. Rust draws them as an arc.

| kind | border | colours (ring / top) | period | used by |
|---|---|---|---|---|
| `Accent` | 1.5 px | `accent` / transparent | 1 s | RepoList, +page guide (12–14) |
| `Current` | 1.5 px | currentColor / transparent | 1 s | +page, agents (8–12) |
| `Ink` | 1.5 px (2 px at 16) | `alpha(ink_soft, 40)` / `ink` | 1 s (ChangeMap) or 0.8 s (`.spin`: chat Step, +page ask) | ChangeMap, chat/Step (10), +page (12) |
| `OnSolid` | 1.5 px | `alpha(surface, 40)` / `surface` | 0.8 s | AskField send while sending (12) |

**App icon and favicon**: `electron/icon.svg`, `icon.png` and `icon.icns` are copied verbatim for bundling (D1 packaging). `favicon.svg` is kept for parity, but a native app doesn't use it.

### 7.10 RainOrb

`RainOrbProps { size: f32 = 64 (20 and 64 are tuned), paused: bool, fps: 30 | 60 = 30, label: String = "Working", color: Color /* currentColor of the host */ }`.
- The element is size×size, inline-block, no shrink, role img, a11y = label.
- Inside it is a `Pixels` image of `round(size·dpr)²` px, where dpr = min(2, window scale factor).

**Engine** (rainOrbEngine)
- One render thread drives every orb (§7.12 "anim thread"), standing in for the shared worker.
- Per orb: `{state, opts, t}`, where `t` is a local clock that only advances while animating.
- animating = `active && !reduced`, where active = on screen (mounted in the view and the window visible/not occluded) && !paused.
- The loop runs only while at least one orb is animating. Its fps = the max `fps` of the animating orbs.
- On each tick at time `now` (ms): if `elapsed = now - last ≥ 1000/fps − 2`:
  1. dt = min(elapsed/1000, 0.1)
  2. last = now
  3. for each animating orb: t += dt, then step, then draw
- When nothing animates, `last` resets to 0, and the first tick after that sets last = now.
- **add**: create the state, `step(state, 0)`, render once.
- **update(patch)**: if `color` or `reduced` changed, re-render once, even while inactive. An inactive orb otherwise keeps its last frame.
- **remove**: drop the orb.

**Core** (rainOrbCore). Everything is pure, so it is portable as math.

```
PRESETS: small {ref 20, dots 60, dotRadius 0.8} if size <= 32, else large {ref 64, dots 200, dotRadius 1.25}
PARAMS: sphereRadius .4, spawnEvery .9, spawnJitter .6, minDropSpacing .9 rad, minFacing .15, life 2.2,
        waveSpeed 1.4, waveOffset .1, frontSigma .12, tailSigma .3, baseAlpha .12, depthAlphaMin .4,
        depthSizeMin .55, swell .5, lift .06
state: size, radius = size*.4, dotRadius = preset.dotRadius*size/preset.ref, points = fibonacci(dots), drops = [], nextSpawn = 0
fibonacci(n): ga = π(3−√5); for i in 0..n: y = 1 − 2(i+.5)/n; r = √(1−y²); th = i·ga; p = [cos th·r, y, sin th·r];
              then STABLE sort by z ascending (far side first)
step(t): if t ≥ nextSpawn { push {v: randomDropPoint(last drop's v), t0: t}; nextSpawn = t + .9 + rand()·.6 }
         drops.retain(t − t0 < life)
randomDropPoint(prev): up to 30 tries: x,y,z uniform in [−1,1); l = hypot || 1; v = (x,y,z)/l;
         reject if v.z < .15 or (prev and dot(v,prev) > cos .9); else accept. After 30 rejections the last v is kept.
draw(t, color): clear; c = size/2; for p in points (in order):
   I = Σ over drops with 0 ≤ age=t−t0 < life:  asym(acos(clamp(dot(p,v),−1,1)) − (age·1.4 − .1)) · (1 − age/life)
       asym(d) = exp(−d²/(2s²)), s = .12 if d > 0 else .3
   I = min(I, 1); f = (p.z+1)/2
   alpha = (.12 + .88·I)·(.4 + .6·f);  skip if alpha < .015
   s = 1 + .06·I;  r = dotRadius·(.55 + .45·f)·(1 + .5·I)
   fill circle centre (c + p.x·s·R, c + p.y·s·R), radius r, colour at min(alpha, 1)
drawStatic: draw at T = 10 with fixed drops, each v normalised:
   [−.35,−.45,.82] t0 9.45; [.5,.2,.84] t0 8.9; [−.1,.6,.79] t0 9.75
```

The canvas y axis points down, so positive `p.y` is drawn below the centre.

**Rust rendering**: on the anim thread, into a premultiplied RGBA buffer pushed with `Pixels::set` from that thread. Anti-aliased discs with our own ~30-line fill: per pixel in the disc's bounding box, coverage = `clamp(r − dist(centre, pixel centre) + 0.5, 0, 1)`, composited source-over. No tiny-skia (S10, integrator).

**Colour**: the host's text colour, `fg` in chat/Working. It is re-sent whenever the theme version changes.

**Reduced motion**: draw `drawStatic` once, and again on a colour change.

### 7.11 Hairline "sorter" (GuideRunning's figure)

This is portable as math. `kernel.js` and `sorter.js` are kept as verbatim reference assets, and Rust ports the subset the sorter uses into `anim/hairline/`. What the figure shows: a terminal on a console feeds a sorting bed. Cards come out onto a belt, ride to their slot and drop in, one after another. Hovering slows the belt, and the slot under the pointer takes the bright edge. The monitor's screen is left bare for the page's text, positioned with `screen`.

**Kernel subset to port**

| Function | Definition |
|---|---|
| `clamp`, `lerp`, `rad` | as named |
| `r2(n)` | `floor(n·100 + 0.5)/100`. This is JS `Math.round`; −0 prints as "0". |
| `poly(pts)` | `"M" + pts.map("x y").join("L") + "Z"` |
| `open(pts)` | "" if fewer than 2 points, else `"M" + … join("L")` |
| `seg(a, b)` | `"M{ax} {ay}L{bx} {by}"` |
| `Cam(az°, k, S)` | `{az: rad, k, S, ox: 0, oy: 0}` |
| `proj(C)` | X = x·cos az − y·sin az; Y = x·sin az + y·cos az → `[ox + S·X, oy + S·(Y·k − z·√(1−k²))]` |
| `unproj(C, sx, sy, z)` | the inverse on the plane at height z |
| `fit(C, pts, cx, cy)` | centres the projected bounding box on (cx, cy) |
| `rrect(u0, v0, u1, v1, r, n = 4)` | r clamped to half of each side. Corners in the order (u1−r, v1−r, 0°), (u0+r, v1−r, 90°), (u0+r, v0+r, 180°), (u1−r, v0+r, 270°), each with n+1 samples `{u, v, nu = cos, nv = sin}`. |
| `rings(x0, y0, x1, y1, r, b)` | `[rrect(x0, y0, x1, y1, r), rrect(x0+b, y0+b, x1−b, y1−b, max(.3, r−b))]` |
| `hull` | Andrew's monotone chain, sorting by x then y, with cross ≤ 0 popped |
| `ringAt` | — |
| `facing(C)` | `q ↦ nu·sin az + nv·cos az ≥ −1e−6` |
| `run(ring, keep)` | the one cyclic run of kept samples, starting at the first i where keep(i) && !keep(i−1). If there is no such i: all if keep(0), else none. |
| `prism(P, front, ring, inner, z0, z1)` | `{sil: poly(hull(ringAt(z1) ++ ringAt(z0))), crease: inner ? open(ringAt(P, run(inner, front), z1)) : ""}` |
| `spring(x, {k = 100, c = 18, m = 1, eps = .01})` | — |
| `stepS(sp, dt)` | n = max(1, ceil(dt·240)) Euler substeps: a = (−k(x−t) − c·v)/m; v += a·h; x += v·h. Settle to the target when \|x−t\| < eps and \|v\| < 10·eps. Reduced motion snaps immediately. |
| `bezier(x1, y1, x2, y2)` | Newton's method with 8 iterations at 1e−5, falling back to 24-step bisection. `EASE_LIFT = bezier(.32, .72, 0, 1)`. |
| `register` frame loop | dt = min(0.05, (now − last)/1000). Ticks run only while visible and awake, and a tick returns whether it wants another frame. On register, `tick(0, now)` runs once immediately. Visibility: the old IntersectionObserver had an 80 px root margin; Rust uses "mounted in the view this frame and the window visible". |
| `pointer` | viewBox point = ((clientX − left)/width·400, (clientY − top)/height·320). leave fires after 0 ms for a mouse and 1400 ms for touch. |

**Sorter constants and algorithm.** Port `sorter.js` line by line; its constants are the spec:
- The camera is `Cam(45, 0.5, 1.3)`, fit on 8 extreme points at (200, 166).
- The belt distance `dist` is the single clock. It starts at `REST = 110`, and each tick adds `rate.x · speed · dt`.
  - `speed` = `range[1]` = **36**. `range` = [20, 36, 56].
  - `rate` is a spring with a target of 1, or `SLOW = 0.25` while the pointer is over the stage.
- Eight cards follow `SEQ = [2, 0, 3, 1, 1, 3, 0, 2]` with `GAP = 34`, `SLIDE = 22` and `SINK = 16`. Each card's pose is a pure function of `a = dist − j·GAP`.
- The slot that most recently took a card keeps the `hi` edge, unless the pointer is over a slot (`hit()` on the bed's top plane, z = 24).
- Under reduced motion the figure is static: dist stays at 110, and the tick returns false.
- `mount` returns `screen = [left, top, width, height, slope°]` in viewBox units, the box where GuideRunning (D4) writes its status text. The value is computed, but deterministic: **`[106.458, 116.109, 104.352, 52.689, −26.565]`** (rounded to 3 decimals).
  - D4 places its text at left = screen[0]/4 %, top = screen[1]/3.2 %, width = screen[2]/4 % of the stage, with skewY(screen[4]°).

**Styling** (kernel `css()`, with GuideRunning's palette):
- **The stage**: block, aspect 5:4, `user-select: none`.
- **Palette**: `--hl-plate` = the `plate` prop (default `canvas`), `hi` = `accent`, `edge` = `muted`, `mid` = `faint`, `lo` = `line`.
  - The kernel's own defaults, unused here: light `{plate #ffffff, hi #232327, edge #a4a4ac, mid #c3c3c9, lo #e0e0e4}`, dark `{#08090a, #d0d6e0, #5b5d64, #3e3e44, #29292d}`.
- **Every path, polygon, ellipse and line**: fill plate, stroke mid, stroke width **0.9 screen px** (non-scaling), round joins and caps.
- **Classes**:

  | class | effect |
  |---|---|
  | `nf` | no fill |
  | `fo` | no stroke |
  | `sil` | stroke edge |
  | `hi` | stroke hi |
  | `lo` | stroke lo |
  | `dash` | dasharray 1 3 |
  | `dot` | no stroke, fill hi |
  | `dot m` | fill edge |
  | `dot off` | fill lo |

- **Transitions**: stroke changes on the slot lip and far wall (`hi` toggling) take **260 ms, cubic-bezier(0.5, 0, 0.1, 1)**. Dot fills take the same.

**Rust rendering**
- Keep a minimal SVG node tree that mirrors the DOM `mk`/`put`/`place` calls, preserving attribute insertion order.
- Each frame, serialise it with a `<style>` block implementing the classes above and the stroke width 0.9 · 400 / css_width in viewBox units.
- Rasterise it with resvg on the anim thread into `Pixels`, at 60 fps while awake.

### 7.12 Motion: every transition and keyframe in the app

**Named curves** (`motion.rs`):

| Name | Value |
|---|---|
| `TW_DEFAULT` (Tailwind default) | cubic-bezier(0.4, 0, 0.2, 1) |
| `TW_OUT` | (0, 0, 0.2, 1) |
| `TW_IN_OUT` | (0.4, 0, 0.2, 1) |
| `CSS_EASE` | (0.25, 0.1, 0.25, 1) |
| `CSS_EASE_OUT` | (0, 0, 0.58, 1) |
| `CSS_EASE_IN_OUT` | (0.42, 0, 0.58, 1) |
| `RAIL` | (0.23, 1, 0.32, 1) |
| `MAP` | (0.77, 0, 0.175, 1) |
| `LIFT` | (0.32, 0.72, 0, 1) |
| `HAIRLINE` | (0.5, 0, 0.1, 1) |
| `PULSE_TW` | (0.4, 0, 0.6, 1) |

Svelte easings: `cubicOut` = (t−1)³+1, `cubicIn` = t³, `quintOut` = (t−1)⁵+1.

Tailwind `transition`, `transition-colors`, `transition-transform` and `transition-opacity` with no duration = **150 ms TW_DEFAULT**.

`reduced_motion()` is `cx.is_reduced_motion()` (Rune answer 26: the OS setting on macOS, Windows and Linux; Rune already snaps travel and holds loops still). Every row below marked "RM" becomes instant or still under reduced motion.

| Where (owner) | What | Duration / easing | RM |
|---|---|---|---|
| SegmentedControl (D2) | pill translate + width | 200 ms TW_OUT | yes |
| SegmentedControl (D2) | item colour | 200 ms TW_DEFAULT | – |
| Chevron rotations: FileDiff, FileList, GuideView×2, chat Steps, chat Step, PrOverview (D3b/D4/D5/D7) | rotate | 150 ms TW_DEFAULT | – |
| QuestionList (D5) | chevron rotate | 150 ms TW_OUT | – |
| AskField frame + send button, CommentField send, ResizeHandle (D5/D7/D1) | colours | 150 ms TW_DEFAULT | – |
| `transition` (all props): FileDiff×2, GuideDialog, GuideView, SidebarLayout, WorktreeStrip, chat Working | as used | 150 ms TW_DEFAULT | – |
| GuideView progress bar (D4) | width | 150 ms TW_DEFAULT | – |
| GuideView card (D4) | box-shadow | 150 ms TW_OUT | – |
| WorktreeStrip tab drag reorder (D1) | transform | 150 ms TW_OUT (class) / 150 ms CSS_EASE_OUT (inline) | – |
| SidebarLayout rail (D1) | width | closing 140 ms RAIL, opening/moving 200 ms RAIL; box-shadow 150 ms CSS_EASE; settle timer 220 ms | yes (shadow stays) |
| SidebarLayout right panel (D1) | translateX((1−t)·100% + (1−t)·2·GAP px) in/out | 200 ms quintOut | yes |
| ChangeMapView (D6) | box transform (+ opacity) | 200 ms MAP | yes |
| ChangeMapView (D6) | line/row opacity | 150 ms TW_DEFAULT | – |
| ChangeMapView (D6) | tooltip opacity | 150 ms with 100 ms delay | – |
| ChangeMapView `.arrive` (D6) | opacity 0→1 | 180 ms, delay 160 ms, CSS_EASE_OUT, fill backwards | yes |
| chat Steps `.unfold` (D5) | opacity 0→1, translateY −3 px → 0 | 150 ms CSS_EASE_OUT | – |
| StreamText `.word-enter` (D5) | **not ported (S4)**: words appear at once | — | – |
| chat Working detail swap (D5) | in: y +8 → 0, cubicOut; out: 0 → −8, cubicIn; plus fade (Svelte `fly`, opacity 0↔1) | 180 ms | yes (0) |
| GuideDialog list reveal (D4) | slide (height) + fade | 220 ms cubicOut | yes (0) |
| GuideView description (D4) | slide in / out | 180 ms / 120 ms quintOut | yes (0) |
| Spinners | rotate 360° | 1 s linear (animate-spin) / 0.8 s linear (`.spin`) | – |
| `animate-pulse`: FileDiff reading, GuideRunning caret, PrList loading text, agents "Working" dot | opacity 1 → .5 at 50% → 1 | 2 s PULSE_TW, infinite | – |
| FileDiff asked-line marker `.s-live` (D3b) | a 40 px fg gradient band runs down (background-position y 0 → 40) | 1.1 s linear, infinite | – |
| FileDiff thread dot (D3b) | box-shadow `0 0 0 2px surface, 0 0 0 5px ink_soft` at 50% | 1.2 s CSS_EASE_IN_OUT, infinite | – |
| FileDiff thread dot (D3b) | hover scale 1.35 | 120 ms CSS_EASE | – |
| FileDiff `.rv-open` (D3b) | bg + colour 150 ms CSS_EASE; transform 100 ms CSS_EASE_OUT | as listed | – |
| GuideView `.answering` (D4) | opacity → .25 at 50% | 1.2 s CSS_EASE_IN_OUT, infinite | – |
| QuestionList `.dot.live` (D5) | opacity → .3 at 50% | 1.2 s CSS_EASE_IN_OUT, infinite | – |
| layout.css `flash` (D5 trigger) | inset overlay fg@14% → none | 0.9 s CSS_EASE_OUT | – |
| layout.css `.bone` sheen | background-x 100vw → −100vw | 1.6 s CSS_EASE_IN_OUT, infinite | yes (still) |
| Hairline | stroke/fill class changes | 260 ms HAIRLINE | yes |
| Hairline sorter | belt rate spring k100 c18 m1; card slide/sink LIFT | per frame | static |
| RainOrb | — | 30 fps (60 allowed) | still frame |
| Popover, Button, ThemeToggle, theme switch | — | instant | – |

**Rune mapping (I12, Rune answer 22).** Rune animates changed properties on springs by default. Every transition in this table needs an **explicit duration and easing**: use `rune_motion::Curve::tween(secs, Easing::cubic(x1, y1, x2, y2))` (browser-exact cubic-bezier) through `el.motion_curve` / `opacity_motion` / `offset_motion` or `tx.motion_curve`, with `motion.rs` holding the curves above as constants. Infinite animations (pulse, spin, sheen) use `.looping(LoopSpec::..)`. No custom Tween helper. Elsewhere, use `tx.instant()` to keep changes un-animated where the old app had no transition.

**Anim thread.** One std thread owns RainOrbs and hairline figures and renders into `Pixels`. It sleeps when nothing animates, and wakes on add, update or visibility. It is shared by every window.

### 7.13 Typography

**Fonts**
- `--sans-stack` = `ui-sans-serif, system-ui, -apple-system, 'Segoe UI', sans-serif`: the system UI font, SF Pro on macOS. No fonts are bundled.
- `--mono-stack` = `ui-monospace, 'SF Mono', 'JetBrains Mono', Menlo, Consolas, monospace`.
- In Rune, set `AppSpec::families` to the resolved `font_sans` and `font_mono` stacks, and always set mono explicitly (Rune's mono defaults to Inter). Rune has no `system-ui` (answer 27): on macOS use `Family::Named("System Font")`; elsewhere Inter unless a UI font is embedded via `AppSpec::fonts` (gap G7).
- Theme fonts:
  - Neobrutalism uses 'DM Sans'. It is not bundled and falls back to the system font.
  - NeXTSTEP and Solaris CDE use Helvetica.
  - A font picked in the editor goes in front of the stack.

**Other text settings**
- Mono text: no ligatures, and tab size 4 (Rune does this by default).
- `tabular-nums` (used 60 times): `font-variant-numeric: tabular-nums`. Rune: `TextStyle::features("'tnum' 1")` on these spans (answer 27).
- Default line-height is **1.5**. An arbitrary `text-[Npx]` sets only the size, so the line-height is inherited as 1.5 unless `leading-*` is set.

**Text roles** (`ty::*`). These are measured usage across the app, and every UI spec uses these names:

| role | size | weight / extras | typical use |
|---|---|---|---|
| `badge` | 9 px | 600, mono, lh 1 | StatusBadge letter |
| `chip_num` | 9.5 px | 500, tabular | StepChip, review count (600 9.5/14) |
| `tiny` | 10 px | 500 | ref-kind pills, keycaps |
| `eyebrow` | 10.5 px | 500, tracking +0.025 em, uppercase, `faint` | section labels in menus and sidebars (theme page uses 11 px) |
| `meta` | 11 px | 400, often mono + tabular | hashes, counts, times, Button xs |
| `small` | 11.5 px | 400 | Button sm, Segmented sm, PillSelect, toolbars |
| `ui` | 12 px | 400 (500 active) | default UI text, Button md/lg, menu items |
| `row` | 12.5 px | 400 | list rows, file paths; **code: mono 12.5 / line-height 20 px** |
| `title_s` | 13 px | 500 | file headers, card titles, page header h1 |
| `body` | 13.5 px | 400, lh 1.625 (relaxed) | prose: answers, guide descriptions; AskField 13.5 / 22 |
| `dialog_title` | 14 px | 600 | dialog headings, palette input (400) |
| `subject` | 14.5 px | 600, tracking −0.025 em, lh 1.375 | CommitCard subject |
| `step_title` | 15 px | 600, tracking −0.025 em | guide step titles, merge title |
| `section` | 16 px | 600, tracking −0.025 em | guide section h2 |
| `page_title` | 17 px | 600, tracking −0.025 em, lh 1.375 | guide/PR titles |

Line heights in use:

| Class | Value |
|---|---|
| `leading-none` | 1 |
| `leading-snug` | 1.375 |
| `leading-normal` | 1.5 |
| `leading-relaxed` | 1.625 |
| `leading-4` | 16 px |
| `leading-5` | 20 px |
| `leading-[1.35]` | 1.35 |
| `leading-[1.55]` | 1.55 |
| `leading-[22px]` | 22 px |

Weights: 400 normal, 500 medium, 600 semibold, 700 bold.

### 7.14 Focus and keyboard (D2-owned pieces)

- **Popover**: Escape closes the topmost. Tab moves through the body naturally. There is no focus trap.
- **SegmentedControl**: each option is a focusable button. Enter or Space activates. There is no arrow roving, as in the old app.
- **PillSelect**: Space, Enter or Alt+↓ opens the menu.
- **Slider**: arrows, Home and End.
- **Theme editor**: no shortcuts.

---

## 8. Persistence

- **Prefs keys**: see §6.7. The formats are identical to the old localStorage values.
  - The tweaks text is the declarations string, either typed or normalised: `--a: 1; --b: 2;`.
  - The custom list is a JSON array of `CustomTheme`.
- **Migration**: the old values lived in Electron's localStorage (LevelDB under userData). Importing them is **not** required, so the app starts with defaults (contract note N3).
- **Verbatim assets**:

| Source | Target | How |
|---|---|---|
| `src/lib/themes/themes.ts` + `node_modules/@twinkleplop/theme-github/dist/tokens.js` | `crates/sloppy-app/assets/themes/themes.json` | **Generated** with the script below. Expected SHA-256 for the current tree: `ab7caf13b801d35daf2a26efd25875c46a96d1a1cfa7bce1ed6735460d82ce7c` (25 464 bytes). Embed with `include_str!` and deserialize with serde. |
| `src/lib/themes/nextstep.custom.css` | `assets/themes/nextstep.custom.css` | byte-for-byte; parsed by the §6.8 subset |
| `src/lib/themes/solaris-cde.custom.css` | `assets/themes/solaris-cde.custom.css` | byte-for-byte |
| `src/routes/theme/+page.server.ts`, the contents of the `SAMPLE` template literal: from `diff --git` (line 6, after the backtick) through the newline that ends line 30. The tabs are literal. | `assets/theme/sample.diff` | extracted byte-for-byte |
| `src/lib/hairline/kernel.js`, `sorter.js` | `assets/hairline/` | byte-for-byte, a reference for the port and golden generation only (not loaded at runtime) |
| `electron/icon.svg`, `icon.png`, `icon.icns`, `src/lib/assets/favicon.svg` | `assets/icon/` | byte-for-byte |
| §7.9 icon table | `assets/icons/<name>.svg` | written from the table |

The generator (run with node ≥ 23 from any directory, with `<gd>` = the guided-diff checkout):

```js
// node --experimental-strip-types gen-themes-json.mjs <gd> > themes.json
const root = process.argv[2];
const fs = await import('fs');
const { THEMES } = await import(`${root}/src/lib/themes/themes.ts`);
const gh = await import(`${root}/node_modules/@twinkleplop/theme-github/dist/tokens.js`);
const src = fs.readFileSync(`${root}/src/lib/themes/themes.ts`, 'utf8');
const block = (start, end) => src.slice(src.indexOf(start) + start.length, src.indexOf(end, src.indexOf(start)));
const tokens = [...block('const TOKENS = {', '} as const;').matchAll(/(\w+): '(\w+)'/g)].map((m) => [m[1], m[2]]);
const ui = [...block('const UI = [', '] as const;').matchAll(/'(\w+)'/g)].map((m) => m[1]);
const lower = (o) => Object.fromEntries(Object.entries(o).map(([k, v]) => [k, v.toLowerCase()]));
console.log(JSON.stringify({
  ui, tokens,
  github: { light: gh.light, dark: gh.dark, styles: gh.light_styles },
  themes: THEMES.map((t) => ({ id: t.id, label: t.label, dark: t.dark, about: t.about, credit: t.credit ?? null,
    roles: lower(t.roles), shape: Object.entries(t.shape ?? {}) }))
}, null, '\t'));
```

---

## 9. Golden tests

### 9.1 `themes.test.ts`

- **`mix`**:
  - `mix("#ffffff", "#000000", 0.5)` = `"#808080"`
  - `mix("#8b8b8b", "#101010", 0x94/255)` = `"#575757"`
  - `mix("#ff0000", "#0000ff", 1)` = `"#ff0000"`
- **Cross-checks of the mix-derived roles in `themes.json`**:
  - `mix("#d8dee9", "#2e3440", 0.65)` = `#9ca2ae` (nord muted)
  - `mix("#93a1a1", "#fdf6e3", 0.3)` = `#dddccf` (solarized line)
  - `mix("#aeb2c3", "#000000", 0.85)` = `#9497a6` (CDE select)
  - `mix("#ffffff", "#000000", 0.7)` = `#b2b2b2` (high-contrast-dark muted). This is the half-to-even case: 178.5 rounds to 178, which is `b2`.
- **Ids**: every `themes.json` theme id is unique and matches `^[a-z][a-z-]*$`.
- **Completeness**: every theme gives every syntax token a colour. For each theme, `theme_vars(def)` contains `--twp-keyword: #` and `--twp-null: #`, and has no `undefined` or `NaN`. Each of the 100 tokens resolves to `Some(color)`.
- **Shape**: `theme_vars(nextstep)` contains `--radius: 0px` and `--canvas: #aaaaaa`. The resolved Theme for nextstep has radius 0 and canvas `#aaaaaa`.
- **`theme_vars(vesper)` starts with**: `--canvas: #101010; --surface: #161616; --subtle: #1c1c1c; --line: #282828; --fg: #ffffff; --muted: #a0a0a0; --faint: #505050; --add: #99ffe4; --del: #ff8080; --mod: #ffc799; --twp-boolean: #ffc799; --twp-comment: #575757; --twp-identifier: #ffffff; --twp-keyword: #a0a0a0;`. There is no `--move` (Vesper has none) and no `--sidebar`.

### 9.2 `theme.svelte.test.ts`

Use in-memory Prefs, then:
1. `set_mode(Light)`.
2. Set `theme-css:vesper` = `"--fg: #fff;"` and `theme-rules:vesper` = `"::selection { color: red }"`.
3. `id = create("vesper")`. Then:
   - `side_of(id)` == Dark
   - `find(id).vars` contains `--canvas: #101010` and **ends with** `--fg: #fff;`
   - there is no `theme-css:<id>` key
   - `theme-rules:<id>` == `"::selection { color: red }"`
4. `pick(id, system_dark = false)`. Then:
   - mode == Dark
   - shown == id
   - picked_for(Light) == `"light"`
   - Prefs `sloppy-diff:theme-dark` == id
5. `remove(id)`. Then:
   - shown == `"dark"`
   - there is no `theme-rules:<id>` key
   - there is no `sloppy-diff:theme-dark` key

Added cases:
- `pick("light")` while light: writes the key = None and mode is unchanged.
- `pick("nord")` while mode is System and `system_dark == true`: mode stays System.
- A stored mode of `"blue"` loads as Light.
- `join_vars(["a: 1", None, "  ", "b: 2;"])` == `"a: 1; b: 2;"`.
- `create("light")` with no tweaks: vars == COPIED joined, starting `--canvas: #fafafa; --surface: #ffffff; --subtle: #f4f4f4; --line: #e6e6e6; --fg: #0a0a0a; --muted: #6e6e6e; --faint: #a6a6a6; --add: #1a7f37; --del: #cf222e; --mod: #9a6700; --move: #8250df; --radius: 0.625rem; --float: 0 8px 30px -12px rgb(0 0 0 / 0.25); --twp-boolean: #0550ae`. The label is "Sloppy Light copy", and `from` is "light".

### 9.3 `theme/page.server.test.ts` (the sample)

`sample_file()`:
- has exactly 1 hunk
- `lines.filter(kind != add).len() == hunk.old_lines` and `lines.filter(kind != del).len() == hunk.new_lines` (16 / 18)
- every line with non-empty text has highlighted spans
- some line has a `keyword` token
- some line has changed-token spans

### 9.4 Resolution goldens (new)

- **Resolved light and dark**: they equal the tables in §6.5.2 and §6.5.3, with each channel within ±1.
- **Derived tints per theme** (resolve each THEMES theme with no tweaks; ±1 per channel):

```
catppuccin-latte: add-bg #e7edeb add-gutter #d4e5d6 add-quiet #e3ece8 add-novel #c4ddc3 add-number #459042 del-bg #f0e8eb del-gutter #f0d5d8 del-quiet #f0e4e7 del-novel #f0c4c6 del-number #b93146
high-contrast-light: #f4f6f2 #dce1d6 #f0f2ed #c6cebd #344715 | #fdf4f3 #f7deda #fcf0ee #f2cbc4 #921f18
neobrutalism: #f5faf6 #dff0e3 #f1f8f3 #cae6d2 #02743d | #fff7f6 #ffe7e4 #fff4f3 #ffd9d4 #be3739
nextstep: #f3f7f2 #d8e5d7 #eef3ed #c0d5be #004500 | #fdf4f3 #f8deda #fcf0ee #f3cbc4 #820000
rose-pine-dawn: #f7f5ef #e4e9e5 #f3f3ed #d3dfdd #558392 | #fcf2ed #f5e3e0 #faefea #efd5d5 #9d5d75
solaris-cde: #d2d6db #becac7 #ced4d7 #abbeb4 #144e25 | #dad3db #d7c2c9 #dad0d7 #d4b3b9 #7c1828
solarized-light: #f7f1da #e9e7c5 #f4efd6 #dcdeb3 #7e9439 | #fdedda #fddcc8 #fdead6 #fcccb8 #c84c45
catppuccin-mocha: #262a36 #364145 #292d38 #455752 #aee1b3 | #2b2536 #423143 #2f2738 #583d50 #ee9bb7
gruvbox-dark: #31312b #41432f #33342c #525332 #c2c24e | #362c2a #4e322d #3a2d2b #643730 #fc6e50
high-contrast-dark: #000100 #011601 #000200 #043303 #76ff6e | #010000 #140006 #020001 #2e0015 #ff5da4
kanagawa-dragon: #1e1e1b #292c25 #20201d #343a2f #859f7c | #231a19 #36201f #261b1a #472524 #c8605d
nord: #353d45 #434d4f #373f47 #505d59 #adc59f | #383843 #493d48 #3b3944 #59434d #c77b82
tokyo-night: #1e232e #24323e #1f2531 #2a414d #61a6b9 | #221f29 #2f242f #241f2a #3c2a34 #9d6572
vesper: #1e2322 #2e3d39 #212725 #3e5750 #b1ffe9 | #241d1d #3c2928 #281f1e #543433 #ff9b99
```

  The column order is add-bg, add-gutter, add-quiet, add-novel, add-number | del-bg, del-gutter, del-quiet, del-novel, del-number.
- **Tweak propagation**: light plus tweak `--add: #ff0000` → `add_bg` = mix_oklab(#ff0000, 5%, #ffffff) (≠ `#f4f9f5`), and `add_number` changes too.
- **var() in vars**: a custom theme copied from nextstep resolves `control` = `canvas` = `#aaaaaa`, and `strip` = [inset 0 1 0 #ffffff, fill canvas].
- **Fallback**: tweak `--fg: nonsense` → `fg` = `#0a0a0a` (G6).
- **DeclList**:
  - `parse("--a: 1; --b:2;--a: 3")`.serialize() == `"--a: 3; --b: 2;"`
  - `parse("color: red; --x: ; junk; --y: v")` == `"--y: v;"`
- **Rules subset**:
  - nextstep: `scrollbar.width` == 13, `track` == faint `#555555`, `thumb` == canvas `#aaaaaa`, and 2 thumb shadows.
  - `rules = "::selection { background: #ffc799 }"` → `selection` == `#ffc799`.
  - Unknown rules (`.foo { color: red }`) are ignored.

### 9.5 Theme editor (new)

- **`edit_css` stripping**:
  - Input `` "```css\n:root {\n  --fg: #fff;\n}\n```" `` stores `"\n  --fg: #fff;\n\n"`, and tweaks serialise to `"--fg: #fff;"`.
  - Input `"--fg: #fff;"` is stored unchanged.
- **`first_font`**:

  | input | output |
  |---|---|
  | `"ui-sans-serif, system-ui"` | `"System"` |
  | `"'DM Sans', var(--sans-stack)"` | `"DM Sans"` |
  | `"\"Inter\", var(--sans-stack)"` | `"Inter"` |
  | `""` | `""` |
- **`px`**:

  | input | output |
  |---|---|
  | `"0.625rem"` | 10 |
  | `"5px"` | 5 |
  | `"0px"` | 0 |
  | `"12.5px"` | 12.5 |
- **`set_font("--font-sans", "--sans-stack", " Inter ")`** → the tweak is `--font-sans: "Inter", var(--sans-stack)`.
- **The prompt for Sloppy Light, no tweaks.** `{side}` = light, `{label}` = Sloppy Light, `{radius}` = 10. The template block is exactly:

```
/* Surfaces */
--canvas: #fafafa; /* Canvas */
--surface: #ffffff; /* Surface */
--subtle: #f4f4f4; /* Subtle */
--line: #e6e6e6; /* Line */
--sidebar: #ffffff; /* Sidebar */

/* Text */
--fg: #0a0a0a; /* Text */
--muted: #6e6e6e; /* Muted */
--faint: #a6a6a6; /* Faint */

/* Changes */
--add: #1a7f37; /* Added */
--del: #cf222e; /* Removed */
--mod: #9a6700; /* Modified */
--move: #8250df; /* Moved */

/* Syntax */
--twp-keyword: #cf222e; /* Keyword */
--twp-string: #0a3069; /* String */
--twp-comment: #6e7781; /* Comment */
--twp-function: #8250df; /* Function */
--twp-number: #0550ae; /* Number */
--twp-type: #0550ae; /* Type */
--twp-class_name: #953800; /* Class */
--twp-property: #0550ae; /* Property */
--twp-tag_name: #116329; /* Tag */
--twp-operator: #cf222e; /* Operator */
--twp-punctuation: #1f2328; /* Punctuation */
```

- **Reset button visibility** follows `tweaked`. `customized` lists an id as soon as its tweaks or rules key exists.

### 9.6 Primitives (new)

- **ChangeBar**:

  | (a, d) | blocks |
  |---|---|
  | (0, 0) | none×5 |
  | (1, 0) | add, none×4 |
  | (3, 2) | add, add, add, del, del |
  | (2, 2) | add, add, del, del, none |
  | (1, 9) | add, del×4 (0.5 rounds up) |
  | (100, 1) | add×5 |
  | (1, 100) | del×5 |
  | (0, 3) | del×3, none×2 |
- **FileIcon marks**:

  | path | mark |
  |---|---|
  | `a/B.TSX` | TS |
  | `x.mjs` | JS |
  | `x.mts` | TS |
  | `x.svelte` | S |
  | `x.hpp` | H |
  | `x.cpp` | C+ |
  | `x.c` | C |
  | `x.mm` | M |
  | `x.json` | {} |
  | `x.scss` | # |
  | `x.zsh` | $ |
  | `Makefile` | none (page icon) |
  | `x.cs` | none |
- **Popover placement** (window 1000×800, margin 8, body 160×120):

  | trigger L, R, T, B | options | expected top, left |
  |---|---|---|
  | 900, 932, 10, 42 | End, offset 8 | 50, 772 |
  | 900, 932, 700, 732 | Start | flipped: 572, 832 |
  | 950, 982, 10, 42 | Start | 50, 832 |
  | 200, 232, 780, 812 | Left, offset 6, body 160×200 | 592, 34 |
- **Popover dismiss**: open parent A, then child B inside A.
  - Esc closes only B.
  - A pointer-down inside A's body closes B and keeps A.
  - A pointer-down on empty canvas closes both.
  - Opening an unrelated C closes A and B.
- **SegmentedControl**: with `keep_focus`, focus stays in the text field after a click. The first pill placement is not animated.

### 9.7 Animations (new)

- **RainOrb static frames** (`drawStatic` on a recording context; values rounded):
  - size 20: radius 8, dotRadius 0.8, 60 circles drawn.
    - First: centre (10.038, 8.267), α .0489, r .4443.
    - Last: (11.411, 9.303), α .778, r 1.0966.
    - Σα = 17.0153.
    - `points[0]` = [0.0048, −0.2167, −0.9762]; `points[59]` = [0.1688, −0.0833, 0.9821].
  - size 64: radius 25.6, dotRadius 1.25, 200 circles.
    - First: (33.427, 34.176), α .0482, r .689.
    - Last: (31.611, 29.734), α .7242, r 1.6783.
    - Σα = 53.9954.
- **RainOrb engine**:
  - With fps 30, ticks at 0, 16 and 33 ms render only at 33 (≥ 31.33).
  - A 500 ms hitch advances t by 0.1.
  - Inactive orbs don't advance.
- **Hairline sorter**: mount on the mirror tree, then serialise with the stub format (no xmlns, attributes in insertion order, explicit closing tags):
  - Frame 0 (dist 110): SHA-256 `4110d5612b43f537593b8a77280a2953439f8bab2ba052051c43645bd4949eda`, 11 890 bytes.
  - After making it visible, 20 ticks of 50 ms (dist 146): `5279895c4392f006db316ab028161d363d042ef57cb67956a567b3af24ed66fa`.
  - `screen` ≈ `[106.458, 116.109, 104.352, 52.689, −26.565]`.
  - The JS reference that produced these (run next to `kernel.js` and `sorter.js`):

```js
class El { constructor(t){this.tag=t;this.attrs={};this.children=[];this.parent=null;
  this.classList={toggle:(c,on)=>{const s=new Set((this.attrs.class||'').split(' ').filter(Boolean));on?s.add(c):s.delete(c);this.attrs.class=[...s].join(' ');}};}
 setAttribute(k,v){this.attrs[k]=v} appendChild(c){if(c.parent)c.remove();c.parent=this;this.children.push(c);return c} append(c){return this.appendChild(c)}
 remove(){if(this.parent){this.parent.children=this.parent.children.filter(x=>x!==this);this.parent=null}} replaceChildren(){this.children=[]}
 addEventListener(){} removeEventListener(){} contains(){return false} get ownerDocument(){return {activeElement:null}}
 toSVG(){return `<${this.tag}${Object.entries(this.attrs).map(([k,v])=>` ${k}="${v}"`).join('')}>${this.children.map(c=>c.toSVG()).join('')}</${this.tag}>`}}
let cb=null, now=0;
globalThis.document={createElementNS:(_,t)=>new El(t)}; globalThis.performance={now:()=>now};
globalThis.requestAnimationFrame=(f)=>{cb=f;return 1}; globalThis.cancelAnimationFrame=()=>{};
globalThis.IntersectionObserver=class{constructor(c){this.c=c} observe(t){this.c([{target:t,isIntersecting:true}])} unobserve(){} disconnect(){}};
globalThis.matchMedia=()=>({matches:false,addEventListener(){},removeEventListener(){}});
const sorter=(await import('./sorter.js')).default; const { createHash } = await import('crypto');
const svg=new El('svg'); svg.attrs.viewBox='0 0 400 320';
const h=sorter.mount({stage:new El('div'),svg,read:{textContent:''}},sorter.range[1]);
console.log(h.screen, createHash('sha256').update(svg.toSVG()).digest('hex'));
for (let i=0;i<20;i++){ now+=50; const f=cb; cb=null; f&&f(); }
console.log(createHash('sha256').update(svg.toSVG()).digest('hex'));
```

- **Kernel units**:
  - `r2(1.005)` == 1. `r2(−2.505)` == −2.5. `r2(−0.001)` == −0, and it prints as "0".
  - `EASE_LIFT(0.5)` = 0.954809 and `EASE_LIFT(0.25)` = 0.779131 (±1e−5).
  - `stepS` from x 0 to target 1 with dt 1/60 takes 4 substeps and gives x = 0.016065, v = 1.481670.

---

## 10. Rune mapping and gaps

**Cancelled (2026-11-29): adopting rune-kit components.** rune-kit isn't headless: its components draw themselves from
`Kit` tokens and keep their logic private, and the app takes only logic from a UI kit, never a kit's look through
theming. So the UI is our own primitives (`ui/visual/primitives/`), and rune-kit is a reference: read its source when
solving a specific problem, and borrow its implementation into ours. The `Kit` adapter, kit `Menu`, `Combobox` and
`scroll_bar` below are cancelled, and so is every other plan in these specs to build on a rune-kit widget (`Dialog`,
`Select`, `SegmentedControl`, `Popover`, `TextArea`, `Collapsible`, `Spinner`, `shell::SplitView`, …). Kept: `Markdown`
and `syntax`, which the app uses.

| Need | Rune / rune-kit | Plan |
|---|---|---|
| Colours, tokens | `Color`, `oklch` helpers; `rune::tok` | Own `Theme` (§5.1). ~~A thin `kit(&Theme) -> rune_kit::Kit` adapter (via `Kit::from_palette` plus field overrides; field names UNVERIFIED) so kit widgets (DiffView, Markdown, Menu, Dialog) use our colours~~ **Cancelled** |
| Instant theme switch | springs animate colour by default | `tx.instant()` on the theme-change commit |
| Shadows | `.box_shadow(Shadow)` (CSS semantics), appends | Multiple and inset shadows work (Rune answer 23). Only "more than four shadows render" is UNVERIFIED; fallback: stack a child overlay for the extras. `.fill()` for `fill: true`. |
| Popover | `El::anchored`, `.raise()`, overlay layer | Our `PopoverStack` + placement (§7.4) |
| Native select | `tx.popup_menu` (macOS/Windows) | ~~Fallback: rune-kit `Menu`~~ **Cancelled**: our own fallback |
| Tooltips | `.help()` | — |
| Colour picker, range slider | none | Build (§7.8.1, §7.8.2) |
| Font combobox | ~~rune-kit `Combobox`~~ **Cancelled** | suggestions from FONTS |
| Icons | `svg` feature (default) | `icon()` with currentColor substitution and a raster cache; if the API is unknown, resvg → `Pixels` |
| Canvas animation | `Pixels` (set from any thread) | anim thread + own disc fill (RainOrb) / resvg (hairline; the version Rune's `svg` feature already links) |
| Reduced motion | `cx.system_reduced_motion()` / `is_reduced_motion()` (answer 26) | — |
| Window drag regions / traffic lights | `Chrome { traffic_lights: (16, 17) }`, `.window_drag()` | D1 applies the §6.9 desktop rules |
| Text selection colour | `El::selection_color(Color)`, `MarkdownStyle::selection` (answer 25) | apply at each selectable root via a helper |
| Scrollbars | ~~rune-kit `scroll_bar` (answer 24: thumb colours, width, hover width, `native` gutter preset)~~ **Cancelled** | Style from `Theme::scrollbar`/`page_scrollbar` ~~; thumb radius, track inset and track colour are fixed (G2)~~ |

**Gaps (G):**
- **G1** Resolved: Rune has `Curve::tween` with exact cubic-bezier easing (§7.12).
- ~~**G2** Scrollbar styling: rune-kit `scroll_bar` styles thumb colours and widths only. Thumb radius (always a pill), track inset and track colour are fixed, so NeXT/CDE bevels and square thumbs are lost (accepted minor deviation, I12).~~ **Cancelled** with kit `scroll_bar`.
- **G3** Arbitrary user CSS rules can't apply natively. Only the §6.8 subset applies. Rules are still stored, copied and edited verbatim, and one extra help line says so.
- **G4** Tweaks with non-custom properties (e.g. `color: red`) used to style `<html>` directly. They are dropped from `DeclList`, so they vanish from the textarea after blur.
- **G5** `--spacing` tweaks are not supported.
- **G6** An invalid token value falls back to the built-in default, rather than CSS's "invalid at computed-value time".
- **G7** Fonts:
  - Rune has no `system-ui` (answer 27). macOS: `Family::Named("System Font")` (UNVERIFIED outside macOS; fallback Inter). **Deviation:** on Windows/Linux the UI font is Inter, not Segoe UI / Cantarell, unless embedded.
  - `tnum` works via `TextStyle::features` (answer 27); greyscale AA is UNVERIFIED (fallback: Rune's default AA).
- **G8** `px()` of an unparseable radius was NaN in the old app (the slider showed "NaNpx"). Rust shows 0.
- **G9** The focus ring is an approximation of the Chromium UA ring.
- **G10** Resolved: `cx.system_reduced_motion()` (answer 26).
- **G11** Skeleton sheen coherence needs each bone's window x from `cx.layout`. Without it, bones still pulse in sync but not as one sweep.

---

## 11. Work packages

| WP | Scope | LOC | Depends |
|---|---|---|---|
| **D2-WP1 Token engine** | `css.rs` (DeclList, Cascade, var(), color-mix/oklab, colours via `csscolorparser`, lengths, shadows, font stacks, rules subset), `theme.rs` (Theme struct, base layers §6.4, themes.json load, `mix`, `theme_vars`, COPIED, `token()`, radius scale, scrollbars), `themes.json` generation and assets. Golden tests §9.1 and §9.4. **Lands the `Theme` struct first, so the others can compile against it.** | ~1200 | C Prefs (types only) |
| **D2-WP2 Theme store** | `store.rs` (§6.7 complete), the `t()` thread-local and `begin_frame`, cross-window broadcast, preview, instant apply. Tests §9.2. | ~450 | WP1, C Prefs |
| **D2-WP3 Primitives + icons + type** | Button, SegmentedControl, PillSelect, Popover (stack, placement, dismiss), popover_panel, Logo, FileIcon, StatusBadge, ChangeBar, StepChip, ToolText, spinners, bone, flash_overlay, `icons.rs` and every `assets/icons/*.svg`, `ty::*`, `motion.rs` (the CSS curves as `Curve::tween` constants, `LoopSpec`s). Tests §9.6. | ~1400 | WP1 (struct only) |
| **D2-WP4 ThemeToggle** | §7.7 | ~200 | WP2, WP3 |
| **D2-WP5 Theme editor** | §6.10, §7.8, the colour picker, slider, prompt, sample asset and `sample_file()`. Tests §9.3 and §9.5. | ~900 | WP2, WP3, D3a parse/annotate/highlight, D3b `FileDiff` |
| **D2-WP6 Animations** | anim thread, RainOrb (core + engine + element), hairline kernel subset + sorter port + SVG mirror + resvg raster, `reduced_motion()`. Tests §9.7. | ~1100 | WP1 (colours only) |

**Parallelism**: WP1, WP3 (stubbing `t()` with `Theme::light()`) and WP6 start together. WP2 follows WP1. WP4 and WP5 follow WP2 and WP3. WP5 also waits on D3a and D3b. D1's root view needs WP2's `begin_frame`. Every other UI domain needs WP3.

---

## 12. Contract notes and open questions

- **N1 `ThemeMode`.** The TS `Mode` in `theme.svelte.ts` collides with the agents `Mode` and the page `Mode`. C should name it `ThemeMode { System, Light, Dark }`. The serialised values are `"light"` and `"dark"`; System is an absent key, never a stored `"system"`.
- **N2 `ThemeDef`.**
  - `shape` must be **ordered**: `Vec<(String, String)>`, or JSON pairs as in `themes.json`. Order matters for `theme_vars`, and so for the persisted `CustomTheme.vars`.
  - `roles` is a map. Its order doesn't matter.
  - `credit` is optional.
- **N3 `CustomTheme`.** It is `{id, label, from, vars?}`, serde camelCase, with `vars` skipped when None. It lives in Prefs, not on disk under GUIDES_DIR. No migration from the old localStorage is planned; the question is whether C wants a one-time import from Electron's LevelDB.
- **N4 Prefs.** It must support dynamic keys (`theme-css:<id>` and `theme-rules:<id>`) and key removal. Writes should be cheap, because the editor writes on every keystroke. Debouncing the disk flush is fine, but reads must see the new value at once.
- **N5 `FileStatus`.** StatusBadge needs exactly `modified | added | deleted | renamed | copied`.
- **N6 StepChip props: resolved.** Contracts' `StepChip` (guide.rs); D4 supplies them. `href` becomes a navigation callback.
- **N7 D3a / C.** D3a owns `TokenType`, `TokenRole`, `role_of` and `LineToken`, which go into contracts.
  - D2 needs `TokenType::COUNT`, `as usize` indices in TOKENS order, and `from_name`.
  - D2 keys colours **per TokenType**, not per role (§6.6).
  - D3a's "bold/italic not used" is incorrect: theme-github applies bold, italic, strike and underline to the tokens listed in §6.6, and D3b should apply `TokenStyle`.
  - If D3a moves to tree-sitter or syntect, it must map its scopes onto these TokenTypes.
- **N8 D1.** It must:
  - call `begin_frame` in every window's view
  - route Escape and pointer-down to `PopoverStack` before other handlers
  - implement the title-bar no-drag-while-popover rule
  - keep the 12 px page scrollbar gutter
- **N9 Open question.** The old app opened `/theme` as a route in the same window. Should Rust keep that, or open a separate settings window? This spec assumes a route in the same window, and preview works for every window either way.
