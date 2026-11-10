<script lang="ts">
	import type { ClassValue } from 'svelte/elements';
	import { icons, type IconName } from '$lib/icons';

	/** One of the app's icons, sized by its class. A heavier weight keeps the smallest legible */
	let {
		name,
		class: className = 'size-3.5',
		weight = 1.5
	}: { name: IconName; class?: ClassValue; weight?: number } = $props();
</script>

<svg
	viewBox="0 0 16 16"
	class={className}
	fill="none"
	stroke="currentColor"
	stroke-width={weight}
	stroke-linecap="round"
	stroke-linejoin="round"
	aria-hidden="true"
>
	{@html icons[name]}
</svg>
