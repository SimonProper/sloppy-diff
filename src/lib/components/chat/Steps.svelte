<script lang="ts">
	import type { Snippet } from 'svelte';
	import ToolText from '../ToolText.svelte';

	/**
	 * A run of what the agent did on the way, as one line that unfolds into its steps: open while
	 * it's the run being worked on, then folded, or open, as the reader prefers.
	 */
	interface Props {
		/** "Thought for 6s · read 3 files · 2 searches" */
		summary: string;
		/** the run being worked on now */
		working?: boolean;
		/** done runs start open or folded */
		preferOpen?: boolean;
		/** the steps, each a Step */
		children: Snippet;
	}

	let { summary, working = false, preferOpen = false, children }: Props = $props();

	/** set once the reader opens or folds this one themselves */
	let chosen = $state<boolean | null>(null);
	const open = $derived(chosen ?? (working || preferOpen));
</script>

<div class="mb-2.5">
	<button
		type="button"
		class="-ml-0.5 flex h-[26px] max-w-full items-center gap-[7px] rounded-md pr-1.5 pl-0.5 text-[12px] text-muted hover:text-fg"
		aria-expanded={open}
		onclick={() => (chosen = !open)}
	>
		<svg
			viewBox="0 0 16 16"
			class={['size-3 shrink-0 transition-transform', open && 'rotate-90']}
			fill="none"
			stroke="currentColor"
			stroke-width="1.75"
			stroke-linecap="round"
			stroke-linejoin="round"><path d="m6 4 4 4-4 4" /></svg
		>
		<ToolText text={summary} />
	</button>

	{#if open}
		<ol
			class="unfold mt-1 mb-1 ml-[7px] flex flex-col gap-2 overflow-hidden border-l border-line pl-3.5"
		>
			{@render children()}
		</ol>
	{/if}
</div>

<style>
	.unfold {
		animation: unfold 0.15s ease-out;
	}
	@keyframes unfold {
		from {
			opacity: 0;
			transform: translateY(-3px);
		}
	}
</style>
