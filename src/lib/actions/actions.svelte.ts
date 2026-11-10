import type { IconName } from '$lib/icons';
import { untrack } from 'svelte';
import { SvelteSet } from 'svelte/reactivity';
import {
	emit,
	makeTraceId,
	type ActionEvent,
	type ActionKind,
	type ModInfo,
	type SkipReason,
	type Source
} from './interactionEvents';
import {
	ariaKeyshortcuts,
	canonicalFromEvent,
	isInputTarget,
	isNativeTabTarget,
	parseShortcut,
	shortcutParts,
	shortcutText,
	shouldFireInInput,
	validateShortcut,
	type Shortcut,
	type ShortcutPart
} from './keybindings.svelte';
import { currentLayer, type Layer, LayerGlobal, type RegLayer } from './layers.svelte';

interface ActionContext<A> {
	arg: A;
	isRunning: boolean;
}

type Dynamic<T, A> = T | ((ctx: ActionContext<A>) => T);

interface ActionSpec<A = void> {
	id: string;
	title: Dynamic<string, A>;
	description?: Dynamic<string | undefined, A>;
	formatArgument?: (arg: A) => string;
	icon?: Dynamic<IconName, A>;
	shortcut?: Shortcut;
	when?: (args: A) => boolean;
	run: (args: A) => void;
}

const Unbound = Symbol('action.unbound');

function isThenable(value: unknown): value is PromiseLike<unknown> {
	return !!value && typeof (value as PromiseLike<unknown>).then === 'function';
}

type EmitExtra = Partial<Omit<ActionEvent, 'kind' | 'traceId' | 'actionId' | 'timestamp'>>;

function emitAction(
	kind: ActionKind,
	traceId: string,
	actionId: string,
	extra: EmitExtra = {}
): void {
	emit({
		kind,
		traceId,
		actionId,
		timestamp: performance.now(),
		layer: currentLayer(),
		...extra
	});
}

export class Action<A = void> {
	readonly #spec: ActionSpec<A>;
	readonly #bound: { arg: A } | undefined;
	readonly #running: SvelteSet<unknown>;

	readonly keys: string[];
	readonly canonicals: string[];
	readonly id: string;
	readonly isConditional: boolean;
	readonly allowInInputs: boolean | undefined;
	readonly keycaps: ShortcutPart[][] | undefined;
	readonly ariaKeys: string | undefined;
	/** its first shortcut as text, for a tooltip */
	readonly hint: string | undefined;

	readonly isRunning: boolean = $derived.by(() =>
		this.#bound ? this.#running.has(this.#bound.arg) : this.#running.size > 0
	);

