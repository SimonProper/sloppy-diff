<script lang="ts">
	import type { Anchor } from '$lib/diff/span';
	import LinesChip from './LinesChip.svelte';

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
		/** when it was sent, in ms: it eases in from then, carrying on where it was if drawn anew */
		at?: number;
	}

	let { html, context = [], onjump, first = false, images = [], at }: Props = $props();
	// read as it's drawn, or as its time comes: history from before is past its fade already
	const since = $derived(at === undefined ? Infinity : Date.now() - at);
</script>

<!-- it opens to its height as it comes, what's under it pushed down rather than jumped -->
<div
	class={['grid', !first && 'mt-[26px]', since < 320 && 'enter']}
	style:animation-delay={since < 320 ? `${-Math.max(since, 0)}ms` : undefined}
>
	<div class="ml-auto flex min-h-0 w-fit max-w-[85%] flex-col items-end gap-1.5">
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
</div>

<style>
	/* the space opens ahead of the message, so what's under it is out of the way by the time
	   it shows: nothing clipped, nothing showing through */
	.enter {
		animation: open 240ms cubic-bezier(0.23, 1, 0.32, 1) both;
	}
	.enter > div {
		transform-origin: bottom center;
		animation:
			enter 320ms cubic-bezier(0.23, 1, 0.32, 1) both,
			fade 320ms ease both;
		animation-delay: inherit;
	}
	@keyframes open {
		from {
			grid-template-rows: 0fr;
			margin-top: 0;
		}
		to {
			grid-template-rows: 1fr;
		}
	}
	@keyframes enter {
		from {
			transform: translateY(6px) scale(0.98);
		}
	}
	@keyframes fade {
		from {
			opacity: 0;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.enter,
		.enter > div {
			animation: none;
		}
	}
</style>
