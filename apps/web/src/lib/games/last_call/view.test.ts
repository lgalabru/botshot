import { describe, expect, test } from 'bun:test';
import type { DocEvent, Json } from '../../api/types.ts';
import type { Candle, Hand, SpectatorMine } from './types.ts';
import {
	agentRows,
	stakeShort,
	answerFor,
	answerRows,
	blindLadder,
	blindWords,
	chartModel,
	entryLine,
	entryWords,
	factSheet,
	heldEvents,
	historyTiles,
	lcMoments,
	multipleText,
	phaseSpan,
	quickAmounts,
	ratioText,
	readAdmin,
	readMine,
	readPublic,
	readSettings,
	readSummary,
	refusalWords,
	revealFor,
	signedChips,
	stackLines,
	stakeProblem,
	stakeWords,
	steps,
	tally,
	walletLine
} from './view.ts';

// A public document as the game sends it at the close of hand 1 (trimmed from a real run).
const PUBLIC = {
	clock: { phase: 'closed', label: 'Hand 1 · Closed', ends_in_ms: 1901, stage_ends_in_ms: 379901 },
	board: [
		{ seat_id: 's4', rank: 1, value: 900, label: '900', status: 'in' },
		{ seat_id: 's1', rank: 2, value: 789, label: '789', status: 'in' },
		{ seat_id: 's2', rank: 3, value: 0, label: '0', status: 'out' }
	],
	hand: {
		number: 1,
		of: 10,
		shown_min: 3,
		candles: [
			[0, 1, 1.4, 0.9, 1.3, 2000],
			[1, 1.3, 1.6, 1.2, 1.5, 1500],
			[2, 1.5, 1.5, 1.1, 1.2, 500]
		],
		flow: {
			window_s: 180,
			trades: 120,
			dust: 80,
			buys: 70,
			sells: 50,
			buy_usd: 9000,
			sell_usd: 7000,
			traders: 60,
			buyers: 45,
			sellers: 30,
			top3_buy_share: 0.72,
			wallets: [
				{ w: 'W1', buys: 3, sells: 1, buy_usd: 3000, sell_usd: 2500, first_s: 12 },
				{ w: 'W2', buys: 1, sells: 0, buy_usd: 900, sell_usd: 0, first_s: 40 }
			],
			largest: [
				{ t_s: 191, side: 'sell', usd: 2500, w: 'W1' },
				{ t_s: 20, side: 'buy', usd: 1800, w: 'W1' }
			]
		}
	},
	level: { level: 1, blind: 100, next_blind: 200, hands_to_next: 2 },
	counts: { agents_in: 2, agents_total: 3, humans_in: 64, humans_seated: 70, staked_agents: 2, staked_humans: 54, late_join_open: true },
	prior: { down: 29, between: 47, up: 24 },
	carry: 0,
	pool: { total: 14424, agents: { down: 211, between: 713, up: 200 }, crowd: { down: 1300, between: 9300, up: 1700 }, dead: 1000, players: { down: 11, between: 44, up: 15 } },
	reveal: null,
	payout: null,
	agents: [
		{
			seat_id: 's1',
			name: 'Hype fader',
			entry: 'House: Hype fader',
			stack: 789,
			status: 'in',
			staked: true,
			stakes: { down: 211, between: 0, up: 0 },
			dead: false,
			reason: 'Up 6.7x already: fading it.',
			say: null,
			last_net: null,
			busted_hand: null,
			stats: { right: 0, wrong: 0, dead: 0 }
		},
		{
			seat_id: 's4',
			name: 'Survivor',
			entry: 'House: Survivor',
			stack: 900,
			status: 'in',
			staked: true,
			stakes: { down: 0, between: 100, up: 0 },
			dead: false,
			reason: null,
			say: 'Steady.',
			last_net: null,
			busted_hand: null,
			stats: { right: 0, wrong: 0, dead: 0 }
		},
		{ seat_id: 's2', name: 'Long shot', entry: 'House: Long shot', stack: 0, status: 'out', staked: false, stakes: null, dead: false, reason: null, say: null, last_net: null, busted_hand: 1, stats: { right: 0, wrong: 1, dead: 0 } }
	],
	crowd_board: [{ spectator_id: 'c28', name: 'Hal 2', rank: 1, stack: 900, status: 'in' }],
	field: [
		{ pid: 'spec:c28', name: 'Hal 2', kind: 'human', stack: 900 },
		{ pid: 'seat:s4', name: 'Survivor', kind: 'agent', stack: 900 }
	],
	history: [{ hand: 1, answer: 'down', ratio: 0, pool: 9120, multiple: 1.4, split_agents: { down: 31, between: 66, up: 3 }, split_crowd: { down: 10, between: 80, up: 10 } }]
} satisfies Json;

