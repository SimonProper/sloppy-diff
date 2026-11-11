import { expect, test } from 'vitest';
import type { DiffFile } from '$lib/diff/types';
import { refChange } from './diagram';
import { refsIn } from './refs';

const lines = [
	{ kind: 'ctx', text: 'a', old: 1, new: 1 },
	{ kind: 'del', text: 'b', old: 2, new: null },
	{ kind: 'add', text: 'B', old: null, new: 2 },
	{ kind: 'add', text: 'C', old: null, new: 3 },
	{ kind: 'ctx', text: 'd', old: 3, new: 4 }
];
const files = [
	{ newPath: 'src/a.ts', oldPath: 'src/a.ts', status: 'modified', hunks: [{ id: 'h1', lines }] }
] as unknown as DiffFile[];

test("a part's lines as the diff changed them, by how many", () => {
	expect(refChange(files, 'src/a.ts:1-3')).toEqual({ kind: 'mod', add: 2, del: 1 });
	expect(refChange(files, 'src/a.ts:3')).toEqual({ kind: 'add', add: 1, del: 0 });
	expect(refChange(files, 'src/a.ts:4')).toEqual({ kind: 'ctx', add: 0, del: 0 });
	expect(refChange(files, 'src/b.ts:1')).toBeNull();
	expect(refChange(files, 'src/a.ts:40')).toBeNull();
});

test("a drawing's refs are kept with their lines, as a chip's are", () => {
	expect(refsIn('```svg\n<svg><g data-ref="src/a.ts:2-3"><rect/></g></svg>\n```')).toEqual([
		'src/a.ts:2-3'
	]);
});
