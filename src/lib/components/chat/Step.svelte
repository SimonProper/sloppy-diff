<script lang="ts">
	import type { Snippet } from 'svelte';
	import ToolText from '../ToolText.svelte';
	import Icon from '../Icon.svelte';
	import type { IconName } from '$lib/icons';

	/** One thing the agent did, in a run of Steps. */
	interface Props {
		kind: 'thinking' | 'text' | 'tool';
		text: string;
		/** being done right now: a thought being written, a tool call not back yet */
		latest?: boolean;
		failed?: boolean;
		/** a tool call's, unfolded on a click: what it was given, what it found */
		detail?: Snippet;
		ontoggle?: (open: boolean) => void;
	}

	let { kind, text, latest = false, failed = false, detail, ontoggle }: Props = $props();

	/** what kind of step it is, by the verb it starts with: the agent's and the chats' alike */
	const icons: [RegExp, IconName][] = [
		[/^Reading/, 'file'],
		[/^(Editing|Writing)/, 'pencil'],
		[/^Running/, 'terminal'],
		[/^(Searching the web|Fetching)/, 'globe'],
		[/^(Searching|Looking)/, 'search'],
		[/^Agent/, 'sparkle'],
		[/^Updating the todos/, 'checklist']
	];
	const icon = $derived(icons.find(([verb]) => verb.test(text))?.[1] ?? 'caret-right');
</script>

{#snippet mark()}
	{#if latest}
		<span class="spin size-2.5 shrink-0 rounded-full border-[1.5px] border-ink-soft/40 border-t-ink"
		></span>
	{:else}
		<!-- a failed one keeps its icon, in red: what failed, not only that something did -->
		<Icon
			name={icon}
			class={['size-3 shrink-0', failed ? 'text-del' : 'text-faint']}
			weight={1.75}
		/>
	{/if}
{/snippet}

{#if kind === 'thinking'}
	<li
		class={['text-[12px] leading-[1.55] whitespace-pre-wrap text-muted', latest && 'thinking-live']}
	>
		{text}
	</li>
{:else if kind === 'text'}
	<li class="text-[12.5px] leading-normal text-muted">{text}</li>
{:else if detail}
	<li class="font-mono text-[11.5px] text-muted">
		<details class="group" ontoggle={(e) => ontoggle?.(e.currentTarget.open)}>
			<summary
				class="flex cursor-pointer list-none items-center gap-[7px] hover:text-fg [&::-webkit-details-marker]:hidden"
			>
				{@render mark()}
				<ToolText {text} />
				<!-- it opens: the icon stays what the step is, the chevron after it says so -->
				<Icon
					name="chevron-right"
					class="size-3 shrink-0 text-faint opacity-0 transition-[opacity,transform] duration-150 group-open:rotate-90 group-open:opacity-100 group-hover:opacity-100"
					weight={1.75}
				/>
			</summary>
			<div class="mt-1 ml-5 flex flex-col gap-1.5">{@render detail()}</div>
		</details>
	</li>
{:else}
	<li class="flex items-center gap-[7px] font-mono text-[11.5px] text-muted">
		{@render mark()}
		<ToolText {text} />
	</li>
{/if}

<style>
	.spin {
		animation: spin 0.8s linear infinite;
	}
	@keyframes spin {
		to {
			transform: rotate(360deg);
		}
	}
	/* the thought being written: its last seven lines, the older ones fading out on top */
	.thinking-live {
		display: flex;
		flex-direction: column;
		justify-content: flex-end;
		max-height: calc(1.55em * 7);
		overflow: hidden;
		mask-image: linear-gradient(to bottom, transparent, black 2.5em);
	}
</style>
