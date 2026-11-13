export function clamp(value: number, min: number, max: number) {
	if (Number.isFinite(value)) {
		return Math.min(Math.max(value, min), max);
	}
	return min;
}
