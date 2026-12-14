import { describe, expect, test } from 'bun:test';
import type { DocEvent, Json } from '../../api/types.ts';
import type { SeatMine, SpectatorMine } from './types.ts';
import {
	addFeeds,
	backProblem,
	credits,
	kib,
	myUploads,
	payIfWins,
	pitPreview,
	pitSpans,
	poolRows,
	positionTrades,
	profitLines,
	markPoints,
	readAdmin,
	readMine,
	readPublic,
	readSettings,
	refusalWords,
	returnProblem,
	serviceRows,
	shapeWords,
	siClock,
	siMoment,
	siMoments,
	tastingRanks,
	tastingTimes,
	trainingRows,
	uploadGate,
	uploadMarks,
	ordinal,
	weightsShort,
	poolShown,
	winnerOf,
	usedFeeds,
	valLines,
	valText,
	weights
} from './view.ts';

// Small documents in the game's shape (docs/games/secret-ingredient.md), trimmed to what each
// test reads.
const seat = (seat_id: string, over: Record<string, Json> = {}): Json => ({
	seat_id,
	name: seat_id.toUpperCase(),
	entry: 'team',
	status: 'cooking',
	rank: 1,
	uploads: 0,
	failed: 0,
	last_upload_ms: null,
	best_val: null,
	current: null,
	locked: null,
	running: null,
	profit: 0,
	equity: 10000,
	position: 0,
	pit: null,
	stops_left: 1,
	faults: { late: 0, invalid: 0, failed: 0 },
	...over
});

const training = (over: Record<string, Json> = {}): Json => ({
	clock: { phase: 'training', label: 'Training', ends_in_ms: 120000, stage_ends_in_ms: 400000 },
	board: [
		{ seat_id: 'b', rank: 1, value: 12, label: '+12.0', status: 'in' },
		{ seat_id: 'a', rank: 2, value: 4, label: '+4.0', status: 'in' },
		{ seat_id: 'c', rank: 3, value: 0, label: 'no model', status: 'in' }
	],
	card: { feeds: [{ id: 'A', name: 'Weather' }], structures: 3, twist: true, commit: 'abc', files: [] },
	tasting: { k: 3, of: 9, next_in_ms: 7000, slice_steps: 200 },
	seats: [
		seat('a', { current: { upload_id: 2, bytes: 3000, digest: 'aa', shape: { params: 26, ops: {}, depth: 1, stateful: false }, val: 4 }, last_upload_ms: 50000 }),
		seat('b', { current: { upload_id: 3, bytes: 9000, digest: 'bb', shape: null, val: 12 }, house_id: 'old_recipe' }),
		seat('c')
	],
	uploads: [{ upload_id: 4, seat_id: 'a', at_ms: 59000, bytes: 10, digest: '', by: 'seat', status: 'pending' }],
	market: null,
	pit: { open: false, opens_in_ms: null, closes_in_ms: null, tapes: [] },
	crowd: { open: true, pool: 1000, stakes: { a: 300, b: 700 }, backers: 4 },
	opened: null,
	...over
});

const settings = readSettings({ reveal_s: 20, training_s: 180, tasting_s: 20, lock_s: 10, service_s: 180, step_ms: 250, pit_s: 45, idle_fee: 160, max_uploads: 15, pit_stops: 1 });

const ev = (id: number, at_ms: number, kind: string, data: Json, text = ''): DocEvent => ({ id, at_ms, kind, text, seat_id: null, data, private: false });

describe('reading', () => {
	test('readPublic fills safe defaults and keeps what is there', () => {
		const p = readPublic(training());
		expect(p.clock.phase).toBe('training');
		expect(p.seats.map((s) => s.seat_id)).toEqual(['a', 'b', 'c']);
		expect(p.seats[0].current?.shape?.params).toBe(26);
		expect(p.uploads[0].status).toBe('pending');
		expect(p.crowd.stakes).toEqual({ a: 300, b: 700 });
		expect(readPublic(null).clock.phase).toBe('reveal');
	});

	test('readMine tells a seat from a spectator, and anyone else gets null', () => {
		const s = readMine({ next_upload_in_ms: 4000, uploads_left: 3, uploads: [{ upload_id: 1, seat_id: 'a', status: 'failed', code: 'slow', filename: 'm.onnx', detail: 'call took 30 ms', slices: [] }], orders: [], last: null });
		expect(s?.kind).toBe('seat');
		expect((s as SeatMine).uploads[0].detail).toBe('call took 30 ms');
		const f = readMine({ spectator_id: 'f1', name: 'Fan', balance: 900, won: 0, backing: [{ backing_id: 1, seat_id: 'a', stake: 100 }] });
		expect(f?.kind).toBe('spectator');
		expect(readMine(null)).toBeNull();
	});

	test('readAdmin is null without an organizer part', () => {
		expect(readAdmin({})).toBeNull();
		expect(readAdmin({ ledger: { ok: true }, scorer: { busy: 1, mean_ms: 40 } })?.scorer.busy).toBe(1);
	});

	test('readSettings turns seconds into ms and counts service steps', () => {
		expect(settings.training_ms).toBe(180000);
		expect(settings.service_steps).toBe(720);
		expect(settings.pit_ms).toBe(45000);
	});
});

