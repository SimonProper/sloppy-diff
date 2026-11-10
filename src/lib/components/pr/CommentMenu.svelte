<script lang="ts">
	import Icon from '$lib/components/Icon.svelte';
	import { page } from '$app/state';
	import { errorText } from '$lib/errors';
	import { removeComment } from '$lib/pr/pr.remote';
	import { refresh } from '$lib/pr/refresh';
	import type { PrComment } from '$lib/pr/types';
	import Popover from '../Popover.svelte';

	interface Props {
		comment: PrComment;
		/** opens it to edit, without it there's no Edit */
		onedit?: () => void;
	}

	let { comment, onedit }: Props = $props();

	let open = $state(false);
	let deleting = $state(false);
	let failure = $state('');

	const item =
		'flex w-full items-center gap-2 rounded-xl px-2.5 py-1.5 text-[12px] text-muted hover:bg-subtle';

	async function remove() {
		open = false;
		const kind = comment.deletable;
		if (!kind) return;
		// a posted comment may have been read already, a draft only you have seen
		if (!comment.pending && !confirm("Delete this comment? This can't be undone.")) return;
		deleting = true;
		failure = '';
		try {
			await removeComment({
				repo: page.data.repo,
				number: Number(page.data.inputs.pr),
				id: comment.id,
				kind
			});
			await refresh();
		} catch (e) {
			failure = errorText(e);
		} finally {
			deleting = false;
		}
	}
</script>

<!-- on the comment's hover, like the way to a thread -->
<span class="ml-auto flex shrink-0 items-center gap-2">
	{#if failure}
		<span class="text-del" title={failure}>Couldn't delete</span>
	{/if}
	{#if deleting}
		<span>Deleting…</span>
	{:else}
		<Popover
			bind:open
			align="end"
			offset={4}
			class="w-28 rounded-2xl border border-line bg-surface p-1 shadow-float"
		>
			{#snippet trigger(props)}
				<button
					{...props}
					class={[
						'grid size-4 place-items-center rounded-full hover:text-fg focus-visible:opacity-100',
						!open && !failure && 'opacity-0 group-hover/comment:opacity-100'
					]}
					aria-label="More"
				>
					<Icon name="more-vertical" class="size-3" />
				</button>
			{/snippet}
			{#if onedit}
				<button
					type="button"
					class={[item, 'hover:text-fg']}
					onclick={() => {
						open = false;
						onedit();
					}}
				>
					{@render icon('edit')}
					Edit
				</button>
			{/if}
			{#if comment.deletable}
				<button type="button" class={[item, 'hover:text-del']} onclick={remove}>
					{@render icon('delete')}
					Delete
				</button>
			{/if}
		</Popover>
	{/if}
</span>

{#snippet icon(value: 'edit' | 'delete')}
	<Icon name={value === 'edit' ? 'pencil' : 'trash'} class="size-3.5 shrink-0" />
{/snippet}
