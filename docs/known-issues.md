# Known issues and open work (Rust port)

The port follows the Svelte + Electron app as of upstream commit `1548510`; `specs/09-upstream-delta.md` triages
every upstream commit. Feature specs live in `specs/`.

## Not ported (yet)
- Upstream commits after `1548510`.
- Vim keys in the editor, the theme editor — paused.
- The terminal (⌘J, in the right-hand panel; libghostty-vt through `sloppy-term`): no selection or copy, paste,
  mouse reporting, cursor blink or IME composition; double box-drawing lines and diagonals come from the font,
  dashed lines are drawn solid and rounded corners square (`terminal_shapes.rs`); without a Ghostty config only
  red and green of the ANSI colours are the theme's; of a Ghostty config, `config-file` includes, named colours
  and `cursor-style` aren't read, and its `font-family` is found by file name in the Fonts folders
  (`terminal_look.rs`); no Run/Stop for the
  run script; open isn't remembered across launches; no button for it on the diff, guide and PR pages (the agents
  page has one).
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

## The factory (a first version)
- It has run on fixtures only: no flow has been taken through Claude Code, the checks script and the reviewer for
  real yet.
- The reviewer's findings are listed on the flow's card, not marked in the diff.
- A spec is approved or its request revised; it can't be edited, and it's shown as the markdown it's written in.
- The spec and review agents use the CLI's own model unless `FACTORY_SPEC_MODEL` / `FACTORY_REVIEW_MODEL` name
  one, and are Claude Code whatever the provider setting says. The builder uses the agent settings.
- One flow at a time is all it's meant for: nothing queues or limits them, and nothing takes requests from issues.
- Removing a flow that's running stops it without asking.

## The agent's `/` commands (a first version)
- The list is asked of Claude Code once per app run, in the first repo an agent's field is shown for: a command
  or skill added while the app runs, and another repo's own, aren't offered until a restart.
- Which commands to leave out (the ones for Claude Code's own terminal UI, and `/clear`) is a list of names in
  `sessions/controls.rs`, from one CLI version. Others that do nothing in a session may still be offered.
- A command isn't checked before it's sent, and a sent one shows as a message like any other. What a command
  prints itself (`/context`) isn't shown; `/compact` shows as "Compacted the conversation" once it's done, with
  nothing while it runs.
- The argument hint isn't shown, and a command's aliases (`/review` for `/code-review`) aren't searched.
- Further into a message, a `/` offers only what Claude Code doesn't mark `builtin`: the user's, a project's and
  the plugins' skills. Its bundled skills (`/simplify`, `/code-review`) are marked like its commands, so they're
  offered only at the message's start, though the model could load them from anywhere.
- Not sent to Claude Code for real yet: seen in a still on fixtures only.
- A chat offers only the skills, even at a message's start: its first message goes after the diff's context, where
  a command never runs. It runs in its own folder, so a repo's own skills may be offered and missing there. For the
  user's skills and plugins, chats load the user's settings, their hooks and CLAUDE.md with them.

## Images for agents and chats
- Codex takes images with `--image` on a new conversation only: a follow-up names their files in the prompt for
  it to view, as `codex exec resume` has no such option. Not run against a real Codex (none installed here);
  Claude Code's stream-json with images was, for both a session and a chat.
- A new session in a new worktree needs text, its branch is named after it; images alone start one elsewhere.
- A transcript's image is kept under a 64-bit hash of its data: two images colliding would show one for the other.
- An image waits in `images/pending/` (cleared at launch) and moves on sending: a session's to `images/`, kept as
  long as sessions are (never removed), a chat's to `threads/images/<thread>/`, removed with its thread. When a
  session's transcript replaces the messages the app sent, their files stay, and the transcript's copies are
  written beside them. A send whose saving fails after the move gives the field back paths that are gone.
- Seen in stills on fixtures (`agents-images`, `agents-images-sent`, `pr-guide-chat-images` in `scripts/snap.sh`),
  not in the running app: drop, the picker and Preview are tested headless only.

## Rune limitations worked around
- Hover ignores what covers the pointer; layers mark what's under them inert while the pointer is on them.
  A field's `@` and `/` menu doesn't: inert drops the focus inside it, and the field must keep it. What's under
  that menu can light on hover through it.
- A `.scroll()` element's own bottom padding isn't scrollable extent; padding goes on a column inside it.
- The wheel goes to the innermost viewport under the pointer even when it has nothing to scroll, so over
  `rune::auto_grow`'s field the page around it didn't scroll. `primitives::auto_grow` is a viewport only while its
  field is taller than its cap.
- Inline SVG diagrams render as one raster per state (no live SVG): no hover glide or part tooltips, and parts open
  by pointer only.
- Markdown list items and quotes grow from no width, so in a box as wide as its content they wrap a word a line; a
  user message with one fills its 85% instead of fitting its text (`ui/chat/user_message.rs`).
- A picture that's `w_full().max_w(..)` in a column (kit Markdown's images) has its height counted from the
  unclamped width, leaving a blank under the column; `ui/chat/markdown.rs` puts each image in a row.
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
