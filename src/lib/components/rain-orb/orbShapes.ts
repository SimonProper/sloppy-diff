// Morph orb shapes: every state as a point set, plus pairing so particle k sits at a matching spot in every shape.
// Pure geometry, no DOM. Built once per particle count and cached.

export type V3 = number[];
export type MorphKey =
	| 'blob'
	| 'cloud'
	| 'building'
	| 'twist'
	| 'exclaim'
	| 'question'
	| 'check'
	| 'cross'
	| 'tree'
	| 'diff'
	| 'commits'
	| 'grouping'
	| 'split'
	| 'steps'
	| 'lines'
	| 'files'
	| 'code'
	| 'comment';

/** A highlight band that travels through a shape along its h coordinate (0..1). */
export interface Sweep {
	period: number;
	width: number;
	strength: number;
	accent: number;
	base: number;
}

export interface ShapeDef {
	key: MorphKey;
	pitch: number; // camera pitch for this state
	face: boolean; // glyph-like states turn to face the viewer and sway instead of spinning
	sweep?: Sweep;
	drift?: number; // groups move apart and back
	gather?: number; // groups tighten around their centers and relax
	make: (n: number, R: () => number) => RawShape;
}

interface RawShape {
	pts: V3[];
	hs: number[];
	gs?: number[];
}

export interface Shape {
	def: ShapeDef;
	base: Float32Array; // n*3 resting positions
	h: Float32Array; // sweep coordinate per particle (values > 1 never light up)
	g: Float32Array; // group id per particle
	gc: Float32Array; // group centroids
	gd: Float32Array; // unit direction from origin to each group centroid
}

export interface ShapeSet {
	n: number;
	shapes: Record<MorphKey, Shape>;
	spin: Float32Array; // per particle: swirl direction and amount during transitions
	noise: Float32Array; // per particle: scatter offset during transitions
	cloudRad: Float32Array;
	cloudPh: Float32Array;
}

const PI = Math.PI,
	TAU = PI * 2,
	GA = PI * (3 - Math.sqrt(5));
export const clamp = (x: number, a = 0, b = 1) => (x < a ? a : x > b ? b : x);
export function rng(seed: number) {
	let s = seed | 0;
	return () => {
		s = (s + 0x6d2b79f5) | 0;
		let t = Math.imul(s ^ (s >>> 15), 1 | s);
		t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
		return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
	};
}

// ---------- geometry helpers ----------
const lerp3 = (a: V3, b: V3, t: number): V3 => [
	a[0] + (b[0] - a[0]) * t,
	a[1] + (b[1] - a[1]) * t,
	a[2] + (b[2] - a[2]) * t
];
const dist = (a: V3, b: V3) => Math.hypot(b[0] - a[0], b[1] - a[1], b[2] - a[2]);

function alongSegments(segs: [V3, V3][], n: number): V3[] {
	const lens = segs.map(([a, b]) => dist(a, b));
	const total = lens.reduce((s, l) => s + l, 0);
	const pts: V3[] = [];
	for (let i = 0, k = 0, start = 0; i < n; i++) {
		const d = ((i + 0.5) / n) * total;
		while (k < segs.length - 1 && d > start + lens[k]) start += lens[k++];
		pts.push(lerp3(segs[k][0], segs[k][1], (d - start) / lens[k]));
	}
	return pts;
}
const quad = (...v: V3[]): [V3, V3][] => v.map((p, i) => [p, v[(i + 1) % v.length]]);
function ring(w: number, d: number, y: number, rot = 0) {
	const c = Math.cos(rot),
		s = Math.sin(rot);
	return quad(
		...[
			[-w, -d],
			[w, -d],
			[w, d],
			[-w, d]
		].map(([x, z]) => [(x / 2) * c - (z / 2) * s, y, (x / 2) * s + (z / 2) * c])
	);
}
function fibPts(n: number, r = 1, c: V3 = [0, 0, 0]): V3[] {
	const p: V3[] = [];
	for (let i = 0; i < n; i++) {
		const y = 1 - (2 * (i + 0.5)) / n,
			rr = Math.sqrt(1 - y * y),
			t = i * GA;
		p.push([c[0] + Math.cos(t) * rr * r, c[1] + y * r, c[2] + Math.sin(t) * rr * r]);
	}
	return p;
}
function cubicPts(p0: number[], c1: number[], c2: number[], p3: number[], steps: number): V3[] {
	const a: V3[] = [];
	for (let i = 1; i <= steps; i++) {
		const t = i / steps,
			u = 1 - t;
		a.push([
			u * u * u * p0[0] + 3 * u * u * t * c1[0] + 3 * u * t * t * c2[0] + t * t * t * p3[0],
			u * u * u * p0[1] + 3 * u * u * t * c1[1] + 3 * u * t * t * c2[1] + t * t * t * p3[1],
			0
		]);
	}
	return a;
}