const ev = (id: number, kind: string, data: Json, text = '', seat_id: string | null = null): DocEvent => ({ id, at_ms: id * 100, kind, text, seat_id, data, private: false });

describe('reading the document', () => {
	test('reads a real public document', () => {
		const p = readPublic(PUBLIC);
		expect(p.clock.phase).toBe('closed');
		expect(p.hand?.candles.length).toBe(3);
		expect(p.hand?.flow.largest[0]).toEqual({ t_s: 191, side: 'sell', usd: 2500, w: 'W1' });
		expect(p.pool?.total).toBe(14424);
		expect(p.agents[0].stakes).toEqual({ down: 211, between: 0, up: 0 });
		expect(p.agents[2].stakes).toBeNull();
		expect(p.field[1].kind).toBe('agent');
		expect(p.history[0].answer).toBe('down');
	});

	test('survives an empty or broken document', () => {
		const p = readPublic(null);
		expect(p.clock.phase).toBe('break');
		expect(p.hand).toBeNull();
		expect(p.pool).toBeNull();
		expect(p.agents).toEqual([]);
		expect(readPublic({ hand: { number: 2, candles: [[0, 1], 'x', [1, 1, 1, 1, 1]] } }).hand?.candles).toEqual([[1, 1, 1, 1, 1, 0]]);
	});

	test('reads the payout, including the returned flag the design page leaves out', () => {
		const p = readPublic({ payout: { answer: 'up', pool: 100, winning: 0, multiple: null, rolled: false, returned: true, winners: 0, top: [], confidently_wrong: [{ pid: 'seat:s1', name: 'A', lost: 50, share: 0.5, on: 'down' }] } });
		expect(p.payout?.returned).toBe(true);
		expect(p.payout?.confidently_wrong[0].on).toBe('down');
	});

	test('tells a spectator from a seat', () => {
		const s = readMine({ spectator_id: 'c1', name: 'Fan', status: 'in', stack: 800, stake: { down: 0, between: 100, up: 0 }, changes_left: 4, min_stake: 100, max_stake: 800, from_hand: 1, last: { hand: 1, staked: 200, won: 0, net: -200 }, rank_crowd: 3, rank_field: 5 });
		expect(s?.kind).toBe('spectator');
		if (s?.kind === 'spectator') {
			expect(s.stake?.between).toBe(100);
			expect(s.last?.net).toBe(-200);
		}
		const w = readMine({ spectator_id: 'c2', name: 'W', status: 'watching', stack: 0, stake: null });
		expect(w?.kind === 'spectator' && w.status).toBe('watching');
		const seat = readMine({ seat_id: 's1', usage: { calls: 3, tokens: 900, cost_usd: null }, last_call: { status: 'late', latency_ms: 14000, error: null } });
		expect(seat?.kind === 'seat' && seat.last_call?.status).toBe('late');
		expect(readMine(null)).toBeNull();
	});

	test('reads the admin part', () => {
		const a = readAdmin({ deck: ['h014', 'h018'], hand_outcome: { answer: 'between', drained_at_min: null, ratio: 1.765 }, stakes: { 'seat:s1': { down: 211 } }, ledger: { stacks: 57576, pool: 14424, carry: 0, minted: 72000, ok: true }, usage: { s1: { calls: 1, tokens: 400, cost_usd: 0, late: 0, invalid: 0 } } });
		expect(a?.hand_outcome?.ratio).toBe(1.765);
		expect(a?.stakes['seat:s1']).toEqual({ down: 211, between: 0, up: 0 });
		expect(a?.ledger.ok).toBe(true);
		expect(readAdmin(null)).toBeNull();
	});

	test('reads settings in seconds as milliseconds', () => {
		const s = readSettings({ hands: 10, deal_s: 4, betting_s: 15, closed_s: 3, playback_s: 10, payout_s: 6, break_s: 2, blind_start: 100, hands_per_level: 2 });
		expect(s.betting_ms).toBe(15000);
		expect(phaseSpan('betting', s)).toBe(15000);
		expect(phaseSpan('over', s)).toBeNull();
	});
});

