// @vitest-environment happy-dom
// Client-side svelte compile (web transform) so $effect and cached $derived
// behave like the app; the node/ssr transform recomputes deriveds per read
// and never runs effects, which would hide reactivity regressions.
import { flushSync } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { Action, ActionRegistry, actions } from './actions.svelte';
import { subscribe, type ActionEvent, type InteractionEvent } from './interactionEvents';
import { resetLayersForTesting, RootLayer } from './layers.svelte';

afterEach(() => {
	resetLayersForTesting();
	vi.restoreAllMocks();
});

function noopRun() {}

// A handler that stays in flight until the test releases it, so `isRunning` can
// be observed mid-run.
function deferred(): { promise: Promise<void>; resolve: () => void } {
	let resolve: () => void = () => {};
	const promise = new Promise<void>((r) => (resolve = r));
	return { promise, resolve };
}

function makeAction(id: string, title = 'A'): Action {
	return new Action({ id, title, run: noopRun });
}

function attach(reg: ActionRegistry, ...list: Action<any>[]): () => void {
	const cleanup = reg.attach(list)();
	return () => {
		if (typeof cleanup === 'function') cleanup();
	};
}

function listOf(reg: ActionRegistry): Action[] {
	return [...reg.groupsAt(RootLayer).values()].flat();
}

function byId(reg: ActionRegistry, id: string): Action | undefined {
	return listOf(reg).find((a) => a.id === id);
}

function fakeEvent(opts: {
	key: string;
	ctrlKey?: boolean;
	metaKey?: boolean;
	altKey?: boolean;
	shiftKey?: boolean;
	target?: { tagName?: string; type?: string; isContentEditable?: boolean };
}): KeyboardEvent {
	return {
		key: opts.key,
		ctrlKey: !!opts.ctrlKey,
		metaKey: !!opts.metaKey,
		altKey: !!opts.altKey,
		shiftKey: !!opts.shiftKey,
		target: opts.target ?? { tagName: 'DIV' },
		preventDefault: vi.fn()
	} as unknown as KeyboardEvent;
}

const isMac = /Mac|iPhone|iPad|iPod/.test(
	(typeof navigator !== 'undefined' && (navigator.platform || navigator.userAgent)) || ''
);
const modKey = isMac ? { metaKey: true } : { ctrlKey: true };

