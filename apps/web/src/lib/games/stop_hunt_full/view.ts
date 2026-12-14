// Stop Hunt's document read into typed shapes with safe defaults, and the pure functions that turn
// it into what the components draw: the corners of the featured match, the strip, the bracket, the
// pools, the moments, the crowd's picks and bracket, the entry's slots and the results. No Svelte
// here, so all of it is unit-tested. Every rule number (caps, budgets, stakes) comes from the
// document or the match settings, never from a constant copied out of the game.

import type { DocEvent, EntrySpec, Json, ModuleEntry, ModuleStageResult, Settings } from '../../api/types.ts';
import type {
	BoardRow,
	Bracket,
	BracketSlot,
	CallStatus,
	Clock,
	Corner,
	CrowdView,
	DecidedBy,
	Faults,
	Fill,
	HuntAdmin,
	HuntPublic,
	HuntSettings,
	HunterView,
	KnockedOut,
	LastCall,
	MarketView,
	MatchStatus,
	MatchView,
	Phase,
	PickPool,
	ResultDetail,
	ResultSummary,
	SeatBrief,
	SeatMine,
	SpectatorMine,
	SpentCause,
	StepPoint,
	TraderView
} from './types.ts';

// --- Reading ---

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (v != null && typeof v === 'object' && !Array.isArray(v) ? (v as Obj) : {});
const arr = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
const num = (v: unknown, d = 0): number => (typeof v === 'number' && Number.isFinite(v) ? v : d);
const numOrNull = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null);
const str = (v: unknown, d = ''): string => (typeof v === 'string' ? v : d);
const strOrNull = (v: unknown): string | null => (typeof v === 'string' ? v : null);
const PHASES: readonly Phase[] = ['picks', 'bout', 'result', 'over'];
const BYS: readonly DecidedBy[] = ['knockout', 'double_knockout', 'equity', 'tiebreak', 'walkover', 'bye', 'disqualified'];
const CAUSES: readonly SpentCause[] = ['notional', 'loss', 'liquidated', 'fault'];
const phase = (v: unknown): Phase => (PHASES.includes(v as Phase) ? (v as Phase) : 'picks');
const decidedBy = (v: unknown): DecidedBy | null => (BYS.includes(v as DecidedBy) ? (v as DecidedBy) : null);
const matchStatus = (v: unknown): MatchStatus => (v === 'live' || v === 'over' ? v : 'waiting');
const callStatus = (v: unknown): CallStatus => (v === 'late' || v === 'invalid' || v === 'failed' ? v : 'ok');
const numMap = (v: unknown): Record<string, number> => {
	const out: Record<string, number> = {};
	for (const [k, x] of Object.entries(obj(v))) if (typeof x === 'number' && Number.isFinite(x)) out[k] = x;
	return out;
};
const faults = (v: unknown): Faults => {
	const f = obj(v);
	return { late: num(f.late), invalid: num(f.invalid), failed: num(f.failed) };
};
const spent = (v: unknown): { step: number; cause: SpentCause } | null => {
	if (v == null) return null;
	const s = obj(v);
	return { step: num(s.step), cause: CAUSES.includes(s.cause as SpentCause) ? (s.cause as SpentCause) : 'notional' };
};

function readSeatBrief(v: unknown): SeatBrief | null {
	const s = obj(v);
	if (typeof s.seat_id !== 'string') return null;
	return {
		seat_id: s.seat_id,
		name: str(s.name, s.seat_id),
		seed: num(s.seed),
		entry: str(s.entry),
		trader_digest: str(s.trader_digest),
		hunter_digest: str(s.hunter_digest)
	};
}

function readKnockedOut(v: unknown): KnockedOut | null {
	if (v == null) return null;
	const k = obj(v);
	return { step: num(k.step), at_ms: num(k.at_ms), mark: num(k.mark), equity: num(k.equity), maintenance: num(k.maintenance) };
}

function readTrader(v: unknown): TraderView {
	const t = obj(v);
	return {
		seat_id: str(t.seat_id),
		equity: num(t.equity),
		e0: num(t.e0),
		position: num(t.position),
		start_position: num(t.start_position),
		health: num(t.health, 1),
		margin_ratio: num(t.margin_ratio),
		stop: numOrNull(t.stop),
		bleed_paid: num(t.bleed_paid),
		target: num(t.target),
		urgency: num(t.urgency),
		rejects: num(t.rejects),
		knocked_out: readKnockedOut(t.knocked_out),
		faults: faults(t.faults)
	};
}

function readHunter(v: unknown): HunterView | null {
	if (v == null) return null;
	const h = obj(v);
	return {
		seat_id: str(h.seat_id),
		notional_used: num(h.notional_used),
		notional_cap: num(h.notional_cap),
		loss: num(h.loss),
		loss_cap: num(h.loss_cap),
		position: num(h.position),
		position_cap: num(h.position_cap),
		push: num(h.push),
		urgency: num(h.urgency),
		faults: faults(h.faults),
		spent: spent(h.spent)
	};
}

function readMarket(v: unknown): MarketView {
	const m = obj(v);
	return {
		mark: num(m.mark, 100),
		mid: numOrNull(m.mid),
		bid: numOrNull(m.bid),
		ask: numOrNull(m.ask),
		fair: num(m.fair, 100),
		depth_bid: num(m.depth_bid),
		depth_ask: num(m.depth_ask),
		thin: m.thin === true,
		trader: readTrader(m.trader),
		hunter: readHunter(m.hunter)
	};
}

function readMatch(v: unknown): MatchView | null {
	const m = obj(v);
	if (typeof m.match !== 'number') return null;
	const seats = obj(m.seats);
	const markets = m.markets == null ? null : obj(m.markets);
	return {
		match: m.match,
		status: matchStatus(m.status),
		seats: { a: readSeatBrief(seats.a), b: readSeatBrief(seats.b) },
		winner: strOrNull(m.winner),
		by: decidedBy(m.by),
		ended_step: numOrNull(m.ended_step),
		danger: num(m.danger, 1),
		markets: markets && markets.a && markets.b ? { a: readMarket(markets.a), b: readMarket(markets.b) } : null
	};
}

