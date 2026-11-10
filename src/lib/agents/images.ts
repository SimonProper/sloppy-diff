/** the longest side Claude reads an image at, it scales a bigger one down to it anyway */
const LONGEST = 1568;

/**
 * An image as it's sent: no longer than Claude reads it, as WebP, base64. Small enough to
 * upload in one request, a screenshot of a retina screen included.
 */
export async function shrink(file: Blob): Promise<{ type: string; data: string; url: string }> {
	const bitmap = await createImageBitmap(file);
	const scale = Math.min(1, LONGEST / Math.max(bitmap.width, bitmap.height));
	const canvas = document.createElement('canvas');
	canvas.width = Math.round(bitmap.width * scale);
	canvas.height = Math.round(bitmap.height * scale);
	canvas.getContext('2d')!.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
	bitmap.close();
	const url = canvas.toDataURL('image/webp', 0.9);
	return { type: 'image/webp', data: url.slice(url.indexOf(',') + 1), url };
}

/** An image pasted for a message and uploaded: its name on the server, and a URL to draw it. */
export type Pasted = { name: string; url: string };

/** The images among what's pasted or dropped. */
export const imagesIn = (data: DataTransfer | null) =>
	Array.from(data?.files ?? []).filter((f) => f.type.startsWith('image/'));
