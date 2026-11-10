<script lang="ts">
	import Icon from '$lib/components/Icon.svelte';
	import { onMount, tick, untrack } from 'svelte';
	import { Action, actions } from '$lib/actions/actions.svelte';
	import Button from './Button.svelte';
	import { clearCurrent, find, search, show, type Match } from '$lib/find.svelte';

	let input = $state<HTMLInputElement>();
	let matches = $state.raw<Match[]>([]);
	let at = $state(-1);

	// searched again as you type and as the diffs change, from the first match in the
	// files on screen onwards, as the browser's find does
	$effect(() => {
		void find.sources;
		const query = find.open ? find.query : '';
		matches = query ? search(query) : [];
		clearCurrent();
		untrack(() => {
			const first = matches.findIndex((m) => m.source.el.getBoundingClientRect().bottom > 0);
			go(Math.max(0, first));
		});
	});

	function go(index: number) {
		at = matches.length ? index : -1;
		if (matches[at]) show(matches[at]);
	}

	const step = (by: number) => go((at + by + matches.length) % matches.length);

	function close() {
		find.open = false;
		clearCurrent();
	}

	const Find = new Action({
		id: 'find.open',
		title: 'Find in the diff',
		shortcut: { keys: ['Mod+F'] },
		// pressed again, it's the browser's own find, for what isn't code
		when: () => document.activeElement !== input,
		run: async () => {
			find.open = true;
			await tick();
			input?.focus();
			input?.select();
		}
	});
	onMount(actions.attach([Find]));

	// the bar's own, bound while it's open
	const FindNext = new Action({
		id: 'find.next',
		title: 'Next match',
		shortcut: { keys: ['Mod+G'] },
		when: () => matches.length > 0,
		run: () => step(1)
	});
	const FindPrevious = new Action({
		id: 'find.previous',
		title: 'Previous match',
		shortcut: { keys: ['Mod+Shift+G'] },
		when: () => matches.length > 0,
		run: () => step(-1)
	});
	const CloseFind = new Action({
		id: 'find.close',
		title: 'Close',
		shortcut: { keys: ['Escape'] },
		run: close
	});

	function onfieldkeydown(event: KeyboardEvent) {
		if (event.key === 'Enter') {
			event.preventDefault();
			step(event.shiftKey ? -1 : 1);
		} else if (event.key === 'Escape') {
			// nothing else on the page closes for it
			event.stopPropagation();
			close();
		}
	}
</script>

{#if find.open}
	<div
		class="absolute top-full right-0 z-20 mt-2 flex h-9 items-center gap-0.5 rounded-full border border-line bg-surface pr-1 pl-3.5 shadow-float"
	>
		<input
			bind:this={input}
			bind:value={find.query}
			onkeydown={onfieldkeydown}
			placeholder="Find in the diffs"
			aria-label="Find in the diffs"
			spellcheck="false"
			class="w-52 bg-transparent text-[12.5px] text-fg outline-none placeholder:text-faint"
		/>
		<span class="mr-1 min-w-16 text-right text-[11px] text-faint tabular-nums" aria-live="polite">
			{#if find.query}{matches.length ? `${at + 1} of ${matches.length}` : 'No results'}{/if}
		</span>
		<Button action={FindPrevious} variant="ghost" size="sm" icon>
			<Icon name="chevron-up" />
		</Button>
		<Button action={FindNext} variant="ghost" size="sm" icon>
			<Icon name="chevron-down" />
		</Button>
		<Button action={CloseFind} variant="ghost" size="sm" icon>
			<Icon name="close" />
		</Button>
	</div>
{/if}

<style>
	/* what's found, the one it's on stronger. Here rather than in layout.css, whose optimizer
	   doesn't know highlights and warns on every build */
	:global(::highlight(find)) {
		background: color-mix(in oklab, var(--mod) 30%, transparent);
	}
	:global(::highlight(find-current)) {
		background: color-mix(in oklab, var(--mod) 70%, transparent);
	}
</style>
