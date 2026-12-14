import { describe, expect, test } from 'bun:test';
import { candleShapes, logTicks, scales, type CandleFrame } from './candles.ts';

const frame: CandleFrame = {
	width: 1100,
	height: 400,
	pad: { top: 0, right: 100, bottom: 0, left: 0 },
	xDomain: [0, 70],
	yDomain: [0.25, 4],
	log: true,
	xBreak: { at: 10, share: 0.5 },
	volumeShare: 0
};

describe('candle chart geometry', () => {
	test('a split x axis draws the first stretch wide', () => {
		const s = scales(frame);
		expect(s.x(0)).toBe(0);
		expect(s.x(10)).toBe(500);
		expect(s.x(70)).toBe(1000);
		expect(s.unit(5)).toBe(50);
		expect(s.unit(40)).toBeCloseTo(500 / 60);
	});

	test('on a log axis a halving and a doubling sit the same distance from 1', () => {
		const s = scales(frame);
		expect(s.y(1) - s.y(2)).toBeCloseTo(s.y(0.5) - s.y(1));
		expect(s.y(4)).toBe(0);
		expect(s.y(0.25)).toBe(400);
	});

	test('a price off the range is pinned to its edge', () => {
		const s = scales(frame);
		expect(s.y(100)).toBe(0);
		expect(s.y(0)).toBe(400);
	});

	test('candles: body, wick, direction, a drain drawn to the floor, volume', () => {
		const s = scales({ ...frame, volumeShare: 0.2 });
		const [up, down, drain] = candleShapes(
			[
				{ x: 0, o: 1, h: 2, l: 0.5, c: 1.5, v: 100 },
				{ x: 1, o: 1.5, h: 1.5, l: 1, c: 1, v: 50 },
				{ x: 2, o: 1, h: 1, l: 0, c: 0, v: 0 }
			],
			s,
			100
		);
		expect(up.up).toBe(true);
		expect(down.up).toBe(false);
		expect(up.wy1).toBeLessThan(up.by);
		expect(up.bw).toBeCloseTo(50 * 0.62);
		expect(drain.floored).toBe(true);
		expect(up.vh).toBeGreaterThan(down.vh);
		expect(drain.vh).toBe(0);
	});

	test('round log ticks', () => {
		expect(logTicks(0.3, 6)).toEqual([0.5, 1, 2, 5]);
		expect(logTicks(0, 5)).toEqual([]);
	});
});