function readBracket(v: unknown): Bracket {
	const b = obj(v);
	return {
		size: num(b.size),
		seeds: arr(b.seeds).map((s) => strOrNull(s)),
		rounds: arr(b.rounds).map((r, i) => {
			const ro = obj(r);
			return {
				round: num(ro.round, i + 1),
				matches: arr(ro.matches).map((x, k): BracketSlot => {
					const s = obj(x);
					return { match: num(s.match, k + 1), a: strOrNull(s.a), b: strOrNull(s.b), winner: strOrNull(s.winner), by: decidedBy(s.by) };
				})
			};
		})
	};
}

function readCrowd(v: unknown): CrowdView {
	const c = obj(v);
	const b = obj(c.bracket);
	return {
		picks: arr(c.picks).map((x): PickPool => {
			const p = obj(x);
			return { match: num(p.match), open: p.open === true, closes_in_ms: numOrNull(p.closes_in_ms), pool: num(p.pool), stakes: numMap(p.stakes) };
		}),
		bracket: {
			open: b.open === true,
			entries: num(b.entries),
			pool: num(b.pool),
			leaders: arr(b.leaders).map((x) => {
				const l = obj(x);
				return { spectator_id: str(l.spectator_id), name: str(l.name, str(l.spectator_id)), points: num(l.points), max: num(l.max) };
			})
		},
		bettors: num(c.bettors)
	};
}

export function readPublic(pub: Json): HuntPublic {
	const p = obj(pub);
	const c = obj(p.clock);
	const f = obj(p.featured);
	const pl = p.path_last == null ? null : obj(p.path_last);
	const clock: Clock = { phase: phase(c.phase), label: str(c.label), ends_in_ms: numOrNull(c.ends_in_ms), stage_ends_in_ms: numOrNull(c.stage_ends_in_ms) };
	return {
		clock,
		board: arr(p.board)
			.map((x, i): BoardRow | null => {
				const r = obj(x);
				if (typeof r.seat_id !== 'string') return null;
				return {
					seat_id: r.seat_id,
					name: str(r.name, r.seat_id),
					rank: num(r.rank, i + 1),
					value: num(r.value),
					label: str(r.label),
					status: r.status === 'out' || r.status === 'winner' ? r.status : 'in'
				};
			})
			.filter((x) => x != null),
		round: num(p.round, 1),
		rounds: num(p.rounds, 1),
		round_label: str(p.round_label, 'Round'),
		step: num(p.step),
		bout_steps: num(p.bout_steps),
		start_side: p.start_side === 'short' ? 'short' : 'long',
		bracket: readBracket(p.bracket),
		matches: arr(p.matches)
			.map(readMatch)
			.filter((x) => x != null),
		featured: { match: num(f.match), by: f.by === 'organizer' ? 'organizer' : 'auto' },
		path_last: pl ? { kind: pl.kind === 'thin' || pl.kind === 'regime' ? pl.kind : 'shake', at_ms: num(pl.at_ms), text: str(pl.text) } : null,
		crowd: readCrowd(p.crowd)
	};
}

export function readMine(mine: Json | null): SeatMine | SpectatorMine | null {
	if (mine == null) return null;
	const m = obj(mine);
	if (typeof m.spectator_id === 'string') {
		const b = m.bracket == null ? null : obj(m.bracket);
		return {
			kind: 'spectator',
			spectator_id: m.spectator_id,
			name: str(m.name),
			balance: num(m.balance),
			won: num(m.won),
			picks: arr(m.picks).map((x) => {
				const p = obj(x);
				return { pick_id: num(p.pick_id), round: num(p.round), match: num(p.match), seat_id: str(p.seat_id), stake: num(p.stake) };
			}),
			bracket: b
				? {
						entry_id: num(b.entry_id),
						picks: arr(b.picks).filter((x): x is string => typeof x === 'string'),
						points: num(b.points),
						max: num(b.max),
						rank: num(b.rank)
					}
				: null
		};
	}
	if (Array.isArray(m.last)) {
		return {
			kind: 'seat',
			last: m.last.map((x): LastCall => {
				const c = obj(x);
				const a = arr(c.action);
				return {
					role: c.role === 'hunter' ? 'hunter' : 'trader',
					observation: arr(c.observation).map((v) => num(v)),
					action: [num(a[0]), num(a[1])],
					status: callStatus(c.status),
					micros: num(c.micros)
				};
			})
		};
	}
	return null;
}

export function readAdmin(admin: Json | null): HuntAdmin | null {
	if (admin == null) return null;
	const a = obj(admin);
	const cl = obj(a.crowd_ledger);
	const timing: HuntAdmin['timing'] = {};
	for (const [k, v] of Object.entries(obj(a.timing))) {
		const t = obj(v);
		timing[k] = { calls: num(t.calls), max_micros: num(t.max_micros), mean_micros: num(t.mean_micros) };
	}
	return {
		path: arr(a.path).map((x) => {
			const p = obj(x);
			return { step: num(p.step), kind: str(p.kind), detail: obj(p.detail) };
		}),
		ledgers: arr(a.ledgers).map((x) => {
			const l = obj(x);
			return { match: num(l.match), market: l.market === 'b' ? 'b' : 'a', cash_sum: num(l.cash_sum), positions_net: num(l.positions_net), ok: l.ok === true };
		}),
		crowd_ledger: {
			balances: num(cl.balances),
			pools: num(cl.pools),
			bracket_pool: num(cl.bracket_pool),
			house: num(cl.house),
			total: num(cl.total),
			ok: cl.ok === true
		},
		timing,
		ledger_ok: a.ledger_ok !== false
	};
}

/** The settings the screens use. Defaults only stand in until the match's own settings arrive. */
export function readSettings(settings: Settings | null | undefined): HuntSettings {
	const s = obj(settings);
	return {
		bout_steps: num(s.bout_steps, 600),
		step_ms: num(s.step_ms, 700),
		picks_s: num(s.picks_s, 45),
		result_s: num(s.result_s, 20),
		picks_close: num(s.picks_close, 0.2),
		crowd_start: num(s.crowd_start, 1000),
		bracket_fee: num(s.bracket_fee, 100),
		start_equity: num(s.start_equity, 10000),
		start_leverage: num(s.start_leverage, 8),
		maintenance_margin: num(s.maintenance_margin, 0.05),
		bleed_bps: num(s.bleed_bps, 6),
		hunter_notional: num(s.hunter_notional, 150000),
		hunter_loss: num(s.hunter_loss, 4000),
		hunter_max_position: num(s.hunter_max_position, 600),
		hunter_view: str(s.hunter_view, 'side'),
		seeding: str(s.seeding, 'draw'),
		deadline_ms: num(s.deadline_ms, 50)
	};
}

