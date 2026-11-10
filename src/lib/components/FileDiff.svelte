<script lang="ts">
	import Button from '$lib/components/Button.svelte';
	import { tick, untrack } from 'svelte';
	import type { DiffFile, DiffLine, Hunk } from '$lib/diff/types';
	import type { GuideNote } from '$lib/guide/types';
	import { selectedSpan, span } from '$lib/chats/rows';
	import { inSpan } from '$lib/diff/span';
	import type { Draft, Status, Threads } from '$lib/chats/threads.svelte';
	import { linesOf, type LineSpan, type Side } from '$lib/diff/span';
	import { type Thread } from '$lib/chats/types';
	import { splitRows, type Layout } from '$lib/diff/split';
	import { displayPath, isGenerated, splitPath } from '$lib/diff/path';
	import { storedOpen, storeOpen } from '$lib/diff/folds';
	import { lineStats, tinted, widest } from '$lib/diff/hunks';
	import { gapsOf, type Gaps } from '$lib/diff/whole';
	import { getWholeFile } from '$lib/diff/diff.remote';
	import { errorText } from '$lib/errors';
	import { placeThreads, type ReviewMark } from '$lib/pr/marks';
	import { chunk } from '$lib/chunk';
	import { highlight, register } from '$lib/find.svelte';
	import { watch } from '$lib/lazy';
	import type { ReviewThread } from '$lib/pr/types';
	import StatusBadge from './StatusBadge.svelte';
	import StepChip, { type Step } from './StepChip.svelte';
	import ChangeBar from './ChangeBar.svelte';
	import LazyBlock from './LazyBlock.svelte';
	import ReviewCard from './pr/ReviewCard.svelte';
	import UnplacedThreads from './pr/UnplacedThreads.svelte';

	interface Props {
		file: DiffFile;
		/** only show these hunks, used by guide sections */
		only?: string[];
		/** the guide's other steps this file is read in */
		also?: Step[];
		/** marked reviewed in a guide's step, which folds it */
		reviewed?: boolean;
		/** marks it reviewed or not, no checkbox when absent */
		onreviewed?: (reviewed: boolean) => void;
		notes?: GuideNote[];
		/** element id, defaults to the file id */
		anchor?: string;
		/** link to the file in the full diff */
		href?: string;
		/** stick the header below the page header and changes bar */
		sticky?: boolean;
		/** also below a guide step's sticky title */
		inSection?: boolean;
		/** stuck a little below the page's header instead, for a page that fills the space */
		floating?: boolean;
		/** start open even when the file would normally start collapsed */
		expanded?: boolean;
		/** one column of rows, or old and new side by side */
		layout?: Layout;
		/** only render lines near the viewport, for diffs too big to render whole */
		virtualize?: boolean;
		/** questions to AI about lines of the diff, none when absent */
		threads?: Threads;
		/** the guide section the file is read in, context for the questions */
		section?: string;
		/** where opening and closing the file is remembered, by path, not remembered when absent */
		remember?: string;
		/** a pull request's review threads, shown on their lines in this file */
		review?: ReviewThread[];
		/** where the whole file is read from, the diff's new side; it can't be shown whole when absent */
		source?: { repo: string; rev: string };
	}

	let {
		file,
		only,
		also = [],
		reviewed = false,
		onreviewed,
		notes = [],
		anchor,
		href,
		sticky = true,
		inSection = false,
		floating = false,
		expanded = false,
		layout = 'unified',
		virtualize = false,
		threads,
		section,
		remember,
		review = [],
		source
	}: Props = $props();

	// lockfiles and formatting-only files start collapsed, unless the reader opened them
	// before. Derived, so a file reused for another commit or change mode starts from its
	// own default or what was stored, and still toggles
	const startsOpen = $derived(expanded || (!isGenerated(file) && !file.changes?.formattingOnly));
	// a reviewed file folds, and can still be opened again to look
	let open = $derived(
		!reviewed && ((remember ? storedOpen(remember, displayPath(file)) : undefined) ?? startsOpen)
	);

	// only on the page while the file is near it, read from its own buttons
	let header = $state<HTMLElement>() as HTMLElement;

	/**
	 * Collapsing a file read partway down would leave the page where the shorter file
	 * puts it, often a few files further on. Its header stays where it was stuck
	 * instead, with the next file right below it.
	 */
	async function keepHeader(change: () => void) {
		const top = header.getBoundingClientRect().top;
		change();
		await tick();
		const moved = header.getBoundingClientRect().top - top;
		if (moved) window.scrollBy({ top: moved, behavior: 'instant' });
	}

	function toggle() {
		keepHeader(() => {
			open = !open;
			if (remember) storeOpen(remember, displayPath(file), open, startsOpen);
		});
	}

	const REFORMATTED = 'Reformatted, nothing in this line is new';
	const PICK = 'Drag to pick lines to ask AI about, shift-click to extend';
	/** lines rendered together, each block only once it's near the viewport */
	const BLOCK = 100;
	/** height of a row, leading-5; split rows can wrap so theirs is a guess until rendered */
	const ROW = 20;
	/** a file's header and a hunk's, for guessing a file's height before it's rendered */
	const HEADER = 42;
	const HUNK_TOP = 28;

	// the longest line of each hunk sets its scroll width, which otherwise only counts
	// the blocks that happen to be rendered and jumps as others come and go
	const widths = $derived(new Map(file.hunks.map((h) => [h.id, widest(h.lines)])));

	const path = $derived(splitPath(displayPath(file)));
	const hunks = $derived(only ? file.hunks.filter((h) => only.includes(h.id)) : file.hunks);
	const counts = $derived(lineStats(hunks));

	// the whole file: the lines between hunks filled in from the new side, read the
	// first time it's asked for and again for a file that's been read anew. Only for
	// the full diff, a guide's step shows some of the hunks and the rest aren't context
	const canShowWhole = $derived(
		!!source && !only && !file.binary && file.hunks.length > 0 && file.status !== 'added'
	);
	let showWhole = $state(false);
	let whole = $state.raw<{ file: DiffFile; gaps: Gaps | null; error?: string } | null>(null);
	const wholeHere = $derived(showWhole && canShowWhole && whole?.file === file ? whole : null);
	const gaps = $derived(wholeHere?.gaps ?? null);

	// folding the whole file back to its hunks takes out the lines above where it's
	// read, which would leave the page a few files further on. With the header stuck,
	// the changed line under it stays put, or from between hunks the next one comes up
	async function toggleWhole() {
		const line = header.getBoundingClientRect().bottom;
		const stuck = header.getBoundingClientRect().top > root.getBoundingClientRect().top + 1;
		const rows = [...root.querySelectorAll<HTMLElement>('[data-index]')];
		const below = rows.find((r) => r.getBoundingClientRect().bottom > line);
		// past the last hunk, it comes back up rather than the next file
		const row = below ?? rows.at(-1);
		showWhole = !showWhole;
		if (showWhole || !stuck || !row) return;
		const between = !below || row.getBoundingClientRect().top > line;
		const offset = row.getBoundingClientRect().top - line;
		await tick();
		const moved = between
			? root.querySelector(`[data-hunk-top="${row.dataset.hunk}"]`)!.getBoundingClientRect().top -
				line
			: row.getBoundingClientRect().top - line - offset;
		if (moved) window.scrollBy({ top: moved, behavior: 'instant' });
	}

	$effect(() => {
		if (!showWhole || !canShowWhole || !source || whole?.file === file) return;
		const read = file;
		getWholeFile({ repo: source.repo, rev: source.rev, path: read.newPath }).then(
			(w) => (whole = { file: read, gaps: gapsOf(read.hunks, w) }),
			(e) => (whole = { file: read, gaps: null, error: errorText(e) })
		);
	});

	// asking the agent: lines are picked by dragging over their numbers, or by selecting
	// text and taking up the offer that shows up under it. Rows carry their hunk and
	// index so a pointer, a selection or the keyboard cursor can be traced to lines.
	// The conversations themselves live in the lens, a question only leaves a marker
	// down the right edge of its lines

	let root: HTMLElement;

	/** the block a found line is in, rendered whether it's near the screen or not */
	let revealing = $state<{ hunk: string; block: number } | null>(null);

	$effect(() =>
		register({
			el: root,
			hunks: () => hunks,
			reveal: async (id, index) => {
				const hunk = hunks.find((h) => h.id === id)!;
				const line = hunk.lines[index];
				const row =
					layout === 'split'
						? splitRows(hunk).findIndex((r) => r.left === line || r.right === line)
						: index;
				open = true;
				near = true;
				revealing = { hunk: id, block: Math.floor(row / BLOCK) };
				await tick();
				// a line on both sides of a split diff is found on the new one
				const at = `[data-hunk="${id}"][data-index="${index}"]`;
				return root.querySelector(`${at}:not([data-side="old"])`) ?? root.querySelector(at);
			}
		})
	);

	/** where each line sits in its hunk */
	const lineIndex = $derived(
		new Map(file.hunks.flatMap((h) => h.lines.map((l, i) => [l, i] as const)))
	);
	const fileThreads = $derived(threads ? threads.in(hunks.map((h) => h.id)) : []);
	/** questions about the whole file, first in the header's count */
	const wholeThreads = $derived(
		threads?.list.filter((t) => !t.outdated && !t.anchor.hunk && t.anchor.path === file.newPath) ??
			[]
	);
	const headerThreads = $derived([...wholeThreads, ...fileThreads]);

	/** the lines being dragged over, from `anchor` to wherever the pointer is */
	let drag = $state<{ hunk: string; side?: Side; anchor: number } | null>(null);
	let dragged = $state<LineSpan | null>(null);
	/** lines picked by a text selection within one hunk, or on a pull request by dragging,
	 *  and where to offer asking about them */
	let offer = $state<{ span: LineSpan; top: number; left: number } | null>(null);
	const cursor = $derived(threads?.cursor ?? null);
	const picked = $derived(
		dragged ??
			offer?.span ??
			(cursor && span(cursor.hunk, cursor.anchor, cursor.head, cursor.side)) ??
			threads?.draft?.span ??
			null
	);

	function isPicked(hunk: string, index: number, line: DiffLine, side?: Side) {
		return picked?.hunk === hunk && inSpan(picked, index, line, side);
	}

	/** lines added to the panel's chat, waiting for its next question */
	const added = $derived((threads?.adding ?? []).map(linesOf).filter((lines) => lines !== null));
	function isAdded(hunk: string, index: number, line: DiffLine, side?: Side) {
		return added.some((lines) => lines.hunk === hunk && inSpan(lines, index, line, side));
	}

	/** One line's piece of a question's marker. */
	interface Mark {
		status: Status;
		first: boolean;
		last: boolean;
		/** the question whose dot sits here, on its first line */
		dot?: Thread;
	}

	const RANK: Record<Status, number> = { live: 3, error: 2, unread: 1, seen: 0 };

	/**
	 * The markers, by line: `hunk:index`, and in split layout `hunk:index:side`,
	 * on the side the question was asked on. Overlapping questions show the most
	 * pressing state.
	 */
	/** The lines of `a` shown in this diff, keyed as the markers are, on the side it was picked on. */
	function shownKeys(a: LineSpan): string[] {
		const hunk = hunks.find((h) => h.id === a.hunk);
		if (!hunk) return [];
		// picked in unified layout: on the new side, unless only removed lines were picked
		const side: Side =
			a.side ?? (hunk.lines.slice(a.start, a.end + 1).some((l) => l.new !== null) ? 'new' : 'old');
		const keys: string[] = [];
		for (let i = a.start; i <= a.end; i++) {
			const line = hunk.lines[i];
			if (!line || !inSpan(a, i, line)) continue;
			if (layout === 'split' && (side === 'old' ? line.kind === 'add' : line.kind === 'del'))
				continue;
			keys.push(layout === 'split' ? `${a.hunk}:${i}:${side}` : `${a.hunk}:${i}`);
		}
		return keys;
	}

	const marks = $derived.by(() => {
		const map = new Map<string, Mark>();
		for (const thread of fileThreads) {
			const a = linesOf(thread.anchor);
			if (!a || !threads) continue;
			const status = threads.status(thread);
			const keys = shownKeys(a);
			keys.forEach((key, n) => {
				const before = map.get(key);
				map.set(key, {
					status: before && RANK[before.status] > RANK[status] ? before.status : status,
					first: n === 0 || (before?.first ?? false),
					last: n === keys.length - 1 || (before?.last ?? false),
					dot: n === 0 ? thread : before?.dot
				});
			});
		}
		return map;
	});

	/** your comments put away unsent, a mark on the last of their lines that opens them again */
	const draftMarks = $derived.by(() => {
		const map = new Map<string, Draft>();
		for (const draft of threads?.drafts ?? []) {
			const last = draft.span && shownKeys(draft.span).at(-1);
			if (last) map.set(last, draft);
		}
		return map;
	});

	// a pull request's review threads: a bar down the left edge of their lines, and on
	// the last one, where GitHub shows them, a marker that opens their comments. Drawn
	// apart from the questions to AI down the right edge
	const placed = $derived(placeThreads(file, hunks, review, layout));
	const reviewMarks = $derived(placed.marks);
	const unplaced = $derived(placed.unplaced);

	const reply = $derived(threads?.replying);

	/** the review threads open in their card, and the marker it opened from */
	let reviewOpen = $state<{ threads: ReviewThread[]; at: DOMRect } | null>(null);

	// virtualised, a file far from the screen is only its section, as tall as it was: the
	// component stays, with what it knows, the search and links still find it
	// svelte-ignore state_referenced_locally
	let near = $state(!virtualize);
	/** its height when it was put away, for the layout it was in */
	let measured = $state<{ px: number; layout: Layout } | null>(null);
	/** what it's busy with stays on the page, a card open or lines offered for asking */
	const busy = $derived(!!reviewOpen || !!offer || !!drag);
	const estimate = $derived(
		HEADER +
			(open
				? hunks.reduce(
						(px, h) =>
							px + HUNK_TOP + (layout === 'split' ? splitRows(h).length : h.lines.length) * ROW,
						0
					)
				: 0)
	);

	$effect(() => {
		if (!virtualize) {
			near = true;
			return;
		}
		return watch(root, (now) => {
			if (now) near = true;
			else if (near && !untrack(() => busy)) {
				measured = { px: root.offsetHeight, layout };
				near = false;
			}
		});
	});
	const openIds = $derived(new Set(reviewOpen?.threads.map((t) => t.id)));

	/** Hovering a dot for a moment peeks at its answer. */
	let peekTimer: ReturnType<typeof setTimeout> | undefined;
	function peekAt(event: PointerEvent, thread: Thread | null) {
		clearTimeout(peekTimer);
		if (!threads) return;
		if (!thread) {
			threads.peek = null;
			return;
		}
		const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
		peekTimer = setTimeout(() => {
			if (threads) threads.peek = { id: thread.id, x: rect.left, y: rect.top };
		}, 300);
	}
	$effect(() => () => clearTimeout(peekTimer));

	/** Starts picking lines from a line number, shift-click extends the lines already picked. */
	function pick(event: PointerEvent, hunk: string, index: number, side?: Side) {
		if (!threads || event.button !== 0) return;
		event.preventDefault();
		const draft = threads.draft?.span;
		const extend = event.shiftKey && draft?.hunk === hunk && draft.side === side;
		const from = extend ? (index < draft.start ? draft.end : draft.start) : index;
		drag = { hunk, side, anchor: from };
		dragged = span(hunk, from, index, side);
		window.addEventListener('pointermove', dragTo);
		window.addEventListener('pointerup', drop, { once: true });
	}

	function dragTo(event: PointerEvent) {
		const row = document
			.elementFromPoint(event.clientX, event.clientY)
			?.closest<HTMLElement>('[data-index]');
		if (!drag || !row || row.dataset.hunk !== drag.hunk) return;
		if (drag.side && row.dataset.side !== drag.side) return;
		dragged = span(drag.hunk, drag.anchor, Number(row.dataset.index), drag.side);
	}

	function drop(event: PointerEvent) {
		window.removeEventListener('pointermove', dragTo);
		// on a pull request, offered to ask about or comment on, under the last line picked
		const last =
			dragged &&
			root.querySelector(
				`[data-hunk="${dragged.hunk}"][data-index="${dragged.end}"]${dragged.side ? `[data-side="${dragged.side}"]` : ''}`
			);
		if (threads?.review && dragged && last)
			offerAt(dragged, { bottom: last.getBoundingClientRect().bottom, right: event.clientX + 40 });
		else if (dragged) threads?.select(dragged, section);
		drag = null;
		dragged = null;
	}

	$effect(() => () => window.removeEventListener('pointermove', dragTo));

	/** Offers asking about the lines of a selection once it's made. */
	function offerSelection() {
		offer = null;
		const selected = threads && selectedSpan(root);
		if (selected) offerAt(selected.span, selected.rect);
	}

	function offerAt(lines: LineSpan, under: { bottom: number; right: number }) {
		const box = root.getBoundingClientRect();
		const width = threads?.review ? 200 : 116;
		// in the page, a popover over the card: under the last line it isn't cut off by the
		// card's edge. Kept clear of the markers down the card's right edge
		offer = {
			span: lines,
			top: under.bottom + 4 + window.scrollY,
			left:
				Math.max(box.left + 8, Math.min(under.right - 40, box.right - 24 - width)) + window.scrollX
		};
	}

	/** on a pull request the lines can be commented on too */
	const offers = $derived<('ask' | 'comment')[]>(threads?.review ? ['ask', 'comment'] : ['ask']);

	/** with `intent`, what the composer sends switches to it first. `fresh`: to a new chat */
	function acceptOffer(intent?: 'ask' | 'comment', fresh = false) {
		if (!offer || !threads) return;
		if (intent) threads.setIntent(intent);
		threads.select(offer.span, section, fresh);
		offer = null;
		window.getSelection()?.removeAllRanges();
	}
