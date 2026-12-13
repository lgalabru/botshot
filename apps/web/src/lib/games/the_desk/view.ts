// The Desk's document read into typed shapes with safe defaults, and the pure functions that turn
// it into what the components draw: the worth race and its chart, each desk's agent rows, the
// market tiles with what is coming and what just landed, the radio, the bracket, the banner
// moments, and the console's checks that say why an order would be refused before it is sent.
// No Svelte here, so all of it is unit-tested.

import type { DocEvent, Json, MatchView, ModuleStageResult, Settings } from '../../api/types.ts';
import type { ChartMarker } from '../../show/PriceChart.svelte';
import type { Moment } from '../../show/moments.ts';
import type {
	AgentStatus,
	AgentView,
	BoardRow,
	CallStatus,
	Control,
	Desk,
	DeskAdmin,
	DeskClock,
	DeskMine,
	DeskPublic,
	DeskSettings,
	DeskUsage,
	DeskView,
	Fees,
	GoneWhy,
	LastCall,
	LastChange,
	LedgerCheck,
	Look,
	MarketView,
	Phase,
	RadioLine,
	RankRow,
	ResultDetail,
	ResultSummary,
	Role,
	ScoutReport,
	Upcoming,
	Wages
} from './types.ts';

// --- Reading ---

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (v != null && typeof v === 'object' && !Array.isArray(v) ? (v as Obj) : {});
const arr = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
const num = (v: unknown, d = 0): number => (typeof v === 'number' && Number.isFinite(v) ? v : d);
const numOrNull = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null);
const str = (v: unknown, d = ''): string => (typeof v === 'string' ? v : d);
const strOrNull = (v: unknown): string | null => (typeof v === 'string' ? v : null);
const oneOf = <T extends string>(v: unknown, all: readonly T[], d: T): T => (all.includes(v as T) ? (v as T) : d);
const detailOf = (v: unknown): Record<string, Json> => obj(v) as Record<string, Json>;

export const DESKS: readonly Desk[] = ['A', 'B', 'C', 'D'];
export const ROLES: readonly Role[] = ['maker', 'trend', 'arb', 'scout'];
const LOOKS: readonly Look[] = ['trending_up', 'trending_down', 'ranging', 'volatile', 'halted', 'unlisted'];
const STATUSES: readonly AgentStatus[] = ['working', 'moving', 'closing', 'gone'];
const GONE: readonly GoneWhy[] = ['recall', 'blown_out', 'walkout', 'disqualified'];
const CALLS: readonly CallStatus[] = ['ok', 'invalid', 'late', 'failed', 'superseded'];
const desk = (v: unknown): Desk => oneOf(v, DESKS, 'A');
const control = (v: unknown): Control => (v === 'console' ? 'console' : 'house');

function readAgent(v: unknown): AgentView | null {
	const a = obj(v);
	if (typeof a.agent_id !== 'string') return null;
	return {
		agent_id: a.agent_id,
		role: oneOf(a.role, ROLES, 'maker'),
		target: str(a.target),
		status: oneOf(a.status, STATUSES, 'working'),
		capital: num(a.capital),
		equity: num(a.equity),
		pnl: num(a.pnl),
		pnl_60s: num(a.pnl_60s),
		exposure: num(a.exposure),
		wage: num(a.wage),
		wages_paid: num(a.wages_paid),
		hired_ms: num(a.hired_ms),
		gone_ms: numOrNull(a.gone_ms),
		gone_why: a.gone_why == null ? null : oneOf(a.gone_why, GONE, 'recall')
	};
}

function readDesk(v: unknown): DeskView | null {
	const d = obj(v);
	if (typeof d.desk !== 'string') return null;
	return {
		desk: desk(d.desk),
		seat_id: strOrNull(d.seat_id),
		name: str(d.name, `Desk ${d.desk}`),
		entry: str(d.entry),
		control: control(d.control),
		thinking: d.thinking === true,
		rank: num(d.rank),
		arrears: d.arrears === true,
		orders: num(d.orders),
		worth: num(d.worth),
		treasury: num(d.treasury),
		trading_pnl: num(d.trading_pnl),
		wages_paid: num(d.wages_paid),
		fees_paid: num(d.fees_paid),
		agents: arr(d.agents).map(readAgent).filter((a) => a != null)
	};
}

function readMarket(v: unknown): MarketView | null {
	const m = obj(v);
	if (typeof m.sym !== 'string') return null;
	const lc = obj(m.last_change);
	return {
		sym: m.sym,
		name: str(m.name, m.sym),
		sector: str(m.sector),
		book: m.book === 'thin' ? 'thin' : 'thick',
		pair: strOrNull(m.pair),
		status: oneOf(m.status, ['trading', 'halted', 'unlisted'] as const, 'trading'),
		look: oneOf(m.look, LOOKS, 'ranging'),
		mark: numOrNull(m.mark),
		change_60s: num(m.change_60s),
		change_5m: num(m.change_5m),
		vol_60s: num(m.vol_60s),
		spread_bps: numOrNull(m.spread_bps),
		agents: arr(m.agents)
			.map((x) => obj(x))
			.filter((x) => typeof x.agent_id === 'string')
			.map((x) => ({ agent_id: x.agent_id as string, desk: desk(x.desk), role: oneOf(x.role, ROLES, 'maker') })),
		last_change: typeof lc.kind === 'string' ? { kind: lc.kind, detail: detailOf(lc.detail), at_ms: num(lc.at_ms) } : null
	};
}

function readClock(v: unknown): DeskClock {
	const c = obj(v);
	return {
		phase: oneOf(c.phase, ['setup', 'trading', 'over'] as const, 'setup'),
		label: str(c.label),
		ends_in_ms: numOrNull(c.ends_in_ms),
		stage_ends_in_ms: numOrNull(c.stage_ends_in_ms)
	};
}

const DEFAULT_FEES: Fees = { hire: 50, fund: 25, withdraw: 25, move: 50, recall: 25 };
const DEFAULT_WAGES: Wages = { maker: 20, trend: 20, arb: 30, scout: 10 };

