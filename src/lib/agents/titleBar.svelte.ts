import { getContext, setContext } from 'svelte';
import type { Place } from './places';

/** What the page on screen shows in the title bar: its repo, where it is, and how it follows. */
export interface TitleBar {
	main: string;
	place: Place;
	/** as the page's own `followWorktrees`, so they share it */
	fetch?: boolean;
}

const key = Symbol('title-bar');

/**
 * Set in the layout, which draws the title bar once for every page, so it isn't drawn again
 * going from one to another. Null on a page without one.
 */
export function provideTitleBar() {
	const bar = $state<{ current: TitleBar | null }>({ current: null });
	setContext(key, bar);
	return bar;
}

/** On a page: its title bar, kept as `get` changes. */
export function useTitleBar(get: () => TitleBar) {
	const bar = getContext<{ current: TitleBar | null }>(key);
	$effect.pre(() => {
		const mine = get();
		bar.current = mine;
		// gone with the page, unless the next one has set its own already
		return () => {
			if (bar.current === mine) bar.current = null;
		};
	});
}