describe('words and numbers', () => {
	test('vals and credits use a real minus', () => {
		expect(valText(12)).toBe('+12.0');
		expect(valText(-3.44)).toBe('−3.4');
		expect(valText(-0.01)).toBe('+0.0');
		expect(valText(null)).toBe('—');
		expect(credits(-1074.4)).toBe('−1,074');
	});

	test('sizes and shapes', () => {
		expect(kib(416)).toBe('416 B');
		expect(kib(9420)).toBe('9.2 KiB');
		expect(kib(131072)).toBe('128 KiB');
		expect(weights(10240)).toBe('10.2k');
		expect(shapeWords({ params: 312, ops: {}, depth: 1, stateful: true })).toBe('1 layer · 312 w · keeps state');
	});

	test('refusals read in plain words', () => {
		expect(refusalWords('too_soon: retry_in_ms 7986: uploads are at least 10 s apart')).toBe('Too soon after your last upload. Try again in 8 s.');
		expect(refusalWords('not_in_pit: x')).toContain('not in a pit stop');
		expect(refusalWords('something odd')).toBe('something odd');
	});
});

describe('clock', () => {
	test('training shows the next tasting and the segment it is in', () => {
		const c = siClock(readPublic(training()), settings);
		expect(c.title).toBe('Training');
		expect(c.nextTastingMs).toBe(7000);
		expect(c.progress).toBeCloseTo(1 - 120 / 180);
		expect(c.segments.map((s) => s.done)).toEqual([1, c.progress, 0, 0]);
	});

	test('after the end nothing counts down', () => {
		const c = siClock(readPublic(training({ clock: { phase: 'over', ends_in_ms: 5000 } })), settings);
		expect(c.endsInMs).toBeNull();
		expect(c.segments.every((s) => s.done === 1)).toBe(true);
	});

	test('tastings fall every tasting length into training', () => {
		expect(tastingTimes(settings, 3)).toEqual([40000, 60000, 80000]);
	});
});

describe('training board and chart', () => {
	const series = {
		val_board: [
			[40000, 1, 5, 2, null],
			[60000, 2, 4, 12, null]
		],
		'val:a': [
			[30000, 1, 1],
			[30200, 1, 2],
			[30400, 1, 5],
			[60000, 1, 4]
		]
	};

	test('ranks by val at each tasting; no model ranks last', () => {
		const r = tastingRanks(series, ['a', 'b', 'c']);
		expect(r.before?.get('a')).toBe(1);
		expect(r.latest?.get('b')).toBe(1);
		expect(r.latest?.get('c')).toBe(Infinity);
	});

	test('rows follow the board, with moves, pending uploads and the benchmark', () => {
		const rows = trainingRows(readPublic(training()), series, 62000);
		expect(rows.map((r) => r.seat.seat_id)).toEqual(['b', 'a', 'c']);
		expect(rows[0].move).toBe('up');
		expect(rows[1].move).toBe('down');
		expect(rows[1].pending).toBe(1);
		expect(rows[1].sinceMs).toBe(12000);
		expect(rows[0].benchmark).toBe(true);
		expect(rows[2].val).toBeNull();
	});

	test('a burst of running means for one upload keeps only its last point', () => {
		const [a] = valLines(series, readPublic(training()).seats.slice(0, 1));
		expect(a.points).toEqual([
			[30400, 5],
			[60000, 4]
		]);
	});

	test('a failed upload sits on its seat line', () => {
		const lines = valLines(series, readPublic(training()).seats);
		const marks = uploadMarks([ev(1, 40000, 'upload_failed', { seat_id: 'a', upload_id: 3, code: 'slow' }), ev(2, 41000, 'upload_scored', { seat_id: 'b', upload_id: 4, val: 9 })], lines);
		expect(marks).toEqual([
			{ seat_id: 'a', upload_id: 3, at_ms: 40000, y: 5, failed: true, code: 'slow', in_pit: false },
			{ seat_id: 'b', upload_id: 4, at_ms: 41000, y: 9, failed: false, code: null, in_pit: false }
		]);
	});
});

