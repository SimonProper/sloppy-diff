import { createHash } from 'node:crypto';
import sanitizeHtml from 'sanitize-html';
import { parseRef } from '$lib/chat/refs';
import { icons } from '$lib/icons';

/** a drawing's source as written, past which it's shown as its code instead */
const MAX_CHARS = 64_000;

const SHAPES = ['path', 'rect', 'circle', 'ellipse', 'line', 'polyline', 'polygon'];
const TAGS = ['svg', 'g', 'defs', 'marker', 'use', 'text', 'tspan', 'title', 'desc', ...SHAPES];

const GEOMETRY = [
	...['x', 'y', 'x1', 'y1', 'x2', 'y2', 'cx', 'cy', 'r', 'rx', 'ry', 'dx', 'dy'],
	...['width', 'height', 'd', 'points', 'transform', 'pathLength']
];
const PAINT = [
	...['fill', 'stroke', 'stroke-width', 'stroke-dasharray', 'stroke-linecap', 'stroke-linejoin'],
	...['opacity', 'fill-opacity', 'stroke-opacity', 'marker-start', 'marker-mid', 'marker-end']
];
const TEXT = ['text-anchor', 'dominant-baseline', 'font-weight', 'font-size'];
/** what the app does with a part: open lines, light up together, show at a step, or before or after, move as the same thing */
const PARTS = ['class', 'id', 'data-ref', 'data-group', 'data-step', 'data-state', 'data-key'];

/**
 * The app styles a part by these, nothing else does: emphasis, the one thing to look at,
 * fills, the type scale, an arrowhead. How the diff changed a part's lines is the app's to
 * colour, never the agent's
 */
export const CLASSES = [
	...['fg', 'muted', 'faint', 'accent', 'wash', 'solid'],
	...['head', 'note', 'mono', 'bold', 'arrow', 'dashed']
];

