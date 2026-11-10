import { describe, expect, it } from 'vitest';

import {
	ariaKeyshortcuts,
	canonicalFromEvent,
	isInputTarget,
	modifiersFromEvent,
	parseShortcut,
	shortcutParts,
	shouldFireInInput,
	validateShortcut
} from './keybindings.svelte';

const isMac = /Mac|iPhone|iPad|iPod/.test(
	(typeof navigator !== 'undefined' && (navigator.platform || navigator.userAgent)) || ''
);

describe('parseShortcut', () => {
	it('normalizes letter case and modifier order', () => {
		const a = parseShortcut('Mod+Shift+K');
		const b = parseShortcut('shift+mod+k');
		expect(a).toBe(b);
	});

	it('Mod resolves to meta on mac, ctrl elsewhere', () => {
		expect(parseShortcut('Mod+S')).toBe(isMac ? 'meta+s' : 'ctrl+s');
	});

	it('preserves multi-char keys verbatim', () => {
		expect(parseShortcut('Escape')).toBe('Escape');
		expect(parseShortcut('ArrowUp')).toBe('ArrowUp');
	});

	it('symbol keys parse with no implicit shift', () => {
		expect(parseShortcut('?')).toBe('?');
	});

	it('multichar aliases resolve to KeyboardEvent.key form', () => {
		expect(parseShortcut('esc')).toBe('Escape');
		expect(parseShortcut('Esc')).toBe('Escape');
		expect(parseShortcut('up')).toBe('ArrowUp');
		expect(parseShortcut('return')).toBe('Enter');
		expect(parseShortcut('del')).toBe('Delete');
		expect(parseShortcut('Space')).toBe(' ');
	});

	it('aliased shortcut matches the canonical event form', () => {
		expect(parseShortcut('Mod+esc')).toBe(parseShortcut('Mod+Escape'));
	});
});

describe('modifiersFromEvent', () => {
	it('names the platform Mod key', () => {
		const mods = (init: object) =>
			modifiersFromEvent({
				ctrlKey: false,
				altKey: false,
				shiftKey: false,
				metaKey: false,
				...init
			} as KeyboardEvent);
		expect(mods({ shiftKey: true })).toMatchObject({ shift: true, mod: false });
		expect(mods({ metaKey: true }).mod).toBe(isMac);
		expect(mods({ ctrlKey: true }).mod).toBe(!isMac);
	});
});

describe('canonicalFromEvent', () => {
	function ev(opts: {
		key: string;
		code?: string;
		ctrlKey?: boolean;
		metaKey?: boolean;
		altKey?: boolean;
		shiftKey?: boolean;
	}): KeyboardEvent {
		return {
			key: opts.key,
			code: opts.code,
			ctrlKey: !!opts.ctrlKey,
			metaKey: !!opts.metaKey,
			altKey: !!opts.altKey,
			shiftKey: !!opts.shiftKey
		} as unknown as KeyboardEvent;
	}

	it('matches parseShortcut for plain modifier shortcuts', () => {
		const keyEv = ev({
			key: 's',
			...(isMac ? { metaKey: true } : { ctrlKey: true })
		});
		expect(canonicalFromEvent(keyEv)).toBe(parseShortcut('Mod+S'));
	});

	it('uppercase letter with shift normalizes to lowercase+shift', () => {
		const keyEv = ev({
			key: 'Z',
			shiftKey: true,
			...(isMac ? { metaKey: true } : { ctrlKey: true })
		});
		expect(canonicalFromEvent(keyEv)).toBe(parseShortcut('Mod+Shift+Z'));
	});

	it('shifted symbol drops the shift modifier', () => {
		const keyEv = ev({ key: '?', shiftKey: true });
		expect(canonicalFromEvent(keyEv)).toBe(parseShortcut('?'));
	});

	it('space key matches a Space spec', () => {
		expect(canonicalFromEvent(ev({ key: ' ' }))).toBe(parseShortcut('Space'));
		expect(canonicalFromEvent(ev({ key: ' ', shiftKey: true }))).toBe(parseShortcut('Shift+Space'));
	});

	it('modifier-only keypress yields no key', () => {
		const keyEv = ev({ key: 'Shift', shiftKey: true });
		expect(canonicalFromEvent(keyEv)).toBe('shift+');
	});

	it('alt chords resolve letters and digits from ev.code', () => {
		const letter = ev({ key: 'ø', code: 'KeyO', altKey: true });
		expect(canonicalFromEvent(letter)).toBe(parseShortcut('Alt+O'));
		const digit = ev({ key: '™', code: 'Digit2', altKey: true });
		expect(canonicalFromEvent(digit)).toBe(parseShortcut('Alt+2'));
	});
});

