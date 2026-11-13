STRUCTURE MAP: sloppy-diff (<old-app>)

Before you split the work, know that this is not a classic Electron IPC app. There is no preload, no ipcMain and no ipcRenderer. Electron forks a **SvelteKit (adapter-node) server** into a utility process and opens a BrowserWindow on `http://127.0.0.1:47613`. The page talks to the server only over HTTP:
- SvelteKit page `load`s
- **remote functions** in `*.remote.ts`: `query`, `command` and `query.live`, which is a streaming async generator
- one SSE endpoint

In the Rust port, this "IPC" layer turns into in-process calls between the UI and a backend.

The working tree is dirty: 20 modified files, plus untracked `src/lib/components/chat/` (7 files) and `src/lib/ask/span.test.ts`. Specs should treat the working tree as the source of truth.

The SvelteKit SSR is off (`ssr=false`). The server only loads data and the browser renders everything.

====================================================================
1. WHAT THE APP DOES
====================================================================
- **Purpose:** sloppy-diff is a local desktop diff viewer for reviewing code changes in any git repo on the machine. The repo picker scans `~`.
- **Ways to compare:**
  - Uncommitted (working tree, including untracked files)
  - Branch (from its fork point, optionally narrowed to a span of commits)
  - Single commit (stepped with `[` and `]` along a "lane")
  - Range (any two revisions)
  - GitHub PR (via the `gh` CLI)
- **Diff display:** split or unified layout, line-level or token-level intra-line highlighting with detection of reformat-only changes, and syntax highlighting via twinkleplop.
- **AI features**, using the user's own `claude` or `codex` CLI:
  - **Guides:** the change split into ordered review sections.
  - **Visual explainers:** a 3D Three.js walkthrough HTML rendered in a sandboxed iframe.
  - **"Ask AI" threads:** questions about picked lines, shown in a docked panel or a "lens" overlay. These include a **Blast radius** analysis built on language servers.
  - **Change Map:** an LSP-derived graph of the declarations the change touches.
- **PR review:** comment, reply, resolve, submit review, merge, close and similar actions through gh GraphQL.
- **Agents tab (prototype):** runs Claude Code sessions in git worktrees via `@anthropic-ai/claude-agent-sdk`, with:
  - a worktree sidebar showing ahead/behind/dirty, fetch every minute, pull, rebase, push and delete
  - approvals, mode, model and effort switching
  - forking sessions and importing terminal sessions
  - embedded terminals via node-pty and xterm
- **Themes:** 16 built-in themes plus user custom themes, with a `/theme` editor page.

====================================================================
2. FILE TREE (excluding node_modules, build, dist, .svelte-kit, .guides; line counts)
====================================================================
Tests are listed with "+T" for the test file's line count.

**Root and config**
- `package.json` 104: scripts (dev, build, app, app:dev, dist, test, check), dependencies, electron-builder config (appId `dev.sloppy-diff`; asarUnpack of the TypeScript/Svelte language servers and node-pty)
- `vite.config.ts` 52: plugins `themes()` (serves virtual `virtual:themes.css` from `themes.ts`), tailwind and sveltekit; `remoteFunctions` on; `.guides` is not watched; vitest env
- `tsconfig.json` 20, `prettier.config.js` 12, `.npmrc` 1, `pnpm-workspace.yaml` 5, `.gitignore` 25, `.prettierignore` 12, `.vscode/{extensions,settings}.json` 3/5
- `README.md` 84: feature list, keys table, environment-variable settings table
- `static/robots.txt` 3