// Solid tube strokes: rings along each path at even spacing, spheres at ends and sharp bends,
// and any dot that ends up inside another part of the stroke is removed (clean bends and crossings).
function tubeShape(
	paths: { pts: V3[]; r: number }[],
	dots: { c: V3; r: number }[],
	n: number
): RawShape {
	type Seg = { a: V3; b: V3; l: number; r: number };
	const segs: Seg[] = [],
		spheres: { c: V3; r: number; h: number }[] = [];
	let totalL = 0,
		visA = 0;
	const meta = paths.map((p) => {
		const cum = [0],
			seg0 = segs.length;
		let L = 0;
		for (let i = 1; i < p.pts.length; i++) {
			const a = p.pts[i - 1],
				b = p.pts[i],
				l = dist(a, b);
			segs.push({ a, b, l, r: p.r });
			L += l;
			cum.push(L);
		}
		const h0 = totalL;
		totalL += L;
		visA += TAU * p.r * L + 4 * PI * p.r * p.r;
		return { cum, L, seg0, h0 };
	});
	paths.forEach((p, pi) => {
		const m = meta[pi];
		for (let i = 0; i < p.pts.length; i++) {
			let joint = i === 0 || i === p.pts.length - 1;
			if (!joint) {
				const a = segs[m.seg0 + i - 1],
					b = segs[m.seg0 + i];
				const d1 = [0, 1, 2].map((k) => (a.b[k] - a.a[k]) / a.l),
					d2 = [0, 1, 2].map((k) => (b.b[k] - b.a[k]) / b.l);
				joint = Math.acos(clamp(d1[0] * d2[0] + d1[1] * d2[1] + d1[2] * d2[2], -1, 1)) > 0.45;
			}
			if (joint) spheres.push({ c: p.pts[i], r: p.r, h: m.h0 + m.cum[i] });
		}
	});
	for (const d of dots) {
		spheres.push({ c: d.c, r: d.r, h: -1 });
		visA += 4 * PI * d.r * d.r;
	}
	const dens = (n * 1.35) / visA,
		gap = 1 / Math.sqrt(dens);
	const pts: V3[] = [],
		hs: number[] = [],
		own: string[] = [];
	paths.forEach((p, pi) => {
		const m = meta[pi],
			r = p.r,
			k = Math.max(6, Math.round((TAU * r) / gap)),
			rings = Math.max(2, Math.round(m.L / gap));
		for (let j = 0; j < rings; j++) {
			const s = ((j + 0.5) / rings) * m.L;
			let i = 0;
			while (i < p.pts.length - 2 && s > m.cum[i + 1]) i++;
			const sg = segs[m.seg0 + i],
				c = lerp3(sg.a, sg.b, (s - m.cum[i]) / sg.l);
			let tx = sg.b[0] - sg.a[0],
				ty = sg.b[1] - sg.a[1];
			const tl = Math.hypot(tx, ty) || 1;
			tx /= tl;
			ty /= tl;
			for (let q = 0; q < k; q++) {
				const ang = ((q + (j % 2) * 0.5) / k) * TAU,
					cs = Math.cos(ang) * r,
					sn = Math.sin(ang) * r;
				pts.push([c[0] + ty * cs, c[1] - tx * cs, c[2] + sn]);
				hs.push((m.h0 + s) / totalL);
				own.push('s' + (m.seg0 + i));
			}
		}
	});
	spheres.forEach((sp, si) => {
		for (const q of fibPts(Math.max(8, Math.round(4 * PI * sp.r * sp.r * dens)), sp.r, sp.c)) {
			pts.push(q);
			hs.push(sp.h < 0 ? 1 : sp.h / totalL);
			own.push('p' + si);
		}
	});
	const distSeg = (q: V3, sg: Seg) => {
		const ab = [sg.b[0] - sg.a[0], sg.b[1] - sg.a[1], sg.b[2] - sg.a[2]],
			aq = [q[0] - sg.a[0], q[1] - sg.a[1], q[2] - sg.a[2]];
		const u = clamp((ab[0] * aq[0] + ab[1] * aq[1] + ab[2] * aq[2]) / (sg.l * sg.l));
		return Math.hypot(aq[0] - ab[0] * u, aq[1] - ab[1] * u, aq[2] - ab[2] * u);
	};
	const out: RawShape = { pts: [], hs: [] };
	for (let i = 0; i < pts.length; i++) {
		const q = pts[i];
		let inside = false;
		for (let s = 0; s < segs.length && !inside; s++)
			if (own[i] !== 's' + s && distSeg(q, segs[s]) < segs[s].r * 0.9) inside = true;
		for (let s = 0; s < spheres.length && !inside; s++)
			if (own[i] !== 'p' + s && dist(q, spheres[s].c) < spheres[s].r * 0.9) inside = true;
		if (!inside) {
			out.pts.push(q);
			out.hs.push(hs[i]);
		}
	}
	return out;
}