describe('Action', () => {
	it('runs its handler and resolves true, with no registration', async () => {
		const fn = vi.fn();
		const Free = new Action({ id: 'a.free', title: 'Free', run: fn });
		expect(await Free.run()).toBe(true);
		expect(fn).toHaveBeenCalledOnce();
	});

	it('awaits an async handler', async () => {
		let done = false;
		const Slow = new Action({
			id: 'a.slow',
			title: 'Slow',
			run: async () => {
				await new Promise((r) => setTimeout(r, 5));
				done = true;
			}
		});
		await Slow.run();
		expect(done).toBe(true);
	});

	it('catches a throw, logs it, and still resolves true', async () => {
		const error = vi.spyOn(console, 'error').mockImplementation(() => {});
		const Boom = new Action({
			id: 'a.boom',
			title: 'Boom',
			run: () => {
				throw new Error('boom');
			}
		});
		expect(await Boom.run()).toBe(true);
		expect(error).toHaveBeenCalledOnce();
		expect(error.mock.calls[0][0]).toMatch(/a\.boom/);
	});

	it('catches an async rejection', async () => {
		const error = vi.spyOn(console, 'error').mockImplementation(() => {});
		const Boom = new Action({
			id: 'a.reject',
			title: 'Boom',
			run: async () => {
				throw new Error('boom');
			}
		});
		expect(await Boom.run()).toBe(true);
		expect(error).toHaveBeenCalledOnce();
	});

	it('a falsy when() skips the run and resolves false', async () => {
		const fn = vi.fn();
		const Blocked = new Action({
			id: 'a.blocked',
			title: 'Blocked',
			when: () => false,
			run: fn
		});
		expect(await Blocked.run()).toBe(false);
		expect(fn).not.toHaveBeenCalled();
	});

	it('evaluates when() without registration', () => {
		const flag = { on: false };
		const Gated = new Action({
			id: 'a.gated',
			title: 'Gated',
			when: () => flag.on,
			run: noopRun
		});
		expect(Gated.isAvailable).toBe(false);
		flag.on = true;
		expect(Gated.isAvailable).toBe(true);
	});

	it('resolves a static label and icon', () => {
		const Save = new Action({
			id: 'a.static',
			title: 'Save',
			icon: 'check',
			run: noopRun
		});
		expect(Save.label).toBe('Save');
		expect(Save.icon).toBe('check');
	});

	it('resolves a label from in-flight state', async () => {
		const gate = deferred();
		const Save = new Action({
			id: 'a.dynamic',
			title: ({ isRunning }) => (isRunning ? 'Saving...' : 'Save'),
			run: () => gate.promise
		});
		expect(Save.label).toBe('Save');
		const done = Save.run();
		expect(Save.label).toBe('Saving...');
		gate.resolve();
		await done;
		expect(Save.label).toBe('Save');
	});

	it('resolves an icon from in-flight state', async () => {
		const gate = deferred();
		const Sync = new Action({
			id: 'a.icon',
			title: 'Sync',
			icon: ({ isRunning }) => (isRunning ? 'close' : 'check'),
			run: () => gate.promise
		});
		expect(Sync.icon).toBe('check');
		const done = Sync.run();
		expect(Sync.icon).toBe('close');
		gate.resolve();
		await done;
		expect(Sync.icon).toBe('check');
	});

	it('memoizes label but re-evaluates when() on every read', () => {
		let text = 'Open';
		const Memo = new Action({
			id: 'a.memo',
			title: () => text,
			when: () => text === 'Open',
			run: noopRun
		});
		expect(Memo.label).toBe('Open');
		expect(Memo.isAvailable).toBe(true);
		text = 'Close';
		expect(Memo.label).toBe('Open');
		expect(Memo.isAvailable).toBe(false);
	});

	it('resolves a label from the bound argument', () => {
		const Toggle = new Action<{ deleted: boolean }>({
			id: 'a.args',
			title: ({ arg }) => (arg.deleted ? 'Restore' : 'Delete'),
			run: noopRun
		});
		expect(Toggle.with({ deleted: true }).label).toBe('Restore');
		expect(Toggle.with({ deleted: false }).label).toBe('Delete');
	});

	it('exposes keycaps and aria keys, and undefined without a shortcut', () => {
		const Redo = new Action({
			id: 'a.keys',
			title: 'Redo',
			shortcut: { keys: ['Mod+Shift+Z', 'Mod+Y'] },
			run: noopRun
		});
		expect(Redo.keycaps).toHaveLength(2);
		expect(Redo.keycaps?.[0].at(-1)).toEqual({ type: 'key', glyph: 'Z' });
		expect(Redo.ariaKeys).toContain('Shift+Z');
		const Bare = new Action({ id: 'a.nokeys', title: 'Bare', run: noopRun });
		expect(Bare.keycaps).toBeUndefined();
		expect(Bare.ariaKeys).toBeUndefined();
	});

	it('two actions sharing an id keep independent in-flight state', async () => {
		const gate = deferred();
		const first = new Action({
			id: 'a.same',
			title: 'First',
			run: () => gate.promise
		});
		const second = new Action({ id: 'a.same', title: 'Second', run: noopRun });
		const done = first.run();
		expect(first.isRunning).toBe(true);
		expect(second.isRunning).toBe(false);
		gate.resolve();
		await done;
	});

	it('runs its own handler, not the registered same-id one', async () => {
		const mine = vi.fn();
		const other = vi.fn();
		const Mine = new Action({ id: 'a.own', title: 'Mine', run: mine });
		const off = attach(actions, new Action({ id: 'a.own', title: 'Other', run: other }));
		expect(await Mine.run()).toBe(true);
		off();
		expect(mine).toHaveBeenCalledOnce();
		expect(other).not.toHaveBeenCalled();
	});
});

describe('Action.with (bound arguments)', () => {
	it('bakes the arg into run() and dispatches the original handler', async () => {
		const fn = vi.fn();
		const Echo = new Action<string>({ id: 'w.echo', title: 'Echo', run: fn });
		await Echo.with('baked').run();
		expect(fn).toHaveBeenCalledWith('baked');
	});

	it('two bound variants dispatch their own args', async () => {
		const fn = vi.fn();
		const Pick = new Action<number>({ id: 'w.multi', title: 'Multi', run: fn });
		await Pick.with(1).run();
		await Pick.with(2).run();
		expect(fn.mock.calls).toEqual([[1], [2]]);
	});

	it('hands the bound arg to the title', () => {
		const Pick = new Action<number>({
			id: 'w.args',
			title: ({ arg }) => 'picked ' + arg,
			run: noopRun
		});
		expect(Pick.with(7).label).toBe('picked 7');
	});

	it("a bound clone tracks the action's when()", () => {
		const flag = { on: true };
		const Gated = new Action<number>({
			id: 'w.when',
			title: 'When',
			when: () => flag.on,
			run: noopRun
		});
		const bound = Gated.with(5);
		expect(bound.isAvailable).toBe(true);
		flag.on = false;
		expect(bound.isAvailable).toBe(false);
	});

	it('guards on when() evaluated against the bound arg', async () => {
		const fn = vi.fn();
		const Positive = new Action<number>({
			id: 'w.whenArgs',
			title: 'WhenArgs',
			when: (n) => n > 0,
			run: fn
		});
		expect(await Positive.with(5).run()).toBe(true);
		expect(await Positive.with(-1).run()).toBe(false);
		expect(fn.mock.calls).toEqual([[5]]);
	});

	it('is typed by the action', () => {
		const Echo = new Action<string>({
			id: 'w.typed',
			title: 'Typed',
			run: noopRun
		});
		Echo.with('ok');
		// @ts-expect-error number is not assignable to string
		Echo.with(123);
	});
});