export function readPublic(pub: Json): DeskPublic {
	const p = obj(pub);
	const st = obj(p.stage);
	const fees = obj(p.fees);
	const wages = obj(p.wages);
	const leader = obj(p.leader);
	return {
		clock: readClock(p.clock),
		board: arr(p.board)
			.map((x): BoardRow | null => {
				const r = obj(x);
				if (typeof r.seat_id !== 'string') return null;
				return { seat_id: r.seat_id, rank: num(r.rank), value: num(r.value), label: str(r.label), delta: numOrNull(r.delta), status: oneOf(r.status, ['in', 'out', 'winner'] as const, 'in') };
			})
			.filter((x) => x != null),
		stage: {
			n: num(st.n, 1),
			kind: st.kind === 'semi' ? 'semi' : 'final',
			table: oneOf(st.table, ['A', 'B', 'F'] as const, 'F'),
			advance: num(st.advance)
		},
		desks: arr(p.desks).map(readDesk).filter((d) => d != null),
		markets: arr(p.markets).map(readMarket).filter((m) => m != null),
		upcoming: arr(p.upcoming)
			.map((x): Upcoming | null => {
				const u = obj(x);
				if (typeof u.target !== 'string') return null;
				return { id: num(u.id), kind: str(u.kind), target: u.target, lands_in_ms: num(u.lands_in_ms) };
			})
			.filter((x) => x != null),
		radio: arr(p.radio)
			.map((x): RadioLine | null => {
				const r = obj(x);
				if (typeof r.desk !== 'string') return null;
				return { at_ms: num(r.at_ms), desk: desk(r.desk), by: control(r.by), text: str(r.text), orders: arr(r.orders).filter((o): o is string => typeof o === 'string') };
			})
			.filter((x) => x != null),
		fees: Object.fromEntries(Object.entries(DEFAULT_FEES).map(([k, d]) => [k, num(fees[k], d)])) as Fees,
		wages: Object.fromEntries(Object.entries(DEFAULT_WAGES).map(([k, d]) => [k, num(wages[k], d)])) as Wages,
		leader: typeof leader.desk === 'string' ? { desk: desk(leader.desk), since_ms: num(leader.since_ms), why: str(leader.why) } : null
	};
}

export function readMine(mine: Json | null): DeskMine | null {
	if (mine == null) return null;
	const m = obj(mine);
	if (!('scout_reports' in m) && !('free' in m)) return null;
	const free: Record<string, number> = {};
	for (const [k, v] of Object.entries(obj(m.free))) free[k] = num(v);
	return {
		desk: typeof m.desk === 'string' ? desk(m.desk) : null,
		control: control(m.control),
		free,
		scout_reports: arr(m.scout_reports)
			.map((x): ScoutReport | null => {
				const r = obj(x);
				if (typeof r.target !== 'string') return null;
				return { id: num(r.id), kind: str(r.kind), target: r.target, lands_at_ms: num(r.lands_at_ms), detail: detailOf(r.detail) };
			})
			.filter((x) => x != null),
		last_call: readCall(m.last_call)
	};
}

function readCall(v: unknown): LastCall | null {
	const call = obj(v);
	if (typeof call.call_id !== 'string') return null;
	return { call_id: call.call_id, status: oneOf(call.status, CALLS, 'ok'), latency_ms: num(call.latency_ms), answer: (call.answer ?? null) as Json, at_ms: num(call.at_ms) };
}

const USAGE_KEYS = ['calls', 'ok', 'late', 'invalid', 'failed', 'superseded', 'discarded', 'prompt_tokens', 'completion_tokens', 'cost_usd'] as const;

function readUsage(v: unknown): DeskUsage {
	const u = obj(v);
	return Object.fromEntries(USAGE_KEYS.map((k) => [k, num(u[k])])) as unknown as DeskUsage;
}

/** Per desk, from an object keyed by desk letter; other keys are dropped. */
function byDesk<T>(v: unknown, read: (x: unknown) => T): Partial<Record<Desk, T>> {
	const out: Partial<Record<Desk, T>> = {};
	for (const [k, x] of Object.entries(obj(v))) if ((DESKS as readonly string[]).includes(k)) out[k as Desk] = read(x);
	return out;
}

export function readLedger(v: unknown): LedgerCheck {
	const l = obj(v);
	return {
		treasuries: num(l.treasuries),
		agents: num(l.agents),
		wages: num(l.wages),
		order_fees: num(l.order_fees),
		total: num(l.total),
		exchange_cash_zero: l.exchange_cash_zero === true,
		positions_net_zero: l.positions_net_zero === true,
		mirrors: l.mirrors === true,
		ok: l.ok === true
	};
}

export function readAdmin(admin: Json | null): DeskAdmin | null {
	if (admin == null) return null;
	const a = obj(admin);
	if (!('schedule' in a)) return null;
	const strings = (v: unknown) => Object.fromEntries(Object.entries(obj(v)).map(([k, x]) => [k, str(x)]));
	const numbers = (v: unknown) => Object.fromEntries(Object.entries(obj(v)).map(([k, x]) => [k, num(x)]));
	return {
		characters: strings(a.characters),
		fair: numbers(a.fair),
		gaps: numbers(a.gaps),
		schedule: arr(a.schedule)
			.map((x) => obj(x))
			.filter((x) => typeof x.target === 'string')
			.map((x) => ({ id: num(x.id), kind: str(x.kind), target: x.target as string, at_ms: num(x.at_ms), detail: detailOf(x.detail), landed: x.landed === true })),
		ledger: readLedger(a.ledger),
		last_prompts: strings(a.last_prompts),
		usage: byDesk(a.usage, readUsage),
		last_calls: byDesk(a.last_calls, readCall)
	};
}

export function readSettings(s: Settings | null | undefined): DeskSettings {
	const o = (s ?? {}) as Obj;
	return {
		tempo: num(o.tempo, 1),
		setup_s: num(o.setup_s, 30),
		semi_s: num(o.semi_s, 1200),
		final_s: num(o.final_s, 1200),
		max_agents: num(o.max_agents, 8),
		max_per_role: num(o.max_per_role, 4),
		max_scouts: num(o.max_scouts, 2),
		start_treasury: num(o.start_treasury, 100000),
		min_capital: num(o.min_capital, 2000),
		max_capital: num(o.max_capital, 40000),
		leverage: num(o.leverage, 3),
		blowout_frac: num(o.blowout_frac, 0.4),
		public_lead_s: num(o.public_lead_s, 5),
		scout_lead_s: num(o.scout_lead_s, 60),
		listing_notice_s: num(o.listing_notice_s, 90),
		halt_s: num(o.halt_s, 45),
		console_idle_s: num(o.console_idle_s, 45),
		arrears_grace_s: num(o.arrears_grace_s, 20),
		model: str(o.model, 'test')
	};
}

export function readDetail(v: Json): ResultDetail {
	const d = obj(v);
	const keys: (keyof ResultDetail)[] = [
		'worth', 'treasury', 'agents_equity', 'trading_pnl', 'wages', 'fees', 'exchange_fees', 'hires', 'funds', 'withdraws', 'moves', 'recalls',
		'blown_out', 'walkouts', 'rejected', 'peak_worth', 'console_ms', 'house_calls', 'late', 'invalid', 'failed', 'superseded', 'discarded',
		'prompt_tokens', 'completion_tokens', 'cost_usd', 'scout_reports', 'gone', 'scouts'
	];
	return Object.fromEntries(keys.map((k) => [k, num(d[k])])) as unknown as ResultDetail;
}

