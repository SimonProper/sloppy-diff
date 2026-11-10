<script lang="ts">
	import { slide } from 'svelte/transition';
	import { cubicOut } from 'svelte/easing';
	import Button from '$lib/components/Button.svelte';
	import DiffRows from '$lib/components/DiffRows.svelte';
	import { getWholeFile } from '$lib/diff/diff.remote';
	import { findRef, parseRef, pathIn, wholeAsDiff } from '$lib/chat/refs';
	import { inSpan } from '$lib/diff/span';
	import type { Anchor } from '$lib/diff/span';
	import type { DiffFile } from '$lib/diff/types';

	interface Props {
		/** the ref as written */
		key: string;
		/** its path as its chip shows it */
		name: string;
		files?: DiffFile[];
		source?: { repo: string; rev: string };
		/** its lines as they read when it was written */
		saved?: string;
		onjump?: (anchor: Anchor) => void;
		/** back to the chip */
		onclose: () => void;
	}

	let { key, name, files, source, saved, onjump, onclose }: Props = $props();

	const ref = $derived(parseRef(key)!);
	/** its lines in the diff, or what they read once they're gone from it */
	const inDiff = $derived.by(() => {
		const found = files && findRef(files, ref, saved);
		return found && (found.span || found.changed !== null) ? found : null;
	});
	const path = $derived(source && pathIn(source.repo, ref.path));
	/** its file in the diff, for Show in diff on lines outside it */
	const inFile = $derived(files && findRef(files, ref));
	/** not in the diff: the file read whole, its lines unchanged */
	const whole = $derived(!inDiff && source && path ? getWholeFile({ ...source, path }) : null);
	const found = $derived(
		inDiff ??
			(whole?.current && path ? findRef([wholeAsDiff(path, whole.current)], ref, saved) : null)
	);
	const label = $derived(
		!found ? `line ${ref.start}` : found.span ? found.anchor.label : 'changed since'
	);
	const jump = $derived(inDiff ? inDiff.anchor : (inFile?.anchor ?? null));

	const still = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
	/** opened and folded as the steps are, at once where motion is reduced */
	const fold = (duration: number) => ({ duration: still() ? 0 : duration, easing: cubicOut });

	/** the chevron turned down, a frame after it showed so it turns, and back up as it folds */
	let turned = $state(false);
	$effect(() => {
		const frame = requestAnimationFrame(() => (turned = true));
		return () => cancelAnimationFrame(frame);
	});

	let toggle = $state<HTMLButtonElement>();
	// the chip it opened from had the focus
	$effect(() => toggle?.focus());
</script>

<!-- one frame, its header there at once, the lines easing open in it once they're read -->
<div class="my-2 overflow-clip rounded-lg border border-line bg-surface">
	<div class="flex h-[calc(2rem-2px)] items-center gap-2 pr-1 text-[12px]">
		<button
			bind:this={toggle}
			type="button"
			class="flex h-full min-w-0 flex-1 items-center gap-1.5 pl-2.5 text-left font-mono hover:text-fg"
			title="{ref.path}, click to close"
			aria-expanded="true"
			onclick={() => {
				turned = false;
				onclose();
			}}
		>
			<svg
				viewBox="0 0 16 16"
				class={[
					'size-3 shrink-0 text-faint transition-transform duration-150 ease-out',
					turned && 'rotate-90'
				]}
				fill="currentColor"><path d="M6 4l4 4-4 4z" /></svg
			>
			<span class="truncate text-muted">{name} <span class="text-faint">· {label}</span></span>
		</button>
		{#if onjump && jump}
			<Button variant="ghost" size="xs" onclick={() => onjump(jump)}>Show in diff ↗</Button>
		{/if}
	</div>
	{#if found || whole?.error}
		<!-- global, so they fold as the card goes too -->
		<div class="border-t border-line" in:slide|global={fold(180)} out:slide|global={fold(140)}>
			{#if !found}
				<p class="m-0! px-3 py-2 text-[12px] text-faint">Couldn't read {path}</p>
			{:else if found.span}
				{@const span = found.span}
				<DiffRows rows={found.rows} asked={(index, line) => inSpan(span, index, line)} />
			{:else if found.changed !== null}
				<!-- gone: the lines as they read when the answer was written -->
				<pre
					class="m-0! overflow-x-auto rounded-none! bg-transparent! px-3 py-2 font-mono text-[12.5px] leading-5 whitespace-pre-wrap">{found.changed}</pre>
			{:else}
				<p class="m-0! px-3 py-2 text-[12px] text-muted">The file has no line there anymore.</p>
			{/if}
		</div>
	{/if}
</div>
