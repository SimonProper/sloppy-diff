/**
 * The app's icons, each drawn once on a 16 grid in strokes of the text colour, its ends and
 * corners round. What's filled says so itself. Drawn by <Icon name="...">.
 */
export const icons = {
	close: '<path d="m4.5 4.5 7 7m0-7-7 7"/>',
	check: '<path d="m3.5 8.5 3 3 6-7"/>',
	plus: '<path d="M8 3.5v9M3.5 8h9"/>',
	minus: '<path d="M4.5 8h7"/>',
	'chevron-down': '<path d="m4 6 4 4 4-4"/>',
	'chevron-up': '<path d="m4 10 4-4 4 4"/>',
	'chevron-right': '<path d="m6 4 4 4-4 4"/>',
	'chevron-left': '<path d="m10 4-4 4 4 4"/>',
	'caret-right': '<path d="M6 4l4 4-4 4z" fill="currentColor" stroke="none"/>',
	'arrow-right': '<path d="M3 8h10M9.5 4.5 13 8l-3.5 3.5"/>',
	'arrow-left': '<path d="M13 8H3m3.5-3.5L3 8l3.5 3.5"/>',
	'arrow-up': '<path d="M8 12.5v-9M4 7l4-4 4 4"/>',
	swap: '<path d="M2.5 5.5h10l-3-3M13.5 10.5h-10l3 3"/>',
	expand: '<path d="M9.5 2.5h4v4M13.5 2.5 9 7M6.5 13.5h-4v-4M2.5 13.5 7 9"/>',
	fullscreen: '<path d="M6 2H2v4m8-4h4v4M2 10v4h4m8-4v4h-4"/>',
	'fullscreen-exit': '<path d="M6 2v4H2m8-4v4h4M6 14v-4H2m8 4v-4h4"/>',
	// the lines either side of a change drawn together, or pulled apart to show the whole file
	fold: '<path d="M3 8h10M8 1.5v4M5.5 3 8 5.5 10.5 3M8 14.5v-4M5.5 13 8 10.5 10.5 13"/>',
	unfold: '<path d="M3 8h10M8 5.5v-4M5.5 4 8 1.5 10.5 4M8 10.5v4M5.5 12 8 14.5 10.5 12"/>',
	file: '<path d="M4 2h5l3 3v9H4z"/><path d="M9 2v3h3"/>',
	terminal:
		'<rect x="2" y="3" width="12" height="10" rx="1.5"/><path d="m5 6.5 2 1.5-2 1.5M8.5 10h2.5"/>',
	globe:
		'<circle cx="8" cy="8" r="6"/><path d="M2 8h12M8 2c1.7 1.8 2.5 3.8 2.5 6S9.7 12.2 8 14C6.3 12.2 5.5 10.2 5.5 8S6.3 3.8 8 2z"/>',
	search: '<circle cx="7" cy="7" r="4.5"/><path d="m10.5 10.5 3 3"/>',
	refresh: '<path d="M13 8a5 5 0 1 1-1.5-3.5M13 2.5V5h-2.5"/>',
	history: '<path d="M2.5 8a5.5 5.5 0 1 0 1.6-3.9M2.5 2.5V5H5M8 5.5V8l1.75 1.25"/>',
	clock: '<circle cx="8" cy="8" r="5.5"/><path d="M8 5.5V8l1.5 1.5"/>',
	info: '<circle cx="8" cy="8" r="6"/><path d="M8 7.5v3.5M8 5v.01"/>',
	issue: '<circle cx="8" cy="8" r="5.5"/><path d="M8 7.5v1"/>',
	comment: '<path d="M3 3.5h10v7H7.5L4.5 13v-2.5H3z"/>',
	pencil: '<path d="M10.5 2.75l2.75 2.75L5.5 13.25H2.75V10.5zM9 4.25l2.75 2.75"/>',
	trash:
		'<path d="M2.75 4.25h10.5M6.25 4.25V2.75h3.5v1.5M4 4.25l.6 8.4c.05.6.55 1.1 1.15 1.1h4.5c.6 0 1.1-.5 1.15-1.1l.6-8.4"/>',
	more: '<g fill="currentColor" stroke="none"><circle cx="3" cy="8" r="1.4"/><circle cx="8" cy="8" r="1.4"/><circle cx="13" cy="8" r="1.4"/></g>',
	'more-vertical':
		'<g fill="currentColor" stroke="none"><circle cx="8" cy="3" r="1.4"/><circle cx="8" cy="8" r="1.4"/><circle cx="8" cy="13" r="1.4"/></g>',
	stop: '<rect x="3" y="3" width="10" height="10" rx="1.5" fill="currentColor" stroke="none"/>',
	sparkle:
		'<path d="M8 2.5 9.3 6.2 13 7.5 9.3 8.8 8 12.5 6.7 8.8 3 7.5l3.7-1.3zM12.5 11.5l.5 1.5 1.5.5-1.5.5-.5 1.5-.5-1.5-1.5-.5 1.5-.5z"/>',
	sliders:
		'<path d="M2.5 4.5h6M11.5 4.5h2M2.5 11.5h2M7.5 11.5h6"/><circle cx="10" cy="4.5" r="1.5"/><circle cx="6" cy="11.5" r="1.5"/>',
	checklist: '<path d="M2 4.5l1.2 1.2L5.5 3.5M2 10l1.2 1.2L5.5 9M8 4.5h6M8 10h6"/>',
	folder:
		'<path d="M2 4.5c0-.6.4-1 1-1h3.3l1.4 1.5H13c.6 0 1 .4 1 1V12c0 .6-.4 1-1 1H3c-.6 0-1-.4-1-1z"/>',
	branch:
		'<circle cx="4.5" cy="3.5" r="1.5"/><circle cx="4.5" cy="12.5" r="1.5"/><circle cx="11.5" cy="5" r="1.5"/><path d="M4.5 5v6M11.5 6.5c0 3-7 2-7 4.5"/>',
	commit: '<circle cx="8" cy="8" r="2.5"/><path d="M1 8h4.5M10.5 8H15"/>',
	'pull-request':
		'<circle cx="4" cy="3.5" r="1.5"/><circle cx="4" cy="12.5" r="1.5"/><circle cx="12" cy="12.5" r="1.5"/><path d="M4 5v6M12 11V6.5c0-1.5-1-2.5-2.5-2.5H7m1.5-1.5L7 4l1.5 1.5"/>',
	tag: '<path d="M2 2h5.5L14 8.5 8.5 14 2 7.5z"/><circle cx="5" cy="5" r=".75" fill="currentColor"/>',
	sidebar: '<rect x="2" y="2.5" width="12" height="11" rx="2"/><path d="M6 2.5v11"/>',
	// the sidebar with a chevron to fold it into a rail, or its column filled to keep it open
	'sidebar-fold':
		'<rect x="2" y="2.5" width="12" height="11" rx="2"/><path d="M6 2.5v11m5-7.5-2 2 2 2"/>',
	'sidebar-keep':
		'<rect x="2" y="2.5" width="12" height="11" rx="2"/><path d="M6 2.5v11"/><path d="M4 5v6" stroke-width="2.5"/>',
	split: '<rect x="2" y="3" width="12" height="10" rx="2"/><path d="M8 3v10"/>',
	unified: '<rect x="2" y="3" width="12" height="10" rx="2"/><path d="M4.5 6.5h7M4.5 9.5h7"/>',
	list: '<path d="M3 4h10M3 8h10M3 12h10"/>',
	tree: '<path d="M3 3.5h5M6 8h7M6 12.5h7M4.5 3.5v9H6M4.5 8H6"/>',
	monitor: '<rect x="2" y="3" width="12" height="8" rx="1.5"/><path d="M6 13.5h4"/>',
	sun: '<circle cx="8" cy="8" r="2.75"/><path d="M8 1.75v1.5M8 12.75v1.5M1.75 8h1.5M12.75 8h1.5M3.6 3.6l1.05 1.05M11.35 11.35l1.05 1.05M3.6 12.4l1.05-1.05M11.35 4.65l1.05-1.05"/>',
	moon: '<path d="M13 9.5A5.5 5.5 0 0 1 6.5 3a5.5 5.5 0 1 0 6.5 6.5z"/>',
	drop: '<path d="M8 2.25s-4 4.4-4 7.25a4 4 0 0 0 8 0c0-2.85-4-7.25-4-7.25z"/>',
	palette:
		'<path d="M8 2a6 6 0 0 0 0 12c.8 0 1.2-.6 1.2-1.2 0-.9-.7-1.2-.7-2 0-.7.6-1.3 1.3-1.3H11a3 3 0 0 0 3-3C14 4.3 11.3 2 8 2z"/><circle cx="5.25" cy="7.5" r=".5"/><circle cx="7" cy="5" r=".5"/><circle cx="10" cy="5" r=".5"/>'
} as const;

export type IconName = keyof typeof icons;
