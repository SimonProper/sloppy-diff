# Supervisor log: decisions and cross-cutting issues

These are inputs for the integrator (`03-integration-report.md`). Each item must be either verified as applied across specs or listed as open.

## User decisions
- **U1:** Visual explainers (3D) are out of scope. Nothing about them may remain in any spec: no `View::Explainer`, no explainer API, types, storage or WPs, no webview.

- **U2:** v1 targets macOS only. Windows/Linux paths stay in the specs, marked post-v1.
- **U3:** PR markdown deviations are accepted (alerts → quotes, details always open, video → link, no image sizes, kbd/sub/sup as text).
- **U4:** No migration of Electron settings. Start fresh; on-disk guides/threads still load.
- **U5:** /theme stays a route in the main window. Page zoom (⌘+/⌘−/⌘0) is dropped.
- **U6:** A second ⌘F does nothing (supervisor default, user not asked).
- **U7 (2026-11-08):** Change Map / canvas is PAUSED. D6-WP5 (change-map build), D6-WP7 (map canvas), D6-WP8 (map view) and milestone M6 are not scheduled until the user resumes them. D6-WP1–4 (LSP client, holds, launch, symbols/blast) stay scheduled because Ask's blast question (M4) uses them. D6-WP6 (already merged) stays. D1-WP8 keeps the D6-WP0 skeleton for the map view seam.
- **U8 (2026-11-08): first testable build = local only.** Priority is a build that validates performance of the diff plus the AI features Ask, Guides and Agents, on local repos/worktrees. Ask keeps the full rich editor (D5-WP9, then vim D5-WP10). GitHub PR work is DEFERRED: D7-WP3, D7-WP5, D7-WP6, D7-WP7, D7-WP8 and milestone M5 are not scheduled until the user resumes them (D7-WP4's pure helpers may still run as a soft dep). Also later: D2-WP5 theme editor, X-PKG. D6-WP1–4 (blast for Ask) run at low priority; Ask works without node.

## Supervisor decisions
- **S1:** No migration of old cookies/localStorage (they live in Electron's profile). On-disk GUIDES_DIR / `~/.sloppy-diff` files stay read-compatible.
- **S2:** Repo-dir slugs keep the UTF-16-unit replacement quirk (non-BMP char → two dashes) for on-disk compatibility.
- **S3:** Highlighted code is `text + Vec<LineToken>` with byte offsets and a `TokenType` role. D3a defines the variants, C holds the types, and D2 maps role → colour. No HTML strings anywhere (`DiffLine.html`, `Guide.summaryHtml`, `GuideSection.html`, `Message.html`, `PrComment.html`, `bodyHtml` all go).
- **S4:** Answers stream without the per-word fade (same as the old reduced-motion mode).
- **S5:** VS Code clipboard MIME is not supported. Only copies from our own diff paste as a code reference.
- **S6:** FileDiff is our own component, not rune-kit DiffView. Horizontal scroll is one shared offset for the whole page (option A), which is a deliberate deviation. Per-hunk scroll (option B) is UNVERIFIED.

- **S12:** Naming follows 02-contracts. The page mode is `DiffMode` (not `CompareMode`), the theme mode is `ThemeMode`, and the agents mode stays `Mode`. Tokens are `LineToken{start,end,ty: TokenType}` plus `TokenRole` (D3a). Other specs must be aligned to these.
- **S13 (resolves I1): one Markdown renderer.** It is rune-kit `Markdown`, fed a Markdown *string*, with `.images(..)` for images and `on_link` for links. Rune can't render from an AST (answer 15).
  - D5: model output goes in as markdown, with the dialect rules applied as a pre-pass over the source string.
  - D7: github_markdown sanitises GitHub `bodyHTML`/markdown into a *sanitised Markdown string*. The image host allowlist is enforced in the `.images` callback, and links are pressed via `on_link`.
  - `GhDoc` is not a shared type. If D7 needs an intermediate tree it stays private to sloppy-gh. Shared PR types carry `body: String` (sanitised markdown).
  - Features kit Markdown lacks (GitHub alerts, …) are listed as deviations or as rune-kit wishes, not as a second renderer.
- **S14 (resolves I2): rich editor, staged.**
  1. Use rune-kit `TextArea` + rich `TextEdit`. Our `Doc` model is the source of truth: load via `from_parts`, diff back in `on_input_change`. Vim goes through `on_input_key` + `tx.send_key` (j/k → Up/Down, 0/$ → ⌘←/⌘→ or Home/End).
  2. Headings, task items and ordered-list starts are unsupported in v1 and listed as deviations. Run a headless test early of whether size-changing decoration spans reflow (that would enable headings).
  3. A custom Parley editor (~3–5k LOC) is a separate, later WP, only if (2) blocks the product.
  
  The editor API (Doc ↔ TextEdit adapter) is one WP in D5, used by D7 and D8.
- **S15: popovers that must not flip** store their side on open, compute the position with `rune::anchor_rect`, and place themselves with `.absolute` (answer 17). Otherwise use `anchored_fit`.
- **S16: images and avatars** are fetched with `reqwest` (fetching isn't built into Rune) and decoded via `ImageCache::load`. *Amended after SP-MD:* sloppy-app also depends on `image 0.25` (default-features off; gif + webp) only to switch on Rune's own GIF/WebP decoders. Animated GIFs show their first frame.
- **S17: Ownership of the page/nav core.** 02-contracts (sloppy-core / sloppy-app bridge) defines Location, Route, DiffRequest, the load_page/PageLoadEvent stream, invalidate_page/invalidate_all + ReloadDone, cache, timing, log, errors, chunk, same_sha/time_ago, the login PATH and the GUIDES_DIR default. 10-shell references them. Place/Tabs/LoadOutcome belong to D1.
- **S18:** Types follow C: `Source.root: String` and PR numbers are `u64` everywhere. The provider is read from the global `prefs()` handle, not passed as an argument. The domain specs (D5 and any others) adjust.
- **S19:** The highlight types (Language, TokenType, TokenRole, role_of, LineToken) live in `sloppy-core::types::highlight`, because core's DiffLine embeds them, and sloppy-diff re-exports them. D3a stays authoritative on the variants. Git errors are `Error::Process(ProcessError)`, with `sloppy_git::GitError` as an alias.
- **S7:** Fix the CRLF bug. The old parser drops hunks whose `@@` line has a section header in CRLF files, because JS `.` doesn't match `\r`. The Rust parser handles them correctly, and this is listed as a deliberate deviation in 30-diff-engine.md.
- **S8:** Syntax highlighting = a port of the twinkleplop grammars (data, dumped to JSON) plus a tokenizer VM, not tree-sitter/syntect, because token boundaries drive the intra-line token diffs. Conformance is checked against a Node-generated corpus.
- **S9:** Agents fork uses `claude --resume X --fork-session` (D8), and Session gets `fork_of`.
- **S10:** Map edges are Rune canvas Shapes under a camera (live_offset + live_scale), with our own distance-to-segment hit-testing. There is no tiny-skia. Line opacity is baked into opaque colours, which is an accepted minor deviation (D6 §7.5).
- **S11:** LSP servers run on the user's `node` (NODE_BIN / PATH) from a bundled `<resources>/lsp/node_modules` with pinned versions, falling back to servers on PATH (D6).

## Cross-cutting issues for the integrator to resolve
- **I1: Markdown pipelines.** D5 targets rune-kit `Markdown` with dialect rules; D7 builds a `GhDoc` tree via comrak plus a sanitiser. Decide on ONE document model and renderer, with two front-ends (model output vs GitHub comments). Check the Rune answers 15–16 in `90-rune-platform-notes.md`.
- **I2: Rich editor.** D5 proposes its own Doc model on top of rune-kit TextArea (headings, tasks, ordered starts, vim screen-line queries). See the Rune answers 11–14. It is reused by D7 (CommentEditor/CommentField) and D8 (AskField), so its API must be stable before those UIs.
- **I3: Page reload / invalidation.** Needed by D1 (orchestrator), D7 (focus/visibility/poll, awaitable background reload, `navigation_pending`, keep form state) and C (the mechanism). Make sure they agree.
- **I4: RowIndex API.** D3b's final names (rows/row/row_rect/scroll_row/scroll_to_file/split_partner/flash/card_rect*/selected_span/last_copy) must be what D5 (rows.ts replacement) and D7 (jump.ts replacement) use.
- **I5: Scroll host.** The D1 files page and the D4 GuideView must both host `scroll_xy` + `on_visible_rows` + the overlay sticky header + content width (D3b R24/R30).
- **I6: Late messages.** Some agents finished before follow-up messages arrived. Verify that each forwarded gap was actually applied (grep the specs), not just that it was sent.
- **I7: New dependencies** proposed across specs (reqwest, image, comrak, scraper, fancy-regex, notify, portable-pty, alacritty_terminal, tree-sitter/syntect, …). Produce one deduped list with a justification each, and reject duplicates (e.g. two regex crates, two markdown parsers).
- **I9: Copy tracking.** Every non-diff copy path must call `clear_last_copy()` (D3b note 13, D5).
- **I10: JS-semantics helpers** shared across D3a/D6/D7/D1: UTF-16 length/offset helpers, `locale_cmp`, JS-number formatting, ASCII `\w`. Put them once in sloppy-core, not per crate.
- **I11: D2 → others** (20-visual.md contract notes N1–N8): ThemeMode; ThemeDef.shape as ordered pairs; CustomTheme serde; Prefs with dynamic keys and cheap debounced writes (the editor writes per keystroke); syntax colours: RESOLVED as `Theme::token(ty: TokenType) -> TokenStyle`, keyed per TokenType, because theme-github colours are per token and don't follow the role map. TokenRole/role_of are used only to build the tables. D3a exposes `TokenType::COUNT`, `from_name` and the index order; verify that D3a and C match; D1 must call `begin_frame` per window, route Esc/pointer-down to the PopoverStack, and keep the 12 px page gutter.
- **I12: Motion. RESOLVED** (Rune answer 22): Rune has `Curve::tween(secs, Easing::cubic_bezier)`, so no custom Tween helper is needed. Apply Rune answers 19–27 to the D1/D2 open items:
  - focus via `on_window_focus`; visibility by polling `is_visible()`;
  - `tx.focused()` returns the key;
  - no pinned virtual rows, so off-screen row state lives in app state;
  - multiple and inset shadows are OK;
  - scrollbar: rune-kit `scroll_bar` (thumb radius not configurable, which is a minor deviation);
  - `selection_color` is themable;
  - `system_reduced_motion()`;
  - fonts: set mono `families` explicitly, there is no system-ui, embed or name "System Font" on macOS, and `features("'tnum' 1")`.
- **I13: Unverified goldens.** D4's new test expectations (L5–L9, C16–C20, G4–G10, …) were derived by reading the code, not by running it. Mark them as such in 04-implementation-plan.md, so implementers verify against Node first.
- **I14: Two markdown parsers.** D5 uses pulldown-cmark (pre-pass, suggestion fences, lossless check), while D7 uses comrak (GitHub passes: alerts, task boxes, refs). Pick ONE crate for both. comrak is the likelier fit for GFM fidelity plus source positions; pulldown-cmark is lighter, and rune-kit may already use it, so check its Cargo.toml. Update both specs.
- **I15: D5 `Message.display`** is a prepared-only field (the answer minus placed suggestion blocks) with a `display_text()` fallback. Add it to C.
- **I16: C-R11 `force = true` on repo pick.** D1 says this contradicts the old source. Check +page.server.ts and the repo-pick flow, and follow the source.
- **I8: Error type.** Merge the requirements from D1 (git stderr minus "fatal: ", BadRequest, Clone), D5 (NotFound) and D7 (gh-not-found distinct from a run failure).
