import { findRef, parseRef, type SavedRefs } from '$lib/chat/refs';
import type { DiffFile } from '$lib/diff/types';

/**
 * How a ref's lines changed in the diff: added, removed, both, or not at all, and by how
 * many lines. Null when they're not in it, nothing to say of them then.
 */
export function refChange(
	files: DiffFile[],
	key: string,
	saved?: string
): { kind: 'add' | 'del' | 'mod' | 'ctx'; add: number; del: number } | null {
	const ref = parseRef(key);
	const found = ref && findRef(files, ref, saved);
	if (!found?.hunk || !found.span) return null;
	const lines = found.hunk.lines.slice(found.span.start, found.span.end + 1);
	const add = lines.filter((l) => l.kind === 'add').length;
	const del = lines.filter((l) => l.kind === 'del').length;
	const kind = add && del ? 'mod' : add ? 'add' : del ? 'del' : 'ctx';
	return { kind, add, del };
}

/** past this share of the drawing a box is a frame: the tint keeps to its outline */
const FRAME = 0.2;

/**
 * A drawing's parts with refs tinted by how the diff changed their lines, by how many said
 * when the pointer's on one: the drawing can't tell it otherwise. Only a part's own box is
 * tinted, its first, not a frame round others nor what's in it, and never one the agent
 * made the accent: that's what the drawing is about, the same colour whatever changed. Again
 * from scratch each time, the diff may have moved on.
 */
export function decorate(figure: Element, files: DiffFile[], saved?: SavedRefs) {
	const svg = figure.querySelector('svg');
	const view = svg?.viewBox.baseVal;
	const area = view ? view.width * view.height : 0;
	for (const el of figure.querySelectorAll('.diagram-tint'))
		el.classList.remove('diagram-tint', 'diagram-tint-line');
	for (const part of figure.querySelectorAll<SVGGraphicsElement>('[data-ref]')) {
		part.querySelector(':scope > title.diagram-count')?.remove();
		const change = refChange(files, part.dataset.ref!, saved?.[part.dataset.ref!]);
		if (!change) {
			delete part.dataset.change;
			continue;
		}
		part.dataset.change = change.kind;
		const box = part.matches(SHAPE)
			? part
			: part.querySelector<SVGGraphicsElement>(`:scope > :is(${SHAPE})`);
		if (box && change.kind !== 'ctx' && !box.closest('.accent')) {
			const { width, height } = box.getBBox();
			box.classList.add('diagram-tint');
			box.classList.toggle('diagram-tint-line', width * height > FRAME * area);
		}
		const counts = [change.add && `+${change.add}`, change.del && `−${change.del}`]
			.filter(Boolean)
			.join(' ');
		const title = document.createElementNS('http://www.w3.org/2000/svg', 'title');
		title.classList.add('diagram-count');
		title.textContent = `${part.dataset.name} · ${counts || 'unchanged'}`;
		part.prepend(title);
	}
}

const SHAPE = 'rect, circle, ellipse, polygon';

/** room kept between a label and the sides of its box */
const PAD = 8;

/**
 * A drawing's labels inside their boxes: the agent places them without seeing them, in a
 * font it can only guess the width of. A label wider than the box it's on is set smaller
 * until it fits; one on no box is ringed in the background, so a line under it doesn't
 * strike it through. Its box is the smallest one beside it that its middle is in.
 */
export function fit(figure: HTMLElement) {
	crop(figure);
	for (const text of figure.querySelectorAll<SVGTextElement>(':scope > svg text')) {
		text.style.fontSize = '';
		const own = text.getBBox();
		if (!own.width) continue;
		const [x, y] = [own.x + own.width / 2, own.y + own.height / 2];
		const box = [...(text.parentElement?.children ?? [])]
			.filter((el): el is SVGRectElement => el instanceof SVGRectElement)
			.map((rect) => rect.getBBox())
			.filter((b) => x >= b.x && x <= b.x + b.width && y >= b.y && y <= b.y + b.height)
			.sort((a, b) => a.width * a.height - b.width * b.height)[0];
		text.classList.toggle('diagram-loose', !box);
		const room = box && box.width - 2 * PAD;
		const width = text.getComputedTextLength();
		if (room && width > room) {
			const size = parseFloat(getComputedStyle(text).fontSize);
			text.style.fontSize = `${Math.max(7, (size * room) / width)}px`;
		}
	}
}

