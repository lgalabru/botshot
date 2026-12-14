import { describe, expect, test } from 'bun:test';
import type { DocEvent, EntrySpec, Json, ModuleEntry, ModuleStageResult } from '../../api/types.ts';
import type { Fill, SpectatorMine } from './types.ts';
import {
	bellAt,
	bellHold,
	bracketChoices,
	bracketComplete,
	bracketMax,
	bracketView,
	champion,
	chartWindow,
	cornerTags,
	failParts,
	gapAtStep,
	knockoutsAt,
	marketTrace,
	mergeFills,
	myMatch,
	passText,
	payoutIf,
	payoutText,
	pickProblem,
	poolOf,
	readMine,
	readPublic,
	readSettings,
	refusalWords,
	resultMatches,
	roundsFor,
	setBracketPick,
	showResults,
	slotRows,
	stepPoints,
	stopGap,
	stopNear
} from './view.ts';

// The shape of a real document, trimmed: round 2 of a four-team bracket, the semi-final over on
// equity, and round 1's first match won by a knockout.
const trader = (seat_id: string, over: Record<string, Json> = {}): Json => ({
	seat_id,
	equity: 10_000,
	e0: 10_000,
	position: 800,
	start_position: 800,
	health: 1,
	margin_ratio: 0.12,
	stop: 92.11,
	bleed_paid: 0,
	target: 1,
	urgency: 0.5,
	rejects: 0,
	knocked_out: null,
	faults: { late: 0, invalid: 0, failed: 0 },
	...over
});
const market = (t: Json): Json => ({ mark: 100, mid: 100, bid: 99.9, ask: 100.1, fair: 100, depth_bid: 500, depth_ask: 500, thin: false, trader: t, hunter: null });
const brief = (seat_id: string, seed: number): Json => ({ seat_id, name: seat_id.toUpperCase(), seed, entry: 'e', trader_digest: 't', hunter_digest: 'h' });

const doc = (over: Record<string, Json> = {}): Json => ({
	clock: { phase: 'bout', label: 'Bout', ends_in_ms: 60_000, stage_ends_in_ms: null },
	board: [],
	round: 1,
	rounds: 2,
	round_label: 'Semi-finals',
	step: 120,
	bout_steps: 600,
	start_side: 'long',
	bracket: {
		size: 4,
		seeds: ['s1', 's2', 's3', 's4'],
		rounds: [
			{ round: 1, matches: [{ match: 1, a: 's1', b: 's4', winner: null, by: null }, { match: 2, a: 's2', b: 's3', winner: null, by: null }] },
			{ round: 2, matches: [{ match: 1, a: null, b: null, winner: null, by: null }] }
		]
	},
	matches: [
		{
			match: 1,
			status: 'live',
			seats: { a: brief('s1', 1), b: brief('s4', 4) },
			winner: null,
			by: null,
			ended_step: null,
			danger: 0.4,
			markets: { a: market(trader('s1', { health: 0.4 })), b: market(trader('s4')) }
		},
		{
			match: 2,
			status: 'live',
			seats: { a: brief('s2', 2), b: brief('s3', 3) },
			winner: null,
			by: null,
			ended_step: null,
			danger: 1,
			markets: { a: market(trader('s2')), b: market(trader('s3')) }
		}
	],
	featured: { match: 1, by: 'auto' },
	path_last: null,
	crowd: {
		picks: [
			{ match: 1, open: true, closes_in_ms: 3000, pool: 300, stakes: { s1: 200, s4: 100 } },
			{ match: 2, open: false, closes_in_ms: null, pool: 0, stakes: {} }
		],
		bracket: { open: false, entries: 2, pool: 200, leaders: [] },
		bettors: 3
	},
	...over
});

describe('reading', () => {
	test('a document reads into its shapes, and junk falls back to safe defaults', () => {
		const pub = readPublic(doc());
		expect(pub.matches).toHaveLength(2);
		expect(pub.matches[0].markets?.a.trader.health).toBe(0.4);
		expect(pub.crowd.picks[0].stakes).toEqual({ s1: 200, s4: 100 });
		const empty = readPublic(null);
		expect(empty.clock.phase).toBe('picks');
		expect(empty.matches).toEqual([]);
		expect(empty.bracket.rounds).toEqual([]);
	});

	test('settings come from the match, with defaults only until they arrive', () => {
		expect(readSettings({ hunter_loss: 2500, deadline_ms: 150 }).hunter_loss).toBe(2500);
		expect(readSettings({ deadline_ms: 150 }).deadline_ms).toBe(150);
		expect(readSettings(null).bout_steps).toBe(600);
	});

	test('mine is a spectator, a seat or nothing', () => {
		expect(readMine({ spectator_id: 'x', balance: 900, picks: [], bracket: null })?.kind).toBe('spectator');
		expect(readMine({ last: [{ role: 'hunter', action: [0.5, 1], status: 'late', micros: 40 }] })?.kind).toBe('seat');
		expect(readMine(null)).toBeNull();
	});
});

