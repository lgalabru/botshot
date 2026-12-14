import { describe, expect, test } from 'bun:test';
import type { DocEvent, ModuleStageResult } from '../../api/types.ts';
import type { AgentView, DeskView, MarketView } from './types.ts';
import {
	agentRows,
	bracket,
	capitalChoices,
	champion,
	changeMarkers,
	comingRows,
	costRows,
	credits,
	deskDots,
	deskFlag,
	deskMoment,
	deskMoments,
	detailWords,
	direction,
	fundProblem,
	gapMoments,
	hireProblem,
	kilo,
	moveProblem,
	moveTargets,
	ordinal,
	pct,
	raceRows,
	readAdmin,
	readMine,
	readPublic,
	readRefusal,
	readSettings,
	readSummary,
	recallProblem,
	secs,
	sectorGroups,
	shownLeads,
	signedCredits,
	targetKind,
	tileState,
	wagesPerMin,
	withdrawProblem,
	worksOn,
	worthLines,
	type DeskState
} from './view.ts';

const ev = (id: number, kind: string, at_ms: number, data: Record<string, unknown> = {}, text = '', seat_id: string | null = null): DocEvent => ({
	id,
	kind,
	at_ms,
	text,
	seat_id,
	data: data as DocEvent['data'],
	private: false
});

const agent = (over: Partial<AgentView> = {}): AgentView => ({
	agent_id: 'B1',
	role: 'trend',
	target: 'NET',
	status: 'working',
	capital: 20000,
	equity: 20000,
	pnl: 0,
	pnl_60s: 0,
	exposure: 0,
	wage: 30,
	wages_paid: 0,
	hired_ms: 0,
	gone_ms: null,
	gone_why: null,
	...over
});

const deskView = (over: Partial<DeskView> = {}): DeskView => ({
	desk: 'B',
	seat_id: 's1',
	name: 'Spymaster',
	entry: '',
	control: 'house',
	thinking: false,
	rank: 1,
	arrears: false,
	orders: 0,
	worth: 100000,
	treasury: 50000,
	trading_pnl: 0,
	wages_paid: 0,
	fees_paid: 0,
	agents: [],
	...over
});

const market = (over: Partial<MarketView> = {}): MarketView => ({
	sym: 'NET',
	name: 'Networks',
	sector: 'tech',
	book: 'thick',
	pair: null,
	status: 'trading',
	look: 'ranging',
	mark: 150,
	change_60s: 0,
	change_5m: 0,
	vol_60s: 0,
	spread_bps: 10,
	agents: [],
	last_change: null,
	...over
});

const state = (over: Omit<Partial<DeskState>, 'desk'> & { desk?: Partial<DeskState['desk']> } = {}): DeskState => ({
	phase: 'trading',
	markets: [market(), market({ sym: 'BOT', status: 'unlisted' })],
	fees: { hire: 100, fund: 50, withdraw: 50, move: 100, recall: 50 },
	settings: { min_capital: 2000, max_capital: 40000, max_agents: 4, max_per_role: 2, max_scouts: 1 },
	...over,
	desk: { treasury: 50000, arrears: false, agents: [], ...over.desk }
});

