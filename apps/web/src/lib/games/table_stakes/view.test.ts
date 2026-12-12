import { describe, expect, test } from 'bun:test';
import type { DocEvent, Json } from '../../api/types.ts';
import {
	advanceProblem,
	betProblem,
	blindClock,
	blindLadder,
	chatLines,
	chips,
	danger,
	entryLine,
	entryWords,
	finalRows,
	flipStepMs,
	handHistory,
	heldEvents,
	ladder,
	liveSettlement,
	nextFloor,
	ordinal,
	poolRows,
	positionText,
	readAdmin,
	readMine,
	readPublic,
	readSettings,
	readSummary,
	refusalWords,
	seatPlaces,
	seatSlots,
	settleSteps,
	signedChips,
	stackLines,
	steps,
	tableMoments,
	tapeRows
} from './view.ts';
import type { SpectatorMine } from './types.ts';

// A trimmed copy of a real document: hand 4 of a demo table, round 2 of trading.
const seat = (seat_id: string, over: Record<string, Json> = {}): Json => ({
	seat_id,
	name: seat_id.toUpperCase(),
	status: 'in',
	stack: 500,
	entry: 'House: Rock',
	number: 6,
	position: 0,
	avg_price: null,
	open_pnl: 0,
	blind: null,
	forced: null,
	thinking: false,
	reasoning: 'Own 6, est 55. Nothing worth taking: hold.',
	say: null,
	busted_hand: null,
	stats: { defaults: 0, bluffs: 0, fills: 0 },
	...over
});

const PUB: Json = {
	clock: { phase: 'trading', label: 'Hand 4 · Trading 2/4', ends_in_ms: 3178, stage_ends_in_ms: 300000 },
	board: [
		{ seat_id: 's2', rank: 1, value: 620, label: '620', status: 'in' },
		{ seat_id: 's1', rank: 2, value: 500, label: '500', status: 'in' },
		{ seat_id: 's3', rank: 3, value: 60, label: '60', status: 'in' },
		{ seat_id: 's4', rank: 4, value: 40, label: '40 · out, hand 3', status: 'out' }
	],
	hand: 4,
	round: 2,
	rounds: 4,
	range: [4, 52],
	level: { level: 3, blind: 8, next_blind: 16, next_in_ms: 30000, due: false },
	sum: 30,
	seats: [
		seat('s1', { blind: 'A', forced: { bid: 26, ask: 32, size: 4, default: false }, position: 2, avg_price: 28, open_pnl: 4, say: { text: 'Holding a 3.', claimed: 3, bluff: true, at_ms: 1000 } }),
		seat('s2', { stack: 620, blind: 'B', forced: { bid: 27, ask: 33, size: 4, default: true }, say: { text: 'Holding a 9.', claimed: 9, bluff: false, at_ms: 1200 } }),
		seat('s3', { stack: 60 }),
		seat('s4', { stack: 40, status: 'out', number: null, busted_hand: 3 })
	],
	book: {
		bids: [
			{ price: 31, size: 3, by: [{ seat_id: 's3', size: 1, forced: false }, { seat_id: 's3', size: 2, forced: false }] },
			{ price: 26, size: 4, by: [{ seat_id: 's1', size: 4, forced: true }] }
		],
		asks: [
			{ price: 29, size: 1, by: [{ seat_id: 's2', size: 1, forced: false }] },
			{ price: 33, size: 4, by: [{ seat_id: 's2', size: 4, forced: true }] }
		],
		last: 28,
		volume: 6
	},
	tape: [
		{ id: 1, at_ms: 2400, price: 28, size: 2, buyer: 's1', seller: 's2', aggressor: 'buy' },
		{ id: 2, at_ms: 9400, price: 34, size: 1, buyer: 's3', seller: 's1', aggressor: 'sell' }
	],
	settlement: null,
	crowd: { pool: 120, carried: 20, betting_open: false, stakes: { s3: 40, s1: 20 }, bettors: 3, advance_price: 3, advance_max_s: 20, advance_left_s: 26 }
};

const SETTINGS = readSettings({ max_width: 6, settle_s: 6, blind_level_s: 90, blind_max_level: 6, bell_s: 480, start_stack: 500, blind_start: 2 });

const ev = (id: number, kind: string, data: Json = null, extra: Partial<DocEvent> = {}): DocEvent => ({ id, at_ms: id * 1000, kind, text: `${kind} ${id}.`, seat_id: null, data, private: false, ...extra });