// Flat line-art helpers. Each item is a segment with h at both ends and a group id.
type Item = { a: V3; b: V3; h0: number; h1: number; g: number };
const seg = (a: V3, b: V3, h0: number, h1?: number, g = 0): Item => ({ a, b, h0, h1: h1 ?? h0, g });
function alongItems(items: Item[], n: number): RawShape {
	const lens = items.map((it) => dist(it.a, it.b));
	const total = lens.reduce((s, l) => s + l, 0);
	const out: RawShape = { pts: [], hs: [], gs: [] };
	for (let i = 0, k = 0, start = 0; i < n; i++) {
		const d = ((i + 0.5) / n) * total;
		while (k < items.length - 1 && d > start + lens[k]) start += lens[k++];
		const it = items[k],
			u = lens[k] ? (d - start) / lens[k] : 0;
		out.pts.push(lerp3(it.a, it.b, u));
		out.hs.push(it.h0 + (it.h1 - it.h0) * u);
		out.gs!.push(it.g);
	}
	return out;
}
function circleItems(
	cx: number,
	cy: number,
	r: number,
	h: number,
	g: number,
	segs: number,
	dash = false
): Item[] {
	const it: Item[] = [];
	for (let i = 0; i < segs; i++) {
		if (dash && i % 2) continue;
		const a0 = (i / segs) * TAU,
			a1 = ((i + 1) / segs) * TAU;
		it.push(
			seg(
				[cx + Math.cos(a0) * r, cy + Math.sin(a0) * r, 0],
				[cx + Math.cos(a1) * r, cy + Math.sin(a1) * r, 0],
				h,
				h,
				g
			)
		);
	}
	return it;
}
function textRow(
	items: Item[],
	x0: number,
	x1: number,
	y: number,
	h0: number,
	h1: number,
	g: number,
	R: () => number,
	maxTok?: number
) {
	let x = x0;
	const tok: [number, number][] = [];
	while (x < x1 - 0.05) {
		const e = Math.min(x1, x + 0.08 + R() * 0.24);
		tok.push([x, e]);
		x = e + 0.05 + R() * 0.04;
		if (maxTok && tok.length >= maxTok) break;
	}
	const span = x1 - x0 || 1;
	for (const [a, b] of tok) {
		const ha = h0 + ((h1 - h0) * (a - x0)) / span,
			hb = h0 + ((h1 - h0) * (b - x0)) / span;
		for (const dy of [-0.014, 0.014]) items.push(seg([a, y + dy, 0], [b, y + dy, 0], ha, hb, g));
	}
}
/** A sheet of code: optional outline (with folded corner) and rows of tokens read in order within [hFrom, hTo]. */
function sheet(
	o: {
		cx: number;
		cy: number;
		z?: number;
		w: number;
		h: number;
		fold?: number;
		rows: number;
		pad?: number;
		code?: boolean;
		bar?: boolean;
		outline?: boolean;
		g?: number;
		hFrom: number;
		hTo: number;
	},
	R: () => number,
	items: Item[]
) {
	const L = o.cx - o.w / 2,
		Rt = o.cx + o.w / 2,
		T = o.cy + o.h / 2,
		Bt = o.cy - o.h / 2,
		f = o.fold || 0,
		z = o.z || 0,
		g = o.g || 0;
	const P = (x: number, y: number): V3 => [x, y, z];
	if (o.outline !== false) {
		const out: [V3, V3][] = f
			? [
					[P(L, T), P(Rt - f, T)],
					[P(Rt - f, T), P(Rt, T - f)],
					[P(Rt, T - f), P(Rt, Bt)],
					[P(Rt - f, T), P(Rt - f, T - f)],
					[P(Rt - f, T - f), P(Rt, T - f)]
				]
			: [
					[P(L, T), P(Rt, T)],
					[P(Rt, T), P(Rt, Bt)]
				];
		out.push([P(Rt, Bt), P(L, Bt)], [P(L, Bt), P(L, T)]);
		for (const [a, b] of out) items.push(seg(a, b, 3, 3, g)); // h = 3: never lit by the sweep
	}
	const pad = o.pad || 0.16,
		rows = o.rows,
		top = T - pad - (f ? 0.08 : 0),
		bottom = Bt + pad;
	const gap = rows > 1 ? (top - bottom) / (rows - 1) : 0,
		innerL = L + pad + (o.bar ? 0.1 : 0),
		innerW = Rt - pad - innerL;
	if (o.bar)
		items.push(
			seg(P(L + pad * 0.55, top + 0.04), P(L + pad * 0.55, bottom - 0.04), o.hFrom, o.hTo, g)
		);
	for (let r = 0; r < rows; r++) {
		const y = top - r * gap,
			hx = (v: number) => o.hFrom + ((o.hTo - o.hFrom) * (r + (v - innerL) / innerW)) / rows;
		let x = innerL + (o.code ? ((R() * 3) | 0) * 0.09 : 0);
		const end = innerL + innerW * (0.45 + 0.55 * R());
		while (x < end - 0.06) {
			const e = Math.min(end, x + 0.08 + R() * 0.26);
			for (const dy of [-0.014, 0.014])
				items.push(seg(P(x, y + dy), P(e, y + dy), hx(x), hx(e), g));
			x = e + 0.05 + R() * 0.04;
			if (R() < 0.22) break;
		}
	}
}

