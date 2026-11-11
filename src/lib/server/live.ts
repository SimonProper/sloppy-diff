import { error, isHttpError } from '@sveltejs/kit';

/** A stream the page can follow: its values as they come, until it's done or `signal` aborts. */
export type Stream<A = never, V = unknown> = (args: A, signal: AbortSignal) => AsyncIterable<V>;

/**
 * What a page's connection carries, one JSON object an event: first the connection's id, then
 * each stream's values by the id the page gave it, how it ended, and why when it failed.
 */
export type LiveEvent =
	| { conn: string }
	| { id: string; value: unknown }
	| { id: string; end: true }
	| { id: string; error: { status: number; message: string } };

/** keeps the connection from being taken for dead by whatever sits between */
const PING_MS = 30_000;

interface Connection {
	send: (event: LiveEvent) => void;
	running: Map<string, AbortController>;
	/** let go, maybe before the command following it was handled: never started then */
	left: Set<string>;
}

/**
 * Every stream a page follows, sent down one connection of its own rather than one each: a
 * browser keeps only six open to a host, the requests after them wait for one to close.
 * Followed and let go by commands, the streams stopped when the connection closes.
 * `connections` outlives the hub where it's made again, a dev server reloading its code.
 */
export function createHub(
	streams: Record<string, Stream<never>>,
	connections = new Map<string, Connection>()
) {
	/** A page's connection, as server-sent events. */
	function open(): Response {
		const conn = crypto.randomUUID();
		const running = new Map<string, AbortController>();
		const left = new Set<string>();
		let ping: ReturnType<typeof setInterval>;
		const close = () => {
			clearInterval(ping);
			for (const stop of running.values()) stop.abort();
			connections.delete(conn);
		};
		const body = new ReadableStream<string>({
			start(controller) {
				const send = (event: LiveEvent) => controller.enqueue(`data: ${JSON.stringify(event)}\n\n`);
				connections.set(conn, { send, running, left });
				send({ conn });
				ping = setInterval(() => controller.enqueue(': ping\n\n'), PING_MS);
			},
			cancel: close
		});
		return new Response(body.pipeThrough(new TextEncoderStream()), {
			headers: { 'content-type': 'text/event-stream', 'cache-control': 'no-cache' }
		});
	}

	/** Starts `name` for the connection, its values sent as `id`'s. */
	function follow(conn: string, id: string, name: string, args: unknown) {
		const connection = connections.get(conn);
		// gone: the page connects again and follows everything again on the new one
		if (!connection) error(404, 'Not connected');
		const stream = Object.hasOwn(streams, name) ? streams[name] : undefined;
		if (!stream) error(400, `No stream called ${name}`);
		const { send, running, left } = connection;
		// the two commands are separate requests, handled in whichever order they arrive
		if (left.delete(id)) return;
		running.get(id)?.abort();
		const stop = new AbortController();
		running.set(id, stop);
		void (async () => {
			try {
				for await (const value of stream(args as never, stop.signal)) {
					if (stop.signal.aborted) return;
					send({ id, value });
				}
				if (!stop.signal.aborted) send({ id, end: true });
			} catch (e) {
				if (stop.signal.aborted) return;
				send({
					id,
					error: isHttpError(e)
						? { status: e.status, message: e.body.message }
						: { status: 500, message: e instanceof Error ? e.message : String(e) }
				});
			} finally {
				if (running.get(id) === stop) running.delete(id);
			}
		})();
	}

	/** Stops following `id`. */
	function leave(conn: string, id: string) {
		const connection = connections.get(conn);
		if (!connection) return;
		connection.left.add(id);
		connection.running.get(id)?.abort();
		connection.running.delete(id);
	}

	return { open, follow, leave };
}