describe('the stop', () => {
	test('a long is stopped below, a short above, and a flat position has no stop', () => {
		expect(stopGap(100, 92, 800)).toMatchObject({ points: 8, toward: 'down' });
		expect(stopGap(100, 110, -500)).toMatchObject({ points: 10, toward: 'up' });
		expect(stopGap(100, 92, 0)).toBeNull();
	});

	test('a far stop stays off the price scale', () => {
		expect(stopNear(92, 100)).toBe(true);
		expect(stopNear(19.41, 100)).toBe(false);
		expect(stopNear(null, 100)).toBe(false);
	});

	test('a replay reads the gap at its step, the side from where the stop lies', () => {
		const series = {
			m1: [
				[0, 0, 100, 100, 92, 108, 1, 1, 0, 0],
				[700, 1, 95, 100, 92, 108, 0.6, 1, 0.1, 0],
				[1400, 2, 93, 100, 92, 108, 0.2, 1, 0.3, 0]
			] as Json[]
		};
		const trace = marketTrace(stepPoints(series, 1), [], 'a');
		expect(gapAtStep(trace, 1)).toMatchObject({ points: 3, toward: 'down' });
		const other = marketTrace(stepPoints(series, 1), [], 'b');
		expect(gapAtStep(other, 2)?.toward).toBe('up');
	});
});

describe('the chart', () => {
	test('fills in one step and side merge into one, weighted by size', () => {
		const f = (step: number, side: 1 | -1, price: number, size: number): Fill => ({ t: step * 700, step, market: 'a', who: 'hunter', side, price, size });
		const out = mergeFills([f(5, -1, 100, 10), f(5, -1, 99, 30), f(5, 1, 101, 5), f(6, -1, 98, 1)]);
		expect(out).toHaveLength(3);
		expect(out[0].size).toBe(40);
		expect(out[0].price).toBeCloseTo(99.25);
	});

	test('the window starts at zero, then rolls with the bout and stops at its end', () => {
		expect(chartWindow(10, 600)).toEqual({ from: 0, to: 120 });
		expect(chartWindow(300, 600).to).toBeGreaterThan(300);
		expect(chartWindow(300, 600).to - chartWindow(300, 600).from).toBe(240);
		expect(chartWindow(600, 600).to).toBe(600);
	});
});

describe('moments', () => {
	test('the bell holds half the result phase at most, and never under two seconds', () => {
		expect(bellHold(20_000)).toBe(6000);
		expect(bellHold(8000)).toBe(4000);
		expect(bellHold(1000)).toBe(2000);
	});

	const over = readPublic(
		doc({
			clock: { phase: 'result', label: 'Next round', ends_in_ms: 10_000, stage_ends_in_ms: null },
			matches: [
				{
					match: 1,
					status: 'over',
					seats: { a: brief('s1', 1), b: brief('s4', 4) },
					winner: 's1',
					by: 'equity',
					ended_step: 2,
					danger: 1,
					markets: { a: market(trader('s1', { equity: 11_000 })), b: market(trader('s4', { equity: 9000 })) }
				}
			]
		})
	);
	const points = stepPoints({ m1: [[50_000, 1, 100, 100, null, null, 1, 1, 0, 0], [50_700, 2, 100, 100, null, null, 1, 1, 0, 0]] as Json[] }, 1);

	test('the bell rings at the step the match ended and gives way to the results', () => {
		const hold = bellHold(10_000);
		expect(bellAt(over.matches[0], points, 50_600, hold)).toBeNull();
		expect(bellAt(over.matches[0], points, 51_000, hold)?.equity).toEqual({ a: 11_000, b: 9000 });
		expect(bellAt(over.matches[0], points, 50_700 + hold, hold)).toBeNull();
		expect(showResults(over, 50_700, 51_000, hold)).toBe(false);
		expect(showResults(over, 50_700, 50_700 + hold, hold)).toBe(true);
	});

	test('a knockout holds from its show-clock time, with the attacker from the other corner', () => {
		const pub = readPublic(
			doc({
				matches: [
					{
						match: 1,
						status: 'over',
						seats: { a: brief('s1', 1), b: brief('s4', 4) },
						winner: 's4',
						by: 'knockout',
						ended_step: 40,
						danger: 0,
						markets: { a: market(trader('s1', { knocked_out: { step: 40, at_ms: 30_000, mark: 91.9, equity: 120, maintenance: 400 } })), b: market(trader('s4')) }
					}
				]
			})
		);
		expect(knockoutsAt(pub, 29_000)).toEqual([]);
		const [ko] = knockoutsAt(pub, 33_500);
		expect(ko).toMatchObject({ seat_id: 's1', by_seat: 's4', step: 40, progress: 0.5 });
		expect(knockoutsAt(pub, 40_000)).toEqual([]);
	});

	test('a tag goes over the corner whose market it concerns, newest first, one per corner', () => {
		const ev = (id: number, at_ms: number, kind: string, market: string): DocEvent => ({ id, at_ms, kind, text: kind, seat_id: null, private: false, data: { match: 1, market } });
		const tags = cornerTags([ev(1, 1000, 'push', 'a'), ev(2, 2000, 'danger', 'a'), ev(3, 2500, 'hunter_spent', 'b'), ev(4, 2600, 'fill', 'a')], 1, 3000);
		expect(tags.map((t) => [t.kind, t.corner])).toEqual([
			['hunter_spent', 'b'],
			['danger', 'a']
		]);
	});
});