**electron/**
- `main.ts` 146: Electron main process: single-instance lock, login-shell PATH, utility-process server, BrowserWindow, menu
- `server.ts` 41: utility process that starts the Vite dev server (`--dev`) or `build/handler.js` on the ORIGIN port, then posts `{url}` or `{error}`
- `icon.svg` / `icon.png` / `icon.icns`: app icon

**src/ shell**
- `app.html` 64: inline pre-paint theme script (reads localStorage theme keys, sets the `.dark` class, the theme class, inline vars and a `#theme-rules` style). Adds `html.desktop` on Mac Electron.
- `hooks.server.ts` 29: refuses cross-site requests (`sec-fetch-site` and `origin` checks) and sets CSP `frame-src 'self'`; `handleError` shows the real error message

**src/routes/**
- `+layout.svelte` 14: imports `@twinkleplop/theme-github`, `layout.css`, `virtual:themes.css` and `*.custom.css`; favicon
- `+layout.ts` 3: `ssr = false`
- `layout.css` 509: Tailwind v4 `@theme` tokens, base CSS variables (colours, diff colours, shadows, radius, font stacks), global rules
- `+page.server.ts` 468: main load. Mode from URL, git selection, diff parse/annotate/highlight, caching, guide and thread lookup, PR revalidation. Streams `diff` and `fresh` promises.
- `+page.svelte` 1434: main page orchestrating the header, mode bar, view tabs (overview, files, guide, map, explainer), sidebar, ask panel and keyboard handling
- `no-diff.ts` 21: empty diff payload shape
- `page.server.test.ts` +T174
- `agents/+page.server.ts` 16: load of `{repo: mainCheckout, here}`
- `agents/+page.svelte` 989: Agents page: worktree sidebar, sessions, new-session composer, settings dialog, terminal panel, command palette
- `agents/terminal/+server.ts` 28: SSE `GET /agents/terminal?id=` streaming terminal output
- `theme/+page.server.ts` 37: sample diff for theme preview; `theme/page.server.test.ts` +T13
- `theme/+page.svelte` 497: theme customizer (colours, corners, fonts, CSS rules, copy theme, LLM prompt)

**src/lib/ (top-level modules)**
- `agent.ts` 14: `AgentProvider` ('claude' | 'codex'), labels
- `agent.remote.ts` 21: `getAgentProvider` / `setAgentProvider` (cookie)
- `repos.ts` 25: `FoundRepo`, `Scan`, `repoName`
- `repos.remote.ts` 36: `getRepos`, `rescanRepos`, `pickRepo`
- `refs.ts` 54: `Branch`, `Commit`, `CommitInfo`, `sameSha`, `timeAgo`
- `storage.ts` 36: safe localStorage `readText` / `writeText` / `readJson` / `writeJson`
- `prefs.ts` 4: `remember()`, a cookie set for one year
- `keys.ts` 5: `typing(event)` guard
- `tabs.ts` 19: `Tab` type, `modes(pr)`, `HEADER = 92` px (48 strip + 44 mode bar)
- `modal.ts` 15: `<dialog>` showModal attachment plus `html.modal-open`
- `errors.ts` 7: `errorText`
- `chunk.ts` 6 +T8
- `slow.svelte.ts` 20: delayed-busy flag
- `lazy.ts` 60: IntersectionObserver near/far for virtualised rendering
- `list-nav.ts` 30 +T26: arrow/enter list navigation
- `scroll-spy.svelte.ts` 90 +T28: current section under the sticky header
- `find.svelte.ts` 136 +T14: in-app find (`find` state, register sources, search, reveal)
- `fuzzy.ts` 535 +T415: fzf algorithm port (command palette)
- `markdown.ts` 25: markdown-it factory (no HTML, no images, links `target=_blank`), `firstLine`
- `theme.svelte.ts` 159 +T38: Theme store (mode, picks, custom themes)
- `vim.svelte.ts` 9: `vimKeys` toggle (localStorage `vim`)
- `assets/favicon.svg` 1

**src/lib/themes/**
- `themes.ts` 1085 +T34: built-in theme definitions (ThemeDef), token→role map, `themeVars`, `themeCss`, `highlightCss`, `mix`, `COPIED`, `THEMES`
- `nextstep.custom.css` 29, `solaris-cde.custom.css` 29: hand-written extras (scrollbars)

**src/lib/hairline/** (vendored @lucasmarkes/hairline)
- `kernel.js` 717: isometric line-drawing engine
- `sorter.js` 175: "sorter" figure animation used in GuideRunning

**src/lib/diff/**
- `types.ts` 60: `LineKind`, `DiffLine`, `Hunk`, `ChangeMode`, `ChangeSummary`, `FileChanges`, `FileStatus`, `DiffFile`
- `parse.ts` 245 +T133: git diff text → `DiffFile[]`
- `hunks.ts` 67 +T43: `lineStats`, column widths, hunk helpers
- `split.ts` 44 +T37: `Layout`, split-row pairing
- `tree.ts` 82 +T81: file tree with compacted folders
- `whole.ts` 49 +T35: merge a whole file with the diff (expand context)
- `folds.ts` 37: per-file manual open/close (localStorage `file-folds`)
- `path.ts` 18: lockfile/noise collapsed by default
- `diff.remote.ts` 21: `getWholeFile`

**src/lib/guide/**
- `types.ts` 66: `SectionKind`, `GuideNote`, `GuideSection`, `GuideDraft`, `Guide`, `GuideListing`, `GuideEvent`
- `progress.ts` 22: `GuideProgress` fold
- `order.ts` 12: `KINDS` (core, supporting, chore), `orderSections`
- `job.svelte.ts` 99: `guideJob` store for the running generation
- `guides.remote.ts` 95: `getBranch`, `getRange`, `generateGuide`, `followGuide`, `cancelGuide`, `deleteSavedGuide`

**src/lib/explainer/**
- `types.ts` 48: `ExplainerRange`, `ExplainerDraft`, `VisualExplainer`, `ExplainerEvent`, `ExplainerProgress`
- `document.ts` 18 +T23: CSP-wrapped srcdoc (unpkg three@0.169.0)
- `explainers.remote.ts` 58: `getExplainer`, `generateExplainer`, `followExplainer`, `cancelExplainer`
- `SKILL.md` 39: prompt/skill text for the agent
- `template.html` 383: Three.js player template given to the agent

**src/lib/ask/**
- `types.ts` 148: `Side`, `LineSpan`, `Anchor`, `linesOf`, `Step`, `Message`, `Thread`, `Scope`, `branchScope`, `Elsewhere`, `AskEvent`, `Suggestion`, `ShownSuggestion`
- `threads.svelte.ts` 554 +T164: `Threads` class store (all ask/comment UI state)
- `answer.ts` 72 +T8: `startAnswer` / `applyAskEvent` fold
- `ask.remote.ts` 76: `askClaude`, `followAnswer`, `otherThreads`, `stopAnswer`, `removeThread`, `codeTokens`
- `editor.ts` 515 +T287: ProseMirror schema and markdown round trip for fields
- `vim.ts` 568: vim keybindings ProseMirror plugin
- `reveal.ts` 252 +T152: paced streaming reveal of markdown
- `rows.ts` 153: DOM `data-hunk`/`data-index`/`data-side` ↔ span mapping, cursor
- `span.ts` 78 +T52 (test untracked): span membership and lines
- `suggest.ts` 74 +T87: suggestion code-fence parsing
- `mentions.ts` 73: `@` mentions context (files, PR people)
- `groups.ts` 37 +T24: thread grouping (current, outdated)

**src/lib/pr/**
- `types.ts` 172: `PullRequest`, `Replying`, `PrComment`, `MergeMethod`, `MergeState`, `ReviewState`, `Reviewer`, `Checks`, `CheckOutcome`, `Check`, `ReviewThread`, `PR_VIEWS`, `PrView`, `PrSummary`
- `pr.remote.ts` 165: `getPullRequests`, `commentOnReview`, `removeComment`, `updateComment`, `addComment`, `setResolved`, `finishReview`, `changePr`, `updatePrBranch`, `mergePr`
- `comment.ts` 47 +T48: your comment → GitHub shape
- `marks.ts` 60 +T68: review-thread bar marks per line
- `jump.ts` 23: scroll to a thread
- `refresh.ts` 61: `keepFresh` poll and visibility invalidation of `app:page`

**src/lib/map/**
- `types.ts` 62: `NodeStatus`, `MapNode`, `UseKind`, `MapEdge`, `ChangeMap`, `Way`, `NodeRef`
- `layout.ts` 829 +T327: map box/edge layout
- `heat.ts` 116 +T127: attention heuristics
- `state.svelte.ts` 37: per-range `MapState` (pan/zoom, selected, expansions)
- `map.remote.ts` 45: `getChangeMap`, `expandChangeMap`

**src/lib/agents/**
- `types.ts` 232: `Mode`, `MODES`, `Effort`, `EFFORTS`, `checkEffort`, `checkModel`, `nextMode`, `cyclesMode`, `Item`, `Session`, `Task`, `SessionSummary`, `Worktree`, `Sync`, `Operation`, `WorktreeStatus`, `FetchState`, `AgentSettings`, `ModelOption`, `TerminalInfo`, `TerminalEvent`, `Scripts`
- `agents.remote.ts` 401: worktree/session remote API (section 3)
- `terminals.remote.ts` 72: terminal remote API
- `places.ts` 138 +T100: `Place` (prs, worktree, pr), `Tabs`, `ordered`, `linkedPr`, `signal`, `LAST_SESSION_KEY`
- `steps.ts` 58 +T54: fold turn items into step runs and summaries
- `tabs.svelte.ts` 38: worktree tab strip persistence (`worktree-tabs:<main>`)
- `drafts.svelte.ts` 5: unsent text per session (memory only)
- `branch.ts` 13: `slugOf` (branch name from a prompt)

**src/lib/server/** (Node only)
- `git.ts` 585 +T337: all git reads (repoRoot, readDiff incl. untracked, readFileAt, branches, commits, resolve, defaultBranch, mergeBase, branchBase, describeBranch, nearestBranch, formerTips, commitsInRange, ...)
- `changes.ts` 312 +T245: intra-line token LCS spans, reformat detection (`annotateChanges`)
- `highlight.ts` 267 +T49: twinkleplop languages, `highlightFiles` / `highlightFile` / `highlightText` / `tokenRanges` / `fenceLanguage`
- `cpp.ts` 334 +T118: C/C++ twinkleplop grammar
- `cache.ts` 164 +T147: `remember` (versioned by repoVersion), LRU diff cache, PR revalidate/recentRead
- `timing.ts` 26: Server-Timing
- `log.ts` 26: logging
- `requests.ts` 16: `badRequestOnError`
- `discover.ts` 158 +T71: scan for repos (REPO_ROOTS, REPO_SCAN_DEPTH)
- `picker.ts` 86: native folder dialog (osascript, zenity, kdialog)
- `agent.ts` 411 +T459: `runAgent`, one stream over claude CLI and codex CLI (`AgentEvent`)
- `claude.ts` 73: `runClaude` spawn (stream-json), `describeTool`
- `provider.ts` 31 +T39: env defaults, `PROVIDER_COOKIE`, `modelFor`
- `provider-request.ts` 7: provider from the request cookie
- `provider-generation.test.ts` +T130
- `jobs.ts` 112 +T90: background job queue plus `watchJob` async generator
- `generate.ts` 202 +T100: guide generation job (JSON schema output)
- `guides.ts` 154 +T197: guide file storage (`GUIDES_DIR`), list, reconcile, prepare
- `explainers.ts` 280 +T226: explainer job and storage
- `ask.ts` 800 +T599 (also `ask-codex.test.ts` +T256): ask prompt build, run, save; blast-radius questions
- `threads.ts` 305 +T56: thread storage per scope, adopt, elsewhere, anchors, `hunkText`
- `markdown.ts` 9: server markdown with highlighting
- `github-markdown.ts` 276 +T140: sanitize and render GitHub comment markdown (sanitize-html)
- `gh.ts` 867 +T353: gh CLI and GraphQL: read PR, list PRs, comments, reviews, merge, ...
- `lsp.ts` 211 +T27: minimal JSON-RPC LSP client over stdio
- `blast.ts` 1022 +T211: blast radius via LSP (TypeScript, Svelte, clangd) in a head-commit worktree, plus co-change from git log
- `changemap.ts` 759 +T143: `Reader` building the ChangeMap via LSP
- `agents.ts` 1335 +T412: Claude Agent SDK sessions, worktrees, settings, session files, transcripts, approvals, models
- `sync.ts` 276: fetch scheduling, status/ahead/behind, pull (ff-only + autostash), rebase, push, abort
- `watch.ts` 92 +T61: notify/listen bus plus fs `Watchers` on worktrees
- `terminals.ts` 123 +T38: node-pty shells, replay buffer, scripts (`worktree-scripts.json`)
- `testing/fixture.ts` 160: throwaway git repo for tests
- `testing/pr.json` 323: PR GraphQL fixture

**src/lib/components/ (general)**
- `Button.svelte` 82: variants (outline, ghost), sizes, icon-only
- `SegmentedControl.svelte` 129: pill segmented switch
- `PillSelect.svelte` 43: native select as a pill
- `Popover.svelte` 130: anchored popover with a trigger
- `Logo.svelte` 16
- `FileIcon.svelte` 52: file-type mark
- `StatusBadge.svelte` 26: A/M/D/R badge
- `ChangeBar.svelte` 24: five-block GitHub-style change bar
- `StepChip.svelte` 38: guide-step chip
- `ToolText.svelte` 24: tool-call line with an RTL-ellipsised path
- `LazyBlock.svelte` 52
- `ResizeHandle.svelte` 151: draggable/keyboard panel resize, `storedSize(key)`
- `SidebarLayout.svelte` 551: left sidebar (docked, folded rail, overlay), right panel, sticky offsets
- `WorktreeStrip.svelte` 523: title bar: repo button, PR tab, worktree tabs with agent status, ⌘1–9, `window.closeTab`
- `RepoButton.svelte` 43, `RepoList.svelte` 239: repo picker
- `RefPicker.svelte` 414: branch/commit/ref picker popover
- `CommitList.svelte` 237: branch commits with span selection
- `CommitCard.svelte` 28
- `ChangesToolbar.svelte` 90: lines/tokens, layout, width, vim toggle ("View" menu)
- `LayoutToggle.svelte` 37: split or unified (cookie)
- `FindBar.svelte` 131
- `FileList.svelte` 281: tree/list of files with scroll-spy
- `FileDiff.svelte` 1373: one file's diff (split/unified, spans, expand, folds, ask selection, review marks)
- `DiffRows.svelte` 119: minimal rows for excerpts
- `DiffSkeleton.svelte` 73
- `GuideDialog.svelte` 471: pick range and start a guide
- `GuideRunning.svelte` 77: hairline sorter animation plus tool progress
- `GuideView.svelte` 828: guide sections with reviewed-state and j/k
- `SavedGuides.svelte` 136
- `ExplainerView.svelte` 523: explainer generate/progress/iframe player/download
- `ChangeMapView.svelte` 1476: SVG pan/zoom map plus side code panel
- `AgentPicker.svelte` 111: Claude Code / Codex provider pill
- `ThemeToggle.svelte` 124: theme mode and pick popover

**src/lib/components/ask/**
- `AskLayer.svelte` 137: keyboard line picking (a/A/c/q), hosts the composer, lens and peek
- `AskLens.svelte` 344: docked panel or full lens of threads
- `AskComposer.svelte` 229: floating composer (PR comments)
- `AskField.svelte` 136: field wrapper around Editor
- `Editor.svelte` 295: ProseMirror editor (mentions, code tokens, vim)
- `Conversation.svelte` 445: thread view
- `QuestionList.svelte` 220: thread list (+ other diffs' threads)
- `StreamText.svelte` 137: paced markdown stream
- `Trail.svelte` 67: thinking and tool steps fold
- `AskPeek.svelte` 53: hover peek of an answer
- `HunkExcerpt.svelte` 131
- `AddedLines.svelte` 26
- `LinesChip.svelte` 35

**src/lib/components/chat/** (untracked, shared by Ask and Agents)
- `ChatHeader.svelte` 126, `Composer.svelte` 57, `Step.svelte` 89, `Steps.svelte` 65, `TurnMeta.svelte` 36, `UserMessage.svelte` 30, `Working.svelte` 63 (uses RainOrb)

**src/lib/components/agents/**
- `SessionView.svelte` 653: a Claude Code session's transcript, composer, approvals, fork, stop
- `Subagent.svelte` 48
- `AgentPickers.svelte` 68: mode/model/effort pills
- `CommandPalette.svelte` 185: ⌘K session finder (fuzzy)
- `TerminalPanel.svelte` 126
- `XTerm.svelte` 89: xterm with an EventSource to `/agents/terminal`
- `Band.svelte` 18

**src/lib/components/pr/**
- `PrList.svelte` 300, `PrOverview.svelte` 391, `PrSkeleton.svelte` 49, `PrActions.svelte` 122, `MergePanel.svelte` 178, `ReviewNav.svelte` 64, `ReviewCard.svelte` 74, `ReviewComments.svelte` 29, `Comment.svelte` 140, `CommentEditor.svelte` 76, `CommentField.svelte` 199, `CommentMenu.svelte` 121, `ResolveButton.svelte` 50, `StartedThreads.svelte` 98, `UnplacedThreads.svelte` 38, `HunkPeek.svelte` 42, `Avatar.svelte` 16

**src/lib/components/rain-orb/**
- `RainOrb.svelte` 160, `rainOrbEngine.ts` 94, `rainOrbCore.ts` 150, `rainOrb.worker.ts` 28: "working" orb animation drawn on an OffscreenCanvas in a worker

====================================================================
3. PROCESS ARCHITECTURE AND "IPC"
====================================================================
**Processes**
- **Electron main** (`electron/main.ts`): window, menu, PATH and env. Forks a utility process "sloppy-diff server".
- **Utility process** (`electron/server.ts`): HTTP server (SvelteKit handler, or Vite in `--dev`). All Node work happens here: git, gh, CLIs, LSP, pty.
- **Renderer**: SvelteKit SPA loaded from ORIGIN. No preload and no nodeIntegration.
- **Web worker**: `rainOrb.worker.ts` (OffscreenCanvas).
- **Sandboxed iframe**: explainer `srcdoc` with `sandbox="allow-scripts"`.

**Electron-level channels**
- utility → main, `parentPort.postMessage`: `{url: string}` or `{error: string}` (`server.ts` → `main.ts`). The child's `exit` event shows an error box and quits the app.
- main → renderer: `webContents.executeJavaScript('window.closeTab?.()')` on ⌘W. Defined in `WorktreeStrip.svelte` around line 130 (`app.closeTab = ...`).
- Window open handler: URLs outside ORIGIN go to `shell.openExternal`.
- Env passed to the child: `PATH` (from login shell), `GUIDES_DIR` (`userData/guides` when packaged), `ORIGIN`.

**HTTP: page loads**
- `GET /` → `routes/+page.server.ts`
  - URL params: `repo`, `from`, `to`, `branch`, `commits=<a>..<b>`, `commit`, `on`, `pr` (empty = PR list), `changes`, `view` (the client-only tab: files, guide, map, explainer, overview)
  - Cookies read: `changes` (lines | tokens), `layout` (split | unified), `width` (full | max), `prs` (PrView), `ai-provider`
  - Returns: `{repo, mode, inputs, changeMode, layout, width, prView, guides: GuideListing[], main, branch, defaultBase, branches: Branch[], commits: Commit[], diff: Promise<{selection, lane, files: DiffFile[], changes: ChangeSummary, guide: Guide|null, scope: Scope, threads: Thread[], prs: PrSummary[]|null, error, timing}>, fresh: Promise<same|null>}`
  - Depends on `app:page`, which `pr/refresh.ts` invalidates
  - Redirects 307 for a default branch with no base to commit mode
- `GET /agents` → `{repo: mainCheckout, here}`. URL params: `repo`, `session`, `cwd`, `new`.
- `GET /theme` → `{file: DiffFile}` (sample diff).

**HTTP: SSE**
- `GET /agents/terminal?id=` streams `data: TerminalEvent`. It replays the buffer, then sends live output, then `{exit}` closes it.
  - Server: `routes/agents/terminal/+server.ts` → `server/terminals.watchTerminal`
  - Consumer: `components/agents/XTerm.svelte`

**Remote functions** (renderer → server; `q` = query, `c` = command, `live` = streaming query)

`lib/agent.remote.ts` (consumers: AgentPicker, AskLens)
- `getAgentProvider` q() → AgentProvider
- `setAgentProvider` c(provider) → sets the httpOnly `ai-provider` cookie

`lib/repos.remote.ts` (consumer: RepoList)
- `getRepos` q() → Scan
- `rescanRepos` c() → Scan
- `pickRepo` c(near: string) → string | null

`lib/diff/diff.remote.ts` (consumers: FileDiff, ChangeMapView)
- `getWholeFile` q({repo, rev, path}) → `{text: string[], html: string[]}`

`lib/guide/guides.remote.ts`
- `getBranch` q({repo, branch}) → `{status: 'ready', ...BranchInfo}` or `{status: 'no-unpushed-commits', name}`. Consumer: GuideDialog.
- `getRange` q({repo, start, stop}) → `{start, stop, commits, hasGuide, running}`. Consumers: GuideDialog, +page.
- `generateGuide` c({repo, start, stop, pr?}) → `{repo, start, stop}`. Consumer: job.svelte.
- `followGuide` live({repo, start, stop, follow}) → GuideProgress. Consumer: job.svelte.
- `cancelGuide` c(Range). Consumer: job.svelte.
- `deleteSavedGuide` c(Range). Consumer: SavedGuides.

`lib/explainer/explainers.remote.ts` (consumer: ExplainerView)
- `getExplainer` q(ExplainerRange) → `{...resolved, explainer, running}`
- `generateExplainer` c(range + {pr?, focus?})
- `followExplainer` live(range + follow) → ExplainerProgress
- `cancelExplainer` c(range)

`lib/ask/ask.remote.ts`
- `askClaude` c({repo, from, to, pr?, branch?, ...Question}) → `{scope, thread}`. Consumer: threads.svelte.
- `followAnswer` live({repo, scope, thread, follow}) → Answer. Consumer: threads.svelte.
- `otherThreads` q({repo, scope}) → Elsewhere[]. Consumer: QuestionList.
- `stopAnswer` c(ThreadRef). Consumer: threads.svelte.
- `removeThread` c(ThreadRef). Consumer: threads.svelte.
- `codeTokens` q({lang, text}) → [start, end, type][]. Consumer: Editor.svelte.

`lib/map/map.remote.ts` (consumer: ChangeMapView)
- `getChangeMap` q({repo, start, stop}) → ChangeMap (memoised in memory)
- `expandChangeMap` q(range + {way: Way, node: NodeRef}) → ChangeMap

`lib/pr/pr.remote.ts`
- `getPullRequests` q(repo) → PrSummary[] | null. Consumers: WorktreeStrip, +page, agents/+page.
- `commentOnReview` c({repo, number, pr, commit, suggestion: Suggestion, post?}). Consumer: threads.svelte.
- `removeComment` c({repo, number, id, kind: 'issue' | 'thread'}). Consumer: CommentMenu.
- `updateComment` c(+ body). Consumer: Comment.
- `addComment` c({repo, number, pr, body}). Consumer: PrOverview.
- `setResolved` c({repo, number, thread, resolved}). Consumer: ResolveButton.
- `finishReview` c({repo, number, pr, event: VerdictEvent, body}). Consumer: PrOverview.
- `changePr` c({repo, number, pr, change: PrChange}). Consumer: PrActions.
- `updatePrBranch` c({repo, number, pr, head}). Consumers: PrActions, MergePanel.
- `mergePr` c({repo, number, pr, options: MergeOptions}). Consumer: MergePanel.
- Every write calls `forgetPr` in the cache.

`lib/agents/agents.remote.ts`
- `followWorktrees` live({repo, fetch: boolean}) → `{worktrees: WorktreeStatus[], base, fetch: FetchState}`. Driven by watch.ts notify/listen and fs Watchers, 300 ms settle, fetch every 60 s when `fetch` is set. Consumers: WorktreeStrip, +page, agents/+page.
- Worktree commands, each taking `{repo, cwd}`, all on agents/+page:
  - `fetchRepo` c(repo)
  - `pullWorktree`
  - `rebaseWorktree`
  - `pushWorktree`
  - `deleteWorktree` (+ force)
  - `abortWorktree`
- `startSession` c({repo, cwd?, text, mode, model, effort, base?}) → `{id, cwd}`. With `base`, it creates a new worktree and runs the setup script in a terminal. Consumer: agents/+page.
- `checkoutPr` c({repo, number}) → path. Consumer: +page.
- Session commands, each taking `{repo, id}`:
  - `setSessionOpen` (+ open). Consumer: agents/+page.
  - `seeSession`. Consumer: SessionView.
- `followSession` live({repo, id}) and `followSubagent` live({repo, id, toolUseId}). Consumers: SessionView, Subagent.
- SessionView commands:
  - `sendMessage` c({repo, id, text, force?})
  - `forkAndSendMessage` c({repo, id, text}) → fork id
  - `stopTurn`
  - `stopAgent` (+ taskId)
  - `changeMode`, `changeModel`, `changeEffort`
  - `answerApproval` c({repo, id, approval, decision: 'allow' | 'always' | 'deny'})
- `openClaudeCodeSession` c({repo, cwd, claude}) → id. Consumer: agents/+page (palette).
- `getModels` q(repo) → ModelOption[]. Consumer: AgentPickers.
- `getAgentSettings` q() and `setAgentSettings` c(AgentSettings). Consumer: agents/+page.

`lib/agents/terminals.remote.ts`
- `getTerminals` q({repo, cwd}). Consumer: TerminalPanel.
- `newTerminal` c({repo, cwd, run?}). Consumer: TerminalPanel.
- `closeTerminalIn` c({repo, cwd, id}). Consumer: TerminalPanel.
- `typeInTerminal` c({id, data}). Consumer: XTerm.
- `sizeTerminal` c({id, cols, rows}). Consumer: XTerm.
- `getScripts` q(repo) and `setScripts` c({repo, setup, run}). Consumer: agents/+page.

**In-page events**
- `window` event `'sloppy-diff:theme'`: re-apply the theme (app.html listener, fired by `theme.apply()`)
- `storage` event: cross-tab theme sync
- Svelte context: `setMentions` / `getMentions` (`ask/mentions.ts`, set in +page)

====================================================================
4. EXTERNAL INTEGRATIONS
====================================================================
**git** (`execFile` in `server/git.ts`, `sync.ts`, `agents.ts`, `blast.ts`, `threads.ts`)
- Reads:
  - `rev-parse` (`--show-toplevel`, `--short=12 --verify X^{commit}`, `--abbrev-ref HEAD`, `--git-common-dir`, `-q --verify`)
  - `diff` (a/ and b/ prefixes forced; untracked files as diffs from nothing; `--shortstat HEAD`)
  - `ls-files --others --exclude-standard -z`
  - `cat-file blob rev:path`
  - `for-each-ref` (branches and tags)
  - `log` (formats with a unit separator; `log -g` reflog for former tips; `log --reverse --stat=100` for prompts)
  - `rev-list` (`--first-parent`, `--ancestry-path`, `--count`, `--left-right --count base...HEAD`)
  - `merge-base` (including `--is-ancestor`)
  - `symbolic-ref` (origin/HEAD, HEAD)
  - `show -s`
  - `hash-object -t tree /dev/null` (empty tree)
  - `status --porcelain=v2 --branch -z`
- Writes:
  - `fetch --quiet --no-tags --no-auto-gc --prune`
  - `merge --ff-only --autostash @{upstream}`
  - `rebase --autostash --quiet <base>`
  - `push` (with `--force-with-lease` after a rebase)
  - `<op> --abort`
  - `worktree add/list --porcelain/remove`
  - `branch -D`
  - `check-ref-format --branch`
  - `checkout` (blast worktree)
- Git ≥ 2.41 is required.

**gh CLI** (`server/gh.ts`)
- Commands: `gh api graphql --input -` (all PR reads and writes), `gh pr list --json`, `gh pr checkout`, `gh api user`, `gh config get`.

**Claude Code CLI** (`server/claude.ts`, `server/agent.ts`): used for one-shot guides, asks and explainers
- Spawns `CLAUDE_BIN || 'claude'` with `-p`-style args: `--verbose --output-format stream-json --include-partial-messages --add-dir --tools ... --strict-mcp-config --setting-sources ...`, plus optional `--append-system-prompt`, `--thinking-display summarized`, `--model`, `--effort`, `--resume`, `--json-schema`.
- The prompt goes in on stdin.

**Codex CLI** (`server/agent.ts`)
- Spawns `CODEX_BIN || 'codex'` with `--no-daemon exec --json --skip-git-repo-check --ignore-user-config --ignore-rules -c ... --disable ...`, plus `--model` and `--output-schema <file>`.
- Runs read-only, from a `mkdtemp` directory.
- Both CLIs normalise to `AgentEvent`: init, delta (thinking | text), thinking_tokens, content, result.

**Claude Agent SDK** (`server/agents.ts`): powers the Agents tab
- Calls: `query()`, `forkSession`, `getSessionInfo`, `getSessionMessages`, `listSessions`.
- `pathToClaudeCodeExecutable = CLAUDE_BIN`. A custom `spawnClaudeCodeProcess` prefixes the user's wrapper command (settings `wrapper`, `{worktree}` / `{repo}` substituted).
- Session controls: `canUseTool` approvals, `permissionMode`, `resume`, `setPermissionMode`, `setModel`, `interrupt`, `supportedModels`.
- The process idles out after 10 min.
- Reads transcripts at `$CLAUDE_CONFIG_DIR || ~/.claude/projects/<cwd-slug>/<id>.jsonl` and `<id>/subagents`.

**Language servers** (`server/lsp.ts`, `blast.ts`, `changemap.ts`)
- `typescript-language-server --stdio` (bundled, run via `process.execPath`), `svelte-language-server`, `clangd` (`CLANGD_BIN`).
- They run inside a detached worktree at the head commit, stored under GUIDES_DIR.

**Other processes**
- node-pty (`server/terminals.ts`): `$SHELL -l` per terminal.
- Folder picker (`server/picker.ts`): `osascript` "choose folder", `zenity`, `kdialog`.

**Filesystem and persistence (server side)**
- `GUIDES_DIR` (default `./.guides`; packaged: `~/Library/Application Support/sloppy-diff/guides`). Per repo it holds `/<root-slugified>/`:
  - `<start>..<stop>.json`: guides
  - `threads/<scope>.json`: `{version: 1, threads}`
  - `explainers/<start>..<stop>.json`
  - `agent-sessions/<id>.json`
  - `worktree-scripts.json`: `{setup, run}`
  - blast/LSP worktree checkouts
- `~/.sloppy-diff/agent-settings.json`: AgentSettings `{wrapper, sandbox, mode, model, effort, autoPull}`.
- `WORKTREES_DIR || ~/.sloppy-diff/worktrees/<repo-basename>/<branch-slug | pr-N>`.
- Environment variables: `REPO`, `REPO_ROOTS`, `REPO_SCAN_DEPTH`, `GUIDES_DIR`, `AI_PROVIDER`, `CODEX_BIN`, `CODEX_MODEL`, `CODEX_GUIDE_MODEL`, `CODEX_EXPLAINER_MODEL`, `CODEX_ASK_MODEL`, `CLAUDE_BIN`, `CLANGD_BIN`, `GUIDE_MODEL`, `EXPLAINER_MODEL`, `ASK_MODEL`, `WORKTREES_DIR`, `CLAUDE_CONFIG_DIR`, `SHELL`.
- In-memory caches: `cache.ts` (refs keyed by repoVersion, an LRU of diffs, PR revalidation), the `map.remote` map memo, job queues, fetch state, terminals and watch listeners (several kept on `globalThis`).

**Client-side persistence**

Cookies (via `prefs.remember`, max-age one year):
- `changes`, `layout`, `width`, `prs`
- `ai-provider` (httpOnly, set by the server)

localStorage (`lib/storage.ts`):
- Theme:
  - `sloppy-diff:theme` (light | dark, absent = system)
  - `sloppy-diff:theme-light`, `sloppy-diff:theme-dark` (picked theme ids)
  - `sloppy-diff:themes` (CustomTheme[])
  - `sloppy-diff:theme-css:<id>` (tweaks)
  - `sloppy-diff:theme-rules:<id>` (CSS rules)
- Ask:
  - `sloppy-diff:ask-model`, `sloppy-diff:ask-effort`, `sloppy-diff:ask-trail`, `sloppy-diff:compose-intent`
  - `sloppy-diff:ask-seen:<repo>:<scope>`, `sloppy-diff:ask-typed:<repo>:<scope>`
- Guide: `sloppy-diff:reviewed:<guideKey>`, `sloppy-diff:step-files:<guideKey>`
- PR replies: `sloppy-diff:reply:<k>`, `sloppy-diff:reply-failed:<k>`
- Layout:
  - `vim`
  - `file-folds`
  - `file-list-view`
  - `sidebar-docked`, `sidebar-folded`
  - `sidebar-commits-height`
  - ResizeHandle keys, including PANEL_KEY in +page
- Tabs: `worktree-tabs:<main>`, `worktree-tabs-last:<main>`
- Agents: `agents-last-session`, `agents-terminal`

**Network**
- No direct HTTP from the server. GitHub is reached only through `gh`.
- The explainer iframe loads `https://unpkg.com/three@0.169.0/`.
- GitHub images in comments are allowed only from GitHub hosts (`github-markdown.ts`).
- Client prefetch: `fetch(__data.json)` for neighbouring commits.

====================================================================
5. UI COMPOSITION
====================================================================
**Main route `/`** (`+page.svelte`)
- `WorktreeStrip`: 48 px title bar with Logo, RepoButton → Popover(RepoList), PR tab, worktree tabs and ThemeToggle
- Mode bar (44 px):
  - SegmentedControl: Agents, Uncommitted, Branch, Range, PR #n
  - RefPickers for branch, commit, range and PR
  - Commit lane navigation
  - Guide status (GuideRunning spinner) and AgentPicker
- `viewToolbar`:
  - FindBar
  - ChangesToolbar (with LayoutToggle) or the PR overview toolbar
  - ReviewNav
  - ask status
- `viewTabs`: SegmentedControl with Overview (PR), Diff (files), Guide, Map, Visual explainer
- Body, by state:
  - PrList / PrSkeleton (PR list)
  - DiffSkeleton (loading)
  - RepoList (no repo)
  - `ExplainerView`
  - `ChangeMapView` (uses FileDiff and LayoutToggle)
  - `GuideView` (SidebarLayout + FileDiff + StepChip)
  - GuideRunning
  - GuideDialog (CommitList, RefPicker, SavedGuides, GuideRunning)
  - files view: `SidebarLayout` holding `CommitList` + `FileList` in the sidebar and `FileDiff`s in the main area
  - PrOverview (Comment, CommentField, MergePanel, PrActions, StartedThreads)
- Ask panel (right dock, ResizeHandle): ChatHeader + either AskLens, or SessionView for a worktree's agent session. AskLens holds Conversation (Trail, StreamText, chat/*), QuestionList, HunkExcerpt and AddedLines.
- `AskLayer` (global key layer): AskComposer, AskLens (full-screen lens mode), AskPeek
- FileDiff internals: StatusBadge, StepChip, ChangeBar, LazyBlock, ReviewCard (ResolveButton, ReviewComments → Comment, CommentField), UnplacedThreads (HunkPeek)

**`/agents`** (`agents/+page.svelte`)
- WorktreeStrip
- Mode SegmentedControl
- SidebarLayout: worktree list with sessions, plus sync buttons
- Main column: Band + SessionView, or the new-session AskField + AgentPickers + PillSelect (base branch)
  - SessionView holds Steps/Step, TurnMeta, UserMessage, Working (RainOrb), Composer, Subagent and approval cards
- TerminalPanel (XTerm), CommandPalette, settings `<dialog>`

**`/theme`**: theme editor with a sample FileDiff.

**Styling**
- Tailwind v4 utilities inline in every `.svelte` file. There is no `tailwind.config`; `@theme` lives in `src/routes/layout.css`.
- CSS variables:
  - Colours: canvas, surface, subtle, line, fg, muted, faint, sidebar, control, accent, add, del, mod, move, ink*
  - Diff tints: `*-bg`, `*-gutter`, `*-quiet`, `*-number`
  - Shadows: float, raised, pressed, sunken, strip, card
  - Shape: `--radius` (0.625rem) and the radius scale
  - Fonts: `--sans-stack` (system UI) and `--mono-stack` (ui-monospace, SF Mono, JetBrains Mono, Menlo); no bundled fonts
- Themes:
  - Built-ins are data in `src/lib/themes/themes.ts`, generated into `virtual:themes.css` by `vite.config.ts`, and selected by a class on `<html>` plus `.dark`.
  - Ids: light, dark, catppuccin-latte, catppuccin-mocha, rose-pine-dawn, solarized-light, gruvbox-dark, kanagawa-dragon, nord, tokyo-night, vesper, high-contrast-dark, high-contrast-light, neobrutalism, nextstep, solaris-cde.
  - Extras live in `*.custom.css`.
  - Syntax colours come from `@twinkleplop/theme-github` plus the `highlightCss()` token-role map.
- Some components carry scoped `<style>` blocks.
- `html.desktop`: traffic-light padding. `html.modal-open`: scroll lock.

====================================================================
6. STATE MANAGEMENT (Svelte 5 runes)
====================================================================
- **`Threads` class** (`lib/ask/threads.svelte.ts`)
  - Instantiated once in `routes/+page.svelte` with a config getter: `{repo, from, to, scope, threads, files, pr, branch, prId, pending, avatar}`.
  - Passed as a prop to FileDiff, GuideView, AskLayer, AskLens, Conversation, QuestionList, Trail, AskPeek, AddedLines and AskComposer.
  - Fields: `list`, `live` (Record id→Live), `draft`, `drafts`, `composing`, `cursor`, `replies`, `attached`, `lost`, `panel`, `model`, `effort`, `tuned`, `into`, `open`, `newChat`, `expanded`, `opening`, `peek`, `seen`, `trailOpen`, `intent` (ask | comment), `running`.
  - Methods: `in`, `where`, `review`, `comment`, `replying`, `get`, `status`, `markSeen`, `setIntent`, `toggleTrail`, `select`, `adding`, `selectWhole`, `reopen`, `putAway`, `openLens`, `show`, `back`, `close`, `retry`, `resume`, `cancel`, `remove`, `pickNew`, plus `ask` and send.
- **`theme`** (`lib/theme.svelte.ts`)
  - Fields: `mode`, `picked{light,dark}`, `custom`, `all`, `isDark`, `shown`, `sides`.
  - Methods: `setMode`, `pick`, `create`, `rename`, `remove`.
  - Used by ThemeToggle and the theme page.
- **`guideJob`** (`lib/guide/job.svelte.ts`)
  - Fields: `repo`, `start`, `stop`, `commits`, `progress`, `running`, `done`, `failure`.
  - Methods: `cancel`, `covers`, and `openIfStill()`.
  - Used by GuideDialog, GuideRunning and +page.
- **`find`** (`lib/find.svelte.ts`): `{open, query, sources}` plus a source registry. Used by FindBar, FileDiff and ask/rows.
- **`MapState`** (`lib/map/state.svelte.ts`), per range: `more`, `failure`, `view{x,y,k}`, `origin`, `selected`. Used by ChangeMapView.
- **`vimKeys`** (`lib/vim.svelte.ts`): `{on}`. Used by ChangesToolbar and Editor.
- **`drafts`** (`lib/agents/drafts.svelte.ts`): Record sessionId→text. Used by SessionView and agents/+page.
- **Tab state** (`lib/agents/tabs.svelte.ts`): `readTabs`, `saveTabs`, `checkedOut`, `inTabOrder` (version rune). Used by WorktreeStrip, +page and agents/+page.
- **`scrollSpy()`** (`lib/scroll-spy.svelte.ts`): `.current`. Used by GuideView, FileList and +page.
- **`slow()`**: used by +page.
- **Server-driven state:** page `data` (load) plus remote query objects (`.current`, `.error`, `.refresh()`, `.set()`). Live queries are consumed reactively, e.g. `followWorktrees(...).current`.
- **Local component state:** everything else, including SidebarLayout docked/folded/open, FileList view, GuideView reviewed sets and CommentField drafts. These persist to localStorage as listed in section 4.

====================================================================
7. KEYS, MENUS, WINDOW, LAUNCH
====================================================================
**Window**
- 1440×900, title `sloppy-diff`, `titleBarStyle: 'hiddenInset'`, `trafficLightPosition {x:16, y:17}`.
- The page header acts as the title bar (48 px strip).
- Single-instance lock; a second launch focuses the existing window.
- The Dock icon reopens the window. Closing all windows does not quit on macOS. Quitting kills the server.
- Dev mode sets the Dock icon to `electron/icon.png`. Fixed PORT 47613, because localStorage is per origin.

**Menu**
- appMenu
- File: "Close Tab" ⌘W → `window.closeTab()` (closes a worktree or PR tab); Close Window ⌘⇧W
- editMenu, viewMenu, windowMenu

**Launch**
- `electron .` or `electron . --dev` (Vite dev server with HMR).
- Web mode: `pnpm dev` / `preview`.
- No other CLI args. The repo comes from `?repo=`, then the `REPO` env, then the working directory.

**Shortcuts**
- `[` / `]`: older/newer commit in commit mode (+page)
- ⌘1–⌘8: go to that tab; ⌘9: last tab (WorktreeStrip)
- `s`: toggle the folded sidebar rail; Esc closes it (SidebarLayout)
- `j` / `k`: next/previous guide section; Esc closes a description (GuideView)
- `a`: ask about the selection, or start the keyboard line cursor (AskLayer)
- `A`: same as `a`, but into a new chat
- `c`: comment (PR only)
- With the line cursor active:
  - ↑↓ move (⇧ extends the selection)
  - ←→ switch side
  - ↵ select (⇧↵ = new chat)
  - Esc cancels
- `q`: toggle the agent panel. Esc steps back: composer, then draft, then panel.
- In fields: ⌘↵ sends, ↵ inserts a newline (Editor and composer). Mention popup: ↑↓, ↵ or ⇥ picks, Esc closes.
- Lens / panel (AskLens):
  - `j` / `k` (expanded lens): step through questions
  - `r`: focus the reply field
  - `t`: toggle the trail
  - `e`: toggle expanded lens or docked panel
  - `\`: flip the question list
  - ⌘.: stop the answer
  - Esc: blur the field, then close
- Find: ⌘F opens, ⌘G goes to the next match, ↵ next, Esc close (FindBar)
- FileDiff offer popup: `a` / `A` / `c` / Esc
- Agents page: ⌘K command palette, ⌘N new session in cwd, ⌘J toggle terminal
- SessionView: ⌘. stops the turn; ⇧⇥ in the composer cycles the permission mode
- CommandPalette: ↑↓ or Ctrl-N / Ctrl-P, ↵
- CommentEditor: ⌘↵ save, Esc cancel
- ResizeHandle: Home, End, ↵/Esc reset (plus arrow keys)
- CommitList / FileList / RefPicker: Esc clears the filter
- ChangeMapView: wheel pans; ⌘/Ctrl+wheel or pinch zooms; drag pans
- Vim mode in all rich text fields (`ask/vim.ts`), toggled in ChangesToolbar's View menu
- Shortcut guard: `keys.ts typing()` ignores keys typed in input, textarea, contenteditable, dialog and `[data-ask-dock]`

====================================================================
8. BEHAVIOUR-ENCODING DEPENDENCIES
====================================================================
- **@twinkleplop/*** (core plus bash, css, go, html, javascript, json, markdown, python, rust, sql, svelte, toml, tsx, typescript, yaml, and theme-github): tokenizer and syntax highlighting.
  - Server side: `highlight.ts` and `cpp.ts`, which adds a custom C/C++ grammar.
  - Also used for intra-line token diffs (`changes.ts` tokenises lines) and the `codeTokens` editor highlighting.
- **No diff library.** `git diff` output is parsed by hand (`diff/parse.ts`), and token LCS is custom (`changes.ts`).
- **markdown-it**: model output, guides and threads (`lib/markdown.ts`, `server/markdown.ts`), plus the editor's markdown import.
- **sanitize-html**: GitHub comment HTML (`github-markdown.ts`).
- **prosemirror-*** (model, state, view, markdown, commands, history, inputrules, keymap, schema-list): the rich markdown fields (`ask/editor.ts`, `ask/vim.ts`, `Editor.svelte`).
- **@anthropic-ai/claude-agent-sdk**: Agents sessions (`server/agents.ts`).
- **node-pty** plus **@xterm/xterm** and **@xterm/addon-fit**: terminals.
- **typescript, typescript-language-server, svelte-language-server, typescript-svelte-plugin**: LSP for blast radius and the change map. clangd comes from the system.
- **Three.js** (CDN, inside the explainer iframe only).
- **Vendored hairline** (`lib/hairline`): guide-running animation.
- **fzf algorithm port** (`lib/fuzzy.ts`): session palette search.
- **Tailwind v4**: styling.

====================================================================
9. PROPOSED SPEC DOMAINS (8; each file has exactly one primary domain)
====================================================================
**D1. App shell, platform, routing and page orchestration**
- Owns:
  - Root config: `package.json`, `vite.config.ts` (except the `themes()` plugin logic, which belongs to D2), tsconfig, prettier, .npmrc, pnpm-workspace, .gitignore, .prettierignore, `.vscode/*`, README, `static/robots.txt`
  - `electron/main.ts`, `electron/server.ts`
  - `src/app.html` (except the theme pre-paint script, a D2 behaviour), `hooks.server.ts`
  - Routes: `+layout.svelte`, `+layout.ts`, `+page.server.ts`, `+page.svelte`, `no-diff.ts`, `page.server.test.ts`
  - Lib utilities: `tabs.ts`, `keys.ts`, `modal.ts`, `storage.ts`, `prefs.ts`, `errors.ts`, `slow.svelte.ts`, `lazy.ts`, `list-nav.ts` (+test), `scroll-spy.svelte.ts` (+test), `chunk.ts` (+test), `refs.ts`, `repos.ts`, `repos.remote.ts`, `agents/places.ts` (+test), `agents/tabs.svelte.ts`
  - Server: `cache.ts` (+test), `timing.ts`, `log.ts`, `requests.ts`, `discover.ts` (+test), `picker.ts`
  - Components: `WorktreeStrip`, `RepoButton`, `RepoList`, `RefPicker`, `CommitList`, `CommitCard`, `SidebarLayout`, `ResizeHandle`, `LazyBlock`
- Interfaces:
  - Page load data shape and URL params; cookies (changes, layout, width, prs)
  - `window.closeTab`, `HEADER`
  - The localStorage helpers and keys listed above
  - Consumes `followWorktrees`, `getPullRequests` and `checkoutPr` (D8, D7) and every view component (D3–D8)

**D2. Visual system: themes, tokens, primitives, animation**
- Owns:
  - `routes/layout.css`, `lib/themes/themes.ts` (+test), `nextstep.custom.css`, `solaris-cde.custom.css`
  - `theme.svelte.ts` (+test), `routes/theme/+page.svelte`, `+page.server.ts`, `page.server.test.ts`
  - Components: `Button`, `SegmentedControl`, `PillSelect`, `Popover`, `Logo`, `ThemeToggle`, `FileIcon`, `StatusBadge`, `ChangeBar`, `StepChip`, `ToolText`
  - `rain-orb/*` (4 files), `hairline/kernel.js`, `hairline/sorter.js`
  - Icons: `assets/favicon.svg`, `electron/icon.*`
  - The theme part of `app.html` and the `themes()` vite plugin
- Interfaces:
  - CSS variable contract (token names)
  - Twinkleplop token→role map (used by D3 highlighting)
  - Theme localStorage keys, the `sloppy-diff:theme` event, `html.dark` / `html.desktop` / `html.modal-open` classes
  - The theme page consumes `FileDiff` (D3) plus `parseDiff`, `annotateChanges` and `highlightFile` (D3)

**D3. Git and diff engine plus diff viewer**

This domain is the largest. Split it into D3a (engine: server and pure modules) and D3b (viewer components) if 9 agents are wanted.
- Owns:
  - Server: `git.ts` (+test), `changes.ts` (+test), `highlight.ts` (+test), `cpp.ts` (+test), `testing/fixture.ts`
  - `lib/diff/*`: types, parse, hunks, split, tree, whole, folds, path, `diff.remote.ts` (+tests)
  - `find.svelte.ts` (+test)
  - Components: `FileDiff`, `DiffRows`, `DiffSkeleton`, `FileList`, `FindBar`, `ChangesToolbar`, `LayoutToggle`
- Interfaces:
  - Types: DiffFile, Hunk, DiffLine, ChangeMode, ChangeSummary, Layout, BranchInfo, BranchBase
  - `getWholeFile`
  - DOM attributes `data-hunk` / `data-index` / `data-side` (read by D5's `ask/rows.ts`)
  - FileDiff props from D5 (`Threads`), D7 (review threads and marks) and D4 (guide sections and StepChip)
  - `vimKeys` toggle
  - Git functions used by D4–D8

**D4. AI CLI runner, Guides and Visual explainers**
- Owns:
  - `lib/agent.ts`, `lib/agent.remote.ts`
  - Server: `agent.ts` (+test), `claude.ts`, `provider.ts` (+test), `provider-request.ts`, `provider-generation.test.ts`, `jobs.ts` (+test), `generate.ts` (+test), `guides.ts` (+test), `explainers.ts` (+test)
  - `lib/guide/*`: types, progress, order, `job.svelte.ts`, `guides.remote.ts`
  - `lib/explainer/*`: types, document (+test), `explainers.remote.ts`, `SKILL.md`, `template.html`
  - Components: `GuideDialog`, `GuideRunning`, `GuideView`, `SavedGuides`, `ExplainerView`, `AgentPicker`
- Interfaces:
  - `AgentEvent` / `runAgent` (used by D5's `ask.ts`)
  - `Job` / `watchJob` (used by D5)
  - `ai-provider` cookie
  - GUIDES_DIR layout (`repoDir`, used by D5–D8)
  - Guide / GuideSection / GuideListing (+page)
  - Environment variables for models

**D5. Ask AI: threads, lens, composer, rich editor, chat UI**
- Owns:
  - Server: `ask.ts` (+ `ask.test`, `ask-codex.test`), `threads.ts` (+test), `markdown.ts`
  - `lib/markdown.ts`
  - `lib/ask/*`: types, `threads.svelte.ts`, answer, `ask.remote.ts`, editor, vim, reveal, rows, span, suggest, mentions, groups, all tests
  - Components: `components/ask/*` (13 files), `components/chat/*` (7 files, shared with D8)
- Interfaces:
  - Types: Thread, Message, Step, Anchor, LineSpan, Scope, AskEvent, Suggestion, Question/Source
  - `askClaude`, `followAnswer` and the other ask remote functions
  - Calls `blastRadius` (D6) and `runAgent` / `jobs` (D4)
  - `commentOnReview` (D7)
  - The Editor is reused by D7 (CommentEditor, CommentField) and D8 (AskField)
  - `components/chat/*` is used by D8's SessionView
  - Thread storage files

**D6. Static analysis via language servers: Blast radius and Change Map**
- Owns:
  - Server: `lsp.ts` (+test), `blast.ts` (+test), `changemap.ts` (+test)
  - `lib/map/*`: types, layout (+test), heat (+test), `state.svelte.ts`, `map.remote.ts`
  - Components: `ChangeMapView.svelte`
- Interfaces:
  - `blastRadius(…, Reporter)` (used by D5)
  - `ChangeMap` / `MapNode` / `MapEdge` / `Way` / `NodeRef`
  - `getChangeMap`, `expandChangeMap`
  - The LSP worktree under GUIDES_DIR, `CLANGD_BIN`, bundled TS/Svelte servers
  - Consumes FileDiff and `getWholeFile` (D3)

**D7. GitHub PR review**
- Owns:
  - Server: `gh.ts` (+test), `github-markdown.ts` (+test), `testing/pr.json`
  - `lib/pr/*`: types, `pr.remote.ts`, comment (+test), marks (+test), jump, refresh
  - Components: `components/pr/*` (17 files)
- Interfaces:
  - Types: PullRequest, PrSummary, ReviewThread, PrComment, Checks, MergeOptions, VerdictEvent, PrChange
  - The pr remote functions
  - `keepFresh` / `invalidate('app:page')` (D1)
  - PR selection in `+page.server.ts` (`readPullRequest`, `revalidatePr`)
  - `checkoutPr` (D8)

**D8. Agents: Claude Agent SDK sessions, worktrees, sync, terminals**
- Owns:
  - Server: `agents.ts` (+test), `sync.ts`, `watch.ts` (+test), `terminals.ts` (+test)
  - `lib/agents/`: types, `agents.remote.ts`, `terminals.remote.ts`, steps (+test), `drafts.svelte.ts`, `branch.ts`
  - `lib/fuzzy.ts` (+test)
  - Routes: `agents/+page.server.ts`, `agents/+page.svelte`, `agents/terminal/+server.ts`
  - Components: `components/agents/*` (7 files)
- Interfaces:
  - `followWorktrees` (consumed by D1's WorktreeStrip and +page)
  - `mainCheckout` / `checkWorktree` (used by D1 and D7 server code)
  - Types: WorktreeStatus, Session, SessionSummary, Item, Mode, Effort, AgentSettings, TerminalEvent, Scripts
  - `~/.sloppy-diff` settings and worktrees; the Claude transcripts directory
  - SSE terminal channel
  - Uses `chat/*` and AskField (D5), and `places.ts` / `tabs.svelte.ts` (D1)

====================================================================
10. SHARED TYPES / CONTRACTS
====================================================================
**Diff model**
- `src/lib/diff/types.ts`: `DiffFile`, `Hunk`, `DiffLine`, `LineKind`, `FileStatus`, `FileChanges`, `ChangeMode`, `ChangeSummary`
- `src/lib/diff/split.ts`: `Layout`
- `src/lib/diff/hunks.ts`: hunk ids and `lineStats`

**Refs and repos**
- `src/lib/refs.ts`: `Branch`, `Commit`, `CommitInfo`, `sameSha`, `timeAgo`
- `src/lib/repos.ts`: `FoundRepo`, `Scan`
- `src/lib/server/git.ts`: `BranchInfo`, `BranchBase` (in page data)

**Ask / threads**
- `src/lib/ask/types.ts`: `LineSpan`, `Side`, `Anchor`, `Thread`, `Message`, `Step`, `Scope` + `branchScope`, `Elsewhere`, `AskEvent`, `Suggestion`, `ShownSuggestion`
- `src/lib/ask/span.ts`: span helpers used by D3, D6 and D7
- `src/lib/server/ask.ts`: `Question`, `Source`

**Guides and explainers**
- `src/lib/guide/types.ts`: `Guide`, `GuideSection`, `SectionKind`, `GuideNote`, `GuideDraft`, `GuideListing`, `GuideEvent`
- `src/lib/explainer/types.ts`: `ExplainerRange`, `VisualExplainer`, `ExplainerEvent`, `ExplainerProgress`

**PR**
- `src/lib/pr/types.ts`: `PullRequest`, `PrSummary`, `PrView` / `PR_VIEWS`, `ReviewThread`, `PrComment`, `Replying`, `Checks`, `Check`, `MergeMethod`, `MergeState`, `ReviewState`, `Reviewer`
- `src/lib/server/gh.ts`: `MergeOptions`, `VerdictEvent`, `PrChange`

**Change map**
- `src/lib/map/types.ts`: `ChangeMap`, `MapNode`, `MapEdge`, `NodeStatus`, `UseKind`, `Way`, `NodeRef`

**Agents**
- `src/lib/agents/types.ts`: `Mode` / `MODES`, `Effort` / `EFFORTS`, `Item`, `Session`, `Task`, `SessionSummary`, `Worktree`, `Sync`, `Operation`, `WorktreeStatus`, `FetchState`, `AgentSettings`, `ModelOption`, `TerminalInfo`, `TerminalEvent`, `Scripts`
- `src/lib/agents/places.ts`: `Place`, `Tabs`

**Providers and jobs**
- `src/lib/agent.ts`: `AgentProvider`
- `src/lib/server/agent.ts`: `AgentEvent`, `AgentRun`
- `src/lib/server/jobs.ts`: `Job<E>`, `watchJob`

**Page data**
- `src/routes/+page.server.ts` (`Selection`, `Lane`, `BranchSelection`, `Mode` = 'pr' | 'branch' | 'commit' | 'range' | 'worktree'; not exported) plus `src/routes/no-diff.ts`
- `src/lib/tabs.ts`: `Tab`

**Theme**
- `src/lib/themes/themes.ts`: `ThemeDef` and the token→role map
- `src/lib/theme.svelte.ts`: `CustomTheme`, `Mode` (system | light | dark)

**Persistence contracts**
- On-disk layout under GUIDES_DIR and `~/.sloppy-diff` (section 4)
- localStorage and cookie keys (section 4)