export function readSummary(v: Json): ResultSummary {
	const s = obj(v);
	const roles = obj(s.by_role);
	return {
		kind: s.kind === 'semi' ? 'semi' : 'final',
		table: oneOf(s.table, ['A', 'B', 'F'] as const, 'F'),
		ranks: arr(s.ranks)
			.map((x): RankRow | null => {
				const r = obj(x);
				if (typeof r.desk !== 'string') return null;
				return { desk: desk(r.desk), seat_id: strOrNull(r.seat_id), name: str(r.name, `Desk ${r.desk}`), worth: num(r.worth) };
			})
			.filter((x) => x != null),
		advance: arr(s.advance).filter((x): x is string => typeof x === 'string'),
		fillers: arr(s.fillers).filter((x): x is string => typeof x === 'string'),
		changes: num(s.changes),
		by_role: Object.fromEntries(
			ROLES.map((r) => {
				const x = obj(roles[r]);
				return [r, { agents: num(x.agents), pnl: num(x.pnl), wages: num(x.wages) }];
			})
		) as ResultSummary['by_role'],
		house_calls: num(s.house_calls),
		cost_usd: num(s.cost_usd)
	};
}

// --- Words and numbers ---

/** Whole credits: "100,000". */
export function credits(n: number): string {
	return Math.round(n).toLocaleString('en-US');
}

/** "+1,240", "−310", "0": a real minus sign. */
export function signedCredits(n: number): string {
	const r = Math.round(n);
	if (r > 0) return `+${credits(r)}`;
	if (r < 0) return `−${credits(-r)}`;
	return '0';
}

/** Short credits for tight places: "33k", "2.5k", "900". */
export function kilo(n: number): string {
	const a = Math.abs(n);
	const sign = n < 0 ? '−' : '';
	if (a >= 1e6) return `${sign}${(a / 1e6).toFixed(a >= 1e7 ? 0 : 1)}M`;
	if (a >= 10000) return `${sign}${Math.round(a / 1000)}k`;
	if (a >= 1000) return `${sign}${(a / 1000).toFixed(1).replace(/\.0$/, '')}k`;
	return `${sign}${Math.round(a)}`;
}

/** A percent with its sign: "+1.25%", "−0.40%". */
export function pct(n: number, digits = 2): string {
	const v = Number(n.toFixed(digits));
	if (v > 0) return `+${v.toFixed(digits)}%`;
	if (v < 0) return `−${(-v).toFixed(digits)}%`;
	return `${(0).toFixed(digits)}%`;
}

/** A mark: two decimals under 1,000. */
export function markText(m: number | null): string {
	if (m == null) return '—';
	return m >= 1000 ? credits(m) : m.toFixed(2);
}

export const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** "1st", "2nd". */
export function ordinal(n: number): string {
	const s = ['th', 'st', 'nd', 'rd'];
	const v = n % 100;
	return `${n}${s[(v - 20) % 10] ?? s[v] ?? s[0]}`;
}

