// Morph orb: one particle system that morphs between states. Runs in the orb worker (or the main-thread
// fallback) through the existing engine. No DOM access.

import { clamp, getShapeSet, rng, type MorphKey, type Shape, type ShapeSet } from './orbShapes';
import type { Ctx2D } from './rainOrbCore';

export type Easing = 'inOutCubic' | 'outCubic' | 'inOutQuint' | 'outBack' | 'linear';
export type Stagger = 'build' | 'topdown' | 'center' | 'sweep' | 'random';
/** auto: pass through the idle blob between states, except along DIRECT_CHAINS. */
export type IdleRouting = 'auto' | 'always' | 'never';

/** Same keys as the editor's "Copy settings JSON" export, so designer-tuned values drop straight in. */
export interface MorphSettings {
	duration: number;
	easing: Easing;
	stagger: Stagger;
	spread: number;
	swirl: number;
	scatter: number;
	viaCloud: boolean;
	cloudHold: number;
	wobble: number;
	wobbleSpeed: number;
	rainRate: number;
	rainStrength: number;
	spin: number;
	dot: number;
	brightness: number;
	accentOn: boolean;
	accent: string;
	idleRouting: IdleRouting;
	idleHold: number;
}

export const DEFAULT_SETTINGS: MorphSettings = {
	duration: 1.8,
	easing: 'inOutCubic',
	stagger: 'build',
	spread: 0.4,
	swirl: 0.9,
	scatter: 0.12,
	viaCloud: false,
	cloudHold: 0.15,
	wobble: 0.11,
	wobbleSpeed: 1,
	rainRate: 1.8,
	rainStrength: 1,
	spin: 0.45,
	dot: 1,
	brightness: 1,
	accentOn: true,
	accent: '#0044ff',
	idleRouting: 'auto',
	idleHold: 0.6
};

/** Pairs where the second state is literally made from the first: morph directly, never via idle. */
export const DIRECT_CHAINS: [MorphKey, MorphKey][] = [
	['grouping', 'split'],
	['split', 'steps'],
	['steps', 'check']
];

/** Particles simulated per orb size. Small orbs need far fewer to read clearly. */
export function particleCountFor(size: number) {
	// 180 at inline sizes rather than the editor's 350: at 20 to 28px the sphere is 11 to 15px across and
	// 350 dots fill it in
	return size <= 32 ? 180 : size <= 96 ? 900 : 1400;
}

const PI = Math.PI,
	TAU = PI * 2;
const EASE: Record<Easing, (x: number) => number> = {
	inOutCubic: (x) => (x < 0.5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2),
	outCubic: (x) => 1 - Math.pow(1 - x, 3),
	inOutQuint: (x) => (x < 0.5 ? 16 * x ** 5 : 1 - Math.pow(-2 * x + 2, 5) / 2),
	outBack: (x) => {
		const c1 = 1.4,
			c3 = c1 + 1;
		return 1 + c3 * Math.pow(x - 1, 3) + c1 * Math.pow(x - 1, 2);
	},
	linear: (x) => x
};
const asym = (d: number, fr: number, tl: number) => {
	const s = d > 0 ? fr : tl;
	return Math.exp(-(d * d) / (2 * s * s));
};

interface Buf {
	pos: Float32Array;
	bri: Float32Array;
	size: Float32Array;
	acc: Float32Array;
}
interface Trans {
	from: { key?: MorphKey; snap?: Buf; pitch: number };
	to: MorphKey;
	start: number;
	dur: number;
	via: boolean;
	hold: number;
	dIn: Float32Array;
	dOut: Float32Array;
}

export class MorphOrb {
	settings: MorphSettings;
	private set: ShapeSet;
	private n: number;
	private A: Buf;
	private B: Buf;
	private C: Buf;
	private OUT: Buf;
	private px: Float32Array;
	private py: Float32Array;
	private pk: Float32Array;
	private pnear: Float32Array;
	private cur: MorphKey;
	private trans: Trans | null = null;
	private pending: { key: MorphKey; until: number | null } | null = null;
	private clock = 0;
	private yaw = 0;
	private pitch: number;
	private drops: { v: number[]; t0: number }[] = [];
	private nextDrop = 0;
	private rand = rng((Math.random() * 1e9) | 0);

