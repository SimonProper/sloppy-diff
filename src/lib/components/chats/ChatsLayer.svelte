<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import { Action, actions } from '$lib/actions/actions.svelte';
	import { replaceState } from '$app/navigation';
	import { page } from '$app/state';
	import { moveCursor, selectedSpan, span, startCursor, switchSide } from '$lib/chats/rows';
	import type { Threads } from '$lib/chats/threads.svelte';
	import type { DiffFile } from '$lib/diff/types';
	import type { Guide } from '$lib/guide/types';
	import CommentComposer from './CommentComposer.svelte';
	import ChatsLens from './ChatsLens.svelte';
	import ChatsPeek from './ChatsPeek.svelte';

	interface Props {
		threads: Threads;
		files: DiffFile[];
		/** the guide being read, when the guide view is open */
		guide?: Guide | null;
	}

	let { threads, files, guide }: Props = $props();

	/** The guide section a hunk is read in, sent along as context for the question. */
	const sectionOf = (hunk: string) => guide?.sections.find((s) => s.hunks.includes(hunk))?.id;

	// a, c, q, and picking lines from the keyboard, also while the panel is docked. The
	// panel and the lens handle their own keys. ⇧A and ⇧↵ take the lines to a new chat
	/** the keyboard pick goes to a new chat, it was started with ⇧A */
	let fresh = false;

	/** Asks about the lines selected, or starts picking them from the keyboard. */
	function pick(intent: 'ask' | 'comment', inNew: boolean) {
		// on a pull request, a asks the agent and c comments
		if (threads.review) threads.setIntent(intent);
		fresh = inNew;
		const selected = selectedSpan(document.querySelector('main') ?? undefined);
		if (selected) {
			threads.select(selected.span, sectionOf(selected.span.hunk), fresh);
			window.getSelection()?.removeAllRanges();
		} else {
			threads.cursor = startCursor();
		}
	}
	const Ask = new Action({
		id: 'chats.ask',
		title: 'Ask about these lines',
		shortcut: { keys: ['a'] },
		when: () => !threads.cursor,
		run: () => pick('ask', false)
	});
	const AskInNew = new Action({
		id: 'chats.ask-new',
		title: 'Ask about these lines in a new chat',
		shortcut: { keys: ['Shift+A'] },
		when: () => !threads.cursor,
		run: () => pick('ask', true)
	});
	const Comment = new Action({
		id: 'chats.comment',
		title: 'Comment on these lines',
		shortcut: { keys: ['c'] },
		when: () => !threads.cursor && !!threads.review,
		run: () => pick('comment', false)
	});
	const TogglePanel = new Action({
		id: 'chats.toggle',
		title: () => (threads.panel ? 'Close the questions' : 'Show the questions'),
		shortcut: { keys: ['q'] },
		when: () => !threads.cursor,
		run: () => (threads.panel ? threads.close() : threads.show())
	});
	// esc puts away one thing at a time: the comment being written, the draft, then the panel
	const Dismiss = new Action({
		id: 'chats.dismiss',
		title: 'Put the question away',
		shortcut: { keys: ['Escape'] },
		when: () => !threads.cursor && (threads.composing || !!threads.draft || threads.panel),
		run: () => {
			if (threads.composing) threads.composing = false;
			else if (threads.draft) threads.putAway();
			else threads.close();
		}
	});

	// picking lines: the arrows move and stretch the pick, ↵ asks about it, esc stops
	const picking = () => !!threads.cursor;
	const moveBy = (by: 1 | -1, extend: boolean) => () => {
		if (threads.cursor) threads.cursor = moveCursor(threads.cursor, by, extend);
	};
	const choose = (inNew: boolean) => () => {
		const cursor = threads.cursor;
		if (!cursor) return;
		threads.select(
			span(cursor.hunk, cursor.anchor, cursor.head, cursor.side),
			sectionOf(cursor.hunk),
			fresh || inNew
		);
	};
	const Picking = [
		new Action({
			id: 'chats.pick-down',
			title: 'Next line',
			shortcut: { keys: ['ArrowDown'] },
			when: picking,
			run: moveBy(1, false)
		}),
		new Action({
			id: 'chats.pick-up',
			title: 'Previous line',
			shortcut: { keys: ['ArrowUp'] },
			when: picking,
			run: moveBy(-1, false)
		}),
		new Action({
			id: 'chats.pick-stretch-down',
			title: 'Take in the next line',
			shortcut: { keys: ['Shift+ArrowDown'] },
			when: picking,
			run: moveBy(1, true)
		}),
		new Action({
			id: 'chats.pick-stretch-up',
			title: 'Take in the previous line',
			shortcut: { keys: ['Shift+ArrowUp'] },
			when: picking,
			run: moveBy(-1, true)
		}),
		new Action({
			id: 'chats.pick-side',
			title: 'The other side',
			shortcut: { keys: ['ArrowLeft', 'ArrowRight'] },
			when: picking,
			run: () => threads.cursor && (threads.cursor = switchSide(threads.cursor))
		}),
		new Action({
			id: 'chats.pick-ask',
			title: 'Ask about the lines picked',
			shortcut: { keys: ['Enter'] },
			when: picking,
			run: choose(false)
		}),
		new Action({
			id: 'chats.pick-ask-new',
			title: 'Ask about the lines picked in a new chat',
			shortcut: { keys: ['Shift+Enter'] },
			when: picking,
			run: choose(true)
		}),
		new Action({
			id: 'chats.pick-stop',
			title: 'Stop picking lines',
			shortcut: { keys: ['Escape'] },
			when: picking,
			run: () => (threads.cursor = null)
		})
	];
	onMount(actions.attach([Ask, AskInNew, Comment, TogglePanel, Dismiss, ...Picking]));

	// ?ask=<id> while the panel is open on a chat, ?ask on its list, so a reload or a link
	// opens it again
	let restored = false;
	$effect(() => {
		const open = threads.panel ? (threads.open ?? '') : null;
		untrack(() => {
			if (!restored) {
				restored = true;
				const asked = page.url.searchParams.get('ask');
				if (asked) threads.openLens(asked);
				else if (asked === '') threads.show();
				// the first run can be the page's first mount, before the router has started,
				// where replaceState throws and leaves SvelteKit to mount every later page
				// beside this one. A stale ?ask= stays until the lens next opens or closes
				return;
			}
			if ((page.url.searchParams.get('ask') ?? null) === open) return;
			const url = new URL(page.url);
			if (open) url.searchParams.set('ask', open);
			else url.searchParams.delete('ask');
			replaceState(url, page.state);
		});
	});

	// a chat that's gone, deleted or from another diff, goes back to the list
	$effect(() => {
		if (threads.open && !threads.get(threads.open)) threads.back();
	});