describe('reading', () => {
	test('reads the public document with its types', () => {
		const p = readPublic(PUB);
		expect(p.clock.phase).toBe('trading');
		expect(p.seats).toHaveLength(4);
		expect(p.seats[0].forced).toEqual({ bid: 26, ask: 32, size: 4, default: false });
		expect(p.seats[0].say?.bluff).toBe(true);
		expect(p.seats[3].number).toBeNull();
		expect(p.range).toEqual([4, 52]);
		expect(p.crowd.stakes).toEqual({ s3: 40, s1: 20 });
	});

	test('falls back to safe values for a broken document', () => {
		const p = readPublic({ clock: { phase: 'nonsense' }, seats: [{ name: 'no id' }, 7], book: null });
		expect(p.clock.phase).toBe('break');
		expect(p.seats).toEqual([]);
		expect(p.book.bids).toEqual([]);
		expect(p.level.next_in_ms).toBeNull();
		expect(readPublic(null).hand).toBe(0);
	});

	test('tells a seat from a spectator from anyone else', () => {
		const s = readMine({ seat_id: 's1', orders: [{ id: 4, side: 'sell', price: 33, size: 4, forced: true }], limit: { sum_range: [12, 42], worst_loss: 80, room: 270 }, last_call: { purpose: 'round', status: 'late', latency_ms: 7100, error: null }, usage: { calls: 3, tokens: 900, cost_usd: null } });
		expect(s?.kind).toBe('seat');
		if (s?.kind === 'seat') {
			expect(s.orders[0]).toEqual({ id: 4, side: 'sell', price: 33, size: 4, forced: true });
			expect(s.limit.sum_range).toEqual([12, 42]);
			expect(s.last_call?.status).toBe('late');
		}
		const c = readMine({ spectator_id: 'c1', name: 'Fan 1', balance: 940, won: 0, paid_for_clock: 30, bets: [{ bet_id: 1, seat_id: 's3', stake: 30, hand: 4 }], advance_ready_in_ms: 4000 });
		expect(c?.kind).toBe('spectator');
		expect(readMine(null)).toBeNull();
		expect(readMine({ something: 1 })).toBeNull();
	});

	test('reads the admin part only when it is there', () => {
		expect(readAdmin(null)).toBeNull();
		const a = readAdmin({ deal: { s1: 3, s2: 9 }, commitment: 'abc', answers: { s1: { say: null } }, ledger: { stacks: 1990, house: 10, total: 2000, ok: true }, crowd_ledger: { balances: 900, pool: 100, house: 0, total: 1000, ok: true }, usage: { s1: { calls: 2, tokens: 10, cost_usd: null, late: 1, invalid: 0, failed: 0 } } });
		expect(a?.deal).toEqual({ s1: 3, s2: 9 });
		expect(a?.ledger.ok).toBe(true);
		expect(a?.usage.s1.late).toBe(1);
	});

	test('reads settings with the game defaults', () => {
		const s = readSettings(null);
		expect(s.max_width).toBe(6);
		expect(s.level_ms).toBe(600_000);
		expect(SETTINGS.settle_ms).toBe(6000);
	});
});

describe('words', () => {
	test('chips use separators and a real minus sign', () => {
		expect(chips(1234)).toBe('1,234');
		expect(chips(-16)).toBe('−16');
		expect(signedChips(27)).toBe('+27');
		expect(signedChips(0)).toBe('0');
	});
	test('ordinals', () => {
		expect([1, 2, 3, 4, 11, 12, 13, 21, 22, 101].map(ordinal)).toEqual(['1st', '2nd', '3rd', '4th', '11th', '12th', '13th', '21st', '22nd', '101st']);
	});
	test('positions', () => {
		expect(positionText(0, null)).toBe('flat');
		expect(positionText(3, 54.2)).toBe('long 3 @ 54.2');
		expect(positionText(-2, 60)).toBe('short 2 @ 60');
	});
	test('refusals in plain words', () => {
		expect(refusalWords('cooldown: retry_in_ms 4200. Wait before pulling again')).toBe('You pulled the clock a moment ago. Try again in 5 s.');
		expect(refusalWords('betting_closed: Bets close while a hand trades and settles')).toBe('Betting is closed until the next hand is dealt.');
		expect(refusalWords('insufficient: You have 40 crowd chips')).toBe('You do not have enough crowd chips. You have 40 crowd chips.');
		expect(refusalWords('Something else entirely')).toBe('Something else entirely');
	});
});

