// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import { Action, actions } from '$lib/actions/actions.svelte';
import { RootLayer } from '$lib/actions/layers.svelte';
import Button from './Button.svelte';

describe('Button with an action', () => {
	it('binds the action while mounted, named and turned off by it', () => {
		let open = $state(true);
		const run = vi.fn();
		const Close = new Action({
			id: 'test.close',
			title: 'Close',
			shortcut: { keys: ['Escape'] },
			when: () => open,
			run
		});
		const bound = () => (actions.groupsAt(RootLayer).get('test.close') ?? []).length;

		const button = mount(Button, { target: document.body, props: { action: Close } });
		flushSync();
		const el = document.querySelector('button')!;
		expect(bound()).toBe(1);
		expect(el.getAttribute('aria-label')).toBe('Close');
		expect(el.title).toBe('Close  Esc');
		expect(el.disabled).toBe(false);

		el.click();
		expect(run).toHaveBeenCalledOnce();

		open = false;
		flushSync();
		expect(el.disabled).toBe(true);
		expect(el.title).toBe('Close');

		unmount(button);
		flushSync();
		expect(bound()).toBe(0);
	});
});
