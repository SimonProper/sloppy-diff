import { command, getRequestEvent, query } from '$app/server';
import { error } from '@sveltejs/kit';
import {
	ask,
	cancelAsk,
	getAskJob,
	readAskImage,
	saveAskImage,
	sourceFor,
	type Question
} from '$lib/server/ask';
import { watchJob } from '$lib/server/jobs';
import { requestProvider } from '$lib/server/provider-request';
import { badRequestOnError } from '$lib/server/requests';
import { repoRoot } from '$lib/server/git';
import { fenceLanguage, tokenRanges } from '$lib/server/highlight';
import { checkScope, checkThreadId, deleteThread, threadsElsewhere } from '$lib/server/threads';
import { applyAskEvent, startAnswer } from './answer';

type ThreadRef = { repo: string; scope: string; thread: string };

/**
 * Asks the selected agent about lines of the diff from `from` to `to` (empty for the
 * working tree), in a new thread or as a follow-up in `question.thread`.
 */
export const askClaude = command(
	'unchecked',
	({
		repo,
		from,
		to,
		pr,
		branch,
		...question
	}: { repo: string; from: string; to: string; pr?: number; branch?: string } & Question) =>
		badRequestOnError(async () => {
			const source = await sourceFor(repo, from, to, pr, branch);
			const thread = await ask(source, question, requestProvider());
			return { scope: source.scope, thread };
		})
);

/**
 * The answer being written in a thread, from the start, until it's in. `follow`
 * only keys the stream: Kit keeps a finished one cached for a while, and the
 * thread's next answer mustn't pick it up.
 */
export const followAnswer = query.live(
	'unchecked',
	async function* ({ repo, scope, thread }: ThreadRef & { follow: string }) {
		const job = await badRequestOnError(() => getAskJob(repo, checkScope(scope), thread));
		if (!job) error(404, 'The agent is not answering in this thread');
		yield* watchJob(job, applyAskEvent, startAnswer(), getRequestEvent().request.signal);
	}
);

/** The threads saved about the repo's other diffs, see threadsElsewhere. */
export const otherThreads = query('unchecked', ({ repo, scope }: { repo: string; scope: string }) =>
	badRequestOnError(async () => threadsElsewhere(await repoRoot(repo), checkScope(scope)))
);

/** Stops the agent answering. */
export const stopAnswer = command('unchecked', ({ repo, scope, thread }: ThreadRef) =>
	badRequestOnError(() => cancelAsk(repo, checkScope(scope), checkThreadId(thread)))
);

/** Deletes a thread, stopping its agent first if it is still answering. */
export const removeThread = command('unchecked', ({ repo, scope, thread }: ThreadRef) =>
	badRequestOnError(async () => {
		const [s, id] = [checkScope(scope), checkThreadId(thread)];
		cancelAsk(repo, s, id);
		await deleteThread(repo, s, id);
	})
);

/** [start, end, type] of the tokens in code typed in a fence naming `lang`, none without a grammar. */
export const codeTokens = query('unchecked', ({ lang, text }: { lang: string; text: string }) => {
	const language = fenceLanguage(lang);
	try {
		return language ? tokenRanges(language, text) : [];
	} catch {
		return [];
	}
});

/** Keeps an image pasted for a chat's next question, base64 `data` of `type`: its name. */
export const uploadAskImage = command(
	'unchecked',
	({ repo, type, data }: { repo: string; type: string; data: string }) =>
		badRequestOnError(async () => saveAskImage(await repoRoot(repo), String(type), String(data)))
);

/** An image of the repo's chats, as a data URL. */
export const askImage = query('unchecked', ({ repo, name }: { repo: string; name: string }) =>
	badRequestOnError(async () => readAskImage(await repoRoot(repo), String(name)))
);