describe('in-flight state, keyed by bound argument', () => {
	it('is true while an async run is in flight, false after', async () => {
		const gate = deferred();
		const Slow = new Action({
			id: 's.flight',
			title: 'Slow',
			run: () => gate.promise
		});
		expect(Slow.isRunning).toBe(false);
		const done = Slow.run();
		expect(Slow.isRunning).toBe(true);
		gate.resolve();
		await done;
		expect(Slow.isRunning).toBe(false);
	});

	it('never marks a synchronous handler as in flight', async () => {
		const Sync = new Action({ id: 's.sync', title: 'Sync', run: noopRun });
		const done = Sync.run();
		expect(Sync.isRunning).toBe(false);
		await done;
		expect(Sync.isRunning).toBe(false);
	});

	it('clears once a run resolves', async () => {
		const gate = deferred();
		const Slow = new Action<string>({
			id: 's.clear',
			title: 'Clear',
			run: () => gate.promise
		});
		const bound = Slow.with('a');
		const done = bound.run();
		expect(bound.isRunning).toBe(true);
		gate.resolve();
		await done;
		expect(bound.isRunning).toBe(false);
	});

	it('clears after the handler throws', async () => {
		vi.spyOn(console, 'error').mockImplementation(() => {});
		const Boom = new Action<string>({
			id: 's.throw',
			title: 'Throw',
			run: () => {
				throw new Error('boom');
			}
		});
		const bound = Boom.with('a');
		expect(await bound.run()).toBe(true);
		expect(bound.isRunning).toBe(false);
	});

	it('clears after an async run rejects', async () => {
		vi.spyOn(console, 'error').mockImplementation(() => {});
		const Boom = new Action({
			id: 's.reject',
			title: 'Boom',
			run: async () => {
				throw new Error('boom');
			}
		});
		await Boom.run();
		expect(Boom.isRunning).toBe(false);
	});

	it('two bound instances with an equal primitive arg share state', async () => {
		const gate = deferred();
		const Share = new Action<string>({
			id: 's.share',
			title: 'Share',
			run: () => gate.promise
		});
		const first = Share.with('a');
		const second = Share.with('a');
		const done = first.run();
		expect(second.isRunning).toBe(true);
		gate.resolve();
		await done;
		expect(second.isRunning).toBe(false);
	});

	it('bound instances with different args run independently', async () => {
		const gate = deferred();
		const Split = new Action<string>({
			id: 's.split',
			title: 'Split',
			run: () => gate.promise
		});
		const done = Split.with('a').run();
		expect(Split.with('a').isRunning).toBe(true);
		expect(Split.with('b').isRunning).toBe(false);
		gate.resolve();
		await done;
	});

	it('object args share state by reference, not by structure', async () => {
		const gate = deferred();
		const Ref = new Action<{ id: number }>({
			id: 's.ref',
			title: 'Ref',
			run: () => gate.promise
		});
		const item = { id: 1 };
		const done = Ref.with(item).run();
		expect(Ref.with(item).isRunning).toBe(true);
		expect(Ref.with({ id: 1 }).isRunning).toBe(false);
		gate.resolve();
		await done;
	});

	it("reads one row's state through Foo.with(row).isRunning", async () => {
		const gate = deferred();
		const rows = $state([{ id: 'a' }, { id: 'b' }]);
		const Resolve = new Action<{ id: string }>({
			id: 's.rows',
			title: 'Resolve',
			run: () => gate.promise
		});
		const done = Resolve.with(rows[0]).run();
		expect(Resolve.with(rows[0]).isRunning).toBe(true);
		expect(Resolve.with(rows[1]).isRunning).toBe(false);
		gate.resolve();
		await done;
		expect(Resolve.with(rows[0]).isRunning).toBe(false);
	});

	it('the unbound action reports any in-flight run of itself', async () => {
		const gate = deferred();
		const Any = new Action<string>({
			id: 's.any',
			title: 'Any',
			run: () => gate.promise
		});
		const done = Any.with('a').run();
		expect(Any.isRunning).toBe(true);
		expect(Any.with('b').isRunning).toBe(false);
		gate.resolve();
		await done;
		expect(Any.isRunning).toBe(false);
	});

	it('an unbound isRunning read reacts to a bound run', async () => {
		const gate = deferred();
		const React = new Action<string>({
			id: 's.reactive',
			title: 'React',
			run: () => gate.promise
		});
		const seen: boolean[] = [];
		const cleanup = $effect.root(() => {
			$effect(() => {
				seen.push(React.isRunning);
			});
		});
		flushSync();
		expect(seen).toEqual([false]);
		const done = React.with('a').run();
		flushSync();
		expect(seen).toEqual([false, true]);
		gate.resolve();
		await done;
		flushSync();
		expect(seen).toEqual([false, true, false]);
		cleanup();
	});

	it('rejects a second run of a bound instance while it is in flight', async () => {
		const gate = deferred();
		const fn = vi.fn(() => gate.promise);
		const Dup = new Action<string>({ id: 's.dup', title: 'Dup', run: fn });
		const first = Dup.with('a').run();
		expect(await Dup.with('a').run()).toBe(false);
		expect(fn).toHaveBeenCalledOnce();
		gate.resolve();
		await first;
	});

	it('an unbound run and a with(undefined) run are separate keys', async () => {
		const gate = deferred();
		const fn = vi.fn(() => gate.promise);
		const Undef = new Action<string | undefined>({
			id: 's.undef',
			title: 'Undef',
			run: fn
		});
		const boundRun = Undef.with(undefined).run();
		const unboundRun = Undef.run();
		expect(await Undef.with(undefined).run()).toBe(false);
		expect(fn).toHaveBeenCalledTimes(2);
		gate.resolve();
		await Promise.all([boundRun, unboundRun]);
	});
});

