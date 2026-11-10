<script lang="ts">
	import type { Pasted } from '$lib/agents/images';

	interface Props {
		images: Pasted[];
		/** pasted and on their way up */
		uploading?: number;
		onremove: (image: Pasted) => void;
	}

	let { images, uploading = 0, onremove }: Props = $props();
</script>

<!-- pasted for the next message, over its text, each taken off again with its × -->
{#if images.length || uploading}
	<ul class="flex flex-wrap gap-2">
		{#each images as image (image.name)}
			<li class="group relative">
				<img
					src={image.url}
					alt="Pasted"
					class="size-14 rounded-lg border border-line object-cover"
				/>
				<button
					type="button"
					class="absolute -top-1.5 -right-1.5 grid size-5 place-items-center rounded-full border border-line bg-surface text-[11px] text-muted opacity-0 group-hover:opacity-100 hover:text-fg focus-visible:opacity-100"
					aria-label="Remove image"
					onclick={() => onremove(image)}>×</button
				>
			</li>
		{/each}
		{#each { length: uploading }, n (n)}
			<li class="size-14 animate-pulse rounded-lg border border-line bg-subtle"></li>
		{/each}
	</ul>
{/if}