describe('words and numbers', () => {
	test('ratios, multiples and signed chips', () => {
		expect(ratioText(0.9625)).toBe('×0.96');
		expect(ratioText(3.658)).toBe('×3.7');
		expect(ratioText(12.4)).toBe('×12');
		expect(ratioText(0)).toBe('×0');
		expect(multipleText(1.76)).toBe('1.8×');
		expect(multipleText(12.2)).toBe('12×');
		expect(signedChips(-45)).toBe('−45');
		expect(signedChips(1200)).toBe('+1,200');
	});

	test('the bands: below half is down, above double is up', () => {
		expect(answerFor(0.49)).toBe('down');
		expect(answerFor(0.5)).toBe('between');
		expect(answerFor(2)).toBe('between');
		expect(answerFor(2.01)).toBe('up');
	});

	test('the steps of a hand', () => {
		expect(steps('betting').map((s) => s.state)).toEqual(['done', 'now', 'next', 'next', 'next']);
		expect(steps('break').every((s) => s.state === 'done')).toBe(true);
	});

	test('the blind in words', () => {
		expect(blindWords({ level: 1, blind: 100, next_blind: 200, hands_to_next: 2 }, 10, false)).toBe('200 in 2 hands');
		expect(blindWords({ level: 1, blind: 100, next_blind: 200, hands_to_next: 1 }, 10, false)).toBe('200 in 1 hand');
		expect(blindWords({ level: 10, blind: 51200, next_blind: 51200, hands_to_next: null }, 10, false)).toBe('Top level: it stays here');
		expect(blindWords({ level: 3, blind: 400, next_blind: 800, hands_to_next: 1 }, 10, true)).toBe('Final level');
	});
});

describe('the chart', () => {
	const hand = readPublic(PUBLIC).hand as Hand;

	test('measures every answer against the last close before the cut', () => {
		const m = chartModel(hand, []);
		expect(m.pCut).toBe(1.2);
		expect(m.cut).toBe(3);
		expect(m.end).toBe(63);
		expect(m.sinceLaunch).toBeCloseTo(1.2);
		// Both lines fit, with room, whatever the launch did.
		expect(m.domain[0]).toBeLessThan(0.6);
		expect(m.domain[1]).toBeGreaterThan(2.4);
		expect(m.after).toEqual([]);
		expect(m.nowRatio).toBeNull();
	});

	test('draws the hour after in the launch price, and finds a drain', () => {
		const reveal: Candle[] = [
			[0, 1, 1.1, 0.95, 1.05, 10],
			[1, 1.05, 2.9, 1.05, 2.86, 30],
			[2, 2.86, 2.86, 0, 0, 0]
		];
		const m = chartModel(hand, reveal);
		expect(m.after[1].x).toBe(4);
		expect(m.after[1].c).toBeCloseTo(2.86 * 1.2);
		expect(m.drainedAt).toBe(2);
		expect(m.nowRatio).toBe(0);
	});

	test('takes only this hand from the reveal series', () => {
		const series = { reveal: [[1, 0, 1, 1, 1, 1, 0], [2, 0, 1, 1, 1, 1, 0], [2, 1, 1, 1.2, 1, 1.1, 5], 'junk'] as Json[] };
		expect(revealFor(series, 2)).toEqual([
			[0, 1, 1, 1, 1, 0],
			[1, 1, 1.2, 1, 1.1, 5]
		]);
	});
});

describe('the fact sheet', () => {
	const hand = readPublic(PUBLIC).hand as Hand;
	test('states facts plainly, flags concentration and dust', () => {
		const f = factSheet(hand);
		expect(f.map((x) => x.label)).toEqual(['Traders', 'Buys · sells', 'Top 3 buyers', 'Dust', 'Largest trade']);
		const top = f.find((x) => x.label === 'Top 3 buyers')!;
		expect(top.value).toBe('72 %');
		expect(top.flag).toBe(true);
		expect(top.note).toBe('three wallets did most of the buying');
		expect(f.find((x) => x.label === 'Dust')!.flag).toBe(true);
		expect(f.find((x) => x.label === 'Largest trade')!.value).toBe('Sell $2,500');
		expect(walletLine(hand.flow)).toBe('Largest wallet W1 bought $3,000 and sold $2,500, from 0:12');
	});
});