/** "0:42"; whole seconds, rounded up, so a countdown reaches 0:00 as the thing lands. */
export function secs(ms: number): string {
	const total = Math.max(0, Math.ceil(ms / 1000));
	return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, '0')}`;
}

/** Each desk's own colour, from the shared seat palette (tuned for both themes). Four desks at a
 *  table, so a fixed slot per letter keeps them apart; seats keep their own colour elsewhere. */
const DESK_SLOT: Record<Desk, number> = { A: 0, B: 1, C: 6, D: 4 };
export const deskColor = (d: Desk) => `var(--seat-${DESK_SLOT[d]})`;

export const ROLE_SHORT: Record<Role, string> = { maker: 'MK', trend: 'TR', arb: 'AR', scout: 'SC' };
export const ROLE_WORDS: Record<Role, string> = { maker: 'Maker', trend: 'Trend', arb: 'Arb', scout: 'Scout' };
export const ROLE_HINT: Record<Role, string> = {
	maker: 'Quotes both sides; earns on calm, ranging books',
	trend: 'Follows a move; earns on trends and listings',
	arb: 'Trades a linked pair against itself',
	scout: 'Trades nothing; reports changes in its sector early'
};

export const LOOK_WORDS: Record<Look, string> = {
	trending_up: 'Trending up',
	trending_down: 'Trending down',
	ranging: 'Ranging',
	volatile: 'Volatile',
	halted: 'Halted',
	unlisted: 'Not listed'
};
/** The same, short enough for a market tile. */
export const LOOK_SHORT: Record<Look, string> = {
	trending_up: 'Trend up',
	trending_down: 'Trend down',
	ranging: 'Ranging',
	volatile: 'Volatile',
	halted: 'Halted',
	unlisted: 'Not listed'
};
export const LOOK_ICON: Record<Look, string> = { trending_up: '↗', trending_down: '↘', ranging: '≈', volatile: '⚡', halted: '‖', unlisted: '·' };

/** A scheduled change, in a word. */
export const KIND_WORDS: Record<string, string> = {
	listing: 'Listing',
	halt: 'Halt',
	vol_shift: 'Vol shift',
	trend_turn: 'Turn',
	decouple: 'Decouple',
	// As landed
	listed: 'Listed',
	halted: 'Halted',
	resumed: 'Reopened',
	decoupled: 'Decoupling'
};
export const kindWord = (k: string) => KIND_WORDS[k] ?? k.replace(/_/g, ' ');

export const WHY_WORDS: Record<GoneWhy, string> = { recall: 'recalled', blown_out: 'blown out', walkout: 'walked out', disqualified: 'disqualified' };

export const SECTORS = ['energy', 'metals', 'farm', 'tech'] as const;
export const PAIRS = ['OIL/GAS', 'CUP/TIN'] as const;

export type TargetKind = 'market' | 'pair' | 'sector';
export function targetKind(target: string): TargetKind {
	if (target.includes('/')) return 'pair';
	if ((SECTORS as readonly string[]).includes(target)) return 'sector';
	return 'market';
}
export function rolesFor(kind: TargetKind): Role[] {
	return kind === 'market' ? ['maker', 'trend'] : kind === 'pair' ? ['arb'] : ['scout'];
}
/** Whether an agent on `target` works market `sym` (a pair covers both legs). */
export function worksOn(target: string, sym: string): boolean {
	return target === sym || (target.includes('/') && target.split('/').includes(sym));
}

/** "Semi-final A", "The final". */
export function stageTitle(stage: { kind: string; table: string }): string {
	return stage.kind === 'semi' ? `Semi-final ${stage.table}` : 'The final';
}

// --- The worth race ---

/** Each desk's worth series as `[t_ms, worth]`. */
export function worthLines(series: Record<string, Json[]>, desks: readonly Desk[]): Map<Desk, [number, number][]> {
	const out = new Map<Desk, [number, number][]>();
	for (const d of desks) {
		const pts: [number, number][] = [];
		for (const p of series[`worth:${d}`] ?? []) if (Array.isArray(p) && typeof p[0] === 'number' && typeof p[1] === 'number') pts.push([p[0], p[1]]);
		out.set(d, pts);
	}
	return out;
}

export type Dir = 'up' | 'down' | 'flat';

/** Which way a series went over the last `windowMs`: by at least `minMove` (absolute). */
export function direction(points: [number, number][], windowMs = 10_000, minMove = 15): Dir {
	if (points.length < 2) return 'flat';
	const [tEnd, vEnd] = points[points.length - 1];
	let before = points[0][1];
	for (let i = points.length - 2; i >= 0; i--) {
		before = points[i][1];
		if (points[i][0] <= tEnd - windowMs) break;
	}
	const d = vEnd - before;
	return Math.abs(d) < minMove ? 'flat' : d > 0 ? 'up' : 'down';
}

export interface RaceRow {
	desk: Desk;
	seat_id: string | null;
	name: string;
	worth: number;
	delta: number;
	rank: number;
	dir: Dir;
	control: Control;
	leader: boolean;
}

/** The desks, richest first, with their change since the start and the way they are going. */
export function raceRows(pub: Pick<DeskPublic, 'desks' | 'leader'>, lines: Map<Desk, [number, number][]>, start: number): RaceRow[] {
	return [...pub.desks]
		.sort((a, b) => b.worth - a.worth || a.desk.localeCompare(b.desk))
		.map((d, i) => ({
			desk: d.desk,
			seat_id: d.seat_id,
			name: d.name,
			worth: d.worth,
			delta: d.worth - start,
			rank: i + 1,
			dir: direction(lines.get(d.desk) ?? []),
			control: d.control,
			leader: pub.leader?.desk === d.desk
		}));
}

const LANDED = new Set(['listed', 'halted', 'resumed', 'vol_shift', 'trend_turn', 'decoupled']);

/** The exchange's changes as flags on the worth chart: halts, gaps, listings, turns. */
export function changeMarkers(events: DocEvent[], max = 14): ChartMarker[] {
	const out: ChartMarker[] = [];
	for (const e of events) {
		if (!LANDED.has(e.kind)) continue;
		const target = str(obj(e.data).target);
		const strong = e.kind === 'halted' || e.kind === 'resumed';
		out.push({ x: e.at_ms, label: `${kindWord(e.kind).toUpperCase()} ${target}`.trim(), color: strong ? 'var(--warn)' : 'var(--text-3)', strong });
	}
	return out.slice(-max);
}

/** "for 1:20": how long the leader has led, in show time. */
export function leadFor(leader: { since_ms: number } | null, now: number): string | null {
	if (!leader) return null;
	return secs(Math.max(0, now - leader.since_ms));
}

// --- Desks and agents ---

/** How long a gone agent's row stays, greyed with its final profit, before it leaves. */
export const GONE_SHOW_MS = 12_000;

export interface AgentRow extends AgentView {
	/** Where a moving agent is going. */
	to: string | null;
	/** Gone: greyed, with its final profit. */
	gone: boolean;
	dir: Dir;
}

/** Where each moving agent is headed, from the latest `moved` event for it. */
export function moveTargets(events: DocEvent[]): Map<string, string> {
	const out = new Map<string, string>();
	for (const e of events) {
		if (e.kind !== 'moved') continue;
		const d = obj(e.data);
		if (typeof d.agent_id === 'string' && typeof d.to === 'string') out.set(d.agent_id, d.to);
	}
	return out;
}

/** The rows a desk column shows: agents at work, and those gone in the last moments. */
export function agentRows(d: Pick<DeskView, 'agents'>, now: number, moves: Map<string, string>, over = false): { rows: AgentRow[]; hiddenGone: number } {
	const rows: AgentRow[] = [];
	let hiddenGone = 0;
	for (const a of d.agents) {
		const gone = a.status === 'gone';
		// At the bell nothing leaves any more: the last gone ones stay for the record.
		if (gone && !over && (a.gone_ms == null || now - a.gone_ms > GONE_SHOW_MS)) {
			hiddenGone++;
			continue;
		}
		const dir: Dir = gone || a.role === 'scout' ? 'flat' : Math.abs(a.pnl_60s) < 5 ? 'flat' : a.pnl_60s > 0 ? 'up' : 'down';
		rows.push({ ...a, gone, to: a.status === 'moving' ? (moves.get(a.agent_id) ?? null) : null, dir });
	}
	return { rows, hiddenGone };
}

/** Wages a desk pays a minute of show clock now: working and moving agents are paid. */
export function wagesPerMin(d: Pick<DeskView, 'agents'>, tempo: number): number {
	return d.agents.filter((a) => a.status === 'working' || a.status === 'moving').reduce((s, a) => s + a.wage * tempo, 0);
}

export const activeAgents = (d: Pick<DeskView, 'agents'>) => d.agents.filter((a) => a.status !== 'gone');

export type DeskFlag = 'arrears' | 'blown' | 'walkout' | null;

/** What a desk column says about money trouble: in arrears now, or an agent blown out or
 *  walked out within the last moments. */
export function deskFlag(d: Pick<DeskView, 'arrears' | 'agents'>, now: number): DeskFlag {
	if (d.arrears) return 'arrears';
	const recent = d.agents.filter((a) => a.gone_ms != null && now - a.gone_ms <= GONE_SHOW_MS);
	if (recent.some((a) => a.gone_why === 'blown_out')) return 'blown';
	if (recent.some((a) => a.gone_why === 'walkout')) return 'walkout';
	return null;
}

// --- Markets ---

/** The last `n` marks of a market. */
export function markSpark(series: Record<string, Json[]>, sym: string, n = 45): number[] {
	const pts = series[`mark:${sym}`] ?? [];
	const out: number[] = [];
	for (const p of pts.slice(-n)) if (Array.isArray(p) && typeof p[1] === 'number') out.push(p[1]);
	return out;
}

export interface SectorGroup {
	sector: string;
	markets: MarketView[];
}

/** Markets by sector, in the document's order (energy, metals, farm, tech). */
export function sectorGroups(markets: MarketView[]): SectorGroup[] {
	const out: SectorGroup[] = [];
	for (const m of markets) {
		const g = out.find((x) => x.sector === m.sector);
		if (g) g.markets.push(m);
		else out.push({ sector: m.sector, markets: [m] });
	}
	return out;
}

/** How long a landed change keeps its mark on a tile. */
export const FRESH_MS = 10_000;

export interface TileState {
	/** An announced change on this market (or its pair): the tile flashes and counts down. */
	coming: { kind: string; inMs: number } | null;
	/** Halted: time to the reopening. */
	haltLeftMs: number | null;
	/** Just reopened with a gap: percent, signed. */
	gap: number | null;
	/** Just landed: a word for the tile. */
	landed: { kind: string; text: string } | null;
	/** Listed within the last moments: it glows. */
	fresh: boolean;
}

function gapPct(detail: Record<string, Json>): number | null {
	const g = detail.gap_pct;
	return typeof g === 'number' && Number.isFinite(g) ? g : null;
}

/** What a tile shows about changes: coming, in force, or just landed. */
export function tileState(m: MarketView, upcoming: Upcoming[], now: number): TileState {
	const next = upcoming.filter((u) => worksOn(u.target, m.sym) || u.target === m.sym).sort((a, b) => a.lands_in_ms - b.lands_in_ms)[0];
	const lc: LastChange | null = m.last_change;
	const age = lc ? now - lc.at_ms : Infinity;
	let haltLeftMs: number | null = null;
	if (m.status === 'halted') {
		const haltS = lc?.kind === 'halted' ? num(lc.detail.halt_s, 0) : 0;
		haltLeftMs = lc?.kind === 'halted' && haltS > 0 ? Math.max(0, lc.at_ms + haltS * 1000 - now) : null;
	}
	const gap = lc && lc.kind === 'resumed' && age <= FRESH_MS ? gapPct(lc.detail) : null;
	let landed: TileState['landed'] = null;
	if (lc && age <= FRESH_MS && lc.kind !== 'halted' && lc.kind !== 'resumed') {
		const d = lc.detail;
		const text =
			lc.kind === 'listed'
				? `New · ${d.dir === 'down' ? 'falling' : 'rising'}`
				: lc.kind === 'vol_shift'
					? num(d.factor, 1) > 1
						? `Vol ×${num(d.factor, 1)}`
						: 'Calmer'
					: lc.kind === 'trend_turn'
						? `Turns ${d.dir === 'down' ? 'down' : 'up'}`
						: lc.kind === 'decoupled'
							? `Pair apart ${typeof d.gap_pct === 'number' ? pct(d.gap_pct, 1) : ''}`.trim()
							: kindWord(lc.kind);
		landed = { kind: lc.kind, text };
	}
	return {
		coming: next ? { kind: next.kind, inMs: next.lands_in_ms } : null,
		haltLeftMs,
		gap,
		landed,
		fresh: lc?.kind === 'listed' && age <= FRESH_MS * 2
	};
}

/** Dots on a tile: each desk with agents there, with its roles. */
export function deskDots(m: Pick<MarketView, 'agents'>): { desk: Desk; roles: Role[] }[] {
	const out: { desk: Desk; roles: Role[] }[] = [];
	for (const a of m.agents) {
		const g = out.find((x) => x.desk === a.desk);
		if (g) g.roles.push(a.role);
		else out.push({ desk: a.desk, roles: [a.role] });
	}
	return out.sort((a, b) => a.desk.localeCompare(b.desk));
}

// --- What is coming ---

export interface ComingRow {
	key: string;
	kind: string;
	target: string;
	inMs: number;
	/** From the desk's own scout, before the public warning. */
	scout: boolean;
	detail: string | null;
}

/** A scheduled change's detail in words: "for 45 s, gap −6%". */
export function detailWords(kind: string, detail: Record<string, Json>): string | null {
	const n = (k: string) => (typeof detail[k] === 'number' ? (detail[k] as number) : null);
	switch (kind) {
		case 'halt': {
			const s = n('halt_s');
			const g = n('gap_pct');
			return [s != null ? `for ${Math.round(s)} s` : null, g != null ? `gap ${pct(g, 1)}` : null].filter(Boolean).join(', ') || null;
		}
		case 'listing':
			return detail.dir === 'down' ? 'lists falling' : detail.dir === 'up' ? 'lists rising' : null;
		case 'vol_shift': {
			const f = n('factor');
			return f != null ? (f > 1 ? `volatility ×${f}` : 'volatility back to base') : null;
		}
		case 'trend_turn':
			return detail.to ? `from ${String(detail.from ?? '?').replace('_', ' ')} to ${String(detail.to).replace('_', ' ')}${detail.dir ? ` ${detail.dir}` : ''}` : null;
		case 'decouple': {
			const g = n('gap_pct');
			const s = n('decouple_s');
			return [g != null ? `apart ${pct(g, 1)}` : null, s != null ? `over ${Math.round(s)} s` : null].filter(Boolean).join(' ') || null;
		}
	}
	return null;
}

/** Announced changes, and (for a seat or the organizer) what scouts told a desk ahead of them. */
export function comingRows(upcoming: Upcoming[], reports: ScoutReport[], now: number): ComingRow[] {
	const out: ComingRow[] = upcoming.map((u) => ({ key: `u${u.id}`, kind: u.kind, target: u.target, inMs: u.lands_in_ms, scout: false, detail: null }));
	for (const r of reports) {
		const inMs = r.lands_at_ms - now;
		if (inMs < 0) continue;
		const pub = out.find((x) => x.key === `u${r.id}`);
		const words = detailWords(r.kind, r.detail);
		if (pub) {
			pub.detail = words;
			pub.scout = true;
		} else out.push({ key: `s${r.id}`, kind: r.kind, target: r.target, inMs, scout: true, detail: words });
	}
	return out.sort((a, b) => a.inMs - b.inMs);
}

// --- The radio ---

export interface RadioRow extends RadioLine {
	key: string;
	name: string;
}

export function radioRows(radio: RadioLine[], desks: Pick<DeskView, 'desk' | 'name'>[]): RadioRow[] {
	return radio.map((r, i) => ({ ...r, key: `${r.at_ms}-${r.desk}-${i}`, name: desks.find((d) => d.desk === r.desk)?.name ?? `Desk ${r.desk}` }));
}

// --- Moments ---

/** Lead changes closer together than this show one banner, not a flicker of them. */
export const LEAD_GAP_MS = 20_000;
/** A gap that moves a desk's worth this much gets a banner. */
export const GAP_SHARE = 0.02;

export interface MomentContext {
	stage: number;
	desks: Pick<DeskView, 'desk' | 'seat_id' | 'name'>[];
	seatName: (id: string | null) => string;
	/** Lead changes before this (stage ms) get no banner: at the opening bell every desk is level
	 *  and the lead flips on pennies. */
	quietUntil?: number;
}

const deskOf = (ctx: MomentContext, letter: unknown) => ctx.desks.find((d) => d.desk === letter) ?? null;
const deskLabel = (ctx: MomentContext, letter: unknown) => {
	const d = deskOf(ctx, letter);
	return d ? `${d.name} (${d.desk})` : `Desk ${String(letter)}`;
};

/** Lead changes worth a banner: the first, then only those at least LEAD_GAP_MS after the last
 *  one shown, so a see-saw early in a stage does not flash. Event ids. */
export function shownLeads(events: DocEvent[], quietUntil = 0): Set<number> {
	const out = new Set<number>();
	let last = -Infinity;
	for (const e of events) {
		if (e.kind !== 'lead_change' || e.at_ms < quietUntil) continue;
		if (e.at_ms - last >= LEAD_GAP_MS) {
			out.add(e.id);
			last = e.at_ms;
		}
	}
	return out;
}

/** How a desk lost its last agent, in a few words. */
function emptyWhy(why: unknown): string {
	if (why === 'blown_out') return 'its last agent blew out';
	if (why === 'walkout') return 'its last agent walked out';
	return 'its last agent was recalled';
}

/** One event as a banner, or null. */
export function deskMoment(e: DocEvent, ctx: MomentContext, leads: Set<number>): Moment | null {
	const d = obj(e.data);
	const id = `desk-${ctx.stage}-${e.id}`;
	const seat = (letter: unknown) => deskOf(ctx, letter)?.seat_id ?? null;
	switch (e.kind) {
		case 'stage_started':
			return { id, kind: 'stage', title: e.text.split(':')[0] || 'Stage start', subtitle: (e.text.split(':')[1] ?? '').trim().replace(/^./, (c) => c.toUpperCase()), seatId: null, ms: 2800 };
		case 'lead_change':
			if (!leads.has(e.id)) return null;
			return { id, kind: 'good', title: 'Lead change', subtitle: `${deskLabel(ctx, d.desk)} leads${d.why ? `: ${str(d.why)}` : ''}`, seatId: seat(d.desk), ms: 2600 };
		case 'blown_out':
			return { id, kind: 'eliminated', title: 'Blown out', subtitle: `${deskLabel(ctx, d.desk)}: ${str(d.agent_id)} falls to ${credits(num(d.equity))} of ${credits(num(d.capital))}`, seatId: seat(d.desk), ms: 2800 };
		case 'walkout':
			return { id, kind: 'eliminated', title: 'Walkout', subtitle: e.text, seatId: seat(d.desk), ms: 2800 };
		case 'desk_empty':
			return { id, kind: 'info', title: 'Empty desk', subtitle: `${deskLabel(ctx, d.desk)} has no agents left: ${emptyWhy(d.why)}, ${credits(num(d.treasury))} in cash`, seatId: seat(d.desk), ms: 2600 };
		case 'arrears':
			return { id, kind: 'ruling', title: 'In arrears', subtitle: `${deskLabel(ctx, d.desk)} can't make payroll: treasury ${signedCredits(num(d.treasury))}`, seatId: seat(d.desk), ms: 2400 };
		case 'control':
			return d.control === 'console'
				? { id, kind: 'level', title: 'Live at the desk', subtitle: `A person takes ${deskLabel(ctx, d.desk)}`, seatId: seat(d.desk), ms: 2600 }
				: { id, kind: 'info', title: 'Back to the house', subtitle: `${deskLabel(ctx, d.desk)} goes back to its house desk head${d.cause === 'idle' ? ': the console went quiet' : ''}`, seatId: seat(d.desk), ms: 2200 };
		case 'stage_ended': {
			const ranks = arr(d.ranks).map(String);
			const winner = deskOf(ctx, ranks[0]);
			const through = arr(d.advance).map((s) => ctx.seatName(String(s)));
			if (through.length) {
				return { id, kind: 'stage', title: 'Through to the final', subtitle: `${through.join(' and ')}${winner ? ` · ${winner.name} wins the table` : ''}`, seatId: winner?.seat_id ?? null, ms: 4200 };
			}
			const worths = arr(d.worths);
			const w = winner ? num(worths[DESKS.indexOf(winner.desk)]) : 0;
			return { id, kind: 'winner', title: 'Champion', subtitle: winner ? `${winner.name} wins the final with ${credits(w)}` : e.text, seatId: winner?.seat_id ?? null, ms: 5200 };
		}
	}
	return null;
}

