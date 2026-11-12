<script lang="ts">
	import { untrack } from 'svelte';
	import { mountOrb, type MountedOrb } from './orbClient';

	/**
	 * The rain orb: a sphere of dots that raindrops ripple across, a monochrome working
	 * indicator, in the colour of its text. Animated in a shared worker, paused while it's off
	 * screen or the tab is hidden, a still frame where motion is reduced.
	 */
	interface Props {
		/** CSS px. 20 and 64 are the tuned sizes; others scale from the nearest. */
		size?: number;
		/** freeze on the current frame */
		paused?: boolean;
		/** 30 by default; the motion is soft enough that 60 rarely looks different */
		fps?: 30 | 60;
		/** what it's busy with, its accessible name */
		label?: string;
		class?: string;
	}

	let {
		size = 64,
		paused = false,
		fps = 30,
		label = 'Working',
		class: className
	}: Props = $props();

	let mounted: MountedOrb | null = null;
	$effect(() => {
		const p = paused;
		untrack(() => mounted?.setPaused(p));
	});

	// runs again for a new size or rate, a new canvas each time
	function orb(host: HTMLElement) {
		const m = mountOrb(host, { variant: 'rain', size, fps, paused: untrack(() => paused) });
		mounted = m;
		return () => {
			m.destroy();
			if (mounted === m) mounted = null;
		};
	}
</script>

<span
	role="img"
	aria-label={label}
	class={['inline-block shrink-0', className]}
	style:width="{size}px"
	style:height="{size}px"
	{@attach orb}
></span>
