// owner: P0 — 04 §2.9 "Copied byte-for-byte by P0" (the fixture maps: tools/dump-fixture.mjs)
// usage: node tools/copy-assets.mjs <guided-diff checkout> <sloppy-rust-code root>
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

const [from, to] = process.argv.slice(2);
if (!from || !to) throw new Error('usage: copy-assets.mjs <guided-diff> <sloppy-rust-code>');
const app = 'crates/sloppy-app/assets';
const put = (target, data) => {
	mkdirSync(dirname(join(to, target)), { recursive: true });
	writeFileSync(join(to, target), data);
};
const copy = (source, target) => put(target, readFileSync(join(from, source)));

copy('src/lib/themes/nextstep.custom.css', `${app}/themes/nextstep.custom.css`);
copy('src/lib/themes/solaris-cde.custom.css', `${app}/themes/solaris-cde.custom.css`);
copy('src/lib/hairline/kernel.js', `${app}/hairline/kernel.js`);
copy('src/lib/hairline/sorter.js', `${app}/hairline/sorter.js`);
for (const f of ['icon.svg', 'icon.png', 'icon.icns']) copy(`electron/${f}`, `${app}/icon/${f}`);
copy('src/lib/assets/favicon.svg', `${app}/icon/favicon.svg`);
copy('src/lib/server/testing/pr.json', 'crates/sloppy-gh/tests/fixtures/pr.json');

// the text between the backticks of a template literal with no `${}` and no escapes
function literal(file, name) {
	const text = readFileSync(join(from, file), 'utf8');
	const open = text.indexOf('`', text.indexOf(`const ${name} = \``));
	const close = text.indexOf('`', open + 1);
	const body = text.slice(open + 1, close);
	if (body.includes('\\') || body.includes('${')) throw new Error(`${name} has escapes; evaluate it instead`);
	return body;
}
// SAMPLE: from `diff --git` (line 6) through the newline ending line 30, literal tabs
put(`${app}/theme/sample.diff`, literal('src/routes/theme/+page.server.ts', 'SAMPLE'));
// QUERY: gh.ts lines 84–140
put('crates/sloppy-gh/assets/pull_request.graphql', literal('src/lib/server/gh.ts', 'QUERY'));