describe('the answers and the pool', () => {
	test('what one chip on each answer would pay', () => {
		const p = readPublic(PUBLIC);
		const rows = answerRows(p.prior, p.pool, null);
		const between = rows.find((r) => r.answer === 'between')!;
		expect(between.total).toBe(10013);
		expect(between.pays).toBeCloseTo(14424 / 10013);
		expect(between.scale).toBe(1);
		expect(rows.find((r) => r.answer === 'down')!.prior).toBe(29);
		expect(rows.every((r) => r.right === null)).toBe(true);
		expect(answerRows(p.prior, p.pool, 'up').map((r) => r.right)).toEqual([false, false, true]);
	});

	test('before the close there are base rates and no amounts', () => {
		const rows = answerRows({ down: 29, between: 47, up: 24 }, null, null);
		expect(rows.map((r) => r.total)).toEqual([0, 0, 0]);
		expect(rows.map((r) => r.pays)).toEqual([null, null, null]);
	});
});

describe('agents and history', () => {
	test('ranks agents by the board and names each one\'s pick', () => {
		const rows = agentRows(readPublic(PUBLIC));
		expect(rows.map((r) => r.seat_id)).toEqual(['s4', 's1', 's2']);
		expect(rows[0].share).toBe(1);
		expect(rows[1].pick).toBe('down');
		expect(rows[2].pick).toBeNull();
	});

	test('stack lines by hand', () => {
		const lines = stackLines({ stacks: [[0, 1000, 1000], [1, 1200, 800], [1, 1210, 790]] }, ['a', 'b']);
		expect(lines.get('a')).toEqual([
			[0, 1000],
			[1, 1210]
		]);
	});

	test('history tiles say drained for a drain', () => {
		const t = historyTiles(readPublic(PUBLIC).history);
		expect(t[0].drained).toBe(true);
		expect(t[0].ratioLabel).toBe('drained');
	});

	test('the tally counts every payout once, past the last ten', () => {
		const pool = Array.from({ length: 14 }, (_, i) => [i + 1, 1000, i % 3, 1.5]);
		pool.push([3, 1000, 2, 1.5]);
		expect(tally({ pool })).toEqual({ down: 5, between: 5, up: 4 });
	});
});