describe('reading', () => {
	test('public: defaults for a missing document, values for a real one', () => {
		const empty = readPublic(null);
		expect(empty.clock.phase).toBe('setup');
		expect(empty.desks).toEqual([]);
		expect(empty.fees.hire).toBe(50);
		expect(empty.leader).toBeNull();
		const pub = readPublic({
			clock: { phase: 'trading', label: 'Trading', ends_in_ms: 5000, stage_ends_in_ms: 5000 },
			stage: { n: 2, kind: 'semi', table: 'B', advance: 2 },
			desks: [{ desk: 'C', seat_id: null, name: 'Swarm', control: 'console', worth: 99000, agents: [{ agent_id: 'C1', role: 'scout', target: 'tech', status: 'gone', gone_why: 'walkout', gone_ms: 4 }] }],
			markets: [{ sym: 'OIL', pair: 'OIL/GAS', look: 'sideways', last_change: { kind: 'halted', detail: { halt_s: 15 }, at_ms: 9 } }],
			leader: { desk: 'C', since_ms: 2000, why: 'trend NET +4' },
			radio: [{ at_ms: 1, desk: 'C', by: 'console', text: 'hi', orders: ['hire maker ORE 2,000', 3] }]
		});
		expect(pub.stage).toEqual({ n: 2, kind: 'semi', table: 'B', advance: 2 });
		expect(pub.desks[0].seat_id).toBeNull();
		expect(pub.desks[0].control).toBe('console');
		expect(pub.desks[0].agents[0].gone_why).toBe('walkout');
		expect(pub.markets[0].look).toBe('ranging');
		expect(pub.markets[0].last_change?.detail.halt_s).toBe(15);
		expect(pub.radio[0].orders).toEqual(['hire maker ORE 2,000']);
		expect(pub.leader?.desk).toBe('C');
	});
	test('mine: null without a seat part; a desk, free cash and reports with one', () => {
		expect(readMine(null)).toBeNull();
		expect(readMine({ kind: 'spectator' })).toBeNull();
		const m = readMine({ desk: 'B', control: 'console', free: { B1: 1200.5 }, scout_reports: [{ id: 3, kind: 'halt', target: 'NET', lands_at_ms: 90000, detail: { gap_pct: -6 } }], last_call: null });
		expect(m?.desk).toBe('B');
		expect(m?.free.B1).toBe(1200.5);
		expect(m?.scout_reports[0].detail.gap_pct).toBe(-6);
		expect(readMine({ desk: null, control: 'house', free: {}, scout_reports: [] })?.desk).toBeNull();
	});
	test('admin: usage and each desk\'s last call, by desk', () => {
		expect(readAdmin(null)).toBeNull();
		const a = readAdmin({
			schedule: [],
			usage: { A: { calls: 12, ok: 11, late: 1, prompt_tokens: 9000, completion_tokens: 800, cost_usd: 0.0021 }, Z: { calls: 1 } },
			last_calls: { A: { call_id: 'c7', status: 'late', latency_ms: 6100, answer: null, at_ms: 40_000 }, B: null }
		});
		expect(a?.usage.A).toMatchObject({ calls: 12, late: 1, invalid: 0, prompt_tokens: 9000, cost_usd: 0.0021 });
		expect(a?.usage).not.toHaveProperty('Z');
		expect(a?.last_calls.A).toEqual({ call_id: 'c7', status: 'late', latency_ms: 6100, answer: null, at_ms: 40_000 });
		expect(a?.last_calls.B).toBeNull();
		// An older document without them reads as empty.
		expect(readAdmin({ schedule: [] })?.usage).toEqual({});
	});
	test('settings fall back to the page defaults', () => {
		const s = readSettings({ tempo: 3, max_agents: 6 });
		expect(s.tempo).toBe(3);
		expect(s.max_agents).toBe(6);
		expect(s.start_treasury).toBe(100000);
	});
});

describe('words and numbers', () => {
	test('credits, signs, short forms and percents', () => {
		expect(credits(100000)).toBe('100,000');
		expect(signedCredits(-310.4)).toBe('−310');
		expect(signedCredits(1240)).toBe('+1,240');
		expect(signedCredits(0.2)).toBe('0');
		expect(kilo(33000)).toBe('33k');
		expect(kilo(2500)).toBe('2.5k');
		expect(kilo(2000)).toBe('2k');
		expect(kilo(-900)).toBe('−900');
		expect(pct(1.234)).toBe('+1.23%');
		expect(pct(-0.4, 1)).toBe('−0.4%');
		expect(ordinal(1)).toBe('1st');
		expect(ordinal(2)).toBe('2nd');
		expect(ordinal(3)).toBe('3rd');
		expect(ordinal(4)).toBe('4th');
		expect(secs(9001)).toBe('0:10');
		expect(secs(-5)).toBe('0:00');
	});
	test('targets: a market, a pair or a sector', () => {
		expect(targetKind('NET')).toBe('market');
		expect(targetKind('OIL/GAS')).toBe('pair');
		expect(targetKind('farm')).toBe('sector');
		expect(worksOn('OIL/GAS', 'GAS')).toBe(true);
		expect(worksOn('NET', 'NE')).toBe(false);
	});
	test('a change in words', () => {
		expect(detailWords('halt', { halt_s: 45, gap_pct: -6 })).toBe('for 45 s, gap −6.0%');
		expect(detailWords('vol_shift', { factor: 3 })).toBe('volatility ×3');
		expect(detailWords('vol_shift', { factor: 0.333 })).toBe('volatility back to base');
		expect(detailWords('listing', { dir: 'down' })).toBe('lists falling');
		expect(detailWords('mystery', {})).toBeNull();
	});
});