describe('ActionRegistry', () => {
	it('attach exposes an action via list, detach removes it', () => {
		const reg = new ActionRegistry();
		const a = makeAction('x');
		const b = makeAction('y');
		const off = attach(reg, a, b);
		expect(byId(reg, 'x')).toBe(a);
		expect(listOf(reg)).toEqual([b, a]);
		off();
		expect(byId(reg, 'x')).toBeUndefined();
		expect(listOf(reg)).toHaveLength(0);
	});

	it('newest attach wins, and list carries one entry per id', () => {
		const reg = new ActionRegistry();
		const bottom = makeAction('x', 'bottom');
		const top = makeAction('x', 'top');
		const offBottom = attach(reg, bottom);
		const offTop = attach(reg, top);
		expect(listOf(reg)).toEqual([top]);
		offTop();
		offBottom();
	});

	it('list carries one entry per (id, arg) for bound actions', () => {
		const reg = new ActionRegistry();
		const Param = new Action<string>({ id: 'p', title: 'P', run: () => {} });
		const a1 = Param.with('a');
		const a2 = Param.with('a');
		const b = Param.with('b');
		const off = attach(reg, a1, a2, b);
		expect(listOf(reg)).toEqual([b, a2]);
		off();
		expect(listOf(reg)).toHaveLength(0);
	});

	it('detaching the newest reveals the one it shadowed', () => {
		const reg = new ActionRegistry();
		const bottom = makeAction('x', 'bottom');
		const top = makeAction('x', 'top');
		const offBottom = attach(reg, bottom);
		const offTop = attach(reg, top);
		expect(byId(reg, 'x')).toBe(top);
		offTop();
		expect(byId(reg, 'x')).toBe(bottom);
		offBottom();
		expect(byId(reg, 'x')).toBeUndefined();
	});

	it('detaching a shadowed entry leaves the newest active', () => {
		const reg = new ActionRegistry();
		const bottom = makeAction('x', 'bottom');
		const top = makeAction('x', 'top');
		const offBottom = attach(reg, bottom);
		const offTop = attach(reg, top);
		offBottom();
		expect(byId(reg, 'x')).toBe(top);
		offTop();
	});

	it('tracking effects re-run on attach and detach', () => {
		const reg = new ActionRegistry();
		const seen: string[][] = [];
		const cleanup = $effect.root(() => {
			$effect(() => {
				seen.push(listOf(reg).map((a) => a.id));
			});
		});
		flushSync();
		expect(seen).toEqual([[]]);
		const off = attach(reg, makeAction('x'));
		flushSync();
		expect(seen).toEqual([[], ['x']]);
		off();
		flushSync();
		expect(seen).toEqual([[], ['x'], []]);
		cleanup();
	});

	it('constructing an Action does not attach it', () => {
		makeAction('r.unattached');
		expect(byId(actions, 'r.unattached')).toBeUndefined();
	});
});

