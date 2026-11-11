import { error, isHttpError } from '@sveltejs/kit';
import { createSubscriber } from 'svelte/reactivity';
import type { LiveEvent } from '$lib/server/live';
import type { Streams } from '$lib/server/streams';
import { followStream, leaveStream } from './live.remote';

/**
 * The page's side of createHub: every stream it follows down one connection, rather than a
 * request held open for each, which a browser allows only six of.
 */

type Name = keyof Streams;
export type Args<N extends Name> = Parameters<Streams[N]>[0];
export type Value<N extends Name> =
	ReturnType<Streams[N]> extends AsyncIterable<infer V> ? V : never;

interface Handlers<V> {
	value: (value: V) => void;
	/** followed, again from the start after a lost connection */
	start?: () => void;
	/** done, or failed with an HttpError */
	end?: (error?: unknown) => void;
}

const following = new Map<string, { name: Name; args: unknown; on: Handlers<unknown> }>();
let source: EventSource | undefined;
let conn: string | undefined;
let next = 0;
let retry: ReturnType<typeof setTimeout> | undefined;

function connect() {
	source?.close();
	conn = undefined;
	const opened = new EventSource('/live');
	source = opened;
	// a lost connection comes back by itself as a new one, everything followed again on it.
	// Not after an error answer, the server reloading say: opened again in a moment then
	opened.onerror = () => {
		conn = undefined;
		if (opened.readyState === EventSource.CLOSED && source === opened) reconnect();
	};
	opened.onmessage = (message) => {
		const event: LiveEvent = JSON.parse(message.data);
		if ('conn' in event) {
			conn = event.conn;
			for (const id of following.keys()) send(id);
			return;
		}
		const followed = following.get(event.id);
		if (!followed) return;
		if ('value' in event) return followed.on.value(event.value);
		following.delete(event.id);
		followed.on.end?.('error' in event ? httpError(event.error) : undefined);
	};
}

/** Connects again in a moment, once however many ask. */
function reconnect() {
	conn = undefined;
	retry ??= setTimeout(() => {
		retry = undefined;
		connect();
	}, 1000);
}

function send(id: string) {
	const followed = following.get(id);
	if (!followed || !conn) return;
	const on = conn;
	followed.on.start?.();
	followStream({ conn, id, name: followed.name, args: followed.args }).catch((e) => {
		// the server lost the connection or couldn't be reached, restarted say: connected again,
		// it's followed again
		if (!isHttpError(e) || e.status === 404) {
			if (on === conn) reconnect();
		} else if (following.get(id) === followed) {
			following.delete(id);
			followed.on.end?.(e);
		}
	});
}

function httpError({ status, message }: { status: number; message: string }) {
	try {
		error(status, message);
	} catch (e) {
		return e;
	}
}

/** Follows `name` until it ends or the function returned is called. */
export function follow<N extends Name>(name: N, args: Args<N>, on: Handlers<Value<N>>): () => void {
	const id = String(++next);
	following.set(id, { name, args, on: on as Handlers<unknown> });
	if (!source) connect();
	else send(id);
	return () => {
		if (following.delete(id) && conn) leaveStream({ conn, id }).catch(() => {});
	};
}

/** A stream's values one after another, until it ends; it's let go when the loop is left. */
export async function* stream<N extends Name>(name: N, args: Args<N>): AsyncGenerator<Value<N>> {
	const queue: Value<N>[] = [];
	let ended: { error?: unknown } | undefined;
	let wake: (() => void) | undefined;
	const leave = follow(name, args, {
		value: (value) => (queue.push(value), wake?.()),
		end: (error) => ((ended = { error }), wake?.())
	});
	try {
		for (;;) {
			while (queue.length) yield queue.shift()!;
			if (ended) {
				if (ended.error) throw ended.error;
				return;
			}
			await new Promise<void>((resolve) => (wake = resolve));
		}
	} finally {
		leave();
	}
}

const shared = new Map<string, Live<Name>>();

class Live<N extends Name> {
	#current = $state<Value<N>>();
	#error = $state<unknown>();
	#subscribe: () => void;

	constructor(name: N, args: Args<N>, key: string) {
		this.name = name;
		// followed while an effect reads it, let go a moment after the last one stops, shared
		// meanwhile
		this.#subscribe = createSubscriber(() => {
			shared.set(key, this);
			const start = () =>
				follow(name, args, {
					value: (value) => ((this.#current = value), (this.#error = undefined)),
					end: (error) => void (error && (this.#error = error))
				});
			let leave = start();
			this.#again = () => (leave(), (leave = start()));
			return () => {
				leave();
				this.#again = undefined;
				if (shared.get(key) === this) shared.delete(key);
			};
		});
	}

	#again: (() => void) | undefined;
	readonly name: N;

	/** Follows it again from the start, for what the server can't tell has changed. */
	reconnect() {
		this.#again?.();
	}

	/** the latest value, undefined until the first */
	get current() {
		this.#subscribe();
		return this.#current;
	}

	get error() {
		this.#subscribe();
		return this.#error;
	}
}

/** A stream's latest value, one follower for everyone asking with the same arguments. */
export function live<N extends Name>(name: N, args: Args<N>): Live<N> {
	const key = JSON.stringify([name, args]);
	return (shared.get(key) ?? new Live(name, args, key)) as Live<N>;
}

/**
 * Follows every `name` on the page again from the start, for what the server can't tell has
 * changed: a write to GitHub, which `invalidateAll` no longer reaches.
 */
export function reconnectAll(name: Name) {
	for (const followed of shared.values()) if (followed.name === name) followed.reconnect();
}
