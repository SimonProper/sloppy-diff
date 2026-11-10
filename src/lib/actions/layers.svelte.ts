import { getContext, setContext } from 'svelte';
let layerCounter = 0;

export type Layer = symbol;

export const LayerGlobal = 'global';
export type RegLayer = Layer | typeof LayerGlobal;

const openLayer = () => Symbol(`layer-${layerCounter++}`);
const LayerKey = Symbol('layer');
export const RootLayer = openLayer();
const openLayers: Layer[] = [];
const topLayer = () => openLayers.at(-1) ?? RootLayer;

function contextLayer(): Layer | undefined {
	try {
		return getContext<Layer | undefined>(LayerKey) ?? RootLayer;
	} catch {
		return undefined;
	}
}

export function currentLayer(): Layer {
	return contextLayer() ?? topLayer();
}

export function pushLayer(): () => void {
	const ctx = contextLayer();
	const layer = openLayer();
	if (ctx) setContext(LayerKey, layer);
	openLayers.push(layer);
	return () => {
		const idx = openLayers.indexOf(layer);
		if (idx !== -1) openLayers.splice(idx, 1);
	};
}

export function resetLayersForTesting(): void {
	openLayers.length = 0;
}