describe('the table', () => {
	test('eight seats go round the table clockwise from the top left', () => {
		expect(seatSlots(8)).toEqual(['l1', 'r1', 'r2', 'r3', 'b2', 'b1', 'l3', 'l2']);
		for (let n = 0; n <= 8; n++) {
			const slots = seatSlots(n);
			expect(slots).toHaveLength(n);
			expect(new Set(slots).size).toBe(n);
		}
		expect(seatSlots(12)).toHaveLength(8);
	});

	test('places carry rank, danger and the claim tag', () => {
		const p = readPublic(PUB);
		const places = seatPlaces(p, SETTINGS);
		expect(places.map((x) => x.rank)).toEqual([2, 1, 3, 4]);
		expect(places.map((x) => x.tag)).toEqual(['bluff', 'true', null, null]);
		// The floor is 8 × 6 = 48: 60 is within half as much again, 40 is out already.
		expect(places.map((x) => x.danger)).toEqual(['ok', 'ok', 'low', 'out']);
		expect(places[0].slot).toBe('l1');
	});

	test('danger looks at the floor of the next hand', () => {
		expect(danger({ status: 'in', stack: 47 }, 48)).toBe('critical');
		expect(danger({ status: 'in', stack: 71 }, 48)).toBe('low');
		expect(danger({ status: 'in', stack: 72 }, 48)).toBe('ok');
		expect(danger({ status: 'winner', stack: 1 }, 48)).toBe('ok');
		const p = readPublic(PUB);
		expect(nextFloor(p, 6)).toBe(48);
		expect(nextFloor({ level: { ...p.level, due: true } }, 6)).toBe(96);
	});
});

describe('the ladder', () => {
	test('rows run from the highest price down with the sum line in its place', () => {
		const l = ladder(readPublic(PUB).book, 30);
		expect(l.rows.map((r) => r.price)).toEqual([33, 31, 29, 28, 26]);
		// 31 > 30 > 29: the line goes before the row priced 29.
		expect(l.sumAt).toBe(2);
		expect(l.sumOnRow).toBe(false);
		expect(l.rows.find((r) => r.price === 28)?.last).toBe(true);
	});

	test('a bid above the sum and an ask below it are on the wrong side', () => {
		const l = ladder(readPublic(PUB).book, 30);
		const wrong = l.rows.filter((r) => r.wrong).map((r) => r.price);
		expect(wrong).toEqual([31, 29]);
	});

	test('a seat resting twice at one price shows once with both sizes', () => {
		const l = ladder(readPublic(PUB).book, 30);
		expect(l.rows.find((r) => r.price === 31)?.bids).toEqual([{ seat_id: 's3', size: 3, forced: false }]);
	});

	test('a sum on a row price marks that row; a sum below every price goes last', () => {
		const book = readPublic(PUB).book;
		const on = ladder(book, 29);
		expect(on.sumOnRow).toBe(true);
		expect(on.rows[on.sumAt!].price).toBe(29);
		expect(ladder(book, 10).sumAt).toBe(5);
		expect(ladder(book, null).sumAt).toBeNull();
	});

	test('a long book keeps the rows nearest the sum', () => {
		const bids = Array.from({ length: 20 }, (_, i) => ({ price: 40 - i, size: 1, by: [{ seat_id: 's1', size: 1, forced: false }] }));
		const l = ladder({ bids, asks: [], last: null, volume: 0 }, 30, 6);
		expect(l.rows.map((r) => r.price)).toEqual([33, 32, 31, 30, 29, 28]);
	});
});