	readonly label: string = $derived.by(() => this.#resolve(this.#spec.title));

	readonly description: string | undefined = $derived.by(() =>
		this.#resolve(this.#spec.description)
	);

	readonly formattedArg: string | undefined = $derived.by(() =>
		this.#bound && this.#spec.formatArgument
			? this.#spec.formatArgument(this.#bound.arg)
			: undefined
	);

	readonly icon: IconName | undefined = $derived.by(() => this.#resolve(this.#spec.icon));

	constructor(
		spec: ActionSpec<A>,
		bound?: { arg: A },
		running: SvelteSet<unknown> = new SvelteSet()
	) {
		this.#spec = spec;
		this.#bound = bound;
		this.#running = running;
		this.keys = spec.shortcut?.keys ?? [];
		this.canonicals = this.keys.map(parseShortcut);
		this.id = spec.id;
		this.isConditional = !!spec.when;
		this.allowInInputs = spec.shortcut?.allowInInputs;
		this.keycaps = this.keys.length ? this.keys.map(shortcutParts) : undefined;
		this.ariaKeys = this.keys.length ? ariaKeyshortcuts(this.keys) : undefined;
		this.hint = this.keys.length ? shortcutText(this.keys[0]) : undefined;
		if (import.meta.env.DEV && !bound) {
			for (const key of this.keys) {
				const issue = validateShortcut(key);
				if (issue) console.warn(`[actions] "${spec.id}" ${issue}`);
			}
		}
	}

	with(arg: A): Action<void> {
		return new Action(this.#spec, { arg }, this.#running) as unknown as Action<void>;
	}

	get #arg(): A {
		return this.#bound?.arg as A;
	}

	get argKey(): unknown {
		return this.#bound ? this.#bound.arg : Unbound;
	}

	get isBound(): boolean {
		return !!this.#bound;
	}

	#resolve<T>(value: Dynamic<T, A>): T {
		if (typeof value !== 'function') return value;
		const fn = value as (ctx: ActionContext<A>) => T;
		return fn({ arg: this.#arg, isRunning: this.isRunning });
	}

	get isAvailable(): boolean {
		return this.#spec.when?.(this.#arg) ?? true;
	}

	async run(
		source: Source = 'control',
		traceId: string = makeTraceId(),
		mods?: ModInfo
	): Promise<boolean> {
		const key = this.argKey;
		if (!this.isAvailable) {
			emitAction('action.skip', traceId, this.id, {
				source,
				mods,
				skipReason: 'when-false'
			});
			return false;
		}
		if (this.#running.has(key)) {
			emitAction('action.skip', traceId, this.id, {
				source,
				mods,
				skipReason: 'already-running'
			});
			return false;
		}
		const t0 = performance.now();
		emitAction('action.run.start', traceId, this.id, { source, mods });
		try {
			const result = this.#spec.run(this.#arg);
			if (isThenable(result)) {
				this.#running.add(key);
				await result;
			}
			emitAction('action.run.end', traceId, this.id, {
				source,
				durationMs: performance.now() - t0
			});
		} catch (err) {
			emitAction('action.error', traceId, this.id, {
				source,
				error: String(err)
			});
			console.error(`[actions] "${this.id}" failed:`, err);
		} finally {
			this.#running.delete(key);
		}
		return true;
	}
}

export type ActionAttachment = () => () => void;

interface Registration {
	action: Action;
	layer: RegLayer;
}

function skipReason(
	action: Action,
	layer: RegLayer,
	layerTop: Layer,
	canonical: string,
	inInput: boolean
): SkipReason | null {
	if (layer !== layerTop && layer !== LayerGlobal) return 'wrong-layer';
	if (inInput && !shouldFireInInput(canonical, action.allowInInputs)) {
		return 'in-input';
	}
	if (!action.isAvailable) return 'when-false';
	return null;
}

export class ActionRegistry {
	#live: SvelteSet<Registration> = new SvelteSet();

	groupsAt(layer: Layer): Map<string, Action[]> {
		const out = new Map<string, Action[]>();
		for (const reg of [...this.#live].reverse()) {
			if (reg.layer !== layer && reg.layer !== LayerGlobal) continue;
			const { id, argKey } = reg.action;
			const group = out.get(id) ?? [];
			if (group.some((a) => a.argKey === argKey)) continue;
			group.push(reg.action);
			out.set(id, group);
		}
		return out;
	}

	attach(actions: Action[]): ActionAttachment {
		return this.#attachAt(actions, currentLayer);
	}

	attachGlobal(actions: Action[]): ActionAttachment {
		return this.#attachAt(actions, () => LayerGlobal);
	}

	dispatchKeyEvent(ev: KeyboardEvent): boolean {
		// what's under the focus took the key already: a list's arrows, a field's Enter
		if (ev.defaultPrevented) return false;
		const canonical = canonicalFromEvent(ev);
		if (!canonical || canonical.endsWith('+')) return false;
		if (isNativeTabTarget(canonical, ev.target)) return false;
		const traceId = makeTraceId();
		const layerTop = currentLayer();
		const mods = {
			shift: ev.shiftKey,
			alt: ev.altKey,
			mod: ev.metaKey || ev.ctrlKey
		};
		const matches = [...this.#live].filter((reg) => reg.action.canonicals.includes(canonical));
		if (matches.length === 0) {
			emitAction('action.lookup', traceId, '', {
				layer: layerTop,
				shortcut: canonical,
				mods
			});
			return false;
		}
		const inInput = isInputTarget(ev.target);
		for (const { action, layer } of matches.reverse()) {
			emitAction('action.lookup', traceId, action.id, {
				layer,
				shortcut: canonical,
				mods
			});
			const skip = skipReason(action, layer, layerTop, canonical, inInput);
			if (skip) {
				emitAction('action.skip', traceId, action.id, {
					layer,
					shortcut: canonical,
					mods,
					skipReason: skip
				});
				continue;
			}
			ev.preventDefault();
			void action.run('keyboard', traceId, mods);
			return true;
		}
		return false;
	}

	#attachAt(actions: Action[], layer: () => RegLayer): ActionAttachment {
		return () => {
			const at = layer();
			const regs = actions.map((action) => ({ action, layer: at }));
			for (const reg of regs) {
				if (import.meta.env.DEV) untrack(() => this.#warnOnConflict(reg));
				this.#live.add(reg);
			}
			return () => {
				for (const reg of regs) this.#live.delete(reg);
			};
		};
	}

	#warnOnConflict(reg: Registration): void {
		reg.action.canonicals.forEach((canonical, i) => {
			for (const existing of this.#live) {
				if (existing.layer !== reg.layer) continue;
				if (!existing.action.canonicals.includes(canonical)) continue;
				if (existing.action.id === reg.action.id) continue;
				if (existing.action.isConditional || reg.action.isConditional) {
					continue;
				}
				console.warn(
					`[actions] key "${reg.action.keys[i]}" now bound by both ` +
						`"${existing.action.id}" and "${reg.action.id}" in the ` +
						`same layer; most recent wins`
				);
				break;
			}
		});
	}
}

export const actions = new ActionRegistry();

export function mountKeybindingDispatcher(): () => void {
	const handler = (ev: KeyboardEvent) => {
		actions.dispatchKeyEvent(ev);
	};
	window.addEventListener('keydown', handler);
	return () => window.removeEventListener('keydown', handler);
}