describe('shortcutParts', () => {
	const modGlyph = isMac ? '⌘' : 'Ctrl';

	it('splits a modifier and key into typed parts', () => {
		expect(shortcutParts('Mod+S')).toEqual([
			{ type: 'mod', glyph: modGlyph },
			{ type: 'key', glyph: 'S' }
		]);
	});

	it('orders modifiers HIG-style on mac, ctrl-first elsewhere', () => {
		expect(shortcutParts('Mod+Shift+Z')).toEqual(
			isMac
				? [
						{ type: 'mod', glyph: '⇧' },
						{ type: 'mod', glyph: '⌘' },
						{ type: 'key', glyph: 'Z' }
					]
				: [
						{ type: 'mod', glyph: 'Ctrl' },
						{ type: 'mod', glyph: 'Shift' },
						{ type: 'key', glyph: 'Z' }
					]
		);
	});

	it('maps named keys to display glyphs', () => {
		expect(shortcutParts('Escape')).toEqual([{ type: 'key', glyph: 'Esc' }]);
		expect(shortcutParts('up')).toEqual([{ type: 'key', glyph: '↑' }]);
		expect(shortcutParts('Enter')).toEqual([{ type: 'key', glyph: '↵' }]);
		expect(shortcutParts('Backspace')).toEqual([{ type: 'key', glyph: '⌫' }]);
		expect(shortcutParts('Space')).toEqual([{ type: 'key', glyph: 'Space' }]);
	});

	it('uppercases single letters and passes symbols through', () => {
		expect(shortcutParts('k')).toEqual([{ type: 'key', glyph: 'K' }]);
		expect(shortcutParts('?')).toEqual([{ type: 'key', glyph: '?' }]);
	});
});

describe('ariaKeyshortcuts', () => {
	it('uses canonical ARIA modifier names', () => {
		expect(ariaKeyshortcuts(['Mod+S'])).toBe(isMac ? 'Meta+S' : 'Control+S');
	});

	it('preserves modifier order with shift', () => {
		expect(ariaKeyshortcuts(['Mod+Shift+Z'])).toBe(isMac ? 'Shift+Meta+Z' : 'Control+Shift+Z');
	});

	it('array input joins with a space', () => {
		const out = ariaKeyshortcuts(['Mod+Shift+Z', 'Mod+Y']);
		expect(out).toBe(isMac ? 'Shift+Meta+Z Meta+Y' : 'Control+Shift+Z Control+Y');
	});

	it('symbol key with no modifiers passes through', () => {
		expect(ariaKeyshortcuts(['?'])).toBe('?');
	});

	it('space spells out as Space per the ARIA spec', () => {
		expect(ariaKeyshortcuts(['Mod+Space'])).toBe(isMac ? 'Meta+Space' : 'Control+Space');
	});
});

describe('validateShortcut', () => {
	it('accepts a well-formed shortcut', () => {
		expect(validateShortcut('Mod+S')).toBeNull();
		expect(validateShortcut('Escape')).toBeNull();
		expect(validateShortcut('esc')).toBeNull();
	});

	it('rejects empty input', () => {
		expect(validateShortcut('')).toMatch(/empty/);
		expect(validateShortcut('   ')).toMatch(/empty/);
	});

	it('rejects a trailing or empty token', () => {
		expect(validateShortcut('Mod+')).toMatch(/empty token/);
		expect(validateShortcut('Mod++S')).toMatch(/empty token/);
	});

	it('rejects modifier-only shortcuts', () => {
		expect(validateShortcut('Mod+Shift')).toMatch(/no non-modifier key/);
		expect(validateShortcut('Ctrl')).toMatch(/no non-modifier key/);
	});
});

describe('shouldFireInInput', () => {
	it('returns the explicit override when set', () => {
		expect(shouldFireInInput('escape', true)).toBe(true);
		expect(shouldFireInInput(parseShortcut('Mod+S'), false)).toBe(false);
	});

	it('plain keys default to skip in inputs', () => {
		expect(shouldFireInInput('w')).toBe(false);
		expect(shouldFireInInput('Escape')).toBe(false);
	});

	it('modifier shortcuts default to fire in inputs', () => {
		expect(shouldFireInInput(parseShortcut('Mod+S'))).toBe(true);
	});

	it('native-input set defaults to skip even with a modifier', () => {
		expect(shouldFireInInput(parseShortcut('Mod+Z'))).toBe(false);
		expect(shouldFireInInput(parseShortcut('Mod+Shift+Z'))).toBe(false);
		expect(shouldFireInInput(parseShortcut('Mod+C'))).toBe(false);
		expect(shouldFireInInput(parseShortcut('Mod+A'))).toBe(false);
	});
});

describe('isInputTarget', () => {
	it('counts a key in a region that handles its own as typed', () => {
		const inRegion = {
			tagName: 'BUTTON',
			closest: (sel: string) => (sel === '[data-own-keys]' ? {} : null)
		};
		expect(isInputTarget(inRegion as unknown as EventTarget)).toBe(true);
		expect(
			isInputTarget({ tagName: 'BUTTON', closest: () => null } as unknown as EventTarget)
		).toBe(false);
	});

	it('text-entry inputs count, type defaults to text', () => {
		expect(isInputTarget({ tagName: 'INPUT' } as unknown as EventTarget)).toBe(true);
		expect(
			isInputTarget({
				tagName: 'INPUT',
				type: 'search'
			} as unknown as EventTarget)
		).toBe(true);
		expect(isInputTarget({ tagName: 'TEXTAREA' } as unknown as EventTarget)).toBe(true);
		expect(isInputTarget({ isContentEditable: true } as unknown as EventTarget)).toBe(true);
	});

	it("non-text controls don't count", () => {
		expect(
			isInputTarget({
				tagName: 'INPUT',
				type: 'checkbox'
			} as unknown as EventTarget)
		).toBe(false);
		expect(isInputTarget({ tagName: 'INPUT', type: 'radio' } as unknown as EventTarget)).toBe(
			false
		);
		expect(isInputTarget({ tagName: 'SELECT' } as unknown as EventTarget)).toBe(false);
		expect(isInputTarget({ tagName: 'DIV' } as unknown as EventTarget)).toBe(false);
		expect(isInputTarget(null)).toBe(false);
	});
});