// ---------- shape generators ----------
function sphereRaw(n: number): RawShape {
	const pts = fibPts(n);
	return { pts, hs: pts.map((p) => (p[1] + 1) / 2) };
}
function cloudRaw(n: number, R: () => number): RawShape {
	const g = () => (R() + R() + R() - 1.5) * 0.8,
		pts: V3[] = [];
	for (let i = 0; i < n; i++) pts.push([g() * 0.9, g(), g() * 0.9]);
	return { pts, hs: pts.map((p) => clamp((p[1] + 1) / 2)) };
}
function buildingRaw(n: number, R: () => number): RawShape {
	const sc = Math.sqrt(n / 1400),
		W = 1.1,
		D = 0.76,
		H = 1.7,
		rows = Math.max(8, Math.round(24 * sc)),
		perRow = Math.max(20, Math.round(67 * sc)),
		floors = 4,
		y0 = -0.85;
	const pts: V3[] = [],
		hs: number[] = [];
	const isWin = (u: number, len: number, bays: number, v: number) => {
		const bu = ((u / len) * bays) % 1,
			fv = ((v / H) * floors) % 1;
		return bu > 0.2 && bu < 0.8 && fv > 0.35 && fv < 0.8;
	};
	for (let r = 0; r < rows; r++) {
		const v = ((r + 0.5) / rows) * H;
		for (let i = 0; i < perRow; i++) {
			let u = ((i + 0.5 + (R() - 0.5) * 0.4) / perRow) * 2 * (W + D),
				x: number,
				z: number,
				len: number;
			if (u < W) {
				x = u - W / 2;
				z = D / 2;
				len = W;
			} else if ((u -= W) < D) {
				x = W / 2;
				z = D / 2 - u;
				len = D;
			} else if ((u -= D) < W) {
				x = W / 2 - u;
				z = -D / 2;
				len = W;
			} else {
				u -= W;
				x = -W / 2;
				z = -D / 2 + u;
				len = D;
			}
			if (!isWin(u, len, len === W ? 3 : 2, v)) {
				pts.push([x, y0 + v, z]);
				hs.push(v / H);
			}
		}
	}
	while (pts.length < n * 0.92) {
		pts.push([(R() - 0.5) * W, y0 + H, (R() - 0.5) * D]);
		hs.push(1);
	}
	while (pts.length < n) {
		const a = R() * TAU,
			r = 0.75 + Math.pow(R(), 1.8) * 0.6;
		pts.push([Math.cos(a) * r, y0, Math.sin(a) * r * 0.8]);
		hs.push(0);
	}
	return { pts, hs };
}
function twistRaw(n: number): RawShape {
	const segs: [V3, V3][] = [];
	for (let k = 0, F = 16; k < F; k++) {
		const f = k / (F - 1),
			s = 0.78 - 0.2 * f;
		segs.push(...ring(s, s, -1 + 2 * f, f * PI * 0.4));
	}
	const pts = alongSegments(segs, n);
	return { pts, hs: pts.map((p) => (p[1] + 1) / 2) };
}
function questionPts(): V3[] {
	const a: V3[] = [],
		cy = 0.4,
		r = 0.42,
		th0 = (160 * PI) / 180,
		th1 = (-45 * PI) / 180;
	for (let i = 0; i <= 24; i++) {
		const th = th0 + ((th1 - th0) * i) / 24;
		a.push([Math.cos(th) * r, cy + Math.sin(th) * r, 0]);
	}
	const p0 = a[a.length - 1],
		T = [Math.sin(th1), -Math.cos(th1)];
	a.push(...cubicPts(p0, [p0[0] + T[0] * 0.16, p0[1] + T[1] * 0.16], [0, -0.02], [0, -0.14], 10));
	a.push([0, -0.34, 0]);
	return a;
}
function bubblePts(): V3[] {
	const x0 = -0.85,
		x1 = 0.85,
		y0 = -0.25,
		y1 = 0.67,
		r = 0.24,
		a: V3[] = [];
	const arc = (cx: number, cy: number, from: number, to: number) => {
		for (let i = 1; i <= 6; i++) {
			const th = from + ((to - from) * i) / 6;
			a.push([cx + Math.cos(th) * r, cy + Math.sin(th) * r, 0]);
		}
	};
	a.push([-0.15, y0, 0], [x1 - r, y0, 0]);
	arc(x1 - r, y0 + r, -PI / 2, 0);
	a.push([x1, y1 - r, 0]);
	arc(x1 - r, y1 - r, 0, PI / 2);
	a.push([x0 + r, y1, 0]);
	arc(x0 + r, y1 - r, PI / 2, PI);
	a.push([x0, y0 + r, 0]);
	arc(x0 + r, y0 + r, PI, 1.5 * PI);
	a.push([-0.45, y0, 0], [-0.62, -0.68, 0], [-0.15, y0, 0]);
	return a;
}
function readingLinesRaw(n: number, R: () => number): RawShape {
	const items: Item[] = [];
	sheet(
		{ cx: 0, cy: 0, w: 1.35, h: 1.8, rows: 11, code: true, outline: false, hFrom: 0, hTo: 1 },
		R,
		items
	);
	return alongItems(items, n);
}
function readingFilesRaw(n: number, R: () => number): RawShape {
	const S = [
			{ cx: 0.2, cy: 0.24, z: -0.36 },
			{ cx: 0.03, cy: 0.05, z: -0.18 },
			{ cx: -0.14, cy: -0.14, z: 0 }
		],
		w = 1.15,
		h = 1.45,
		items: Item[] = [];
	S.forEach((s, i) =>
		sheet(
			{ ...s, w, h, fold: 0.22, rows: 8, code: true, g: i, hFrom: i / 3, hTo: (i + 1) / 3 },
			R,
			items
		)
	);
	const raw = alongItems(items, Math.round(n * 2.3)),
		keep: RawShape = { pts: [], hs: [], gs: [] };
	raw.pts.forEach((p, k) => {
		const gi = raw.gs![k];
		for (let j = gi + 1; j < S.length; j++)
			if (Math.abs(p[0] - S[j].cx) < w / 2 - 0.005 && Math.abs(p[1] - S[j].cy) < h / 2 - 0.005)
				return; // hidden behind a front sheet
		keep.pts.push(p);
		keep.hs.push(raw.hs[k]);
		keep.gs!.push(0);
	});
	return keep;
}
function splitPrRaw(n: number, R: () => number): RawShape {
	const items: Item[] = [];
	[0.62, 0, -0.62].forEach((cy, i) =>
		sheet(
			{
				cx: 0,
				cy,
				w: 1.6,
				h: 0.48,
				rows: 3,
				pad: 0.11,
				bar: true,
				g: i,
				hFrom: i / 3,
				hTo: (i + 1) / 3
			},
			R,
			items
		)
	);
	return alongItems(items, n);
}
function commitsRaw(n: number): RawShape {
	const X = -0.55,
		Bx = -0.1,
		r = 0.045;
	const branch: V3[] = [
		[X, 0.42, 0],
		...cubicPts([X, 0.42], [X, 0.24], [Bx, 0.3], [Bx, 0.12], 10),
		[Bx, -0.22, 0],
		...cubicPts([Bx, -0.22], [Bx, -0.4], [X, -0.34], [X, -0.52], 10)
	];
	const nodes = [
		[X, 0.78],
		[X, 0.42],
		[X, 0.06],
		[Bx, -0.05],
		[X, -0.52],
		[X, -0.84]
	];
	const msgs = nodes.map(([, y], i) => ({
		pts: [
			[0.15, y, 0],
			[0.5 + (((i * 37) % 7) / 7) * 0.35, y, 0]
		] as V3[],
		r: 0.035
	}));
	const raw = tubeShape(
		[
			{
				pts: [
					[X, 0.95, 0],
					[X, -0.95, 0]
				],
				r
			},
			{ pts: branch, r },
			...msgs
		],
		nodes.map(([x, y]) => ({ c: [x, y, 0], r: 0.1 })),
		n
	);
	raw.hs = raw.pts.map((p) => clamp((0.97 - p[1]) / 1.94)); // scan top to bottom
	return raw;
}
function fileTreeRaw(n: number, R: () => number): RawShape {
	const rows = [
		[0, 1, 0],
		[1, 1, 0],
		[2, 0, 1],
		[2, 0, 0],
		[2, 0, 1],
		[1, 1, 0],
		[2, 0, 1],
		[0, 0, 0],
		[0, 0, 1]
	]; // [indent, folder, changed]
	const items: Item[] = [],
		nr = rows.length,
		top = 0.78,
		gap = 1.56 / (nr - 1),
		Y = (r: number) => top - r * gap,
		X = (l: number) => -0.82 + l * 0.2;
	rows.forEach(([lvl, folder, changed], r) => {
		const y = Y(r),
			x0 = X(lvl),
			s = 0.05,
			h0 = r / nr,
			h1 = (r + 1) / nr;
		items.push(
			seg([x0 - s, y - s, 0], [x0 + s, y - s, 0], h0),
			seg([x0 + s, y - s, 0], [x0 + s, y + s, 0], h0),
			seg([x0 + s, y + s, 0], [x0 - s, y + s, 0], h0),
			seg([x0 - s, y + s, 0], [x0 - s, y - s, 0], h0)
		);
		if (folder) items.push(seg([x0 - s, y + s + 0.025, 0], [x0, y + s + 0.025, 0], h0));
		textRow(items, x0 + 0.12, x0 + 0.42 + R() * 0.35, y, h0 + 0.1 / nr, h1, 0, R, 3);
		if (changed) items.push(...circleItems(0.8, y, 0.035, h1, 0, 10));
	});
	for (const [lvl, from, to] of [
		[0, 0, 6],
		[1, 1, 4],
		[1, 5, 6]
	])
		items.push(seg([X(lvl), Y(from) - 0.08, 0], [X(lvl), Y(to), 0], 3));
	return alongItems(items, n);
}
function diffRaw(n: number, R: () => number): RawShape {
	const marks = ['@', ' ', '-', '-', '+', '+', '+', ' ', '+', ' '],
		items: Item[] = [],
		nr = marks.length,
		top = 0.8,
		gap = 1.6 / (nr - 1),
		gx = -0.7,
		x0 = -0.52;
	marks.forEach((m, r) => {
		const y = top - r * gap,
			h0 = r / nr,
			h1 = (r + 1) / nr;
		if (m === '@') {
			textRow(items, x0, x0 + 0.75, y, h0, h1, 0, R, 4);
			return;
		}
		if (m !== ' ')
			for (const dy of [-0.012, 0.012])
				items.push(seg([gx - 0.05, y + dy, 0], [gx + 0.05, y + dy, 0], h0));
		if (m === '+')
			for (const dx of [-0.012, 0.012])
				items.push(seg([gx + dx, y - 0.05, 0], [gx + dx, y + 0.05, 0], h0));
		const ind = ((R() * 3) | 0) * 0.09;
		textRow(items, x0 + ind, x0 + ind + 0.4 + R() * 0.7, y, h0, h1, 0, R);
	});
	items.push(seg([-0.6, top + 0.08, 0], [-0.6, top - (nr - 1) * gap - 0.08, 0], 3));
	return alongItems(items, n);
}
function groupingRaw(n: number, R: () => number): RawShape {
	const C = [
			[-0.45, 0.42],
			[0.47, 0.3],
			[-0.02, -0.48]
		],
		items: Item[] = [];
	C.forEach(([cx, cy], g) => {
		const lines = g === 2 ? 5 : 4;
		items.push(...circleItems(cx, cy, 0.37, 3, g, 28, true));
		for (let i = 0; i < lines; i++) {
			const y = cy + 0.15 - i * 0.1,
				len = 0.18 + R() * 0.28,
				xs = cx - 0.22 + R() * 0.08,
				ang = (R() - 0.5) * 0.35,
				c = Math.cos(ang),
				s = Math.sin(ang);
			const P = (x: number, yy: number): V3 => {
				const dx = x - cx,
					dy = yy - cy;
				return [cx + dx * c - dy * s, cy + dx * s + dy * c, 0];
			};
			const h0 = (g + i / lines) / 3,
				h1 = (g + (i + 1) / lines) / 3;
			for (const dy of [-0.013, 0.013])
				items.push(seg(P(xs, y + dy), P(xs + len, y + dy), h0, h1, g));
		}
	});
	return alongItems(items, n);
}
function stepsRaw(n: number, R: () => number): RawShape {
	const items: Item[] = [],
		X = -0.66,
		ys = [0.58, 0, -0.58],
		rr = 0.09;
	for (const [a, b] of [
		[0.8, ys[0] + rr],
		[ys[0] - rr, ys[1] + rr],
		[ys[1] - rr, ys[2] + rr]
	])
		items.push(seg([X, a, 0], [X, b, 0], 3));
	ys.forEach((y, i) => {
		const h0 = i / 3,
			h1 = (i + 1) / 3;
		items.push(...circleItems(X, y, rr, h0 + 0.02, i, 16));
		sheet(
			{ cx: 0.18, cy: y, w: 1.32, h: 0.42, rows: 2, pad: 0.11, g: i, hFrom: h0 + 0.04, hTo: h1 },
			R,
			items
		);
	});
	return alongItems(items, n);
}

