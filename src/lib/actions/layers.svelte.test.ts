import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import {
	currentLayer,
	pushLayer,
	resetLayersForTesting,
	RootLayer,
	stackLayer
} from './layers.svelte';

beforeEach(() => {
	resetLayersForTesting();
});

afterEach(() => {
	resetLayersForTesting();
});

describe('layer stack', () => {
	it('currentLayer starts at root', () => {
		expect(currentLayer()).toBe(RootLayer);
	});

	it('push/pop via pushLayer', () => {
		const pop = pushLayer();
		expect(currentLayer()).not.toBe(RootLayer);
		pop();
		expect(currentLayer()).toBe(RootLayer);
	});

	it('nested layers stack LIFO', () => {
		const popOuter = pushLayer();
		const layer1 = currentLayer();
		const popInner = pushLayer();
		const layer2 = currentLayer();
		expect(layer2).not.toBe(layer1);
		popInner();
		expect(currentLayer()).toBe(layer1);
		popOuter();
		expect(currentLayer()).toBe(RootLayer);
	});

	it('stackLayer puts a layer on top without a component', () => {
		const pop = stackLayer();
		expect(currentLayer()).not.toBe(RootLayer);
		pop();
		expect(currentLayer()).toBe(RootLayer);
	});
});
