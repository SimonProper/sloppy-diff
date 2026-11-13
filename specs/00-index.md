# sloppy-diff → Rust + Rune port: spec index

Source of truth: `<old-app>` **working tree** (dirty tree counts, including untracked `src/lib/components/chat/`).

**Port baseline (reconstructed 2026-11-12):** guided-diff commit `dc287b2` (2026-11-06 14:51) plus its dirty working tree that day; the specs were written from that and committed 2026-11-07. By 2026-11-11 the old repo had moved 28 commits to `a044250` (agents/worktrees, chat incl. the ask→chat rename, live terminals, theme accent `#04f`, icons, segmented), with uncommitted rain-orb/AgentOrb work and the hairline sorter removed.
**Upstream delta:** triaged per commit in `09-upstream-delta.md` (to `1548510`); its skip list is deliberate.

**Repin plan:** WPs not yet started (D8-WP7 terminal widget, D8-WP9 agents page, D5-WP10 vim) port from `a044250` (or the user's latest commit at start). After the first usable build, a delta pass: per merged area, diff `dc287b2..<new pin>`, turn it into small catch-up WPs per owner, then record the new pin here.
Goal: 1:1 behavioural port. Same features, same keyboard shortcuts, same strings and prompts, same visual tokens, same on-disk formats. The Rust app must be able to read guides, threads and explainers written by the old app.

**Out of scope (user decision):** Visual explainers (the 3D Three.js walkthrough). That means `lib/explainer/*`, `server/explainers.ts`, `ExplainerView`, the "Visual explainer" view tab and the `explainers/` storage are not ported.

## Files

| File | Domain | Owner agent |
|---|---|---|
| `00-index.md` | conventions (this file) | supervisor |
| `01-structure-map.md` | raw structure map of the old app | scout |
| `02-contracts.md` | shared types, backend API surface, persistence, prefs, env, errors | C |
| `10-shell.md` | D1 app shell, window, routing/page orchestration, title strip, sidebar layout, repo/ref pickers | D1 |
| `20-visual.md` | D2 visual system: themes, tokens, colours, spacing, typography, primitives, animations, theme editor | D2 |
| `30-diff-engine.md` | D3a git reads, diff parse, token/reformat annotation, syntax highlighting, tree/split/whole | D3a |
| `31-diff-viewer.md` | D3b FileDiff, FileList, FindBar, toolbars, folds, find | D3b |
| `40-ai-guides-explainers.md` | D4 Claude/Codex CLI runner, jobs, guides (visual explainers: out of scope, U1; file name kept) | D4 |
| `50-ask.md` | D5 Ask AI threads, lens, composer, rich editor, vim, shared chat UI (modules renamed to chat/chats per b9a40bd; title and file name kept) | D5 |
| `60-lsp-blast-map.md` | D6 LSP client, blast radius, Change Map | D6 |
| `70-pr.md` | D7 GitHub PR review via gh | D7 |
| `80-agents.md` | D8 Agents tab: Claude Code sessions, worktrees, sync, terminals, palette | D8 |
| `90-rune-platform-notes.md` | what Rune / rune-kit provide, gaps, suggested crates | research |
| `03-integration-report.md` | cross-spec consistency check, coverage, fixes applied | integrator |
| `04-implementation-plan.md` | work packages + dependency graph for parallel Rust agents | integrator |

File ownership per domain: see `01-structure-map.md` §9, with D3 split as follows.
- **D3a** gets: `server/git.ts`, `changes.ts`, `highlight.ts`, `cpp.ts`, `testing/fixture.ts`, `lib/diff/{types,parse,hunks,split,tree,whole}.ts`, and `diff.remote.ts`.
- **D3b** gets: `lib/diff/{folds,path}.ts`, `find.svelte.ts`, and the components `FileDiff`, `DiffRows`, `DiffSkeleton`, `FileList`, `FindBar`, `ChangesToolbar` and `LayoutToggle`.

## Target architecture (fixed — all specs use these names)

There is one process. The HTTP / remote-function layer is gone, and the UI calls the backend in-process. There is a single cargo workspace:

| Crate | Contents | Spec |
|---|---|---|
| `sloppy-core` | shared types from `02-contracts.md`, paths (GUIDES_DIR etc.), `Prefs` store (replaces cookies + localStorage), env config, error type, process-spawn helpers | C |
| `sloppy-git` | git CLI wrapper (shells out to `git`, same commands as today); also `list_worktrees` / `main_checkout` (D8-owned, cycle break) | D3a |
| `sloppy-diff` | parse, annotate (token LCS/reformat), highlight, tree, split, whole-file merge; also `hunk_text` (D5-owned, cycle break) | D3a |
| `sloppy-ai` | claude/codex CLI runner (`AgentEvent`), job queue, guides | D4 |
| `sloppy-chat` | chat prompt/run/save, thread storage (was `sloppy-ask`; renamed per b9a40bd) | D5 |
| ~~`sloppy-lsp`~~ | DROPPED (pack drop-map): LSP client, blast radius, change map build | D6 |
| `sloppy-gh` | gh CLI + GraphQL, GitHub markdown sanitising; also `pr_context*` / `untrusted` / `cut` (D5-owned, cycle break) | D7 |
| `sloppy-agents` | Claude Code sessions (direct CLI stream-json control protocol — no Node SDK), worktrees, sync, watchers, PTY terminals | D8 |
| `sloppy-app` | the Rune binary. UI lives in `src/ui/<domain>/` (`shell`, `visual`, `diff`, `guide`, `chat`, `chats`, `map`, `pr`, `agents`). Each domain owns its folder. | all |

Backend runs on a tokio runtime. UI ↔ backend conventions (C defines them precisely in `02-contracts.md`):
- old `query`/`command` → `async fn` on the domain crate returning `Result<T, Error>`;
- old `query.live` → a function returning a stream of updates, which the UI drains via Rune's `AppHandle::update` (see `90-rune-platform-notes.md`);
- old SSE terminal endpoint → same live-stream convention.

### Naming rules (so parallel specs agree without talking)
- Rust type names = the TS type names unchanged (`DiffFile`, `Thread`, `WorktreeStatus` …). Fields = snake_case of TS fields; serde `rename_all = "camelCase"` where the type is persisted to disk in the old JSON format.
- Backend fn names = snake_case of the remote function name (`followWorktrees` → `sloppy_agents::follow_worktrees`, `askClaude` → `sloppy_chat::ask_claude`).
- Requirement IDs: `<DOMAIN>-R<n>` (e.g. `D5-R12`, `C-R3`). Work-package IDs: `<DOMAIN>-WP<n>`.
- A **shared type** (anything in `01-structure-map.md` §10) is defined ONLY in `02-contracts.md`. Domain specs list the shared types they use and describe the behaviour, but they do not redefine them. If a domain spec finds a field the contracts may have missed, it notes this under "Contract notes".

## Spec template (every domain spec uses these sections, in order)

1. **Scope**: what the domain covers. The owned source files, each with a ✅ meaning "read in full".
2. **Crates and modules**: where the code goes, using the table above.
3. **Provided interface**: every fn, stream, UI component or event other domains use, with Rust-ish signatures.
4. **Consumed interface**: what it needs from other domains (by spec file + name).
5. **Local data models**: types not in contracts.
6. **Behaviour**: numbered requirements (`Dx-Rn`). Be exact about:
   - algorithms
   - ordering
   - edge cases
   - error and empty states
   - caching / invalidation
   - timeouts and intervals
   - exact CLI args
   - exact user-facing strings
   - prompts
7. **UI**: layout tree, dimensions in px, tokens used, every state (loading/empty/error/hover/focus/selected), animations with durations and easing, every keyboard shortcut, and the focus rules.
8. **Persistence**: files, formats, prefs keys. Keep the on-disk formats compatible.
9. **Golden tests**: port every case from the domain's `*.test.ts` as an input → expected-output table or list, so the Rust tests can be written from the spec alone.
10. **Rune mapping and gaps**: which Rune / rune-kit pieces to use and what has to be built (see `90-rune-platform-notes.md`).
11. **Work packages**: tasks sized for one implementing agent (a few hundred to ~1500 LOC each), with dependencies on other WPs by ID. State which WPs can run in parallel.
12. **Contract notes and open questions.**

Long verbatim assets do not go inline. These are the agent prompts, `SKILL.md`, `template.html`, the JSON schemas and the theme tables. The spec lists them under "Verbatim assets" with source path → target path `crates/<crate>/assets/...`, and they get copied byte-for-byte. Short strings (labels, errors, prompt fragments under ~20 lines) go inline.
