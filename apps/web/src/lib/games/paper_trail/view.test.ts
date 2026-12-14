import { describe, expect, test } from 'bun:test';
import type { DocEvent, Json } from '../../api/types.ts';
import {
	bustAt,
	crossedCells,
	decodeFile,
	flippedCount,
	heldOrder,
	insiderView,
	isBaseline,
	jumpText,
	pct,
	plainLabel,
	positionWords,
	pricePoints,
	prob,
	readerCards,
	readerFile,
	readMine,
	readPublic,
	readSettings,
	revealedOutcomes,
	roundStartedAt,
	refusalWords,
	retryMs,
	revealLines,
	ribbonAt,
	roomRows,
	roundStartMs,
	roundStrip,
	sparkFor,
	tapeLines,
	tokenCards,
	tradeSizes,
	watchedCodes
} from './view.ts';

const PRIOR: [number, number] = [2 / 3, 1 / 18];
const flat = (): number[][] => Array.from({ length: 6 }, () => [PRIOR[0], ...Array(6).fill(PRIOR[1])]);
const TICKERS = ['HALO', 'MRSH', 'KITE', 'PLUM', 'VOLT', 'ORCA'];
const MENU = [
	{ event: 'ipo_filing', label: 'IPO filing', jump_pct: 15 },
	{ event: 'product_launch', label: 'Product launch', jump_pct: 10 },
	{ event: 'earnings_beat', label: 'Leaked earnings: beat', jump_pct: 8 },
	{ event: 'earnings_miss', label: 'Leaked earnings: miss', jump_pct: -12 },
	{ event: 'merger', label: 'Merger', jump_pct: 20 },
	{ event: 'recall', label: 'Product recall', jump_pct: -15 }
];

function doc(over: Record<string, unknown> = {}): Json {
	const pooled = flat();
	pooled[5][5] = 0.2;
	return {
		clock: { phase: 'trading', label: 'Round 2 of 6 · trading', ends_in_ms: 100_000, stage_ends_in_ms: 900_000 },
		board: [
			{ seat_id: 's1', rank: 1, value: 120, label: '120', delta: 80, status: 'in' },
			{ seat_id: 's2', rank: 2, value: 0, label: '0', delta: 0, status: 'in' }
		],
		round: 2,
		rounds: 6,
		prior: PRIOR,
		menu: MENU,
		companies: TICKERS.map((t, i) => ({ ticker: t, name: `${t} Co`, price: 100 + i, open: 100, change_pct: i, volume: 10, story: null })),
		insiders: { count: 3, chosen: 2, busted: 0 },
		threshold: 0.14,
		hold_ms: 5000,
		pooled,
		hot: [{ company: 5, outcome: 5, pooled: 0.2, over_ms: 2000 }],
		seats: [
			{ seat_id: 's1', name: 'Whale', entry: 'Reader', digest: 'd', bytes: 5000, heat: pooled, file: '', status: 'ok', faults: { late: 0, invalid: 0, failed: 0 }, score: 120, round_scores: [40, 80] },
			{ seat_id: 's2', name: 'Prior', entry: 'House: Prior', digest: 'e', bytes: 1247, heat: flat(), file: '', status: 'ok', faults: { late: 0, invalid: 0, failed: 0 }, score: 0, round_scores: [0, 0] }
		],
		tape: [
			{ id: 1, at_ms: 61_000, kind: 'order', company: 5, side: 'buy', price: 240.5, size: 50, trader: '#0412', counter: null, filled: 1 },
			{ id: 2, at_ms: 61_000, kind: 'fill', company: 5, side: 'buy', price: 240.4, size: 50, trader: '#0412', counter: 'house', filled: null },
			{ id: 3, at_ms: 62_000, kind: 'fill', company: 5, side: 'sell', price: 240.1, size: 5, trader: '#2207', counter: 'house', filled: null },
			{ id: 4, at_ms: 62_500, kind: 'fill', company: 0, side: 'buy', price: 48, size: 20, trader: '#3000', counter: 'house', filled: null }
		],
		crowd: { real: 38, real_active: 30, backfill: 62, pot: 0, people: [{ rank: 1, name: 'tidepool', equity: 11204, profit: 1204 }] },
		reveal: null,
		...over
	};
}