	constructor(
		public size: number,
		initial: MorphKey,
		opts: { intro?: boolean; settings?: Partial<MorphSettings> } = {}
	) {
		this.settings = { ...DEFAULT_SETTINGS, ...opts.settings };
		this.n = particleCountFor(size);
		this.set = getShapeSet(this.n);
		const mk = (): Buf => ({
			pos: new Float32Array(this.n * 3),
			bri: new Float32Array(this.n),
			size: new Float32Array(this.n),
			acc: new Float32Array(this.n)
		});
		this.A = mk();
		this.B = mk();
		this.C = mk();
		this.OUT = mk();
		this.px = new Float32Array(this.n);
		this.py = new Float32Array(this.n);
		this.pk = new Float32Array(this.n);
		this.pnear = new Float32Array(this.n);
		const intro = opts.intro !== false && initial !== 'cloud';
		this.cur = intro ? 'cloud' : initial;
		this.pitch = this.shape(this.cur).def.pitch;
		if (intro) this.morphTo(initial);
	}

	/** Where the orb is heading (or already is). */
	get target(): MorphKey {
		return this.pending?.key ?? this.trans?.to ?? this.cur;
	}

	setSettings(patch: Partial<MorphSettings>) {
		this.settings = { ...this.settings, ...patch };
	}

	/** Morph to a state. Safe to call at any time, including mid-transition; repeated calls are no-ops. */
	setState(key: MorphKey) {
		if (key === this.target) return;
		if (key === 'blob') {
			this.pending = null;
			this.morphTo('blob');
			return;
		}
		if (this.pending) {
			this.pending.key = key;
			return;
		} // already on the way through idle: just retarget
		const from = this.trans ? this.trans.to : this.cur;
		if (this.viaIdle(from, key)) {
			this.pending = { key, until: null };
			this.morphTo('blob');
		} else this.morphTo(key);
	}

	private viaIdle(from: MorphKey, to: MorphKey) {
		const r = this.settings.idleRouting;
		if (r === 'never' || from === 'blob' || from === 'cloud' || to === 'blob') return false;
		if (r === 'always') return true;
		return !DIRECT_CHAINS.some(([a, b]) => a === from && b === to);
	}

	private shape(k: MorphKey): Shape {
		return this.set.shapes[k];
	}

	/** Advance by dt seconds (already scaled and clamped by the engine). */
	step(dt: number) {
		const t = (this.clock += dt),
			S = this.settings;
		if (this.pending && !this.trans && this.cur === 'blob') {
			if (this.pending.until == null) this.pending.until = t + S.idleHold;
			if (t >= this.pending.until) {
				const k = this.pending.key;
				this.pending = null;
				this.morphTo(k);
			}
		}
		const blobInvolved =
			this.cur === 'blob' ||
			(this.trans && (this.trans.to === 'blob' || this.trans.from.key === 'blob'));
		if (blobInvolved && S.rainRate > 0 && t >= this.nextDrop) {
			this.spawnDrop(t);
			this.nextDrop = t + (1 / S.rainRate) * (0.7 + 0.6 * this.rand());
		}
		this.drops = this.drops.filter((d) => t - d.t0 < 2.2);
		if (this.shape(this.trans ? this.trans.to : this.cur).def.face) {
			const goal = Math.round(this.yaw / TAU) * TAU + 0.35 * Math.sin(t * 0.7);
			this.yaw += (goal - this.yaw) * (1 - Math.exp(-dt * 2.5));
		} else this.yaw += S.spin * dt;
		this.compute(t);
		if (!this.trans)
			this.pitch += (this.shape(this.cur).def.pitch - this.pitch) * (1 - Math.exp(-dt * 3));
	}

	draw(ctx: Ctx2D, ink: string) {
		this.project();
		this.paint(ctx, ink);
	}

	/** Reduced motion: the target state, fully formed, no animation. */
	drawStatic(ctx: Ctx2D, ink: string) {
		this.cur = this.target;
		this.trans = null;
		this.pending = null;
		const sh = this.shape(this.cur);
		this.pitch = sh.def.pitch;
		this.yaw = sh.def.face ? 0 : 0.6;
		this.live(sh, 1.3, this.OUT);
		this.draw(ctx, ink);
	}

