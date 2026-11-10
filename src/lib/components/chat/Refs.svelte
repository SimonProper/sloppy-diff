<script lang="ts">
	import { mount, unmount, type Snippet } from 'svelte';
	import { findRef, parseRef, pathIn, type SavedRefs } from '$lib/chat/refs';
	import type { Anchor } from '$lib/diff/span';
	import type { DiffFile } from '$lib/diff/types';
	import RefCard from './RefCard.svelte';

	interface Props {
		/** the diff the answer is beside, refs to it open their lines from it */
		files?: DiffFile[];
		/** where the files are read from, for a ref outside the diff: `rev` empty for the working tree */
		source?: { repo: string; rev: string };
		/** the lines the refs pointed at when the answer was written, found again by them */
		saved?: SavedRefs;
		onjump?: (anchor: Anchor) => void;
		children: Snippet;
	}

	let { files, source, saved, onjump, children }: Props = $props();

	/** each ref opened, by its chip: the card in its place */
	const open = new Map<HTMLElement, { card: ReturnType<typeof mount>; box: HTMLElement }>();

	/** folds a card, its chip back in its place once it has */
	function close(button: HTMLElement, refocus = true) {
		const shown = open.get(button);
		if (!shown) return;
		open.delete(button);
		const done = () => {
			shown.box.remove();
			button.hidden = false;
			if (refocus) button.focus();
		};
		if (!refocus) {
			void unmount(shown.card);
			return done();
		}
		void unmount(shown.card, { outro: true }).then(done);
	}

	function onclick(event: MouseEvent) {
		const button = (event.target as Element).closest<HTMLElement>('[data-ref]');
		const key = button?.dataset.ref;
		const ref = key && parseRef(key);
		if (!button || !key || !ref) return;
		const found = files && findRef(files, ref, saved?.[key]);
		if (
			!(found && (found.span || found.changed !== null)) &&
			!(source && pathIn(source.repo, ref.path))
		) {
			// nothing to show it from: its file in the diff at least
			if (found) onjump?.(found.anchor);
			return;
		}
		// in the chip's place, its header the chip
		const box = document.createElement('div');
		button.before(box);
		button.hidden = true;
		const card = mount(RefCard, {
			target: box,
			intro: true,
			props: {
				key,
				name: button.dataset.name ?? key,
				get files() {
					return files;
				},
				get source() {
					return source;
				},
				saved: saved?.[key],
				onjump,
				onclose: () => close(button)
			}
		});
		open.set(button, { card, box });
	}

	// the cards go with the answer
	$effect(() => () => {
		for (const button of [...open.keys()]) close(button, false);
	});
</script>

<!-- the refs are buttons, a click on one comes up to here -->
<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div class={(files || source) && 'refs'} {onclick}>{@render children()}</div>

<style>
	/* the header of the card it opens into, as big, the card taking its place */
	.refs :global(.ref) {
		display: flex;
		align-items: center;
		gap: 0.375rem;
		width: 100%;
		height: 2rem;
		margin-block: 0.5rem;
		padding: 0 0.75rem 0 0.625rem;
		border: 1px solid var(--line);
		border-radius: var(--radius-lg);
		background: var(--surface);
		color: var(--muted);
		font-family: var(--font-mono);
		font-size: 12px;
		text-align: left;
		cursor: pointer;
	}
	.refs :global(.ref:hover) {
		color: var(--fg);
	}
	.refs :global(.ref svg) {
		width: 0.75rem;
		height: 0.75rem;
		flex-shrink: 0;
		fill: currentColor;
		color: var(--faint);
	}
	.refs :global(.ref-name) {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.refs :global(.ref-lines) {
		flex-shrink: 0;
		color: var(--faint);
	}
	/* an answer saved before refs had their own markup: its path as code, no chevron */
	.refs :global(.ref code) {
		padding: 0;
		background: none;
		color: inherit;
		font-size: inherit;
	}
	/* as the svg chevron draws it: a 3px by 6px triangle in the middle of its 12px */
	.refs :global(.ref:not(:has(svg)))::before {
		content: '';
		flex-shrink: 0;
		margin-inline: 4.5px;
		border-block: 3px solid transparent;
		border-left: 3px solid var(--faint);
	}
	.refs :global(.ref[hidden]) {
		display: none;
	}
</style>