describe('ActionRegistry.dispatchKeyEvent', () => {
	it('leaves a key alone that something under the focus took already', () => {
		const reg = new ActionRegistry();
		const run = vi.fn();
		const detach = attach(
			reg,
			new Action({ id: 'a.taken', title: 'T', shortcut: { keys: ['j'] }, run })
		);
		const ev = { ...fakeEvent({ key: 'j' }), defaultPrevented: true } as KeyboardEvent;
		expect(reg.dispatchKeyEvent(ev)).toBe(false);
		expect(run).not.toHaveBeenCalled();
		detach();
	});

	it('fires an attached action on its keypress', () => {
		const fn = vi.fn();
		const Tool = new Action({
			id: 'k.shortcut',
			title: 'Shortcut',
			shortcut: { keys: ['F8'] },
			run: fn
		});
		const off = attach(actions, Tool);
		expect(actions.dispatchKeyEvent(fakeEvent({ key: 'F8' }))).toBe(true);
		off();
		expect(fn).toHaveBeenCalledOnce();
	});

	it('prevents the default only when a binding fires', () => {
		const reg = new ActionRegistry();
		const Tool = new Action({
			id: 'k.prevent',
			title: 'Prevent',
			shortcut: { keys: ['F8'] },
			run: noopRun
		});
		const off = attach(reg, Tool);
		const hit = fakeEvent({ key: 'F8' });
		reg.dispatchKeyEvent(hit);
		expect(hit.preventDefault).toHaveBeenCalledOnce();
		const miss = fakeEvent({ key: 'F9' });
		reg.dispatchKeyEvent(miss);
		expect(miss.preventDefault).not.toHaveBeenCalled();
		off();
	});

	it('most-recent attach wins on key collision in the same layer', () => {
		vi.spyOn(console, 'warn').mockImplementation(() => {});
		const reg = new ActionRegistry();
		const fnA = vi.fn();
		const fnB = vi.fn();
		const A = new Action({
			id: 'a',
			title: 'A',
			shortcut: { keys: ['Mod+S'] },
			run: fnA
		});
		const B = new Action({
			id: 'b',
			title: 'B',
			shortcut: { keys: ['Mod+S'] },
			run: fnB
		});
		const offA = attach(reg, A);
		const offB = attach(reg, B);
		reg.dispatchKeyEvent(fakeEvent({ key: 's', ...modKey }));
		expect(fnB).toHaveBeenCalledOnce();
		expect(fnA).not.toHaveBeenCalled();
		offB();
		offA();
	});

	it('a when-false inner binding falls through to the outer one', () => {
		const reg = new ActionRegistry();
		const exit = vi.fn();
		const close = vi.fn();
		let dialogOpen = false;
		const ExitEditor = new Action({
			id: 'editor.exit',
			title: 'Exit editor',
			shortcut: { keys: ['esc'] },
			run: exit
		});
		const CloseDialog = new Action({
			id: 'dialog.close',
			title: 'Close dialog',
			shortcut: { keys: ['esc'] },
			when: () => dialogOpen,
			run: close
		});
		const offOuter = attach(reg, ExitEditor);
		const offInner = attach(reg, CloseDialog);

		reg.dispatchKeyEvent(fakeEvent({ key: 'Escape' }));
		expect(close).not.toHaveBeenCalled();
		expect(exit).toHaveBeenCalledOnce();

		dialogOpen = true;
		reg.dispatchKeyEvent(fakeEvent({ key: 'Escape' }));
		expect(close).toHaveBeenCalledOnce();
		expect(exit).toHaveBeenCalledOnce();

		offInner();
		offOuter();
	});

	it('detaching the inner binding hands the key back to the outer', () => {
		vi.spyOn(console, 'warn').mockImplementation(() => {});
		const reg = new ActionRegistry();
		const exit = vi.fn();
		const close = vi.fn();
		const ExitEditor = new Action({
			id: 'editor.exit',
			title: 'Exit editor',
			shortcut: { keys: ['esc'] },
			run: exit
		});
		const CloseDialog = new Action({
			id: 'dialog.close',
			title: 'Close dialog',
			shortcut: { keys: ['esc'] },
			run: close
		});
		const offOuter = attach(reg, ExitEditor);
		const offInner = attach(reg, CloseDialog);

		reg.dispatchKeyEvent(fakeEvent({ key: 'Escape' }));
		expect(close).toHaveBeenCalledOnce();
		expect(exit).not.toHaveBeenCalled();

		offInner();
		reg.dispatchKeyEvent(fakeEvent({ key: 'Escape' }));
		expect(exit).toHaveBeenCalledOnce();
		offOuter();
	});

	it('skips a binding from a layer below the current top', async () => {
		const reg = new ActionRegistry();
		const fn = vi.fn();
		const Below = new Action({
			id: 'x',
			title: 'X',
			shortcut: { keys: ['Mod+S'] },
			run: fn
		});
		const off = attach(reg, Below);
		const { pushLayer } = await import('./layers.svelte');
		const pop = pushLayer();
		const keyEv = fakeEvent({ key: 's', ...modKey });
		expect(reg.dispatchKeyEvent(keyEv)).toBe(false);
		expect(fn).not.toHaveBeenCalled();
		expect(keyEv.preventDefault).not.toHaveBeenCalled();
		pop();
		off();
	});

	it('attachGlobal binds a shortcut that survives a pushed layer', async () => {
		const fn = vi.fn();
		const Global = new Action({
			id: 'k.global',
			title: 'Global',
			shortcut: { keys: ['F9'] },
			run: fn
		});
		const cleanup = actions.attachGlobal([Global])();
		const { pushLayer } = await import('./layers.svelte');
		const pop = pushLayer();
		expect(actions.dispatchKeyEvent(fakeEvent({ key: 'F9' }))).toBe(true);
		pop();
		if (typeof cleanup === 'function') cleanup();
		expect(fn).toHaveBeenCalledOnce();
	});

	it('modal-layer binding shadows a global binding on the same key', async () => {
		const reg = new ActionRegistry();
		const globalFn = vi.fn();
		const modalFn = vi.fn();
		const Palette = new Action({
			id: 'palette',
			title: 'Palette',
			shortcut: { keys: ['Mod+K'] },
			run: globalFn
		});
		const ModalK = new Action({
			id: 'modal.k',
			title: 'Modal K',
			shortcut: { keys: ['Mod+K'] },
			run: modalFn
		});
		const detachGlobal = reg.attachGlobal([Palette])();
		const { pushLayer } = await import('./layers.svelte');
		const pop = pushLayer();
		const offModal = attach(reg, ModalK);
		reg.dispatchKeyEvent(fakeEvent({ key: 'k', ...modKey }));
		expect(modalFn).toHaveBeenCalledOnce();
		expect(globalFn).not.toHaveBeenCalled();
		offModal();
		pop();
		if (typeof detachGlobal === 'function') detachGlobal();
	});

	it('when() filter blocks dispatch', () => {
		const reg = new ActionRegistry();
		const fn = vi.fn();
		const Blocked = new Action({
			id: 'x',
			title: 'X',
			shortcut: { keys: ['Mod+S'] },
			when: () => false,
			run: fn
		});
		const off = attach(reg, Blocked);
		expect(reg.dispatchKeyEvent(fakeEvent({ key: 's', ...modKey }))).toBe(false);
		expect(fn).not.toHaveBeenCalled();
		off();
	});

	it('a bound shortcut fires the handler with its bound arg', () => {
		const fn = vi.fn();
		const Keyed = new Action<string>({
			id: 'k.bound',
			title: 'Key',
			shortcut: { keys: ['F7'] },
			run: fn
		});
		const off = attach(actions, Keyed.with('baked'));
		expect(actions.dispatchKeyEvent(fakeEvent({ key: 'F7' }))).toBe(true);
		off();
		expect(fn).toHaveBeenCalledWith('baked');
	});

	it('multi-key shortcut binds every key and unbinds on detach', () => {
		const reg = new ActionRegistry();
		const fn = vi.fn();
		const Redo = new Action({
			id: 'doc.redo',
			title: 'Redo',
			shortcut: { keys: ['Mod+Shift+Z', 'Mod+Y'] },
			run: fn
		});
		const off = attach(reg, Redo);
		expect(reg.dispatchKeyEvent(fakeEvent({ key: 'z', shiftKey: true, ...modKey }))).toBe(true);
		expect(reg.dispatchKeyEvent(fakeEvent({ key: 'y', ...modKey }))).toBe(true);
		expect(fn).toHaveBeenCalledTimes(2);
		off();
		expect(reg.dispatchKeyEvent(fakeEvent({ key: 'z', shiftKey: true, ...modKey }))).toBe(false);
		expect(reg.dispatchKeyEvent(fakeEvent({ key: 'y', ...modKey }))).toBe(false);
	});

	it('warns on different-id collision in the same layer', () => {
		const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
		const reg = new ActionRegistry();
		const A = new Action({
			id: 'a',
			title: 'A',
			shortcut: { keys: ['Mod+S'] },
			run: noopRun
		});
		const B = new Action({
			id: 'b',
			title: 'B',
			shortcut: { keys: ['Mod+S'] },
			run: noopRun
		});
		attach(reg, A);
		attach(reg, B);
		expect(warn).toHaveBeenCalledOnce();
		expect(warn.mock.calls[0][0]).toMatch(/Mod\+S/);
	});

	it('does not warn on same-id shadowing', () => {
		const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
		const reg = new ActionRegistry();
		const A = new Action({
			id: 'a',
			title: 'A',
			shortcut: { keys: ['Mod+S'] },
			run: noopRun
		});
		attach(reg, A);
		attach(reg, A);
		expect(warn).not.toHaveBeenCalled();
	});

	it('does not warn on cross-layer collision', async () => {
		const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
		const reg = new ActionRegistry();
		const A = new Action({
			id: 'a',
			title: 'A',
			shortcut: { keys: ['Mod+S'] },
			run: noopRun
		});
		const B = new Action({
			id: 'b',
			title: 'B',
			shortcut: { keys: ['Mod+S'] },
			run: noopRun
		});
		attach(reg, A);
		const { pushLayer } = await import('./layers.svelte');
		const pop = pushLayer();
		attach(reg, B);
		expect(warn).not.toHaveBeenCalled();
		pop();
	});

	it('attaching a shortcut inside an effect does not re-trigger itself', () => {
		vi.spyOn(console, 'warn').mockImplementation(() => {});
		const reg = new ActionRegistry();
		const Keyed = new Action({
			id: 'e.loop',
			title: 'Keyed',
			shortcut: { keys: ['F5'] },
			run: noopRun
		});
		const cleanup = $effect.root(() => {
			$effect(() => {
				reg.attach([Keyed])();
			});
		});
		flushSync();
		expect(byId(reg, 'e.loop')).toBe(Keyed);
		cleanup();
	});

	it('does not warn on same-layer collision when either side has when()', () => {
		const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
		const reg = new ActionRegistry();
		const A = new Action({
			id: 'a',
			title: 'A',
			shortcut: { keys: ['Mod+S'] },
			when: () => true,
			run: noopRun
		});
		const B = new Action({
			id: 'b',
			title: 'B',
			shortcut: { keys: ['Mod+S'] },
			when: () => false,
			run: noopRun
		});
		attach(reg, A);
		attach(reg, B);
		expect(warn).not.toHaveBeenCalled();
	});
});