/** Banners for desks a gap moved by GAP_SHARE or more: worth just before a reopening against
 *  worth once it has printed. Waits until the series has a point after the gap. */
export function gapMoments(events: DocEvent[], lines: Map<Desk, [number, number][]>, ctx: MomentContext): Moment[] {
	const out: Moment[] = [];
	for (const e of events) {
		if (e.kind !== 'resumed') continue;
		const d = obj(e.data);
		const target = str(d.target);
		const moves: { desk: Desk; share: number; diff: number }[] = [];
		for (const [letter, pts] of lines) {
			const before = pts.findLast((p) => p[0] < e.at_ms);
			const after = pts.find((p) => p[0] >= e.at_ms + 1000);
			if (!before || !after || before[1] <= 0) continue;
			const diff = after[1] - before[1];
			if (Math.abs(diff) / before[1] >= GAP_SHARE) moves.push({ desk: letter, share: diff / before[1], diff });
		}
		if (!moves.length) continue;
		moves.sort((a, b) => Math.abs(b.share) - Math.abs(a.share));
		const top = moves[0];
		const who = moves.map((m) => `${deskLabel(ctx, m.desk)} ${pct(m.share * 100, 1)} (${signedCredits(m.diff)})`).join(' · ');
		out.push({ id: `gap-${ctx.stage}-${e.id}`, kind: top.diff < 0 ? 'eliminated' : 'good', title: `Gap on ${target}`, subtitle: who, seatId: deskOf(ctx, top.desk)?.seat_id ?? null, ms: 3000 });
	}
	return out;
}

