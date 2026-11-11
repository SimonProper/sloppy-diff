import { describe, expect, it } from 'vitest';
import { renderDiagram } from './diagram';
import { markdown } from './markdown';

describe('renderDiagram', () => {
	it('keeps shapes, text and the case of their attributes', () => {
		const html = renderDiagram(
			'<svg viewBox="0 0 100 40" width="900"><rect x="1" y="1" width="40" height="20" class="accent wash"/><text x="5" y="15">cache</text></svg>'
		)!;
		expect(html).toContain('viewBox="0 0 100 40"');
		expect(html).not.toContain('width="900"');
		expect(html).toContain('class="accent wash"');
		expect(html).toContain('>cache</text>');
	});

	it('drops scripts, handlers, styles, foreign content and outside loads', () => {
		const html = renderDiagram(
			`<svg viewBox="0 0 10 10" onload="alert(1)">
				<script>alert(1)</script>
				<style>body{display:none}</style>
				<rect class="add del mod move"/>
				<foreignObject><div>hi</div></foreignObject>
				<a href="javascript:alert(1)"><text>x</text></a>
				<image href="https://evil.test/?q=secret"/>
				<use href="https://evil.test/a.svg#x"/>
				<rect fill="url(https://evil.test/x)" stroke="#f00" style="fill:red" onclick="x()" class="fixed inset-0 accent"/>
				<animate attributeName="href" to="javascript:alert(1)"/>
			</svg>`
		)!;
		for (const bad of [
			'script',
			'alert',
			'<style',
			'style="fill',
			'display',
			'foreignObject',
			'evil',
			'onclick',
			'#f00',
			'fixed',
			'animate',
			'add',
			'move',
			'<a'
		])
			expect(html).not.toContain(bad);
		expect(html).toContain('class="accent"');
	});

	it('gives its ids a prefix of its own, and what points at them', () => {
		const html = renderDiagram(
			'<svg viewBox="0 0 10 10"><defs><marker id="arrow"><path d="M0 0L1 1"/></marker></defs><line marker-end="url(#arrow)"/><use href="#arrow"/></svg>'
		)!;
		const id = /id="(d[0-9a-f]{8}-arrow)"/.exec(html)![1];
		expect(html).toContain(`marker-end="url(#${id})"`);
		expect(html).toContain(`href="#${id}"`);
	});

	it('makes parts with a valid ref buttons, and counts the steps', () => {
		const html = renderDiagram(
			'<svg viewBox="0 0 10 10"><g data-ref="src/lib/a.ts:3-9" data-step="2"><rect/></g><g data-ref="nope" data-step="x"/></svg>'
		)!;
		expect(html).toContain(
			'data-ref="src/lib/a.ts:3-9" tabindex="0" role="button" data-name="a.ts"'
		);
		expect(html).not.toContain('nope');
		expect(html).toContain('data-steps="2"');
		expect(html).toContain('data-diagram-step="1"');
		// it starts at the first step, the later ones hidden
		expect(html).toContain('data-at="1" data-steps="2"');
		expect(html).toContain('data-step="2" class="diagram-later"');
	});

	it('starts after the change, its before hidden until asked for', () => {
		const html = renderDiagram(
			'<svg viewBox="0 0 10 10"><rect data-state="before" class="faint"/><rect data-state="after"/><rect data-state="later"/></svg>'
		)!;
		expect(html).toContain('data-state="before" class="faint diagram-off"');
		expect(html).toContain('data-diagram-state="after" aria-pressed="true"');
		expect(html).not.toContain('later');
	});

	it("gives an arrow the app's head, and caps how big it gets by its viewBox", () => {
		const html = renderDiagram(
			'<svg viewBox="0 0 480 80"><line class="arrow" x1="0" x2="8"/></svg>'
		)!;
		const id = /<marker id="(d[0-9a-f]{8}-arrow)"/.exec(html)![1];
		expect(html).toContain(`marker-end="url(#${id})"`);
		expect(html).toContain('style="--diagram-width: 480"');
	});

	it('opens on the whole of it when asked, never for a single step', () => {
		const html = renderDiagram(
			'<svg viewBox="0 0 10 10" data-overview=""><desc data-step="1">one</desc><rect data-step="1"/><rect data-step="2"/></svg>'
		)!;
		expect(html).toContain('data-at="0" data-steps="2" data-overview');
		expect(html).not.toContain('diagram-later');
		expect(html).toContain('data-diagram-goto="0" aria-label="Overview" aria-current="step"');
		expect(html).toContain('<desc data-step="1">one</desc>');
		const single = renderDiagram(
			'<svg viewBox="0 0 10 10" data-overview=""><rect data-step="1"/></svg>'
		)!;
		expect(single).toContain('data-at="1" data-steps="1" style');
		expect(single).not.toContain('Overview');
	});

	it('leaves what is not a drawing to be shown as its code', () => {
		expect(renderDiagram('<div>hi</div>')).toBeNull();
		expect(renderDiagram('<svg>' + 'x'.repeat(70_000) + '</svg>')).toBeNull();
		expect(markdown.render('```svg\n<p>not one</p>\n```')).toContain('<pre');
		expect(markdown.render('```svg\n<svg viewBox="0 0 1 1"><rect/></svg>\n```')).toContain(
			'<figure class="diagram"'
		);
	});
});