</script>

{#if threads.cursor}
	<!-- picking lines from the keyboard, what the keys do meanwhile -->
	<div
		class="pointer-events-none fixed bottom-4 left-1/2 z-30 flex -translate-x-1/2 items-center gap-3 rounded-[calc(var(--radius)*1.25)] border border-line bg-surface px-3 py-2 text-[12px] whitespace-nowrap text-muted shadow-float"
		role="status"
	>
		<span><kbd>↑</kbd><kbd>↓</kbd> line</span>
		<span><kbd>⇧</kbd><kbd>↑</kbd><kbd>↓</kbd> more lines</span>
		{#if threads.cursor.side}<span><kbd>←</kbd><kbd>→</kbd> other side</span>{/if}
		<span><kbd>↵</kbd> {threads.review && threads.intent === 'comment' ? 'comment' : 'ask'}</span>
		{#if !(threads.review && threads.intent === 'comment')}<span
				><kbd>⇧</kbd><kbd>↵</kbd> new chat</span
			>{/if}
		<span><kbd>esc</kbd> cancel</span>
	</div>
{/if}

<CommentComposer {threads} {files} {guide} />
<ChatsPeek {threads} />
<!-- the lens over the whole page. Docked, the page places it in its layout -->
<ChatsLens {threads} {files} {guide} />

<style>
	kbd {
		margin-right: 2px;
		font: 10.5px var(--font-mono);
		color: var(--fg);
	}
</style>