describe('the worth race', () => {
	const series = { 'worth:A': [[2000, 100000], [4000, 100500], [14000, 101000]], 'worth:B': [[2000, 100000], [14000, 99000]], junk: [1] };
	test('lines per desk, skipping bad points', () => {
		const lines = worthLines({ ...series, 'worth:C': [[1, 'x'], [2, 3]] }, ['A', 'C']);
		expect(lines.get('A')?.length).toBe(3);
		expect(lines.get('C')).toEqual([[2, 3]]);
	});
	test('direction over a window', () => {
		expect(direction([[0, 100], [12000, 200]])).toBe('up');
		expect(direction([[0, 100], [12000, 90]], 10000, 15)).toBe('flat');
		expect(direction([[0, 100]])).toBe('flat');
	});
	test('rows richest first, with the leader marked', () => {
		const lines = worthLines(series, ['A', 'B']);
		const rows = raceRows({ desks: [deskView({ desk: 'B', worth: 99000 }), deskView({ desk: 'A', worth: 101000, seat_id: null, name: 'Penny' })], leader: { desk: 'A', since_ms: 0, why: '' } }, lines, 100000);
		expect(rows.map((r) => r.desk)).toEqual(['A', 'B']);
		expect(rows[0]).toMatchObject({ rank: 1, delta: 1000, dir: 'up', leader: true });
		expect(rows[1]).toMatchObject({ rank: 2, delta: -1000, dir: 'down', leader: false });
	});
	test('changes flagged on the chart, halts and reopenings strong', () => {
		const m = changeMarkers([ev(1, 'halted', 5000, { target: 'NET' }), ev(2, 'radio', 6000), ev(3, 'listed', 7000, { target: 'SUN' })]);
		expect(m).toEqual([
			{ x: 5000, label: 'HALTED NET', color: 'var(--warn)', strong: true },
			{ x: 7000, label: 'LISTED SUN', color: 'var(--text-3)', strong: false }
		]);
	});
});

describe('desks and agents', () => {
	test('gone agents stay a moment with their final profit, then leave', () => {
		const d = deskView({ agents: [agent(), agent({ agent_id: 'B2', status: 'gone', gone_ms: 1000, pnl: 300, gone_why: 'recall' }), agent({ agent_id: 'B3', status: 'gone', gone_ms: 0 })] });
		const { rows, hiddenGone } = agentRows(d, 12_500, new Map());
		expect(rows.map((r) => r.agent_id)).toEqual(['B1', 'B2']);
		expect(rows[1].gone).toBe(true);
		expect(hiddenGone).toBe(1);
		// At the bell nothing leaves.
		expect(agentRows(d, 60_000, new Map(), true).rows.length).toBe(3);
	});
	test('a moving agent says where it is going', () => {
		const moves = moveTargets([ev(1, 'moved', 0, { agent_id: 'B1', from: 'NET', to: 'CHP' }), ev(2, 'recalled', 0, { agent_id: 'B1', to: null })]);
		const { rows } = agentRows(deskView({ agents: [agent({ status: 'moving', pnl_60s: 40 })] }), 0, moves);
		expect(rows[0].to).toBe('CHP');
		expect(rows[0].dir).toBe('up');
	});
	test('wages count working and moving agents, at the tempo', () => {
		const d = deskView({ agents: [agent(), agent({ status: 'moving', wage: 50 }), agent({ status: 'closing' }), agent({ status: 'gone' })] });
		expect(wagesPerMin(d, 3)).toBe(240);
	});
	test('money trouble across the head', () => {
		expect(deskFlag(deskView({ arrears: true }), 0)).toBe('arrears');
		expect(deskFlag(deskView({ agents: [agent({ status: 'gone', gone_why: 'blown_out', gone_ms: 1000 })] }), 2000)).toBe('blown');
		expect(deskFlag(deskView({ agents: [agent({ status: 'gone', gone_why: 'walkout', gone_ms: 1000 })] }), 60_000)).toBeNull();
	});
});