/** The banners among events newer than `afterId`, plus gaps on reopenings newer than it. */
export function deskMoments(events: DocEvent[], afterId: number, lines: Map<Desk, [number, number][]>, ctx: MomentContext, max = 3): Moment[] {
	const leads = shownLeads(events, ctx.quietUntil);
	const fresh = events.filter((e) => e.id > afterId);
	const out: Moment[] = [];
	for (const e of fresh) {
		const m = deskMoment(e, ctx, leads);
		if (m) out.push(m);
	}
	out.push(...gapMoments(fresh, lines, ctx));
	// The stage's result and the champion are never dropped.
	const ends = new Set(fresh.filter((e) => e.kind === 'stage_ended').map((e) => `desk-${ctx.stage}-${e.id}`));
	const keep = out.filter((m) => ends.has(m.id));
	const rest = out.filter((m) => !keep.includes(m));
	return [...rest.slice(Math.max(0, rest.length - max)), ...keep];
}

// --- The bracket ---

export interface BracketDesk {
	seat_id: string | null;
	name: string;
	desk: Desk | null;
	worth: number | null;
	rank: number | null;
	through: boolean;
	filler: boolean;
	/** A place not yet known: "To be drawn", "Top two of semi A". */
	open?: boolean;
}

export interface BracketStage {
	index: number;
	title: string;
	short: string;
	state: 'done' | 'now' | 'next';
	desks: BracketDesk[];
	/** "Top two seats go through", "Winner takes the match". */
	note: string;
}

