// owner: D3a-WP3 — 30 §6.6 port rule 5 (conformance corpus), §9.5 T-CORPUS-<lang>
// Writes <out>/<lang>.json = [{name, input, lexed, final}] with UTF-8 byte offsets, tokens as [start, end, type]:
//   lexed = core tokenize(input, compile(raw_grammar)), no reclassifiers
//   final = the package's tokenize()(input), as guided-diff's tokenRanges returns it
// Inputs per language: the hand-picked snippets below (the 30 §9.5 goldens first), every cpp.test.ts row for cpp,
// then every file of that language under <guided-diff>/src. Reads <guided-diff> only.
// usage: node tools/twinkleplop/corpus.mjs <guided-diff> crates/sloppy-diff/tests/corpus
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join, relative } from 'node:path';
import { pathToFileURL } from 'node:url';
import { LANGS, load } from './dump.mjs';

const [root, out] = process.argv.slice(2);
if (!root || !out) throw new Error('usage: corpus.mjs <guided-diff> <out dir>');
const core = (sub) => import(pathToFileURL(join(root, 'node_modules/@twinkleplop/core/dist', sub)).href);
const { tokenize } = await core('twinkleplop.production.js');
const { compile } = await core('twinkleplop.compiler.js');

// 30 D3a-R61, extension map only (the special filenames never occur under src/)
const EXT = {
	sh: 'bash', bash: 'bash', zsh: 'bash', c: 'cpp', h: 'cpp', cc: 'cpp', cpp: 'cpp', cxx: 'cpp', hh: 'cpp',
	hpp: 'cpp', hxx: 'cpp', css: 'css', scss: 'css', pcss: 'css', go: 'go', html: 'html', htm: 'html',
	js: 'javascript', mjs: 'javascript', cjs: 'javascript', json: 'json', jsonc: 'json', md: 'markdown',
	markdown: 'markdown', py: 'python', rs: 'rust', sql: 'sql', svelte: 'svelte', toml: 'toml', jsx: 'tsx',
	tsx: 'tsx', ts: 'typescript', mts: 'typescript', cts: 'typescript', yml: 'yaml', yaml: 'yaml'
};