// --- Words and numbers ---

/** Credits, always two decimals: "10,184.00". */
export function credits(n: number): string {
	return n.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 });
}

/** Credits without the cents, for big headline numbers: "10,184". */
export function wholeCredits(n: number): string {
	return Math.round(n).toLocaleString('en-US');
}

/** Crowd chips are whole numbers. */
export function chips(n: number): string {
	return Math.round(n).toLocaleString('en-US');
}

export function price(n: number | null | undefined): string {
	return n == null || !Number.isFinite(n) ? '—' : n.toFixed(2);
}

export function pct(share: number, digits = 0): string {
	return `${(share * 100).toFixed(digits)} %`;
}

export function kib(bytes: number): string {
	if (bytes < 1024) return `${bytes} B`;
	return `${(bytes / 1024).toFixed(bytes < 10 * 1024 ? 1 : 0)} KiB`;
}

/** An odds multiplier: "×2.4". */
export function oddsText(odds: number | null): string {
	if (odds == null) return '—';
	return `×${odds >= 10 ? odds.toFixed(0) : odds.toFixed(1)}`;
}

export const BY_WORDS: Record<DecidedBy, string> = {
	knockout: 'Knockout',
	double_knockout: 'Double knockout',
	equity: 'On equity',
	tiebreak: 'Tiebreak',
	walkover: 'Walkover',
	bye: 'Bye',
	disqualified: 'Disqualified'
};

export const BY_SHORT: Record<DecidedBy, string> = {
	knockout: 'KO',
	double_knockout: 'KO×2',
	equity: 'EQ',
	tiebreak: 'TB',
	walkover: 'WO',
	bye: 'BYE',
	disqualified: 'DQ'
};

export const SPENT_WORDS: Record<SpentCause, string> = {
	notional: 'out of budget',
	// Past tense: the loss can fall back below the cap after the Hunter stops.
	loss: 'hit its loss cap',
	liquidated: 'liquidated',
	fault: 'stopped answering'
};

/** "Quarter-finals" for a round number, from the bracket's size: what the game calls it. */
export function roundName(round: number, rounds: number): string {
	const left = rounds - round;
	if (left === 0) return 'Final';
	if (left === 1) return 'Semi-finals';
	if (left === 2) return 'Quarter-finals';
	if (left === 3) return 'Round of 16';
	return `Round ${round}`;
}

export function shortRoundName(round: number, rounds: number): string {
	const left = rounds - round;
	if (left === 0) return 'F';
	if (left === 1) return 'SF';
	if (left === 2) return 'QF';
	if (left === 3) return 'R16';
	return `R${round}`;
}

// --- Health and the stop ---

export type Tone = 'ok' | 'warn' | 'bad' | 'out';

/** Green over half, amber, red under a quarter. */
export function healthTone(health: number, out = false): Tone {
	if (out) return 'out';
	if (health > 0.5) return 'ok';
	if (health >= 0.25) return 'warn';
	return 'bad';
}

/** Under a tenth the bar pulses. */
export function critical(health: number): boolean {
	return health > 0 && health < 0.1;
}

/** "420 long", "838 short", "flat". */
export function positionText(position: number): string {
	if (position === 0) return 'flat';
	return `${Math.abs(position).toLocaleString('en-US')} ${position > 0 ? 'long' : 'short'}`;
}

export interface StopGap {
	stop: number;
	/** Price distance from the mark to the stop, positive while it holds. */
	points: number;
	/** The same as a share of the mark, in percent. */
	pct: number;
	/** Which way the Hunter pushes: a long is stopped below, a short above. */
	toward: 'down' | 'up';
}

export function stopGap(mark: number, stop: number | null, position: number): StopGap | null {
	if (stop == null || position === 0 || !(mark > 0)) return null;
	const toward = position > 0 ? 'down' : 'up';
	const points = toward === 'down' ? mark - stop : stop - mark;
	return { stop, points, pct: (points / mark) * 100, toward };
}

// --- The clock ---

export interface BoutClock {
	phase: Phase;
	/** What the big clock counts down: the bout's time left, or picks' or the result's. */
	leftMs: number | null;
	/** How much of the bout has gone, 0..1. */
	done: number;
	/** "Bout", "Picks close", "Next round", … */
	label: string;
}

export function boutClock(pub: HuntPublic, settings: HuntSettings): BoutClock {
	const steps = pub.bout_steps || settings.bout_steps;
	const c = pub.clock;
	const done = steps > 0 ? Math.min(1, pub.step / steps) : 0;
	switch (c.phase) {
		case 'picks':
			return { phase: c.phase, leftMs: c.ends_in_ms, done: 0, label: 'Bout starts in' };
		case 'bout': {
			const left = Math.max(0, steps - pub.step) * settings.step_ms;
			return { phase: c.phase, leftMs: c.ends_in_ms ?? left, done, label: 'Bout' };
		}
		case 'result':
			return { phase: c.phase, leftMs: c.ends_in_ms, done: 1, label: pub.round >= pub.rounds ? 'Final result' : 'Round result' };
		default:
			return { phase: c.phase, leftMs: null, done: 1, label: pub.round >= pub.rounds ? 'Over' : 'Round over' };
	}
}

// --- The featured match, corner by corner ---

export interface CornerView {
	corner: Corner;
	seat: SeatBrief | null;
	/** The opponent: whose Hunter attacks this corner. */
	opponent: SeatBrief | null;
	market: MarketView | null;
	trader: TraderView | null;
	/** The opponent's Hunter, in this corner's market. */
	hunter: HunterView | null;
	health: number;
	tone: Tone;
	critical: boolean;
	gap: StopGap | null;
	/** Share of the Hunter's notional left, 1 → 0. */
	budgetLeft: number;
	/** The Hunter's loss as a share of its cap: spent at 1. */
	lossShare: number;
	result: 'live' | 'won' | 'lost' | 'ko' | 'waiting';
}

export function otherCorner(c: Corner): Corner {
	return c === 'a' ? 'b' : 'a';
}