type SeatLite = Pick<MatchView['seats'][number], 'id' | 'name' | 'kind'>;

/** The whole bracket from finished results, the stage on screen and the roster. */
export function bracket(
	match: { stage_count: number; stage: number; phase: string; seats: SeatLite[]; module_results: ModuleStageResult[] },
	live: { stage: number; pub: Pick<DeskPublic, 'desks' | 'stage' | 'clock'> } | null
): BracketStage[] {
	const seats = match.seats.filter((s) => s.kind !== 'baseline');
	const name = (id: string) => seats.find((s) => s.id === id)?.name ?? id;
	const count = Math.max(1, match.stage_count);
	const results = match.module_results.filter((r) => !r.voided);
	const resultFor = (i: number) => results.find((r) => r.stage === i) ?? null;
	const fromResult = (r: ModuleStageResult): BracketDesk[] => {
		const s = readSummary(r.summary);
		return s.ranks.map((x, k) => ({ seat_id: x.seat_id, name: x.seat_id ? name(x.seat_id) : x.name, desk: x.desk, worth: x.worth, rank: k + 1, through: x.seat_id != null && s.advance.includes(x.seat_id), filler: x.seat_id == null }));
	};
	const fromLive = (pub: Pick<DeskPublic, 'desks'>): BracketDesk[] =>
		[...pub.desks].sort((a, b) => a.rank - b.rank || b.worth - a.worth).map((d) => ({ seat_id: d.seat_id, name: d.seat_id ? name(d.seat_id) : d.name, desk: d.desk, worth: d.worth, rank: d.rank, through: false, filler: d.seat_id == null }));
	const pending = (ids: string[], fill: number, label: (i: number) => string): BracketDesk[] => [
		...ids.map((id) => ({ seat_id: id, name: name(id), desk: null, worth: null, rank: null, through: false, filler: false })),
		...Array.from({ length: Math.max(0, fill - ids.length) }, (_, i) => ({ seat_id: null, name: label(ids.length + i), desk: null, worth: null, rank: null, through: false, filler: false, open: true }))
	];
	const seatsOf = (list: BracketDesk[]) => list.map((d) => d.seat_id).filter((x): x is string => x != null);
	const stateOf = (i: number): BracketStage['state'] => (resultFor(i) ? 'done' : match.phase === 'finished' ? 'done' : i === match.stage && (match.phase === 'running' || match.phase === 'paused') ? 'now' : i < match.stage ? 'done' : 'next');
	const desksAt = (i: number): BracketDesk[] | null => {
		const r = resultFor(i);
		if (r) return fromResult(r);
		if (live && live.stage === i) return fromLive(live.pub);
		return null;
	};

	if (count === 1) {
		return [{ index: 0, title: 'The final', short: 'Final', state: stateOf(0), desks: desksAt(0) ?? pending(seats.map((s) => s.id), 4, () => 'House desk'), note: 'Four desks, one table: the richest at the bell wins' }];
	}
	const a = desksAt(0);
	const b = desksAt(1);
	const aSeats = a ? seatsOf(a) : [];
	const bSeats = b ? seatsOf(b) : a ? seats.map((s) => s.id).filter((id) => !aSeats.includes(id)) : [];
	// The game draws the semi-finals when the first starts; until then the places are open.
	const drawn = () => 'To be drawn';
	const through = (list: BracketDesk[] | null) => (list ? list.filter((d) => d.through).map((d) => d.seat_id!) : []);
	const finalists = [...through(resultFor(0) ? a : null), ...through(resultFor(1) ? b : null)];
	return [
		{ index: 0, title: 'Semi-final A', short: 'Semi A', state: stateOf(0), desks: a ?? pending([], 4, drawn), note: 'Top two seats go through' },
		{ index: 1, title: 'Semi-final B', short: 'Semi B', state: stateOf(1), desks: b ?? pending(bSeats, 4, a ? () => 'House desk' : drawn), note: 'Top two seats go through' },
		{ index: 2, title: 'The final', short: 'Final', state: stateOf(2), desks: desksAt(2) ?? pending(finalists, 4, (i) => (i < 2 ? 'Top two of semi A' : 'Top two of semi B')), note: 'The richest desk at the bell takes the match' }
	];
}

/** The champion, once the final is in. */
export function champion(match: { module_results: ModuleStageResult[] }): { seat_id: string | null; name: string; worth: number } | null {
	const fin = match.module_results.filter((r) => !r.voided).find((r) => readSummary(r.summary).kind === 'final');
	if (!fin) return null;
	const top = readSummary(fin.summary).ranks[0];
	return top ? { seat_id: top.seat_id, name: top.name, worth: top.worth } : null;
}

// --- The console ---

export interface Problem {
	/** The game's error name: "treasury_short". */
	code: string;
	/** Its words: "Treasury short by 2,300". */
	text: string;
}

export interface DeskState {
	phase: Phase;
	desk: Pick<DeskView, 'treasury' | 'arrears' | 'agents'>;
	markets: Pick<MarketView, 'sym' | 'status'>[];
	fees: Fees;
	settings: Pick<DeskSettings, 'min_capital' | 'max_capital' | 'max_agents' | 'max_per_role' | 'max_scouts'>;
}

const over = (s: DeskState): Problem | null => (s.phase === 'over' ? { code: 'stage_over', text: 'The stage is over' } : null);
const arrears = (s: DeskState): Problem | null => (s.desk.arrears || s.desk.treasury < 0 ? { code: 'arrears', text: `The desk is in arrears (${credits(s.desk.treasury)}): only withdraw and recall until the treasury is back above zero` } : null);
const afford = (s: DeskState, amount: number): Problem | null => (s.desk.treasury < amount ? { code: 'treasury_short', text: `Treasury short by ${credits(amount - s.desk.treasury)}` } : null);

function targetProblem(s: DeskState, role: Role, target: string): Problem | null {
	const kind = targetKind(target);
	const want = role === 'maker' || role === 'trend' ? 'market' : role === 'arb' ? 'pair' : 'sector';
	if (kind !== want) {
		const words = want === 'market' ? 'a market' : want === 'pair' ? 'a pair, OIL/GAS or CUP/TIN' : 'a sector';
		return { code: 'bad_target', text: `A ${role} works ${words}, not "${target}"` };
	}
	if (kind === 'market' && s.markets.find((m) => m.sym === target)?.status === 'unlisted') return { code: 'not_listed', text: `${target} is not listed yet` };
	return null;
}