describe('moments', () => {
	const agents = [
		{ seat_id: 's1', name: 'Hype fader', status: 'in' as const },
		{ seat_id: 's2', name: 'Long shot', status: 'out' as const },
		{ seat_id: 's3', name: 'Survivor', status: 'out' as const }
	];

	test('a big payout, a rollover, the blind and seating', () => {
		const events = [
			ev(1, 'paid', { hand: 3, pool: 28726, winners: 18, multiple: 6.8 }, '18 winners split 28,726 at 6.8×.'),
			ev(2, 'paid', { hand: 4, pool: 9000, winners: 40, multiple: 1.4 }, '40 winners split 9,000 at 1.4×.'),
			ev(3, 'rollover', { hand: 5, carry: 1410 }, 'Nobody called it: 1,410 rolls over.'),
			ev(4, 'blind_up', { level: 3, blind: 400, cause: 'clock' }, 'Blind up: 400.'),
			ev(5, 'late_join_closed', { hand: 3 }, 'Seating is closed.')
		];
		const m = lcMoments(events, 0, agents, 10);
		expect(m.map((x) => x.title)).toEqual(['6.8× payout', 'Rollover', 'Blind up · 400', 'Seating closed']);
	});

	test('a drain is told at the payout, not when the hour starts', () => {
		const events = [ev(1, 'revealed', { hand: 2, answer: 'down', ratio: 0, drained_at_min: 11 }), ev(2, 'paid', { hand: 2, multiple: 2.1 })];
		expect(lcMoments(events.slice(0, 1), 0, agents)).toEqual([]);
		const m = lcMoments(events, 0, agents);
		expect(m[0].title).toBe('Pool drained');
		expect(m[0].subtitle).toContain('+11 min');
	});

	test('one confidently wrong banner per hand; a wave of people; the last agent standing', () => {
		const events = [
			ev(1, 'confidently_wrong', { hand: 4, pid: 'seat:s2', name: 'Long shot', lost: 600, share: 0.6, on: 'up' }, 'Long shot put 60 % of its stack on up.'),
			ev(2, 'confidently_wrong', { hand: 4, pid: 'spec:c1', name: 'Ana', lost: 500, share: 0.5, on: 'up' }, 'Ana put 50 % of their stack on up.'),
			ev(3, 'crowd_out', { hand: 4, count: 3, humans_in: 60 }),
			ev(4, 'crowd_out', { hand: 5, count: 23, humans_in: 37 }),
			ev(5, 'eliminated', { seat_id: 's3', hand: 5, rank: 2 }, 'Survivor is out in hand 5, 2nd.', 's3')
		];
		const m = lcMoments(events, 0, agents, 10);
		expect(m.map((x) => x.title)).toEqual(['Confidently wrong', '23 people out', 'Agent out', 'Last agent standing']);
		expect(m[0].seatId).toBe('s2');
		expect(m[3].subtitle).toBe('Hype fader is the only agent left');
	});

	test('a burst keeps only a few, and never drops the winner', () => {
		const events = [ev(1, 'stage_ended', { winner: 's1' }, 'Hype fader wins.'), ...Array.from({ length: 6 }, (_, i) => ev(i + 2, 'blind_up', { level: i + 2, blind: 100 }))];
		const m = lcMoments(events, 0, agents, 3);
		expect(m.length).toBe(3);
		expect(m[0].kind).toBe('winner');
		expect(m.slice(1).map((x) => x.title)).toEqual(['Blind up · 100', 'Blind up · 100']);
	});

	test('a busy payout keeps the drain and the agent out over confidently wrong', () => {
		const events = [
			ev(1, 'revealed', { hand: 8, answer: 'down', ratio: 0, drained_at_min: 31 }),
			ev(2, 'paid', { hand: 8, multiple: 6.2 }, '9 winners split 49,913 at 6.2×.'),
			ev(3, 'confidently_wrong', { hand: 8, pid: 'spec:c3', name: 'Pia 3', share: 0.81, on: 'between' }, 'Pia 3 put 81 % of their stack on between.'),
			ev(4, 'eliminated', { seat_id: 's2', hand: 8, rank: 8 }, 'Long shot is out in hand 8, 8th.', 's2')
		];
		expect(lcMoments(events, 0, agents, 3).map((x) => x.title)).toEqual(['Pool drained', '6.2× payout', 'Agent out']);
	});

	test('the answer is held back while the hour plays', () => {
		const events = [ev(1, 'revealed', {}), ev(2, 'betting_closed', {})];
		expect(heldEvents(events, 'playback').map((e) => e.kind)).toEqual(['betting_closed']);
		expect(heldEvents(events, 'payout').length).toBe(2);
	});
});

describe('the stake control', () => {
	const me: SpectatorMine = { kind: 'spectator', spectator_id: 'c1', name: 'Fan', status: 'in', stack: 800, stake: null, changes_left: 5, min_stake: 100, max_stake: 800, from_hand: 1, last: null, rank_crowd: 3, rank_field: 5 };
	const s = (down: number, between: number, up: number) => ({ down, between, up });

	test('says why a stake cannot go, before it is sent', () => {
		expect(stakeProblem(me, 'betting', s(0, 300, 0))).toBeNull();
		expect(stakeProblem(me, 'betting', s(50, 0, 0))).toBe('Stake at least 100: the blind.');
		expect(stakeProblem(me, 'betting', s(500, 400, 0))).toBe('You have 800 chips.');
		expect(stakeProblem(me, 'betting', s(0, 0, 0))).toBe('Put some chips on an answer.');
		expect(stakeProblem(me, 'closed', s(0, 300, 0))).toBe('Stakes are taken while betting is open.');
		expect(stakeProblem({ ...me, changes_left: 0 }, 'betting', s(0, 300, 0))).toBe('You have used every change for this hand.');
		expect(stakeProblem({ ...me, status: 'watching' }, 'betting', s(0, 300, 0))).toBe('Take a seat to play.');
	});

	test('quick amounts stay in range and never repeat', () => {
		expect(quickAmounts(100, 800)).toEqual([
			{ label: 'Blind', value: 100 },
			{ label: '2× blind', value: 200 },
			{ label: 'Half', value: 400 },
			{ label: 'All in', value: 800 }
		]);
		// A short stack: the blind is all it has.
		expect(quickAmounts(150, 150)).toEqual([{ label: 'Blind', value: 150 }]);
	});

	test('a stake in words', () => {
		expect(stakeWords(s(0, 300, 0))).toBe('300 on in between');
		expect(stakeWords(s(200, 0, 100))).toBe('200 down · 100 up');
	});

	test('the game\'s refusals in plain words', () => {
		expect(refusalWords('below_blind: min_stake 400: stake at least 400')).toBe('Stake at least 400: the blind.');
		expect(refusalWords('over_stack: stack 350: you have 350 chips')).toBe('You have 350 chips.');
		expect(refusalWords('Conflict: betting_closed: You play from hand 3')).toBe('You play from hand 3.');
		expect(refusalWords('late_join_closed: Seating is closed')).toBe('Seating is closed for this match. You can still watch.');
		expect(refusalWords('something else')).toBe('something else');
	});
});

