<script lang="ts">
	import type { Anchor } from '$lib/ask/types';
	import LinesChip from '../ask/LinesChip.svelte';

	interface Props {
		/** the message rendered, markdown as typed. Raw HTML in it stays text */
		html?: string;
		/** the lines and files it was sent with, from the diff */
		context?: Anchor[];
		/** shows them in the diff */
		onjump?: (anchor: Anchor) => void;
		/** the conversation's first, nothing above it to keep apart from */
		first?: boolean;
	}

	let { html, context = [], onjump, first = false }: Props = $props();
</script>

<div class={['ml-auto flex w-fit max-w-[85%] flex-col items-end gap-1.5', !first && 'mt-[26px]']}>
	{#each context as anchor, n (n)}
		<LinesChip {anchor} {onjump} />
	{/each}
	{#if html}
		<div
			class="prose rounded-[calc(var(--radius)*1.25)] bg-subtle px-3 py-2 text-[13px] leading-normal break-words"
		>
			{@html html}
		</div>
	{/if}
</div>