describe('markets', () => {
	test('groups by sector in order', () => {
		const g = sectorGroups([market({ sym: 'OIL', sector: 'energy' }), market({ sym: 'GAS', sector: 'energy' }), market({ sym: 'ORE', sector: 'metals' })]);
		expect(g.map((x) => [x.sector, x.markets.map((m) => m.sym)])).toEqual([
			['energy', ['OIL', 'GAS']],
			['metals', ['ORE']]
		]);
	});
	test('a tile counts down to a change on it or its pair', () => {
		const s = tileState(market({ sym: 'GAS', pair: 'OIL/GAS' }), [{ id: 1, kind: 'decouple', target: 'OIL/GAS', lands_in_ms: 4000 }, { id: 2, kind: 'halt', target: 'NET', lands_in_ms: 1000 }], 0);
		expect(s.coming).toEqual({ kind: 'decouple', inMs: 4000 });
	});
	test('a halt counts down to the reopening; a gap shows its size for a while', () => {
		const halted = tileState(market({ status: 'halted', look: 'halted', last_change: { kind: 'halted', detail: { halt_s: 15, gap_pct: -6 }, at_ms: 10_000 } }), [], 20_000);
		expect(halted.haltLeftMs).toBe(5000);
		const reopened = market({ last_change: { kind: 'resumed', detail: { halt_s: 15, gap_pct: -6.1 }, at_ms: 25_000 } });
		expect(tileState(reopened, [], 26_000).gap).toBe(-6.1);
		expect(tileState(reopened, [], 60_000).gap).toBeNull();
	});
	test('a listing glows, then settles', () => {
		const listed = market({ sym: 'SUN', last_change: { kind: 'listed', detail: { dir: 'up' }, at_ms: 1000 } });
		expect(tileState(listed, [], 2000)).toMatchObject({ fresh: true, landed: { kind: 'listed', text: 'New · rising' } });
		expect(tileState(listed, [], 60_000)).toMatchObject({ fresh: false, landed: null });
	});
	test('desk dots, one per desk with its roles', () => {
		expect(deskDots(market({ agents: [{ agent_id: 'C1', desk: 'C', role: 'maker' }, { agent_id: 'A2', desk: 'A', role: 'trend' }, { agent_id: 'C4', desk: 'C', role: 'trend' }] }))).toEqual([
			{ desk: 'A', roles: ['trend'] },
			{ desk: 'C', roles: ['maker', 'trend'] }
		]);
	});
});

describe('what is coming', () => {
	test('a scout report adds detail to the public warning, or comes first on its own', () => {
		const rows = comingRows(
			[{ id: 1, kind: 'halt', target: 'NET', lands_in_ms: 9000 }],
			[
				{ id: 1, kind: 'halt', target: 'NET', lands_at_ms: 19_000, detail: { halt_s: 45, gap_pct: -6 } },
				{ id: 2, kind: 'vol_shift', target: 'CHP', lands_at_ms: 40_000, detail: { factor: 3 } },
				{ id: 0, kind: 'halt', target: 'BOT', lands_at_ms: 5000, detail: {} }
			],
			10_000
		);
		expect(rows.map((r) => [r.key, r.scout, r.inMs])).toEqual([
			['u1', true, 9000],
			['s2', true, 30_000]
		]);
		expect(rows[0].detail).toBe('for 45 s, gap −6.0%');
	});
});

