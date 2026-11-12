<script lang="ts">
	import { guideJob } from '$lib/guide/job.svelte';
	import AgentOrb from './rain-orb/AgentOrb.svelte';
	import { REVIEW_STAGES, stageOf } from './rain-orb/agentStages';
	import ToolText from './ToolText.svelte';

	const tools = $derived(guideJob.progress?.tools.slice(-6) ?? []);
	const stage = $derived(REVIEW_STAGES[stageOf(guideJob.progress)]);
</script>

<!-- the agent's dots flowing into what it's on: the files, the diff, the commits, the guide -->
<div class="flex flex-col items-center gap-1">
	<AgentOrb state={stage.orb} size={96} label={stage.status} class="my-4 text-fg" />
	<p class="text-[13px] font-medium" role="status" aria-live="polite">{stage.status}</p>
	<p class="text-center font-mono text-[11px] text-faint">
		{guideJob.start.slice(0, 7)}..{guideJob.stop.slice(0, 7)} · {guideJob.commits}
		{guideJob.commits === 1 ? 'commit' : 'commits'}
	</p>
	<!-- the detail, flat and readable: what the agent looked at, latest last -->
	{#if tools.length}
		<ul
			class="mt-2 flex h-36 flex-col justify-end gap-0.5 self-stretch overflow-hidden rounded-2xl border border-line bg-subtle/60 px-3 py-2.5 text-left"
		>
			{#each tools as tool, i (i)}
				<li
					class={[
						'truncate font-mono text-[11px]',
						i === tools.length - 1 ? 'text-fg' : 'text-muted'
					]}
				>
					<ToolText text={tool} />
				</li>
			{/each}
		</ul>
	{/if}
</div>
