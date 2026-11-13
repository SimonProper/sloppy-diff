// owner: D2-WP1 — 20 §8: generates crates/sloppy-app/assets/themes/themes.json (expected SHA-256 in 20 §8)
// usage: node --experimental-strip-types tools/gen-themes-json.mjs <guided-diff> > crates/sloppy-app/assets/themes/themes.json
const root = process.argv[2];
const fs = await import('fs');
const { THEMES } = await import(`${root}/src/lib/themes/themes.ts`);
const gh = await import(`${root}/node_modules/@twinkleplop/theme-github/dist/tokens.js`);
const src = fs.readFileSync(`${root}/src/lib/themes/themes.ts`, 'utf8');
const block = (start, end) => src.slice(src.indexOf(start) + start.length, src.indexOf(end, src.indexOf(start)));
const tokens = [...block('const TOKENS = {', '} as const;').matchAll(/(\w+): '(\w+)'/g)].map((m) => [m[1], m[2]]);
const ui = [...block('const UI = [', '] as const;').matchAll(/'(\w+)'/g)].map((m) => m[1]);
const lower = (o) => Object.fromEntries(Object.entries(o).map(([k, v]) => [k, v.toLowerCase()]));
console.log(JSON.stringify({
  ui, tokens,
  github: { light: gh.light, dark: gh.dark, styles: gh.light_styles },
  themes: THEMES.map((t) => ({ id: t.id, label: t.label, dark: t.dark, about: t.about, credit: t.credit ?? null,
    roles: lower(t.roles), shape: Object.entries(t.shape ?? {}) }))
}, null, '\t'));
