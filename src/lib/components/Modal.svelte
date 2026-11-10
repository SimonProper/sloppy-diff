<script lang="ts" module>
	let shown = 0;
</script>

<script lang="ts">
	import { onDestroy } from 'svelte';
	import type { HTMLDialogAttributes } from 'svelte/elements';
	import { pushLayer } from '$lib/actions/layers.svelte';

	/**
	 * A native dialog shown as modal for as long as it's on the page, a layer of its own: the
	 * page's shortcuts are off under it, and the actions of what's in it are its. The page
	 * behind is kept from scrolling, by a class on <html> rather than html:has(dialog:modal),
	 * which had the browser check and restyle <html> for every node put on the page.
	 */
	let { children, ...rest }: HTMLDialogAttributes = $props();

	onDestroy(pushLayer());

	function show(dialog: HTMLDialogElement) {
		dialog.showModal();
		if (shown++ === 0) document.documentElement.classList.add('modal-open');
		return () => {
			dialog.close();
			if (--shown === 0) document.documentElement.classList.remove('modal-open');
		};
	}
</script>

<dialog {@attach show} {...rest}>{@render children?.()}</dialog>
