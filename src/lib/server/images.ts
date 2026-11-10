import { randomUUID } from 'node:crypto';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';

/** the kinds Claude reads, by the extension they're kept under */
const IMAGE_TYPES: Record<string, string> = {
	png: 'image/png',
	jpg: 'image/jpeg',
	webp: 'image/webp',
	gif: 'image/gif'
};
/** Claude's own limit for an image */
const MAX_IMAGE_BYTES = 5 * 1024 * 1024;

/** An image's name as `keepImage` gives them, never a path out of its folder. */
export function checkImageName(name: string): string {
	if (!/^[a-f0-9-]{36}\.(png|jpg|webp|gif)$/.test(name)) throw new Error('Not an image');
	return name;
}

export const typeOfImage = (name: string) => IMAGE_TYPES[name.slice(name.lastIndexOf('.') + 1)];

export const imagePath = (dir: string, name: string) => join(dir, checkImageName(name));

/** An image pasted into a message, base64 `data` of `type`, kept in `dir`: its name. */
export async function keepImage(dir: string, type: string, data: string) {
	const ext = Object.keys(IMAGE_TYPES).find((e) => IMAGE_TYPES[e] === type);
	if (!ext) throw new Error('Claude reads PNG, JPEG, WebP and GIF images');
	const bytes = Buffer.from(data, 'base64');
	if (bytes.length > MAX_IMAGE_BYTES) throw new Error('That image is over 5 MB');
	const name = `${randomUUID()}.${ext}`;
	await mkdir(dir, { recursive: true });
	await writeFile(join(dir, name), bytes);
	return name;
}

/** An image kept in `dir`, as a data URL to show it. */
export async function imageUrl(dir: string, name: string) {
	const data = await readFile(imagePath(dir, name));
	return `data:${typeOfImage(name)};base64,${data.toString('base64')}`;
}

/** An image as Claude reads it in a message, ahead of its text. */
export async function imageBlock(path: string) {
	return {
		type: 'image' as const,
		source: {
			type: 'base64' as const,
			media_type: typeOfImage(path) as 'image/png',
			data: (await readFile(path)).toString('base64')
		}
	};
}