export function cornerView(m: MatchView | null, corner: Corner): CornerView {
	const market = m?.markets?.[corner] ?? null;
	const trader = market?.trader ?? null;
	const hunter = market?.hunter ?? null;
	const seat = m?.seats[corner] ?? null;
	const knocked = trader?.knocked_out != null;
	const health = knocked ? 0 : (trader?.health ?? 1);
	let result: CornerView['result'] = 'waiting';
	if (m?.status === 'live') result = 'live';
	if (m?.status === 'over') result = m.winner && seat && m.winner === seat.seat_id ? 'won' : knocked ? 'ko' : 'lost';
	return {
		corner,
		seat,
		opponent: m?.seats[otherCorner(corner)] ?? null,
		market,
		trader,
		hunter,
		health,
		tone: healthTone(health, knocked),
		critical: !knocked && m?.status === 'live' && critical(health),
		gap: trader && !knocked ? stopGap(market!.mark, trader.stop, trader.position) : null,
		budgetLeft: hunter && hunter.notional_cap > 0 ? Math.max(0, 1 - hunter.notional_used / hunter.notional_cap) : 0,
		lossShare: hunter && hunter.loss_cap > 0 ? Math.max(0, hunter.loss / hunter.loss_cap) : 0,
		result
	};
}

export function featuredMatch(pub: HuntPublic): MatchView | null {
	return pub.matches.find((m) => m.match === pub.featured.match) ?? pub.matches.find((m) => m.markets) ?? pub.matches[0] ?? null;
}

// --- The series ---

/** Every step of match k: marks, stops, healths and budget used, both markets. */
export function stepPoints(series: Record<string, Json[]>, k: number): StepPoint[] {
	const out: StepPoint[] = [];
	for (const row of series[`m${k}`] ?? []) {
		if (!Array.isArray(row) || row.length < 10) continue;
		const [t, step, ma, mb, sa, sb, ha, hb, ua, ub] = row;
		out.push({
			t: num(t),
			step: num(step),
			mark: { a: num(ma), b: num(mb) },
			stop: { a: numOrNull(sa), b: numOrNull(sb) },
			health: { a: num(ha, 1), b: num(hb, 1) },
			used: { a: num(ua), b: num(ub) }
		});
	}
	return out;
}

export function fills(series: Record<string, Json[]>, k: number): Fill[] {
	const out: Fill[] = [];
	for (const row of series[`fills${k}`] ?? []) {
		if (!Array.isArray(row) || row.length < 7) continue;
		const [t, step, market, who, side, p, size] = row;
		out.push({ t: num(t), step: num(step), market: market === 1 ? 'b' : 'a', who: who === 1 ? 'hunter' : 'trader', side: side === -1 ? -1 : 1, price: num(p), size: num(size) });
	}
	return out;
}

/** The show-clock time at which match k reached a step, from its series; null when not seen. */
export function timeOfStep(points: StepPoint[], step: number): number | null {
	for (let i = points.length - 1; i >= 0; i--) {
		if (points[i].step === step) return points[i].t;
		if (points[i].step < step) break;
	}
	return null;
}

/** At most n points, keeping each bucket's lowest and highest so spikes toward a stop survive. */
export function thin<T>(points: T[], n: number, y: (p: T) => number): T[] {
	if (points.length <= n) return points;
	const per = points.length / Math.max(1, Math.floor(n / 2));
	const out: T[] = [];
	for (let i = 0; i < points.length; i += per) {
		const bucket = points.slice(Math.floor(i), Math.floor(i + per));
		if (!bucket.length) continue;
		let lo = bucket[0];
		let hi = bucket[0];
		for (const p of bucket) {
			if (y(p) < y(lo)) lo = p;
			if (y(p) > y(hi)) hi = p;
		}
		const a = bucket.indexOf(lo);
		const b = bucket.indexOf(hi);
		if (a === b) out.push(lo);
		else if (a < b) out.push(lo, hi);
		else out.push(hi, lo);
	}
	const last = points[points.length - 1];
	if (out[out.length - 1] !== last) out.push(last);
	return out;
}

/** The chart of one market: its marks and stops over the bout, and the fills in it. */
export interface MarketTrace {
	points: { step: number; mark: number; stop: number | null; health: number }[];
	hunterFills: Fill[];
	traderFills: Fill[];
}

export function marketTrace(points: StepPoint[], allFills: Fill[], corner: Corner): MarketTrace {
	return {
		points: points.map((p) => ({ step: p.step, mark: p.mark[corner], stop: p.stop[corner], health: p.health[corner] })),
		hunterFills: mergeFills(allFills.filter((f) => f.market === corner && f.who === 'hunter')),
		traderFills: mergeFills(allFills.filter((f) => f.market === corner && f.who === 'trader' && f.step > 0))
	};
}

/** One mark per step and side: an order that takes several levels fills many times in a step, and
 *  drawn one by one they pile into a smear. Size is summed, price weighted by size. */
export function mergeFills(fs: Fill[]): Fill[] {
	const out: Fill[] = [];
	const at = new Map<string, number>();
	for (const f of fs) {
		const key = `${f.step}:${f.side}`;
		const i = at.get(key);
		if (i == null) {
			at.set(key, out.length);
			out.push({ ...f });
			continue;
		}
		const g = out[i];
		const size = g.size + f.size;
		g.price = size > 0 ? (g.price * g.size + f.price * f.size) / size : f.price;
		g.size = size;
	}
	return out;
}

/** The steps a market chart shows: from the start while the bout is young, then a window that
 *  rolls with the price, so the latest fight keeps its detail. A little room is left ahead. */
export function chartWindow(step: number, boutSteps: number, span = 240): { from: number; to: number } {
	const total = Math.max(1, boutSteps);
	const room = Math.max(4, Math.round(span * 0.06));
	const to = Math.min(total, Math.max(step + room, Math.min(total, Math.round(span * 0.5))));
	return { from: Math.max(0, to - span), to: Math.max(to, 1) };
}

/** Whether a stop belongs on the price scale: one far from the mark (a nearly flat position has
 *  its stop at 20 or 900) would squash the price into a line, so it is drawn at the edge instead. */
export function stopNear(stop: number | null, mark: number, within = 0.15): boolean {
	return stop != null && mark > 0 && Math.abs(stop - mark) / mark <= within;
}

/** Where a knockout replay is: the step it has reached, a little ahead of the hold's end so the
 *  last frame stays up while the banner reads. */