describe('moments', () => {
	const ctx = { stage: 1, desks: [deskView({ desk: 'A', seat_id: 's1', name: 'Penny' }), deskView({ desk: 'B', seat_id: null, name: 'Swarm' })], seatName: (id: string | null) => (id === 's1' ? 'Penny' : id === 's2' ? 'Quant' : String(id)) };
	test('lead changes closer than twenty seconds show once', () => {
		const leads = shownLeads([ev(1, 'lead_change', 0), ev(2, 'lead_change', 5000), ev(3, 'lead_change', 21_000)]);
		expect([...leads]).toEqual([1, 3]);
		// Nothing in the quiet opening seconds.
		expect([...shownLeads([ev(1, 'lead_change', 16_000), ev(2, 'lead_change', 40_000)], 30_000)]).toEqual([2]);
	});
	test('each moment in words', () => {
		const leads = new Set([1]);
		expect(deskMoment(ev(1, 'lead_change', 0, { desk: 'A', why: 'trend NET +4,100' }), ctx, leads)).toMatchObject({ kind: 'good', title: 'Lead change', subtitle: 'Penny (A) leads: trend NET +4,100', seatId: 's1' });
		expect(deskMoment(ev(2, 'lead_change', 0, { desk: 'A' }), ctx, leads)).toBeNull();
		expect(deskMoment(ev(3, 'control', 0, { desk: 'A', control: 'console' }), ctx, leads)).toMatchObject({ title: 'Live at the desk', subtitle: 'A person takes Penny (A)' });
		expect(deskMoment(ev(4, 'blown_out', 0, { desk: 'B', agent_id: 'B2', equity: 7000, capital: 20000 }), ctx, leads)).toMatchObject({ kind: 'eliminated', subtitle: 'Swarm (B): B2 falls to 7,000 of 20,000', seatId: null });
		expect(deskMoment(ev(8, 'desk_empty', 0, { desk: 'B', why: 'blown_out', treasury: 81234 }), ctx, leads)).toMatchObject({ kind: 'info', title: 'Empty desk', subtitle: 'Swarm (B) has no agents left: its last agent blew out, 81,234 in cash' });
		expect(deskMoment(ev(5, 'stage_started', 0, {}, 'Semi-final A: four desks, 100,000 each.'), ctx, leads)).toMatchObject({ title: 'Semi-final A', subtitle: 'Four desks, 100,000 each.' });
		expect(deskMoment(ev(6, 'stage_ended', 0, { ranks: ['A', 'B'], advance: ['s1', 's2'], worths: [101000, 99000] }), ctx, leads)).toMatchObject({ kind: 'stage', title: 'Through to the final', subtitle: 'Penny and Quant · Penny wins the table' });
		expect(deskMoment(ev(7, 'stage_ended', 0, { ranks: ['A', 'B'], advance: [], worths: [101000, 99000] }), ctx, leads)).toMatchObject({ kind: 'winner', title: 'Champion', subtitle: 'Penny wins the final with 101,000', seatId: 's1' });
	});
	test('a gap that moves a desk 2% or more gets a banner once the series prints past it', () => {
		const lines = new Map([
			['A', [[8000, 100000], [10000, 100000], [12000, 97000]]],
			['B', [[8000, 100000], [10000, 100000], [12000, 99900]]]
		] as [('A' | 'B'), [number, number][]][]);
		const events = [ev(9, 'resumed', 10_500, { target: 'NET' })];
		const m = gapMoments(events, lines, ctx);
		expect(m).toHaveLength(1);
		expect(m[0]).toMatchObject({ id: 'gap-1-9', title: 'Gap on NET', subtitle: 'Penny (A) −3.0% (−3,000)', kind: 'eliminated' });
		expect(gapMoments(events, new Map([['A', [[10000, 100000]]]]), ctx)).toEqual([]);
	});
	test('only new events, at most a few, and never dropping the result', () => {
		const events = [ev(1, 'control', 0, { desk: 'A', control: 'console' }), ev(2, 'walkout', 0, { desk: 'A' }), ev(3, 'blown_out', 0, { desk: 'A' }), ev(4, 'control', 0, { desk: 'A', control: 'house' }), ev(5, 'stage_ended', 0, { ranks: ['A'], advance: [] })];
		const m = deskMoments(events, 1, new Map(), ctx, 2);
		expect(m.map((x) => x.id)).toEqual(['desk-1-3', 'desk-1-4', 'desk-1-5']);
	});
});

