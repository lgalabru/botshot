import { describe, expect, test } from 'bun:test';
import type { DocEvent, Json } from '../../api/types.ts';
import {
	bigThinkState,
	BIG_THINK_GAP_MS,
	burnMoment,
	burnMoments,
	callCosts,
	callDots,
	credits,
	danger,
	dryInMs,
	dryText,
	finalRows,
	fuel,
	levelClock,
	newsMarkers,
	newsState,
	optionRows,
	pct,
	policyWords,
	priceLadder,
	railEvents,
	readAdmin,
	readMine,
	readPublic,
	readSettings,
	readSummary,
	readsTable,
	recentSettles,
	seatRows,
	quoted,
	signedCredits
} from './view.ts';

const agent = (seat_id: string, over: Record<string, Json> = {}): Json => ({
	seat_id,
	name: seat_id.toUpperCase(),
	status: 'in',
	wallet: 8000,
	reserved: 0,
	trading_pnl: 0,
	spent_thinking: 0,
	spent_desk: 0,
	burn_per_min: 60,
	positions: { ARC: 0, BEL: 0, CYN: 0 },
	calls: { small: 0, medium: 0, large: 0 },
	thinking: null,
	...over
});

const PUB: Json = {
	clock: { phase: 'trading', label: 'Level 2', ends_in_ms: 150_000 },
	board: [
		{ seat_id: 's2', rank: 1, value: 9000, status: 'in' },
		{ seat_id: 's1', rank: 2, value: 8000, status: 'in' },
		{ seat_id: 's3', rank: 3, value: 0, status: 'out' }
	],
	level: { n: 2, multiplier: 2, next_at_ms: 600_000 },
	prices: { small: { in: 4, out: 12 } },
	desk_fee_per_s: 1,
	tokens: [{ sym: 'ARC', mark: 101.5 }, { sym: 'ZZZ', mark: 1 }],
	news: [{ id: 'n1', sym: 'BEL', at_ms: 1000, headline: 'h', body: 'b', landed: null }],
	agents: [
		agent('s1', { calls: { small: 3, medium: 1, large: 0 }, trading_pnl: 300, spent_thinking: 500 }),
		agent('s2', { wallet: 9000, burn_per_min: 0, thinking: { call_id: 'c9', tier: 'large', trigger: 'news', started_ms: 40_000, reserved: 900 }, reserved: 900 }),
		agent('s3', { status: 'out', wallet: 0, out_at_ms: 30_000 })
	],
	big_think: { call_id: 'c9', seat_id: 's2', tier: 'large', reserved: 900, share: 0.25, charge: null, verdict: 'pending' }
};

const SETTINGS = readSettings({ start_wallet: 10_000, duration_s: 1800, level_s: 300, verdict_s: 60, news_delay_s: 3, news_land_s: 8, desk_fee: 0.5 });

const ev = (id: number, at_ms: number, kind: string, data: Json = null, seat_id: string | null = null, text = ''): DocEvent => ({ id, at_ms, kind, text, seat_id, data, private: false });

describe('reading the document', () => {
	test('public part, with defaults and junk dropped', () => {
		const p = readPublic(PUB);
		expect(p.board.map((r) => r.seat_id)).toEqual(['s2', 's1', 's3']);
		expect(p.tokens.map((t) => t.sym)).toEqual(['ARC']);
		expect(p.prices.medium).toEqual({ in: 0, out: 0 });
		expect(p.agents[1].thinking?.tier).toBe('large');
		expect(p.big_think?.share).toBe(0.25);
		expect(readPublic(null).level).toEqual({ n: 1, multiplier: 1, next_at_ms: null });
	});

	test("a seat's part only when there is one", () => {
		expect(readMine(null)).toBeNull();
		expect(readMine({ last_call: null })).toBeNull();
		const m = readMine({ brief: 'go', options: { context: 'lean', large_floor: 3000, bad: [] }, last_call: { call_id: 'c1', tier: 'medium', charge: 12.5 } });
		expect(m?.options).toEqual({ context: 'lean', large_floor: 3000 });
		expect(m?.last_call?.tier).toBe('medium');
	});

	test('admin part, with the news queue in time order', () => {
		expect(readAdmin({})).toBeNull();
		const a = readAdmin({ ledger: { total: 5, conserved: true }, news_queue: [{ id: 'b', sym: 'ARC', at_ms: 9 }, { id: 'a', sym: 'CYN', at_ms: 2 }] });
		expect(a?.news_queue.map((q) => q.id)).toEqual(['a', 'b']);
		expect(a?.ledger.conserved).toBe(true);
	});

	test('settings in milliseconds, with the game defaults', () => {
		expect(SETTINGS.level_ms).toBe(300_000);
		expect(readSettings(null).start_wallet).toBe(10_000);
	});
});