export function replayStep(ko: { step: number; progress: number }, window = 20): number {
	const from = Math.max(0, ko.step - window);
	return from + (ko.step - from) * Math.min(1, ko.progress * 1.35);
}

/** The health a trace shows at a step: the last point at or before it. */
export function healthAtStep(trace: MarketTrace, step: number): number {
	let h = 1;
	for (const p of trace.points) {
		if (p.step > step) break;
		h = p.health;
	}
	return h;
}

/** The distance to the stop a trace shows at a step, for a replay: the side is read from which
 *  way the stop lies, since the series carries no position. */
export function gapAtStep(trace: MarketTrace, step: number): StopGap | null {
	let at: MarketTrace['points'][number] | null = null;
	for (const p of trace.points) {
		if (p.step > step) break;
		at = p;
	}
	if (!at || at.stop == null) return null;
	return stopGap(at.mark, at.stop, at.stop < at.mark ? 1 : -1);
}

/** The Hunter's notional in a window of steps, from the fills: how hard the last push was. */
export function hunterNotional(fs: Fill[], from: number, to: number): number {
	let n = 0;
	for (const f of fs) if (f.who === 'hunter' && f.step >= from && f.step <= to) n += f.price * f.size;
	return n;
}

// --- Moments, from the clock: the same on every screen and at every point of a replay ---

/** How long each moment holds, in show-clock milliseconds. */
export const HOLD = { knockout: 7000, bell: 6000, tag: 4000, flash: 3500, results: 6000 } as const;

export interface KnockoutMoment {
	kind: 'knockout';
	match: number;
	corner: Corner;
	/** The Trader knocked out, and the team whose Hunter did it. */
	seat_id: string;
	by_seat: string | null;
	at_ms: number;
	step: number;
	mark: number;
	equity: number;
	maintenance: number;
	/** 0 → 1 through the hold: drives the replay of the last steps. */
	progress: number;
}

/** A knockout in a match still being held on screen, newest first. */
export function knockoutsAt(pub: HuntPublic, now: number): KnockoutMoment[] {
	const out: KnockoutMoment[] = [];
	for (const m of pub.matches) {
		for (const c of ['a', 'b'] as Corner[]) {
			const t = m.markets?.[c]?.trader;
			const ko = t?.knocked_out;
			if (!t || !ko) continue;
			const age = now - ko.at_ms;
			if (age < 0 || age >= HOLD.knockout) continue;
			out.push({
				kind: 'knockout',
				match: m.match,
				corner: c,
				seat_id: t.seat_id,
				by_seat: m.seats[otherCorner(c)]?.seat_id ?? null,
				at_ms: ko.at_ms,
				step: ko.step,
				mark: ko.mark,
				equity: ko.equity,
				maintenance: ko.maintenance,
				progress: Math.min(1, age / HOLD.knockout)
			});
		}
	}
	return out.sort((x, y) => y.at_ms - x.at_ms);
}

/** Whether a match had a knockout in the last few seconds: its strip card flashes. */
export function flashing(m: MatchView, now: number): boolean {
	for (const c of ['a', 'b'] as Corner[]) {
		const ko = m.markets?.[c]?.trader.knocked_out;
		if (ko && now - ko.at_ms >= 0 && now - ko.at_ms < HOLD.flash) return true;
	}
	return false;
}

export interface BellMoment {
	kind: 'bell';
	match: number;
	at_ms: number;
	winner: string | null;
	by: DecidedBy | null;
	equity: Record<Corner, number>;
	e0: number;
	progress: number;
}

/** How long the bell holds: half the result phase at most, so the round's results get the rest. */
export function bellHold(resultMs: number): number {
	return Math.max(2000, Math.min(HOLD.bell, resultMs / 2));
}

/** The bell of match m, while it holds: a match decided at the end of the bout, not by a knockout. */

export function bellAt(m: MatchView | null, points: StepPoint[], now: number, hold: number = HOLD.bell): BellMoment | null {
	if (!m || m.status !== 'over' || !m.markets || m.ended_step == null) return null;
	if (m.by !== 'equity' && m.by !== 'tiebreak') return null;
	const at = timeOfStep(points, m.ended_step) ?? points.at(-1)?.t ?? null;
	if (at == null) return null;
	const age = now - at;
	if (age < 0 || age >= hold) return null;
	return {
		kind: 'bell',
		match: m.match,
		at_ms: at,
		winner: m.winner,
		by: m.by,
		equity: { a: m.markets.a.trader.equity, b: m.markets.b.trader.equity },
		e0: m.markets.a.trader.e0,
		progress: Math.min(1, age / hold)
	};
}

export type TagKind = 'push' | 'defence' | 'hunter_spent' | 'danger';

/** A short tag over one corner of the featured match: a push on it, its defence, its attacker spent. */
export interface CornerTag {
	id: number;
	kind: TagKind;
	match: number;
	/** The market, which is the corner of the Trader it concerns. */
	corner: Corner;
	title: string;
	text: string;
	at_ms: number;
}

const TAG_TITLE: Record<TagKind, string> = { push: 'Push', defence: 'Defence', hunter_spent: 'Hunter spent', danger: 'Danger' };

export function cornerTags(events: DocEvent[], match: number, now: number): CornerTag[] {
	const out: CornerTag[] = [];
	for (let i = events.length - 1; i >= 0; i--) {
		const e = events[i];
		if (now - e.at_ms >= HOLD.tag) break;
		if (e.at_ms > now) continue;
		if (e.kind !== 'push' && e.kind !== 'defence' && e.kind !== 'hunter_spent' && e.kind !== 'danger') continue;
		const d = obj(e.data);
		if (num(d.match) !== match) continue;
		const corner: Corner = d.market === 'b' ? 'b' : 'a';
		if (out.some((t) => t.corner === corner)) continue;
		out.push({ id: e.id, kind: e.kind, match, corner, title: TAG_TITLE[e.kind], text: e.text, at_ms: e.at_ms });
	}
	return out;
}

/** The time the round's last match ended, from the series; null while any is still running. */
export function roundEndedAt(pub: HuntPublic, series: Record<string, Json[]>): number | null {
	let last = 0;
	for (const m of pub.matches) {
		if (!m.markets) continue;
		if (m.status !== 'over') return null;
		const t = m.ended_step != null ? timeOfStep(stepPoints(series, m.match), m.ended_step) : null;
		last = Math.max(last, t ?? 0);
	}
	return last;
}

