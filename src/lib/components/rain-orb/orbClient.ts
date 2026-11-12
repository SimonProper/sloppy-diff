// Mounting for every orb, rain or morph: makes the canvas, hands it to the one shared worker (or
// the main-thread fallback), and keeps visibility, theme and reduced motion in sync.

import { createEngine, type Engine, type EngineVariant, type OrbOptions } from './rainOrbEngine';
import type { MorphSettings } from './orbMorph';
import type { MorphKey } from './orbShapes';

// One worker for every orb on the page, made on first use. An orb shows exactly when the page is
// busy with an agent's stream, so it's drawn off the main thread
let worker: Worker | null = null;
let workerFailed = false;
let mainEngine: Engine | null = null;
let seq = 0;

function getWorker(): Worker | null {
	if (worker || workerFailed) return worker;
	try {
		worker = new Worker(new URL('./rainOrb.worker.ts', import.meta.url), { type: 'module' });
	} catch {
		workerFailed = true;
	}
	return worker;
}

function attach(canvas: HTMLCanvasElement, opts: OrbOptions) {
	const id = `orb-${++seq}`;
	const w = 'transferControlToOffscreen' in canvas ? getWorker() : null;
	if (w) {
		const off = canvas.transferControlToOffscreen();
		w.postMessage({ type: 'add', id, canvas: off, opts }, [off]);
		return {
			update: (patch: Partial<OrbOptions>) => w.postMessage({ type: 'update', id, patch }),
			remove: () => w.postMessage({ type: 'remove', id })
		};
	}
	// fallback: the same engine, on the main thread
	mainEngine ??= createEngine((cb) => requestAnimationFrame(cb));
	const e = mainEngine;
	e.add(id, canvas, opts);
	return {
		update: (patch: Partial<OrbOptions>) => e.update(id, patch),
		remove: () => e.remove(id)
	};
}

export interface MountOptions {
	variant: EngineVariant;
	size: number;
	fps?: 30 | 60;
	paused?: boolean;
	morphState?: MorphKey;
	intro?: boolean;
	accent?: string;
	settings?: Partial<MorphSettings>;
}

export interface MountedOrb {
	/** live changes; a new morphState morphs the orb without remounting it */
	update(patch: {
		morphState?: MorphKey;
		accent?: string;
		settings?: Partial<MorphSettings>;
	}): void;
	setPaused(paused: boolean): void;
	destroy(): void;
}

export function mountOrb(host: HTMLElement, o: MountOptions): MountedOrb {
	// made here rather than in markup: transferControlToOffscreen() works once per element
	const canvas = document.createElement('canvas');
	const dpr = Math.min(2, window.devicePixelRatio || 1);
	canvas.width = Math.round(o.size * dpr);
	canvas.height = Math.round(o.size * dpr);
	canvas.style.width = `${o.size}px`;
	canvas.style.height = `${o.size}px`;
	canvas.style.display = 'block';
	canvas.setAttribute('aria-hidden', 'true');
	host.appendChild(canvas);

	const reducedMq = matchMedia('(prefers-reduced-motion: reduce)');
	const darkMq = matchMedia('(prefers-color-scheme: dark)');
	let onScreen = true;
	let paused = !!o.paused;
	let color = getComputedStyle(host).color;
	const isActive = () => onScreen && document.visibilityState === 'visible' && !paused;

	const handle = attach(canvas, {
		variant: o.variant,
		size: o.size,
		dpr,
		fps: o.fps ?? 30,
		color,
		reduced: reducedMq.matches,
		active: isActive(),
		morphState: o.morphState,
		intro: o.intro,
		accent: o.accent,
		settings: o.settings
	});

	const syncActive = () => handle.update({ active: isActive() });
	// the worker can't read CSS: the colour is read here and sent on a theme change
	const syncColor = () => {
		const next = getComputedStyle(host).color;
		if (next !== color) {
			color = next;
			handle.update({ color });
		}
	};
	const syncReduced = () => handle.update({ reduced: reducedMq.matches });

	const io = new IntersectionObserver(([entry]) => {
		onScreen = entry.isIntersecting;
		syncActive();
	});
	io.observe(host);

	// theme changes: the OS's, or a class, data-theme or style change on <html> or <body>
	const mo = new MutationObserver(syncColor);
	const attrs = { attributes: true, attributeFilter: ['class', 'data-theme', 'style'] };
	mo.observe(document.documentElement, attrs);
	mo.observe(document.body, attrs);

	document.addEventListener('visibilitychange', syncActive);
	darkMq.addEventListener('change', syncColor);
	reducedMq.addEventListener('change', syncReduced);

	return {
		update: (patch) => handle.update(patch),
		setPaused(p) {
			paused = p;
			syncActive();
		},
		destroy() {
			io.disconnect();
			mo.disconnect();
			document.removeEventListener('visibilitychange', syncActive);
			darkMq.removeEventListener('change', syncColor);
			reducedMq.removeEventListener('change', syncReduced);
			handle.remove();
			canvas.remove();
		}
	};
}
