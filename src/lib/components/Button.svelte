<script lang="ts" module>
	export type Variant = 'outline' | 'danger' | 'solid' | 'tint' | 'ghost';
	export type Size = 'xs' | 'sm' | 'md' | 'lg';

	export interface Look {
		/** outline stands out of the page, ghost only shows on hover */
		variant?: Variant;
		size?: Size;
		/** drawn by an icon alone, as wide as it's high */
		icon?: boolean;
		/** on: a toggle that's on, or the trigger of an open popover */
		pressed?: boolean;
	}

	// cva style, as SegmentedControl's: pills, circles when drawn by an icon alone. Hovers are
	// on a button that isn't disabled, :not rather than :enabled so an <a> gets them too
	const sizes: Record<Size, { text: string; icon: string }> = {
		xs: { text: 'h-5 px-2 text-[11px]', icon: 'size-5' },
		sm: { text: 'h-6 px-2.5 text-[11.5px]', icon: 'size-6' },
		md: { text: 'h-7 px-3 text-[12px]', icon: 'size-7' },
		lg: { text: 'h-8 px-3.5 text-[12px]', icon: 'size-8' }
	};

	const variants = (pressed: boolean): Record<Variant, string> => ({
		outline: [
			'border bg-control shadow-raised not-disabled:hover:border-muted not-disabled:hover:text-fg not-disabled:active:shadow-pressed',
			pressed ? 'border-muted text-fg' : 'border-line text-muted'
		].join(' '),
		danger:
			'border border-line bg-control text-muted shadow-raised not-disabled:hover:border-del/50 not-disabled:hover:text-del not-disabled:active:shadow-pressed',
		solid:
			'bg-fg font-medium text-surface shadow-raised not-disabled:hover:opacity-90 not-disabled:active:shadow-pressed',
		tint: 'bg-fg/10 font-medium text-fg not-disabled:hover:bg-fg/15',
		ghost: [
			'not-disabled:hover:bg-subtle not-disabled:hover:text-fg',
			pressed ? 'bg-subtle text-fg' : 'text-muted'
		].join(' ')
	});

	/** A button's look, for an <a> or a <summary> as well as a <Button>. */
	export function buttonClass({
		variant = 'outline',
		size = 'md',
		icon = false,
		pressed = false
	}: Look = {}) {
		const s = sizes[size];
		return [
			'inline-flex shrink-0 items-center justify-center gap-1.5 rounded-full whitespace-nowrap disabled:opacity-40',
			icon ? s.icon : s.text,
			variants(pressed)[variant]
		];
	}
</script>

<script lang="ts">
	import type { HTMLButtonAttributes } from 'svelte/elements';
	import { actions, type Action } from '$lib/actions/actions.svelte';
	import Icon from './Icon.svelte';

	/** What an action owns: what runs, the name, the tooltip, when it's off */
	type Owned = 'onclick' | 'disabled' | 'title' | 'aria-label' | 'aria-keyshortcuts';

	type Props = Look & { ref?: HTMLButtonElement } & (
			| (HTMLButtonAttributes & { action?: undefined } & (
						{ icon?: false } | { icon: true; 'aria-label': string }
					))
			| (Omit<HTMLButtonAttributes, Owned> & { action: Action })
		);

	let {
		variant,
		size,
		icon,
		pressed,
		action,
		ref = $bindable(),
		type = 'button',
		class: className,
		children,
		...rest
	}: Props = $props();

	/** an action's tooltip: what it does, its shortcut after it while it can run */
	const title = $derived(
		action &&
			[action.description ?? action.label, action.isAvailable && action.hint]
				.filter(Boolean)
				.join('  ')
	);
</script>

<!--
@component
A button, as a look over a native one. With an `action` it's the action's control: the action
runs on a click, its label names the button and its description and shortcut make the tooltip,
its `when` turns it off, and while it runs it spins. Mounted, it binds the action's shortcut
too, so a key works while its button is on screen and not after. Without children it shows the
action's icon and label, `icon` for the icon alone.

```svelte
<Button action={Older} size="lg" icon />
<Button action={Remove.with(tree)} variant="danger">Remove</Button>
```
-->

{#if action}
	<button
		bind:this={ref}
		{type}
		class={[buttonClass({ variant, size, icon, pressed }), className]}
		{...rest}
		{@attach actions.attach([action])}
		{title}
		aria-label={action.label}
		aria-keyshortcuts={action.ariaKeys}
		aria-busy={action.isRunning || undefined}
		disabled={!action.isAvailable}
		onclick={() => action.run()}
	>
		{#if children}
			{@render children()}
		{:else}
			{#if action.isRunning}
				<span
					class="size-3 animate-spin rounded-full border-[1.5px] border-current border-t-transparent motion-reduce:animate-none"
				></span>
			{:else if action.icon}
				<Icon name={action.icon} />
			{/if}
			{#if !icon}{action.label}{/if}
		{/if}
	</button>
{:else}
	<button
		bind:this={ref}
		{type}
		class={[buttonClass({ variant, size, icon, pressed }), className]}
		{...rest}>{@render children?.()}</button
	>
{/if}