	// ---------- simulation ----------
	private spawnDrop(t: number) {
		// Pick a point facing the viewer, then convert it to object space so the ripple stays on the surface as it turns.
		const ca = Math.cos(this.yaw),
			sa = Math.sin(this.yaw),
			cp = Math.cos(this.pitch),
			sp = Math.sin(this.pitch);
		const prev = this.drops.length ? this.drops[this.drops.length - 1].v : null;
		let v = [0, 0, 1];
		for (let k = 0; k < 30; k++) {
			let X = this.rand() * 2 - 1,
				Y = this.rand() * 2 - 1,
				Z = this.rand() * 2 - 1;
			const l = Math.hypot(X, Y, Z) || 1;
			X /= l;
			Y /= l;
			Z /= l;
			if (Z < 0.15) continue;
			const z1 = -Y * sp + Z * cp,
				y = Y * cp + Z * sp,
				x = X * ca - z1 * sa,
				z = X * sa + z1 * ca;
			v = [x, y, z];
			if (prev && x * prev[0] + y * prev[1] + z * prev[2] > Math.cos(0.9)) continue;
			break;
		}
		this.drops.push({ v, t0: t });
	}

	private live(shape: Shape, t: number, o: Buf) {
		const { base } = shape,
			n = this.n,
			S = this.settings;
		if (shape.def.key === 'blob') {
			const W = S.wobble,
				tau = t * S.wobbleSpeed;
			for (let k = 0, j = 0; k < n; k++, j += 3) {
				const x = base[j],
					y = base[j + 1],
					z = base[j + 2];
				const wv =
					Math.sin(3 * x + 1.7 * tau) * Math.cos(2 * y - 1.3 * tau) +
					0.64 * Math.sin(4 * z + 2 * y - 2.1 * tau);
				const d = 1 + W * wv,
					e = clamp(0.5 + wv / 2.2);
				let I = 0;
				for (const dr of this.drops) {
					const age = t - dr.t0;
					if (age < 0 || age >= 2.2) continue;
					const dt = Math.acos(clamp(x * dr.v[0] + y * dr.v[1] + z * dr.v[2], -1, 1));
					I += asym(dt - (age * 1.4 - 0.1), 0.12, 0.3) * (1 - age / 2.2);
				}
				I = Math.min(1, I * S.rainStrength);
				const s = 0.95 * d * (1 + 0.06 * I),
					b0 = 0.12 + 0.33 * e;
				o.pos[j] = x * s;
				o.pos[j + 1] = y * s;
				o.pos[j + 2] = z * s;
				o.bri[k] = b0 + (1 - b0) * I;
				o.size[k] = (0.8 + 0.4 * e) * (1 + 0.5 * I);
				o.acc[k] = 0;
			}
		} else if (shape.def.key === 'cloud') {
			const br = 1 + 0.05 * Math.sin(t * 1.3),
				{ cloudRad, cloudPh } = this.set;
			for (let i = 0, j = 0, p = 0; i < n; i++, j += 3, p += 6) {
				const hx = base[j],
					hy = base[j + 1],
					hz = base[j + 2],
					a = t * 0.8 * (1.2 - cloudRad[i]),
					c = Math.cos(a),
					s = Math.sin(a);
				o.pos[j] =
					(hx * c - hz * s) * br + 0.1 * Math.sin(t * cloudPh[p + 3] + cloudPh[p] + hy * 2);
				o.pos[j + 1] = hy * br + 0.1 * Math.sin(t * cloudPh[p + 4] + cloudPh[p + 1] + hx * 2);
				o.pos[j + 2] =
					(hx * s + hz * c) * br + 0.1 * Math.sin(t * cloudPh[p + 5] + cloudPh[p + 2] + hz * 2);
				o.bri[i] = 0.38;
				o.size[i] = 0.9;
				o.acc[i] = 0;
			}
		} else {
			const def = shape.def,
				sw = def.sweep!,
				breath = def.face ? 1 + 0.015 * Math.sin(t * 2) : 1,
				s0 = -0.15 + 1.3 * ((t / sw.period) % 1);
			const { h, g, gc, gd } = shape,
				w = def.drift || def.gather ? 0.5 - 0.5 * Math.cos(t * 1.3) : 0,
				dr = (def.drift || 0) * w,
				ga = (def.gather || 0) * w;
			for (let k = 0, j = 0; k < n; k++, j += 3) {
				const band = Math.exp(-Math.pow((h[k] - s0) / sw.width, 2));
				let x = base[j] * breath,
					y = base[j + 1] * breath,
					z = base[j + 2] * breath;
				if (w) {
					const gi = g[k] * 3;
					if (ga) {
						x = gc[gi] + (x - gc[gi]) * (1 - ga);
						y = gc[gi + 1] + (y - gc[gi + 1]) * (1 - ga);
						z = gc[gi + 2] + (z - gc[gi + 2]) * (1 - ga);
					}
					if (dr) {
						x += gd[gi] * dr;
						y += gd[gi + 1] * dr;
						z += gd[gi + 2] * dr;
					}
				}
				o.pos[j] = x;
				o.pos[j + 1] = y;
				o.pos[j + 2] = z;
				o.bri[k] = sw.base + (1 - sw.base) * band * sw.strength;
				o.size[k] = 1 + 0.25 * band;
				o.acc[k] = band * sw.accent;
			}
		}
	}

