<script lang="ts">
	import type { Snippet } from 'svelte';
	import { slide } from 'svelte/transition';
	import { cubicOut } from 'svelte/easing';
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

	const still = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
	/** opened and folded, what's below moves with it, at once where motion is reduced */
	const fold = (duration: number) => ({ duration: still() ? 0 : duration, easing: cubicOut });

	/**
	 * Its height eased to what it is now whenever its steps change it, a step added or a thought
	 * growing, rather than jumping: from where it was, or where it's got to on the way there. A
	 * step added fades in, not one drawn again, a tool call's row as its output comes in
	 */
	function grow(box: HTMLElement) {
		const list = box.firstElementChild as HTMLElement;
		const style = getComputedStyle(list);
		/** the list's margins, inside the box */
		const around = parseFloat(style.marginTop) + parseFloat(style.marginBottom);
		let height = list.offsetHeight + around;
		let easing: Animation | undefined;
		const resized = new ResizeObserver(() => {
			const to = list.offsetHeight + around;
			if (to === height) return;
			const from = easing?.playState === 'running' ? box.getBoundingClientRect().height : height;
			height = to;
			easing?.cancel();
			if (still()) return;
			easing = box.animate([{ height: `${from}px` }, { height: `${to}px` }], {
				duration: 180,
				easing: 'cubic-bezier(0.23, 1, 0.32, 1)'
			});
		});
		resized.observe(list);

		const fadeIn = (from: number) => {
			if (still()) return;
			for (const step of [...list.children].slice(from)) {
				step.animate([{ opacity: 0, transform: 'translateY(-3px)' }, {}], {
					duration: 200,
					easing: 'ease-out'
				});
			}
		};
		fadeIn(0);
		let count = list.children.length;
		const added = new MutationObserver(() => {
			if (list.children.length > count) fadeIn(count);
			count = list.children.length;
		});
		added.observe(list, { childList: true });
		return () => {
			resized.disconnect();
			added.disconnect();
		};
	}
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
		<div in:slide={fold(180)} out:slide={fold(140)} class="overflow-hidden" {@attach grow}>
			<ol class="steps mt-1 mb-1 ml-[7px] flex flex-col gap-2 border-l border-line pl-3.5">
				{@render children()}
			</ol>
		</div>
	{/if}
</div>

