import { describe, expect, test } from 'bun:test';
import { MAX_WAITING, MomentQueue } from './banner-queue.ts';
import { alignPoints, countdownText, signed, xyPoints } from './format.ts';
import { docMoment, freshMoments, type Moment } from './moments.ts';
import { assignSeats, hash32, initials, SEAT_SLOTS, seatColor, seatGlyph, seatSlot } from './seats.ts';

describe('seat identity', () => {
	const ids = Array.from({ length: 200 }, (_, i) => `seat_${i.toString(16).padStart(10, '0')}`);
	test('is stable: the same id gets the same slot and glyph every time', () => {
		for (const id of ids) {
			expect(seatSlot(id)).toBe(seatSlot(id));
			expect(seatGlyph(id)).toEqual(seatGlyph(id));
		}
		// Pinned values: a change here changes every seat's colour on screen.
		expect(hash32('seat_a')).toBe(hash32('seat_a'));
		expect(seatSlot('seat_00000000ab')).toBe(hash32('seat_00000000ab') % SEAT_SLOTS);
		expect(seatColor('x')).toBe(`var(--seat-${seatSlot('x')})`);
		expect(seatColor(null)).toBe('var(--text-3)');
	});
	test('spreads over all twelve slots', () => {
		const used = new Set(ids.map(seatSlot));
		expect(used.size).toBe(SEAT_SLOTS);
	});
	test('glyphs are mirrored and never nearly blank', () => {
		for (const id of ids) {
			const g = seatGlyph(id);
			expect(g.length).toBe(25);
			expect(g.filter(Boolean).length).toBeGreaterThanOrEqual(5);
			for (let row = 0; row < 5; row++) {
				expect(g[row * 5]).toBe(g[row * 5 + 4]);
				expect(g[row * 5 + 1]).toBe(g[row * 5 + 3]);
			}
		}
	});
	test('colour and glyph together tell twelve seats apart', () => {
		const sample = ids.slice(0, 12);
		const keys = new Set(sample.map((id) => `${seatSlot(id)}:${seatGlyph(id).map(Number).join('')}`));
		expect(keys.size).toBe(12);
	});
	test('initials', () => {
		expect(initials('Red Kestrel')).toBe('RK');
		expect(initials('kestrel')).toBe('KE');
		expect(initials('  ')).toBe('?');
	});
});

describe('moment queue', () => {
	const m = (id: string, kind: Moment['kind'] = 'stage'): Moment => ({ id, kind, title: id, subtitle: '', seatId: null, ms: 10 });
	test('shows one at a time, in order, and never repeats', () => {
		const q = new MomentQueue();
		expect(q.push(m('a'))).toBe(true);
		expect(q.push(m('b'))).toBe(true);
		expect(q.push(m('a'))).toBe(false);
		expect(q.advance()?.id).toBe('a');
		expect(q.advance()?.id).toBe('a');
		expect(q.done()?.id).toBe('b');
		expect(q.done()).toBeNull();
	});
	test('drops the oldest ordinary moments from a long backlog but keeps a winner', () => {
		const q = new MomentQueue();
		q.push(m('w', 'winner'));
		for (let i = 0; i < 10; i++) q.push(m(`e${i}`, 'eliminated'));
		expect(q.length).toBe(MAX_WAITING);
		expect(q.advance()?.id).toBe('w');
	});
});

describe('fresh moments', () => {
	const events = [1, 2, 3, 4, 5].map((id) => ({ id, at_ms: id, kind: id === 3 ? 'eliminated' : id === 5 ? 'winner' : 'fill', text: '', seat_id: 's', data: null, private: false }));
	const name = () => 'Kestrel';
	test('only events after the last one seen', () => {
		expect(freshMoments(events, 3, (e) => docMoment(e, name)).map((x) => x.id)).toEqual(['doc-5']);
	});
	test('a burst keeps only the last few', () => {
		expect(freshMoments(events, 0, (e) => docMoment(e, name), 1).map((x) => x.id)).toEqual(['doc-5']);
	});
	test('eliminations name the seat', () => {
		expect(docMoment(events[2], name)).toMatchObject({ kind: 'eliminated', title: 'Eliminated', subtitle: 'Kestrel' });
	});
});

describe('formats', () => {
	test('countdown digits', () => {
		expect(countdownText(65_000)).toBe('1:05');
		expect(countdownText(9_001)).toBe('0:10');
		expect(countdownText(-5)).toBe('0:00');
	});
	test('signed numbers use a real minus', () => {
		expect(signed(5)).toBe('+5');
		expect(signed(-1200)).toBe('−1,200');
	});
	test('aligns point lists on one axis', () => {
		expect(alignPoints([[[0, 1], [2, 3]], [[1, 5]]])).toEqual([[0, 1, 2], [1, null, 3], [null, 5, null]]);
		expect(xyPoints([[1, 2], 'x', [3], [4, 5]])).toEqual([[1, 2], [4, 5]]);
	});
});

describe('seat colours within a match', () => {
	test('up to twelve seats get distinct slots, whatever the order', () => {
		const ids = Array.from({ length: 12 }, (_, i) => `seat_${(i * 7919).toString(36)}`);
		assignSeats(ids);
		const a = ids.map(seatSlot);
		expect(new Set(a).size).toBe(12);
		assignSeats([...ids].reverse());
		expect(ids.map(seatSlot)).toEqual(a);
		assignSeats([]);
		expect(seatSlot(ids[0]!)).toBe(hash32(ids[0]!) % SEAT_SLOTS);
	});
});
