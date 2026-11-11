import { command, query } from '$app/server';
import {
	ask,
	cancelChat,
	readChatImage,
	saveChatImage,
	sourceFor,
	type Question
} from '$lib/server/chats';
import { requestProvider } from '$lib/server/provider-request';
import { badRequestOnError } from '$lib/server/requests';
import { repoRoot } from '$lib/server/git';
import { checkScope, checkThreadId, deleteThread, threadsElsewhere } from '$lib/server/threads';

type ThreadRef = { repo: string; scope: string; thread: string };

/**
 * Asks the selected agent about lines of the diff from `from` to `to` (empty for the
 * working tree), in a new thread or as a follow-up in `question.thread`.
 */
export const askQuestion = command(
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

/** The threads saved about the repo's other diffs, see threadsElsewhere. */
export const otherThreads = query('unchecked', ({ repo, scope }: { repo: string; scope: string }) =>
	badRequestOnError(async () => threadsElsewhere(await repoRoot(repo), checkScope(scope)))
);

/** Stops the agent answering. */
export const stopAnswer = command('unchecked', ({ repo, scope, thread }: ThreadRef) =>
	badRequestOnError(() => cancelChat(repo, checkScope(scope), checkThreadId(thread)))
);

/** Deletes a thread, stopping its agent first if it is still answering. */
export const removeThread = command('unchecked', ({ repo, scope, thread }: ThreadRef) =>
	badRequestOnError(async () => {
		const [s, id] = [checkScope(scope), checkThreadId(thread)];
		cancelChat(repo, s, id);
		await deleteThread(repo, s, id);
	})
);

/** Keeps an image pasted for a chat's next question, base64 `data` of `type`: its name. */
export const uploadChatImage = command(
	'unchecked',
	({ repo, type, data }: { repo: string; type: string; data: string }) =>
		badRequestOnError(async () => saveChatImage(await repoRoot(repo), String(type), String(data)))
);

/** An image of the repo's chats, as a data URL. */
export const chatImage = query('unchecked', ({ repo, name }: { repo: string; name: string }) =>
	badRequestOnError(async () => readChatImage(await repoRoot(repo), String(name)))
);
