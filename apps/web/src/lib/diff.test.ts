import { describe, expect, test } from 'bun:test';
import { diffLines, hasChanges } from './diff.ts';

describe('diffLines', () => {
	test('unchanged text has no changes', () => {
		const lines = diffLines('a\nb', 'a\nb');
		expect(lines).toEqual([
			{ op: 'same', text: 'a' },
			{ op: 'same', text: 'b' }
		]);
		expect(hasChanges(lines)).toBe(false);
	});
	test('a changed middle line is a removal and an addition', () => {
		expect(diffLines('a\nb\nc', 'a\nB\nc')).toEqual([
			{ op: 'same', text: 'a' },
			{ op: 'removed', text: 'b' },
			{ op: 'added', text: 'B' },
			{ op: 'same', text: 'c' }
		]);
	});
	test('from nothing, every line is added', () => {
		expect(diffLines('', 'x\ny')).toEqual([
			{ op: 'added', text: 'x' },
			{ op: 'added', text: 'y' }
		]);
	});
	test('lines appended at the end', () => {
		const lines = diffLines('a', 'a\nb');
		expect(lines.map((l) => l.op)).toEqual(['same', 'added']);
	});
});
