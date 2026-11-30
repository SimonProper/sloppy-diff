# sloppy-code

A Rust desktop app on Rune (a GPU UI framework, pinned by rev in `Cargo.toml`). The UI is `crates/sloppy-app`.

## Rune is not CSS

Rune's layout is flexbox (Taffy), and most web habits carry over. These don't, and each has shipped as a bug here:

- **A border takes no space and is painted over by filled children.** `.border(..)` is drawn inside the element's
  own box. On a card whose children have a `.fill(..)`, draw the border last, as an unfilled child pinned to the
  card (`ui/pr/started.rs`), or inset the filled child by the border's width (`ui/shell/sidebar.rs`, the rail).
- **`el()` is a row, and a row stretches its child to its own height.** `el().max_h(H).child(content)` makes the
  content exactly `H` tall: it never measures as too long and nothing overflows to scroll. A clamp or a scroll body
  is a `col()`, or the row gets `.items_start()`.
- **A scroll viewport needs a bounded height all the way down.** Flex items don't shrink below their content: put
  `.shrink().min_h(0.0)` on every column between the element with the height cap and the `.scroll(..)` one. To pin
  a header or an input, scroll the part between them, not the whole panel (`ui/pr/review_card.rs`).
- **There's no z-index: Rune paints in tree order.** An overlay drawn where it's built is painted over by what
  follows it and cut by its ancestors' clips. A menu, dropdown or popover goes through `popover()`
  (`ui/visual/primitives/popover.rs`, `anchor` for a trigger drawn elsewhere): its body is drawn in the root's
  overlay layer, above everything, modals included, and Esc and a press outside close it. Don't hand-roll
  `.anchored(..)`; extend the primitive (the field's `@` and `/` menu, `ui/chat/editor/field.rs`).
- **Moving an element to another parent rebuilds it**, which flickers. Keep one tree for both states of a toggle
  and change only styles on it (`clamped` in `ui/pr/comments.rs`).

From Rune's own README (`crates/rune/README.md` in the pinned rev's cargo git checkout, "What exists → Layout"),
copied here so they're read every session. Copy over any that are added when the rev is bumped:

- `.grow(g)` is `flex: g 1 0`: flex-basis 0, so the element is only as big as the free space its parent leaves. In
  an auto-height column there is none, and a grown `.scroll(..)` viewport collapses to 0 pt. Bound an ancestor's
  height (`.h(..)`, `.h_full()`) or set `.min_h(..)`.
- Flex items default to a minimum of their content size, so a nested flex column overflows its parent instead of
  shrinking and the scroll inside never scrolls. Put `.min_h(0.0)` on each column between the bounded ancestor and
  the viewport.
- `.virtualize(..)` only works on a growth stack: call `.growth(GrowthSpec)` on the same element, and make it the
  scroll viewport's first child.

What this app works around is in `docs/known-issues.md` ("Rune limitations worked around"). The rest of that README
(2,800 lines: text, overlays, motion, the headless tooling under "Agent tooling") is too long to copy; read the
section a task touches.

## Checking UI work

- Tests: `cargo test -p sloppy-app --test app --test fixtures`, then `cargo clippy -p sloppy-app --tests`. Views
  are tested with `Headless` (`crates/sloppy-app/src/testing.rs`), by key, text and rect.
- **Any view that clamps, truncates or scrolls gets a test with content long enough to do it**, asserting that the
  rest of the view (header, input, border) is still where it should be. Short fixtures ("x", "first") pass on
  views that are broken for real content.
- A rect read right after `h.click(..)` can be one frame old: run `h.frame()` twice before asserting on layout.
- **Stills before and after.** `scripts/snap.sh target/snaps/before`, the change, `scripts/snap.sh
  target/snaps/after`, then look at the stills that differ. It renders every scene of
  `crates/sloppy-app/src/scenes.rs` headless, on fixture data (`--fixture`). A view with no scene isn't covered:
  add one with the change (it starts its page with `start_at`). Extra Rune flags pass through (`--theme light`).
  A state a press away is a still with a script (`scripts/snap/*.json`, added to `snap.sh`), not a scene that
  fakes the press. Headless, each frame waits for what's loading (`Bridge::wait`), so `--snap out.png --at 1`
  is of a loaded page. The fixture pull request has one comment long enough to clamp (`sloppy-gh`'s fake).
- The stills need Metal. In a sandbox that withholds it (the app panics with "a Metal shared event"), don't work
  around it: ask the user to run `scripts/snap.sh` and say the change hasn't been seen.
- Passing tests don't show that it looks right. Say so when a change hasn't been seen in the running app or a still.