describe('the tape, the pool and the series', () => {
	test('trades newest first with what the buyer makes at the sum', () => {
		const t = tapeRows(readPublic(PUB).tape, 30);
		expect(t.map((x) => x.id)).toEqual([2, 1]);
		expect(t.map((x) => x.buyerPnl)).toEqual([-4, 4]);
		expect(tapeRows(readPublic(PUB).tape, null)[0].buyerPnl).toBeNull();
	});

	test('the pool lists seats still in, biggest stake first, with the payout multiple', () => {
		const p = readPublic(PUB);
		const rows = poolRows(p.crowd, seatPlaces(p, SETTINGS));
		expect(rows.map((r) => r.seat_id)).toEqual(['s3', 's1', 's2']);
		expect(rows[0].pays).toBe(3);
		expect(rows[2].pays).toBeNull();
	});

	test('stacks by hand keep one point per hand', () => {
		const lines = stackLines({ stacks: [[0, 0, 500, 500], [10, 1, 520, 480], [11, 1, 530, 470], [20, 2, 600, 400], 'junk'] }, ['s1', 's2']);
		expect(lines.get('s1')).toEqual([[0, 500], [1, 530], [2, 600]]);
		expect(lines.get('s2')).toEqual([[0, 500], [1, 470], [2, 400]]);
	});

	test('hand history, newest first, with the miss', () => {
		const h = handHistory({ sums: [[1, 39, 54], [2, 48, null], [3, 65, 59]] });
		expect(h).toEqual([
			{ hand: 3, sum: 65, last: 59, miss: -6 },
			{ hand: 2, sum: 48, last: null, miss: null },
			{ hand: 1, sum: 39, last: 54, miss: 15 }
		]);
	});

	test('chat lines are tagged by the truth of their claim', () => {
		const lines = chatLines(
			[
				ev(1, 'chat', { from: 's1', text: 'Holding a 3.', claimed_number: 3, bluff: true }),
				ev(2, 'chat', { from: 's2', text: 'Nice.', claimed_number: null, bluff: null }),
				ev(3, 'fill', {})
			],
			(id) => `Seat ${id}`
		);
		expect(lines).toHaveLength(2);
		expect(lines[0].tag).toEqual({ label: 'bluff · said 3', tone: 'bad' });
		expect(lines[0].from).toBe('Seat s1');
		expect(lines[1].tag).toBeNull();
	});
});

describe('the clock', () => {
	test('steps follow the phase', () => {
		expect(steps('quotes').map((s) => s.state)).toEqual(['done', 'now', 'next', 'next']);
		expect(steps('break').map((s) => s.state)).toEqual(['next', 'next', 'next', 'next']);
		expect(steps('over').every((s) => s.state === 'done')).toBe(true);
	});

	test('the blind clock: progress, floors and a recent pull', () => {
		const p = readPublic(PUB);
		const events = [ev(5, 'clock_advanced', { spectator: 'c2', seconds: 11, paid: 33, pool: 120 }, { text: 'Fan 2 pulls the blind 11 s closer (+33 to the pool).' })];
		const b = blindClock(p, SETTINGS, events, 8000);
		expect(b.progress).toBeCloseTo(1 - 30000 / 90000);
		expect(b.floor).toBe(48);
		expect(b.nextFloor).toBe(96);
		expect(b.pull).toEqual({ name: 'Fan 2', seconds: 11, paid: 33, at_ms: 5000 });
		expect(blindClock(p, SETTINGS, events, 20_000).pull).toBeNull();
	});

	test('no countdown at the top level, when due or when over', () => {
		const p = readPublic(PUB);
		const top = blindClock({ ...p, level: { ...p.level, level: 6, next_in_ms: null } }, SETTINGS, [], 0);
		expect(top.top).toBe(true);
		expect(top.nextInMs).toBeNull();
		const due = blindClock({ ...p, level: { ...p.level, due: true, next_in_ms: 0 } }, SETTINGS, [], 0);
		expect(due.due).toBe(true);
		expect(due.nextInMs).toBeNull();
		const over = blindClock({ ...p, clock: { ...p.clock, phase: 'over' } }, SETTINGS, [], 0);
		expect(over.nextInMs).toBeNull();
		expect(over.due).toBe(false);
	});
});

