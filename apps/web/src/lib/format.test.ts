import { describe, expect, test } from 'bun:test';
import { ago, bytes, clock, ordinal, pct, position, price, shortHash, spread, usd, usdDelta } from './format.ts';

describe('pct', () => {
	test('signs returns and rounds to two places', () => {
		expect(pct(0.0123)).toBe('+1.23%');
		expect(pct(-0.004)).toBe('−0.40%');
		expect(pct(0)).toBe('0.00%');
	});
	test('a value that rounds to zero is not signed', () => {
		expect(pct(-0.00001)).toBe('0.00%');
	});
	test('missing values read as a dash', () => {
		expect(pct(null)).toBe('—');
		expect(pct(Number.NaN)).toBe('—');
	});
});

describe('money and numbers', () => {
	test('usd', () => {
		expect(usd(10234.5)).toBe('$10,234.50');
		expect(usd(-3)).toBe('−$3.00');
		expect(usdDelta(12)).toBe('+$12.00');
		expect(usdDelta(-12)).toBe('−$12.00');
	});
	test('spread is unsigned points', () => {
		expect(spread(0.004)).toBe('0.40 pts');
		expect(spread(-0.004)).toBe('0.40 pts');
	});
	test('price digits follow magnitude', () => {
		expect(price(142.1234)).toBe('142.12');
		expect(price(5.12345)).toBe('5.123');
		expect(price(0.5)).toBe('0.5000');
	});
	test('bytes stay exact under 10 KB', () => {
		expect(bytes(700)).toBe('700 B');
		expect(bytes(9_999)).toBe('9,999 B');
		expect(bytes(20_480)).toBe('20.0 KB');
		expect(bytes(16 * 1024 * 1024)).toBe('16.0 MB');
	});
	test('position', () => {
		expect(position(0.6)).toBe('long 0.600');
		expect(position(-2)).toBe('short 2.000');
		expect(position(0)).toBe('flat');
	});
});

describe('time and labels', () => {
	test('clock', () => {
		expect(clock(0)).toBe('0:00');
		expect(clock(75.9)).toBe('1:15');
		expect(clock(3725)).toBe('1:02:05');
		expect(clock(-4)).toBe('0:00');
	});
	test('ago', () => {
		const now = Date.parse('2026-12-11T12:00:00Z');
		expect(ago('2026-12-11T11:59:50Z', now)).toBe('just now');
		expect(ago('2026-12-11T11:56:00Z', now)).toBe('4 min ago');
		expect(ago('2026-12-11T09:00:00Z', now)).toBe('3 h ago');
		expect(ago('2026-12-01T09:00:00Z', now)).toBe('2026-12-01');
	});
	test('ordinal', () => {
		expect([1, 2, 3, 4, 11, 12, 13, 21, 22, 101].map(ordinal)).toEqual([
			'1st', '2nd', '3rd', '4th', '11th', '12th', '13th', '21st', '22nd', '101st'
		]);
		expect(ordinal(null)).toBe('—');
	});
	test('shortHash', () => {
		expect(shortHash('abcdef0123456789abcdef')).toBe('abcdef012345…');
		expect(shortHash('abc')).toBe('abc');
		expect(shortHash(null)).toBe('—');
	});
});
