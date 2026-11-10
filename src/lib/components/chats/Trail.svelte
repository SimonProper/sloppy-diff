<script lang="ts">
	import type { Live } from '$lib/chats/threads.svelte';
	import type { Step as ChatStep } from '$lib/chats/types';
	import Step from '../chat/Step.svelte';
	import Steps from '../chat/Steps.svelte';

	interface Props {
		steps: ChatStep[];
		/** the answer being written, when it still is */
		live?: Live;
		thinkingMs?: number;
		thinkingTokens?: number;
		/** answered trails start open or folded, the reader's preference */
		preferOpen: boolean;
	}

	let { steps, live, thinkingMs, thinkingTokens = 0, preferOpen }: Props = $props();

	// while the agent works the trail is the thing to watch, once the answer starts it folds away
	const working = $derived(live !== undefined && !live.text);

	// The agent's own, a blast radius's analysis steps carry what they found and aren't counted
	const reads = $derived(
		steps.filter((s) => s.type === 'tool' && !s.detail && s.text.startsWith('Reading'))
	);
	const searches = $derived(
		steps.filter((s) => s.type === 'tool' && !s.detail && !s.text.startsWith('Reading'))
	);
	const thought = $derived(thinkingTokens > 0 || steps.some((s) => s.type === 'thinking'));

	/** "Thought for 6s · read 3 files · 2 searches · static analysis" */
	const summary = $derived(
		[
			thought &&
				(thinkingMs ? `Thought for ${Math.max(1, Math.round(thinkingMs / 1000))}s` : 'Thought'),
			reads.length && `read ${reads.length} ${reads.length === 1 ? 'file' : 'files'}`,
			searches.length && `${searches.length} ${searches.length === 1 ? 'search' : 'searches'}`,
			// a blast radius's, its steps carry what they found
			steps.some((s) => s.type === 'tool' && s.detail) && 'static analysis'
		]
			.filter(Boolean)
			.join(' · ')
	);
</script>

{#if steps.length || thinkingTokens}
	<Steps summary={summary || 'Working'} {working} {preferOpen}>
		{#each steps as step, i (i)}
			{@const latest = working && i === steps.length - 1}
			{#if step.type === 'tool' && step.detail && !latest}
				<!-- what it found, e.g. the language server's answers -->
				<Step kind="tool" text={step.text}>
					{#snippet detail()}
						<pre
							class="max-h-72 overflow-auto rounded-md bg-subtle px-2 py-1.5 text-[11px] leading-normal whitespace-pre-wrap">{step.detail}</pre>
					{/snippet}
				</Step>
			{:else}
				<Step kind={step.type} text={step.text} {latest} />
			{/if}
		{:else}
			<li class="text-[12px] text-faint">
				About {thinkingTokens} thinking tokens. No reasoning summary was provided.
			</li>
		{/each}
	</Steps>
{/if}