/** what's kept round what's drawn when a drawing's cut to it, as the prompt asks it drawn */
const MARGIN = 24;

/**
 * A drawing's viewBox cut down to what's drawn in it and its margin: the agent draws on a
 * canvas 640 wide whether it fills it or not, and the empty part would show it smaller,
 * beside nothing. Every step and state counts, hidden or not, so stepping doesn't move it.
 */
function crop(figure: HTMLElement) {
	const svg = figure.querySelector<SVGSVGElement>(':scope > svg');
	const view = svg?.viewBox.baseVal;
	const drawn = svg?.getBBox();
	if (!svg || !view?.width || !drawn?.width) return;
	const left = Math.max(view.x, drawn.x - MARGIN);
	const top = Math.max(view.y, drawn.y - MARGIN);
	const right = Math.min(view.x + view.width, drawn.x + drawn.width + MARGIN);
	const bottom = Math.min(view.y + view.height, drawn.y + drawn.height + MARGIN);
	svg.setAttribute('viewBox', `${left} ${top} ${right - left} ${bottom - top}`);
	figure.style.setProperty('--diagram-width', String(right - left));
}

/** a drawing's step moved by a ‹ or › button, or an arrow key, what stays moving to its place */
export function step(figure: HTMLElement, by: number) {
	jump(figure, Number(figure.dataset.at) + by);
}

/** a drawing taken to a step, by its dot, what stays moving to its place */
export function jump(figure: HTMLElement, to: number) {
	glide(figure, () => goTo(figure, to));
}

/**
 * A drawing shown as far as a step: the parts of later ones hidden and the earlier ones set
 * back, so the eye goes to what's new, and what the step is said above its controls. Step 0
 * is the whole of it, as the last step has it but nothing set back, for a drawing that opens
 * on where it ends up. Past the last step, the last.
 */
export function goTo(figure: HTMLElement, to: number) {
	const steps = Number(figure.dataset.steps);
	if (steps) {
		const first = figure.dataset.overview === undefined ? 1 : 0;
		const at = Math.min(steps, Math.max(first, to));
		figure.dataset.at = String(at);
		for (const part of figure.querySelectorAll<SVGElement>(':scope > svg [data-step]')) {
			const n = Number(part.dataset.step);
			part.classList.toggle('diagram-later', at > 0 && n > at);
			part.classList.toggle('diagram-past', at > 0 && n < at);
		}
		const counter = figure.querySelector('.diagram-at');
		if (counter) counter.textContent = at ? `${at} / ${steps}` : 'Overview';
		for (const dot of figure.querySelectorAll<HTMLElement>('[data-diagram-goto]')) {
			const n = Number(dot.dataset.diagramGoto);
			dot.classList.toggle('diagram-dot-past', n < at);
			if (n === at) dot.setAttribute('aria-current', 'step');
			else dot.removeAttribute('aria-current');
		}
		const caption = figure.querySelector('.diagram-caption');
		if (caption) {
			const desc = figure.querySelector(`:scope > svg desc[data-step="${at}"]`);
			caption.textContent = desc?.textContent?.trim() || (at ? '' : 'Overview');
		}
		for (const end of figure.querySelectorAll<HTMLButtonElement>('[data-diagram-step]'))
			end.disabled = at === (Number(end.dataset.diagramStep) < 0 ? first : steps);
	}
	settle(figure);
}

/** a drawing as the code was before the change or is after it: the other's parts hidden */
export function showState(button: HTMLElement) {
	const figure = button.closest<HTMLElement>('.diagram')!;
	const state = button.dataset.diagramState!;
	glide(figure, () => {
		for (const part of figure.querySelectorAll<SVGElement>('[data-state]'))
			part.classList.toggle('diagram-off', part.dataset.state !== state);
		settle(figure);
	});
	for (const other of figure.querySelectorAll<HTMLElement>('[data-diagram-state]'))
		other.setAttribute('aria-pressed', String(other === button));
}

