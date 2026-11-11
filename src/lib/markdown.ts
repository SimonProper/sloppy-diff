import MarkdownIt from 'markdown-it';
import type { StateCore, Token } from 'markdown-it';
import { parseRef, REF } from '$lib/chat/refs';

/**
 * Markdown as the app renders model output, on the server and in the page alike. Raw HTML
 * is shown as text, never rendered, and markdown-it refuses javascript: and the like in
 * links. Images are off: one would load as soon as the page opens, a way to send data out
 * of a prompt injection.
 */
export function createMarkdown(
	highlight?: (code: string, lang: string) => string,
	/** an `svg` fence as the drawing it is, null to show it as its code; none, its code */
	diagram?: (source: string) => string | null
) {
	const md = new MarkdownIt({ html: false, linkify: true, highlight }).disable('image');
	const fence = md.renderer.rules.fence!;
	md.renderer.rules.fence = (tokens, i, options, env, self) =>
		(tokens[i].info.trim() === 'svg' && diagram?.(tokens[i].content)) ||
		fence(tokens, i, options, env, self);
	// links open in a new tab instead of navigating the app away
	md.renderer.rules.link_open = (tokens, i, options, _env, self) => {
		tokens[i].attrSet('target', '_blank');
		tokens[i].attrSet('rel', 'noopener noreferrer');
		return self.renderToken(tokens, i, options);
	};
	// `src/foo.ts:12` as a chip that opens its lines in place, where the page can show them,
	// written as code or as text. Ahead of linkify, which takes `foo.md` for a domain
	md.core.ruler.before('linkify', 'refs', (state) => {
		const refs: Token[] = [];
		for (const block of state.tokens) {
			if (block.type !== 'inline' || !block.children) continue;
			let link = 0;
			// text comes cut at each `:`, put back together to find a ref in it
			const joined: Token[] = [];
			for (const token of block.children) {
				const prev = joined.at(-1);
				if (token.type === 'text' && prev?.type === 'text') prev.content += token.content;
				else joined.push(token);
			}
			block.children = joined.flatMap((token) => {
				if (token.type === 'link_open') link++;
				if (token.type === 'link_close') link--;
				if (link) return [token];
				if (token.type === 'code_inline' && parseRef(token.content)) {
					return [ref(state, token.content, refs)];
				}
				if (token.type !== 'text') return [token];
				const out: Token[] = [];
				let last = 0;
				for (const m of token.content.matchAll(REF)) {
					if (m.index > last) out.push(text(state, token.content.slice(last, m.index)));
					out.push(ref(state, m[0], refs));
					last = m.index + m[0].length;
				}
				if (!out.length) return [token];
				if (last < token.content.length) out.push(text(state, token.content.slice(last)));
				return out;
			});
		}
		const metas = refs.map((t) => t.meta as RefMeta);
		const short = shortNames(metas.map((m) => m.path));
		for (const meta of metas) meta.name = short.get(meta.path)!;
	});
	// drawn as the header of the lines it opens into, the chevron pointing the way it opens
	md.renderer.rules.ref = (tokens, i) => {
		const { content } = tokens[i];
		const meta = tokens[i].meta as RefMeta;
		const { start, end } = parseRef(content)!;
		const esc = md.utils.escapeHtml;
		const lines = start === end ? `line ${start}` : `lines ${start}–${end}`;
		return `<button type="button" class="ref" data-ref="${esc(content)}" data-name="${esc(meta.name)}" title="${esc(content)}" aria-expanded="false"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M6 4l4 4-4 4z"/></svg><span class="ref-name">${esc(meta.name)}</span><span class="ref-lines">· ${lines}</span></button>`;
	};
	return md;
}

/** a ref's path, and that path as short as the answer's other refs let it be */
type RefMeta = { path: string; name: string };

function ref(state: StateCore, content: string, refs: Token[]) {
	const token = new state.Token('ref', '', 0);
	token.content = content;
	token.meta = { path: parseRef(content)!.path, name: '' } satisfies RefMeta;
	refs.push(token);
	return token;
}

/**
 * Each path by as few of its last segments as tell it apart from the others: its file's name,
 * unless another path has a file of that name.
 */
export function shortNames(paths: string[]): Map<string, string> {
	const unique = [...new Set(paths)];
	const split = unique.map((p) => p.split('/'));
	return new Map(
		unique.map((path, i) => {
			let n = 1;
			const tail = (parts: string[]) => parts.slice(-n).join('/');
			while (n < split[i].length && split.some((o, j) => j !== i && tail(o) === tail(split[i])))
				n++;
			return [path, tail(split[i])];
		})
	);
}

function text(state: StateCore, content: string) {
	const token = new state.Token('text', '', 0);
	token.content = content;
	return token;
}

/** The first line of what was typed in a field, as a title: without markdown's escapes. */
export const firstLine = (markdown: string) =>
	markdown
		.split('\n')[0]
		.replace(/\\$/, '')
		.replace(/\\([!-/:-@[-`{-~])/g, '$1');
