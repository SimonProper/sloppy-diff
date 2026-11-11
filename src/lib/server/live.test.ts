import { error } from '@sveltejs/kit';
import { expect, test } from 'vitest';
import { createHub, type LiveEvent } from './live';

/** The events a connection sends, read as they come. */
function read(response: Response) {
	const reader = response.body!.pipeThrough(new TextDecoderStream()).getReader();
	let buffered = '';
	return {
		async next(): Promise<LiveEvent> {
			for (;;) {
				const end = buffered.indexOf('\n\n');
				if (end >= 0) {
					const chunk = buffered.slice(0, end);
					buffered = buffered.slice(end + 2);
					if (chunk.startsWith('data: ')) return JSON.parse(chunk.slice(6));
					continue;
				}
				const { value, done } = await reader.read();
				if (done) throw new Error('closed');
				buffered += value;
			}
		},
		close: () => reader.cancel()
	};
}

test('streams go down one connection by id, stop when let go or when it closes', async () => {
	const stopped: string[] = [];
	const hub = createHub({
		async *count({ to }: { to: number }) {
			for (let n = 1; n <= to; n++) yield n;
		},
		async *forever({ name }: { name: string }, signal: AbortSignal) {
			yield 'first';
			await new Promise((resolve) => signal.addEventListener('abort', resolve));
			stopped.push(name);
		},
		async *missing() {
			error(404, 'Not there');
		}
	});
	const events = read(hub.open());
	const { conn } = (await events.next()) as { conn: string };

	hub.follow(conn, 'a', 'count', { to: 2 });
	expect(await events.next()).toEqual({ id: 'a', value: 1 });
	expect(await events.next()).toEqual({ id: 'a', value: 2 });
	expect(await events.next()).toEqual({ id: 'a', end: true });

	hub.follow(conn, 'b', 'missing', {});
	expect(await events.next()).toEqual({ id: 'b', error: { status: 404, message: 'Not there' } });

	hub.follow(conn, 'c', 'forever', { name: 'c' });
	expect(await events.next()).toEqual({ id: 'c', value: 'first' });
	hub.leave(conn, 'c');
	hub.follow(conn, 'd', 'forever', { name: 'd' });
	expect(await events.next()).toEqual({ id: 'd', value: 'first' });
	expect(stopped).toEqual(['c']);

	// let go before the command following it was handled: never started
	hub.leave(conn, 'g');
	hub.follow(conn, 'g', 'count', { to: 1 });
	hub.follow(conn, 'h', 'count', { to: 0 });
	expect(await events.next()).toEqual({ id: 'h', end: true });

	expect(() => hub.follow(conn, 'e', 'nothing', {})).toThrow();
	await events.close();
	await new Promise((resolve) => setTimeout(resolve, 10));
	expect(stopped).toEqual(['c', 'd']);
	// a page that lost its connection is told to connect again
	expect(() => hub.follow(conn, 'f', 'count', { to: 1 })).toThrow(
		expect.objectContaining({ status: 404 })
	);
});