describe('marks for a late page', () => {
	test('dots come from the val series, one per upload, where its first burst ended', () => {
		const seats = readPublic(training()).seats.slice(0, 1);
		const series = { 'val:a': [[20000, 1, 3], [30000, 2, 4], [30400, 2, 5], [40000, 2, 6]] };
		const lines = valLines(series, seats);
		expect(uploadMarks([], lines, series)).toEqual([
			{ seat_id: 'a', upload_id: 1, at_ms: 20000, y: 3, failed: false, code: null, in_pit: false },
			{ seat_id: 'a', upload_id: 2, at_ms: 30400, y: 5, failed: false, code: null, in_pit: false }
		]);
		// An event for an upload the series already drew adds nothing.
		expect(uploadMarks([ev(1, 30500, 'upload_scored', { seat_id: 'a', upload_id: 2, val: 5 })], lines, series)).toHaveLength(2);
	});

	test('weights in four characters', () => {
		expect([834, 3300, 13_726, 1_250_000].map(weightsShort)).toEqual(['834', '3.3k', '14k', '1.3M']);
	});

	test('the winner and the pool come from the document when the page has no results', () => {
		const pub = readPublic(training());
		const over = { ...pub, clock: { ...pub.clock, phase: 'over' as const }, board: pub.board.map((b, i) => ({ ...b, status: i === 0 ? ('winner' as const) : b.status })), crowd: { ...pub.crowd, pool: 0 } };
		const events = [ev(1, 9000, 'backing_paid', { pool: 912, winners: 3, paid: 909 }), ev(2, 9000, 'stage_ended', { winner: over.board[0].seat_id, profit: 120.5, bytes: 2048, uploads: 3 })];
		expect(winnerOf(over, events, null)).toEqual({ seatId: over.board[0].seat_id, headline: '+121 · 2 KiB · 3 uploads' });
		expect(poolShown(over, events)).toBe(912);
		expect(poolShown(pub, events)).toBe(pub.crowd.pool);
	});

	test('ordinals', () => {
		expect([1, 2, 3, 4, 11, 12, 13, 21, 22, 103].map(ordinal)).toEqual(['1st', '2nd', '3rd', '4th', '11th', '12th', '13th', '21st', '22nd', '103rd']);
	});
});

