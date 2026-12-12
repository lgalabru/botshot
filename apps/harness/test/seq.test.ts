import { expect, test } from 'bun:test';
import { SeqTracker } from '../src/seq.ts';

test('a continuous run has no gaps', () => {
	const t = new SeqTracker();
	for (const s of [5, 6, 7, 8]) t.push(s);
	expect(t.ok).toBe(true);
	expect(t.count).toBe(4);
});

test('a skipped seq is a gap', () => {
	const t = new SeqTracker();
	for (const s of [1, 2, 4, 5]) t.push(s);
	expect(t.ok).toBe(false);
	expect(t.gaps).toEqual([{ after: 2, got: 4, at_ms: 0 }]);
});

test('a repeat or a step back is reported', () => {
	const t = new SeqTracker();
	for (const s of [1, 2, 2, 1, 3]) t.push(s);
	expect(t.repeats.length).toBe(2);
	expect(t.gaps.length).toBe(0);
});

test('messages without seq are ignored', () => {
	const t = new SeqTracker();
	t.push(1);
	t.push(undefined);
	t.push(null);
	t.push(2);
	expect(t.ok).toBe(true);
	expect(t.count).toBe(2);
});
