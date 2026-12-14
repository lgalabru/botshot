import { describe, expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import type { DocEvent, EntrySpec, Json, ModuleEntry } from '../../api/types.ts';
import type { PoSpectatorMine } from './types.ts';
import {
	bookView,
	bucketFor,
	fillWords,
	flowBars,
	freshHits,
	freshPoMoments,
	jumpFlags,
	kib,
	makerRows,
	mergeTape,
	poMoments,
	positionWords,
	pulledInTime,
	qtyChips,
	readAdmin,
	readMine,
	readPublic,
	readSettings,
	recentPulls,
	refPoints,
	refusalWords,
	scheduleRows,
	scoreLines,
	shortName,
	signedCredits,
	signedPct,
	slotView,
	tapeLines,
	tipWindows,
	topView,
	tradeButtons
} from './view.ts';

// A real document from a rehearsal (the demo preset, eight makers, thirty people), taken the
// moment the first jump landed: PICK +3.2 %, six makers picked off, the tight quoter worst.
const fixture = JSON.parse(readFileSync(join(import.meta.dir, 'jump.fixture.json'), 'utf8')) as { public: Json; events: DocEvent[] };
const pub = readPublic(fixture.public);
const events = fixture.events;
const settings = readSettings({ maker_cash: 10000, max_inventory: 200, max_offset_ticks: 40, step_ms: 500, tip_lead_s: 12, crowd_max_order: 5, crowd_max_position: 20, crowd_cooldown_ms: 1000, bonus_window_s: 30, duration_s: 480, warmup_s: 10, start_ref: 25 });
const NOW = 62_500;
const names: Record<string, string> = { s1: 'Captain Ahab’s Very Long-Named Market Makers', s2: 'Twin Skewer', s3: 'Northern Lights', s5: 'Tight', s6: 'Wide', s7: 'Skewer', s8: 'Leaner', s9: 'Reader' };
const seatName = (id: string | null) => (id ? (names[id] ?? id) : '');

describe('reading the document', () => {
	test('a real document reads whole', () => {
		expect(pub.clock.phase).toBe('trading');
		expect(pub.seats).toHaveLength(8);
		expect(pub.board[0].rank).toBe(1);
		expect(pub.market.ref).toBe(25.78);
		expect(pub.last_jump?.picked_off[0]).toEqual({ seat_id: 's5', lots: 218, loss: 163.5 });
		expect(pub.tape).toHaveLength(40);
		expect(pub.crowd.top[0].name).toBe('sol');
	});

	test('anything missing reads as safe defaults', () => {
		const p = readPublic(null);
		expect(p.clock.phase).toBe('warmup');
		expect(p.seats).toEqual([]);
		expect(p.tip).toBeNull();
		expect(p.book).toEqual({ bids: [], asks: [] });
	});

	test('seat prices come rounded to the cent', () => {
		const p = readPublic({ seats: [{ seat_id: 's1', bid: { price: 24.990000000000002, size: 5 }, ask: null }] });
		expect(p.seats[0].bid).toEqual({ price: 24.99, size: 5 });
		expect(p.seats[0].ask).toBeNull();
	});

	test('mine is a spectator, a seat or nobody', () => {
		const me = readMine({ spectator_id: 'c3', name: 'ana', position: 5, avg_price: 24.99, tip: { id: 2, direction: 'down', size_band: [3, 5], jump_in_ms: 9000 }, max_buy: 5, max_sell: 5, buy_at: 25.01, sell_at: 25 });
		expect(me?.kind).toBe('spectator');
		expect(me?.kind === 'spectator' && me.tip).toEqual({ id: 2, direction: 'down', size_band: [3, 5], jump_in_ms: 9000 });
		const seat = readMine({ last: { observation: [1, 0.5], action: [0.1, 0.1, 0, 0], status: 'ok', micros: 12 }, quote: { d_bid: 1, d_ask: 1, bid_size: 50, ask_size: 50, clamped: false } });
		expect(seat?.kind).toBe('seat');
		expect(readMine(null)).toBeNull();
	});

	test('the admin part, with the ledger sums as text', () => {
		const a = readAdmin({ schedule: { jumps: [{ id: 1, step: 125, pct: 3.18 }], herds: [{ step: 71, steps: 12, side: 'sell' }] }, tip: null, next_pool: 50, backfill: { on: 20, tipped: 0, extracted: -1.42 }, ledger: { cash_sum: '0', positions_net: 0, zero_sum: '0', ok: true }, timing: { s1: { calls: 43, max_micros: 236, mean_micros: 178 } }, kicked: [] });
		expect(a?.schedule.jumps[0]).toEqual({ id: 1, step: 125, pct: 3.18 });
		expect(a?.ledger.ok).toBe(true);
		expect(a?.timing.s1.max_micros).toBe(236);
		expect(readAdmin(null)).toBeNull();
	});

	test('settings fall back to the design defaults only when missing', () => {
		expect(readSettings({ crowd_max_order: 8 }).crowd_max_order).toBe(8);
		expect(readSettings(null).model_cap_bytes).toBe(65536);
	});
});

describe('words and numbers', () => {
	test('sizes as the game writes them', () => {
		expect(kib(9739)).toBe('9.5 KiB');
		expect(kib(65536)).toBe('64 KiB');
		expect(kib(788)).toBe('0.8 KiB');
		expect(kib(29)).toBe('29 B');
	});
	test('signed credits use a real minus sign', () => {
		expect(signedCredits(12.4)).toBe('+12.40');
		expect(signedCredits(-1234.5)).toBe('−1,234.50');
		expect(signedCredits(-0.001)).toBe('0.00');
		expect(signedPct(-4.96)).toBe('−5.0 %');
		expect(signedPct(-0.04)).toBe('0.0 %');
	});
	test('a long team name shortens to its first word', () => {
		expect(shortName('Northern Lights Liquidity Laboratory')).toBe('Northern');
		expect(shortName('Captain Ahab’s Very Long-Named Market Makers')).toBe('Captain');
		expect(shortName('Reader')).toBe('Reader');
	});
});

describe('the top bar', () => {
	test('never shows a tip outside trading, and measures PICK from the open', () => {
		const top = topView(pub, settings);
		expect(top.title).toBe('Trading');
		expect(top.sinceStartPct).toBeCloseTo(3.12, 1);
		expect(top.tipSpanMs).toBe(12_000);
		const warm = topView({ ...pub, clock: { ...pub.clock, phase: 'warmup' }, tip: { id: 1, tipped: 3, pool: 9, jump_in_ms: 5000 } }, settings);
		expect(warm.tip).toBeNull();
	});
});

describe('the book', () => {
	const book = bookView(pub, settings, NOW, recentPulls(events, NOW));

	test('asks farthest first, bids best first, only levels near the reference', () => {
		// Ten ticks (a quarter of the widest quote) is the ladder's reach: 25.91 and up are away.
		expect(book.asks.map((r) => r.price)).toEqual([25.84, 25.83, 25.79]);
		expect(book.asks.at(-1)?.best).toBe(true);
		// The step after this jump, every bid was still clamped far under the reference: the
		// ladder has none and lists every bidder as away.
		expect(book.bids).toEqual([]);
		expect(book.away.bid.filter((c) => c.why === 'far').length).toBe(7);
		expect(book.away.ask.map((c) => c.price)).toContain(25.91);
		for (let i = 1; i < book.asks.length; i++) expect(book.asks[i - 1].price).toBeGreaterThan(book.asks[i].price);
		for (let i = 1; i < book.bids.length; i++) expect(book.bids[i - 1].price).toBeGreaterThan(book.bids[i].price);
	});

	test('a fill in the last two seconds lights the maker it hit at its level', () => {
		const best = book.asks.at(-1)!;
		const tight = best.segs.find((s) => s.seat_id === 's5');
		expect(tight?.hit).toBeGreaterThan(0);
		expect(best.hit).toBeGreaterThanOrEqual(tight!.hit);
		// Two seconds later nothing flashes.
		const later = bookView(pub, settings, NOW + 2500);
		expect(later.asks.every((r) => r.hit === 0)).toBe(true);
	});

	test('fills are keyed by the side they took from', () => {
		const hits = freshHits(
			[
				{ id: 1, at_ms: 1000, seat_id: 's1', side: 'buy', price: 25.01, size: 3, taker: 'crowd', name: 'ana' },
				{ id: 2, at_ms: 1500, seat_id: 's1', side: 'buy', price: 25.01, size: 2, taker: 'backfill', name: null },
				{ id: 3, at_ms: 1500, seat_id: 's2', side: 'sell', price: 24.99, size: 4, taker: 'crowd', name: 'bo' }
			],
			2000
		);
		expect(hits.get('ask:2501')?.get('s1')).toBe(5);
		expect(hits.get('bid:2499')?.get('s2')).toBe(4);
	});

	test('a maker with no quote near the reference is listed as away, with why', () => {
		const p = readPublic({
			market: { ref: 25, bid: 24.99, ask: 25.01 },
			book: { asks: [{ price: 25.01, size: 30, by: [{ seat_id: 'a', size: 30 }] }], bids: [{ price: 24.99, size: 30, by: [{ seat_id: 'a', size: 30 }] }] },
			seats: [
				{ seat_id: 'a', bid: { price: 24.99, size: 30 }, ask: { price: 25.01, size: 30 } },
				{ seat_id: 'b', bid: { price: 24.99, size: 30 }, ask: null, full: 'ask' },
				{ seat_id: 'c', bid: { price: 24.7, size: 5 }, ask: { price: 25.3, size: 5 } },
				{ seat_id: 'd', bid: { price: 24.98, size: 30 }, ask: { price: 25.4, size: 30 } }
			]
		});
		const v = bookView(p, settings, 0, new Map([['d', 'ask']]));
		// The news first: the fresh pull, then the full side, then the far quote.
		expect(v.away.ask.map((c) => [c.seat_id, c.why])).toEqual([
			['d', 'pulled'],
			['b', 'full'],
			['c', 'far']
		]);
		// b still quotes the bid at the touch, so only its ask is away.
		expect(v.away.bid.map((c) => c.seat_id)).toEqual(['c', 'd']);
		expect(v.spreadTicks).toBe(2);
	});
});

describe('the makers board', () => {
	const rows = makerRows(pub, settings, NOW);

	test('in board order, the jump’s worst losses look hit', () => {
		expect(rows.map((r) => r.seat.seat_id)).toEqual(pub.board.map((b) => b.seat_id));
		const tight = rows.find((r) => r.seat.seat_id === 's5')!;
		expect(tight.state).toBe('hit');
		expect(tight.hit).toEqual({ lots: 218, loss: 163.5, big: true });
		// Northern Lights lost 8.25, under a fifth of the worst: hit, but small.
		expect(rows.find((r) => r.seat.seat_id === 's3')?.hit?.big).toBe(false);
	});

	test('the hit wears off; then drain, starve and best show', () => {
		const later = makerRows(pub, settings, NOW + 20_000);
		expect(later.every((r) => r.hit == null)).toBe(true);
		const state = Object.fromEntries(later.map((r) => [r.seat.seat_id, r.state]));
		expect(state.s8).toBe('starving');
		expect(state.s9).toBe('best');
		const drained = makerRows({ ...pub, seats: pub.seats.map((s) => (s.seat_id === 's5' ? { ...s, drain_60: -150 } : s)) }, settings, NOW + 20_000);
		expect(drained.find((r) => r.seat.seat_id === 's5')?.state).toBe('draining');
	});

	test('inventory is a share of the cap, and a finished match has no live states', () => {
		for (const r of rows) expect(Math.abs(r.inv)).toBeLessThanOrEqual(1);
		const done = makerRows({ ...pub, clock: { ...pub.clock, phase: 'over' } }, settings, NOW);
		expect(done.every((r) => r.state === 'steady' || r.state === 'winner' || r.state === 'out')).toBe(true);
	});
});

describe('the charts', () => {
	const series: Record<string, Json[]> = {
		ref: [
			[500, 25, 24.99, 25.01],
			[1000, 25.01, null, 25.02]
		],
		flow: [
			[500, 3, 0, 2, 1],
			[1000, 0, 5, 0, 0],
			[1500, 1, 1, 0, 0]
		],
		scores: [
			[5000, 1.5, -2],
			[10000, 3, -4.25]
		],
		jumps: [[62500, 1, 3.18, 6]]
	};

	test('reference points keep a missing side as null', () => {
		expect(refPoints(series)[1]).toEqual({ t: 1000, ref: 25.01, bid: null, ask: 25.02 });
	});
	test('flow sums into buckets', () => {
		expect(flowBars(series, 1000)).toEqual([
			{ t: 0, buy: 3, sell: 0, bfBuy: 2, bfSell: 1 },
			{ t: 1000, buy: 1, sell: 6, bfBuy: 0, bfSell: 0 }
		]);
		// A series without people's lots takes them from the fills the page has seen.
		const bare = { flow: [[0, 0, 0, 2, 1], [1000, 0, 0, 0, 3]] };
		const seen = [
			{ id: 1, at_ms: 1200, seat_id: 's1', side: 'buy' as const, price: 25.01, size: 4, taker: 'crowd' as const, name: 'ana' },
			{ id: 2, at_ms: 1300, seat_id: 's1', side: 'sell' as const, price: 25.0, size: 2, taker: 'backfill' as const, name: null }
		];
		expect(flowBars(bare, 1000, seen)[1]).toEqual({ t: 1000, buy: 4, sell: 0, bfBuy: 0, bfSell: 3 });
		// A series that has them is not double counted.
		expect(flowBars(series, 1000, seen)[1].buy).toBe(1);
		// About ninety bars, in whole steps.
		expect(bucketFor(480_000, 500)).toBe(5500);
		expect(bucketFor(10_000, 500)).toBe(500);
	});
	test('scores split into one line per seat in seat order', () => {
		const lines = scoreLines(series, ['s1', 's2']);
		expect(lines[1]).toEqual({
			seat_id: 's2',
			points: [
				[5000, -2],
				[10000, -4.25]
			]
		});
	});
	test('jump flags and tip windows', () => {
		expect(jumpFlags(series)).toEqual([{ t: 62500, id: 1, pct: 3.18, tipped: 6 }]);
		const windows = tipWindows(events, null, NOW);
		expect(windows[0].to).toBeGreaterThan(windows[0].from);
		expect(windows[0].id).toBe(1);
		const live = tipWindows([], { id: 4, tipped: 3, pool: 20, jump_in_ms: 5000 }, 1000);
		expect(live).toEqual([{ id: 4, from: 1000, to: 6000, tipped: 3 }]);
	});
	test('the kept tape grows by id and starts again after a seek back', () => {
		const t = (id: number) => ({ id, at_ms: id * 10, seat_id: 's1', side: 'buy' as const, price: 25, size: 1, taker: 'crowd' as const, name: 'a' });
		let kept = mergeTape([], [t(1), t(2)]);
		kept = mergeTape(kept, [t(2), t(3)]);
		expect(kept.map((x) => x.id)).toEqual([1, 2, 3]);
		expect(mergeTape(kept, [t(1)]).map((x) => x.id)).toEqual([1]);
	});
	test('the tape reads newest first and tells backfill from people', () => {
		const lines = tapeLines(pub.tape, NOW, 5);
		expect(lines).toHaveLength(5);
		expect(lines[0].key).toBe(String(pub.tape.at(-1)!.id));
		expect(lines.some((l) => !l.person && l.who === 'backfill')).toBe(true);
	});
});

describe('moments', () => {
	const ctx = { seatName, bytesOf: () => 794, all: events };
	const jump = events.find((e) => e.kind === 'jump')!;

	test('a jump brings its worst pick-off after it, then any pull in time', () => {
		const ms = poMoments(jump, ctx);
		expect(ms[0].title).toBe('PICK +3.2 %');
		expect(ms[0].subtitle).toContain('chidi, hana, sol, 1 more, 2 backfill');
		expect(ms[1].kind).toBe('hit');
		expect(ms[1].subtitle).toBe('Tight sold 218 lots into the jump · −163.50');
		for (const m of ms.slice(2)) expect(m.title).toBe('Pulled in time');
	});

	test('a pick-off event alone makes no banner: the jump carries it', () => {
		expect(poMoments(events.find((e) => e.kind === 'picked_off')!, ctx)).toEqual([]);
	});

	test('pulled in time: the hit side, in the tip window, losing under a fifth of the worst', () => {
		const tip: DocEvent = { id: 1, at_ms: 1000, kind: 'tip_out', text: '', data: { id: 7, tipped: 3, pool: 20, jump_in_ms: 6000 }, seat_id: null, private: false } as DocEvent;
		const pull = (id: number, seat: string, side: string, at: number): DocEvent => ({ id, at_ms: at, kind: 'pulled', text: '', data: { seat_id: seat, side, d_from: 1, d_to: 20 }, seat_id: seat, private: false }) as DocEvent;
		const j: DocEvent = { id: 10, at_ms: 7000, kind: 'jump', text: '', data: { id: 7, pct: 3, from: 25, to: 25.75, tipped_names: [], tipped_take: 10 }, seat_id: null, private: false } as DocEvent;
		const hit = (id: number, seat: string, loss: number): DocEvent => ({ id, at_ms: 7000, kind: 'picked_off', text: '', data: { jump: 7, seat_id: seat, lots: 20, loss }, seat_id: seat, private: false }) as DocEvent;
		const all = [tip, pull(2, 'a', 'ask', 3000), pull(3, 'b', 'bid', 3000), pull(4, 'c', 'ask', 500), pull(5, 'd', 'ask', 4000), j, hit(11, 'x', 100), hit(12, 'd', 30)];
		expect(pulledInTime(j, all).map((p) => [p.seat_id, p.secs])).toEqual([['a', 4]]);
	});

	test('a tip-out banner says how many know, never which way', () => {
		const tip = events.find((e) => e.kind === 'tip_out')!;
		const [m] = poMoments(tip, ctx);
		expect(m.kind).toBe('alert');
		expect(m.subtitle).not.toMatch(/\b(up|down)\b/i);
	});

	test('a burst keeps only the last few', () => {
		expect(freshPoMoments(events, 0, ctx, 2).length).toBeLessThanOrEqual(2);
		expect(freshPoMoments(events, events.at(-1)!.id, ctx)).toEqual([]);
	});

	test('the winner names the model size and the crowd’s best', () => {
		const end = { id: 99, at_ms: 480000, kind: 'stage_ended', text: '', data: { winner: 's9', score: 228.1, people_winner: 'ana' }, seat_id: 's9', private: false } as DocEvent;
		expect(poMoments(end, ctx)[0].subtitle).toBe('Reader on 0.8 KiB · +228.10 · ana tops the crowd');
	});
});

describe('the phone', () => {
	const me = (over: Partial<PoSpectatorMine> = {}): PoSpectatorMine => ({
		kind: 'spectator',
		spectator_id: 'c1',
		name: 'ana',
		cash: 1000,
		position: 0,
		avg_price: null,
		extracted: 0,
		rank: 3,
		of: 30,
		trades: 1,
		cooldown_ms: 0,
		max_buy: 5,
		max_sell: 5,
		buy_at: 25.02,
		sell_at: 24.99,
		tip: null,
		tips: 0,
		kicked: false,
		last: null,
		...over
	});

	test('each button shows the price it gets and why it cannot', () => {
		const b = tradeButtons(me(), pub, 5, 0, true);
		expect(b.buy).toEqual({ qty: 5, price: 25.02, ok: true, why: null });
		expect(tradeButtons(me(), pub, 5, 400, true).sell.why).toBe('cooldown');
		expect(tradeButtons(me({ max_buy: 0, position: 20 }), pub, 5, 0, true).buy.why).toBe('at the cap');
		expect(tradeButtons(me({ max_buy: 2 }), pub, 5, 0, true).buy.qty).toBe(2);
		expect(tradeButtons(me({ buy_at: null }), pub, 5, 0, true).buy.why).toBe('no quote');
		expect(tradeButtons(me(), { ...pub, clock: { ...pub.clock, phase: 'warmup' } }, 5, 0, true).buy.why).toBe('opens soon');
		expect(tradeButtons(me(), pub, 5, 0, false).buy.ok).toBe(false);
		expect(tradeButtons(me(), pub, 5, 0, true).flatten.why).toBe('flat');
	});

	test('the answer in a few words', () => {
		expect(fillWords(5, 5, 25.02)).toBe('filled 5 @ 25.02');
		expect(fillWords(3, 5, 25.01)).toBe('3 of 5 @ 25.01');
		expect(fillWords(0, 5, null)).toBe('nothing filled: the quote moved');
		expect(positionWords(me({ position: 5, avg_price: 24.99 }))).toBe('position +5 @ 24.99');
		expect(positionWords(me({ position: -3, avg_price: null }))).toBe('position −3');
	});

	test('refusals in plain words, with the rules from the settings', () => {
		expect(refusalWords('conflict: cooldown: retry_in_ms 420: one order a person every 1000 ms', settings)).toBe('Too fast: one order every 1 s. Try again in 0.4 s.');
		expect(refusalWords('position_limit: max_qty 2: you may hold at most 20 lots either way', settings)).toBe('You can hold at most 20 lots either way: 2 more this way.');
		expect(refusalWords('bad_qty: An order is 1 to 5 lots', readSettings({ crowd_max_order: 8 }))).toBe('An order is 1 to 8 lots.');
		expect(refusalWords('no_quote: Nobody is quoting a buy', settings)).toMatch(/Nobody is quoting/);
		expect(refusalWords('something else entirely', settings)).toBe('something else entirely');
	});

	test('size chips', () => {
		expect(qtyChips(5)).toEqual([1, 2, 3, 4, 5]);
		expect(qtyChips(20)).toEqual([1, 2, 5, 10, 20]);
		expect(qtyChips(1)).toEqual([1]);
	});
});

describe('the organizer', () => {
	test('the schedule marks done, tipped and next', () => {
		const admin = readAdmin({
			schedule: {
				jumps: [
					{ id: 1, step: 125, pct: 3.18 },
					{ id: 2, step: 238, pct: -4.96 },
					{ id: 3, step: 322, pct: 3.7 }
				],
				herds: []
			},
			tip: { id: 2, direction: 'down', drawn: ['c1', 'bf03'], pool: 40 }
		})!;
		const rows = scheduleRows(admin, 200, settings);
		expect(rows.map((r) => r.state)).toEqual(['done', 'tipped', 'later']);
		expect(rows[1]).toMatchObject({ at_ms: 119_000, tip_at_ms: 107_000 });
		expect(scheduleRows({ ...admin, tip: null }, 200, settings).map((r) => r.state)).toEqual(['done', 'next', 'later']);
	});
});

describe('the entry', () => {
	const spec: EntrySpec = { text: null, options: [], files: [{ slot: 'maker', label: 'Maker model', help: '', max_bytes: 65536, required: true, accept: '.onnx' }], rewrite_between_stages: false, public: false };
	const entry = (check: ModuleEntry['check'], files = [{ slot: 'maker', filename: 'reader.onnx', bytes: 9739, digest: 'ab'.repeat(32) }]): ModuleEntry => ({
		kind: 'module',
		seat_id: 's1',
		stage: 0,
		submitted_at: '2026-12-13T00:00:00Z',
		locked: false,
		digest: 'cd'.repeat(32),
		summary: 'Maker · 9.5 KiB',
		text: null,
		options: {},
		files,
		house_id: null,
		check
	});

	test('passed, with the measurement', () => {
		const v = slotView(spec, entry({ status: 'passed', detail: '9739 bytes · 300 calls answered; slowest 21 µs' }), settings);
		expect(v.state).toBe('passed');
		expect(v.message).toBe('300 calls answered; slowest 21 µs');
		expect(v.cap).toBe(65536);
	});
	test('failed, by name', () => {
		const v = slotView(spec, entry({ status: 'failed', detail: 'not_a_model: not a readable ONNX model' }), settings);
		expect([v.state, v.code, v.message]).toEqual(['failed', 'not_a_model', 'not a readable ONNX model']);
	});
	test('empty and built-in', () => {
		expect(slotView(spec, null, settings).state).toBe('empty');
		expect(slotView(spec, { ...entry({ status: 'passed', detail: null }, []), house_id: 'flow_reader' }, settings).state).toBe('house');
	});
});
