// The review agent's stages, as orb states and status text. A stage is set when the agent enters
// it, read from its events, never on a timer.

import type { GuideProgress } from '$lib/guide/progress';
import type { MorphKey } from './orbShapes';

export type ReviewStage =
	| 'idle'
	| 'scanning-files'
	| 'reading-diff'
	| 'checking-commits'
	| 'grouping'
	| 'splitting'
	| 'writing-guide'
	| 'done'
	| 'needs-input'
	| 'failed';

export const REVIEW_STAGES: Record<ReviewStage, { orb: MorphKey; status: string }> = {
	idle: { orb: 'blob', status: 'Thinking…' },
	'scanning-files': { orb: 'tree', status: 'Scanning changed files…' },
	'reading-diff': { orb: 'diff', status: 'Reading the diff…' },
	'checking-commits': { orb: 'commits', status: 'Checking commits…' },
	grouping: { orb: 'grouping', status: 'Grouping related changes…' },
	splitting: { orb: 'split', status: 'Splitting into steps…' },
	'writing-guide': { orb: 'steps', status: 'Writing your review guide…' },
	done: { orb: 'check', status: 'Review ready' },
	'needs-input': { orb: 'question', status: 'Needs your input' },
	failed: { orb: 'cross', status: 'Couldn’t prepare the review' }
};

/**
 * The stage a guide's generation is at, from what it last said and the tool it last used.
 * ponytail: grouping, splitting and needs-input have no event of their own yet, the agent only
 * hands back the finished guide; they show once generate.ts emits them
 */
export function stageOf(progress: GuideProgress | null): ReviewStage {
	if (!progress) return 'idle';
	if (progress.error) return 'failed';
	if (progress.done) return 'done';
	if (progress.status === 'Writing the guide') return 'writing-guide';
	if (progress.status === 'Reading commits and diff') return 'checking-commits';
	const tool = progress.tools.at(-1);
	if (!tool) return 'idle';
	if (/^Running .*\bgit (log|show|blame)\b/.test(tool)) return 'checking-commits';
	if (/^(Looking for|Searching for|Running .*\b(ls|find|rg|grep|tree)\b)/.test(tool))
		return 'scanning-files';
	return 'reading-diff';
}
