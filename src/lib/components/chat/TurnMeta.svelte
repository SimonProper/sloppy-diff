<script lang="ts">
	import type { Snippet } from 'svelte';

	/** Under an answer: what it took, and Copy. The same for a chat's answer and a session's turn. */
	interface Props {
		/** "claude-opus · 12s · $0.01", the empty ones left out */
		parts: (string | false | undefined | null)[];
		/** why it stopped, before the rest */
		error?: string;
		/** what Copy copies, none without */
		copy?: string;
		/** after Copy: more actions */
		children?: Snippet;
	}

	let { parts, error, copy, children }: Props = $props();

	let copied = $state(false);
	async function copyText() {
		if (!copy) return;
		await navigator.clipboard.writeText(copy).catch(() => {});
		copied = true;
		setTimeout(() => (copied = false), 1200);
	}
</script>

<p class="mt-2.5 flex h-4 items-center gap-2 text-[11px] text-faint tabular-nums">
	{#if error}<span class="min-w-0 truncate text-del" title={error}>{error}</span>{/if}
	{parts.filter(Boolean).join(' · ')}
	{#if copy}
		<button type="button" class="hover:text-fg" onclick={copyText}
			>{copied ? 'Copied' : 'Copy'}</button
		>
	{/if}
	{@render children?.()}
</p>