describe('reading', () => {
	test('an empty document reads with safe defaults', () => {
		const p = readPublic(null);
		expect(p.clock.phase).toBe('warmup');
		expect(p.companies).toEqual([]);
		expect(p.reveal).toBeNull();
		expect(p.sizes).toBeNull();
		expect(tradeSizes(p)).toEqual([5, 20, 50]);
	});
	test('the document reads its rules: the line, the hold and the menu', () => {
		const p = readPublic(doc());
		expect(p.threshold).toBe(0.14);
		expect(p.hold_ms).toBe(5000);
		expect(p.menu.map((m) => m.jump_pct)).toEqual([15, 10, 8, -12, 20, -15]);
	});
	test('sizes carried by the document win over the default', () => {
		expect(tradeSizes(readPublic(doc({ sizes: [1, 2] })))).toEqual([1, 2]);
	});
	test('a spectator part and a seat part are told apart', () => {
		const me = readMine({ spectator_id: 'c1', name: 'Ada', trader: '#0412', cash: 9000, equity: 9100, profit: -900, rank: 3, positions: [], max_lots: [400], taps_left: 5, eligible_next: true, opted_out: false, insider_rounds: [], insider: null });
		expect(me?.kind).toBe('spectator');
		const seat = readMine({ seat_id: 's1', timing: { calls: 4, max_micros: 90, mean_micros: 40 }, last: { tick: 3, chunks: 1, rows: 12, dropped: 0, status: 'ok', micros: 40 } });
		expect(seat?.kind).toBe('seat');
		expect(readMine(null)).toBeNull();
	});
	test('settings fall back to the show preset', () => {
		expect(readSettings({ trading_s: 120 }).trading_ms).toBe(120_000);
		expect(readSettings(null).reveal_ms).toBe(20_000);
	});
});

describe('words', () => {
	test('signs use a real minus and whole percents', () => {
		expect(jumpText(-12)).toBe('−12 %');
		expect(jumpText(20)).toBe('+20 %');
		expect(pct(-0.04)).toBe('0.0 %');
		expect(pct(2.13)).toBe('+2.1 %');
		expect(prob(0.137)).toBe('14 %');
		expect(prob(0.004)).toBe('<1 %');
		expect(positionWords(-20, 98.1)).toBe('Short 20 at 98.10');
		expect(positionWords(0, null)).toBe('Flat');
	});
	test('a reveal row drops the menu label’s asides', () => {
		expect(plainLabel('Merger (it is the target)')).toBe('Merger');
		expect(plainLabel('Leaked earnings: miss')).toBe('Earnings: miss');
		expect(plainLabel('IPO filing')).toBe('IPO filing');
	});
	test('refusals read in plain words, keeping the cap and the wait', () => {
		expect(refusalWords('over_cap: Over your cap in ORCA: at most 83 lots.')).toBe('Over your cap in ORCA: at most 83 lots.');
		expect(refusalWords('rate_limited: 6 orders per 10 s: try again in 2.3 s')).toBe('6 orders per 10 s: try again in 2.3 s.');
		expect(refusalWords('market_closed: The markets are closed')).toContain('closed');
		expect(retryMs('rate_limited: 6 orders per 10 s: try again in 2.3 s')).toBe(2300);
		expect(retryMs('flat: nothing')).toBeNull();
	});
});

