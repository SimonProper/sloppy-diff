<script lang="ts">
	import Icon from '$lib/components/Icon.svelte';
	import Button from '$lib/components/Button.svelte';
	import { MODES, theme, type Mode } from '$lib/theme.svelte';
	import Popover from './Popover.svelte';

	let open = $state(false);
	let themesOpen = $state(false);

	function chooseMode(mode: Mode) {
		theme.setMode(mode);
		open = false;
	}

	function pick(id: string) {
		theme.pick(id);
		open = false;
	}

	const item = (active: boolean) => [
		'flex w-full items-center gap-2 rounded-xl px-2.5 py-1.5 text-[12px] hover:bg-subtle',
		active ? 'font-medium text-fg' : 'text-muted hover:text-fg'
	];

	const ICONS = {
		system: 'monitor',
		light: 'sun',
		dark: 'moon',
		theme: 'drop',
		customize: 'palette'
	} as const;
</script>

{#snippet icon(value: Mode | 'theme' | 'customize')}
	<Icon name={ICONS[value]} class="size-3.5 shrink-0" />
{/snippet}

<Popover
	bind:open
	align="end"
	class="w-40 rounded-2xl border border-line bg-surface p-1 shadow-float"
>
	{#snippet trigger(props)}
		<Button {...props} size="lg" icon pressed={open} title="Theme" aria-label="Theme">
			{@render icon(theme.mode)}
		</Button>
	{/snippet}
	{#each MODES as option (option.value)}
		<button
			type="button"
			class={item(option.value === theme.mode)}
			aria-pressed={option.value === theme.mode}
			onclick={() => chooseMode(option.value)}
		>
			{@render icon(option.value)}
			{option.label}
		</button>
	{/each}

	<div class="my-1 border-t border-line"></div>

	<!-- light ones, then dark ones, the picked one of each marked -->
	<Popover
		bind:open={themesOpen}
		side="left"
		offset={6}
		class="max-h-[60vh] w-40 overflow-y-auto rounded-2xl border border-line bg-surface p-1 shadow-float"
	>
		{#snippet trigger(props)}
			<button {...props} class={item(themesOpen)}>
				{@render icon('theme')}
				Theme
				<span class="ml-auto truncate text-faint">{theme.find(theme.shown)?.label}</span>
			</button>
		{/snippet}
		{#each theme.sides as { side, label, themes }, i (side)}
			{@const picked = theme.pickedFor(side)}
			<div
				class={[
					'flex items-center gap-1.5 px-2.5 pb-1 text-[10.5px] font-medium tracking-wide text-faint uppercase',
					i ? 'mt-1 border-t border-line pt-2.5' : 'pt-1.5'
				]}
			>
				{@render icon(side)}
				{label}
			</div>
			{#each themes as option (option.id)}
				<button
					type="button"
					class={item(option.id === picked)}
					aria-pressed={option.id === picked}
					onclick={() => pick(option.id)}
				>
					<span class="truncate">{option.label}</span>
				</button>
			{/each}
		{/each}
	</Popover>

	<a href="/theme" class={item(false)} onclick={() => (open = false)}>
		{@render icon('customize')}
		Customize…
	</a>
</Popover>