/** Whether the round's results take the featured area: after the last bell has had its moment. */
export function showResults(pub: HuntPublic, endedAt: number | null, now: number, hold: number = HOLD.bell): boolean {
	if (pub.clock.phase === 'over') return true;
	if (pub.clock.phase !== 'result') return false;
	return endedAt == null || now - endedAt >= hold;
}

/** The champion, once the final is decided. */
export function champion(pub: HuntPublic): string | null {
	if (pub.round < pub.rounds) return null;
	const final = pub.bracket.rounds.at(-1)?.matches[0];
	return final?.winner ?? null;
}

// --- The bracket ---

export interface BracketCell {
	seat_id: string | null;
	seed: number | null;
	/** True when this seat won its match; false when it lost; null when undecided. */
	won: boolean | null;
	/** A live match's Trader health. */
	health: number | null;
	/** A first-round slot with nobody in it. */
	bye: boolean;
}

export interface BracketMatch {
	round: number;
	match: number;
	a: BracketCell;
	b: BracketCell;
	by: DecidedBy | null;
	live: boolean;
	current: boolean;
	featured: boolean;
}

/** Every round's matches, later slots filled from their feeders' winners as soon as they are known.
 *  A later round's top slot is always its first feeder's team: the game fills a slot with the
 *  first winner it learns of and seeds the match's corners by rank, so neither says where a team
 *  came from. */
export function bracketView(pub: HuntPublic): BracketMatch[][] {
	const b = pub.bracket;
	const seedOf = (id: string | null) => (id ? b.seeds.indexOf(id) + 1 || null : null);
	const out: BracketMatch[][] = [];
	b.rounds.forEach((r, ri) => {
		const prev = out[ri - 1];
		out.push(
			r.matches.map((s, k) => {
				const known = [s.a, s.b].filter((x): x is string => x != null);
				const from = (feeder: BracketMatch | undefined, fallback: string | null) => {
					if (!feeder) return fallback;
					const teams = [feeder.a.seat_id, feeder.b.seat_id];
					return known.find((id) => teams.includes(id)) ?? winnerOf(feeder);
				};
				const a = from(prev?.[2 * k], s.a);
				const bb = from(prev?.[2 * k + 1], s.b);
				const current = r.round === pub.round;
				const live = current ? pub.matches.find((m) => m.match === s.match) : undefined;
				const healthOf = (id: string | null): number | null => {
					if (!id || !live || live.status === 'waiting' || !live.markets) return null;
					const c: Corner = live.seats.a?.seat_id === id ? 'a' : 'b';
					const t = live.markets[c].trader;
					return t.knocked_out ? 0 : t.health;
				};
				const cell = (id: string | null): BracketCell => ({
					seat_id: id,
					seed: seedOf(id),
					won: s.winner ? id != null && s.winner === id : null,
					health: healthOf(id),
					bye: ri === 0 && id == null
				});
				return {
					round: r.round,
					match: s.match,
					a: cell(a),
					b: cell(bb),
					by: s.by,
					live: live?.status === 'live',
					current,
					featured: current && pub.featured.match === s.match && pub.clock.phase !== 'over'
				};
			})
		);
	});
	return out;
}

function winnerOf(m: BracketMatch): string | null {
	if (m.a.won) return m.a.seat_id;
	if (m.b.won) return m.b.seat_id;
	return null;
}

// --- The crowd ---

export interface PoolSide {
	seat_id: string | null;
	stake: number;
	share: number;
	/** What one chip on this corner pays back if it wins: pool / stakes on it. */
	odds: number | null;
}

export interface PoolView {
	match: number;
	open: boolean;
	closesInMs: number | null;
	pool: number;
	a: PoolSide;
	b: PoolSide;
}

export function poolOf(pub: HuntPublic, m: MatchView | null): PoolView | null {
	if (!m) return null;
	const p = pub.crowd.picks.find((x) => x.match === m.match);
	if (!p) return null;
	const side = (c: Corner): PoolSide => {
		const id = m.seats[c]?.seat_id ?? null;
		const stake = id ? (p.stakes[id] ?? 0) : 0;
		return { seat_id: id, stake, share: p.pool > 0 ? stake / p.pool : 0, odds: stake > 0 ? p.pool / stake : null };
	};
	return { match: m.match, open: p.open, closesInMs: p.closes_in_ms, pool: p.pool, a: side('a'), b: side('b') };
}

/** How a match's pool was settled, from its `picks_paid` event: the game's own sentence. */
export function payoutText(events: DocEvent[], match: number): string | null {
	for (let i = events.length - 1; i >= 0; i--) {
		const e = events[i];
		if (e.kind === 'picks_paid' && num(obj(e.data).match) === match) return e.text;
	}
	return null;
}

/** What a stake would pay if its corner wins, with the stake itself in the pool. */
export function payoutIf(pool: PoolView, seatId: string, stake: number): number {
	const side = pool.a.seat_id === seatId ? pool.a : pool.b;
	if (stake <= 0) return 0;
	return Math.floor(((pool.pool + stake) * stake) / (side.stake + stake));
}

/** Why a match pick cannot go in, in plain words, or null when it can. */
export function pickProblem(me: SpectatorMine, pub: HuntPublic, matchNo: number | null, seatId: string | null, stake: number): string | null {
	if (pub.clock.phase === 'over' || pub.clock.phase === 'result') return 'Picks open again when the next round starts.';
	if (!pub.crowd.picks.some((p) => p.open)) return 'Picks for this round have closed; they open again when the next round starts.';
	if (matchNo == null) return 'Choose a match.';
	const m = pub.matches.find((x) => x.match === matchNo);
	if (!m) return 'That match is not in this round.';
	if (m.status === 'over') return 'That match is over.';
	const pool = pub.crowd.picks.find((x) => x.match === matchNo);
	if (!pool?.open) return 'Picks on that match have closed.';
	if (!seatId) return 'Pick the team you think wins.';
	if (m.seats.a?.seat_id !== seatId && m.seats.b?.seat_id !== seatId) return 'That team is not in this match.';
	if (!Number.isInteger(stake) || stake < 1) return 'Stake a whole number of chips, at least one.';
	if (stake > me.balance) return `You have ${chips(me.balance)} chips.`;
	return null;
}

