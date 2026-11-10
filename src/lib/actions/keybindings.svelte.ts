import { on } from 'svelte/events';

export interface Shortcut {
	keys: string[];
	allowInInputs?: boolean;
}

const ModifierOrder = ['ctrl', 'alt', 'shift', 'meta'] as const;
type Modifier = (typeof ModifierOrder)[number];

const isMac =
	typeof navigator !== 'undefined' &&
	/Mac|iPhone|iPad|iPod/.test(navigator.platform || navigator.userAgent);

function tokenToModifier(token: string): Modifier | null {
	const t = token.toLowerCase();
	if (t === 'mod') return isMac ? 'meta' : 'ctrl';
	if (t === 'cmd') return 'meta';
	if (t === 'ctrl' || t === 'control') return 'ctrl';
	if (t === 'alt' || t === 'option' || t === 'opt') return 'alt';
	if (t === 'shift') return 'shift';
	if (t === 'meta') return 'meta';
	return null;
}

const MacModGlyph: Record<Modifier, string> = {
	ctrl: '⌃',
	alt: '⌥',
	shift: '⇧',
	meta: '⌘'
};

const WinModLabel: Record<Modifier, string> = {
	ctrl: 'Ctrl',
	alt: 'Alt',
	shift: 'Shift',
	meta: 'Win'
};

const AriaModName: Record<Modifier, string> = {
	ctrl: 'Control',
	alt: 'Alt',
	shift: 'Shift',
	meta: 'Meta'
};

const NamedKeyGlyph: Record<string, string> = {
	Escape: 'Esc',
	ArrowUp: '↑',
	ArrowDown: '↓',
	ArrowLeft: '←',
	ArrowRight: '→',
	Enter: '↵',
	Backspace: '⌫',
	Delete: 'Del',
	' ': 'Space',
	Tab: 'Tab'
};

// Multichar key aliases. Resolved at parse/format time so shortcuts like
// "esc" or "up" match a KeyboardEvent whose `key` is "Escape" / "ArrowUp".
const KeyAliases: Record<string, string> = {
	esc: 'Escape',
	escape: 'Escape',
	enter: 'Enter',
	return: 'Enter',
	tab: 'Tab',
	backspace: 'Backspace',
	del: 'Delete',
	delete: 'Delete',
	space: ' ',
	up: 'ArrowUp',
	arrowup: 'ArrowUp',
	down: 'ArrowDown',
	arrowdown: 'ArrowDown',
	left: 'ArrowLeft',
	arrowleft: 'ArrowLeft',
	right: 'ArrowRight',
	arrowright: 'ArrowRight',
	pageup: 'PageUp',
	pagedown: 'PageDown',
	home: 'Home',
	end: 'End'
};

function normalizeKeyToken(token: string): string {
	if (token.length <= 1) return token;
	return KeyAliases[token.toLowerCase()] ?? token;
}

function splitTokens(keys: string): { mods: Set<Modifier>; key: string } {
	const tokens = keys.split('+').map((t) => t.trim());
	const keyToken = tokens.pop() ?? '';
	const mods = new Set<Modifier>();
	for (const t of tokens) {
		const m = tokenToModifier(t);
		if (m) mods.add(m);
	}
	return { mods, key: keyToken };
}

export interface ShortcutPart {
	type: 'mod' | 'key';
	glyph: string;
}

export function shortcutParts(keys: string): ShortcutPart[] {
	const { mods, key } = splitTokens(keys);
	const normalized = normalizeKeyToken(key);
	const parts: ShortcutPart[] = [];
	for (const m of ModifierOrder) {
		if (!mods.has(m)) continue;
		parts.push({ type: 'mod', glyph: isMac ? MacModGlyph[m] : WinModLabel[m] });
	}
	const displayKey =
		NamedKeyGlyph[normalized] ?? (normalized.length === 1 ? normalized.toUpperCase() : normalized);
	parts.push({ type: 'key', glyph: displayKey });
	return parts;
}

/** A shortcut as it's written in a tooltip: ⌘⇧G on a Mac, Ctrl+Shift+G elsewhere. */
export function shortcutText(keys: string): string {
	return shortcutParts(keys)
		.map((p) => p.glyph)
		.join(isMac ? '' : '+');
}

export function ariaKeyshortcuts(keys: string[]): string {
	return keys
		.map((entry) => {
			const { mods, key } = splitTokens(entry);
			const normalized = normalizeKeyToken(key);
			const parts: string[] = [];
			for (const m of ModifierOrder) {
				if (mods.has(m)) parts.push(AriaModName[m]);
			}
			// ARIA requires the literal space character to be spelled "Space".
			if (normalized === ' ') {
				parts.push('Space');
			} else {
				parts.push(normalized.length === 1 ? normalized.toUpperCase() : normalized);
			}
			return parts.join('+');
		})
		.join(' ');
}

export function parseShortcut(keys: string): string {
	const { mods, key: keyToken } = splitTokens(keys);
	const key = keyToken.length === 1 ? keyToken.toLowerCase() : normalizeKeyToken(keyToken);
	const sorted = ModifierOrder.filter((m) => mods.has(m));
	return [...sorted, key].join('+');
}