describe('the bracket', () => {
	test('a later slot takes the team that came from its feeder, not the one the game wrote first', () => {
		const pub = readPublic(
			doc({
				round: 2,
				bracket: {
					size: 4,
					seeds: ['s1', 's2', 's3', 's4'],
					rounds: [
						{ round: 1, matches: [{ match: 1, a: 's1', b: 's4', winner: 's1', by: 'equity' }, { match: 2, a: 's2', b: 's3', winner: 's3', by: 'knockout' }] },
						// Match 2 ended first, so the game put its winner in slot a.
						{ round: 2, matches: [{ match: 1, a: 's3', b: 's1', winner: null, by: null }] }
					]
				},
				matches: []
			})
		);
		const view = bracketView(pub);
		expect(view[1][0].a.seat_id).toBe('s1');
		expect(view[1][0].b.seat_id).toBe('s3');
		expect(view[1][0].b.seed).toBe(3);
		expect(view[0][1].b.won).toBe(true);
	});

	test('a live match shows each team’s health by seat, and a knockout as zero', () => {
		const view = bracketView(readPublic(doc()));
		expect(view[0][0].a.health).toBe(0.4);
		expect(view[0][0].featured).toBe(true);
		expect(view[1][0].a.seat_id).toBeNull();
	});

	test('a team finds its own match and corner; a spectator has none', () => {
		const pub = readPublic(doc());
		expect(myMatch(pub, 's3')).toMatchObject({ corner: 'b', match: { match: 2 } });
		expect(myMatch(pub, null)).toBeNull();
	});

	test('no champion until the final is decided', () => {
		expect(champion(readPublic(doc()))).toBeNull();
	});

	test('rounds for a field, and the most points a bracket can score', () => {
		expect(roundsFor(8)).toBe(3);
		expect(roundsFor(16)).toBe(4);
		expect(roundsFor(5)).toBe(3);
		expect(bracketMax(readPublic(doc()).bracket)).toBe(4);
	});
});

