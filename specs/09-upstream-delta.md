# 09 — Upstream delta since port baseline

Baseline dc287b2 → upstream HEAD 1548510 (date of triage 2026-11-12). 29 commits. SKIP entries are deliberate and must not be "fixed" by later workers; new SKIP decisions get added here. Every commit appears exactly once; where a commit is partly web-only the split is stated in its row. Agents-page UI commits are absorbed by D8-WP9, which ports from upstream HEAD, so those rows need no separate WP unless the page is already ported.

## Deliberately skipped

| commit | subject | why skipped |
|---|---|---|
| c4fc65e | Every stream over one SSE /live connection, not one request each | Browser six-connections-per-host workaround. Native: in-process channels. Kept: a worktree whose folder is gone must not kill the worktrees stream (D8-WP4 watcher). |
| ac4c290 | live: unfollow-before-start, reconnect, dev-server reload, invalidateAll parity | SSE reconnect/dev-reload/invalidateAll are web-only. Kept elsewhere: "terminal gone says so" (D8-WP7); worktrees reread after GitHub write (PR scope). |

Partial skips recorded under other classes: 4413cdb (vitest + happy-dom test infra), 2d54dbf (SvelteKit layout context, page height, tab page load).

- 1548510 (partial, user 2026-11-13): the morph orb (event-driven shapes: file tree, diff, commits, steps, check, cross) is dropped. Kept: the rain blob, bigger and from the first frame, for the working row and the guide-generation loading state (replaces the hairline sorter).
- Map / change-map and 3D visualisation (D6, M6): dropped by the user on 2026-11-13.

## Deferred (outside first-build scope)

| commit | subject | picked up by |
|---|---|---|
| a044250 | Terminal gone said above the panel; XTerm cleanup | D8-WP7 terminal widget (on hold) |
| ~~50557b6~~ | Images pasted/dropped into messages, sent as image blocks | done 2026-12-01: agents and chats, pasted, dropped or picked (`ui/chat/images.rs`, `sloppy-ai/src/images.rs`) |
| 35eaee8 | Answers that draw: inline SVG; agent rule skills | new-feature pass after first build (needs an SVG render decision in Rune) |

## Structural (port soon)

INT ruling 2026-11-12: order is 4cdf0a8 (folded into D8-WP9 / D3b-WP4 as they land) → actions 4413cdb+2bd1db7 and icons bb9ec79 (right after the first build, before more UI) → b9a40bd naming and 29b2e3d ref cards in the catch-up pass. 50557b6 and 35eaee8 moved to Deferred: new features, not prerequisites for porting more UI.

| commit | subject | affects | note |
|---|---|---|---|
| 4cdf0a8 | Session docked beside diff; lines picked added to it; shared chat components | D3b-WP4, D5 chat, D8-WP9, D1 page | Chats and sessions share header, composer, steps, working row, turn meta; worktree's sessions listed over the diff's chats. Mirror this shared layer before porting more chat UI. |
| b9a40bd | Rename ask to chat throughout; shared chat / chats / diff modules | D5, D4, all Rust module names | Port names should follow: shared = chat, diff's chats = chats, line spans = diff. Update spec file/module names (50-ask). |
| 4413cdb | Actions, layers, keybindings in $lib/actions | D1 shell, D5 editor, all UI | Key dispatched to the action bound in the top layer. Port the model (actions, layers, bindings). Skip: vitest/happy-dom test infra, use Rust tests. |
| 2bd1db7 | Page shortcuts as actions; dialogs as layers; buttons as action controls | D1, D2 Modal/Button, D3b, D5, D8-WP9 | Replaces keys.ts and modal.ts. Dialog layer turns page shortcuts off; button shows tooltip, shortcut, spinner from its action. Depends on 4413cdb. |
| bb9ec79 | Icons drawn once on a 16 grid, shown by Icon name | D2 icon set | One icon registry before more UI; Logo, file marks and the map's drawings stay separate. |
| 29b2e3d | `path:line` refs drawn as expandable line headers; agents told how to write refs | D5 chat/markdown, D4 prompts, D3b | RefCard/Refs shared by chats and sessions; refs resolve from diff, else file, re-found by content. Prompt text must match. |

## Polish (catch-up pass after first build)

| commit | subject | port area |
|---|---|---|
| fe588b8 | Worktree push (lease-safe) and removal with unpushed warning | D8 worktree ops + agents page (WP9) |
| 6fe8aa3 | Session steps stay open while working; eased height and fades | D5 chat Steps |
| 6e88700 | Session row clickable anywhere; worktree click opens new session | D8-WP9 agents page |
| 1247e34 | Rebase offered beside push when behind base | D8 worktree ops, WP9 |
| 0172838 | Rebase-in-progress not shown as conflicted; conflicts asked in open session | D8 sync, WP9 |
| 7ab64f4 | Worktree actions grow and fold with eased fade | D8-WP9, D2 motion |
| 4b12b55 | Worktree mid-rebase named by branch, not detached | D8 worktrees backend |
| 075e79f | Worktree actions open on hover of own row only | D8-WP9 |
| a69ee6e | Accent becomes cobalt #04f; done-unseen session is a dot | D2 tokens, chrome |
| ef7f250 | Working session dot pulses in text colour | D8-WP9 |
| 0ae6ed5 | Ref in sent message drawn as chip, not oversized chevron | D5 chat |
| 5dc1128 | Sent message animates in; session follows to end on send | D5 chat |
| 024c8c4 | Sent message not clipped while opening; scale from bottom centre | D5 chat |
| fe67efa | Worktree tab clickable over whole pill | D1 WorktreeStrip |
| 2d54dbf | Title bar drawn once by layout; tabs kept while loading | D1 shell (page-height/load parts dropped: web-only) |
| 14b7c33 | Segmented control background slides across mode switch | D2 SegmentedControl |
| 20987f9 | Chat follows its end; step icons by verb; file chips | D5 chat |
| 1548510 | Morph orb from guide events replaces hairline figure | D2/D4 working row, guide progress |
