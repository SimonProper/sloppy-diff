<script lang="ts">
	import type { Attachment } from 'svelte/attachments';
	import Button from '../Button.svelte';
	import Icon from '../Icon.svelte';
	import Modal from '../Modal.svelte';

	/**
	 * A drawing as big as the window. Mounted on the body, not where the answer is, so its
	 * keys are its layer's alone: esc closes it, never the panel it was opened from. What's
	 * done in it is handled as in the answer, by the answer's own handlers.
	 */
	interface Props {
		/** the drawing moved in, and back where it was when it's done */
		hold: Attachment<HTMLElement>;
		onclose: () => void;
		onclick: (event: MouseEvent) => void;
		onkeydown: (event: KeyboardEvent) => void;
		onpointerover: (event: PointerEvent) => void;
		onpointerleave: (event: PointerEvent) => void;
	}

	let { hold, onclose, ...handlers }: Props = $props();
</script>

<Modal
	oncancel={(e) => {
		e.preventDefault();
		onclose();
	}}
	onclick={(e) => {
		if (e.target === e.currentTarget) onclose();
	}}
	class="m-auto max-h-[calc(100vh-4rem)] w-fit max-w-[90vw] overflow-visible bg-transparent p-0 text-fg backdrop:bg-black/25 backdrop:backdrop-blur-[2px]"
>
	<!-- the drawing's parts are buttons, a click on one comes up to here -->
	<!-- focused itself as it opens, not its close button, so nothing in it shows as picked
	     before the reader picks it; the arrows step through the drawing from the start -->
	<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events, a11y_autofocus, a11y_no_noninteractive_tabindex -->
	<div
		tabindex="-1"
		autofocus
		class="diagram-dialog prose relative flex max-h-[calc(100vh-4rem)] flex-col overflow-auto rounded-2xl border border-line bg-surface text-[13.5px] shadow-[0_24px_80px_-24px_rgb(0_0_0/0.35)] outline-none"
		{...handlers}
	>
		<div class="absolute top-2 right-2 z-10">
			<Button variant="ghost" icon aria-label="Close" onclick={onclose}>
				<Icon name="close" />
			</Button>
		</div>
		<div class="contents" {@attach hold}></div>
	</div>
</Modal>
