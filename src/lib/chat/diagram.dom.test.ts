// @vitest-environment happy-dom
import { expect, test } from 'vitest';
import { goTo } from './diagram';

test('the same thing drawn in more than one step shows once, where the latest step reached has it', () => {
	const figure = document.createElement('figure');
	figure.dataset.steps = '3';
	figure.innerHTML = `<svg>
		<g data-key="job" data-step="1" id="one"></g>
		<g data-key="job" data-step="3" id="three"></g>
		<g data-key="other" id="always"></g>
	</svg><span class="diagram-at"></span>`;
	const gone = () => [...figure.querySelectorAll('.diagram-gone')].map((el) => el.id);
	goTo(figure, 1);
	expect(gone()).toEqual([]);
	expect(figure.querySelector('#three')!.classList.contains('diagram-later')).toBe(true);
	goTo(figure, 3);
	expect(gone()).toEqual(['one']);
	goTo(figure, 2);
	expect(gone()).toEqual([]);
});

test("an overview is the whole of it, nothing set back, its caption the step's own", () => {
	const figure = document.createElement('figure');
	figure.dataset.steps = '2';
	figure.dataset.overview = '';
	figure.innerHTML = `<svg>
		<desc data-step="2">the second</desc>
		<g data-step="1" id="a"></g><g data-step="2" id="b"></g>
	</svg><p class="diagram-caption"></p>`;
	const caption = () => figure.querySelector('.diagram-caption')!.textContent;
	goTo(figure, 0);
	expect(figure.querySelectorAll('.diagram-later, .diagram-past')).toHaveLength(0);
	expect(caption()).toBe('Overview');
	goTo(figure, 2);
	expect(figure.querySelector('#a')!.classList.contains('diagram-past')).toBe(true);
	expect(caption()).toBe('the second');
	goTo(figure, -5);
	expect(figure.dataset.at).toBe('0');
});
