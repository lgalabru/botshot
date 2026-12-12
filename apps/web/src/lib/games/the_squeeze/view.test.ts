import { describe, expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import type { DocEvent, EntrySpec, Json, ModuleEntry } from '../../api/types.ts';
import type { SpectatorMine } from './types.ts';
import {
	HOUSE_LADDERS,
	HOUSE_LADDER_OF,
	autoDropWords,
	betProblem,
	capRing,
	checkLines,
	cutRows,
	cutsFor,
	cutsPlan,
	dropPreview,
	gauge,
	intoTheRed,
	kib,
	matchLengthMs,
	mergeTape,
	tradePoints,
	poolRows,
	race,
	readMine,
	readPublic,
	readSettings,
	refusalWords,
	ringBands,
	ringClock,
	scheduleWords,
	scoreLines,
	slotRows,
	sqMoment,
	sqMoments,
	stackFlags
} from './view.ts';

// A trimmed copy of a real document: ring 3 of an eight-seat match, two cut at its end.
const seat = (seat_id: string, score: number, zone: string, over: Record<string, Json> = {}): Json => ({
	seat_id,
	name: seat_id.toUpperCase(),
	entry: 'House: Full stack',
	zone,
	rank: 0,
	rung: 3,
	rung_bytes: 29489,
	digest: 'abcdef012345',
	dropped: null,
	mult: 1,
	score,
	ring_score: 10,
	margin: null,
	equity: 10_000,
	position: 0,
	target: 0,
	urgency: 0,
	edge_60: 0,
	faults: { late: 0, invalid: 0, failed: 0 },
	dark: false,
	cut_ring: null,
	...over
});

const doc = (over: Record<string, Json> = {}): Json => ({
	clock: { phase: 'ring', label: 'Ring 3', ends_in_ms: 30_000, stage_ends_in_ms: null },
	board: [
		{ seat_id: 'a', rank: 1, value: 900, label: '+900', delta: 4, status: 'in' },
		{ seat_id: 'b', rank: 2, value: 300, label: '+300', delta: -2, status: 'in' },
		{ seat_id: 'c', rank: 3, value: -100, label: '−100', delta: 0, status: 'in' },
		{ seat_id: 'd', rank: 4, value: -500, label: '−500', delta: 0, status: 'in' },
		{ seat_id: 'e', rank: 5, value: -2400, label: '−2,400', delta: null, status: 'out' }
	],
	ring: 3,
	rings: 7,
	step: 50,
	steps_per_ring: 100,
	caps: [131072, 65536, 32768, 16384, 8192, 4096, 2048],
	cap: { bytes: 32768, next_bytes: 16384 },
	cut: { count: 1, survivors: 3, line: -300, band: 200 },
	drop: { open: true, closes_in_ms: 2000, mult: 1.5 },
	market: { mark: 101.2, fair: 100.4, bid: 101.1, ask: 101.3, volume: 900, last_event: null },
	seats: [
		seat('a', 900, 'safe', { rank: 1, rung: 4, rung_bytes: 14718, dropped: { at_ms: 9000, by: 'seat' }, mult: 1.5, margin: 1200 }),
		seat('b', 300, 'safe', { rank: 2, margin: 600 }),
		seat('c', -100, 'line', { rank: 3, margin: 200 }),
		seat('d', -500, 'danger', { rank: 4, margin: -200 }),
		seat('e', -2400, 'out', { rank: 5, cut_ring: 2 })
	],
	tape: [
		{ at_ms: 2000, seat_id: 'b', side: 'sell', price: 101.2, size: 4 },
		{ at_ms: 1000, seat_id: 'a', side: 'buy', price: 101.0, size: 10 }
	],
	swap: null,
	last_cut: { ring: 2, seat_ids: ['e'], line: -2000, scores: { a: 400, b: 100, c: -900, d: -1200, e: -2400 } },
	crowd: { ring: 3, open: true, closes_in_ms: 2000, pool: 100, carried: 0, stakes: { d: 75, c: 25 }, bettors: 3 },
	...over
});

const settings = readSettings({ ring_s: 60, step_ms: 600, cut_s: 4, swap_s: 4 });
const names: Record<string, string> = { a: 'Alpha', b: 'Bravo', c: 'Charlie', d: 'Delta', e: 'Echo' };
const ev = (id: number, kind: string, data: Json, at_ms = id * 100, seat_id: string | null = null): DocEvent => ({ id, at_ms, kind, text: kind, seat_id, data, private: false });

describe('reading', () => {
	test('the public document reads with defaults for what is missing', () => {
		const pub = readPublic(doc());
		expect(pub.seats).toHaveLength(5);
		expect(pub.seats[0].dropped).toEqual({ at_ms: 9000, by: 'seat' });
		expect(pub.last_cut?.seat_ids).toEqual(['e']);
		const empty = readPublic({});
		expect(empty.caps).toHaveLength(7);
		expect(empty.clock.phase).toBe('warmup');
	});

	test('mine is a seat with a ladder or a spectator', () => {
		const s = readMine({ ladder: [{ ring: 4, slot: 'r4', bytes: 0, digest: '', resolved: 'r5' }], auto_drop: { rule: 'always', margin: 0, after: 0.1 } });
		expect(s?.kind).toBe('seat');
		const c = readMine({ spectator_id: 'c1', name: 'Ana', balance: 900, won: 0, bets: [{ bet_id: 1, ring: 3, seat_id: 'd', stake: 50 }] });
		expect(c?.kind).toBe('spectator');
		expect(readMine(null)).toBeNull();
	});
});

describe('words', () => {
	test('sizes read as the game writes them', () => {
		expect(kib(131072)).toBe('128 KiB');
		expect(kib(7331)).toBe('7.2 KiB');
		expect(kib(2048)).toBe('2 KiB');
		expect(kib(1815)).toBe('1.8 KiB');
	});

	test('refusals come back in plain words', () => {
		expect(refusalWords('conflict: betting_closed: Bets are closed')).toContain('Bets for this ring have closed');
		expect(refusalWords('insufficient: you have 12')).toBe('You do not have that many crowd chips. you have 12.');
		expect(refusalWords('something odd')).toBe('something odd');
	});

	test('auto-drop rules and the hidden schedule', () => {
		expect(autoDropWords('never', 0, 0)).toContain('only when you press Drop now');
		expect(autoDropWords('when_safe', 400, 0.15)).toBe('Drops a rung once 15 % of the ring has run when 400 or more above the cut line, or when nobody is cut.');
		expect(scheduleWords({ kind: 'drift', detail: { drift: -0.0004 } })).toBe('Drift: −4 bp a step');
		expect(scheduleWords({ kind: 'whisper', detail: { sign: -1, fraction: 0.025 } })).toBe('Whisper selling · +2.5 %');
	});
});

describe('the cut arithmetic', () => {
	test('floor((s − 1) / (8 − r)), ring 7 all but one', () => {
		expect(cutsFor(1, 8)).toBe(1);
		expect(cutsFor(7, 4)).toBe(3);
		expect(cutsFor(3, 1)).toBe(0);
		expect(cutsPlan(8)).toEqual([1, 1, 1, 1, 1, 1, 1]);
		expect(cutsPlan(16).reduce((a, b) => a + b, 0)).toBe(15);
	});

	test('a match runs the warm-up, seven rings, seven cuts and six swaps', () => {
		expect(matchLengthMs(settings)).toBe(20 * 600 + 7 * (60_000 + 4000) + 6 * 4000);
	});
});

describe('the ring clock', () => {
	test('in a ring it counts this ring', () => {
		const c = ringClock(readPublic(doc()), settings);
		expect(c.title).toBe('Ring 3');
		expect(c.cuts).toBe(1);
		expect(c.cutsWord).toBe('goes');
		expect(c.cap).toBe(32768);
		expect(c.nextCap).toBe(16384);
		expect(c.progress).toBe(0.5);
	});

	test('during the cut it says what was cut, during the swap what comes next', () => {
		const cut = readPublic(doc({ clock: { phase: 'cut', label: '', ends_in_ms: 1000, stage_ends_in_ms: null }, cut: { count: 0, survivors: 3, line: null, band: 200 }, last_cut: { ring: 3, seat_ids: ['d'], line: -300, scores: { a: 900, d: -500 } } }));
		expect(ringClock(cut, settings).cuts).toBe(1);
		expect(ringClock(cut, settings).cutsWord).toBe('cut');
		const swap = readPublic(doc({ clock: { phase: 'swap', label: '', ends_in_ms: 1000, stage_ends_in_ms: null } }));
		expect(capRing(swap)).toBe(4);
		const c = ringClock(swap, settings);
		expect(c.cap).toBe(16384);
		expect(c.nextCap).toBe(8192);
		expect(c.cuts).toBe(cutsFor(4, 4));
	});
});

describe('the gauge and the race', () => {
	test('each live seat sits on its rung; a seat that dropped sits a notch lower', () => {
		const g = gauge(readPublic(doc()));
		expect(g.map((r) => r.state)).toEqual(['past', 'past', 'now', 'next', 'later', 'later', 'later']);
		expect(g[2].seats.map((s) => s.seat_id)).toEqual(['b', 'c', 'd']);
		expect(g[3].seats.map((s) => s.seat_id)).toEqual(['a']);
		expect(g[6].radius).toBeCloseTo(Math.sqrt(2048 / 131072));
	});

	test('the race orders by score and draws the line above the seats it cuts', () => {
		const r = race(readPublic(doc()));
		expect(r.live.map((x) => x.seat.seat_id)).toEqual(['a', 'b', 'c', 'd']);
		expect(r.out.map((x) => x.seat.seat_id)).toEqual(['e']);
		expect(r.cutAfter).toBe(3);
		expect(r.live[2].lastSafe).toBe(true);
		expect(r.lineAt).not.toBeNull();
		for (const row of r.live) expect(row.bar.from).toBeLessThanOrEqual(row.bar.to);
	});

	test('once over every seat is on the board and no line is drawn', () => {
		const r = race(readPublic(doc({ clock: { phase: 'over', label: '', ends_in_ms: null, stage_ends_in_ms: null } })));
		expect(r.live).toHaveLength(5);
		expect(r.out).toHaveLength(0);
		expect(r.cutAfter).toBeNull();
	});

	test('a seat that falls into danger late in a ring is flagged once', () => {
		const late = readPublic(doc({ step: 90 }));
		expect(intoTheRed(new Map([['d', 'line']]), late).map((s) => s.seat_id)).toEqual(['d']);
		expect(intoTheRed(new Map([['d', 'danger']]), late)).toEqual([]);
		expect(intoTheRed(new Map([['d', 'line']]), readPublic(doc()))).toEqual([]);
	});
});

describe('series', () => {
	const series = {
		scores: [
			[1000, 1, 0, 0],
			[2000, 1, 50, -20],
			[3000, 2, 80, null],
			[4000, 2, 120, null]
		] as Json[]
	};

	test('ring bands come from the scores series, the ring in play runs to now', () => {
		expect(ringBands(series, 5000, true)).toEqual([
			{ ring: 1, from: 1000, to: 2000, open: false },
			{ ring: 2, from: 3000, to: 5000, open: true }
		]);
	});

	test('a cut seat’s line stops at its last score', () => {
		const lines = scoreLines(series, ['a', 'b']);
		expect(lines[0].points).toHaveLength(4);
		expect(lines[1].points).toHaveLength(2);
		expect(lines[1].cut).toBe(true);
		expect(lines[0].cut).toBe(false);
	});

	test('the tape merges without repeats, oldest first', () => {
		const pub = readPublic(doc());
		const once = mergeTape([], pub.tape);
		expect(once.map((t) => t.at_ms)).toEqual([1000, 2000]);
		expect(mergeTape(once, pub.tape)).toBe(once);
	});

	test('the trades series gives every trade, and is empty for a match without it', () => {
		const rows = tradePoints({ trades: [[1000, 'a', 'buy', 100.5, 3], [1500, 'b', 'sell', 100.25, 2], 'junk'] as Json[] });
		expect(rows).toEqual([
			{ at_ms: 1000, seat_id: 'a', side: 'buy', price: 100.5, size: 3 },
			{ at_ms: 1500, seat_id: 'b', side: 'sell', price: 100.25, size: 2 }
		]);
		expect(tradePoints({})).toEqual([]);
	});

	test('flags close together stack', () => {
		const f = stackFlags(
			[0, 5, 8, 40].map((x) => ({ x, t: x, kind: 'echo', text: '' }) as never),
			10
		);
		expect(f.map((x) => x.level)).toEqual([0, 1, 2, 0]);
	});
});

describe('the crowd', () => {
	const me: SpectatorMine = { kind: 'spectator', spectator_id: 'c1', name: 'Ana', balance: 50, won: 0, bets: [] };

	test('the most backed seat first, with what a chip pays', () => {
		const rows = poolRows(readPublic(doc()).crowd, readPublic(doc()).seats);
		expect(rows[0].seat.seat_id).toBe('d');
		expect(rows[0].odds).toBeCloseTo(100 / 75);
		expect(rows.find((r) => r.seat.seat_id === 'a')?.odds).toBeNull();
		expect(rows.some((r) => r.seat.seat_id === 'e')).toBe(false);
	});

	test('a bet that cannot go in says why', () => {
		const pub = readPublic(doc());
		expect(betProblem(me, pub, 'd', 10)).toBeNull();
		expect(betProblem(me, pub, null, 10)).toBe('Pick the seat you think is cut next.');
		expect(betProblem(me, pub, 'e', 10)).toBe('E is already out.');
		expect(betProblem(me, pub, 'd', 80)).toBe('You have 50 crowd chips.');
		expect(betProblem(me, readPublic(doc({ crowd: { open: false } })), 'd', 10)).toContain('closed');
	});
});

describe('the player’s drop', () => {
	const mine = readMine({
		ladder: [3, 4, 5].map((ring) => ({ ring, slot: `r${ring}`, bytes: ring === 4 ? 0 : 1000 * ring, digest: 'x', resolved: ring === 4 ? 'r5' : `r${ring}` })),
		auto_drop: { rule: 'never', margin: 0, after: 0 }
	});

	test('says where the drop lands and what it means', () => {
		const pub = readPublic(doc());
		const p = dropPreview(pub, pub.seats[1], mine?.kind === 'seat' ? mine : null);
		expect(p.why).toBeNull();
		expect(p.toRung).toBe(5);
		expect(p.toBytes).toBe(5000);
		expect(p.stepsLeft).toBe(49);
		expect(p.margin).toBe(600);
	});

	test('refuses with a reason', () => {
		const pub = readPublic(doc());
		const seatMine = mine?.kind === 'seat' ? mine : null;
		expect(dropPreview(pub, pub.seats[0], seatMine).why).toBe('You have already dropped this ring.');
		expect(dropPreview(pub, pub.seats[4], seatMine).why).toBe('You are out.');
		expect(dropPreview(readPublic(doc({ drop: { open: false } })), pub.seats[1], seatMine).why).toContain('closed');
		expect(dropPreview(readPublic(doc({ ring: 7 })), pub.seats[1], seatMine).why).toContain('last ring');
	});
});

describe('the house ladders', () => {
	test("the lobby's sizes are the manifest's", () => {
		// Entries are not public before the end, so the lobby keeps its own copy of the house
		// ladders' sizes. This fails when the ladders are retrained and the copy is not.
		const path = join(import.meta.dir, '../../../../../../crates/botshot-games/src/the_squeeze/house/manifest.json');
		const manifest = JSON.parse(readFileSync(path, 'utf8')) as { ladders: Record<string, { rungs: { bytes: number }[] }> };
		const sizes = Object.fromEntries(Object.entries(manifest.ladders).map(([name, ladder]) => [name, ladder.rungs.map((r) => r.bytes)]));
		expect(HOUSE_LADDERS).toEqual(sizes);
		for (const ladder of Object.values(HOUSE_LADDER_OF)) expect(sizes[ladder]).toBeDefined();
	});
});

describe('moments', () => {
	const ctx = { seatName: (id: string | null) => names[id ?? ''] ?? '?', bytesOf: (id: string, rung: number) => (rung === 3 ? 29489 : null), caps: readPublic(doc()).caps };

	test('a drop names the sizes, falling back to the cap when a size is unknown', () => {
		const m = sqMoment(ev(1, 'dropped', { seat_id: 'b', from_rung: 3, to_rung: 4, margin: 600, by: 'rule' }), ctx);
		expect(m?.title).toBe('Drop · 29 KiB → ≤ 16 KiB');
		expect(m?.subtitle).toBe('Bravo · ×1.3 from here · 600 above the line · by its rule');
		const told = sqMoment(ev(1, 'dropped', { seat_id: 'b', from_rung: 3, to_rung: 4, margin: 600 }), { ...ctx, mult: 1.5 });
		expect(told?.subtitle).toBe('Bravo · ×1.5 from here · 600 above the line');
	});

	test('a drop that carries its sizes uses them', () => {
		const m = sqMoment(ev(1, 'dropped', { seat_id: 'b', from_rung: 3, to_rung: 4, from_bytes: 29489, bytes: 14718 }), ctx);
		expect(m?.title).toBe('Drop · 29 KiB → 14 KiB');
	});

	test('the winner is told with the size of the model that won', () => {
		const m = sqMoment(ev(9, 'stage_ended', { winner: 'a', rung_bytes: 1815, score: 20791 }), ctx);
		expect(m?.subtitle).toBe('Alpha wins on a 1.8 KiB model · +20,791');
		expect(sqMoment(ev(2, 'ring_started', { ring: 2 }), ctx)).toBeNull();
	});

	test('a burst of drops keeps two banners', () => {
		const drops = [1, 2, 3, 4].map((i) => ev(i, 'dropped', { seat_id: 'b', from_rung: 3, to_rung: 4 }, 1000 + i));
		expect(sqMoments(drops, 0, ctx, 5)).toHaveLength(2);
		expect(sqMoments(drops, 4, ctx, 5)).toHaveLength(0);
	});

	test('the cut curtain lists ring-end scores best first', () => {
		const rows = cutRows(readPublic(doc()).last_cut!, (id) => names[id]);
		expect(rows[0].name).toBe('Alpha');
		expect(rows.filter((r) => r.cut).map((r) => r.seat_id)).toEqual(['e']);
	});
});

describe('the entry', () => {
	const spec: EntrySpec = {
		text: null,
		options: [],
		rewrite_between_stages: false,
		public: false,
		files: [1, 2, 3, 4, 5, 6, 7].map((r) => ({ slot: `r${r}`, label: `Ring ${r}`, help: '', max_bytes: 131072 >> (r - 1), required: r === 7, accept: '.onnx' }))
	};
	const file = (slot: string, bytes: number) => ({ slot, filename: `${slot}.onnx`, bytes, digest: 'd'.repeat(64) });
	const entry = (detail: string): ModuleEntry => ({
		kind: 'module',
		seat_id: 's1',
		stage: 0,
		submitted_at: '2026-01-01T00:00:00Z',
		locked: false,
		digest: 'x',
		summary: '',
		text: null,
		options: {},
		files: [file('r1', 100_000), file('r3', 20_000), file('r5', 7000), file('r7', 1800)],
		house_id: null,
		check: { status: 'failed', detail }
	});

	test('each slot reads its line of the check, and an empty or failing one falls back to the next smaller that loads', () => {
		const rows = slotRows(spec, entry('r1: 100000 bytes · 12 µs\nr3: not_a_model: no graph\nr5: 7000 bytes\nr7: 1800 bytes'));
		expect(rows.map((r) => r.state)).toEqual(['ok', 'empty', 'failed', 'empty', 'ok', 'empty', 'ok']);
		expect(rows[2].message).toBe('not_a_model: no graph');
		expect(rows[1].fallback).toBe(5);
		expect(rows[2].fallback).toBe(5);
		expect(rows[5].fallback).toBe(7);
	});

	test('with nothing posted r7 is missing and nothing falls back', () => {
		const rows = slotRows(spec, null);
		expect(rows[6].state).toBe('missing');
		expect(rows[0].fallback).toBeNull();
	});

	test('check lines split by slot', () => {
		expect([...checkLines('r1: ok\nsummary\nr2: slow: 80 ms').keys()]).toEqual(['r1', 'r2']);
	});
});
