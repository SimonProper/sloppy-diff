import { spanLines, spanNumbers } from '$lib/diff/span';
import type { LineSpan } from '$lib/diff/span';
import type { Suggestion } from '$lib/chats/types';
import { findHunk } from '$lib/diff/hunks';
import type { DiffFile } from '$lib/diff/types';

/**
 * Your own comment on picked lines or a whole file, the way GitHub takes it. Null for the
 * whole change, that's the review's summary, written when finishing it on GitHub.
 */
export function commentOn(
	files: DiffFile[],
	about: { span?: LineSpan; path?: string },
	body: string
): Suggestion | null {
	if (!about.span)
		return about.path ? { kind: 'review', path: about.path, side: 'new', body } : null;
	const found = findHunk(files, about.span.hunk);
	// ponytail: a unified pick across removed and added lines comments on one side only,
	// GitHub's startSide LEFT with side RIGHT would cover both
	const at = found && spanNumbers(found.hunk, about.span);
	if (!found || !at) return null;
	return {
		kind: 'review',
		path: found.file.newPath,
		side: at.side,
		line: at.last,
		...(at.first < at.last && { startLine: at.first }),
		body
	};
}

/**
 * The picked lines as a ```suggestion block, which GitHub offers to apply in their place.
 * Null for removed lines, which there's nothing to change in.
 */
export function suggestionFor(files: DiffFile[], span: LineSpan): string | null {
	const found = findHunk(files, span.hunk);
	if (!found || spanNumbers(found.hunk, span)?.side !== 'new') return null;
	const code = spanLines(found.hunk, span)
		.filter((l) => l.new !== null)
		.map((l) => l.text)
		.join('\n');
	// longer than any run of backticks in the code, so none of it closes the block
	const longest = Math.max(2, ...(code.match(/`+/g) ?? []).map((run) => run.length));
	const fence = '`'.repeat(longest + 1);
	return `${fence}suggestion\n${code}\n${fence}`;
}