const SNIPPETS = {
	bash: [
		'rm -rf "$DIR"/cache',
		'# comment\nfor f in *.txt; do\n  echo "${f%.txt}" \'single $x\' $(( 1 + 2 ))\ndone',
		'cat <<EOF\nhello $USER\nEOF\nif [[ -n "$1" && $# -gt 0 ]]; then exit 1; fi',
		'echo "unterminated $(date',
		'x=$(ls | grep -v foo) && export PATH="$HOME/bin:$PATH" # 🎉 done',
		'case "$1" in\n  start) run ;;\n  *) echo "usage: $0 {start}" >&2 ;;\nesac'
	],
	cpp: [
		'#include <map>\ntemplate <typename T> struct Box { T v; };\nauto r = R"x(a)b)x"; auto s = "unterminated\nint n = 1\'0 + 0x1p-3; // done\n/* open comment',
		'int main(int argc, char** argv) {\n  std::cout << "hi\\n" << argc; // 😀\n  return 0;\n}',
		'/* unterminated block',
		'#define STR(x) #x\nconst char* s = "a" "b";',
		'auto f = [&](auto&& x) -> int { return x <=> 0; };'
	],
	css: [
		'a { color: red; }',
		'/* comment */\n.btn:hover > #id::before { content: "\\201C"; margin: -1.5em 0 calc(100% - 2px); }',
		':root { --main-color: #ff0; }\n@media (min-width: 640px) { .x { color: var(--main-color) !important; } }',
		'.a { background: url("img.png"); font: 12px/1.5 "Inter", sans-serif; }',
		'.unterminated { content: "open',
		'@import url(foo.css);\n.é { color: rgb(0 0 0 / 50%); }'
	],
	go: [
		'package main\n\nimport "fmt"\n\nfunc main() {\n\tfmt.Println("hi", 1.5e3)\n}',
		'// comment\ntype Point struct { X, Y int `json:"x"` }',
		'func (p *Point) Add(q Point) Point { return Point{p.X + q.X, p.Y + q.Y} }',
		's := `raw\nstring` + "esc\\n" + \'r\'',
		'x := "unterminated\n/* open comment',
		'var ch = make(chan int, 10); go func() { ch <- 0x1F }() // 世界'
	],
	html: [
		'<script>let a = 1;</script><style>a { color: red; }</style>',
		'<!DOCTYPE html>\n<html lang="en">\n<!-- comment -->\n<body class=main>&amp; text</body>\n</html>',
		'<a href="x" disabled>link</a><br/>',
		'<div title=\'single\' data-x="1">unterminated <span',
		'<script type="module">\nconst t = `a ${b}`;\n</script>\n<!-- open comment',
		'<p>héllo 🎉 <b>bold</b></p>'
	],
	javascript: [
		'export const formatPrice = (n) => `$${n.toFixed(2)}`;',
		'/* a\nb */ x',
		'const re = /ab+c/gi; const d = a / b / c;',
		'class A extends B { #priv = 1; static get x() { return this.#priv; } }',
		'const s = "unterminated\nlet t = `open ${x',
		'// 😀 comment\nasync function* gen() { yield await fetch(\'u\'); }'
	],
	json: [
		'{"a": 1, "b": [true, null]}',
		'{\n  "name": "x\\n\\u00e9",\n  "n": -1.5e10,\n  "nested": {"k": false}\n}',
		'[1, 2, "three", {}]',
		'{"unterminated": "open',
		'// comment\n{"a": /* c */ 1}',
		'{"emoji": "🎉"}'
	],
	markdown: [
		'# Title\n\nSome *em* text\n```ts\nlet a = 1;\n```',
		'---\ntitle: x\n---\n\n## H2\n\n- item **bold** and `code`\n- [ ] task\n1. one',
		'> quote with [link](http://x.y "t") and <https://auto.link>\n\n***\n\n~~strike~~ \\* escaped &amp;',
		'```\nunterminated fence\nstill code',
		'Line with two spaces  \nhard break ![img](a.png) _under_ __strong__',
		'Héllo 🎉 world'
	],
	python: [
		'def f(a, b=1):\n    return a  # hi',
		'@decorator\nclass A(Base):\n    """doc\n    string"""\n    x: int = 0x1F',
		'print(f"value {x!r:>10} and {{braces}}", r\'raw\\n\', b"bytes")',
		's = "unterminated\nt = \'\'\'open triple',
		'lambda x: x ** 2 if x else None  # 🎉',
		'async def g():\n    await h()\n    return [i for i in range(10) if i % 2]'
	],
	rust: [
		'fn main() { let x: u32 = foo(1); }',
		'#[derive(Debug)]\nstruct A<\'a> { s: &\'a str }\nimpl<\'a> A<\'a> { fn new() -> Self { todo!() } }',
		'let s = r#"raw "str""#; let c = \'c\'; let b = b"bytes\\n";',
		'/* nested /* block */ comment */ let n = 1_000u64 + 0xFFi32 + 1.5e3;',
		'let s = "unterminated\n// 😀',
		'match x { Some(v) if v > 0 => v, _ => 0 }'
	],
	sql: [
		'SELECT a, b FROM t WHERE x = 1;',
		'-- comment\nINSERT INTO users (name, age) VALUES (\'O\'\'Brien\', 42);',
		'/* block */ CREATE TABLE t (id INTEGER PRIMARY KEY, b BIT, v VARCHAR(10) NOT NULL);',
		'SELECT COUNT(*) AS n, @var, :param FROM t GROUP BY a HAVING n > 1.5 ORDER BY 1 DESC;',
		'SELECT \'unterminated\n/* open',
		'UPDATE t SET s = "quoted ident" WHERE b = TRUE; -- 🎉'
	],
	svelte: [
		'<div class="relative my-2 {div_css}">\n    <label class="whitespace-nowrap">{label}</label>',
		'<script lang="ts">\n\tlet a = 1;\n\tlet b = 2;\n</script>\n\n<p>{a}</p>',
		'{#if open}\n  <button on:click={() => (open = false)} class:active>x</button>\n{:else}\n  <slot />\n{/if}',
		'<style>\n  .x { color: red; }\n</style>\n<!-- comment -->',
		'{#each items as item (item.id)}<li>{@html item.html}</li>{/each}',
		'<div {...rest} bind:value={v}>unterminated {expr'
	],
	toml: [
		'[package]\nname = "x"\nversion = "0.1.0" # comment',
		'[[bin]]\npath = \'src/main.rs\'\nflags = [true, false, 1_000, 0x1F, 1.5e3]',
		'date = 1979-05-27T07:32:00Z\ninline = { a = 1, "b.c" = "d" }',
		'multi = """\nline\\n"""\nliteral = \'\'\'raw\'\'\'',
		's = "unterminated\nt = """open',
		'emoji = "🎉" # done'
	],
	tsx: [
		'export const A = ({ x }: Props) => <div className="a">{x}</div>;',
		'function B<T,>(p: T) { return <>{/* c */}<span>&amp; text</span></>; }',
		'const el = <Foo bar={1} baz="s" {...rest} />;',
		'@dec class C { private x: number = 1; }',
		'const s = "unterminated\nconst t = <div',
		'// 🎉\nconst re = /x/g; const t = `a${b}`;'
	],
	typescript: [
		'export const formatPrice = (n: number) => `$${n.toFixed(2)}`;',
		'\treturn items.reduce((total, item) => total + item.price * item.qty, 0);',
		'const s = "a  b";',
		'/* a\nb */ x',
		'interface A<T> extends B { readonly x?: T; [k: string]: unknown }\ntype U = A<string> | null;',
		'@Component()\nexport class C implements I { constructor(private readonly s: S) {} }',
		'const s = "unterminated\nlet t = `open ${x',
		'enum E { A = 1 << 0 } // 😀 émoji'
	],
	yaml: [
		'key: value\nlist:\n  - a\n  - "b"\n# comment',
		'---\nanchors: &a\n  x: 1\nref: *a\nbool: true\nnull_v: null\nnum: 1.5e3',
		'block: |\n  line one\n  line two\nfolded: >-\n  text',
		'%YAML 1.2\n---\n!tag foo: \'single \'\'quoted\'\'\'\n...',
		'key: "unterminated\nother: [a, {b: c}',
		'emoji: 🎉 # done'
	]
};

