import { mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';

/**
 * What the app teaches the agents it runs, each a markdown file in src/lib/skills with a
 * name, a line on when it's for, and whether it's always in force. One that's always in
 * force goes in the system prompt whole, it shapes every answer; the others are only named
 * there, with where to read them, so they cost nothing until they're wanted and can be as
 * long as they need to be.
 */
export interface Skill {
	name: string;
	description: string;
	always: boolean;
	body: string;
}

const files = import.meta.glob<string>('/src/lib/skills/*.md', {
	query: '?raw',
	import: 'default',
	eager: true
});

/** A skill's file: its `---` header of `key: value` lines, then what it says. */
export function parseSkill(text: string): Skill {
	const match = /^---\n([\s\S]*?)\n---\n/.exec(text);
	if (!match) throw new Error('A skill starts with a --- header');
	const head = Object.fromEntries(
		match[1].split('\n').flatMap((line) => {
			const at = line.indexOf(':');
			return at < 0 ? [] : [[line.slice(0, at).trim(), line.slice(at + 1).trim()]];
		})
	);
	if (!head.name || !head.description) throw new Error('A skill has a name and a description');
	return {
		name: head.name,
		description: head.description,
		always: head.always === 'true',
		body: text.slice(match[0].length).trim()
	};
}

export const SKILLS: Skill[] = Object.values(files).map(parseSkill);

/** where a skill read when it's wanted is written, in `dir` */
const pathOf = (dir: string, skill: Skill) => join(dir, `${skill.name}.md`);

/**
 * The skills as the system prompt tells them: the ones always in force whole, the others
 * by name and when they're for, read from `dir` when they're wanted. Without `dir`, for an
 * agent that can't be relied on to read one, every one of them whole.
 */
export function skillsPrompt(dir?: string, skills = SKILLS): string {
	const whole = skills.filter((s) => s.always || !dir);
	const named = dir ? skills.filter((s) => !s.always) : [];
	const parts = whole.map((s) => s.body);
	if (named.length) {
		parts.push(
			`Skills, each a file to read in full before you do what it's for:\n${named
				.map((s) => `- ${s.name}, ${pathOf(dir!, s)}: ${s.description}`)
				.join('\n')}`
		);
	}
	return parts.join('\n\n');
}

/** The skills read when they're wanted, written to `dir` for the agent to read them there. */
export async function writeSkills(dir: string, skills = SKILLS) {
	await mkdir(dir, { recursive: true });
	await Promise.all(
		skills.filter((s) => !s.always).map((s) => writeFile(pathOf(dir, s), s.body + '\n'))
	);
}