	private orderFor(base: Float32Array, R: () => number) {
		const n = this.n,
			mode = this.settings.stagger,
			key = new Float32Array(n);
		for (let k = 0, j = 0; k < n; k++, j += 3) {
			const x = base[j],
				y = base[j + 1],
				z = base[j + 2];
			key[k] =
				mode === 'build'
					? y
					: mode === 'topdown'
						? -y
						: mode === 'center'
							? Math.hypot(x, y, z)
							: mode === 'sweep'
								? x
								: R();
		}
		const d = new Float32Array(n);
		[...Array(n).keys()]
			.sort((a, b) => key[a] - key[b])
			.forEach((i, r) => (d[i] = clamp(r / (n - 1) + (R() - 0.5) * 0.04)));
		return d;
	}

	private morphTo(key: MorphKey) {
		const R = rng((Math.random() * 1e9) | 0),
			S = this.settings;
		let from: Trans['from'];
		if (this.trans) {
			if (key === this.trans.to) return;
			const o = this.OUT; // interrupted mid-transition: continue from exactly what is on screen
			from = {
				snap: { pos: o.pos.slice(), bri: o.bri.slice(), size: o.size.slice(), acc: o.acc.slice() },
				pitch: this.pitch
			};
		} else {
			if (key === this.cur) return;
			from = { key: this.cur, pitch: this.shape(this.cur).def.pitch };
		}
		const dOut = this.orderFor(from.snap ? from.snap.pos : this.shape(from.key!).base, R);
		for (let i = 0; i < this.n; i++) dOut[i] = 1 - dOut[i]; // dissolve in the reverse order
		this.trans = {
			from,
			to: key,
			start: this.clock,
			dur: S.duration,
			via: S.viaCloud && key !== 'cloud' && from.key !== 'cloud',
			hold: S.cloudHold,
			dIn: this.orderFor(this.shape(key).base, R),
			dOut
		};
	}

