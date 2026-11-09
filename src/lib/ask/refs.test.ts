import { expect, test } from 'vitest';
import type { DiffFile, DiffLine } from '$lib/diff/types';
import { createMarkdown, shortNames } from '$lib/markdown';
import { findRef, linesInDiff, parseRef, pathIn, REF, saveRefs } from './refs';

const lines = Array.from({ length: 10 }, (_, i) => ({
	kind: 'ctx',
	text: `line ${i + 1}`,
	old: i + 1,
	new: i + 1
}));
lines[5] = { kind: 'add', text: 'added', old: null as unknown as number, new: 6 };
const files = [
	{ newPath: 'src/a.ts', oldPath: 'src/a.ts', status: 'modified', hunks: [{ id: 'h1', lines }] }
] as unknown as DiffFile[];

test('refs as Claude Code writes them, a column left out, and what only looks like one', () => {
	expect(parseRef('src/a.ts:12')).toEqual({ path: 'src/a.ts', start: 12, end: 12 });
	expect(parseRef('src/a.ts:12-15')).toEqual({ path: 'src/a.ts', start: 12, end: 15 });
	expect(parseRef('a.ts:3:7')).toEqual({ path: 'a.ts', start: 3, end: 3 });
	expect(parseRef('/Users/me/repo/a.ts:3')?.path).toBe('/Users/me/repo/a.ts');
	expect(parseRef('localhost:5173')).toBeNull();
	expect(parseRef('src/a.ts')).toBeNull();
});

test('a ref in the diff: its lines with some around them, an absolute path too', () => {
	const found = findRef(files, { path: '/Users/me/repo/src/a.ts', start: 6, end: 6 })!;
	expect(found.anchor).toMatchObject({ path: 'src/a.ts', hunk: 'h1', start: 5, end: 5 });
	expect(found.rows.map((r) => r.index)).toEqual([2, 3, 4, 5, 6, 7, 8]);
	expect(findRef(files, { path: 'src/a.ts', start: 40, end: 41 })?.hunk).toBeNull();
	expect(findRef(files, { path: 'src/b.ts', start: 1, end: 1 })).toBeNull();
});

test('refs render as headers by a short name, in code or text, not in links nor as domains', () => {
	const md = createMarkdown();
	const html = md.renderInline('see `src/a.ts:6` and README.md:2-4.');
	expect(html).toContain(
		'<button type="button" class="ref" data-ref="src/a.ts:6" data-name="a.ts" title="src/a.ts:6" aria-expanded="false">'
	);
	expect(html).toContain(
		'<span class="ref-name">a.ts</span><span class="ref-lines">· line 6</span>'
	);
	expect(html).toContain(
		'<span class="ref-name">README.md</span><span class="ref-lines">· lines 2–4</span></button>.'
	);
	expect(md.renderInline('[x](https://a.com/b.ts:3)')).not.toContain('<button');
	expect(md.renderInline('`a.ts:3 is here`')).not.toContain('<button');
});

test('a short name has as much of its path as tells it apart from the others', () => {
	expect(
		shortNames([
			'lib/fire/layers/CableRoutes.svelte',
			'lib/power/layers/CableRoutes.svelte',
			'lib/scripts/ui.svelte.ts',
			'lib/scripts/ui.svelte.ts'
		])
	).toEqual(
		new Map([
			['lib/fire/layers/CableRoutes.svelte', 'fire/layers/CableRoutes.svelte'],
			['lib/power/layers/CableRoutes.svelte', 'power/layers/CableRoutes.svelte'],
			['lib/scripts/ui.svelte.ts', 'ui.svelte.ts']
		])
	);
});

test('the lines a ref pointed at are found again once lines above them moved them', () => {
	const saved = saveRefs('see src/a.ts:6', (ref) => linesInDiff(files, ref))!;
	expect(saved).toEqual({ 'src/a.ts:6': 'added' });
	const ref = { path: 'src/a.ts', start: 6, end: 6 };
	// two lines in ahead of it since
	const moved = structuredClone(files);
	moved[0].hunks[0].lines = [
		{ kind: 'add', text: 'one', old: null, new: 1 },
		{ kind: 'add', text: 'two', old: null, new: 2 },
		...lines.map((l) => ({ ...l, new: l.new + 2 }))
	] as unknown as DiffLine[];
	const found = findRef(moved, ref, saved['src/a.ts:6'])!;
	expect(found.anchor).toMatchObject({ start: 7, end: 7, label: 'line 8' });
	// gone: what it read, the diff's lines at its numbers being others
	moved[0].hunks[0].lines[7].text = 'rewritten';
	expect(findRef(moved, ref, 'added')).toMatchObject({ span: null, changed: 'added' });
});

test('refs in SvelteKit routes, with a colon after them, and paths outside the repo', () => {
	const text =
		'frontend/src/routes/project/[project_id]/fire/(pages)/routes/+page.svelte:320: builds, ' +
		'(see src/lib/ui.svelte.ts:5) and frontend/src/lib/x.ts:7: too';
	expect(Array.from(text.matchAll(REF), (m) => m[0])).toEqual([
		'frontend/src/routes/project/[project_id]/fire/(pages)/routes/+page.svelte:320',
		'src/lib/ui.svelte.ts:5',
		'frontend/src/lib/x.ts:7'
	]);
	expect(pathIn('/w/repo', '/w/repo/src/a.ts')).toBe('src/a.ts');
	expect(pathIn('/w/repo', './src/a.ts')).toBe('src/a.ts');
	expect(pathIn('/w/repo', '/etc/hosts')).toBeNull();
});
