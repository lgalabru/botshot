import { describe, expect, test } from 'bun:test';
import type { Entry, LiveEvent, PromptEntry } from '../api/types.ts';
import { arena } from '../testing/fixtures.ts';
import { assignSlots, groupArenas, latestDecisions, latestFigures, marginState, promptChanges, promptsFor, runDash, secondsLeft, turnProgress } from './model.ts';

describe('assignSlots', () => {
	test('keeps a seat’s colour when others come and go', () => {
		let slots = assignSlots(new Map(), ['a', 'b', 'c']);
		expect([...slots]).toEqual([['a', 0], ['b', 1], ['c', 2]]);
		slots = assignSlots(slots, ['a', 'c']);
		expect(slots.get('c')).toBe(2);
		slots = assignSlots(slots, ['a', 'c', 'd']);
		expect(slots.get('d')).toBe(1);
		expect(slots.get('c')).toBe(2);
	});
	test('never hands out a ninth colour', () => {
		const ids = Array.from({ length: 10 }, (_, i) => `s${i}`);
		const slots = assignSlots(new Map(), ids);
		expect(slots.size).toBe(8);
		expect(new Set(slots.values()).size).toBe(8);
	});
});

describe('live helpers', () => {
	test('runs get distinct dashes', () => {
		expect(runDash(1)).toBeUndefined();
		expect(runDash(2)).toEqual([7, 4]);
		expect(runDash(5)).toBeUndefined();
	});
	test('groupArenas keeps groups together', () => {
		const a = { ...arena('a'), group: 'run 1' };
		const b = { ...arena('b'), group: 'run 2' };
		const c = { ...arena('c'), group: 'run 1' };
		expect([...groupArenas([a, b, c])].map(([g, list]) => [g, list.map((x) => x.id)])).toEqual([
			['run 1', ['a', 'c']],
			['run 2', ['b']]
		]);
	});
	test('latestDecisions takes the newest per arena and ignores other kinds', () => {
		const ev = (id: number, arena_id: string | null, kind: LiveEvent['kind']): LiveEvent => ({
			id, at: '', stage: 0, segment: 'heat', step: id, kind, seat_id: null, arena_id, text: String(id), decision: null
		});
		const map = latestDecisions([ev(1, 'x', 'decision'), ev(2, 'x', 'late'), ev(3, 'x', 'knockout'), ev(4, 'y', 'rejected'), ev(5, null, 'ruling')]);
		expect(map.get('x')?.id).toBe(2);
		expect(map.get('y')?.id).toBe(4);
		expect(map.size).toBe(2);
	});
	test('marginState thresholds, with 1.0 as liquidation', () => {
		expect(marginState(0.2).level).toBe('safe');
		expect(marginState(0.6).level).toBe('tight');
		expect(marginState(0.85).level).toBe('danger');
		expect(marginState(1).level).toBe('out');
		expect(marginState(0.3, true).label).toBe('Knocked out');
		expect(marginState(null).level).toBe('none');
	});
	test('secondsLeft and turnProgress', () => {
		expect(secondsLeft(100, 600, 1500)).toBe(750);
		expect(secondsLeft(700, 600, 1500)).toBe(0);
		expect(turnProgress(15, 100, 2, 10)).toBe(0.5);
		expect(turnProgress(15, 100, null, null)).toBe(0);
	});
});

describe('prompts between heats', () => {
	const prompt = (seat_id: string, stage: number, text: string, carried = false): PromptEntry => ({
		kind: 'prompt', seat_id, stage, submitted_at: `2026-12-01T00:0${stage}:00Z`, locked: false, text, bytes: text.length, digest: '', carried, duplicate_of: null
	});
	const entries: Entry[] = [prompt('a', 0, 'buy\nhold'), prompt('b', 0, 'sell'), prompt('a', 1, 'buy\nsell')];

	test('the prompt in force carries forward', () => {
		const now = promptsFor(entries, 1);
		expect(now.get('a')?.text).toBe('buy\nsell');
		expect(now.get('b')?.text).toBe('sell');
	});
	test('changes are line by line, and unchanged seats say so', () => {
		const changes = promptChanges(entries, 1);
		const a = changes.find((c) => c.seatId === 'a')!;
		expect(a.changed).toBe(true);
		expect(a.lines.map((l) => l.op)).toEqual(['same', 'removed', 'added']);
		expect(changes.find((c) => c.seatId === 'b')!.changed).toBe(false);
		expect(promptChanges(entries, 0)).toEqual([]);
	});
});

describe('latestFigures', () => {
	test('reads the newest element of each series, and sees steps appended in place', () => {
		const a = arena('a', [1, 2]);
		a.series.equity[1] = 10_250;
		a.series.position[1] = -3;
		a.series.margin_ratio[1] = 0.4;
		expect(latestFigures([a]).get('a')).toEqual({ step: 2, mark: 100, equity: 10_250, position: -3, marginRatio: 0.4 });

		a.series.step.push(3);
		a.series.mark.push(101);
		a.series.equity.push(9_900);
		a.series.position.push(0);
		a.series.margin_ratio.push(0.9);
		expect(latestFigures([a]).get('a')).toEqual({ step: 3, mark: 101, equity: 9_900, position: 0, marginRatio: 0.9 });
	});

	test('an arena with no steps yet has no figures and no margin', () => {
		expect(latestFigures([arena('b')]).get('b')).toEqual({ step: undefined, mark: undefined, equity: undefined, position: 0, marginRatio: null });
	});
});
