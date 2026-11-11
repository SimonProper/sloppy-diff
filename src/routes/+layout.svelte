<script lang="ts">
	import '@twinkleplop/theme-github';
	import './layout.css';
	// the built-in themes, made by vite.config.ts from $lib/themes/themes.ts, and what some of
	// them add by hand. Each outweighs layout.css's own colours whatever order they come in
	import 'virtual:themes.css';
	import.meta.glob('$lib/themes/*.custom.css', { eager: true });
	import favicon from '$lib/assets/favicon.svg';
	import { onMount } from 'svelte';
	import { mountKeybindingDispatcher } from '$lib/actions/actions.svelte';
	import { provideTitleBar } from '$lib/agents/titleBar.svelte';
	import WorktreeStrip from '$lib/components/WorktreeStrip.svelte';

	let { children } = $props();

	onMount(mountKeybindingDispatcher);

	const bar = provideTitleBar();
</script>

<svelte:head><link rel="icon" href={favicon} /></svelte:head>
{#if bar.current}
	<div class="sticky top-0 z-20 bg-canvas">
		<WorktreeStrip {...bar.current} />
	</div>
{/if}
{@render children()}
