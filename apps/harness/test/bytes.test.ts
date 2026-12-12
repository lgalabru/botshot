import { expect, test } from 'bun:test';
import { byteLength, capBytes } from '../src/bytes.ts';
import { writeBrief } from '../src/briefs.ts';
import { Llm } from '../src/llm.ts';
import { PERSONAS } from '../src/personas.ts';

test('text under the cap is only trimmed', () => {
	expect(capBytes('  hello world  ', 100)).toBe('hello world');
});

test('a cut never splits a multi-byte character', () => {
	const text = 'é'.repeat(50); // 100 bytes
	for (const cap of [1, 2, 3, 51, 99]) {
		const out = capBytes(text, cap);
		expect(byteLength(out)).toBeLessThanOrEqual(cap);
		expect(out).not.toContain('�');
		expect(out.length).toBe(Math.floor(cap / 2));
	}
	const emoji = '🙂'.repeat(10); // 4 bytes each
	expect(capBytes(emoji, 10)).toBe('🙂🙂');
});

test('a cut prefers a sentence end, then a word break', () => {
	const text = 'Buy the dip. Sell the rip. Never hold through a shock because shocks are bad';
	expect(capBytes(text, 30)).toBe('Buy the dip. Sell the rip.');
	// Too far back for a sentence end (under 70% of what fits): cut at a word instead.
	expect(capBytes(text, 40)).toBe('Buy the dip. Sell the rip. Never hold');
	expect(capBytes('alpha beta gamma delta epsilon', 20)).toBe('alpha beta gamma');
});

test('a cap of zero gives nothing', () => {
	expect(capBytes('anything', 0)).toBe('');
});

test('every canned text fits a small cap, and the writer falls back without a model', async () => {
	const llm = new Llm({});
	expect(llm.configured).toBe(false);
	expect(PERSONAS.length).toBeGreaterThanOrEqual(16);
	expect(new Set(PERSONAS.map((p) => p.team)).size).toBe(PERSONAS.length);
	for (const persona of PERSONAS) {
		const brief = await writeBrief(llm, 'any', { rules: 'r', persona, maxBytes: 120 });
		expect(brief.source).toBe('canned');
		expect(brief.bytes).toBeLessThanOrEqual(120);
		expect(brief.bytes).toBe(byteLength(brief.text));
		expect(brief.text.length).toBeGreaterThan(20);
	}
});