describe('words and numbers', () => {
	test('credits use a real minus sign and separators', () => {
		expect(credits(-1074.4)).toBe('−1,074');
		expect(signedCredits(956)).toBe('+956');
		expect(signedCredits(0)).toBe('0');
		expect(pct(-5)).toBe('−5.0%');
		expect(pct(4)).toBe('+4.0%');
	});
	test('a meaning is quoted once', () => {
		expect(quoted('"Stabilising" means still falling.')).toBe('"Stabilising" means still falling.');
		expect(quoted('Far smaller than feared.')).toBe('“Far smaller than feared.”');
	});
	test('dry text', () => {
		expect(dryText(null)).toBe('—');
		expect(dryText(42_500)).toBe('0:42');
		expect(dryText(700_000)).toBe('10 min +');
	});
});

describe('the level clock', () => {
	test('counts to the next level and doubles', () => {
		const c = levelClock(readPublic(PUB), SETTINGS);
		expect(c).toMatchObject({ n: 2, mult: 2, nextMult: 4, nextInMs: 150_000, deskFee: 1, nextDeskFee: 2 });
		expect(c.progress).toBeCloseTo(0.5);
	});
	test('stops when the match is over', () => {
		const c = levelClock(readPublic({ ...(PUB as object), clock: { phase: 'over' } }), SETTINGS);
		expect(c.nextMult).toBeNull();
		expect(c.progress).toBe(1);
	});
});

describe('wallets', () => {
	test('fuel is clamped', () => {
		expect(fuel(12_000, 10_000)).toBe(1);
		expect(fuel(-5, 10_000)).toBe(0);
	});
	test('dry time', () => {
		expect(dryInMs(600, 60)).toBe(600_000);
		expect(dryInMs(600, 0)).toBeNull();
		expect(dryInMs(0, 10)).toBe(0);
	});
	test('danger from fuel or from burn', () => {
		expect(danger({ status: 'in', wallet: 5000, burn_per_min: 10 }, 10_000)).toBe('ok');
		expect(danger({ status: 'in', wallet: 5000, burn_per_min: 5000 }, 10_000)).toBe('low');
		expect(danger({ status: 'in', wallet: 900, burn_per_min: 0 }, 10_000)).toBe('critical');
		expect(danger({ status: 'out', wallet: 0, burn_per_min: 0 }, 10_000)).toBe('out');
	});
	test('the newest settled call per seat, inside the window', () => {
		const events = [
			ev(1, 1000, 'decision', { tier: 'small', charge: 3 }, 's1'),
			ev(2, 9000, 'decision', { tier: 'medium', charge: 40 }, 's1'),
			ev(3, 9500, 'call_wasted', { tier: 'large', charge: 90, status: 'late' }, 's2'),
			ev(4, 9600, 'think_started', null, 's3')
		];
		const m = recentSettles(events, 10_000);
		expect(m.get('s1')).toMatchObject({ event_id: 2, tier: 'medium', charge: 40, status: 'ok' });
		expect(m.get('s2')?.status).toBe('late');
		expect(m.has('s3')).toBe(false);
	});
	test('rows in board order, with the usual tier and the thinking time', () => {
		const rows = seatRows(readPublic(PUB), SETTINGS, 43_000, []);
		expect(rows.map((r) => r.agent.seat_id)).toEqual(['s2', 's1', 's3']);
		expect(rows[0]).toMatchObject({ thinkingFor: 3, held: 0.09, dryInMs: null, usualTier: null });
		expect(rows[1]).toMatchObject({ usualTier: 'small', net: -200 });
		expect(rows[2].danger).toBe('out');
	});
});