/** The `src` of every cpp.test.ts it.each row, in order, without duplicates. */
function cppRows() {
	const text = readFileSync(join(root, 'src/lib/server/cpp.test.ts'), 'utf8');
	const from = text.indexOf('it.each([') + 'it.each('.length;
	const to = text.indexOf('])(', from);
	return [...new Set(new Function(`return (${text.slice(from, to + 1)});`)().map(([src]) => src))];
}

function walk(dir) {
	return readdirSync(dir, { withFileTypes: true })
		.sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0))
		.flatMap((e) => (e.isDirectory() ? walk(join(dir, e.name)) : [join(dir, e.name)]));
}

/** UTF-16 index → UTF-8 byte offset; an index inside a surrogate pair maps to the pair's start. */
function byteOffsets(input) {
	const at = new Uint32Array(input.length + 1);
	let bytes = 0;
	for (let i = 0; i < input.length; ) {
		const cp = input.codePointAt(i);
		const units = cp > 0xffff ? 2 : 1;
		for (let k = 0; k < units; k++) at[i + k] = bytes;
		bytes += cp < 0x80 ? 1 : cp < 0x800 ? 2 : cp < 0x10000 ? 3 : 4;
		i += units;
	}
	at[input.length] = bytes;
	return at;
}

function ranges({ tokens, token_types }, at) {
	const out = [];
	for (let i = 0; i < tokens.length; i += 3) {
		out.push([at[tokens[i + 1]], at[tokens[i + 2]], token_types[tokens[i]] ?? '']);
	}
	return out;
}

const files = walk(join(root, 'src'));
mkdirSync(out, { recursive: true });
for (const lang of LANGS) {
	const mod = await load(root, lang);
	const grammar = compile(mod.raw_grammar);
	const final = mod.tokenize();
	const inputs = SNIPPETS[lang].map((input, i) => [`snippet ${i}`, input]);
	if (lang === 'cpp') inputs.push(...cppRows().map((input, i) => [`cpp.test.ts row ${i}`, input]));
	for (const file of files) {
		const dot = file.lastIndexOf('.');
		if (EXT[file.slice(dot + 1).toLowerCase()] === lang) {
			inputs.push([relative(root, file), readFileSync(file, 'utf8')]);
		}
	}
	const rows = inputs.map(([name, input]) => {
		const at = byteOffsets(input);
		return JSON.stringify({
			name,
			input,
			lexed: ranges(tokenize(input, grammar), at),
			final: ranges(final(input), at)
		});
	});
	writeFileSync(join(out, `${lang}.json`), `[\n${rows.join(',\n')}\n]\n`);
}