describe('ActionRegistry input-focus rule', () => {
	const inputTarget = { tagName: 'INPUT' };
	const textareaTarget = { tagName: 'TEXTAREA' };

	it('plain-key bindings skip in inputs by default', () => {
		const reg = new ActionRegistry();
		const fn = vi.fn();
		const Tool = new Action({
			id: 'tool.w',
			title: 'W',
			shortcut: { keys: ['w'] },
			run: fn
		});
		attach(reg, Tool);
		const keyEv = fakeEvent({ key: 'w', target: inputTarget });
		expect(reg.dispatchKeyEvent(keyEv)).toBe(false);
		expect(fn).not.toHaveBeenCalled();
		expect(keyEv.preventDefault).not.toHaveBeenCalled();
	});

	it('modifier-shortcut bindings fire in inputs by default', () => {
		const reg = new ActionRegistry();
		const fn = vi.fn();
		const Save = new Action({
			id: 'doc.save',
			title: 'Save',
			shortcut: { keys: ['Mod+S'] },
			run: fn
		});
		attach(reg, Save);
		expect(reg.dispatchKeyEvent(fakeEvent({ key: 's', target: inputTarget, ...modKey }))).toBe(
			true
		);
		expect(fn).toHaveBeenCalledOnce();
	});

	it('native-input-set shortcuts skip in inputs even with a modifier', () => {
		const reg = new ActionRegistry();
		const undoFn = vi.fn();
		const redoFn = vi.fn();
		const copyFn = vi.fn();
		const Undo = new Action({
			id: 'doc.undo',
			title: 'Undo',
			shortcut: { keys: ['Mod+Z'] },
			run: undoFn
		});
		const Redo = new Action({
			id: 'doc.redo',
			title: 'Redo',
			shortcut: { keys: ['Mod+Shift+Z'] },
			run: redoFn
		});
		const Copy = new Action({
			id: 'doc.copy',
			title: 'Copy',
			shortcut: { keys: ['Mod+C'] },
			run: copyFn
		});
		attach(reg, Undo, Redo, Copy);
		reg.dispatchKeyEvent(fakeEvent({ key: 'z', target: textareaTarget, ...modKey }));
		reg.dispatchKeyEvent(
			fakeEvent({ key: 'z', target: textareaTarget, shiftKey: true, ...modKey })
		);
		reg.dispatchKeyEvent(fakeEvent({ key: 'c', target: textareaTarget, ...modKey }));
		expect(undoFn).not.toHaveBeenCalled();
		expect(redoFn).not.toHaveBeenCalled();
		expect(copyFn).not.toHaveBeenCalled();
	});

	it('native-input-set shortcuts still fire on non-text controls', () => {
		const reg = new ActionRegistry();
		const fn = vi.fn();
		const Undo = new Action({
			id: 'doc.undo.checkbox',
			title: 'Undo',
			shortcut: { keys: ['Mod+Z'] },
			run: fn
		});
		attach(reg, Undo);
		expect(
			reg.dispatchKeyEvent(
				fakeEvent({
					key: 'z',
					target: { tagName: 'INPUT', type: 'checkbox' },
					...modKey
				})
			)
		).toBe(true);
		expect(fn).toHaveBeenCalledOnce();
	});

	it('allowInInputs:true overrides the default skip', () => {
		const reg = new ActionRegistry();
		const fn = vi.fn();
		const Cancel = new Action({
			id: 'modal.cancel',
			title: 'Cancel',
			shortcut: { keys: ['Escape'], allowInInputs: true },
			run: fn
		});
		attach(reg, Cancel);
		expect(reg.dispatchKeyEvent(fakeEvent({ key: 'Escape', target: inputTarget }))).toBe(true);
		expect(fn).toHaveBeenCalledOnce();
	});
});