describe('service', () => {
	const marks = markPoints({ mark: Array.from({ length: 40 }, (_, i) => [1000 + i * 250, 100 + i, 100]) });
	const pits = pitSpans([
		ev(1, 0, 'pit_called', { seat_id: 'a', start_step: 11, end_step: 31, tape: 'si-tape-10.csv', profit: -40 }),
		ev(2, 0, 'pit_ended', { seat_id: 'a', at_step: 21, upload_id: 6, retrained: true })
	]);

	test('a stop ended early ends where it ended', () => {
		expect(pits).toEqual([{ seat_id: 'a', start: 11, end: 21, open: false, retrained: true, upload_id: 6, tape: 'si-tape-10.csv', profit: -40 }]);
	});

	test('profit lines are cut at the stop and share the joining point', () => {
		const t = (step: number) => 1000 + (step - 1) * 250;
		const series = { profit: [10, 20, 30].map((s, i) => [t(s), i * 10, 5]) };
		const [a, b] = profitLines(series, ['a', 'b'], pits, marks, 250);
		expect(a.runs.map((r) => r.pit)).toEqual([false, true, false]);
		expect(a.runs[1].points[0]).toEqual(a.runs[0].points.at(-1)!);
		expect(b.runs).toHaveLength(1);
		expect(a.last).toBe(20);
	});

	test('rows show locked val beside profit and the steps left in a stop', () => {
		const pub = readPublic(
			training({
				clock: { phase: 'service' },
				market: { step: 15, steps: 720, mark: 101, fair: 100, feeds: [] },
				board: [
					{ seat_id: 'b', value: 50 },
					{ seat_id: 'a', value: -40 }
				],
				seats: [
					seat('a', { status: 'pit', profit: -40, locked: { upload_id: 2, val: 9 }, pit: { start_step: 11, end_step: 31, stop_uploads: [] } }),
					seat('b', { status: 'trading', profit: 50, locked: { upload_id: 3, val: 4 }, running: { upload_id: 7, digest: 'x' } })
				]
			})
		);
		const rows = serviceRows(pub, {});
		expect(rows.map((r) => [r.seat.seat_id, r.valRank, r.pitStepsLeft, r.retrained])).toEqual([
			['b', 2, null, true],
			['a', 1, 15, false]
		]);
	});

	test('trades are read from position changes only in service', () => {
		const pub = readPublic(training({ clock: { phase: 'service' }, market: { step: 5, mark: 102 }, seats: [seat('a', { position: 10 }), seat('b', { position: 0 })] }));
		const before = new Map([
			['a', 0],
			['b', 0]
		]);
		expect(positionTrades(before, pub)).toEqual([{ step: 5, seat_id: 'a', price: 102, buy: true }]);
		expect(positionTrades(before, readPublic(training()))).toEqual([]);
	});

	test('feeds gather by step and a step backwards starts over', () => {
		const m = (step: number) => ({ step, steps: 9, mark: 0, fair: 0, bid: null, ask: null, volume: 0, feeds: [1, 2] });
		let rows = addFeeds([], m(1));
		rows = addFeeds(rows, m(1));
		rows = addFeeds(rows, m(2));
		expect(rows).toEqual([
			[1, 1, 2],
			[2, 1, 2]
		]);
		expect(addFeeds(rows, m(1))).toEqual([[1, 1, 2]]);
		expect(addFeeds(rows, m(3), 2).map((r) => r[0])).toEqual([2, 3]);
	});

	test('the opened ingredient marks the feeds it used', () => {
		expect(usedFeeds({ kinds: [{ kind: 'lead', feed: 'C' }, { kind: 'pair', feed: 'A', gate: 'B' }, { kind: 'fade' }], twist: null })).toEqual({ C: 'lead', A: 'pair', B: 'gate' });
	});
});

describe('the crowd', () => {
	const pub = readPublic(training());
	const me: SpectatorMine = { kind: 'spectator', spectator_id: 'f', name: 'Fan', balance: 200, won: 0, backing: [] };

	test('odds are pool over stake, most backed first', () => {
		const rows = poolRows(pub);
		expect(rows.map((r) => [r.seat.seat_id, r.odds])).toEqual([
			['b', 1000 / 700],
			['a', 1000 / 300],
			['c', null]
		]);
	});

	test('backing problems in plain words', () => {
		expect(backProblem(me, pub, null, 10)).toBe('Pick the kitchen you think wins.');
		expect(backProblem(me, pub, 'a', 1.5)).toContain('whole number');
		expect(backProblem(me, pub, 'a', 500)).toBe('You have 200 crowd chips.');
		expect(backProblem(me, pub, 'a', 100)).toBeNull();
		expect(backProblem(me, readPublic(training({ crowd: { open: false } })), 'a', 100)).toContain('closed');
	});

	test('what a stake pays if its kitchen wins', () => {
		expect(payIfWins(pub, 'a', 100)).toBe(Math.floor((1100 * 100) / 400));
		expect(payIfWins(pub, 'a', 0)).toBeNull();
	});
});