describe('news', () => {
	const item = readPublic(PUB).news[0];
	test('waits, moves, lands', () => {
		expect(newsState(item, 2000, SETTINGS)).toEqual({ state: 'waiting', inMs: 2000 });
		expect(newsState(item, 6000, SETTINGS)).toEqual({ state: 'moving', inMs: 6000 });
		expect(newsState({ ...item, landed: { impact_pct: 3, meaning: '', class: 'plain' } }, 6000, SETTINGS).state).toBe('landed');
	});
	test('markers carry the move once it lands', () => {
		const m = newsMarkers([ev(1, 1000, 'news', { news_id: 'n1', sym: 'BEL' }), ev(2, 12_000, 'news_landed', { news_id: 'n1', sym: 'BEL', impact_pct: -6, class: 'misleading' }), ev(3, 13_000, 'news', { news_id: 'n2', sym: 'ARC' })]);
		expect(m).toEqual([
			{ x: 1000, sym: 'BEL', impact: -6, cls: 'misleading' },
			{ x: 13_000, sym: 'ARC', impact: null, cls: null }
		]);
	});
});

test('call dots skip malformed points', () => {
	expect(callDots({ calls: [[5, 's1', 'large', 80, 'late'], [6, 7], 'x'] })).toEqual([{ t: 5, seat_id: 's1', tier: 'large', charge: 80, status: 'late' }]);
});

describe('banners', () => {
	const name = (id: string | null) => (id ? id.toUpperCase() : '');
	const ctx = { seatName: name, seats: 4, outBefore: 0 };

	test('a level up', () => {
		expect(burnMoment(ev(1, 0, 'level_up', { level: 3, multiplier: 4 }), ctx)).toMatchObject({ kind: 'level', title: 'Level 3 · ×4' });
	});
	test('only news worth a banner gets one', () => {
		expect(burnMoment(ev(1, 0, 'news_landed', { sym: 'ARC', class: 'plain', impact_pct: 2 }), ctx)).toBeNull();
		expect(burnMoment(ev(1, 0, 'news_landed', { sym: 'ARC', class: 'misleading', impact_pct: 2, meaning: 'm' }), ctx)?.title).toBe('ARC +2.0%');
		expect(burnMoment(ev(1, 0, 'news_landed', { sym: 'ARC', class: 'plain', impact_pct: -5 }), ctx)?.kind).toBe('news');
	});
	test('an elimination counts who is left', () => {
		const m = burnMoment(ev(1, 0, 'eliminated', null, 's1', 'S1 is out at level 3.'), { ...ctx, outBefore: 1 });
		expect(m?.subtitle).toBe('S1 · out at level 3 · two agents left');
	});
	test('the winner', () => {
		expect(burnMoment(ev(1, 0, 'stage_ended', { winner_seat_id: 's2', end: 'bell' }), ctx)?.subtitle).toBe('S2 · richest at the bell');
		expect(burnMoment(ev(1, 0, 'stage_ended', {}), ctx)).toBeNull();
	});
	test('big thinks are throttled, and only paid-off verdicts show', () => {
		const events = [
			ev(1, 10_000, 'big_think', { share: 0.2, tier: 'large' }, 's1'),
			ev(2, 12_000, 'big_think', { share: 0.9, tier: 'large' }, 's2'),
			ev(3, 10_000 + BIG_THINK_GAP_MS, 'big_think', { share: 0.6, tier: 'large' }, 's3'),
			ev(4, 40_000, 'big_think', { share: 0.3, tier: 'large' }, 's4'),
			ev(5, 50_000, 'big_think_verdict', { verdict: 'did_not' }, 's1'),
			ev(6, 51_000, 'big_think_verdict', { verdict: 'paid_off', pnl: 400, charge: 90 }, 's3')
		];
		const all = burnMoments(events, 0, name, 4, 10);
		expect(all.map((m) => m.id)).toEqual(['burn-1', 'burn-3', 'burn-6']);
		expect(burnMoments(events, 3, name, 4, 10).map((m) => m.id)).toEqual(['burn-6']);
		expect(burnMoments(events, 0, name, 4, 2).map((m) => m.id)).toEqual(['burn-3', 'burn-6']);
	});
	test('the rail leaves out call starts', () => {
		expect(railEvents([ev(1, 0, 'think_started'), ev(2, 0, 'decision')]).map((e) => e.id)).toEqual([2]);
	});
});