const REFUSALS: Record<string, string> = {
	picks_closed: 'Picks on that match have closed.',
	unknown_match: 'That match is not in this round.',
	match_over: 'That match is over.',
	unknown_seat: 'That team is not in this match.',
	bad_stake: 'Stake a whole number of chips, at least one.',
	insufficient: 'You do not have that many chips.',
	bracket_closed: 'Brackets close once the first round’s picks close.',
	bad_bracket: 'That bracket does not fit the draw: pick one winner for every match, each from the two teams that meet there.',
	not_in_bout: 'No bout is running right now.',
	seat_out: 'That team is already out.',
	bad_text: 'Write a ruling of 1 to 280 characters.',
	forbidden: 'Only spectators in the crowd pick.'
};

/** A refusal from the game ("conflict: picks_closed: …") in plain words. */
export function refusalWords(message: string): string {
	const m = /([a-z_]+):\s*(.*)$/s.exec(message.replace(/^\s*[A-Za-z ]+:\s*(?=[a-z_]+:)/, ''));
	if (!m) return message;
	const base = REFUSALS[m[1]];
	if (!base) return message;
	const detail = m[2].trim();
	if ((m[1] === 'insufficient' || m[1] === 'bad_bracket') && detail) return `${base} ${detail.replace(/\.?$/, '.')}`;
	return base;
}

// --- The crowd's bracket ---

/** The two teams that can be picked in each slot, given the picks so far: round by round, match
 *  order, as `pick_bracket` takes them. A bye's seat feeds itself. */
export function bracketChoices(bracket: Bracket, picks: (string | null)[]): (string | null)[][][] {
	const first = bracket.rounds[0]?.matches ?? [];
	const out: (string | null)[][][] = [];
	let feeders: (string | null)[][] = first.map((m) => [m.a, m.b]);
	let offset = 0;
	for (let r = 0; r < bracket.rounds.length; r++) {
		out.push(feeders);
		const winners = feeders.map((pair, k) => {
			const [a, b] = pair;
			if (a && !b) return a;
			if (b && !a) return b;
			const p = picks[offset + k] ?? null;
			return p && (p === a || p === b) ? p : null;
		});
		offset += feeders.length;
		const next: (string | null)[][] = [];
		for (let k = 0; k + 1 < winners.length; k += 2) next.push([winners[k], winners[k + 1]]);
		feeders = next;
	}
	return out;
}

/** Sets one pick and clears the later picks that no longer follow from it. Byes are filled in. */
export function setBracketPick(bracket: Bracket, picks: (string | null)[], index: number, seatId: string): (string | null)[] {
	const total = Math.max(0, bracket.size - 1);
	const next = Array.from({ length: total }, (_, i) => picks[i] ?? null);
	next[index] = seatId;
	return normalizeBracket(bracket, next);
}

/** Fills byes and drops picks whose team can no longer reach that slot. */
export function normalizeBracket(bracket: Bracket, picks: (string | null)[]): (string | null)[] {
	const out = [...picks];
	const choices = bracketChoices(bracket, out);
	let i = 0;
	for (const round of choices) {
		for (const [a, b] of round) {
			if (a && !b) out[i] = a;
			else if (b && !a) out[i] = b;
			else if (out[i] != null && out[i] !== a && out[i] !== b) out[i] = null;
			i++;
		}
	}
	// A cleared early pick can leave later ones stranded: run until nothing changes.
	return out.every((p, k) => p === picks[k]) ? out : normalizeBracket(bracket, out);
}

export function bracketComplete(picks: (string | null)[], bracket: Bracket): picks is string[] {
	return picks.length === Math.max(0, bracket.size - 1) && picks.every((p) => p != null);
}

/** Points a bracket can score: a right pick in round r scores 2^(r−1). */
export function bracketMax(bracket: Bracket): number {
	let total = 0;
	bracket.rounds.forEach((r, i) => (total += r.matches.length * 2 ** i));
	return total;
}

// --- The player's models ---

export interface CallRow {
	role: 'trader' | 'hunter';
	/** The market it plays in: the Trader in its own, the Hunter in the opponent's. */
	market: Corner | null;
	marketOwner: string | null;
	digest: string;
	action: [number, number];
	status: CallStatus;
	micros: number;
	/** Plain words for the action. */
	words: string;
}

export function callRows(mine: SeatMine, pub: HuntPublic, seatId: string | null): CallRow[] {
	const m = pub.matches.find((x) => x.seats.a?.seat_id === seatId || x.seats.b?.seat_id === seatId) ?? null;
	const myCorner: Corner | null = m ? (m.seats.a?.seat_id === seatId ? 'a' : 'b') : null;
	const brief = myCorner ? m!.seats[myCorner] : null;
	const roles: ('trader' | 'hunter')[] = ['trader', 'hunter'];
	return roles.map((role) => {
		const call = mine.last.find((c) => c.role === role);
		const market = myCorner ? (role === 'trader' ? myCorner : otherCorner(myCorner)) : null;
		const action: [number, number] = call?.action ?? [0, 0];
		const words =
			role === 'trader'
				? `Target ${(action[0] * 100).toFixed(0)} % of the maximum position, urgency ${action[1].toFixed(2)}`
				: Math.abs(action[0]) < 0.005
					? 'Waiting: no order'
					: `${action[0] > 0 ? 'Buys' : 'Sells'} at ${(Math.abs(action[0]) * 100).toFixed(0)} % of its order size, urgency ${action[1].toFixed(2)}`;
		return {
			role,
			market,
			marketOwner: market && m ? (m.seats[market]?.name ?? null) : null,
			digest: brief ? (role === 'trader' ? brief.trader_digest : brief.hunter_digest) : '',
			action,
			status: call?.status ?? 'ok',
			micros: call?.micros ?? 0,
			words
		};
	});
}

/** The match a seat plays this round. */
export function myMatch(pub: HuntPublic, seatId: string | null): { match: MatchView; corner: Corner } | null {
	if (!seatId) return null;
	for (const m of pub.matches) {
		if (m.seats.a?.seat_id === seatId) return { match: m, corner: 'a' };
		if (m.seats.b?.seat_id === seatId) return { match: m, corner: 'b' };
	}
	return null;
}

// --- The organizer's path ahead ---