/** colours only as the tone gives them, or nothing, or a gradient's or marker's own */
const PAINTS = /^(?:none|currentColor|transparent)$/;
const LOCAL = /^url\(#([\w-]+)\)$/;

/**
 * An agent's SVG as the page can show it inline: shapes and text, coloured by the app's
 * tones, never a script, a handler, a style of its own or anything loaded from elsewhere,
 * an image or a font, a way to send data out of a prompt injection. Its ids are its own,
 * so they can't stand in for the page's. Null when there's no drawing left of it, shown
 * as its code then.
 */
export function renderDiagram(source: string): string | null {
	if (source.length > MAX_CHARS || !/^\s*<svg[\s>]/.test(source)) return null;
	const prefix = 'd' + createHash('sha1').update(source).digest('hex').slice(0, 8) + '-';
	const local = (value: string) => value.replace(/#([\w-]+)/, `#${prefix}$1`);
	let steps = 0;
	let states = false;
	let overview = false;
	/** its viewBox's, past which it's not scaled up any further than half as big again */
	let width = 640;
	const svg = sanitizeHtml(source, {
		allowedTags: TAGS,
		allowedAttributes: {
			svg: ['viewBox', 'data-overview'],
			use: ['href', ...GEOMETRY, ...PARTS],
			marker: ['viewBox', 'refX', 'refY', 'markerWidth', 'markerHeight', 'orient', 'id'],
			'*': [...GEOMETRY, ...PAINT, ...TEXT, ...PARTS, 'tabindex', 'role', 'data-name']
		},
		// a step's parts past the first are hidden until it's reached, the before's until it's asked for
		allowedClasses: { '*': [...CLASSES, 'diagram-later', 'diagram-off'] },
		parser: { xmlMode: true },
		transformTags: {
			'*': (tagName, attribs) => {
				const out: sanitizeHtml.Attributes = {};
				for (const [name, value] of Object.entries(attribs)) {
					if (/url\(/i.test(value)) {
						if (LOCAL.test(value.trim())) out[name] = local(value.trim());
					} else if (name === 'fill' || name === 'stroke') {
						if (PAINTS.test(value.trim())) out[name] = value.trim();
					} else if (name === 'href') {
						if (/^#[\w-]+$/.test(value)) out[name] = local(value);
					} else if (name === 'id') {
						if (/^[\w-]+$/.test(value)) out[name] = prefix + value;
					} else if (name === 'data-step') {
						if (/^[1-9]\d?$/.test(value)) {
							out[name] = value;
							steps = Math.max(steps, Number(value));
						}
					} else if (name === 'data-state') {
						if (value === 'before' || value === 'after') {
							out[name] = value;
							states = true;
						}
					} else if (name === 'data-group' || name === 'data-key') {
						if (/^[\w-]{1,40}$/.test(value)) out[name] = value;
					} else if (name === 'data-ref') {
						const ref = parseRef(value);
						if (ref) {
							// a part that opens lines is a button to the keyboard too
							Object.assign(out, { [name]: value, tabindex: '0', role: 'button' });
							out['data-name'] = ref.path.split('/').pop()!;
						}
					} else if (name !== 'tabindex' && name !== 'role' && name !== 'data-name') {
						out[name] = value;
					}
				}
				// the root comes first: whether it opens on the whole of it, every step shown
				if (tagName === 'svg') overview = 'data-overview' in out;
				// a step's parts past the first hidden until it's reached, unless it opens on the
				// whole of it, the before's until it's asked for
				const hidden = [
					!overview && Number(out['data-step']) > 1 && 'diagram-later',
					out['data-state'] === 'before' && 'diagram-off'
				].filter(Boolean);
				if (hidden.length) out.class = [out.class, ...hidden].filter(Boolean).join(' ');
				// the app's arrowhead, in the colour of its line
				if (/\barrow\b/.test(out.class ?? '')) out['marker-end'] = `url(#${prefix}arrow)`;
				// it fills the answer's width, as high as its viewBox has it
				if (tagName === 'svg') {
					delete out.width;
					delete out.height;
					out.role = 'img';
					width = Number(out.viewBox?.trim().split(/[\s,]+/)[2]) || width;
				}
				return { tagName, attribs: out };
			}
		}
	});
	if (!/^<svg[\s>]/.test(svg)) return null;
	// an arrowhead that takes its line's colour, as thin as its line
	const arrow = `<defs><marker id="${prefix}arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="9" markerHeight="9" orient="auto-start-reverse" markerUnits="userSpaceOnUse"><path d="M2 1.5 9 5 2 8.5"/></marker></defs>`;
	const drawing = svg.replace(/^<svg[^>]*>/, (open) => open + arrow);
	const toggle = states
		? `<div class="diagram-states" role="group" aria-label="Show the code"><button type="button" data-diagram-state="before" aria-pressed="false">Before</button><button type="button" data-diagram-state="after" aria-pressed="true">After</button></div>`
		: '';
	// an overview only before a build-up of more than one step
	if (steps < 2) overview = false;
	const first = overview ? 0 : 1;
	// a dot a step, a ring before them for the overview; past a handful, the step's number
	const track =
		steps <= MAX_DOTS
			? `<div class="diagram-track">${Array.from({ length: steps + 1 - first }, (_, i) => {
					const n = i + first;
					return `<button type="button" class="diagram-dot${n ? '' : ' diagram-dot-overview'}" data-diagram-goto="${n}" aria-label="${n ? `Step ${n}` : 'Overview'}"${n === first ? ' aria-current="step"' : ''}></button>`;
				}).join('')}</div>`
			: `<span class="diagram-at">${overview ? 'Overview' : `1 / ${steps}`}</span>`;
	const stepper = steps
		? `<div class="diagram-steps"><button type="button" data-diagram-step="-1" aria-label="Previous step" disabled>${icon('chevron-left')}</button>${track}<button type="button" data-diagram-step="1" aria-label="Next step"${steps === 1 ? ' disabled' : ''}>${icon('chevron-right')}</button></div>`
		: '';
	// what the step shown is, as the drawing's <desc> for it says, above the controls
	const caption = steps ? `<p class="diagram-caption" aria-live="polite"></p>` : '';
	const controls =
		toggle || stepper ? `<div class="diagram-controls">${caption}${toggle}${stepper}</div>` : '';
	// too small beside a diff to read, as big as the window in a dialog
	const expand = `<button type="button" class="diagram-expand" data-diagram-expand aria-label="Enlarge">${icon('expand')}</button>`;
	// at its first step, or the whole of it, stepped through from there
	return `<figure class="diagram" data-at="${first}" data-steps="${steps}"${overview ? ' data-overview' : ''} style="--diagram-width: ${width}">${expand}${drawing}${controls}</figure>\n`;
}

/** steps past which they're counted rather than drawn as dots */
const MAX_DOTS = 9;

/** one of the app's icons, as <Icon> draws it */
const icon = (name: keyof typeof icons) =>
	`<svg viewBox="0 0 16 16" class="diagram-icon" aria-hidden="true">${icons[name]}</svg>`;