describe('the room', () => {
	test('a hot cell glows with its hold; nothing is marked true before a flip', () => {
		const p = readPublic(doc());
		const rows = roomRows(p, 0, new Set(), 500);
		const cell = rows[5].cells[5];
		expect(cell.state).toBe('hot');
		expect(cell.overMs).toBe(2500);
		expect(cell.holdShare).toBeCloseTo(0.5);
		expect(rows.every((r) => r.truth === null && r.cells.every((c) => c.state !== 'true'))).toBe(true);
	});
	test('a reveal in the document still marks nothing true until its company flips', () => {
		const reveal = { round: 2, outcomes: ['merger', 'none', 'none', 'none', 'none', 'recall'], jumps: [], fair_end: [], closes: [], insiders: [], scores: {}, pot_paid: { each: 0, to: 0 } };
		const p = readPublic(doc({ clock: { phase: 'reveal', label: '', ends_in_ms: 10_000, stage_ends_in_ms: null }, reveal }));
		const none = roomRows(p, 0);
		expect(none.some((r) => r.cells.some((c) => c.state === 'true'))).toBe(false);
		const one = roomRows(p, 1);
		expect(one[0].truth).toBe('merger');
		expect(one[0].cells[5].state).toBe('true');
		expect(one[5].truth).toBeNull();
		expect(one[5].cells[6].state).not.toBe('true');
	});
	test('a flipped cell the room crossed wrongly is a false alarm', () => {
		const reveal = { round: 2, outcomes: ['none', 'none', 'none', 'none', 'none', 'recall'], jumps: [], fair_end: [], closes: [], insiders: [], scores: {}, pot_paid: { each: 0, to: 0 } };
		const p = readPublic(doc({ clock: { phase: 'break', label: '', ends_in_ms: 10_000, stage_ends_in_ms: null }, reveal }));
		const rows = roomRows(p, 6, new Set(['5:5']));
		expect(rows[5].cells[5].state).toBe('false-alarm');
		expect(rows[5].cells[6].state).toBe('true');
	});
	test('a broken story strikes its company with its event', () => {
		const d = doc() as { [k: string]: Json };
		const companies = (d.companies as { [k: string]: Json }[]).map((c, i) => (i === 5 ? { ...c, story: { event: 'merger', jump_pct: 20, at_ms: 5 } } : c));
		const rows = roomRows(readPublic({ ...d, companies }), 0);
		expect(rows[5].story).toEqual({ event: 'merger', jumpPct: 20 });
		expect(rows[5].cells[5].state).toBe('broken');
	});
	test('the reveal turns companies over one at a time, all by the break', () => {
		expect(flippedCount('trading', 5000, 20_000, 6)).toBe(0);
		expect(flippedCount('reveal', 0, 20_000, 6)).toBe(1);
		expect(flippedCount('reveal', 5000, 20_000, 6)).toBe(3);
		expect(flippedCount('reveal', 19_000, 20_000, 6)).toBe(6);
		expect(flippedCount('break', 0, 20_000, 6)).toBe(6);
	});
	test('once the match is over the last round’s truth comes from its reveal event', () => {
		const ev = (kind: string, data: Json): DocEvent => ({ id: 1, at_ms: 430_005, kind, text: '', seat_id: null, data, private: false });
		const events = [ev('round_started', { round: 3 }), ev('reveal', { round: 3, outcomes: ['none', 'none', 'none', 'ipo_filing', 'merger', 'none'] })];
		const outcomes = revealedOutcomes(events, 3);
		expect(outcomes?.[4]).toBe('merger');
		expect(revealedOutcomes(events, 2)).toBeNull();
		expect(roundStartedAt(events, 3)).toBe(430_005);
		const p = readPublic(doc({ clock: { phase: 'over', label: 'Over', ends_in_ms: null, stage_ends_in_ms: null }, round: 3 }));
		const rows = roomRows(p, 6, new Set(), 0, outcomes);
		expect(rows[4].cells[5].state).toBe('true');
		expect(rows[0].cells[0].state).toBe('true');
	});
	test('crossed cells are this round’s line_crossed events', () => {
		const ev = (at: number, company: number, outcome: string): DocEvent => ({ id: at, at_ms: at, kind: 'line_crossed', text: '', seat_id: null, data: { company, outcome, pooled: 0.2 }, private: false });
		expect([...crossedCells([ev(10, 1, 'merger'), ev(200, 5, 'recall')], 100)]).toEqual(['5:6']);
	});
});

describe('the readers', () => {
	test('cards come in rank order with the top suspicion and the baseline marked', () => {
		const cards = readerCards(readPublic(doc()));
		expect(cards.map((c) => c.seat_id)).toEqual(['s1', 's2']);
		expect(cards[0].top).toEqual({ company: 5, outcome: 5, p: 0.2 });
		expect(cards[0].crying).toBe(1);
		expect(cards[0].baseline).toBe(false);
		expect(cards[1].baseline).toBe(true);
	});
	test('in the warm-up nobody is called the baseline yet', () => {
		const p = readPublic(doc({ clock: { phase: 'warmup', label: '', ends_in_ms: 1, stage_ends_in_ms: 1 } }));
		const seat = { ...p.seats[1], round_scores: [] };
		expect(isBaseline(seat, p)).toBe(false);
	});
	test('at a reveal the card holds the score it had going in', () => {
		const reveal = { round: 2, outcomes: [], jumps: [], fair_end: [], closes: [], insiders: [], scores: {}, pot_paid: { each: 0, to: 0 } };
		const cards = readerCards(readPublic(doc({ reveal })));
		expect(cards[0].before).toBe(40);
		const held = heldOrder([{ ...cards[0], before: -5 }, cards[1]]);
		expect(held.map((c) => [c.seat_id, c.rank])).toEqual([['s2', 1], ['s1', 2]]);
	});
});

