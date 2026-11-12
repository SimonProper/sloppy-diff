<script lang="ts">
	import { untrack } from 'svelte';
	import { mountOrb, type MountedOrb } from './orbClient';
	import type { MorphKey } from './orbShapes';
	import type { MorphSettings } from './orbMorph';

	/**
	 * The morph orb: the rain orb's dots flowing into what an agent is on, a file tree, a diff, a
	 * check mark. A new state morphs the live orb; only a new size or rate makes a new canvas.
	 */
	interface Props {
		state?: MorphKey;
		/** CSS px. 20 and 64 are the main sizes */
		size?: number;
		/** its accessible name */
		label?: string;
		/** the highlight sweeps' colour */
		accent?: string;
		paused?: boolean;
		/** first a loose cloud that forms into its state */
		intro?: boolean;
		settings?: Partial<MorphSettings>;
		fps?: 30 | 60;
		class?: string;
	}

	let {
		// a local called `state` would shadow the $state rune
		state: orbState = 'blob',
		size = 64,
		label = 'Working',
		accent = '#0044ff',
		paused = false,
		intro = true,
		settings,
		fps = 30,
		class: className
	}: Props = $props();

	let mounted: MountedOrb | null = null;
	$effect(() => {
		const morphState = orbState;
		untrack(() => mounted?.update({ morphState }));
	});
	$effect(() => {
		const next = accent;
		untrack(() => mounted?.update({ accent: next }));
	});
	$effect(() => {
		const next = settings;
		if (next) untrack(() => mounted?.update({ settings: next }));
	});
	$effect(() => {
		const p = paused;
		untrack(() => mounted?.setPaused(p));
	});

	// runs again for a new size or rate, a new canvas each time
	function orb(host: HTMLElement) {
		const m = mountOrb(host, {
			variant: 'morph',
			size,
			fps,
			...untrack(() => ({ morphState: orbState, intro, accent, settings, paused }))
		});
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
