# Known issues and open work (Rust port)

The port follows the Svelte + Electron app as of upstream commit `1548510`; `specs/09-upstream-delta.md` triages
every upstream commit. Feature specs live in `specs/`.

## Not ported (yet)
- Upstream commits after `1548510`.
- Vim keys in the editor, the agent terminal widget, the theme editor — paused.
- Pasted/dropped images in chat messages (upstream 50557b6).
- Branch name suggestion (D1-R81).
- Windows and Linux builds (macOS only for v1).

## Dropped on purpose
- Change map, 3D visualisation and the LSP/blast-radius features.
- The morphing orb (only the rain blob is kept).

## Open UI issues
- The mode bar sits 14 px above the rail and toolbar instead of 16 (the 44 px bar height feeds several sticky offsets).
- The View popover's inner corner radius doesn't nest with its outer one.
- About 115 tooltips are drawn by macOS and can poke past the window edge; `primitives/tip.rs` is the clamped
  replacement, used only for "Choose folder…" so far.
- Some hand-rolled panels aren't on the shared popover yet: the selection offer, the rail tooltip, the ask lens and
  the agent picker alert.
- In a narrow window, a guide with long lines can squeeze its sidebar, which moves the side-by-side threshold.

## Rune limitations worked around
- Hover ignores what covers the pointer; layers mark what's under them inert while the pointer is on them.
- A `.scroll()` element's own bottom padding isn't scrollable extent; padding goes on a column inside it.
- Inline SVG diagrams render as one raster per state (no live SVG): no hover glide or part tooltips, and parts open
  by pointer only.
- Markdown list items and quotes grow from no width, so in a box as wide as its content they wrap a word a line; a
  user message with one fills its 85% instead of fitting its text (`ui/chat/user_message.rs`).
- A `stick_bottom` viewport follows its end as drawn, read from the last of what scrolls. The transcript ends on
  a spacer for that (`ui/chat/transcript.rs`): springing while the transcript is written, so the foot stays still
  and what's above eases up as something opens (landing at once, the view went to its new end in one frame);
  landing at once when idle, where a disclosure pressed holds its line with `tx.keep_on_screen`
  (`ui/chat/steps.rs`, `step.rs`) and a spacer still on its way made the view jump by what closed and slide back.

## Code quality
- `dead_code` / `unused_variables` lints are still "allow"; turning them on surfaces unused fixture parameters
  (e.g. 40 in `sloppy-git`'s fake).
- Some code comments cite `gaps/<id>.md` or `spikes/…` notes from the port's working files, which aren't in this
  repository.