describe('the big think card', () => {
	const big = readPublic(PUB).big_think;
	test('thinking, then waiting for the verdict, then judged', () => {
		const started = [ev(1, 40_000, 'big_think', { call_id: 'c9' })];
		expect(bigThinkState(big, started, 41_000, SETTINGS)?.phase).toBe('thinking');
		const answered = [...started, ev(2, 45_000, 'decision', { call_id: 'c9' })];
		expect(bigThinkState(big, answered, 50_000, SETTINGS)).toMatchObject({ phase: 'waiting', verdictInMs: 55_000, at_ms: 40_000 });
		const judged = [...answered, ev(3, 105_000, 'big_think_verdict', { call_id: 'c9', pnl: -20 })];
		expect(bigThinkState(big && { ...big, verdict: 'did_not' }, judged, 106_000, SETTINGS)).toMatchObject({ phase: 'did_not', pnl: -20 });
		expect(bigThinkState(null, [], 0, SETTINGS)).toBeNull();
	});
});

describe('the finish and the results', () => {
	test('final rows follow the board', () => {
		const rows = finalRows(readPublic(PUB));
		expect(rows.map((r) => [r.seat_id, r.wallet])).toEqual([['s2', 9000], ['s1', 8000], ['s3', 0]]);
		expect(rows[2].out_at_ms).toBe(30_000);
	});
	test('the reads table fills every class and tier', () => {
		const s = readSummary({ end: 'last_running', reads: { misleading: { large: { right: 3, total: 4 } } }, news: [{ id: 'n', sym: 'CYN', class: 'plain', impact_pct: 1 }] });
		expect(s.news).toHaveLength(1);
		const t = readsTable(s.reads);
		expect(t.map((r) => r.cls)).toEqual(['plain', 'hedged', 'misleading', 'numeric']);
		const mis = t[2].cells;
		expect(mis.find((c) => c.tier === 'large')?.share).toBe(0.75);
		expect(mis.find((c) => c.tier === 'small')?.share).toBeNull();
	});
	test('options as label and value', () => {
		expect(optionRows({ large_floor: 3000, move_trigger: '2', routine_every: 'off' })).toEqual([
			{ label: 'Routine', value: 'off' },
			{ label: 'Move trigger', value: '2% in 10 s' },
			{ label: 'Large floor', value: '3,000' }
		]);
	});
});

describe('the lobby and the entry', () => {
	test('the ladder doubles each level and adds up the idle cost', () => {
		const rows = priceLadder({ duration_s: 1500, level_s: 600, desk_fee: 0.5 });
		expect(rows.map((r) => r.mult)).toEqual([1, 2, 4]);
		expect(rows.map((r) => r.idleTotal)).toEqual([300, 900, 1500]);
		expect(rows[0].largeAnswer).toBe(225);
	});
	test('the policy in words', () => {
		const w = policyWords({ routine_every: '30s', routine_tier: 'small', news_tier: 'ignore', move_trigger: '4', move_tier: 'large', context: 'lean', large_floor: 0 });
		expect(w).toEqual([
			'Ignores the news.',
			'When a token moves 4% in 10 s, asks a large model.',
			'Otherwise asks a small model 30 s after its last call ends.',
			'Sends lean context: up to 3 KB a call.'
		]);
		expect(policyWords({ routine_every: 'off', large_floor: 3000 })).toContain('Below 3,000 credits, a large call is made as medium.');
	});
	test('the worst cost of a call rises with the tier and the level', () => {
		const c = callCosts({ duration_s: 1200, level_s: 600 }, 'lean');
		expect(c.map((x) => x.tier)).toEqual(['small', 'medium', 'large']);
		// Small at level 1: (4,500 bytes × 2 + 300 × 6) / 1,000.
		expect(c[0].first).toBeCloseTo(10.8);
		expect(c[0].last).toBeCloseTo(21.6);
		expect(c[2].first).toBeGreaterThan(c[1].first);
	});
});
