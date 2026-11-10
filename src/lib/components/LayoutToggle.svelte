<script lang="ts">
	import Icon from '$lib/components/Icon.svelte';
	import type { Layout } from '$lib/diff/split';
	import { remember } from '$lib/prefs';
	import SegmentedControl from './SegmentedControl.svelte';

	let { layout = $bindable() }: { layout: Layout } = $props();

	const OPTIONS: { value: Layout; label: string; title: string }[] = [
		{ value: 'unified', label: 'Unified', title: 'Old and new lines in one column' },
		{ value: 'split', label: 'Split', title: 'Old on the left, new on the right' }
	];

	function choose(value: Layout) {
		layout = value;
		remember('layout', value);
	}
</script>

<SegmentedControl options={OPTIONS} value={layout} onchange={choose} label="Layout">
	{#snippet before(option)}
		<Icon name={option.value === 'split' ? 'split' : 'unified'} />
	{/snippet}
</SegmentedControl>