const GLYPH: Sweep = { period: 2.2, width: 0.12, strength: 0.55, accent: 0.5, base: 0.5 };
const READ = (period: number, width: number, base = 0.38): Sweep => ({
	period,
	width,
	strength: 0.9,
	accent: 1,
	base
});
const flat = { pitch: 0.08, face: true };

export const SHAPES: ShapeDef[] = [
	{ key: 'blob', pitch: 0.3, face: false, make: sphereRaw },
	{ key: 'cloud', pitch: 0.35, face: false, make: cloudRaw },
	{
		key: 'building',
		pitch: 0.42,
		face: false,
		sweep: { period: 2.6, width: 0.06, strength: 0.85, accent: 1, base: 0.4 },
		make: buildingRaw
	},
	{
		key: 'twist',
		pitch: 0.42,
		face: false,
		sweep: { period: 3, width: 0.1, strength: 0.5, accent: 0.6, base: 0.42 },
		make: twistRaw
	},
	{
		key: 'exclaim',
		...flat,
		sweep: GLYPH,
		make: (n) =>
			tubeShape(
				[
					{
						pts: [
							[0, 0.95, 0],
							[0, -0.28, 0]
						],
						r: 0.15
					}
				],
				[{ c: [0, -0.76, 0], r: 0.17 }],
				n
			)
	},
	{
		key: 'question',
		...flat,
		sweep: GLYPH,
		make: (n) => tubeShape([{ pts: questionPts(), r: 0.13 }], [{ c: [0, -0.76, 0], r: 0.16 }], n)
	},
	{
		key: 'check',
		...flat,
		sweep: GLYPH,
		make: (n) =>
			tubeShape(
				[
					{
						pts: [
							[-0.75, 0.02, 0],
							[-0.25, -0.5, 0],
							[0.78, 0.6, 0]
						],
						r: 0.14
					}
				],
				[],
				n
			)
	},
	{
		key: 'cross',
		...flat,
		sweep: GLYPH,
		make: (n) =>
			tubeShape(
				[
					{
						pts: [
							[-0.62, 0.62, 0],
							[0.62, -0.62, 0]
						],
						r: 0.14
					},
					{
						pts: [
							[-0.62, -0.62, 0],
							[0.62, 0.62, 0]
						],
						r: 0.14
					}
				],
				[],
				n
			)
	},
	{ key: 'tree', ...flat, sweep: READ(3.6, 0.03), make: fileTreeRaw },
	{ key: 'diff', ...flat, sweep: READ(4, 0.02, 0.36), make: diffRaw },
	{
		key: 'commits',
		...flat,
		sweep: { period: 3.2, width: 0.05, strength: 0.8, accent: 1, base: 0.42 },
		make: commitsRaw
	},
	{
		key: 'grouping',
		...flat,
		gather: 0.12,
		drift: 0.06,
		sweep: { period: 3.6, width: 0.03, strength: 0.85, accent: 1, base: 0.38 },
		make: groupingRaw
	},
	{ key: 'split', ...flat, drift: 0.1, sweep: READ(3.6, 0.025), make: splitPrRaw },
	{
		key: 'steps',
		...flat,
		sweep: { period: 3.6, width: 0.03, strength: 0.85, accent: 1, base: 0.4 },
		make: stepsRaw
	},
	{ key: 'lines', ...flat, sweep: READ(4.5, 0.018, 0.36), make: readingLinesRaw },
	{ key: 'files', ...flat, sweep: READ(4.2, 0.02, 0.36), make: readingFilesRaw },
	{
		key: 'code',
		...flat,
		sweep: GLYPH,
		make: (n) =>
			tubeShape(
				[
					{
						pts: [
							[-0.38, 0.48, 0],
							[-0.88, 0, 0],
							[-0.38, -0.48, 0]
						],
						r: 0.11
					},
					{
						pts: [
							[0.2, 0.66, 0],
							[-0.2, -0.66, 0]
						],
						r: 0.11
					},
					{
						pts: [
							[0.38, 0.48, 0],
							[0.88, 0, 0],
							[0.38, -0.48, 0]
						],
						r: 0.11
					}
				],
				[],
				n
			)
	},
	{
		key: 'comment',
		...flat,
		sweep: { ...GLYPH, period: 2.6 },
		make: (n) =>
			tubeShape(
				[
					{ pts: bubblePts(), r: 0.09 },
					{
						pts: [
							[-0.5, 0.4, 0],
							[0.5, 0.4, 0]
						],
						r: 0.045
					},
					{
						pts: [
							[-0.5, 0.12, 0],
							[0.18, 0.12, 0]
						],
						r: 0.045
					}
				],
				[],
				n
			)
	}
];