describe('the crowd', () => {
	const pub = readPublic(doc());
	const me: SpectatorMine = { kind: 'spectator', spectator_id: 'x', name: 'Fan', balance: 500, won: 0, picks: [], bracket: null };

	test('odds and payouts come from the pool', () => {
		const pool = poolOf(pub, pub.matches[0])!;
		expect(pool.a.odds).toBe(1.5);
		expect(pool.b.share).toBeCloseTo(1 / 3);
		expect(payoutIf(pool, 's4', 100)).toBe(200);
	});

	test('a pick that cannot go in says why', () => {
		expect(pickProblem(me, pub, 1, 's1', 50)).toBeNull();
		expect(pickProblem(me, pub, 2, 's2', 50)).toBe('Picks on that match have closed.');
		expect(pickProblem(me, pub, 1, 's2', 50)).toBe('That team is not in this match.');
		expect(pickProblem(me, pub, 1, 's1', 900)).toBe('You have 500 chips.');
		expect(pickProblem(me, pub, 1, 's1', 1.5)).toMatch(/whole number/);
		const shut = readPublic(doc({ crowd: { picks: [{ match: 1, open: false, pool: 0, stakes: {} }] } }));
		expect(pickProblem(me, shut, null, null, 25)).toMatch(/closed/);
	});

	test('the game’s refusals read as plain words', () => {
		expect(refusalWords('conflict: picks_closed: match 1')).toBe('Picks on that match have closed.');
		expect(refusalWords('insufficient: you have 20')).toBe('You do not have that many chips. you have 20.');
		expect(refusalWords('something else')).toBe('something else');
	});

	test('the settled pool is the game’s own sentence', () => {
		const e = (match: number, text: string): DocEvent => ({ id: match, at_ms: 0, kind: 'picks_paid', text, seat_id: null, private: false, data: { match } });
		expect(payoutText([e(1, 'old'), e(2, 'other'), e(1, '189 paid to 3.')], 1)).toBe('189 paid to 3.');
		expect(payoutText([], 1)).toBeNull();
	});

	test('filling in a bracket offers each slot its two feeders, and a changed pick clears what no longer follows', () => {
		const b = pub.bracket;
		let picks = setBracketPick(b, [], 0, 's1');
		picks = setBracketPick(b, picks, 1, 's3');
		expect(bracketChoices(b, picks)[1]).toEqual([['s1', 's3']]);
		picks = setBracketPick(b, picks, 2, 's3');
		expect(bracketComplete(picks, b)).toBe(true);
		picks = setBracketPick(b, picks, 1, 's2');
		expect(picks).toEqual(['s1', 's2', null]);
		expect(bracketComplete(picks, b)).toBe(false);
	});

	test('a bye feeds itself', () => {
		const b = readPublic(doc({ bracket: { size: 4, seeds: ['s1', 's2', 's3', null], rounds: [{ round: 1, matches: [{ match: 1, a: 's1', b: null }, { match: 2, a: 's2', b: 's3' }] }, { round: 2, matches: [{ match: 1 }] }] } })).bracket;
		expect(setBracketPick(b, [], 1, 's2')).toEqual(['s1', 's2', null]);
	});
});

describe('the entry', () => {
	const spec: EntrySpec = {
		text: null,
		options: [],
		rewrite_between_stages: false,
		public: false,
		files: [
			{ slot: 'trader', label: 'Trader', help: '', max_bytes: 65536, required: true, accept: '.onnx' },
			{ slot: 'hunter', label: 'Hunter', help: '', max_bytes: 65536, required: true, accept: '.onnx' }
		]
	};
	const entry = (status: 'pending' | 'passed' | 'failed', detail: string | null, slots = ['trader', 'hunter']): ModuleEntry => ({
		kind: 'module',
		seat_id: 's1',
		stage: 0,
		submitted_at: '2026-01-01T00:00:00Z',
		locked: false,
		digest: 'x',
		summary: '',
		text: null,
		options: {},
		files: slots.map((slot) => ({ slot, filename: `${slot}.onnx`, bytes: 2400, digest: 'd'.repeat(64) })),
		house_id: null,
		check: { status, detail }
	});

	test('each slot reads its own line of the check', () => {
		const rows = slotRows(spec, entry('failed', 'trader: 2399 bytes · trader/1 · 300 calls answered\nhunter: not_a_model: expects 9 inputs, has 12'));
		expect(rows.map((r) => r.state)).toEqual(['ok', 'failed']);
		expect(failParts(rows[1].message)).toEqual({ title: 'Not a model of this kind', text: 'expects 9 inputs, has 12' });
		expect(passText(rows[0].message)).toBe('trader/1 · 300 calls answered');
	});

	test('a slot with no file is missing, and one still being checked is pending', () => {
		expect(slotRows(spec, entry('failed', 'hunter: missing_hunter: no file', ['trader'])).map((r) => r.state)).toEqual(['pending', 'missing']);
		expect(slotRows(spec, null).map((r) => r.state)).toEqual(['missing', 'missing']);
		expect(slotRows(spec, entry('pending', null)).map((r) => r.state)).toEqual(['pending', 'pending']);
	});
});

describe('results', () => {
	test('a round’s rows pair into matches in match order', () => {
		const row = (seat_id: string, match: number, eliminated: boolean) => ({
			seat_id,
			rank: null,
			score: 0,
			headline: eliminated ? 'Out' : 'Through',
			eliminated,
			detail: { match, by: 'equity', equity: eliminated ? 9000 : 11_000, step: 600 }
		});
		const result = { stage: 0, label: 'Semi-finals', ended_at: '', voided: false, rows: [row('s2', 2, false), row('s4', 1, true), row('s1', 1, false), row('s3', 2, true)], summary: {}, record_head: null } as unknown as ModuleStageResult;
		const ms = resultMatches(result);
		expect(ms.map((m) => [m.match, m.winner?.seat_id, m.loser?.seat_id])).toEqual([
			[1, 's1', 's4'],
			[2, 's2', 's3']
		]);
		expect(ms[0].winner?.equity).toBe(11_000);
	});
});