describe('the market and the tape', () => {
	test('a sparkline takes the round’s prices and ends on the price now', () => {
		const pts = pricePoints({ prices: [[0, 1, 2, 3, 4, 5, 6], [1000, 2, 2, 3, 4, 5, 6], [2000, 3, 2, 3, 4, 5, 6]] });
		expect(sparkFor(pts, 0, 1000, 4)).toEqual([2, 3, 4]);
	});
	test('the codes trading the suspected cell’s way are watched and picked out', () => {
		const p = readPublic(doc());
		expect(watchedCodes(p)).toEqual(['#0412']);
		const lines = tapeLines(p, ['#0412'], 60_000);
		expect(lines[0].id).toBe(4);
		expect(lines.find((l) => l.id === 2)?.watched).toBe(true);
		expect(lines.find((l) => l.id === 2)?.time).toBe('0:01');
	});
	test('the round strip fills the round being played', () => {
		const strip = roundStrip(readPublic(doc()), 0.5);
		expect(strip.map((s) => s.state)).toEqual(['done', 'done', 'now', 'later', 'later', 'later', 'later']);
		expect(strip[2].fill).toBe(0.5);
	});
	test('the round started where the clock says', () => {
		const p = readPublic(doc());
		expect(roundStartMs(p, readSettings({ trading_s: 540 }), 600_000)).toBe(600_000 - 440_000);
	});
});

describe('moments', () => {
	const ev = (id: number, at: number, kind: string, data: Json = {}): DocEvent => ({ id, at_ms: at, kind, text: kind, seat_id: null, data, private: false });
	test('the ribbon on air is the newest event inside its hold', () => {
		const p = readPublic(doc());
		const events = [ev(1, 1000, 'round_started', { round: 2, insiders: 3 }), ev(2, 3000, 'line_crossed', { company: 5, outcome: 'merger', pooled: 0.2 })];
		expect(ribbonAt(events, p, 2000)?.title).toBe('Round 2');
		expect(ribbonAt(events, p, 2000)?.text).toBe('Three insiders drawn. Nobody knows who.');
		expect(ribbonAt(events, p, 4000)?.text).toContain('ORCA · Merger at 20 %');
		expect(ribbonAt(events, p, 60_000)).toBeNull();
	});
	test('a delayed kind waits its turn', () => {
		const p = readPublic(doc());
		const events = [ev(1, 1000, 'pot_paid', { pot: 100, each: 10, to: 10 })];
		expect(ribbonAt(events, p, 2000, { pot_paid: 5000 })).toBeNull();
		expect(ribbonAt(events, p, 7000, { pot_paid: 5000 })?.tone).toBe('pot');
	});
	test('BUSTED holds the screen with the price before and the jump', () => {
		const p = readPublic(doc());
		p.companies[5].price = 240.5;
		const pts = pricePoints({ prices: [[9000, 1, 1, 1, 1, 1, 240]] });
		const b = bustAt([ev(7, 10_000, 'busted', { company: 5, event: 'merger', jump_pct: 20, pooled: 0.21 })], p, 11_000, pts);
		expect(b?.ticker).toBe('ORCA');
		expect(b?.from).toBe(240);
		// The price has not moved yet: the jump is worked out and marked so.
		expect(b?.to).toBe(288);
		expect(b?.expected).toBe(true);
		p.companies[5].price = 287;
		const moved = bustAt([ev(7, 10_000, 'busted', { company: 5, event: 'merger', jump_pct: 20 })], p, 11_000, pts);
		expect(moved?.to).toBe(287);
		expect(moved?.expected).toBe(false);
		expect(bustAt([ev(7, 10_000, 'busted', {})], p, 30_000, pts)).toBeNull();
	});
});