	private compute(t: number) {
		if (!this.trans) {
			this.live(this.shape(this.cur), t, this.OUT);
			return;
		}
		const tr = this.trans,
			S = this.settings,
			n = this.n,
			OUT = this.OUT,
			{ spin, noise } = this.set;
		const p = clamp((this.clock - tr.start) / tr.dur),
			ease = EASE[S.easing] || EASE.inOutCubic,
			sp = S.spread,
			win = 1 - sp || 1;
		let src: Buf;
		if (tr.from.snap) src = tr.from.snap;
		else {
			this.live(this.shape(tr.from.key!), t, this.A);
			src = this.A;
		}
		const B = this.B;
		this.live(this.shape(tr.to), t, B);
		const via = tr.via,
			C = this.C;
		if (via) this.live(this.shape('cloud'), t, C);
		const ph = via ? (1 - tr.hold) / 2 : 1;
		for (let i = 0, j = 0; i < n; i++, j += 3) {
			let x: number,
				y: number,
				z: number,
				bri: number,
				size: number,
				acc: number,
				arc: number,
				sc: number;
			if (!via) {
				const m = ease(clamp((p - sp * tr.dIn[i]) / win)),
					im = 1 - m;
				x = src.pos[j] * im + B.pos[j] * m;
				y = src.pos[j + 1] * im + B.pos[j + 1] * m;
				z = src.pos[j + 2] * im + B.pos[j + 2] * m;
				bri = src.bri[i] * im + B.bri[i] * m;
				size = src.size[i] * im + B.size[i] * m;
				acc = src.acc[i] * im + B.acc[i] * m;
				const w = Math.sin(PI * clamp(m));
				arc = w * spin[i] * S.swirl;
				sc = w * S.scatter;
			} else {
				const o = ease(clamp((p / ph - sp * tr.dOut[i]) / win)),
					nn = ease(clamp(((p - (1 - ph)) / ph - sp * tr.dIn[i]) / win)),
					io = 1 - o,
					inn = 1 - nn;
				const mx = src.pos[j] * io + C.pos[j] * o,
					my = src.pos[j + 1] * io + C.pos[j + 1] * o,
					mz = src.pos[j + 2] * io + C.pos[j + 2] * o;
				x = mx * inn + B.pos[j] * nn;
				y = my * inn + B.pos[j + 1] * nn;
				z = mz * inn + B.pos[j + 2] * nn;
				bri = (src.bri[i] * io + C.bri[i] * o) * inn + B.bri[i] * nn;
				size = (src.size[i] * io + C.size[i] * o) * inn + B.size[i] * nn;
				acc = src.acc[i] * io * inn + B.acc[i] * nn;
				const w = (Math.sin(PI * clamp(o)) + Math.sin(PI * clamp(nn))) * 0.6;
				arc = w * spin[i] * S.swirl;
				sc = w * S.scatter;
			}
			if (arc) {
				const c = Math.cos(arc),
					s = Math.sin(arc),
					nx = x * c - z * s;
				z = x * s + z * c;
				x = nx;
			}
			if (sc) {
				x += noise[j] * sc;
				y += noise[j + 1] * sc;
				z += noise[j + 2] * sc;
			}
			OUT.pos[j] = x;
			OUT.pos[j + 1] = y;
			OUT.pos[j + 2] = z;
			OUT.bri[i] = bri;
			OUT.size[i] = size;
			OUT.acc[i] = acc;
		}
		const fp = tr.from.pitch,
			tp = this.shape(tr.to).def.pitch;
		this.pitch = fp + (tp - fp) * EASE.inOutCubic(p);
		if (p >= 1) {
			this.cur = tr.to;
			this.trans = null;
		}
	}

	// ---------- rendering (CSS px; the engine has already applied the dpr transform) ----------
	private project() {
		const ca = Math.cos(this.yaw),
			sa = Math.sin(this.yaw),
			cp = Math.cos(this.pitch),
			sp = Math.sin(this.pitch),
			CAM = 5,
			pos = this.OUT.pos;
		for (let i = 0, j = 0; i < this.n; i++, j += 3) {
			const x0 = pos[j],
				y0 = pos[j + 1],
				z0 = pos[j + 2];
			const x = x0 * ca + z0 * sa,
				z1 = -x0 * sa + z0 * ca,
				y = y0 * cp - z1 * sp,
				z = y0 * sp + z1 * cp,
				k = CAM / (CAM - z);
			this.px[i] = x * k;
			this.py[i] = y * k;
			this.pk[i] = k;
			this.pnear[i] = clamp((z + 1.3) / 2.6);
		}
	}

	private paint(ctx: Ctx2D, ink: string) {
		const size = this.size,
			S = this.settings,
			Sc = size * 0.29,
			c = size / 2,
			gb = S.brightness,
			O = this.OUT;
		const dot = (0.7 + size / 400) * (size < 100 ? 1.25 : 1) * S.dot,
			round = size >= 100;
		ctx.clearRect(0, 0, size, size);
		const pass = (accent: boolean) => {
			for (let i = 0; i < this.n; i++) {
				let a = O.bri[i] * (0.45 + 0.55 * this.pnear[i]) * gb;
				if (accent) {
					if (O.acc[i] < 0.04) continue;
					a *= O.acc[i] * 1.3;
				}
				if (a < 0.02) continue;
				const s = dot * this.pk[i] * O.size[i],
					X = c + this.px[i] * Sc,
					Y = c - this.py[i] * Sc;
				ctx.globalAlpha = a > 1 ? 1 : a;
				if (round) {
					ctx.beginPath();
					ctx.arc(X, Y, s / 2, 0, TAU);
					ctx.fill();
				} else ctx.fillRect(X - s / 2, Y - s / 2, s, s);
			}
		};
		ctx.fillStyle = ink;
		pass(false);
		if (S.accentOn) {
			ctx.fillStyle = S.accent;
			pass(true);
		}
		ctx.globalAlpha = 1;
	}
}
