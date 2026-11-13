// owner: D4-WP4 — read-only Node source verification for 40 §9.10 / Appendices A and C.
// Run manually: node crates/sloppy-ai/tests/d4_wp4_node.mjs [guided-diff root]
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { stripTypeScriptTypes } from 'node:module';
import vm from 'node:vm';

const root = process.argv[2] ?? '../guided-diff';
const source = readFileSync(`${root}/src/lib/server/generate.ts`, 'utf8');
const schemaStart = source.indexOf('const GUIDE_SCHEMA = ') + 'const GUIDE_SCHEMA = '.length;
const schema = vm.runInNewContext(`(${source.slice(schemaStart, source.indexOf(';', schemaStart))})`);
const context = vm.createContext({ MAX_DIFF_CHARS: 400_000, SHORT_HUNK_LINES: 30 });
vm.runInContext(stripTypeScriptTypes(source.slice(source.indexOf('function prompt('))), context);
const hash = (text) => createHash('sha256').update(text).digest('hex');
const asset = readFileSync(new URL('../assets/guide-prompt.txt', import.meta.url), 'utf8');
const rust = readFileSync(new URL('../src/guide/mod.rs', import.meta.url), 'utf8');
assert.equal(rust.match(/pub const GUIDE_SCHEMA: &str = r#"(.*?)"#;/s)[1], JSON.stringify(schema));
assert.equal(hash(JSON.stringify(schema)), '28e0bd92d79186c33aba256ce5ccb5888b1606b5b004925431cf0feaa1a12671');
for (const [pr, expected] of [
  ['', 'e30de2f81daa29a04275727599bba535b10715357f7ca11f325ad2cb7ce790f4'],
  ['{pr}', '802436cb8ec5c03a47569e41dd6897d1dbad4b08cf35b528a7fb712534ced2df'],
]) {
  const node = context.prompt('{start}', '{stop}', '{log}', [], pr)
    .replace('<diff>\n\n</diff>', '<diff>\n{diff}\n</diff>');
  const block = pr ? `${pr}\n\nWhere the change doesn't do what the description says, or does more than it says, point it out in the summary or in a note on the hunk.\n\n` : '';
  assert.equal(asset.replace('{pr_block}', block), node);
  assert.equal(hash(node), expected);
  console.log(`Node prompt ${pr || 'no PR'}: ${hash(node)}`);
}
assert.ok(!asset.endsWith('\n'));
console.log(`Node schema: ${hash(JSON.stringify(schema))}`);
console.log(`Template: ${hash(asset)} (${Buffer.byteLength(asset)} bytes); exact equality PASS`);

// The source filters then claims, so repeated IDs *within* a section survive.
const guides = readFileSync(`${root}/src/lib/server/guides.ts`, 'utf8');
const reconcile = guides.slice(guides.indexOf('export function reconcile('), guides.indexOf('/**\n * Re-checks'));
vm.runInContext(stripTypeScriptTypes(reconcile.replace('export ', '')), context);
const sections = context.reconcile({ sections: [{ title: 'A', hunks: ['h1', 'h1'] }] }, [{ hunks: [{ id: 'h1' }, { id: 'h2' }] }]);
assert.equal(JSON.stringify(sections[0].hunks), '["h1","h1"]');
assert.equal(sections[0].id, 's1');
assert.equal(JSON.stringify(sections[0].commits), '[]');
assert.equal(JSON.stringify(sections[0].notes), '[]');
assert.equal(sections[1].id, 'other');
console.log('Node reconcile duplicate/default semantics PASS');
