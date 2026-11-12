// One loop drives every orb in this context (the worker, or the main thread as fallback).

import { createOrbState, draw, drawStatic, step, type Ctx2D, type OrbState } from './rainOrbCore';
import { MorphOrb, type MorphSettings } from './orbMorph';
import type { MorphKey } from './orbShapes';

export type EngineVariant = 'rain' | 'morph';

export interface OrbOptions {
	variant: EngineVariant; // fixed for the lifetime of an orb; remount to change it
	size: number; // CSS px
	dpr: number; // already capped at 2 by the caller
	fps: number; // 30 recommended, 60 allowed
	color: string; // any CSS color string, read on the main thread
	reduced: boolean; // prefers-reduced-motion
	active: boolean; // false when offscreen, tab hidden or paused
	// only used when variant === 'morph'
	morphState?: MorphKey; // target state; changing it morphs the live orb, no remount
	intro?: boolean; // start as a cloud and form into morphState (default true)
	settings?: Partial<MorphSettings>; // tuning, e.g. pasted from the editor's settings export
	accent?: string; // accent color for highlight sweeps
}

interface Orb {
	ctx: Ctx2D;
	opts: OrbOptions;
	t: number; // local clock, only advances while active
	state?: OrbState; // rain
	morph?: MorphOrb;
}

type Raf = (cb: (now: number) => void) => unknown;

export function createEngine(raf: Raf) {
	const orbs = new Map<string, Orb>();
	let scheduled = false;
	let last = 0;

	const animating = (o: Orb) => o.opts.active && !o.opts.reduced;

	function render(o: Orb) {
		if (o.morph) {
			if (o.opts.reduced) o.morph.drawStatic(o.ctx, o.opts.color);
			else o.morph.draw(o.ctx, o.opts.color);
			return;
		}
		if (o.opts.reduced) drawStatic(o.ctx, o.state!, o.opts.color);
		else draw(o.ctx, o.state!, o.t, o.opts.color);
	}

	function frame(now: number) {
		scheduled = false;
		let fps = 0;
		for (const o of orbs.values()) if (animating(o)) fps = Math.max(fps, o.opts.fps);
		if (!fps) {
			last = 0;
			return; // nothing to animate, let the loop die
		}
		if (!last) last = now;
		const elapsed = now - last;
		if (elapsed >= 1000 / fps - 2) {
			const dt = Math.min(elapsed / 1000, 0.1); // clamp so a long hitch doesn't skip ripples
			last = now;
			for (const o of orbs.values()) {
				if (!animating(o)) continue;
				o.t += dt;
				if (o.morph) o.morph.step(dt);
				else step(o.state!, o.t);
				render(o);
			}
		}
		ensureLoop();
	}

	function ensureLoop() {
		if (scheduled) return;
		for (const o of orbs.values()) {
			if (animating(o)) {
				scheduled = true;
				raf(frame);
				return;
			}
		}
		last = 0;
	}

	return {
		add(id: string, canvas: HTMLCanvasElement | OffscreenCanvas, opts: OrbOptions) {
			const ctx = canvas.getContext('2d') as Ctx2D | null;
			if (!ctx) return;
			ctx.setTransform(opts.dpr, 0, 0, opts.dpr, 0, 0);
			const orb: Orb = { ctx, opts, t: 0 };
			if (opts.variant === 'morph') {
				orb.morph = new MorphOrb(opts.size, opts.morphState ?? 'blob', {
					intro: opts.intro,
					settings: { ...opts.settings, ...(opts.accent ? { accent: opts.accent } : {}) }
				});
			} else {
				orb.state = createOrbState(opts.size);
				step(orb.state, 0);
			}
			orbs.set(id, orb);
			render(orb);
			ensureLoop();
		},
		update(id: string, patch: Partial<OrbOptions>) {
			const o = orbs.get(id);
			if (!o) return;
			o.opts = { ...o.opts, ...patch };
			if (o.morph) {
				if (patch.settings) o.morph.setSettings(patch.settings);
				if (patch.accent) o.morph.setSettings({ accent: patch.accent });
				if (patch.morphState) o.morph.setState(patch.morphState);
			}
			// a still orb only changes when it's drawn again
			if (
				patch.color !== undefined ||
				patch.reduced !== undefined ||
				(o.morph && o.opts.reduced && (patch.morphState || patch.accent || patch.settings))
			)
				render(o);
			ensureLoop();
		},
		remove(id: string) {
			orbs.delete(id);
		}
	};
}

export type Engine = ReturnType<typeof createEngine>;
