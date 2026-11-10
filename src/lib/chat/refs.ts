import type { DiffFile } from '$lib/diff/types';
import { displayPath } from '$lib/diff/path';
import { spanLabel, spanLines } from '$lib/diff/span';
import type { Anchor, LineSpan, Side } from '$lib/diff/span';

/** `src/foo.ts:12`, `src/foo.ts:12-15`, a column after it left out, as Claude Code writes them */
export const REF =
	/(?<![\w./@-])(\/?[\w@.+-][\w@.+\-[\]()]*(?:\/[\w@.+\-[\]()]+)*\.[A-Za-z]\w*):(\d+)(?:[-–](\d+))?(?::\d+)?(?!\w|:\d)/g;

/** What an agent's told of refs, so it writes them as they're shown. */
export const REFS_PROMPT = `Code references render as chips that open into the lines they point at, in their own place in the text. Write them as \`path:line\` or \`path:start-end\`, the path relative to the repository root, one for each point you make, starting a list item or on a line of their own rather than mid-sentence. Prefer a range that covers the whole relevant block. Don't paste code a reference already shows, quote only the few lines that make a point on their own. Don't put references in markdown links.`;

/** Lines of a file an answer points at. */
export interface Ref {
	path: string;
	start: number;
	end: number;
}

const WHOLE = new RegExp(`^${REF.source}$`);

export function parseRef(text: string): Ref | null {
	const m = WHOLE.exec(text);
	if (!m) return null;
	const start = Number(m[2]);
	return { path: m[1], start, end: Math.max(start, Number(m[3] ?? start)) };
}

/** lines shown around a ref's own, as far as its hunk goes */
const CONTEXT = 3;
/** what an answer's refs keep of their lines, so a long answer can't keep whole files */
const MAX_REFS = 30;
const MAX_LINES = 40;

/** The refs an answer writes, each once, as written. */
export const refsIn = (text: string) =>
	[...new Set(Array.from(text.matchAll(REF), (m) => m[0]))]
		.filter((key) => {
			const ref = parseRef(key)!;
			return ref.end - ref.start < MAX_LINES;
		})
		.slice(0, MAX_REFS);

/** What an answer's refs point at, as its lines read when it was written, by ref as written. */
export type SavedRefs = Record<string, string>;

/** The refs in `text` with their lines as `read` gives them, none when nothing's read. */
export function saveRefs(text: string, read: (ref: Ref) => string[] | null): SavedRefs | undefined {
	const saved: SavedRefs = {};
	for (const key of refsIn(text)) {
		const lines = read(parseRef(key)!);
		if (lines?.length) saved[key] = lines.join('\n');
	}
	return Object.keys(saved).length ? saved : undefined;
}

/** A ref's lines as the diff has them, on the side that numbers them. */
export function linesInDiff(files: DiffFile[], ref: Ref): string[] | null {
	const found = findRef(files, ref);
	return found?.hunk ? spanLines(found.hunk, found.span).map((l) => l.text) : null;
}

/**
 * Where a ref is in the diff: its file, and the hunk with its lines when they're in one, by
 * the new side's numbers, the old side's for a deleted file. A path can be the worktree's
 * absolute one. With the lines as they read when the ref was written, `saved`, they're
 * found by what they say, nearest the ref's numbers, and kept as they were once they're
 * gone. Null when the file isn't in the diff.
 */
export function findRef(files: DiffFile[], ref: Ref, saved?: string) {
	const path = ref.path.replace(/^\.\//, '');
	const file = files.find(
		(f) => f.newPath === path || f.oldPath === path || path.endsWith('/' + displayPath(f))
	);
	if (!file) return null;
	const side = file.status === 'deleted' ? 'old' : 'new';
	const byNumber = numbered(file, side, ref);
	const span = saved === undefined ? byNumber : bySaved(file, side, ref, saved.split('\n'));
	if (span) {
		const hunk = file.hunks.find((h) => h.id === span.hunk)!;
		const from = Math.max(0, span.start - CONTEXT);
		const rows = hunk.lines
			.slice(from, span.end + CONTEXT + 1)
			.map((line, i) => ({ line, index: from + i }));
		const anchor: Anchor = {
			...span,
			path: displayPath(file),
			label: spanLabel(hunk, span),
			code: spanLines(hunk, span)
				.map((l) => l.text)
				.join('\n')
		};
		return { file, hunk, span, rows, anchor, changed: null };
	}
	return {
		file,
		hunk: null,
		span: null,
		rows: [],
		anchor: { path: displayPath(file), label: 'whole file', code: '' } satisfies Anchor,
		// the diff has other lines at its numbers now: what they were
		changed: byNumber ? (saved ?? null) : null
	};
}

/** the span of the lines numbered as the ref says, in the first hunk that has any */
function numbered(file: DiffFile, side: Side, ref: Ref): LineSpan | null {
	for (const hunk of file.hunks) {
		const at = hunk.lines.flatMap((l, i) => {
			const n = l[side];
			return n !== null && n >= ref.start && n <= ref.end ? [i] : [];
		});
		if (at.length) return { hunk: hunk.id, start: at[0], end: at[at.length - 1], side };
	}
	return null;
}

/** the span of lines reading as `want`, the one nearest the ref's numbers */
function bySaved(file: DiffFile, side: Side, ref: Ref, want: string[]): LineSpan | null {
	let best: { span: LineSpan; off: number } | null = null;
	for (const hunk of file.hunks) {
		// the side's own lines, the other side's are skipped over
		const own = hunk.lines.flatMap((l, i) => (l[side] === null ? [] : [i]));
		for (let k = 0; k + want.length <= own.length; k++) {
			if (!want.every((text, j) => hunk.lines[own[k + j]].text === text)) continue;
			const off = Math.abs(hunk.lines[own[k]][side]! - ref.start);
			if (!best || off < best.off) {
				const span = { hunk: hunk.id, start: own[k], end: own[k + want.length - 1], side };
				best = { span, off };
			}
		}
	}
	return best?.span ?? null;
}

/**
 * A ref's path from the root of `repo`, null for a path outside it. An absolute one is the
 * worktree's own.
 */
export function pathIn(repo: string, path: string): string | null {
	if (!path.startsWith('/')) return path.replace(/^\.\//, '');
	return path.startsWith(repo + '/') ? path.slice(repo.length + 1) : null;
}

/** A file read whole as a diff of one hunk that changes nothing, to find a ref in it as in one. */
export function wholeAsDiff(path: string, file: { text: string[]; html: string[] }): DiffFile {
	const lines = file.text.map((text, i) => ({
		kind: 'ctx' as const,
		text,
		html: file.html[i],
		old: i + 1,
		new: i + 1
	}));
	const hunk = {
		id: `whole:${path}`,
		header: '',
		section: '',
		oldStart: 1,
		oldLines: lines.length,
		newStart: 1,
		newLines: lines.length,
		lines
	};
	return {
		id: path,
		oldPath: path,
		newPath: path,
		status: 'modified',
		binary: false,
		hunks: [hunk],
		additions: 0,
		deletions: 0,
		language: null
	};
}