/** Why a hire would be refused, checked as the game checks it, or null. */
export function hireProblem(s: DeskState, role: Role, target: string, capital: number): Problem | null {
	const p = over(s) ?? targetProblem(s, role, target);
	if (p) return p;
	const cap = role === 'scout' ? 0 : capital;
	if (role !== 'scout' && (cap < s.settings.min_capital || cap > s.settings.max_capital)) return { code: 'bad_capital', text: `Capital must be ${credits(s.settings.min_capital)} to ${credits(s.settings.max_capital)}` };
	const active = activeAgents(s.desk);
	if (active.length >= s.settings.max_agents) return { code: 'too_many_agents', text: `A desk may have ${s.settings.max_agents} agents at once` };
	const limit = role === 'scout' ? s.settings.max_scouts : s.settings.max_per_role;
	if (active.filter((a) => a.role === role).length >= limit) return { code: 'role_full', text: `A desk may have ${limit} ${role} agents at once` };
	return arrears(s) ?? afford(s, cap + s.fees.hire);
}

const busy = (a: AgentView): Problem | null =>
	a.status === 'gone' ? { code: 'agent_gone', text: `${a.agent_id} is off the desk` } : a.status === 'moving' || a.status === 'closing' ? { code: 'agent_busy', text: `${a.agent_id} is ${a.status}` } : null;

export function fundProblem(s: DeskState, a: AgentView, amount: number): Problem | null {
	const p = over(s) ?? busy(a);
	if (p) return p;
	if (a.role === 'scout') return { code: 'scout', text: 'A scout holds no capital' };
	if (!(amount > 0)) return { code: 'bad_amount', text: 'The amount must be positive' };
	if (a.capital + amount > s.settings.max_capital) return { code: 'over_max_capital', text: `${a.agent_id} would hold more than ${credits(s.settings.max_capital)}` };
	return arrears(s) ?? afford(s, amount + s.fees.fund);
}

export function withdrawProblem(s: DeskState, a: AgentView, amount: number, free: number | undefined): Problem | null {
	const p = over(s) ?? busy(a);
	if (p) return p;
	if (a.role === 'scout') return { code: 'scout', text: 'A scout holds no capital' };
	if (amount <= s.fees.withdraw) return { code: 'bad_amount', text: `A withdrawal must be more than its fee, ${credits(s.fees.withdraw)}` };
	if (free != null && amount > free) return { code: 'insufficient_free', text: `${a.agent_id} can free at most ${credits(free)} now` };
	return null;
}

export function moveProblem(s: DeskState, a: AgentView, target: string): Problem | null {
	const p = over(s) ?? busy(a) ?? targetProblem(s, a.role, target);
	if (p) return p;
	if (a.target === target) return { code: 'same_target', text: `${a.agent_id} already works ${target}` };
	return arrears(s) ?? afford(s, s.fees.move);
}

export function recallProblem(s: DeskState, a: AgentView): Problem | null {
	const p = over(s);
	if (p) return p;
	if (a.status === 'gone') return { code: 'agent_gone', text: `${a.agent_id} is off the desk` };
	if (a.status === 'closing') return { code: 'agent_busy', text: `${a.agent_id} is already closing` };
	return null;
}

/** A refusal from the server ("treasury_short: Treasury short by 2,300") as name and words. */
export function readRefusal(message: string): Problem {
	const m = /^([a-z_]+):\s*(.*)$/s.exec(message.trim());
	if (m) return { code: m[1], text: m[2].replace(/\.$/, '') };
	return { code: 'refused', text: message.trim().replace(/\.$/, '') || 'Refused' };
}

/** Capital presets the console offers, inside the match's limits. */
export function capitalChoices(s: Pick<DeskSettings, 'min_capital' | 'max_capital'>): number[] {
	const wanted = [s.min_capital, 5000, 10000, 20000, 30000, s.max_capital];
	return [...new Set(wanted.filter((v) => v >= s.min_capital && v <= s.max_capital))].sort((a, b) => a - b);
}

export interface CostRow {
	key: string;
	at_ms: number;
	op: string;
	what: string;
	fee: number;
	by: Control;
}

/** What each of a desk's orders cost, newest first, from the order events. */
export function costRows(events: DocEvent[], letter: Desk, max = 12): CostRow[] {
	const out: CostRow[] = [];
	const OPS: Record<string, string> = { hired: 'hire', funded: 'fund', withdrawn: 'withdraw', moved: 'move', recalled: 'recall' };
	for (const e of events) {
		const op = OPS[e.kind];
		if (!op) continue;
		const d = obj(e.data);
		if (d.desk !== letter) continue;
		const what =
			op === 'hire'
				? `${str(d.role)} ${str(d.target)}${num(d.amount) > 0 ? ` ${kilo(num(d.amount))}` : ''}`
				: op === 'move'
					? `${str(d.agent_id)} ${str(d.from)} → ${str(d.to)}`
					: op === 'recall'
						? `${str(d.agent_id)} off ${str(d.from)}`
						: `${str(d.agent_id)} ${kilo(num(d.amount))}`;
		out.push({ key: `${e.id}`, at_ms: e.at_ms, op, what, fee: num(d.fee), by: control(d.by) });
	}
	return out.reverse().slice(0, max);
}

/** The last refusals sent to this seat, newest first. */
export function refusals(events: DocEvent[], max = 3): { key: string; at_ms: number; text: string }[] {
	return events
		.filter((e) => e.kind === 'rejected')
		.slice(-max)
		.reverse()
		.map((e) => ({ key: `${e.id}`, at_ms: e.at_ms, text: e.text }));
}

export const CALL_WORDS: Record<CallStatus, string> = {
	ok: 'answered',
	invalid: 'could not be read',
	late: 'came too late',
	failed: 'failed',
	superseded: 'set aside: a person took the desk'
};

/** Scout reports in the organizer's view: every desk's, from the private events. */
export function allScoutReports(events: DocEvent[], desks: Pick<DeskView, 'desk' | 'seat_id'>[], now: number): { key: string; desk: Desk | null; text: string; inMs: number }[] {
	return events
		.filter((e) => e.kind === 'scout_report')
		.map((e) => {
			const d = obj(e.data);
			const inMs = num(d.lands_in_ms) - (now - e.at_ms);
			return { key: `${e.id}`, desk: desks.find((x) => x.seat_id === e.seat_id)?.desk ?? null, text: e.text.replace(/^Scout:\s*/, ''), inMs };
		})
		.filter((r) => r.inMs > -20_000)
		.reverse();
}

/** The summary line of an entry: "Brief, 412 bytes · fast · t 0.5". */
export function entryLine(textBytes: number, options: Record<string, unknown>): string {
	const pace = typeof options.pace === 'string' ? options.pace : 'normal';
	const t = typeof options.temperature === 'number' ? options.temperature : 0.5;
	return `Brief, ${textBytes} bytes · ${pace} · t ${t}`;
}

export const PACE_WORDS: Record<string, string> = {
	slow: 'Asked every 2× the think time: fewer turns, fewer fees.',
	normal: 'Asked every think time.',
	fast: 'Asked twice as often: quicker to react, and to churn.'
};
