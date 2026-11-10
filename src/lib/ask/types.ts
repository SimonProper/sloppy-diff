import type { AgentProvider } from '$lib/agent';
import type { Effort } from '$lib/agents/types';
import type { SavedRefs } from './refs';

/** Which side of a split diff a selection was made on. */
export type Side = 'old' | 'new';

/** A span of lines in one hunk, the lines a question is about. */
export interface LineSpan {
	hunk: string;
	/** first and last selected line, as indexes into the hunk's lines */
	start: number;
	end: number;
	/** split layout: only this side's lines of the span. Unified selects every line in it */
	side?: Side;
}

/**
 * Where a thread sits in the diff: lines of a hunk, a whole file without them, or the
 * whole change without a path either. Hunk ids hash the content, so lines stay put until
 * the code changes.
 */
export interface Anchor extends Partial<LineSpan> {
	/** the file, empty for the whole change */
	path: string;
	/** "line 12", "lines 12–15", on the new side where the lines have numbers there, or "whole file" */
	label: string;
	/** the selected lines as they read when asked, for a thread whose code has changed since */
	code: string;
}

/** A thread's lines, when it's about lines and not a whole file or the whole change. */
export const linesOf = (anchor: Anchor): LineSpan | null =>
	anchor.hunk === undefined ? null : (anchor as LineSpan);

/** Something the agent did on the way to an answer. */
export type Step =
	| { type: 'thinking'; text: string }
	/** `detail`: what a step found, for the reader to unfold, e.g. the language server's answers */
	| { type: 'tool'; text: string; detail?: string }
	/** what the agent said before carrying on, e.g. before looking at a file */
	| { type: 'text'; text: string };

export interface Message {
	role: 'user' | 'assistant';
	/** the question, or the answer in markdown */
	text: string;
	/** user: lines added to the conversation from the diff, asked about with this question */
	context?: Anchor[];
	/** user: images pasted with it, by their names among the repo's chat images */
	images?: string[];
	createdAt: string;
	/** rendered answer, filled in when the thread is loaded */
	html?: string;
	/** assistant: the lines its `path:line` refs point at, as the diff had them then */
	refs?: SavedRefs;
	/** assistant: the comments it suggests, filled in with html, their blocks left out of it */
	suggestions?: ShownSuggestion[];
	/** assistant: thinking and tool calls, in order */
	steps?: Step[];
	thinkingTokens?: number;
	/** assistant: how long the agent thought, the tool calls and the answer not counted */
	thinkingMs?: number;
	/** assistant: what this answer cost, in USD */
	cost?: number;
	durationMs?: number;
	model?: string;
	/** the CLI that wrote this answer */
	provider?: AgentProvider;
	/** assistant: the answer failed or was cancelled */
	error?: string;
}

export interface Thread {
	id: string;
	anchor: Anchor;
	messages: Message[];
	createdAt: string;
	/** pinned when created; older saved threads without it belong to Claude */
	provider?: AgentProvider;
	/** the provider's session, resumed for follow-ups */
	sessionId?: string;
	/** what the session has cost so far, claude reports a running total */
	sessionCost?: number;
	/** how many tokens of context the session holds, as of its last answer */
	sessionTokens?: number;
	/** set when loaded: the lines it's about aren't in the diff anymore */
	outdated?: boolean;
	/** asks for the blast radius of its lines, found by the language's compiler first */
	blast?: true;
	/** picked in the chat, as a session's are: what Claude answers with, its default without */
	model?: string;
	effort?: Effort;
}

/**
 * Which diff a thread belongs to: a pull request or a whole branch, whatever their commits
 * are now, a commit range, or the uncommitted changes.
 */
export type Scope = 'worktree' | `pr-${number}` | `branch-${string}` | `${string}..${string}`;

/** A branch's scope, its name made safe for a file name. */
export const branchScope = (name: string): Scope => `branch-${encodeURIComponent(name)}`;

/** Threads saved about another diff of the repo, and the page params that open it. */
export interface Elsewhere {
	scope: Scope;
	kind: 'pr' | 'branch' | 'commit' | 'range' | 'worktree';
	/** the branch, the commit's subject, the pull request's number */
	label: string;
	params: Record<string, string>;
	/** newest first */
	threads: {
		id: string;
		question: string;
		/** its lines and file, see Anchor */
		anchor: Pick<Anchor, 'path' | 'label'>;
		/** its last message */
		at: string;
	}[];
}

/** What happens while the agent answers, folded into an Answer for the page. */
export type AskEvent =
	| { type: 'status'; text: string }
	| { type: 'thinking'; text: string }
	| { type: 'tool'; text: string; detail?: string }
	| { type: 'text'; text: string }
	| { type: 'thinking_tokens'; tokens: number }
	| { type: 'done'; thread: Thread }
	| { type: 'error'; message: string };

/**
 * A comment the agent suggests, written as a fenced block in its answer:
 *
 * ````
 * ```review path=src/a.ts line=12-14 side=new
 * the comment, markdown
 * ```
 * ```reply thread=PRRT_kwDO…
 * the reply, markdown
 * ```
 * ````
 *
 * `line` is one line or a range, numbered on `side` (`new` when left out). A `review`
 * without `line` is about the whole file. A `reply` answers a GitHub review thread by its id.
 */
export type Suggestion =
	| { kind: 'review'; path: string; side: Side; line?: number; startLine?: number; body: string }
	| { kind: 'reply'; thread: string; body: string };

/** A suggestion as the page shows it: rendered, and placed in the diff when it's about lines. */
export type ShownSuggestion = Suggestion & { html: string; span?: LineSpan };