describe('settlement', () => {
	const settlement = { hand: 4, sum: 18, numbers: { s1: 3, s2: 9, s3: 6 }, deltas: { s1: 8, s2: -12, s3: 4 }, fees: { s2: 24 }, busts: ['s2'] };

	test('cards open in seat order with a running sum', () => {
		const s = settleSteps(settlement, ['s1', 's2', 's3', 's4']);
		expect(s.map((x) => x.running)).toEqual([3, 12, 18]);
		expect(s[1]).toEqual({ seat_id: 's2', number: 9, running: 12, delta: -12, fee: 24, bust: true });
	});

	test('only during its own hand’s settle phase', () => {
		const p = readPublic(PUB);
		expect(liveSettlement({ ...p, settlement })).toBeNull();
		expect(liveSettlement({ ...p, settlement, clock: { ...p.clock, phase: 'settle' } })).toEqual(settlement);
		expect(liveSettlement({ ...p, settlement: { ...settlement, hand: 3 }, clock: { ...p.clock, phase: 'settle' } })).toBeNull();
	});

	test('a settlement’s moments wait while its cards turn', () => {
		const events = [ev(1, 'fill'), ev(2, 'settled', { hand: 4 }), ev(3, 'eliminated', { seat_id: 's2' })];
		expect(heldEvents(events, 4).map((e) => e.id)).toEqual([1]);
		expect(heldEvents(events, null)).toBe(events);
		expect(heldEvents(events, 5)).toBe(events);
	});

	test('the turn fits in half the settle phase, within limits', () => {
		expect(flipStepMs(6000, 8)).toBe(375);
		expect(flipStepMs(2000, 8)).toBe(125);
		expect(flipStepMs(30000, 4)).toBe(420);
		expect(flipStepMs(500, 8)).toBe(90);
		expect(flipStepMs(6000, 0)).toBe(0);
	});
});

describe('moments', () => {
	const name = (id: string | null) => (id ? id.toUpperCase() : '');
	const seats = [
		{ seat_id: 's1', stack: 300 },
		{ seat_id: 's2', stack: 120 }
	];

	test('a bust comes before the swing of the same settlement', () => {
		const events = [
			ev(1, 'hand_dealt', {}),
			ev(2, 'settled', { hand: 4, sum: 50, deltas: { s1: 100, s2: -100 }, fees: {} }),
			ev(3, 'eliminated', { seat_id: 's2', hand: 4, stack: 20, rank: 8 }, { seat_id: 's2', text: 'S2 is out in 8th with 20 chips.' })
		];
		const m = tableMoments(events, 0, name, seats, 6);
		expect(m.map((x) => x.kind)).toEqual(['eliminated', 'think']);
		expect(m[0].title).toBe('Busted');
		expect(m[0].subtitle).toBe('S2 is out in 8th with 20 chips');
		expect(m[1].subtitle).toContain('S1 wins 100 chips');
	});

	test('a bluff that paid is its own moment', () => {
		const events = [
			ev(1, 'hand_dealt', {}),
			ev(2, 'chat', { from: 's1', text: 'Holding a 12.', claimed_number: 12, bluff: true }),
			ev(3, 'settled', { hand: 4, sum: 50, deltas: { s1: 60, s2: -60 }, fees: {} })
		];
		const m = tableMoments(events, 0, name, seats, 6);
		expect(m[0]).toMatchObject({ kind: 'good', title: 'The bluff paid', seatId: 's1' });
		expect(m[0].subtitle).toBe('S1 claimed a 12, lied, and took 60 chips');
		// A bluff from an earlier hand does not count.
		const earlier = [ev(1, 'chat', { from: 's1', claimed_number: 12, bluff: true }), ev(2, 'hand_dealt', {}), ev(3, 'settled', { deltas: { s1: 60 }, fees: {} })];
		expect(tableMoments(earlier, 0, name, seats, 6).some((x) => x.title === 'The bluff paid')).toBe(false);
	});

	test('the blind going up says when the crowd brought it forward', () => {
		const m = tableMoments([ev(4, 'blind_up', { level: 3, blind: 8, cause: 'crowd' })], 0, name, seats, 6);
		expect(m[0]).toMatchObject({ kind: 'level', title: 'Blind up · 8' });
		expect(m[0].subtitle).toBe('Brought forward by the crowd · bust floor 48 chips');
	});

	test('a burst keeps the winner and the newest', () => {
		const events = [
			ev(1, 'blind_up', { level: 2, blind: 4, cause: 'clock' }),
			ev(2, 'blind_up', { level: 3, blind: 8, cause: 'clock' }),
			ev(3, 'blind_up', { level: 4, blind: 16, cause: 'clock' }),
			ev(4, 'blind_up', { level: 5, blind: 32, cause: 'clock' }),
			ev(5, 'stage_ended', { winner: 's1', by: 'bell', hands: 9 })
		];
		const m = tableMoments(events, 0, name, seats, 6);
		expect(m).toHaveLength(3);
		expect(m.at(-1)?.kind).toBe('winner');
		expect(m.at(-1)?.seatId).toBe('s1');
		expect(tableMoments(events, 5, name, seats, 6)).toEqual([]);
	});
});

