import { describe, expect, test } from 'bun:test';
import { byteBudget, utf8Length } from './bytes.ts';

describe('utf8Length', () => {
	test('counts bytes, not characters', () => {
		expect(utf8Length('abc')).toBe(3);
		expect(utf8Length('é')).toBe(2);
		expect(utf8Length('€')).toBe(3);
		expect(utf8Length('🚀')).toBe(4);
		expect('🚀'.length).toBe(2); // the JavaScript length would be wrong
		expect(utf8Length('👩‍💻')).toBe(11); // woman, zero-width joiner, laptop
	});
	test('a lone surrogate counts as the replacement character the server receives', () => {
		expect(utf8Length('\ud83d')).toBe(3);
	});
});

describe('byteBudget', () => {
	test('exactly at the cap is allowed', () => {
		const budget = byteBudget('x'.repeat(700), 700);
		expect(budget).toEqual({ used: 700, cap: 700, left: 0, over: false, near: true });
	});
	test('one byte over is over', () => {
		const budget = byteBudget('x'.repeat(701), 700);
		expect(budget.over).toBe(true);
		expect(budget.left).toBe(-1);
		expect(budget.near).toBe(false);
	});
	test('an emoji can push a prompt over that fits by characters', () => {
		const text = 'x'.repeat(697) + '🚀';
		expect(text.length).toBe(699);
		expect(byteBudget(text, 700).over).toBe(true);
	});
	test('near starts at ninety percent', () => {
		expect(byteBudget('x'.repeat(629), 700).near).toBe(false);
		expect(byteBudget('x'.repeat(630), 700).near).toBe(true);
	});
});