</script>

<svelte:document
	onselectionchange={() => {
		if (offer && window.getSelection()?.isCollapsed) offer = null;
	}}
	onpointerdown={(e) => {
		// lines dragged over have no selection to clear, so the offer goes on a click elsewhere
		if (offer && !(e.target as Element).closest('[data-offer]')) offer = null;
	}}
	onkeydown={(e) => {
		// before the ask layer's a and c, which only see a text selection
		if (!offer || e.metaKey || e.ctrlKey || e.altKey) return;
		if (e.key === 'Escape') offer = null;
		else if (e.key === 'a' || e.key === 'A')
			acceptOffer(threads?.review ? 'ask' : undefined, e.key === 'A');
		else if (e.key === 'c' && threads?.review) acceptOffer('comment');
		else return;
		e.preventDefault();
	}}
/>

<!-- the pointer handler only watches for text selections, the offer it shows is a button -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<section
	id={anchor ?? file.id}
	data-path={file.newPath}
	bind:this={root}
	style:height={near ? null : `${measured?.layout === layout ? measured.px : estimate}px`}
	class={[
		// floating, the header and the lines are boxes of their own, so the header keeps its
		// border and corners once it's stuck apart from the rest. It lets go with the lines'
		// rounded bottom still under it, the padding taken back by the lines: any less and
		// the corners would be cut, as it is it ends like a folded file
		floating
			? ['relative rounded-2xl shadow-card', open && 'pb-[var(--radius-2xl)]']
			: 'relative overflow-clip rounded-2xl border border-line bg-surface shadow-card',
		'page-column',
		layout === 'unified' && 'narrow',
		inSection ? 'scroll-mt-50' : floating ? 'scroll-mt-43' : 'scroll-mt-39',
		threads && 'ask',
		threads && !picked && 'unpicked'
	]}
	onpointerup={() => {
		// a selection is only final once the button is up
		if (threads && !drag) setTimeout(offerSelection);
	}}