describe('the crowd’s controls', () => {
	const me: SpectatorMine = { kind: 'spectator', spectator_id: 'c1', name: 'Fan', balance: 100, won: 0, paid_for_clock: 0, bets: [], advance_ready_in_ms: 0 };
	const p = readPublic(PUB);
	const open = { ...p, crowd: { ...p.crowd, betting_open: true } };

	test('bets: closed, no seat, out seat, bad stake, too much, fine', () => {
		expect(betProblem(me, p, 's1', 10)).toContain('Betting is closed');
		expect(betProblem(me, open, null, 10)).toBe('Pick the seat you think busts next.');
		expect(betProblem(me, open, 's4', 10)).toBe('S4 is already out.');
		expect(betProblem(me, open, 's1', 0)).toBe('Stake at least one chip.');
		expect(betProblem(me, open, 's1', 101)).toBe('You have 100 crowd chips.');
		expect(betProblem(me, open, 's1', 100)).toBeNull();
	});

	test('pulling the clock: top level, due, cooldown, range, cost, fine', () => {
		expect(advanceProblem(me, { ...p, level: { ...p.level, level: 6 } }, SETTINGS, 10, 0)).toContain('top level');
		expect(advanceProblem(me, { ...p, level: { ...p.level, due: true } }, SETTINGS, 10, 0)).toContain('already due');
		expect(advanceProblem(me, p, SETTINGS, 10, 4200)).toBe('You can pull again in 5 s.');
		expect(advanceProblem(me, p, SETTINGS, 21, 0)).toBe('Pull 5 to 20 seconds.');
		expect(advanceProblem({ ...me, balance: 20 }, p, SETTINGS, 10, 0)).toBe('10 s costs 30; you have 20 crowd chips.');
		expect(advanceProblem(me, p, SETTINGS, 10, 0)).toBeNull();
	});

	test('pulling the clock: the crowd as a whole has a limit per level', () => {
		const spent = { ...p, crowd: { ...p.crowd, advance_left_s: 0 } };
		expect(advanceProblem(me, spent, SETTINGS, 10, 0)).toContain('as far as it may');
		// A host that does not publish the room leaves the check to the server.
		expect(advanceProblem(me, { ...p, crowd: { ...p.crowd, advance_left_s: null } }, SETTINGS, 10, 0)).toBeNull();
		expect(refusalWords('crowd_limit: The crowd has brought this level forward by 26 s')).toContain('as far as it may');
	});
});

describe('the finish, the lobby and the entry', () => {
	test('final rows follow the board', () => {
		const rows = finalRows(readPublic(PUB));
		expect(rows.map((r) => r.seat.seat_id)).toEqual(['s2', 's1', 's3', 's4']);
		expect(rows[3].label).toBe('out in hand 3');
	});

	test('the summary reads with defaults', () => {
		const s = readSummary({ hands: 11, by: 'bell', levels: 6, crowd_levels: 5, biggest_swing: { hand: 9, seat_id: 's1', delta: 187 }, volume: 189, deals_verified: 11, crowd: { bettors: 6, pools_paid: 1, paid_out: 1549, clock_seconds: 200, clock_paid: 600 } });
		expect(s.biggest_swing?.delta).toBe(187);
		expect(readSummary(null).biggest_swing).toBeNull();
	});

	test('the blind schedule doubles to the top level and stops at the bell', () => {
		const rows = blindLadder(SETTINGS);
		expect(rows.map((r) => r.blind)).toEqual([2, 4, 8, 16, 32, 64]);
		expect(rows[5]).toEqual({ level: 6, blind: 64, floor: 384, startsMs: 450_000 });
		expect(blindLadder(readSettings({ bell_s: 100, blind_level_s: 40, blind_max_level: 10 }))).toHaveLength(3);
	});

	test('the entry line and words', () => {
		expect(entryLine(412, { risk: 'bold', table_talk: true, temperature: 0.7 })).toBe('Brief, 412 bytes · bold · talks · t 0.7');
		expect(entryLine(10, { table_talk: false })).toBe('Brief, 10 bytes · normal · silent · t 0.7');
		const words = entryWords({ risk: 'cautious', table_talk: false, temperature: 1.1 }, 1000);
		expect(words[0]).toContain('400 of 1,000 chips');
		expect(words[1]).toBe('It never speaks and never claims a number.');
		expect(words[2]).toContain('High temperature');
	});
});
