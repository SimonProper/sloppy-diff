// owner: P0 — 30 §9 verbatim assets, 04 §2.9
// Writes fixture.ts's BEFORE / AFTER maps, template literals evaluated, to <out>/{before,after}/<path>.
// The module can't be imported outside its SvelteKit app ($lib aliases), so this evaluates just the two
// object literals.
// usage: node tools/dump-fixture.mjs <guided-diff>/src/lib/server/testing/fixture.ts crates/sloppy-git/assets/fixture
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

const [source, out] = process.argv.slice(2);
if (!source || !out) throw new Error('usage: dump-fixture.mjs <fixture.ts> <out dir>');
const text = readFileSync(source, 'utf8');

function literal(name) {
	const start = text.indexOf(`export const ${name}: Record<string, string> = `);
	if (start < 0) throw new Error(`${name} not found`);
	const from = text.indexOf('{', start);
	const to = text.indexOf('\n};', from);
	return new Function(`return (${text.slice(from, to + 2)});`)();
}

const ORDER = ['src/cart.ts', 'src/format.ts', 'src/label.ts', 'NOTES.txt', 'src/util.ts'];
for (const [name, dir] of [['BEFORE', 'before'], ['AFTER', 'after']]) {
	const files = literal(name);
	if (JSON.stringify(Object.keys(files)) !== JSON.stringify(ORDER)) {
		throw new Error(`${name} keys changed: ${Object.keys(files)}`);
	}
	for (const [path, content] of Object.entries(files)) {
		const target = join(out, dir, path);
		mkdirSync(dirname(target), { recursive: true });
		writeFileSync(target, content);
	}
}
