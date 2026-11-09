import { expect, test } from 'vitest';
import type { DiffFile } from '$lib/diff/types';
import { splitPicked, withPicked } from './span';

const files = [
	{
		newPath: 'src/a.ts',
		hunks: [
			{
				id: 'h1',
				lines: [
					{ kind: 'context', text: 'keep', old: 1, new: 1 },
					{ kind: 'del', text: 'old', old: 2, new: null },
					{ kind: 'add', text: 'new', old: null, new: 2 }
				]
			}
		]
	}
] as unknown as DiffFile[];

test('picked lines and files go ahead of the message, the lines marked as in the diff', () => {
	const text = withPicked(
		files,
		[
			{ path: 'src/a.ts', hunk: 'h1', start: 1, end: 2, label: 'line 2', code: '' },
			{ path: 'src/b.ts', label: 'whole file', code: '' }
		],
		'why?'
	);
	expect(text).toBe(
		'line 2 of `src/a.ts`:\n\n```diff\n-old\n+new\n```\n\nThe whole of `src/b.ts`, as changed here.\n\nwhy?'
	);
});

test('nothing picked, the message as typed', () => {
	expect(withPicked(files, [], 'hi')).toBe('hi');
});

test('a message sent with what was picked comes apart into it and what was typed', () => {
	const picked = [
		{ path: 'src/a.ts', hunk: 'h1', start: 1, end: 2, label: 'line 2', code: '' },
		{ path: 'src/b.ts', label: 'whole file', code: '' }
	];
	expect(splitPicked(withPicked(files, picked, 'why?'))).toEqual({
		picked: [
			{ path: 'src/a.ts', label: 'line 2', code: '-old\n+new' },
			{ path: 'src/b.ts', label: 'whole file', code: '' }
		],
		text: 'why?'
	});
	expect(splitPicked('just text')).toEqual({ picked: [], text: 'just text' });
});
