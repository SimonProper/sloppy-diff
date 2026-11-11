<script lang="ts">
	import { mount, unmount, type Snippet } from 'svelte';
	import { decorate, fit, goTo, jump, light, lightRef, showState, step } from '$lib/chat/diagram';
	import { findRef, parseRef, pathIn, type SavedRefs } from '$lib/chat/refs';
	import type { Anchor } from '$lib/diff/span';
	import type { DiffFile } from '$lib/diff/types';
	import DiagramDialog from './DiagramDialog.svelte';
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
			button.removeAttribute('aria-expanded');
			if (refocus) button.focus();
		};
		if (!refocus) {
			void unmount(shown.card);
			return done();
		}
		void unmount(shown.card, { outro: true }).then(done);
	}

	function onclick(event: Event) {
		const target = event.target as Element;
		const stepper = target.closest<HTMLElement>('[data-diagram-step]');
		if (stepper) return step(stepper.closest('.diagram')!, Number(stepper.dataset.diagramStep));
		const dot = target.closest<HTMLElement>('[data-diagram-goto]');
		if (dot) return jump(dot.closest('.diagram')!, Number(dot.dataset.diagramGoto));
		const state = target.closest<HTMLElement>('[data-diagram-state]');
		if (state) return showState(state);
		if (target.closest('[data-diagram-expand]')) {
			enlarged = target.closest<HTMLElement>('.diagram');
			return;
		}
		const button = target.closest<HTMLElement>('[data-ref]');
		const key = button?.dataset.ref;
		const ref = key && parseRef(key);
		if (!button || !key || !ref) return;
		// a drawing's part opens its lines under the drawing, the drawing staying as it is,
		// and folds them again
		const figure = button.closest('.diagram');
		if (figure && open.has(button)) return close(button);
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
		if (figure) {
			figure.after(box);
			button.setAttribute('aria-expanded', 'true');
		} else {
			button.before(box);
			button.hidden = true;
		}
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

	/**
	 * A drawing's parts that are a button to the keyboard open as one does; the arrows step
	 * through it from anywhere in it
	 */
	function onkeydown(event: KeyboardEvent) {
		const target = event.target as Element;
		// in the dialog, the drawing it's showing, wherever in it the focus is
		const figure =
			target.closest<HTMLElement>('.diagram') ??
			target.querySelector<HTMLElement>('.diagram-enlarged');
		if (figure && (event.key === 'ArrowLeft' || event.key === 'ArrowRight')) {
			event.preventDefault();
			return step(figure, event.key === 'ArrowLeft' ? -1 : 1);
		}
		if (event.key !== 'Enter' && event.key !== ' ') return;
		if (!(event.target as Element).matches('.diagram [data-ref]')) return;
		event.preventDefault();
		onclick(event);
	}

	/** the drawing whose group is lit, by the part the pointer's on */
	let lit: HTMLElement | null = null;
	function onpointerover(event: PointerEvent) {
		const target = event.target as Element;
		const figure = target.closest<HTMLElement>('.diagram');
		const group = target.closest<SVGElement>('[data-group]')?.dataset.group;
		if (lit && lit !== figure) light(lit);
		lit = figure;
		if (figure) light(figure, group);
		lightRef(
			event.currentTarget as Element,
			target.closest<HTMLElement>('[data-ref]')?.dataset.ref
		);
	}
	function onpointerleave(event: PointerEvent) {
		if (lit) light(lit);
		lightRef(event.currentTarget as Element);
	}

	/** the drawing shown as big as the window, moved into the dialog and back, as it was */
	let enlarged = $state<HTMLElement | null>(null);
	function hold(figure: HTMLElement) {
		return (box: HTMLElement) => {
			const mark = document.createComment('');
			figure.before(mark);
			box.append(figure);
			figure.classList.add('diagram-enlarged');
			return () => {
				// the lines it opened in there go with it
				for (const [button, shown] of open) if (box.contains(shown.box)) close(button, false);
				figure.classList.remove('diagram-enlarged');
				mark.replaceWith(figure);
			};
		};
	}

	// on the body, its keys its own: the panel's handlers never see them
	$effect(() => {
		const figure = enlarged;
		if (!figure) return;
		const dialog = mount(DiagramDialog, {
			target: document.body,
			props: {
				hold: hold(figure),
				onclose: () => (enlarged = null),
				onclick,
				onkeydown,
				onpointerover,
				onpointerleave
			}
		});
		return () => void unmount(dialog);
	});

	let root = $state<HTMLElement>();
	// each drawing's labels fitted to their boxes and its parts coloured by the diff as it
	// shows, a streamed answer's once the server's takes its place, and all of them again
	// when the diff changes
	$effect(() => {
		const diff = files;
		const kept = saved;
		if (!root) return;
		const done = new WeakSet<Element>();
		const each = () => {
			for (const figure of root!.querySelectorAll<HTMLElement>('.diagram:not(.diagram-pending)')) {
				if (done.has(figure)) continue;
				done.add(figure);
				// a thing drawn in more than one step shown once, as far as it's stepped
				goTo(figure, Number(figure.dataset.at));
				fit(figure);
				if (diff) decorate(figure, diff, kept);
			}
		};
		each();
		const observer = new MutationObserver(each);
		observer.observe(root, { childList: true, subtree: true });
		return () => observer.disconnect();
	});

	// the cards go with the answer
	$effect(() => () => {
		for (const button of [...open.keys()]) close(button, false);
	});
</script>

<!-- the refs are buttons, a click on one comes up to here -->
<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div
	bind:this={root}
	class={(files || source) && 'refs'}
	{onclick}
	{onkeydown}
	{onpointerover}
	{onpointerleave}
>
	{@render children()}
</div>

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
	/* lit by the pointer on a drawing's part pointing at the same lines, and the other way round */
	.refs :global(.ref:hover),
	.refs :global(.ref.ref-lit) {
		color: var(--fg);
	}
	.refs :global(.ref.ref-lit) {
		border-color: var(--muted);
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
