import { command } from '$app/server';
import { hub } from '$lib/server/streams';

/** Follows a stream on the page's connection, its values sent as `id`'s. */
export const followStream = command(
	'unchecked',
	({ conn, id, name, args }: { conn: string; id: string; name: string; args: unknown }) =>
		hub.follow(String(conn), String(id), String(name), args)
);

/** Stops following it. */
export const leaveStream = command('unchecked', ({ conn, id }: { conn: string; id: string }) =>
	hub.leave(String(conn), String(id))
);