// Resample to exactly n points, then order them by height bands and, within each band, by angle
// (or by x for flat shapes). Particle k gets the k-th point in every shape, which keeps morphs coherent.
function finalize(raw: RawShape, n: number, R: () => number) {
	const L = raw.pts.length,
		pts: V3[] = [],
		h: number[] = [],
		g: number[] = [];
	for (let i = 0; i < n; i++) {
		const j = Math.min(L - 1, Math.floor(((i + 0.5) * L) / n)),
			p = raw.pts[j].slice();
		if (L < n) for (let a = 0; a < 3; a++) p[a] += (R() - 0.5) * 0.012;
		pts.push(p);
		h.push(raw.hs[j]);
		g.push(raw.gs ? raw.gs[j] : 0);
	}
	const ext = (a: number) => {
		let lo = Infinity,
			hi = -Infinity;
		for (const p of pts) {
			lo = Math.min(lo, p[a]);
			hi = Math.max(hi, p[a]);
		}
		return hi - lo;
	};
	const isFlat = ext(2) < 0.12 * Math.max(ext(0), ext(1)),
		key = isFlat ? (p: V3) => p[0] : (p: V3) => Math.atan2(p[2], p[0]);
	const ord = [...Array(n).keys()].sort((a, b) => pts[a][1] - pts[b][1]),
		band = Math.max(8, Math.round(Math.sqrt(n) * 1.5));
	for (let s = 0; s < n; s += band) {
		const chunk = ord.slice(s, s + band).sort((a, b) => key(pts[a]) - key(pts[b]));
		for (let i = 0; i < chunk.length; i++) ord[s + i] = chunk[i];
	}
	const base = new Float32Array(n * 3),
		H = new Float32Array(n),
		G = new Float32Array(n);
	ord.forEach((j, k) => {
		base[k * 3] = pts[j][0];
		base[k * 3 + 1] = pts[j][1];
		base[k * 3 + 2] = pts[j][2];
		H[k] = h[j];
		G[k] = g[j];
	});
	let ng = 1;
	for (let k = 0; k < n; k++) ng = Math.max(ng, G[k] + 1);
	const gc = new Float32Array(ng * 3),
		cnt = new Float32Array(ng),
		gd = new Float32Array(ng * 3);
	for (let k = 0; k < n; k++) {
		const gi = G[k];
		for (let a = 0; a < 3; a++) gc[gi * 3 + a] += base[k * 3 + a];
		cnt[gi]++;
	}
	for (let i = 0; i < ng; i++) {
		if (cnt[i]) for (let a = 0; a < 3; a++) gc[i * 3 + a] /= cnt[i];
		const l = Math.hypot(gc[i * 3], gc[i * 3 + 1], gc[i * 3 + 2]);
		if (l > 0.05) for (let a = 0; a < 3; a++) gd[i * 3 + a] = gc[i * 3 + a] / l;
	}
	return { base, h: H, g: G, gc, gd };
}

