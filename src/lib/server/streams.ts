import { error } from '@sveltejs/kit';
import { applyGuideEvent, startProgress } from '$lib/guide/progress';
import { applyChatEvent, startAnswer } from '$lib/chats/answer';
import { applyExplainerEvent, startExplainerProgress } from '$lib/explainer/types';
import type { TerminalEvent, WorktreeStatus } from '$lib/agents/types';
import {
	busyIn,
	checkSessionId,
	listSessions,
	listWorktrees,
	loadSettings,
	mainCheckout,
	watchSession,
	watchSubagent
} from './agents';
import { getChatJob } from './chats';
import { getExplainerJob } from './explainers';
import { getJob } from './generate';
import { watchJob } from './jobs';
import { createHub } from './live';
import { badRequestOnError } from './requests';
import { baseRef, fetchIfDue, fetchState, pull, syncOf } from './sync';
import { watchTerminal } from './terminals';
import { checkScope } from './threads';
import { listen, Watchers } from './watch';

type Range = { repo: string; start: string; stop: string };

/** The repo's worktrees, where each stands and the agent sessions in each, and its last fetch. */
async function snapshot(main: string) {
	const trees = await listWorktrees(main);
	const [sessions, base] = await Promise.all([
		listSessions(
			main,
			trees.map((t) => t.path)
		),
		baseRef(main)
	]);
	const stats = await Promise.all(trees.map((t) => syncOf(t.path, t.main ? null : base)));
	const worktrees: WorktreeStatus[] = trees.map((tree, i) => ({
		...tree,
		...stats[i],
		sessions: sessions.filter((s) => s.cwd === tree.path)
	}));
	return { worktrees, base, fetch: fetchState(main) };
}

/** what's left after a burst of changes before it's read again, a rebase rewriting many files */
const SETTLE_MS = 300;
/** how often the remote is fetched while someone looks: nothing tells of it moving on */
const FETCH_EVERY_MS = 60_000;

/**
 * The repo's worktrees and sessions, wherever in the repo `repo` is: now, then again each time
 * something about them changes, rather than asked for every few seconds. Watched while followed:
 * the sessions, fetches, each worktree's git and its files, see Watchers. With `fetch`, the remote
 * is fetched every minute meanwhile, for the Agents page: the diff only follows along.
 */
async function* worktrees(
	{ repo, fetch: fetches }: { repo: string; fetch: boolean },
	signal: AbortSignal
) {
	const main = await badRequestOnError(() => mainCheckout(repo));
	const watchers = new Watchers(main);
	let dirty = false;
	let wake: (() => void) | undefined;
	const stopListening = listen(main, () => {
		dirty = true;
		wake?.();
	});
	signal.addEventListener('abort', () => wake?.());
	let now = await snapshot(main);
	const fetchSoon = () => fetchIfDue(main, () => autoPull(now.worktrees, now.base));
	const fetching = fetches ? setInterval(fetchSoon, FETCH_EVERY_MS) : undefined;
	try {
		if (fetches) fetchSoon();
		for (;;) {
			await watchers.follow(now.worktrees.map((t) => t.path));
			yield now;
			if (!dirty) await new Promise<void>((resolve) => (wake = resolve));
			if (signal.aborted) return;
			await new Promise((resolve) => setTimeout(resolve, SETTLE_MS));
			dirty = false;
			now = await snapshot(main);
		}
	} finally {
		clearInterval(fetching);
		stopListening();
		watchers.close();
	}
}

/**
 * After a fetch, with the setting on: the main checkout pulled when it's on the default branch,
 * clean, with nothing of its own and nobody working in it, t3code's rule.
 */
async function autoPull(trees: WorktreeStatus[], base: string | null) {
	if (!(await loadSettings()).autoPull) return;
	const tree = trees.find((t) => t.main);
	if (!tree || !base || tree.branch !== base.replace(/^[^/]+\//, '')) return;
	const sync = await syncOf(tree.path, null);
	if (!sync.behind || sync.ahead || sync.dirty || sync.conflicts || busyIn(tree.path)) return;
	await pull(tree.path).catch(() => {});
}

/** The session as it is, then as it changes. */
async function* session({ repo, id }: { repo: string; id: string }, signal: AbortSignal) {
	const main = await badRequestOnError(() => mainCheckout(repo));
	yield* watchSession(main, checkSessionId(id), signal);
}

/** A subagent's conversation, by the Agent call that started it, as it goes. */
async function* subagent(
	{ repo, id, toolUseId }: { repo: string; id: string; toolUseId: string },
	signal: AbortSignal
) {
	const main = await badRequestOnError(() => mainCheckout(repo));
	yield* watchSubagent(main, checkSessionId(id), String(toolUseId), signal);
}

/** How the generation for start..stop (resolved shas) is going, until it's done. */
async function* guide({ repo, start, stop }: Range, signal: AbortSignal) {
	const job = getJob(repo, start, stop);
	if (!job) error(404, 'No guide is being generated for this range');
	yield* watchJob(job, applyGuideEvent, startProgress(), signal);
}

/** The answer being written in a thread, from the start, until it's in. */
async function* answer(
	{ repo, scope, thread }: { repo: string; scope: string; thread: string },
	signal: AbortSignal
) {
	const job = await badRequestOnError(() => getChatJob(repo, checkScope(scope), thread));
	if (!job) error(404, 'The agent is not answering in this thread');
	yield* watchJob(job, applyChatEvent, startAnswer(), signal);
}

/** The visual explainer being generated for a canonical range, until it's done. */
async function* explainer({ repo, start, stop }: Range, signal: AbortSignal) {
	const job = getExplainerJob(repo, start, stop);
	if (!job) error(404, 'No visual explainer is being generated for this range');
	yield* watchJob(job, applyExplainerEvent, startExplainerProgress(), signal);
}

/**
 * A terminal's output, what it printed so far first, until it exits. Every chunk, in order, not
 * only the latest.
 */
async function* terminal({ id }: { id: string }, signal: AbortSignal) {
	const queue: TerminalEvent[] = [];
	let wake: (() => void) | undefined;
	let stop: () => void;
	try {
		stop = watchTerminal(String(id), (event) => (queue.push(event), wake?.()));
	} catch (e) {
		error(404, (e as Error).message);
	}
	signal.addEventListener('abort', () => wake?.());
	try {
		for (;;) {
			while (queue.length) {
				const event = queue.shift()!;
				yield event;
				if ('exit' in event) return;
			}
			if (signal.aborted) return;
			await new Promise<void>((resolve) => (wake = resolve));
		}
	} finally {
		stop();
	}
}

export const streams = { worktrees, session, subagent, guide, answer, explainer, terminal };
export type Streams = typeof streams;

// the pages' connections kept when the dev server loads this again, their streams let go by
// the hub that has them
const kept = globalThis as { __liveConnections?: Parameters<typeof createHub>[1] };
export const hub = createHub(streams, (kept.__liveConnections ??= new Map()));