describe('shortcut validation', () => {
	it('warns on a modifier-only shortcut', () => {
		const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
		new Action({
			id: 'bad.modifier-only',
			title: 'Bad',
			shortcut: { keys: ['Mod+Shift'] },
			run: noopRun
		});
		expect(warn).toHaveBeenCalledOnce();
		expect(warn.mock.calls[0][0]).toMatch(/no non-modifier key/);
	});

	it('warns on an empty shortcut token', () => {
		const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
		new Action({
			id: 'bad.empty-token',
			title: 'Bad',
			shortcut: { keys: ['Mod+'] },
			run: noopRun
		});
		expect(warn).toHaveBeenCalledOnce();
		expect(warn.mock.calls[0][0]).toMatch(/empty token/);
	});

	it('validates each entry of a shortcut array', () => {
		const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
		new Action({
			id: 'bad.array',
			title: 'Bad',
			shortcut: { keys: ['Mod+S', 'Mod+Shift'] },
			run: noopRun
		});
		expect(warn).toHaveBeenCalledOnce();
	});

	it('passes a well-formed shortcut without warning', () => {
		const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
		new Action({
			id: 'ok.simple',
			title: 'OK',
			shortcut: { keys: ['Mod+S'] },
			run: noopRun
		});
		expect(warn).not.toHaveBeenCalled();
	});

	it('does not re-validate a bound clone', () => {
		const Bad = new Action({
			id: 'bad.once',
			title: 'Bad',
			shortcut: { keys: ['Mod+Shift'] },
			run: noopRun
		});
		const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
		Bad.with(undefined);
		expect(warn).not.toHaveBeenCalled();
	});
});