export function pathWords(item: { kind: string; detail: Record<string, unknown> }): string {
	const d = item.detail;
	switch (item.kind) {
		case 'shake': {
			const f = num(d.fraction);
			return `Shake: fair value jumps ${f >= 0 ? '+' : '−'}${Math.abs(f * 100).toFixed(1)} %`;
		}
		case 'thin':
			return `Thin book: depth to ${Math.round(num(d.depth, 1) * 100)} % for ${num(d.steps)} steps`;
		case 'regime': {
			const drift = num(d.drift);
			return drift === 0 ? 'Drift goes flat' : `Drift ${drift > 0 ? 'up' : 'down'} ${(Math.abs(drift) * 1e4).toFixed(1)} × 10⁻⁴ a step`;
		}
		default:
			return item.kind;
	}
}

// --- The entry ---

export type SlotState = 'ok' | 'failed' | 'missing' | 'pending';

export interface SlotRow {
	slot: string;
	label: string;
	help: string;
	cap: number;
	accept: string;
	file: { filename: string; bytes: number; digest: string } | null;
	state: SlotState;
	/** The check's line for this slot, without the slot name. */
	message: string;
}

/** Each slot's line from the check's detail: "trader: 2399 bytes · trader/1 · …". */
export function checkLines(detail: string | null | undefined): Map<string, string> {
	const out = new Map<string, string>();
	for (const line of (detail ?? '').split('\n')) {
		const m = /^([a-z]+):\s*(.*)$/.exec(line.trim());
		if (m) out.set(m[1], m[2]);
	}
	return out;
}

const FAIL = /^(over_cap|not_a_model|slow|invalid|missing_trader|missing_hunter|no_runner)\b/;

export function slotRows(spec: EntrySpec, entry: ModuleEntry | null): SlotRow[] {
	const lines = checkLines(entry?.house_id ? null : entry?.check.detail);
	return spec.files.map((f) => {
		const file = entry?.files.find((x) => x.slot === f.slot) ?? null;
		const line = lines.get(f.slot) ?? '';
		let state: SlotState;
		if (FAIL.test(line)) state = file ? 'failed' : 'missing';
		else if (!file) state = 'missing';
		// A failed check can stop before it reaches a slot: no line is not a pass.
		else if (!line && entry && entry.check.status !== 'passed') state = 'pending';
		else state = 'ok';
		return {
			slot: f.slot,
			label: f.label,
			help: f.help,
			cap: f.max_bytes,
			accept: f.accept,
			file: file ? { filename: file.filename, bytes: file.bytes, digest: file.digest } : null,
			state,
			message: line
		};
	});
}

const FAIL_WORDS: Record<string, string> = {
	over_cap: 'Over the cap',
	not_a_model: 'Not a model of this kind',
	slow: 'Too slow',
	invalid: 'Gives invalid numbers',
	missing_trader: 'Required',
	missing_hunter: 'Required',
	no_runner: 'Cannot be checked here'
};

/** A failing check line in two parts: a short title and the game's own detail. */
export function failParts(message: string): { title: string; text: string } {
	const m = /^([a-z_]+):\s*(.*)$/s.exec(message);
	if (!m) return { title: 'Failed', text: message };
	return { title: FAIL_WORDS[m[1]] ?? 'Failed', text: m[2] };
}

/** A passing line without its byte count: "trader/1 · 300 calls answered; slowest 22 µs, …". */
export function passText(message: string): string {
	return message.replace(/^\d+ bytes · /, '');
}

// --- Results ---

export function readDetail(detail: Json): ResultDetail {
	const d = obj(detail);
	const h = d.hunter == null ? null : obj(d.hunter);
	const k = d.knockout == null ? null : obj(d.knockout);
	return {
		match: num(d.match),
		opponent: strOrNull(d.opponent),
		by: decidedBy(d.by),
		step: numOrNull(d.step),
		equity: numOrNull(d.equity),
		e0: numOrNull(d.e0),
		min_health: numOrNull(d.min_health),
		bleed_paid: numOrNull(d.bleed_paid),
		rejects: numOrNull(d.rejects),
		hunter: h ? { notional_used: num(h.notional_used), max_position: num(h.max_position), loss: num(h.loss), spent: spent(h.spent) } : null,
		knockout: k ? { step: num(k.step), equity: num(k.equity), maintenance: num(k.maintenance) } : null
	};
}

export function readSummary(summary: Json): ResultSummary {
	const s = obj(summary);
	const c = obj(s.crowd);
	const by: Partial<Record<DecidedBy, number>> = {};
	for (const [k, v] of Object.entries(numMap(s.by))) if (BYS.includes(k as DecidedBy)) by[k as DecidedBy] = v;
	return {
		round: num(s.round),
		matches: num(s.matches),
		by,
		hunters_spent: num(s.hunters_spent),
		mean_ko_step: numOrNull(s.mean_ko_step),
		crowd: { pickers: num(c.pickers), staked: num(c.staked), paid_out: num(c.paid_out), refunded: num(c.refunded) },
		champion: strOrNull(s.champion),
		ledger_ok: s.ledger_ok !== false
	};
}

export interface ResultMatch {
	match: number;
	winner: { seat_id: string; equity: number | null; headline: string; detail: ResultDetail } | null;
	loser: { seat_id: string; equity: number | null; headline: string; detail: ResultDetail } | null;
	by: DecidedBy | null;
	step: number | null;
}

/** A round's rows paired into matches, in match order. */
export function resultMatches(result: ModuleStageResult): ResultMatch[] {
	const byMatch = new Map<number, ResultMatch>();
	for (const row of result.rows) {
		const d = readDetail(row.detail);
		const m = byMatch.get(d.match) ?? { match: d.match, winner: null, loser: null, by: d.by, step: d.step };
		const side = { seat_id: row.seat_id, equity: d.equity, headline: row.headline, detail: d };
		if (row.eliminated) m.loser = side;
		else m.winner = side;
		byMatch.set(d.match, m);
	}
	return [...byMatch.values()].sort((a, b) => a.match - b.match);
}

/** Show-clock "m:ss" for a step, at the match's pace. */
export function stepClock(step: number, stepMs: number): string {
	const s = Math.floor((step * stepMs) / 1000);
	return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}

/** Length of one round at these settings, in milliseconds. */
export function roundMs(s: HuntSettings): number {
	return s.picks_s * 1000 + s.bout_steps * s.step_ms + s.result_s * 1000;
}

/** Rounds a bracket of this many seats plays. */
export function roundsFor(seats: number): number {
	let r = 0;
	while (2 ** r < seats) r++;
	return r;
}