describe('results, lobby and entry', () => {
	test('reads the summary', () => {
		const s = readSummary({ hands: 10, dealt: 10, by: 'hands', levels: 5, outcomes: { down: 3, between: 3, up: 4 }, deck_verified: true, hands_verified: 10, ledger_ok: true, biggest_pool: { hand: 9, pool: 49366, multiple: 3.41 }, crowd: { seated: 73, out: 64, best_human: { pid: 'spec:c47', name: 'Gus 3', stack: 16737 }, top: [{ pid: 'spec:c47', name: 'Gus 3', stack: 16737, right: 6, played: 8 }] } });
		expect(s.biggest_pool?.multiple).toBe(3.41);
		expect(s.crowd.best_human?.name).toBe('Gus 3');
		expect(s.crowd.top[0].right).toBe(6);
		expect(readSummary(null).crowd.top).toEqual([]);
	});

	test('the blind ladder stops at the last hand and the top level', () => {
		const s = readSettings({ hands: 10, blind_start: 100, hands_per_level: 2, blind_max_level: 10 });
		expect(blindLadder(s).map((l) => [l.level, l.fromHand, l.blind])).toEqual([
			[1, 1, 100],
			[2, 3, 200],
			[3, 5, 400],
			[4, 7, 800],
			[5, 9, 1600]
		]);
		expect(blindLadder({ ...s, blind_max_level: 2 }).length).toBe(2);
	});

	test('the entry line matches the game\'s summary', () => {
		expect(entryLine(18, { risk: 'bold', temperature: 0.7 })).toBe('Brief, 18 bytes · bold · t 0.7');
		const words = entryWords({ risk: 'cautious', temperature: 0.2 }, readSettings({ start_stack: 1000, betting_s: 15 }));
		expect(words[0]).toContain('25 %');
		expect(words[0]).toContain('250 of 1,000');
		expect(words[2]).toContain('15 s');
	});
});

describe('all in is not out', () => {
	test('an agent with every chip staked stays in until the payout says otherwise', () => {
		const agent = (status: string, stack: number, stakes: Json, busted: number | null): Json => ({ seat_id: 's1', name: 'A', stack, status, stakes, busted_hand: busted, stats: {} });
		const pub = (a: Json) => readPublic({ ...PUBLIC, agents: [a], counts: { ...PUBLIC.counts, agents_in: 0 } });
		const allIn = pub(agent('out', 0, { down: 0, between: 900, up: 0 }, null));
		expect(allIn.agents[0].status).toBe('in');
		expect(allIn.counts.agents_in).toBe(1);
		expect(pub(agent('out', 0, { down: 0, between: 900, up: 0 }, 4)).agents[0].status).toBe('out');
		expect(pub(agent('out', 0, null, null)).agents[0].status).toBe('out');
	});
});

describe('stakeShort', () => {
	test('names each answer briefly', () => {
		expect(stakeShort({ down: 237, between: 0, up: 0 })).toBe('237 down');
		expect(stakeShort({ down: 0, between: 40, up: 1200 })).toBe('40 between · 1,200 up');
	});
});