>
	{#if near}
		<header
			bind:this={header}
			class={[
				// floating, square behind its rounded box so what scrolls under doesn't show at the
				// corners, and over the space above it once stuck, where its own lines would
				floating
					? 'bg-canvas shadow-[0_-1rem_0_var(--canvas)]'
					: ['bg-surface shadow-strip', open && 'border-b border-line'],
				// below the header and the sticky changes bar, and a guide step's title (48px)
				sticky && 'sticky z-10',
				sticky && (inSection ? 'top-46' : floating ? 'top-38' : 'top-34')
			]}
		>
			<div
				class={[
					'flex h-10 items-center gap-2.5 px-3 text-[13px]',
					floating && [
						'rounded-t-2xl border border-line bg-surface shadow-strip',
						!open && 'rounded-b-2xl'
					]
				]}
			>
				<Button
					variant="ghost"
					size="sm"
					icon
					class="-ml-1"
					aria-expanded={open}
					aria-label={open ? 'Collapse file' : 'Expand file'}
					onclick={toggle}
				>
					<svg
						viewBox="0 0 16 16"
						class={['size-3.5 transition-transform', !open && '-rotate-90']}
						fill="none"
						stroke="currentColor"
						stroke-width="1.5"
						stroke-linecap="round"
						stroke-linejoin="round"><path d="m4 6 4 4 4-4" /></svg
					>
				</Button>
				<StatusBadge status={file.status} />
				<span class="min-w-0 truncate font-mono text-[12.5px]">
					{#if file.status === 'renamed' || file.status === 'copied'}
						<span class="text-muted">{file.oldPath}</span>
						<span class="px-1 text-faint">→</span>
					{/if}
					<span class="text-muted">{path.dir}</span><span class="font-medium">{path.name}</span>
				</span>
				{#if file.changes?.formattingOnly}
					<span
						class="shrink-0 rounded-md bg-mod/10 px-1.5 py-0.5 text-[10.5px] font-medium text-mod"
						title="Only reformatted: the same code with different whitespace or line breaks"
						>formatting only</span
					>
				{/if}
				{#if only && hunks.length < file.hunks.length}
					<span
						class="shrink-0 text-[11px] text-faint tabular-nums"
						title="{hunks.length} of the file's {file.hunks.length} hunks are in this step"
						>{hunks.length}/{file.hunks.length}</span
					>
				{/if}
				{#if also.length}
					<span class="flex shrink-0 items-center gap-1 text-[11px] text-faint">
						also in
						{#each also as step (step.n)}<StepChip {...step} />{/each}
					</span>
				{/if}
				<span class="ml-auto flex shrink-0 items-center gap-3">
					{#if threads}
						<!-- a question about the whole file, the composer floats under this -->
						<Button
							id="ask-{anchor ?? file.id}"
							variant="ghost"
							size="sm"
							title="Ask AI about this whole file"
							onclick={() => threads.selectWhole(file.newPath, section, `ask-${anchor ?? file.id}`)}
							>Ask</Button
						>
					{/if}
					{#if headerThreads.length}
						<Button
							variant="ghost"
							size="sm"
							title="{headerThreads.length} {headerThreads.length === 1
								? 'question'
								: 'questions'} to AI in this file, open the first"
							onclick={() => threads?.openLens(headerThreads[0].id)}
						>
							<svg
								viewBox="0 0 16 16"
								class="size-3"
								fill="none"
								stroke="currentColor"
								stroke-width="1.5"
								stroke-linecap="round"
								stroke-linejoin="round"><path d="M3 3.5h10v7H7.5L4.5 13v-2.5H3z" /></svg
							>{headerThreads.length}
						</Button>
					{/if}
					{#if canShowWhole && open}
						{@const reading = showWhole && !wholeHere}
						<button
							type="button"
							class={[
								'grid size-6 place-items-center rounded-full hover:bg-subtle hover:text-fg',
								showWhole ? 'bg-subtle text-fg' : 'text-muted',
								reading && 'animate-pulse'
							]}
							aria-pressed={showWhole}
							aria-busy={reading}
							aria-label="Show the whole file"
							title={showWhole ? 'Show only the changed lines' : 'Show the whole file'}
							onclick={toggleWhole}
						>
							<!-- arrows apart to unfold the unchanged lines, together to fold them away -->
							<svg
								viewBox="0 0 16 16"
								class="size-3.5"
								fill="none"
								stroke="currentColor"
								stroke-width="1.5"
								stroke-linecap="round"
								stroke-linejoin="round"
								><path
									d={showWhole
										? 'M3 8h10M8 1.5v4M5.5 3 8 5.5 10.5 3M8 14.5v-4M5.5 13 8 10.5 10.5 13'
										: 'M3 8h10M8 5.5v-4M5.5 4 8 1.5 10.5 4M8 10.5v4M5.5 12 8 14.5 10.5 12'}
								/></svg
							>
						</button>
					{/if}
					{#if file.language}
						<span class="text-[11px] text-faint">{file.language}</span>
					{/if}
					<span class="font-mono text-[11px] tabular-nums">
						<span class="text-add">+{counts.additions}</span>
						<span class="text-del">−{counts.deletions}</span>
					</span>
					<ChangeBar additions={counts.additions} deletions={counts.deletions} />
					{#if href}
						<a
							{href}
							class="grid size-6 place-items-center rounded-full text-muted hover:bg-subtle hover:text-fg"
							aria-label="View file"
							title="View the file in the diff"
						>
							<!-- arrows out to the corners, the file opened up in the full diff -->
							<svg
								viewBox="0 0 16 16"
								class="size-3.5"
								fill="none"
								stroke="currentColor"
								stroke-width="1.5"
								stroke-linecap="round"
								stroke-linejoin="round"
								><path d="M9.5 2.5h4v4M13.5 2.5 9 7M6.5 13.5h-4v-4M2.5 13.5 7 9" /></svg
							>
						</a>
					{/if}
					{#if onreviewed}
						<label class="flex h-6 cursor-pointer items-center gap-1.5 text-[11.5px] text-muted">
							<input
								type="checkbox"
								class="size-3.5 accent-add"
								checked={reviewed}
								onchange={(e) => {
									const next = e.currentTarget.checked;
									keepHeader(() => onreviewed(next));
								}}
							/>
							Reviewed
						</label>
					{/if}
				</span>
			</div>
		</header>

		{#if open}
			<div
				class={[
					floating &&
						'-mb-[var(--radius-2xl)] overflow-clip rounded-b-2xl border border-t-0 border-line bg-surface'
				]}
			>
				{#if file.binary}
					<p class="px-4 py-6 text-center text-xs text-muted">Binary file not shown</p>
				{:else if hunks.length === 0}
					<p class="px-4 py-6 text-center text-xs text-muted">No content changes</p>
				{:else}
					{#if wholeHere && !gaps}
						<p class="border-b border-line px-4 py-2 text-xs text-muted">
							{wholeHere.error ??
								'The file changed since the diff was read, reload to see it whole'}
						</p>
					{/if}
					{#each hunks as hunk, h (hunk.id)}
						{@const lead = gaps?.before[h] ?? []}
						{@render gap(lead)}
						{#each notes.filter((n) => n.hunk === hunk.id) as note, n (n)}
							<div
								class={[
									'flex gap-2.5 border-l-2 border-accent bg-accent/6 px-4 py-2.5 text-[12.5px] leading-relaxed',
									(h > 0 || lead.length > 0) && 'border-t border-t-line'
								]}
							>
								<svg
									viewBox="0 0 16 16"
									class="mt-0.5 size-3.5 shrink-0 text-accent"
									fill="none"
									stroke="currentColor"
									stroke-width="1.5"
									stroke-linecap="round"
									><circle cx="8" cy="8" r="6" /><path d="M8 7.5v3.5M8 5v.01" /></svg
								>
								<p class="whitespace-pre-wrap">{note.text}</p>
							</div>
						{/each}
						{#if gaps}
							<!-- the whole file reads on unbroken, its numbers already say where a hunk
					     starts; left only for jumping to the hunk -->
							<div data-hunk-top={hunk.id}></div>
						{:else}
							<div
								class={[
									'flex h-7 items-center bg-subtle font-mono text-[11.5px] text-muted',
									h > 0 && 'border-t border-line'
								]}
								data-hunk-top={hunk.id}
							>
								<span
									class={[
										'whitespace-pre text-accent/80',
										layout === 'split' ? 'pl-[4.25rem]' : 'pl-[7.25rem]'
									]}>@@ -{hunk.oldStart},{hunk.oldLines} +{hunk.newStart},{hunk.newLines} @@</span
								>
								{#if hunk.section}
									<span class="truncate pr-6 pl-3 whitespace-pre">{hunk.section.trim()}</span>
								{/if}
							</div>
						{/if}
						{#if layout === 'split'}
							<!-- long lines wrap so both sides of a row stay aligned -->
							<div class="twinkleplop font-mono text-[12.5px] leading-5">
								{#each chunk(splitRows(hunk), BLOCK) as rows, b (b)}
									<LazyBlock
										estimate={rows.length * ROW}
										lazy={virtualize && !(revealing?.hunk === hunk.id && revealing.block === b)}
									>
										{#each rows as row, i (i)}
											<div class="grid grid-cols-2">
												{@render cell(hunk, row.left, 'old')}
												{@render cell(hunk, row.right, 'new')}
											</div>
										{/each}
									</LazyBlock>
								{/each}
							</div>
						{:else}
							<div class="twinkleplop overflow-x-auto font-mono text-[12.5px] leading-5">
								<!-- gutter (6rem), left padding (0.75rem), right padding (2rem) and the
						     question marker's slot (0.875rem) around the code -->
								<div
									class="w-max min-w-full"
									style:min-width="max(100%, calc({widths.get(hunk.id)}ch + 9.625rem))"
								>
									{#each chunk(hunk.lines, BLOCK) as lines, b (b)}
										<LazyBlock
											estimate={lines.length * ROW}
											lazy={virtualize && !(revealing?.hunk === hunk.id && revealing.block === b)}
										>
											{#each lines as line, i (i)}
												{@const index = b * BLOCK + i}
												{@const on = isPicked(hunk.id, index, line)}
												<div
													class={[
														'row flex',
														line.kind,
														tinted(line) && 'tinted',
														line.reformatted && 'reformatted',
														on && 'picked',
														!on && isAdded(hunk.id, index, line) && 'added',
														cursor?.hunk === hunk.id && cursor.head === index && 'cursor'
													]}
													title={line.reformatted ? REFORMATTED : undefined}
													data-hunk={hunk.id}
													data-index={index}
												>
													<!-- svelte-ignore a11y_no_static_element_interactions -->
													<span
														class="gutter sticky left-0 flex w-24 shrink-0 text-right text-[11px] text-faint tabular-nums select-none"
														title={threads ? PICK : undefined}
														onpointerdown={(e) => pick(e, hunk.id, index)}
													>
														{@render reviewMark(reviewMarks.get(`${hunk.id}:${index}`))}
														{@render draftMark(`${hunk.id}:${index}`)}
														<span class="w-12 pr-2">{line.old ?? ''}</span>
														<span class="w-12 pr-2">{line.new ?? ''}</span>
													</span>
													<span class="text pr-8 pl-3 whitespace-pre" {@attach highlight}
														>{@render code(line)}</span
													>
													<!-- pinned to the visible right edge while the hunk scrolls sideways -->
													{@render slot(
														marks.get(`${hunk.id}:${index}`),
														on,
														'sticky right-0 ml-auto'
													)}
												</div>
											{/each}
										</LazyBlock>
									{/each}
								</div>
							</div>
						{/if}
					{/each}
					{@render gap(gaps?.after ?? [])}
				{/if}
				{#if unplaced.length && !only}
					<UnplacedThreads threads={unplaced} {reply} />
				{/if}
			</div>
		{/if}

		{#if reviewOpen}
			<ReviewCard
				threads={reviewOpen.threads.map((t) => review.find((r) => r.id === t.id) ?? t)}
				at={reviewOpen.at}
				onclose={() => (reviewOpen = null)}
				{reply}
			/>
		{/if}

		{#if offer}
			<!-- on a pull request, to comment as well -->
			<div
				data-offer
				popover="manual"
				{@attach (el) => {
					el.showPopover();
					return () => el.hidePopover();
				}}
				class="absolute flex gap-1"
				style:top="{offer.top}px"
				style:left="{offer.left}px"
			>
				{#each offers as intent (intent)}
					<button
						type="button"
						class="flex h-[26px] items-center gap-1.5 rounded-full border border-line bg-surface pr-2 pl-2.5 text-[12px] font-medium text-fg shadow-float hover:border-muted"
						onpointerdown={(e) => e.preventDefault()}
						title={intent === 'ask' ? '⇧ for a new chat' : undefined}
						onclick={(e) => acceptOffer(threads?.review ? intent : undefined, e.shiftKey)}
					>
						{intent === 'ask' ? 'Ask AI' : 'Comment'}
						<kbd class="font-mono text-[10.5px] font-normal text-faint"
							>{intent === 'ask' ? 'a' : 'c'}</kbd
						>
					</button>
				{/each}
			</div>
		{/if}
	{/if}
</section>

<!-- a question's marker: a line down the right edge of its lines, and on the first
     one a dot that peeks at the answer and opens it. Picked lines show where it'll go -->
{#snippet slot(mark: Mark | undefined, picking: boolean, place: string)}
	{#if threads}
		<span
			class={[
				'mk w-3.5 shrink-0 self-stretch',
				place,
				mark && ['on', `s-${mark.status}`, mark.first && 'first', mark.last && 'last'],
				picking && !mark && 'pick'
			]}
		>
			{#if mark?.dot}
				{@const dot = mark.dot}
				<button
					type="button"
					class={['dot', `s-${mark.status}`]}
					aria-label="Open the question about {dot.anchor.label}"
					onpointerenter={(e) => peekAt(e, dot)}
					onpointerleave={(e) => peekAt(e, null)}
					onclick={() => threads.openLens(dot.id)}
				></button>
			{/if}
		</span>
	{/if}
{/snippet}

<!-- a review thread is a count of its comments on its last line. The lines it covers
     show as a hairline down the gutter's edge while its card is open -->
{#snippet reviewMark(mark: ReviewMark | undefined)}
	{#if mark}
		{#if mark.ids.some((id) => openIds.has(id))}
			<span class={['rv', mark.first && 'first', mark.last && 'last']}></span>
		{/if}
		{#if mark.threads.length}
			{@const comments = mark.threads.reduce((n, t) => n + t.comments.length, 0)}
			{@const pending = mark.threads.some((t) => t.comments.some((c) => c.pending))}
			{@const label = `${comments} ${comments === 1 ? 'comment' : 'comments'} on GitHub${pending ? ', some pending in your review' : ''}`}
			<button
				type="button"
				class={[
					'rv-open',
					pending && 'pending',
					mark.threads.every((t) => t.isResolved) && 'resolved',
					mark.threads.some((t) => openIds.has(t.id)) && 'open'
				]}
				aria-label={label}
				title={label}
				data-review={mark.threads.map((t) => t.id).join(' ')}
				onpointerdown={(e) => e.stopPropagation()}
				onclick={(e) =>
					(reviewOpen = {
						threads: mark.threads,
						at: (e.currentTarget as HTMLElement).getBoundingClientRect()
					})}>{comments > 9 ? '9+' : comments}</button
			>
		{/if}
	{/if}
{/snippet}

<!-- your comment put away unsent, after a review thread's count on the same line -->
{#snippet draftMark(key: string)}
	{@const draft = draftMarks.get(key)}
	{#if draft && threads}
		{@const text = draft.text.trim().split('\n')[0]}
		<button
			type="button"
			class={['draft-open', reviewMarks.get(key)?.threads.length && 'beside']}
			aria-label="Your comment, not sent: {text}"
			title="Not sent: {text}"
			onpointerdown={(e) => e.stopPropagation()}
			onclick={() => threads.reopen(draft)}>Draft</button
		>
	{/if}
{/snippet}

{#snippet code(line: DiffLine)}
	{@html line.html}{#if line.noNewline}<span
			class="ml-2 font-sans text-[10px] text-faint select-none"
			title="No newline at end of file">no newline</span
		>{/if}
{/snippet}

<!-- unchanged lines the diff leaves out, shown with the whole file. Not in any hunk,
     so there's nothing to pick or ask about in them -->
{#snippet gap(lines: DiffLine[])}
	{#if lines.length}
		<div
			class={[
				'twinkleplop font-mono text-[12.5px] leading-5',
				layout === 'unified' && 'overflow-x-auto'
			]}
		>
			<div
				class={[layout === 'unified' && 'w-max min-w-full']}
				style:min-width={layout === 'unified'
					? `max(100%, calc(${widest(lines)}ch + 9.625rem))`
					: undefined}
			>
				{#each chunk(lines, BLOCK) as rows, b (b)}
					<LazyBlock estimate={rows.length * ROW} lazy={virtualize}>
						{#each rows as line (line.new)}
							{#if layout === 'split'}
								<div class="grid grid-cols-2">
									{@render gapCell(line, 'old')}
									{@render gapCell(line, 'new')}
								</div>
							{:else}
								<div class="flex">
									<span
										class="sticky left-0 flex w-24 shrink-0 border-r border-line bg-surface text-right text-[11px] text-faint tabular-nums select-none"
									>
										<span class="w-12 pr-2">{line.old}</span>
										<span class="w-12 pr-2">{line.new}</span>
									</span>
									<span class="pr-8 pl-3 whitespace-pre">{@render code(line)}</span>
								</div>
							{/if}
						{/each}
					</LazyBlock>
				{/each}
			</div>
		</div>
	{/if}
{/snippet}

{#snippet gapCell(line: DiffLine, side: Side)}
	<div class={['flex min-w-0', side === 'old' && 'split-old']}>
		<span
			class="w-12 shrink-0 border-r border-line bg-surface pr-2 text-right text-[11px] text-faint tabular-nums select-none"
			>{line[side]}</span
		>
		<span class="min-w-0 flex-1 pr-4 pl-3 break-all whitespace-pre-wrap">{@render code(line)}</span>
	</div>
{/snippet}

{#snippet cell(hunk: Hunk, line: DiffLine | null, side: Side)}
	{#if line}
		{@const index = lineIndex.get(line) ?? 0}
		{@const on = isPicked(hunk.id, index, line, side)}
		<div
			class={[
				'row flex min-w-0',
				line.kind,
				tinted(line) && 'tinted',
				line.reformatted && 'reformatted',
				side === 'old' && 'split-old',
				on && 'picked',
				!on && isAdded(hunk.id, index, line, side) && 'added',
				cursor?.hunk === hunk.id &&
					cursor.head === index &&
					(cursor.side ?? 'new') === side &&
					'cursor'
			]}
			title={line.reformatted ? REFORMATTED : undefined}
			data-hunk={hunk.id}
			data-index={index}
			data-side={side}
		>
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<span
				class="gutter relative w-12 shrink-0 pr-2 text-right text-[11px] text-faint tabular-nums select-none"
				title={threads ? PICK : undefined}
				onpointerdown={(e) => pick(e, hunk.id, index, side)}
				>{@render reviewMark(reviewMarks.get(`${hunk.id}:${index}:${side}`))}{@render draftMark(
					`${hunk.id}:${index}:${side}`
				)}{side === 'old' ? line.old : line.new}</span
			>
			<span class="text min-w-0 flex-1 pr-4 pl-3 break-all whitespace-pre-wrap" {@attach highlight}
				>{@render code(line)}</span
			>
			<!-- on the edge of the side the question was asked on -->
			{@render slot(marks.get(`${hunk.id}:${index}:${side}`), on, 'relative')}
		</div>
	{:else}
		<!-- no counterpart on this side -->
		<div class={['filler', side === 'old' && 'split-old']}></div>
	{/if}
{/snippet}

<style>
	/* the gutter says a line was added or removed, with a bar against the code: solid
	   when added, dashed when removed, so it tells apart without the colour. The code
	   itself stays on the surface so the changed tokens are the only colour in it, and
	   only a line with no tokens marked gets a faint tint */
	.gutter {
		background: var(--surface);
		border-right: 1px solid var(--line);
	}

	.row.add {
		--hue: var(--add);
		--gutter-bg: var(--add-gutter);
		--number: var(--add-number);
		--row-bg: var(--add-bg);
	}
	.row.del {
		--hue: var(--del);
		--gutter-bg: var(--del-gutter);
		--number: var(--del-number);
		--row-bg: var(--del-bg);
	}
	.row:is(.add, .del) .gutter {
		background: var(--gutter-bg);
		color: var(--number);
	}
	.row:is(.add, .del) .gutter::after {
		content: '';
		position: absolute;
		top: 0;
		bottom: 0;
		right: -1px;
		width: 3px;
		background: var(--hue);
	}
	.row.del .gutter::after {
		background: repeating-linear-gradient(var(--hue) 0 1px, transparent 1px 2px);
	}
	.row.tinted {
		background: var(--row-bg);
	}

	/* the pieces of a line that are actually new */
	.row.add :global(.novel) {
		background: var(--add-novel);
		border-radius: calc(var(--radius-sm) - 1px);
	}
	.row.del :global(.novel) {
		background: var(--del-novel);
		border-radius: calc(var(--radius-sm) - 1px);
	}

	/* changed according to git, but nothing new: re-indented or re-wrapped, so a
	   quieter gutter with no bar */
	.row.reformatted.add {
		--gutter-bg: var(--add-quiet);
	}
	.row.reformatted.del {
		--gutter-bg: var(--del-quiet);
	}
	.row.reformatted .gutter::after {
		display: none;
	}
	.row.reformatted .text {
		opacity: 0.5;
	}

	/* asking the agent, drawn in ink: line numbers pick lines. Hovering them darkens the
	   gutter a step in its own colour, below a pick and the cursor, and shows faintly
	   where the question's marker will go. Only on the numbers, a press on the code
	   selects text instead */
	.ask .gutter {
		cursor: pointer;
	}
	@media (hover: hover) and (pointer: fine) {
		.unpicked .gutter:hover {
			background: color-mix(in oklab, var(--fg) 4%, var(--surface));
			color: var(--muted);
		}
		.unpicked .row:is(.add, .del) .gutter:hover {
			background: color-mix(in oklab, var(--fg) 4%, var(--gutter-bg));
			color: var(--number);
		}
		.unpicked .row:has(.gutter:hover) .mk:not(.on)::before {
			background: var(--dots);
			opacity: 0.5;
		}
	}
	/* over whatever colour the line has, added, removed or reformatted */
	.row.picked {
		box-shadow: inset 0 0 0 100vmax var(--ink-wash);
	}
	.row.picked .gutter {
		background: color-mix(in oklab, var(--fg) 10%, var(--surface));
		color: var(--fg);
	}
	/* a darker shade of its own colour, so added and removed still tell apart */
	.row.picked:is(.add, .del) .gutter {
		background: color-mix(in oklab, var(--fg) 8%, var(--gutter-bg));
	}
	/* in the panel's chat, waiting to be asked about: the pick's gutter without its wash */
	.row.added .gutter {
		background: color-mix(in oklab, var(--fg) 10%, var(--surface));
		color: var(--fg);
	}
	.row.added:is(.add, .del) .gutter {
		background: color-mix(in oklab, var(--fg) 8%, var(--gutter-bg));
	}
	/* the keyboard cursor's line, on top of the pick's wash: a darker gutter with a
	   hairline down its left edge */
	.row.cursor .gutter {
		box-shadow: inset 1px 0 0 var(--fg);
		background: color-mix(in oklab, var(--fg) 16%, var(--surface));
		color: var(--fg);
	}
	.row.cursor:is(.add, .del) .gutter {
		background: color-mix(in oklab, var(--fg) 14%, var(--gutter-bg));
	}
	[data-index] {
		/* the keyboard cursor scrolls rows into view clear of the sticky bars */
		scroll-margin: 194px 0 40px;
	}

	/* a question's marker down the right edge of its lines */
	.mk {
		position: relative;
	}
	.mk.sticky {
		position: sticky;
	}
	.mk::before {
		content: '';
		position: absolute;
		top: 0;
		bottom: 0;
		right: 5px;
		width: 2px;
	}
	.mk.first::before {
		top: 3px;
		border-radius: 1px 1px 0 0;
	}
	.mk.last::before {
		bottom: 3px;
		border-radius: 0 0 1px 1px;
	}
	.mk.on::before {
		background: var(--ink-mark);
	}
	.mk.on.s-seen::before {
		background: var(--ink-mark-seen);
	}
	.mk.on.s-error::before {
		background: color-mix(in oklab, var(--del) 60%, transparent);
	}
	/* answering: a highlight runs down the line */
	.mk.on.s-live::before {
		background:
			linear-gradient(to bottom, transparent, var(--ink) 50%, transparent) 0 0 / 100% 40px repeat-y,
			var(--ink-mark-seen);
		animation: run 1.1s linear infinite;
	}
	@keyframes run {
		to {
			background-position:
				0 40px,
				0 0;
		}
	}
	/* dots on a 5px beat, four to a 20px row, so they run on unbroken from row to row */
	.mk {
		--dots: repeating-linear-gradient(to bottom, var(--ink-soft) 0 2px, transparent 2px 5px);
	}
	.mk.pick::before {
		background: var(--dots);
	}
	.dot {
		position: absolute;
		top: 2px;
		right: -2px;
		z-index: 2;
		display: grid;
		place-items: center;
		width: 16px;
		height: 16px;
		cursor: pointer;
	}
	.dot::after {
		content: '';
		box-sizing: border-box;
		width: 8px;
		height: 8px;
		border-radius: 99px;
		background: var(--ink);
		box-shadow: 0 0 0 2px var(--surface);
		transition: transform 0.12s;
	}
	.dot.s-seen::after {
		background: var(--surface);
		border: 2px solid var(--ink-mark);
	}
	.dot.s-live::after {
		animation: pulse 1.2s ease-in-out infinite;
	}
	.dot.s-error::after {
		background: var(--del);
	}
	.dot:hover::after {
		transform: scale(1.35);
	}
	@keyframes pulse {
		50% {
			box-shadow:
				0 0 0 2px var(--surface),
				0 0 0 5px var(--ink-soft);
		}
	}

	/* a pull request's review threads: a count on the thread's last line in a small
	   speech bubble, its squared lower-left corner the tail. A translucent fill, so it
	   sits on any row's colour. Yours not posted yet carry a dot, like an unread badge,
	   and a resolved one is just an outline. The covered lines show as a hairline only
	   while the thread is open */
	.rv {
		position: absolute;
		top: 0;
		bottom: 0;
		left: 3px;
		width: 1px;
		background: var(--ink-mark-seen);
	}
	.rv.first {
		top: 4px;
	}
	.rv.last {
		bottom: 4px;
	}
	.rv-open {
		position: absolute;
		top: 3px;
		left: 4px;
		z-index: 2;
		min-width: 15px;
		height: 14px;
		padding: 0 4px;
		border-radius: 5px 5px 5px 1.5px;
		background: color-mix(in oklab, var(--fg) 10%, transparent);
		font: 600 9.5px/14px var(--font-sans);
		font-variant-numeric: tabular-nums;
		letter-spacing: -0.01em;
		text-align: center;
		color: var(--muted);
		cursor: pointer;
		transition:
			background-color 0.15s ease,
			color 0.15s ease,
			transform 0.1s ease-out;
	}
	.rv-open.pending::after {
		content: '';
		position: absolute;
		top: -2px;
		right: -2px;
		width: 5px;
		height: 5px;
		border-radius: 99px;
		background: var(--ink);
		box-shadow: 0 0 0 1.5px var(--gutter-bg, var(--surface));
	}
	.rv-open.resolved {
		background: transparent;
		box-shadow: inset 0 0 0 1px color-mix(in oklab, var(--fg) 14%, transparent);
		color: var(--faint);
	}
	.rv-open:active {
		transform: scale(0.94);
	}
	@media (hover: hover) and (pointer: fine) {
		.rv-open:hover {
			background: color-mix(in oklab, var(--fg) 18%, transparent);
			color: var(--fg);
		}
	}
	.rv-open.open {
		background: color-mix(in oklab, var(--fg) 18%, transparent);
		color: var(--fg);
	}

	.draft-open {
		position: absolute;
		top: 3px;
		left: 4px;
		z-index: 2;
		height: 14px;
		padding: 0 3px;
		border-radius: 5px 5px 5px 1.5px;
		box-shadow: inset 0 0 0 1px color-mix(in oklab, var(--fg) 30%, transparent);
		background: var(--gutter-bg, var(--surface));
		font: 600 9px/14px var(--font-sans);
		color: var(--muted);
	}
	.draft-open.beside {
		left: 24px;
	}
	.draft-open:active {
		transform: scale(0.94);
	}
	@media (hover: hover) and (pointer: fine) {
		.draft-open:hover {
			color: var(--fg);
			box-shadow: inset 0 0 0 1px color-mix(in oklab, var(--fg) 55%, transparent);
		}
	}

	/* split layout */
	.split-old {
		border-right: 1px solid var(--line);
	}
	.filler {
		/* a 10px tile that repeats seamlessly, rows are multiples of 20px high so the
		   stripes of stacked empty cells join up instead of restarting at each row */
		background-image: linear-gradient(
			-45deg,
			var(--subtle) 12.5%,
			var(--surface) 12.5% 50%,
			var(--subtle) 50% 62.5%,
			var(--surface) 62.5%
		);
		background-size: 10px 10px;
	}
</style>
