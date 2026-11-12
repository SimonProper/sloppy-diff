import { describe, expect, it } from 'vitest';
import { stageOf } from './agentStages';

const at = (status: string | null, tools: string[] = []) => stageOf({ status, tools });

describe('stageOf', () => {
	it('follows the generation from its events', () => {
		expect(stageOf(null)).toBe('idle');
		expect(at('Reading commits and diff')).toBe('checking-commits');
		expect(at('Claude is reviewing the change (opus)')).toBe('idle');
		expect(at('x', ['Looking for **/*.ts'])).toBe('scanning-files');
		expect(at('x', ['Looking for **/*.ts', 'Reading src/a.ts'])).toBe('reading-diff');
		expect(at('x', ['Running git log --oneline'])).toBe('checking-commits');
		expect(at('Writing the guide', ['Reading src/a.ts'])).toBe('writing-guide');
		expect(stageOf({ status: 'x', tools: [], done: { start: 'a', stop: 'b' } })).toBe('done');
		expect(stageOf({ status: 'x', tools: [], error: 'boom' })).toBe('failed');
	});
});
