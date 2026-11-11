import { command, query } from '$app/server';
import { cancelJob, getJob, startGuide } from '$lib/server/generate';
import {
	commitsInRange,
	defaultBranch,
	describeBranch,
	NoUnpushedCommitsError,
	repoRoot,
	resolveCommit,
	resolveStart
} from '$lib/server/git';
import { deleteGuide, loadGuide } from '$lib/server/guides';
import { badRequestOnError } from '$lib/server/requests';
import { requestProvider } from '$lib/server/provider-request';

type Range = { repo: string; start: string; stop: string };

/** A branch from where it split off to its tip, for picking what a guide covers. */
export const getBranch = query('unchecked', ({ repo, branch }: { repo: string; branch: string }) =>
	badRequestOnError(async () => {
		const root = await repoRoot(repo);
		try {
			const info = await describeBranch(root, branch, await defaultBranch(root));
			return { status: 'ready' as const, ...info };
		} catch (e) {
			if (e instanceof NoUnpushedCommitsError) {
				return { status: 'no-unpushed-commits' as const, name: branch };
			}
			throw e;
		}
	})
);

/** What a guide for start..stop would cover, and whether one exists or is running. */
export const getRange = query('unchecked', ({ repo, start, stop }: Range) =>
	badRequestOnError(async () => {
		const root = await repoRoot(repo);
		const [startSha, stopSha] = await Promise.all([
			resolveStart(root, start),
			resolveCommit(root, stop)
		]);
		const [commits, guide] = await Promise.all([
			commitsInRange(root, startSha, stopSha),
			loadGuide(root, startSha, stopSha)
		]);
		const job = getJob(root, startSha, stopSha);
		return {
			start: startSha,
			stop: stopSha,
			commits,
			hasGuide: guide !== null,
			running: job !== undefined && !job.finished
		};
	})
);

/** Starts generating a guide for start..stop, or joins the one already running. */
export const generateGuide = command(
	'unchecked',
	({ repo, start, stop, pr }: Range & { pr?: number }) =>
		badRequestOnError(async () => {
			const root = await repoRoot(repo);
			const range = {
				start: await resolveStart(root, start),
				stop: await resolveCommit(root, stop)
			};
			startGuide(root, range.start, range.stop, pr, requestProvider());
			return { repo: root, ...range };
		})
);

export const cancelGuide = command('unchecked', ({ repo, start, stop }: Range) => {
	cancelJob(repo, start, stop);
});

/** Deletes a saved guide. The repo is the one it was saved for, it may be gone by now. */
export const deleteSavedGuide = command('unchecked', ({ repo, start, stop }: Range) =>
	badRequestOnError(() => deleteGuide(repo, start, stop))
);
