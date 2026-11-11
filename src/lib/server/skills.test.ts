import { describe, expect, it } from 'vitest';
import { parseSkill, SKILLS, skillsPrompt } from './skills';

const always = parseSkill(
	'---\nname: refs\ndescription: how to point at code\nalways: true\n---\n\nWrite path:line.\n'
);
const named = parseSkill(
	'---\nname: diagrams\ndescription: drawing: when it helps\n---\n# Drawing\n'
);

describe('skills', () => {
	it('reads a header, a value with a colon in it too, and what it says', () => {
		expect(always).toEqual({
			name: 'refs',
			description: 'how to point at code',
			always: true,
			body: 'Write path:line.'
		});
		expect(named.description).toBe('drawing: when it helps');
		expect(named.always).toBe(false);
		expect(() => parseSkill('# no header')).toThrow();
	});

	it('tells one always in force whole and names the others with where to read them', () => {
		const prompt = skillsPrompt('/s', [always, named]);
		expect(prompt).toContain('Write path:line.');
		expect(prompt).toContain('- diagrams, /s/diagrams.md: drawing: when it helps');
		expect(prompt).not.toContain('# Drawing');
	});

	it('tells every one whole without a folder to read them from', () => {
		const prompt = skillsPrompt(undefined, [always, named]);
		expect(prompt).toContain('# Drawing');
		expect(prompt).not.toContain('/diagrams.md');
	});

	it("has the app's own", () => {
		expect(SKILLS.map((s) => s.name).sort()).toEqual(['diagrams', 'refs']);
	});
});

describe('the diagrams skill', () => {
	it('only shows examples the app draws as written, nothing stripped from them', async () => {
		const { renderDiagram } = await import('./diagram');
		const body = SKILLS.find((s) => s.name === 'diagrams')!.body;
		const examples = [...body.matchAll(/```svg\n([\s\S]*?)```/g)].map((m) => m[1]);
		expect(examples.length).toBeGreaterThanOrEqual(4);
		for (const svg of examples) {
			const html = renderDiagram(svg)!;
			expect(html).toContain('<figure class="diagram"');
			// every element the example uses survives
			for (const tag of new Set([...svg.matchAll(/<(\w+)/g)].map((m) => m[1])))
				expect(html).toContain(`<${tag}`);
		}
	});
});
