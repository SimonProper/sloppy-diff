// owner: D3a-WP3 — 30 §6.6 port rule 1, §9 verbatim assets
// Writes JSON.stringify(raw_grammar) of the 15 @twinkleplop language packages (0.1.4) and guided-diff's cpp.ts
// to <out>/<lang>.json. Reads <guided-diff> only. Needs Node >= 22.6 (cpp.ts is imported with type stripping).
// usage: node tools/twinkleplop/dump.mjs <guided-diff> crates/sloppy-diff/assets/twinkleplop
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

export const LANGS = [
	'bash', 'cpp', 'css', 'go', 'html', 'javascript', 'json', 'markdown',
	'python', 'rust', 'sql', 'svelte', 'toml', 'tsx', 'typescript', 'yaml'
];

const pin = (root, name, version) => {
	const pkg = JSON.parse(readFileSync(join(root, 'node_modules/@twinkleplop', name, 'package.json'), 'utf8'));
	if (pkg.version !== version) throw new Error(`@twinkleplop/${name} is ${pkg.version}, want ${version}`);
};

/** The language module: the npm package's dist, or guided-diff's cpp.ts. */
export async function load(root, lang) {
	if (lang === 'cpp') return import(pathToFileURL(join(root, 'src/lib/server/cpp.ts')).href);
	pin(root, lang, '0.1.4');
	return import(pathToFileURL(join(root, 'node_modules/@twinkleplop', lang, 'dist/index.js')).href);
}

/** JSON.stringify, refusing anything it would drop or mangle (core's Symbol char classes, functions). */
export function stringify(grammar) {
	return JSON.stringify(grammar, (key, value) => {
		if (typeof value === 'symbol' || typeof value === 'function') {
			throw new Error(`raw_grammar has a ${typeof value} at "${key}"`);
		}
		return value;
	});
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
	const [root, out] = process.argv.slice(2);
	if (!root || !out) throw new Error('usage: dump.mjs <guided-diff> <out dir>');
	pin(root, 'core', '0.2.1');
	mkdirSync(out, { recursive: true });
	for (const lang of LANGS) {
		const { raw_grammar } = await load(root, lang);
		writeFileSync(join(out, `${lang}.json`), stringify(raw_grammar));
	}
}