export function validateShortcut(keys: string): string | null {
	const trimmed = keys.trim();
	if (!trimmed) return 'shortcut is empty';
	const tokens = trimmed.split('+').map((t) => t.trim());
	if (tokens.some((t) => !t)) return `shortcut "${keys}" has an empty token`;
	const last = tokens[tokens.length - 1];
	if (tokenToModifier(last)) {
		return `shortcut "${keys}" has no non-modifier key`;
	}
	return null;
}

export function canonicalFromEvent(ev: KeyboardEvent): string {
	const mods = new Set<Modifier>(ModifierOrder.filter((m) => ev[`${m}Key`]));
	let key = ev.key ?? '';
	if (key === 'Control' || key === 'Alt' || key === 'Shift' || key === 'Meta') {
		key = '';
	}
	if (mods.has('alt') && /^(Key[A-Z]|Digit[0-9])$/.test(ev.code)) {
		key = ev.code.replace(/^(Key|Digit)/, '').toLowerCase();
	} else if (key.length === 1) {
		key = key.toLowerCase();
		// Shifted symbols like "?" (from Shift+/) report shiftKey=true with
		// key="?". Drop Shift so a spec "?" matches. Letters, digits and
		// space are not shift-produced, so their Shift chords stay distinct.
		if (mods.has('shift') && !/^[a-z0-9 ]$/.test(key)) {
			mods.delete('shift');
		}
	}
	const sorted = ModifierOrder.filter((m) => mods.has(m));
	return [...sorted, key].join('+');
}

// "mod" is the platform's Mod key, as in shortcuts.
export type ModifierState = Record<Modifier | 'mod', boolean>;

export function modifiersFromEvent(ev: KeyboardEvent | MouseEvent): ModifierState {
	return {
		ctrl: ev.ctrlKey,
		alt: ev.altKey,
		shift: ev.shiftKey,
		meta: ev.metaKey,
		mod: isMac ? ev.metaKey : ev.ctrlKey
	};
}

const NoModifiers: ModifierState = {
	ctrl: false,
	alt: false,
	shift: false,
	meta: false,
	mod: false
};

function hasNonShiftModifier(canonical: string): boolean {
	const parts = canonical.split('+');
	const mods = parts.slice(0, -1);
	return mods.some((m) => m === 'ctrl' || m === 'alt' || m === 'meta');
}

// OS / browser-native shortcuts while a text input is focused. The dispatcher
// never fires app bindings for these (regardless of modifier-shortcut default)
// unless a binding explicitly opts in with `allowInInputs: true`.
const NativeInputKeys = new Set<string>([
	parseShortcut('Mod+A'),
	parseShortcut('Mod+C'),
	parseShortcut('Mod+V'),
	parseShortcut('Mod+X'),
	parseShortcut('Mod+Z'),
	parseShortcut('Mod+Shift+Z'),
	parseShortcut('Mod+Y')
]);

// Input types where the user is typing text. Checkbox/radio/range/button-like
// inputs and selects don't take text, so shortcuts stay live on them.
const TextEntryInputTypes = new Set([
	'text',
	'search',
	'password',
	'email',
	'url',
	'tel',
	'number',
	'date',
	'datetime-local',
	'month',
	'week',
	'time'
]);

// A region that handles its own plain keys, as a field does: data-own-keys on it
export function isInputTarget(target: EventTarget | null): boolean {
	if (!target || typeof target !== 'object') return false;
	const t = target as {
		tagName?: string;
		type?: string;
		isContentEditable?: boolean;
		closest?: (selector: string) => Element | null;
	};
	if (t.closest?.('[data-own-keys]')) return true;
	if (t.tagName === 'INPUT') return TextEntryInputTypes.has(t.type || 'text');
	if (t.tagName === 'TEXTAREA') return true;
	return t.isContentEditable === true;
}

export function isNativeTabTarget(canonical: string, target: EventTarget | null): boolean {
	if (canonical !== 'Tab' && canonical !== 'shift+Tab') return false;
	const tag = (target as { tagName?: string } | null)?.tagName;
	return tag === 'INPUT' || tag === 'SELECT';
}

export function shouldFireInInput(canonical: string, allowInInputs?: boolean): boolean {
	if (allowInInputs !== undefined) return allowInInputs;
	if (NativeInputKeys.has(canonical)) return false;
	return hasNonShiftModifier(canonical);
}

let held = $state.raw(NoModifiers);

if (typeof window !== 'undefined') {
	const update = (ev: KeyboardEvent | PointerEvent) => {
		if (ev.type !== 'keyup' && isInputTarget(ev.target)) return;
		held = modifiersFromEvent(ev);
	};
	on(window, 'keydown', update, { capture: true });
	on(window, 'keyup', update, { capture: true });
	on(window, 'pointerdown', update, { capture: true });
	on(window, 'blur', () => (held = NoModifiers));
}

export function heldModifiers(): ModifierState {
	return held;
}
