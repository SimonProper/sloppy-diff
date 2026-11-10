<script lang="ts">
	import Icon from '$lib/components/Icon.svelte';
	import Button from '$lib/components/Button.svelte';
	import { goto } from '$app/navigation';
	import { repoName } from '$lib/repos';
	import Popover from './Popover.svelte';
	import RepoList from './RepoList.svelte';

	let { repo }: { repo: string } = $props();

	let open = $state(false);

	const name = $derived(repoName(repo));

	function pick(path: string) {
		open = false;
		// a new repo starts from a clean comparison
		if (path !== repo) goto(`?${new URLSearchParams({ repo: path })}`);
	}
</script>

<Popover
	bind:open
	class="w-[32rem] overflow-hidden rounded-2xl border border-line bg-surface shadow-float"
>
	{#snippet trigger(props)}
		<Button {...props} size="lg" class="max-w-44" pressed={open} title={repo}>
			<Icon name="folder" class="size-3.5 shrink-0 text-faint" />
			<span class="truncate text-[12.5px] font-medium text-fg">{name}</span>
		</Button>
	{/snippet}

	<RepoList current={repo} onpick={pick} />
</Popover>