/** a part hidden by a step not reached, the other state, or a later one of the same thing */
const HIDDEN = '.diagram-later, .diagram-off, .diagram-gone';

/** the same thing drawn more than once shown once, where the latest step reached has it */
function settle(figure: Element) {
	const latest = new Map<string, SVGElement>();
	for (const part of figure.querySelectorAll<SVGElement>('[data-key]')) {
		part.classList.remove('diagram-gone');
		if (part.closest(HIDDEN)) continue;
		const other = latest.get(part.dataset.key!);
		if (other && Number(other.dataset.step ?? 0) > Number(part.dataset.step ?? 0)) {
			part.classList.add('diagram-gone');
			continue;
		}
		other?.classList.add('diagram-gone');
		latest.set(part.dataset.key!, part);
	}
}

/** how long the same thing takes to move to where it is now */
const MOVE = 320;

/**
 * What `change` does to a drawing, the same thing in it, by its key, moving from where it
 * was to where it is now rather than fading out in one place and in at another: the reader
 * sees it go. Its label fades in once it's on its way, so the text isn't seen stretched.
 * With less motion asked for, only the fades.
 */
function glide(figure: HTMLElement, change: () => void) {
	const svg = figure.querySelector('svg');
	if (!svg || matchMedia('(prefers-reduced-motion: reduce)').matches) return change();
	const was = new Map<string, DOMRect>();
	for (const part of figure.querySelectorAll<SVGGraphicsElement>('[data-key]'))
		if (!part.closest(HIDDEN)) was.set(part.dataset.key!, part.getBoundingClientRect());
	change();
	// the screen's pixels to a unit of the drawing
	const unit = svg.getBoundingClientRect().width / (svg.viewBox.baseVal.width || 1);
	for (const part of figure.querySelectorAll<SVGGraphicsElement>('[data-key]')) {
		const from = was.get(part.dataset.key!);
		const to = part.getBoundingClientRect();
		if (part.closest(HIDDEN) || !from || !to.width || !to.height) continue;
		if (from.x === to.x && from.y === to.y && from.width === to.width) continue;
		const dx = (from.x - to.x) / unit;
		const dy = (from.y - to.y) / unit;
		Object.assign(part.style, { transformBox: 'fill-box', transformOrigin: '0 0' });
		const move = part.animate(
			[
				{
					transform: `translate(${dx}px, ${dy}px) scale(${from.width / to.width}, ${from.height / to.height})`,
					opacity: 1
				},
				{ transform: 'none', opacity: 1 }
			],
			{ duration: MOVE, easing: 'cubic-bezier(0.77, 0, 0.175, 1)' }
		);
		for (const text of part.querySelectorAll('text'))
			text.animate([{ opacity: 0 }, { opacity: 0, offset: 0.4 }, { opacity: 1 }], MOVE);
		move.onfinish = move.oncancel = () =>
			Object.assign(part.style, { transformBox: '', transformOrigin: '' });
	}
}

/** a group's parts lit together, the rest of the drawing set back; none, all of it as it was */
export function light(figure: HTMLElement, group?: string) {
	figure.classList.toggle('diagram-lighting', !!group);
	for (const part of figure.querySelectorAll<SVGElement>('[data-group]'))
		part.classList.toggle('diagram-lit', !!group && part.dataset.group === group);
}

/**
 * Everything in `root` pointing at the lines `key` does, chips and drawings' parts alike,
 * lit together: the pointer on one shows where the others are. None, none lit.
 */
export function lightRef(root: Element, key?: string) {
	for (const el of root.querySelectorAll('.ref-lit')) el.classList.remove('ref-lit');
	if (!key) return;
	for (const el of root.querySelectorAll(`[data-ref="${CSS.escape(key)}"]`))
		el.classList.add('ref-lit');
}
