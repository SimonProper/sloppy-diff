import { findHunk } from './hunks';
import type { DiffFile, DiffLine, Hunk } from './types';

/** Which side of a split diff a selection was made on. */
export type Side = 'old' | 'new';

/** A span of lines in one hunk, the lines a question is about. */
export interface LineSpan {
	hunk: string;
	/** first and last selected line, as indexes into the hunk's lines */
	start: number;
	end: number;
	/** split layout: only this side's lines of the span. Unified selects every line in it */
	side?: Side;
}

/**
 * Where a thread sits in the diff: lines of a hunk, a whole file without them, or the
 * whole change without a path either. Hunk ids hash the content, so lines stay put until
 * the code changes.
 */
export interface Anchor extends Partial<LineSpan> {
	/** the file, empty for the whole change */
	path: string;
	/** "line 12", "lines 12–15", on the new side where the lines have numbers there, or "whole file" */
	label: string;
	/** the selected lines as they read when asked, for a thread whose code has changed since */
	code: string;
}

/** A thread's lines, when it's about lines and not a whole file or the whole change. */
export const linesOf = (anchor: Anchor): LineSpan | null =>
	anchor.hunk === undefined ? null : (anchor as LineSpan);

/** Whether a line is part of a span, only its side's lines when it has one. */
export function inSpan(span: LineSpan, index: number, line: DiffLine, side?: Side): boolean {
	if (index < span.start || index > span.end) return false;
	if (span.side && side && span.side !== side) return false;
	return span.side === 'old'
		? line.kind !== 'add'
		: span.side === 'new'
			? line.kind !== 'del'
			: true;
}

/** The lines a span covers. */
export function spanLines(hunk: Hunk, span: LineSpan): DiffLine[] {
	return hunk.lines
		.slice(span.start, span.end + 1)
		.filter((l, i) => inSpan(span, span.start + i, l));
}

/**
 * The first and last line of a span, numbered on the new side unless only removed lines
 * are in it. Null when it has no numbered lines.
 */
export function spanNumbers(
	hunk: Hunk,
	span: LineSpan
): { side: Side; first: number; last: number } | null {
	const lines = spanLines(hunk, span);
	const side = span.side ?? (lines.some((l) => l.new !== null) ? 'new' : 'old');
	const numbers = lines
		.map((l) => (side === 'old' ? l.old : l.new))
		.filter((n): n is number => n !== null);
	if (numbers.length === 0) return null;
	return { side, first: Math.min(...numbers), last: Math.max(...numbers) };
}

/** "line 12", "lines 12–15", numbered on the new side unless only removed lines are in it. */
export function spanLabel(hunk: Hunk, span: LineSpan): string {
	const at = spanNumbers(hunk, span);
	if (!at) return 'no lines';
	const { side, first, last } = at;
	return (
		(first === last ? `line ${first}` : `lines ${first}–${last}`) + (side === 'old' ? ' (old)' : '')
	);
}

/**
 * Lines and files picked in the diff as an agent session reads them, ahead of what was typed:
 * the lines themselves, marked as the diff marks them, since the session sees no diff.
 */
export function withPicked(files: DiffFile[], picked: Anchor[], text: string): string {
	const parts = picked.map((a) => {
		const found = a.hunk === undefined ? null : findHunk(files, a.hunk);
		if (!found) return `The whole of \`${a.path}\`, as changed here.`;
		const lines = spanLines(found.hunk, a as LineSpan).map(
			(l) => (l.kind === 'add' ? '+' : l.kind === 'del' ? '-' : ' ') + l.text
		);
		return `${a.label} of \`${a.path}\`:\n\n\`\`\`diff\n${lines.join('\n')}\n\`\`\``;
	});
	return [...parts, text].join('\n\n');
}

/** A message sent with withPicked taken apart again: what was picked, and what was typed. */
export function splitPicked(message: string): { picked: Anchor[]; text: string } {
	const picked: Anchor[] = [];
	let rest = message;
	for (;;) {
		const lines = /^(.+?) of `([^`\n]+)`:\n\n```diff\n([\s\S]*?)\n```(?:\n\n|$)/.exec(rest);
		const whole = /^The whole of `([^`\n]+)`, as changed here\.(?:\n\n|$)/.exec(rest);
		if (lines) picked.push({ path: lines[2], label: lines[1], code: lines[3] });
		else if (whole) picked.push({ path: whole[1], label: 'whole file', code: '' });
		else return { picked, text: rest };
		rest = rest.slice((lines ?? whole)![0].length);
	}
}

/** "line 12" as L12, "lines 12–15" as L12–15. */
export const shortLines = (label: string) => label.replace(/^lines? /, 'L');