describe('the bracket', () => {
	const seats = ['s1', 's2', 's3', 's4', 's5', 's6'].map((id) => ({ id, name: id.toUpperCase(), kind: 'house' as const }));
	const result = (stage: number, kind: string, ranks: [string, string | null][], advance: string[]): ModuleStageResult => ({
		stage,
		label: kind,
		ended_at: '',
		voided: false,
		rows: [],
		record_head: { seq: 1, hash: '' },
		summary: { kind, table: stage === 0 ? 'A' : stage === 1 ? 'B' : 'F', ranks: ranks.map(([desk, seat_id], i) => ({ desk, seat_id, name: seat_id ?? 'House', worth: 100000 - i })), advance }
	});
	test('before anything is played: the semis to come and the final', () => {
		const b = bracket({ stage_count: 3, stage: 0, phase: 'registration', seats, module_results: [] }, null);
		expect(b.map((s) => [s.short, s.state, s.desks.length])).toEqual([
			['Semi A', 'next', 4],
			['Semi B', 'next', 4],
			['Final', 'next', 4]
		]);
		// Nobody knows the draw yet: open places, not house desks.
		expect(b[0].desks.every((d) => d.open && d.name === 'To be drawn')).toBe(true);
		expect(b[2].desks.map((d) => d.name)).toEqual(['Top two of semi A', 'Top two of semi A', 'Top two of semi B', 'Top two of semi B']);
	});
	test('semi A played, semi B on now: B is the rest of the seats, the final has A’s two', () => {
		const a = result(0, 'semi', [['A', 's1'], ['B', 's3'], ['C', 's2'], ['D', null]], ['s1', 's3']);
		const live = { stage: 1, pub: { desks: [deskView({ desk: 'A', seat_id: 's4', rank: 2 }), deskView({ desk: 'B', seat_id: 's5', rank: 1 })], stage: { n: 2, kind: 'semi' as const, table: 'B' as const, advance: 2 }, clock: { phase: 'trading' as const, label: '', ends_in_ms: 1, stage_ends_in_ms: 1 } } };
		const b = bracket({ stage_count: 3, stage: 1, phase: 'running', seats, module_results: [a] }, live);
		expect(b[0].state).toBe('done');
		expect(b[0].desks.filter((d) => d.through).map((d) => d.seat_id)).toEqual(['s1', 's3']);
		expect(b[0].desks[3].filler).toBe(true);
		expect(b[1].state).toBe('now');
		expect(b[1].desks.map((d) => d.seat_id)).toEqual(['s5', 's4']);
		expect(b[2].desks.map((d) => d.seat_id ?? d.name)).toEqual(['s1', 's3', 'Top two of semi B', 'Top two of semi B']);
		// Before semi B starts, its seats are the ones not at semi A.
		const between = bracket({ stage_count: 3, stage: 1, phase: 'intermission', seats, module_results: [a] }, null);
		expect(between[1].desks.map((d) => d.seat_id ?? d.name)).toEqual(['s4', 's5', 's6', 'House desk']);
	});
	test('one table for four seats or fewer; the champion from the final', () => {
		const f = result(0, 'final', [['C', 's2'], ['A', 's1']], []);
		const b = bracket({ stage_count: 1, stage: 0, phase: 'finished', seats: seats.slice(0, 2), module_results: [f] }, null);
		expect(b).toHaveLength(1);
		expect(b[0].state).toBe('done');
		expect(champion({ module_results: [f] })).toEqual({ seat_id: 's2', name: 's2', worth: 100000 });
		expect(champion({ module_results: [] })).toBeNull();
		expect(readSummary(f.summary).by_role.maker).toEqual({ agents: 0, pnl: 0, wages: 0 });
	});
});

