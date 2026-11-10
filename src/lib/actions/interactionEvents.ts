// Observability bus for the action dispatcher (actions.svelte.ts). Subscribers
// (the console logger) read everything.

import type { RegLayer } from './layers.svelte';

export type ActionKind =
	'action.lookup' | 'action.skip' | 'action.run.start' | 'action.run.end' | 'action.error';

export type Source = 'keyboard' | 'control';

export type SkipReason = 'when-false' | 'wrong-layer' | 'in-input' | 'already-running';

export interface ModInfo {
	shift: boolean;
	alt: boolean;
	mod: boolean;
}

export interface BaseEvent {
	traceId: string;
	timestamp: number;
	layer: RegLayer;
}

export interface ActionEvent extends BaseEvent {
	kind: ActionKind;
	actionId: string;
	source?: Source;
	shortcut?: string;
	durationMs?: number;
	error?: string;
	skipReason?: SkipReason;
	mods?: ModInfo;
}

export type InteractionEvent = ActionEvent;

type Listener = (ev: InteractionEvent) => void;
const listeners = new Set<Listener>();

export function emit(ev: InteractionEvent): void {
	for (const l of listeners) l(ev);
}

export function subscribe(l: Listener): () => void {
	listeners.add(l);
	return () => listeners.delete(l);
}

let traceCounter = 0;
export function makeTraceId(): string {
	traceCounter = (traceCounter + 1) % 0xffffff;
	return traceCounter.toString(36).padStart(4, '0');
}

// Default subscriber that prints a one-line summary per event.
// Call once on app startup (e.g. inside a dev-only effect).
export function mountConsoleLogger(): () => void {
	return subscribe((ev) => {
		const tag = `[${ev.traceId}]`;
		const verb = ev.kind.slice('action.'.length);
		const dur = ev.durationMs !== undefined ? ` ${ev.durationMs.toFixed(1)}ms` : '';
		const reason = ev.skipReason ? ` (${ev.skipReason})` : '';
		const err = ev.error ? ` error=${ev.error}` : '';
		const via = ev.source ? ` via ${ev.source}` : '';
		console.log(
			`%c${tag} action ${verb} ${ev.actionId} (layer ${String(ev.layer)})` +
				`${via}${reason}${dur}${err}`,
			colorFor(ev.kind)
		);
	});
}

function colorFor(kind: ActionKind): string {
	switch (kind) {
		case 'action.run.end':
			return 'color:#10b981';
		case 'action.run.start':
			return 'color:#3b82f6';
		case 'action.skip':
			return 'color:#6b7280';
		case 'action.error':
			return 'color:#f43f5e';
		default:
			return 'color:#a3a3a3';
	}
}
