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
		/** images sent with it, as URLs */
		images?: string[];
	}

	let { html, context = [], onjump, first = false, images = [] }: Props = $props();
</script>

<div class={['ml-auto flex w-fit max-w-[85%] flex-col items-end gap-1.5', !first && 'mt-[26px]']}>
	{#each context as anchor, n (n)}
		<LinesChip {anchor} {onjump} />
	{/each}
	{#if images.length}
		<div class="flex flex-wrap justify-end gap-1.5">
			{#each images as url, n (n)}
				<img
					src={url}
					alt="Sent"
					class="max-h-40 max-w-full rounded-[calc(var(--radius)*1.25)] border border-line"
				/>
			{/each}
		</div>
	{/if}
	{#if html}
		<div
			class="prose rounded-[calc(var(--radius)*1.25)] bg-subtle px-3 py-2 text-[13px] leading-normal break-words"
		>
			{@html html}
		</div>
	{/if}
</div>
