<script lang="ts">
	import Icon from '$lib/components/Icon.svelte';
	import type { Snippet } from 'svelte';
	import Button, { buttonClass } from '../Button.svelte';

	/**
	 * Over a conversation in the agent panel, a chat's or a session's, and over the list of them:
	 * back to the list, what it's about, and its buttons.
	 */
	interface Props {
		title?: string;
		/** a second, quieter line under the title */
		detail?: string;
		/** the title is a button, e.g. showing the chat's lines in the diff */
		onreveal?: () => void;
		/** its tooltip */
		revealTitle?: string;
		/** back to the list */
		onback?: () => void;
		/** closes the panel */
		onclose?: () => void;
		/** opens it bigger: a chat beside its lines, a session on the Agents page */
		expand?: { title: string; onclick?: () => void; href?: string };
		/** in place of the title */
		children?: Snippet;
		/** buttons before close */
		actions?: Snippet;
	}

	let { title, detail, onreveal, revealTitle, onback, onclose, expand, children, actions }: Props =
		$props();
</script>

{#snippet heading()}
	<span class="max-w-full truncate leading-4 font-medium" {title}>{title}</span>
	{#if detail}
		<span class="max-w-full truncate text-[11px] leading-4 text-muted tabular-nums">{detail}</span>
	{/if}
{/snippet}

<header
	class="flex h-11 shrink-0 items-center gap-2 border-b border-line px-3 text-[12px] shadow-strip"
>
	{#if onback}
		<Button
			variant="ghost"
			icon
			class="-ml-1.5"
			title="All conversations"
			aria-label="Back to all conversations"
			onclick={onback}
		>
			<Icon name="chevron-left" weight={1.75} />
		</Button>
	{/if}
	{#if children}
		{@render children()}
	{:else if onreveal}
		<button
			type="button"
			class="-ml-1.5 flex min-w-0 flex-col items-start rounded-md px-1.5 py-0.5 text-left hover:bg-subtle"
			title={revealTitle}
			onclick={onreveal}
		>
			{@render heading()}
		</button>
	{:else}
		<div class="flex min-w-0 flex-col">{@render heading()}</div>
	{/if}
	<span class="flex-1"></span>
	{@render actions?.()}
	{#if expand}
		{#snippet arrows()}
			<Icon name="expand" />
		{/snippet}
		{#if expand.href}
			<a
				class={buttonClass({ variant: 'ghost', icon: true })}
				href={expand.href}
				title={expand.title}
				aria-label={expand.title}>{@render arrows()}</a
			>
		{:else}
			<Button
				variant="ghost"
				icon
				title={expand.title}
				aria-label={expand.title}
				onclick={expand.onclick}>{@render arrows()}</Button
			>
		{/if}
	{/if}
	{#if onclose}
		<Button
			variant="ghost"
			icon
			title="Close  esc"
			aria-label="Close the agent panel"
			onclick={onclose}
		>
			<Icon name="close" />
		</Button>
	{/if}
</header>