describe('the player console', () => {
	const mine = readMine({
		next_upload_in_ms: 6000,
		uploads_left: 2,
		uploads: [
			{ upload_id: 2, seat_id: 'a', status: 'passed', val: 4, filename: 'a.onnx', slices: [1, 7] },
			{ upload_id: 5, seat_id: 'a', status: 'failed', code: 'over_cap', filename: 'b.onnx', slices: [] }
		]
	}) as SeatMine;

	test('uploads newest first, the current one marked, failures in words', () => {
		const pub = readPublic(training());
		const rows = myUploads(mine, pub.seats[0]);
		expect(rows.map((u) => [u.upload_id, u.current, u.words])).toEqual([
			[5, false, 'failed: over the size cap'],
			[2, true, '+4.0 a slice on 2 slices']
		]);
	});

	test('a retrained file says it is trading once the stop is over, and waits while it is not', () => {
		const stopMine = readMine({ next_upload_in_ms: 0, uploads_left: 1, uploads: [{ upload_id: 9, seat_id: 'a', status: 'passed', val: null, in_pit: true, filename: 'r.onnx', slices: [] }] }) as SeatMine;
		const back = readPublic(training({ clock: { phase: 'service' }, seats: [seat('a', { status: 'trading', running: { upload_id: 9, digest: 'x' } })] }));
		expect(myUploads(stopMine, back.seats[0])[0].words).toBe('passed; trading now');
		const inStop = readPublic(training({ clock: { phase: 'service' }, seats: [seat('a', { status: 'pit', pit: { start_step: 10, end_step: 190 } })] }));
		expect(myUploads(stopMine, inStop.seats[0])[0].words).toBe('passed; takes over when the stop ends');
		expect(myUploads(stopMine, back.seats[0], true)[0].words).toBe('passed; traded to the end');
	});

	test('the upload gate follows the phase', () => {
		const pub = readPublic(training());
		expect(uploadGate(pub, pub.seats[0], mine, settings)).toEqual({ why: null, waitMs: 6000, left: 2, inPit: false });
		const buzzer = readPublic(training({ clock: { phase: 'buzzer' } }));
		expect(uploadGate(buzzer, buzzer.seats[0], mine, settings).why).toContain('locked');
	});

	test('the pit stop costs its idle fees and needs the window open', () => {
		const pub = readPublic(training({ clock: { phase: 'service' }, market: { step: 100 }, pit: { open: true, closes_in_ms: 9000 }, seats: [seat('a', { status: 'trading', running: { upload_id: 2, digest: 'x' } })] }));
		const p = pitPreview(pub, pub.seats[0], settings);
		expect(p.why).toBeNull();
		expect(p.steps).toBe(180);
		expect(p.idleCost).toBe(120);
		expect(p.closesInMs).toBe(9000);
		const closed = readPublic(training({ clock: { phase: 'service' }, pit: { open: false }, seats: [seat('a', { running: { upload_id: 2, digest: 'x' } })] }));
		expect(pitPreview(closed, closed.seats[0], settings).why).toBe('The pit window has closed.');
	});

	test('Return waits for a passed stop upload', () => {
		const s = readPublic(training({ seats: [seat('a', { pit: { start_step: 11, end_step: 31, stop_uploads: [5] } })] })).seats[0];
		expect(returnProblem(s, mine, 10)).toContain('next step');
		expect(returnProblem(s, mine, 12)).toContain('retrained');
		const ok = { ...mine, uploads: [{ ...mine.uploads[1], status: 'passed' as const }] };
		expect(returnProblem(s, ok, 12)).toBeNull();
	});
});

describe('banners', () => {
	const ctx = { seatName: (id: string | null) => (id ?? '').toUpperCase(), seat: () => null };

	test('a new leader only when the order moved', () => {
		expect(siMoment(ev(1, 0, 'tasting', { k: 2, of: 9, leader: 'b', moves: true }), ctx)?.title).toBe('New leader');
		expect(siMoment(ev(1, 0, 'tasting', { k: 2, of: 9, leader: 'b', moves: false }), ctx)).toBeNull();
	});

	test('a big jump is half again the previous val', () => {
		expect(siMoment(ev(1, 0, 'upload_scored', { seat_id: 'a', val: 15, prev_val: 10 }), ctx)?.subtitle).toBe('A: +10.0 → +15.0 a slice');
		expect(siMoment(ev(1, 0, 'upload_scored', { seat_id: 'a', val: 14, prev_val: 10 }), ctx)).toBeNull();
	});

	test('the winner with its model', () => {
		expect(siMoment(ev(9, 0, 'stage_ended', { winner: 'a', profit: 1120, bytes: 41984, uploads: 23 }), ctx)?.subtitle).toBe('A wins at +1,120 on a 41 KiB model · 23 uploads');
	});

	test('a burst of failures keeps two, and history is not replayed', () => {
		const fails = [1, 2, 3, 4].map((i) => ev(i, 1000 + i * 100, 'upload_failed', { seat_id: 'a', upload_id: i, code: 'slow' }));
		expect(siMoments(fails, 0, ctx)).toHaveLength(2);
		expect(siMoments(fails, 4, ctx)).toHaveLength(0);
	});
});