describe('telemetry', () => {
	function record(): { events: ActionEvent[]; off: () => void } {
		const events: ActionEvent[] = [];
		const off = subscribe((ev: InteractionEvent) => {
			if (ev.kind.startsWith('action.')) events.push(ev as ActionEvent);
		});
		return { events, off };
	}

	it('emits a start/end pair on one trace, tagged control', async () => {
		const { events, off } = record();
		await new Action({ id: 't.ok', title: 'OK', run: noopRun }).run();
		off();
		expect(events.map((e) => e.kind)).toEqual(['action.run.start', 'action.run.end']);
		expect(events.map((e) => e.source)).toEqual(['control', 'control']);
		expect(events[0].traceId).toBe(events[1].traceId);
		expect(events[0].actionId).toBe('t.ok');
	});

	it('tags a keyboard dispatch as keyboard and shares the lookup trace', () => {
		const reg = new ActionRegistry();
		const Tool = new Action({
			id: 't.key',
			title: 'Tool',
			shortcut: { keys: ['F6'] },
			run: noopRun
		});
		const offAttach = attach(reg, Tool);
		const { events, off } = record();
		reg.dispatchKeyEvent(fakeEvent({ key: 'F6' }));
		off();
		offAttach();
		expect(events.map((e) => e.kind)).toEqual([
			'action.lookup',
			'action.run.start',
			'action.run.end'
		]);
		expect(events[1].source).toBe('keyboard');
		expect(new Set(events.map((e) => e.traceId)).size).toBe(1);
		expect(events[0].shortcut).toBe('F6');
		expect(events[1].mods).toEqual({ shift: false, alt: false, mod: false });
	});

	it('emits one empty lookup for an unmatched key', () => {
		const reg = new ActionRegistry();
		const { events, off } = record();
		expect(reg.dispatchKeyEvent(fakeEvent({ key: 'F7' }))).toBe(false);
		off();
		expect(events.map((e) => e.kind)).toEqual(['action.lookup']);
		expect(events[0].actionId).toBe('');
		expect(events[0].shortcut).toBe('F7');
	});

	it('emits nothing for a modifier-only press', () => {
		const reg = new ActionRegistry();
		const { events, off } = record();
		expect(reg.dispatchKeyEvent(fakeEvent({ key: 'Shift', shiftKey: true }))).toBe(false);
		off();
		expect(events).toHaveLength(0);
	});

	it('emits a single skip and no run when when() is false', async () => {
		const { events, off } = record();
		const Blocked = new Action({
			id: 't.blocked',
			title: 'Blocked',
			when: () => false,
			run: noopRun
		});
		expect(await Blocked.run()).toBe(false);
		off();
		expect(events.map((e) => e.kind)).toEqual(['action.skip']);
		expect(events[0].skipReason).toBe('when-false');
	});

	it('emits action.error instead of run.end when the handler throws', async () => {
		vi.spyOn(console, 'error').mockImplementation(() => {});
		const { events, off } = record();
		await new Action({
			id: 't.err',
			title: 'Err',
			run: () => {
				throw new Error('boom');
			}
		}).run();
		off();
		expect(events.map((e) => e.kind)).toEqual(['action.run.start', 'action.error']);
		expect(events[1].error).toContain('boom');
	});
});
