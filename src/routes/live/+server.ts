import { hub } from '$lib/server/streams';
import type { RequestHandler } from './$types';

/** The page's one connection, every stream it follows sent down it, see createHub. */
export const GET: RequestHandler = () => hub.open();