describe('the console', () => {
	test('a hire is checked as the game checks it', () => {
		expect(hireProblem(state(), 'maker', 'NET', 20000)).toBeNull();
		expect(hireProblem(state(), 'arb', 'NET', 20000)?.code).toBe('bad_target');
		expect(hireProblem(state(), 'scout', 'OIL/GAS', 0)?.text).toBe('A scout works a sector, not "OIL/GAS"');
		expect(hireProblem(state(), 'trend', 'BOT', 20000)).toEqual({ code: 'not_listed', text: 'BOT is not listed yet' });
		expect(hireProblem(state(), 'maker', 'NET', 50000)?.code).toBe('bad_capital');
		expect(hireProblem(state({ desk: { treasury: 20050 } }), 'maker', 'NET', 20000)).toEqual({ code: 'treasury_short', text: 'Treasury short by 50' });
		expect(hireProblem(state({ desk: { treasury: 50, agents: [] } }), 'scout', 'tech', 20000)).toEqual({ code: 'treasury_short', text: 'Treasury short by 50' });
		expect(hireProblem(state({ desk: { arrears: true, treasury: -10 } }), 'maker', 'NET', 2000)?.code).toBe('arrears');
		expect(hireProblem(state({ desk: { agents: [agent({ role: 'scout' })] } }), 'scout', 'tech', 0)?.code).toBe('role_full');
		expect(hireProblem(state({ desk: { agents: [agent(), agent(), agent({ role: 'maker' }), agent({ role: 'arb' })] } }), 'maker', 'NET', 2000)?.code).toBe('too_many_agents');
		expect(hireProblem(state({ phase: 'over' }), 'maker', 'NET', 2000)?.code).toBe('stage_over');
	});
	test('fund, withdraw, move and recall', () => {
		const a = agent({ capital: 35000 });
		expect(fundProblem(state(), a, 10000)?.code).toBe('over_max_capital');
		expect(fundProblem(state(), agent({ role: 'scout' }), 1000)?.code).toBe('scout');
		expect(fundProblem(state(), agent({ status: 'closing' }), 1000)).toEqual({ code: 'agent_busy', text: 'B1 is closing' });
		expect(withdrawProblem(state(), a, 50, 1000)?.code).toBe('bad_amount');
		expect(withdrawProblem(state(), a, 5000, 1200)).toEqual({ code: 'insufficient_free', text: 'B1 can free at most 1,200 now' });
		expect(withdrawProblem(state(), a, 1000, 1200)).toBeNull();
		expect(moveProblem(state(), a, 'NET')?.code).toBe('same_target');
		expect(moveProblem(state(), a, 'tech')?.code).toBe('bad_target');
		expect(moveProblem(state(), agent({ role: 'scout', target: 'tech' }), 'farm')).toBeNull();
		expect(recallProblem(state(), agent({ status: 'moving' }))).toBeNull();
		expect(recallProblem(state(), agent({ status: 'closing' }))?.text).toBe('B1 is already closing');
		expect(recallProblem(state({ desk: { arrears: true, treasury: -5 } }), a)).toBeNull();
	});
	test('a refusal from the server, in its parts', () => {
		expect(readRefusal('treasury_short: Treasury short by 2,300')).toEqual({ code: 'treasury_short', text: 'Treasury short by 2,300' });
		expect(readRefusal('Something odd.')).toEqual({ code: 'refused', text: 'Something odd' });
	});
	test('amount presets inside the limits', () => {
		expect(capitalChoices({ min_capital: 2000, max_capital: 40000 })).toEqual([2000, 5000, 10000, 20000, 30000, 40000]);
		expect(capitalChoices({ min_capital: 100, max_capital: 8000 })).toEqual([100, 5000, 8000]);
	});
	test('what each order cost, newest first, for one desk', () => {
		const rows = costRows(
			[
				ev(1, 'hired', 1000, { desk: 'B', role: 'maker', target: 'ORE', amount: 20000, fee: 100, by: 'console' }),
				ev(2, 'hired', 1000, { desk: 'C', role: 'maker', target: 'ORE', amount: 20000, fee: 100 }),
				ev(3, 'moved', 2000, { desk: 'B', agent_id: 'B1', from: 'ORE', to: 'CRN', fee: 100, by: 'house' })
			],
			'B'
		);
		expect(rows.map((r) => [r.op, r.what, r.fee, r.by])).toEqual([
			['move', 'B1 ORE → CRN', 100, 'house'],
			['hire', 'maker ORE 20k', 100, 'console']
		]);
	});
});
