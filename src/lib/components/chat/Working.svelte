<script lang="ts" module>
	/** "12s", "2m 5s", as t3code times a turn */
	export const workedFor = (ms: number) => {
		const s = Math.max(1, Math.floor(ms / 1000));
		return s < 60 ? `${s}s` : `${Math.floor(s / 60)}m ${s % 60}s`;
	};
</script>

<script lang="ts">
	import type { Snippet } from 'svelte';
	import { fly } from 'svelte/transition';
	import { cubicIn, cubicOut } from 'svelte/easing';
	import AgentOrb from '$lib/components/rain-orb/AgentOrb.svelte';

	/**
	 * The turn being worked on, one row at the end that stays from the send to the turn's end, as
	 * t3code's working row: what it's on changes in it, it doesn't come and go.
	 */
	interface Props {
		/** "Working for 12s", or what's left in the background */
		label: string;
		/** what it's on, after the label. Null when it waits on you */
		activity: string | null;
		/** at its end: a stop button */
		children?: Snippet;
	}

	let { label, activity, children }: Props = $props();

	/** the detail's swap, none where motion is reduced */
	const swap =
		typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches
			? 0
			: 180;
</script>

<p class="mt-0.5 flex h-6 items-center gap-2 text-[12px] text-muted" aria-live="polite">
	{#if activity === null}
		<span class="size-1.5 shrink-0 rounded-full bg-mod"></span>
		<span>Waiting for you</span>
	{:else}
		<!-- the morph orb's rain blob, in the row's colour, drawn in a worker. Its sphere fills only
		     about half its canvas, so the canvas is bigger than the row and the margins keep the row's
		     height and the label where it was -->
		<AgentOrb
			size={28}
			intro={false}
			label={activity ? `Working: ${activity}` : 'Working'}
			class="-my-0.5 -mr-1 -ml-2 text-fg"
		/>
		<span class="shrink-0 tabular-nums">{label}</span>
		<!-- the old one up and out as the new one comes up from below, in the same place: a grid
		     cell both share while they pass -->
		<span class="grid min-w-0 overflow-hidden text-faint">
			{#key activity}
				<span
					class="truncate [grid-area:1/1]"
					in:fly={{ y: 8, duration: swap, easing: cubicOut }}
					out:fly={{ y: -8, duration: swap, easing: cubicIn }}
					>{activity ? `· ${activity}` : ''}</span
				>
			{/key}
		</span>
		{@render children?.()}
	{/if}
</p>