const cache = new Map<number, ShapeSet>();
/** All shapes for n particles. Deterministic, built once per n and shared by every orb in the worker. */
export function getShapeSet(n: number): ShapeSet {
	const hit = cache.get(n);
	if (hit) return hit;
	const R = rng(7);
	const shapes = {} as Record<MorphKey, Shape>;
	for (const def of SHAPES) shapes[def.key] = { def, ...finalize(def.make(n, R), n, R) };
	const spin = new Float32Array(n),
		noise = new Float32Array(n * 3),
		cloudRad = new Float32Array(n),
		cloudPh = new Float32Array(n * 6);
	for (let i = 0; i < n; i++) {
		spin[i] = (0.6 + 0.6 * R()) * (R() < 0.85 ? 1 : -1);
		const a = R() * TAU,
			u = R() * 2 - 1,
			r = 0.3 + 0.7 * R(),
			q = Math.sqrt(1 - u * u);
		noise[i * 3] = Math.cos(a) * q * r;
		noise[i * 3 + 1] = u * r;
		noise[i * 3 + 2] = Math.sin(a) * q * r;
	}
	const cb = shapes.cloud.base;
	for (let i = 0; i < n; i++) {
		cloudRad[i] = Math.hypot(cb[i * 3], cb[i * 3 + 1], cb[i * 3 + 2]);
		for (let k = 0; k < 6; k++) cloudPh[i * 6 + k] = k < 3 ? R() * TAU : 0.5 + R();
	}
	const set = { n, shapes, spin, noise, cloudRad, cloudPh };
	cache.set(n, set);
	return set;
}
