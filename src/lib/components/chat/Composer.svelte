<script lang="ts">
	import type { Snippet } from 'svelte';

	/**
	 * Where the next message is written, the same for a chat about the diff and an agent's session:
	 * a card floating over the conversation, the lines picked in the diff over its field, how the
	 * agent works and what the conversation has cost under it.
	 */
	interface Props {
		/** the field */
		children: Snippet;
		/** over the field: the lines and files added from the diff */
		above?: Snippet;
		/** under the field, at its start: how the agent works */
		below?: Snippet;
		/** under the field, at its end: what the conversation holds and has cost */
		spent?: string;
		/** what went wrong sending, under the card */
		error?: string;
		/** over the card, outside it: what waits to be sent, what needs deciding first */
		notices?: Snippet;
		/** in a column of its own, as wide as the conversation's. Off where the page has one */
		column?: boolean;
		onkeydown?: (event: KeyboardEvent) => void;
	}

	let { children, above, below, spent, error, notices, column = true, onkeydown }: Props = $props();
</script>

<div class={column ? 'mx-auto w-full max-w-[48rem] shrink-0 px-3 pt-2 pb-2' : undefined}>
	{@render notices?.()}
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<div
		class="rounded-2xl border border-line bg-surface p-1.5 shadow-float"
		data-chat-field
		{onkeydown}
	>
		{#if above}
			<div class="px-1 pt-0.5">{@render above()}</div>
		{/if}
		{@render children()}
		<!-- there with nothing in it too, so every field is as tall -->
		<div class="mt-1 flex min-h-6 items-center gap-1.5 px-1.5 pb-0.5">
			{@render below?.()}
			<span class="flex-1"></span>
			{#if spent}
				<span
					class="shrink-0 text-[11px] text-faint tabular-nums"
					title="What this conversation holds and has cost so far">{spent}</span
				>
			{/if}
		</div>
	</div>
	{#if error}
		<p class="px-2.5 pt-1.5 text-[12px] text-del">{error}</p>
	{/if}
</div>