describe('the phone', () => {
	const mine = (insider: Json) =>
		readMine({
			spectator_id: 'c1', name: 'Ada', trader: '#0412', cash: 9000, equity: 9100, profit: -900, rank: 3,
			positions: [{ company: 5, size: 20, avg_price: 240.62, pnl: 9.6 }], max_lots: [400, 270, 200, 160, 125, 83],
			taps_left: 5, eligible_next: true, opted_out: false, insider_rounds: [2], insider
		});
	test('token cards carry the position and the room left under the cap', () => {
		const me = mine(null);
		const cards = tokenCards(readPublic(doc()), me?.kind === 'spectator' ? me : null);
		expect(cards[5].size).toBe(20);
		expect(cards[5].roomBuy).toBe(63);
		expect(cards[5].roomSell).toBe(103);
	});
	test('nobody who is not an insider gets an insider screen', () => {
		const me = mine(null);
		expect(insiderView(me?.kind === 'spectator' ? me : null, readPublic(doc()))).toBeNull();
		expect(insiderView(null, readPublic(doc()))).toBeNull();
	});
	test('the insider picks, then sees the danger in amber and red', () => {
		const p = readPublic(doc());
		const pick = mine({ round: 2, slot: 1, shortlist: [4, 5], choose_ends_in_ms: 14_000, choice: null, danger: null, round_pnl: 0, at_risk: 0, busted: false, forfeit: null });
		expect(insiderView(pick?.kind === 'spectator' ? pick : null, p)?.stage).toBe('pick');
		const choice = { company: 5, event: 'merger', jump_pct: 20, by: 'person', commitment: 'x' };
		const amber = mine({ round: 2, slot: 1, shortlist: [4, 5], choose_ends_in_ms: null, choice, danger: { pooled: 0.11, threshold: 0.14, over_ms: 0, bust_in_ms: null, by_seat: { s1: 0.2, s2: 0.05 } }, round_pnl: 500, at_risk: 500, busted: false, forfeit: null });
		const a = insiderView(amber?.kind === 'spectator' ? amber : null, p);
		expect(a?.stage).toBe('secret');
		expect(a?.level).toBe('amber');
		expect(a?.side).toBe('buy');
		expect(a?.bySeat[0]).toEqual({ seat_id: 's1', p: 0.2 });
		const red = mine({ round: 2, slot: 1, shortlist: [4, 5], choose_ends_in_ms: null, choice, danger: { pooled: 0.15, threshold: 0.14, over_ms: 2000, bust_in_ms: 3000, by_seat: {} }, round_pnl: 500, at_risk: 500, busted: false, forfeit: null });
		const r = insiderView(red?.kind === 'spectator' ? red : null, p);
		expect(r?.level).toBe('red');
		expect(r?.bustInMs).toBe(3000);
	});
	test('after a bust or a clean reveal it says what happened', () => {
		const choice = { company: 5, event: 'recall', jump_pct: -15, by: 'auto', commitment: 'x' };
		const busted = mine({ round: 2, slot: 1, shortlist: [4, 5], choose_ends_in_ms: null, choice, danger: null, round_pnl: 300, at_risk: 300, busted: true, forfeit: null });
		const b = insiderView(busted?.kind === 'spectator' ? busted : null, readPublic(doc()));
		expect(b?.stage).toBe('busted');
		expect(b?.side).toBe('sell');
		const clean = mine({ round: 2, slot: 1, shortlist: [4, 5], choose_ends_in_ms: null, choice, danger: null, round_pnl: 300, at_risk: 300, busted: false, forfeit: 0 });
		const c = insiderView(clean?.kind === 'spectator' ? clean : null, readPublic(doc({ clock: { phase: 'break', label: '', ends_in_ms: 1, stage_ends_in_ms: 1 } })));
		expect(c?.stage).toBe('clean');
	});
});

describe('files', () => {
	test('a case file decodes to 256 little-endian floats', () => {
		const buf = new ArrayBuffer(1024);
		const view = new DataView(buf);
		view.setFloat32(0, 0.5, true);
		view.setFloat32(255 * 4, -2, true);
		const b64 = btoa(String.fromCharCode(...new Uint8Array(buf)));
		const v = decodeFile(b64);
		expect(v.length).toBe(256);
		expect(v[0]).toBe(0.5);
		expect(v[255]).toBe(-2);
		expect(decodeFile('AAAA')).toEqual([]);
	});
	test('a built-in reader’s size comes from its check', () => {
		expect(readerFile({ files: [], house_id: 'prior', digest: 'd', check: { status: 'passed', detail: '1247 bytes · 300 calls' } })?.bytes).toBe(1247);
		expect(readerFile({ files: [{ slot: 'reader', filename: 'a.onnx', bytes: 9, digest: 'x' }], house_id: null, digest: 'd', check: { status: 'passed', detail: null } })?.filename).toBe('a.onnx');
	});
	test('reveal lines name each company’s insider and outcome', () => {
		const reveal = {
			round: 2, outcomes: ['merger', 'none', 'none', 'none', 'none', 'none'], jumps: [0.2], fair_end: [50], closes: [60],
			insiders: [{ slot: 1, trader: '#0412', kind: 'person', company: 0, event: 'merger', by: 'person', profit: 900, busted: false, forfeit: 0 }],
			scores: {}, pot_paid: { each: 0, to: 0 }
		};
		const lines = revealLines(readPublic(doc({ reveal })), 1);
		expect(lines[0]).toMatchObject({ flipped: true, label: 'Merger', jumpPct: 20, close: 60, insider: { trader: '#0412', profit: 900 } });
		expect(lines[1].flipped).toBe(false);
	});
});
