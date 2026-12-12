// Burn Rate's document read into typed shapes with safe defaults, and the pure functions that turn
// it into what the components draw: fuel gauges, the level clock, news states, the call strip,
// banner moments and the final table. No Svelte here, so all of it is unit-tested.

import type { DocEvent, Json, ModuleStageResult, Settings } from '../../api/types.ts';
import type { Moment } from '../../show/moments.ts';
import {
	CLASSES,
	SYMS,
	TIERS,
	type AgentView,
	type BigThink,
	type BoardRow,
	type BurnAdmin,
	type BurnMine,
	type BurnPublic,
	type BurnSettings,
	type LastCall,
	type NewsView,
	type ResultDetail,
	type ResultSummary,
	type SeatStatus,
	type Sym,
	type Thinking,
	type Tier,
	type Trigger
} from './types.ts';

// --- Reading ---

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (v != null && typeof v === 'object' && !Array.isArray(v) ? (v as Obj) : {});
const arr = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
const num = (v: unknown, d = 0): number => (typeof v === 'number' && Number.isFinite(v) ? v : d);
const numOrNull = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null);
const str = (v: unknown, d = ''): string => (typeof v === 'string' ? v : d);
const strOrNull = (v: unknown): string | null => (typeof v === 'string' ? v : null);
const isSym = (v: unknown): v is Sym => v === 'ARC' || v === 'BEL' || v === 'CYN';
const tier = (v: unknown): Tier => (v === 'medium' || v === 'large' ? v : 'small');
const trigger = (v: unknown): Trigger => (v === 'news' || v === 'move' ? v : 'routine');
const status = (v: unknown): SeatStatus => (v === 'out' || v === 'winner' ? v : 'in');
const perSym = (v: unknown): Record<Sym, number> => {
	const o = obj(v);
	return { ARC: num(o.ARC), BEL: num(o.BEL), CYN: num(o.CYN) };
};
const perTier = (v: unknown): Record<Tier, number> => {
	const o = obj(v);
	return { small: num(o.small), medium: num(o.medium), large: num(o.large) };
};

function readThinking(v: unknown): Thinking | null {
	const t = obj(v);
	if (typeof t.call_id !== 'string') return null;
	return { call_id: t.call_id, tier: tier(t.tier), trigger: trigger(t.trigger), started_ms: num(t.started_ms), reserved: num(t.reserved) };
}

function readAgent(v: unknown): AgentView | null {
	const a = obj(v);
	if (typeof a.seat_id !== 'string') return null;
	return {
		seat_id: a.seat_id,
		name: str(a.name, a.seat_id),
		status: status(a.status),
		policy: str(a.policy),
		wallet: num(a.wallet),
		cash: num(a.cash),
		reserved: num(a.reserved),
		trading_pnl: num(a.trading_pnl),
		spent_thinking: num(a.spent_thinking),
		spent_desk: num(a.spent_desk),
		burn_per_min: num(a.burn_per_min),
		positions: perSym(a.positions),
		targets: perSym(a.targets),
		calls: perTier(a.calls),
		thinking: readThinking(a.thinking),
		last_say: strOrNull(a.last_say),
		out_at_ms: numOrNull(a.out_at_ms)
	};
}

function readNews(v: unknown): NewsView | null {
	const n = obj(v);
	if (typeof n.id !== 'string' || !isSym(n.sym)) return null;
	const l = obj(n.landed);
	return {
		id: n.id,
		sym: n.sym,
		at_ms: num(n.at_ms),
		headline: str(n.headline),
		body: str(n.body),
		landed: n.landed == null ? null : { impact_pct: num(l.impact_pct), meaning: str(l.meaning), class: str(l.class, 'plain') }
	};
}

function readBigThink(v: unknown): BigThink | null {
	const b = obj(v);
	if (typeof b.call_id !== 'string' || typeof b.seat_id !== 'string') return null;
	const verdict = b.verdict === 'paid_off' || b.verdict === 'did_not' ? b.verdict : 'pending';
	return { call_id: b.call_id, seat_id: b.seat_id, tier: tier(b.tier), reserved: num(b.reserved), share: num(b.share), charge: numOrNull(b.charge), verdict };
}

export function readPublic(pub: Json): BurnPublic {
	const p = obj(pub);
	const c = obj(p.clock);
	const l = obj(p.level);
	const prices = obj(p.prices);
	return {
		clock: {
			phase: c.phase === 'over' ? 'over' : 'trading',
			label: str(c.label),
			ends_in_ms: numOrNull(c.ends_in_ms),
			stage_ends_in_ms: numOrNull(c.stage_ends_in_ms)
		},
		board: arr(p.board)
			.map((v, i): BoardRow | null => {
				const r = obj(v);
				if (typeof r.seat_id !== 'string') return null;
				return { seat_id: r.seat_id, rank: num(r.rank, i + 1), value: num(r.value), label: str(r.label), delta: numOrNull(r.delta), status: status(r.status) };
			})
			.filter((r): r is BoardRow => r != null),
		level: { n: num(l.n, 1), multiplier: num(l.multiplier, 1), next_at_ms: numOrNull(l.next_at_ms) },
		prices: Object.fromEntries(TIERS.map((t) => [t, { in: num(obj(prices[t]).in), out: num(obj(prices[t]).out) }])) as BurnPublic['prices'],
		desk_fee_per_s: num(p.desk_fee_per_s),
		tokens: arr(p.tokens)
			.map((v) => {
				const t = obj(v);
				return isSym(t.sym) ? { sym: t.sym, name: str(t.name, t.sym), mark: num(t.mark, 100), change_60s: num(t.change_60s) } : null;
			})
			.filter((t) => t != null),
		news: arr(p.news)
			.map(readNews)
			.filter((n) => n != null),
		agents: arr(p.agents)
			.map(readAgent)
			.filter((a) => a != null),
		big_think: readBigThink(p.big_think)
	};
}

function readLastCall(v: unknown): LastCall | null {
	const c = obj(v);
	if (typeof c.call_id !== 'string') return null;
	return {
		call_id: c.call_id,
		tier: tier(c.tier),
		trigger: trigger(c.trigger),
		status: str(c.status),
		prompt_bytes: num(c.prompt_bytes),
		prompt_tokens: num(c.prompt_tokens),
		completion_tokens: num(c.completion_tokens),
		reserved: num(c.reserved),
		charge: num(c.charge),
		answer: str(c.answer)
	};
}

/** A seat's own part, or null for anyone else. */
export function readMine(mine: Json | null): BurnMine | null {
	const m = obj(mine);
	if (typeof m.brief !== 'string' && m.options == null) return null;
	const options: Record<string, string | number> = {};
	for (const [k, v] of Object.entries(obj(m.options))) if (typeof v === 'string' || typeof v === 'number') options[k] = v;
	return { brief: str(m.brief), options, next_routine_in_ms: numOrNull(m.next_routine_in_ms), last_call: readLastCall(m.last_call) };
}

export function readAdmin(admin: Json | null): BurnAdmin | null {
	const a = obj(admin);
	if (a.ledger == null && a.fair == null) return null;
	const l = obj(a.ledger);
	const prompts: Record<string, string> = {};
	for (const [k, v] of Object.entries(obj(a.last_prompts))) if (typeof v === 'string') prompts[k] = v;
	return {
		fair: perSym(a.fair),
		news_queue: arr(a.news_queue)
			.map((v) => {
				const q = obj(v);
				return typeof q.id === 'string' && isSym(q.sym) ? { id: q.id, sym: q.sym, class: str(q.class), at_ms: num(q.at_ms), impact_pct: num(q.impact_pct) } : null;
			})
			.filter((q) => q != null)
			.sort((x, y) => x.at_ms - y.at_ms),
		ledger: {
			seats: num(l.seats),
			escrow: num(l.escrow),
			thinking: num(l.thinking),
			desk: num(l.desk),
			fees: num(l.fees),
			house: num(l.house),
			total: num(l.total),
			conserved: l.conserved === true
		},
		last_prompts: prompts
	};
}

/** The settings the screens need. Defaults are the game's own. */
export function readSettings(settings: Settings | null | undefined): BurnSettings {
	const s = obj(settings);
	return {
		start_wallet: num(s.start_wallet, 10_000),
		duration_ms: num(s.duration_s, 3600) * 1000,
		level_ms: num(s.level_s, 600) * 1000,
		verdict_ms: num(s.verdict_s, 60) * 1000,
		news_delay_ms: num(s.news_delay_s, 3) * 1000,
		news_land_ms: num(s.news_land_s, 8) * 1000,
		big_think_share: num(s.big_think_share, 0.1),
		desk_fee: num(s.desk_fee, 0.5)
	};
}

// --- Words and numbers ---

/** Credits as shown on screen: whole, with thousands separators and a real minus sign. */
export function credits(n: number): string {
	const r = Math.round(n);
	const text = Math.abs(r).toLocaleString('en-US');
	return r < 0 ? `−${text}` : text;
}

/** "+956", "−1,074", "0". */
export function signedCredits(n: number): string {
	const r = Math.round(n);
	return r > 0 ? `+${credits(r)}` : credits(r);
}

/** A rate per second with at most one decimal: "1.8", "14.4", "230". */
export function rate(n: number): string {
	if (n >= 100) return credits(n);
	return (Math.round(n * 10) / 10).toLocaleString('en-US', { maximumFractionDigits: 1 });
}

/** "+4.0%", "−5.0%". */
export function pct(n: number, digits = 1): string {
	const t = Math.abs(n).toFixed(digits);
	return n > 0 ? `+${t}%` : n < 0 ? `−${t}%` : `${t}%`;
}

export const TIER_LETTER: Record<Tier, string> = { small: 'S', medium: 'M', large: 'L' };
export const TRIGGER_WORD: Record<Trigger, string> = { news: 'news', move: 'a move', routine: 'routine' };

/** Each token's colour on charts and chips. */
export const SYM_COLOR: Record<Sym, string> = { ARC: '#4fa8ff', BEL: '#c48cff', CYN: '#ffb347' };
/** Each tier's colour: the dearer, the hotter. */
export const TIER_COLOR: Record<Tier, string> = { small: '#6fd3b0', medium: '#f2c037', large: '#ff6a3d' };
/** A news class as a word and a tone. */
export const CLASS_INFO: Record<string, { word: string; tone: 'plain' | 'warn' | 'bad' | 'info' }> = {
	plain: { word: 'plain', tone: 'plain' },
	hedged: { word: 'hedged', tone: 'warn' },
	misleading: { word: 'misleading', tone: 'bad' },
	numeric: { word: 'numeric', tone: 'info' }
};
/** A meaning in quotes, unless it already opens with one of its own. */
export function quoted(text: string): string {
	const t = text.trim();
	return /^["“']/.test(t) ? t : `“${t}”`;
}
export const classInfo = (c: string) => CLASS_INFO[c] ?? { word: c, tone: 'plain' as const };

// --- The level clock ---

export interface LevelClock {
	n: number;
	mult: number;
	/** The multiplier the next level brings, or null when the bell comes first. */
	nextMult: number | null;
	nextInMs: number | null;
	/** How far through this level, 0 to 1. */
	progress: number;
	deskFee: number;
	nextDeskFee: number | null;
}

export function levelClock(pub: BurnPublic, settings: BurnSettings): LevelClock {
	const next = pub.clock.phase === 'trading' ? pub.clock.ends_in_ms : null;
	const span = Math.max(1, settings.level_ms);
	return {
		n: pub.level.n,
		mult: pub.level.multiplier,
		nextMult: next == null ? null : pub.level.multiplier * 2,
		nextInMs: next,
		progress: next == null ? 1 : Math.min(1, Math.max(0, 1 - next / span)),
		deskFee: pub.desk_fee_per_s,
		nextDeskFee: next == null ? null : pub.desk_fee_per_s * 2
	};
}

// --- Wallets ---

export type Danger = 'ok' | 'low' | 'critical' | 'out';

/** The wallet against the starting wallet, 0 to 1 (a wallet above the start fills the gauge). */
export function fuel(wallet: number, start: number): number {
	return Math.min(1, Math.max(0, wallet / Math.max(1, start)));
}

/** How long the wallet lasts at the current burn, or null when nothing is burning. */
export function dryInMs(wallet: number, burnPerMin: number): number | null {
	if (wallet <= 0) return 0;
	if (burnPerMin <= 0) return null;
	return (wallet / burnPerMin) * 60_000;
}

export function danger(a: Pick<AgentView, 'status' | 'wallet' | 'burn_per_min'>, start: number): Danger {
	if (a.status === 'out') return 'out';
	const f = fuel(a.wallet, start);
	const dry = dryInMs(a.wallet, a.burn_per_min);
	if (f < 0.1 || (dry != null && dry < 45_000)) return 'critical';
	if (f < 0.25 || (dry != null && dry < 120_000)) return 'low';
	return 'ok';
}

/** A call that just settled, for the charge that pops beside the wallet. */
export interface Settled {
	event_id: number;
	at_ms: number;
	tier: Tier;
	charge: number;
	/** "ok" for an applied answer; "invalid", "late" or "failed" when the call was wasted. */
	status: string;
}

/** The newest settled call of each seat within `windowMs` of `now`. */
export function recentSettles(events: DocEvent[], now: number, windowMs = 3500): Map<string, Settled> {
	const out = new Map<string, Settled>();
	for (let i = events.length - 1; i >= 0; i--) {
		const e = events[i];
		if (e.at_ms < now - windowMs) break;
		if (!e.seat_id || out.has(e.seat_id) || e.at_ms > now) continue;
		if (e.kind !== 'decision' && e.kind !== 'call_wasted') continue;
		const d = obj(e.data);
		out.set(e.seat_id, { event_id: e.id, at_ms: e.at_ms, tier: tier(d.tier), charge: num(d.charge), status: e.kind === 'decision' ? 'ok' : str(d.status, 'wasted') });
	}
	return out;
}

export interface SeatRow {
	agent: AgentView;
	rank: number;
	fuel: number;
	/** The part of the wallet held in escrow for a call in flight, 0 to 1 of the start. */
	held: number;
	dryInMs: number | null;
	danger: Danger;
	/** Spent on thinking against made trading: positive when trading paid for the thinking. */
	net: number;
	/** The tier it calls most, or null before its first call. */
	usualTier: Tier | null;
	settled: Settled | null;
	/** Seconds into the call in flight. */
	thinkingFor: number | null;
}

/** One row per agent, best first (the board's order). */
export function seatRows(pub: BurnPublic, settings: BurnSettings, now: number, events: DocEvent[]): SeatRow[] {
	const rank = new Map(pub.board.map((r) => [r.seat_id, r.rank]));
	const settles = recentSettles(events, now);
	return pub.agents
		.map((a) => {
			const counts = TIERS.map((t) => [t, a.calls[t]] as const).filter(([, n]) => n > 0);
			const usualTier = counts.length ? counts.reduce((best, c) => (c[1] >= best[1] ? c : best))[0] : null;
			return {
				agent: a,
				rank: rank.get(a.seat_id) ?? 99,
				fuel: fuel(a.wallet, settings.start_wallet),
				held: fuel(a.reserved, settings.start_wallet),
				dryInMs: a.status === 'out' ? null : dryInMs(a.wallet, a.burn_per_min),
				danger: danger(a, settings.start_wallet),
				net: a.trading_pnl - a.spent_thinking,
				usualTier,
				settled: settles.get(a.seat_id) ?? null,
				thinkingFor: a.thinking ? Math.max(0, (now - a.thinking.started_ms) / 1000) : null
			};
		})
		.sort((x, y) => x.rank - y.rank);
}

/** "2:10", "0:42", "over 10 min". */
export function dryText(ms: number | null): string {
	if (ms == null) return '—';
	if (ms >= 600_000) return '10 min +';
	const s = Math.max(0, Math.floor(ms / 1000));
	return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}

// --- News ---

export type NewsState = 'waiting' | 'moving' | 'landed';

/** Where a published item is: fair value has not moved yet, is moving, or the move is done. */
export function newsState(item: NewsView, now: number, settings: BurnSettings): { state: NewsState; inMs: number } {
	if (item.landed) return { state: 'landed', inMs: 0 };
	const start = item.at_ms + settings.news_delay_ms;
	if (now < start) return { state: 'waiting', inMs: start - now };
	return { state: 'moving', inMs: Math.max(0, start + settings.news_land_ms - now) };
}

export interface NewsMarker {
	x: number;
	sym: Sym;
	impact: number | null;
	cls: string | null;
}

/** A flag per published item, for the price chart; landed items carry their move. */
export function newsMarkers(events: DocEvent[]): NewsMarker[] {
	const byId = new Map<string, NewsMarker>();
	for (const e of events) {
		const d = obj(e.data);
		const id = str(d.news_id);
		if (!id || !isSym(d.sym)) continue;
		if (e.kind === 'news') byId.set(id, { x: e.at_ms, sym: d.sym, impact: null, cls: null });
		else if (e.kind === 'news_landed') {
			const m = byId.get(id);
			if (m) {
				m.impact = num(d.impact_pct);
				m.cls = str(d.class);
			}
		}
	}
	return [...byId.values()];
}

// --- Series ---

const points = (raw: Json[] | undefined): [number, number][] =>
	(raw ?? []).filter((p): p is [number, number] => Array.isArray(p) && typeof p[0] === 'number' && typeof p[1] === 'number').map((p) => [p[0], p[1]]);

export function markLines(series: Record<string, Json[]>): { sym: Sym; points: [number, number][] }[] {
	return SYMS.map((sym) => ({ sym, points: points(series[`mark:${sym}`]) }));
}

export function seatSeries(series: Record<string, Json[]>, name: 'wallet' | 'burn', seatId: string): [number, number][] {
	return points(series[`${name}:${seatId}`]);
}

export interface CallDot {
	t: number;
	seat_id: string;
	tier: Tier;
	charge: number;
	status: string;
}

/** The `calls` series: `[t_ms, seat_id, tier, charge, status]`. */
export function callDots(series: Record<string, Json[]>): CallDot[] {
	const out: CallDot[] = [];
	for (const p of series.calls ?? []) {
		if (!Array.isArray(p) || typeof p[0] !== 'number' || typeof p[1] !== 'string') continue;
		out.push({ t: p[0], seat_id: p[1], tier: tier(p[2]), charge: num(p[3]), status: str(p[4], 'ok') });
	}
	return out;
}

/** The `level` series: `[t_ms, level, multiplier]`. */
export function levelMarks(series: Record<string, Json[]>): { t: number; n: number; mult: number }[] {
	return (series.level ?? [])
		.filter((p): p is number[] => Array.isArray(p) && p.every((x) => typeof x === 'number'))
		.map((p) => ({ t: p[0], n: p[1], mult: p[2] }));
}

// --- Moments: what gets a full-width banner ---

/** Banner moments for this game's events. `outBefore` counts the seats eliminated before this
 *  event, so the last two can be called. */
export function burnMoment(e: DocEvent, ctx: { seatName: (id: string | null) => string; seats: number; outBefore: number }): Moment | null {
	const d = obj(e.data);
	const who = e.seat_id ? ctx.seatName(e.seat_id) : '';
	const id = `burn-${e.id}`;
	switch (e.kind) {
		case 'stage_started':
			return { id, kind: 'stage', title: 'Burn Rate', subtitle: e.text, seatId: null, ms: 2600 };
		case 'level_up': {
			const by = d.by === 'organizer' ? ' · called early by the organizer' : '';
			return { id, kind: 'level', title: `Level ${num(d.level)} · ×${num(d.multiplier)}`, subtitle: `Every price doubles: thinking and the desk fee${by}`, seatId: null, ms: 2800 };
		}
		case 'big_think':
			return {
				id,
				kind: 'think',
				title: 'Big think',
				subtitle: `${who} stakes ${Math.round(num(d.share) * 100)}% of its wallet on one ${tier(d.tier)} call`,
				seatId: e.seat_id,
				ms: 2800
			};
		case 'big_think_verdict': {
			const paid = d.verdict === 'paid_off';
			return {
				id,
				kind: paid ? 'good' : 'info',
				title: paid ? 'It paid off' : 'It did not pay',
				subtitle: `${who}: ${signedCredits(num(d.pnl))} trading on a ${credits(num(d.charge))} call`,
				seatId: e.seat_id,
				ms: 2600
			};
		}
		case 'news_landed': {
			const cls = str(d.class);
			const impact = num(d.impact_pct);
			if (!(cls === 'misleading' || cls === 'numeric' || Math.abs(impact) >= 5)) return null;
			const best = strOrNull(d.best_seat_id);
			const sym = isSym(d.sym) ? d.sym : '';
			return {
				id,
				kind: 'news',
				title: `${sym} ${pct(impact)}`,
				subtitle: `${classInfo(cls).word}: ${str(d.meaning)}${best ? ` · best read: ${ctx.seatName(best)}` : ''}`,
				seatId: best,
				ms: 3000
			};
		}
		case 'eliminated': {
			const left = ctx.seats - ctx.outBefore - 1;
			const tail = left === 2 ? ' · two agents left' : left === 1 ? '' : ` · ${left} left`;
			return { id, kind: 'eliminated', title: 'Out of credits', subtitle: `${who} · ${e.text.replace(/^.* is out at /, 'out at ').replace(/\.$/, '')}${tail}`, seatId: e.seat_id, ms: 3000 };
		}
		case 'stage_ended': {
			const winner = strOrNull(d.winner_seat_id);
			if (!winner) return null;
			const how = d.end === 'bell' ? 'richest at the bell' : d.end === 'all_out' ? 'out last and best' : 'last agent running';
			return { id, kind: 'winner', title: 'Winner', subtitle: `${ctx.seatName(winner)} · ${how}`, seatId: winner, ms: 4600 };
		}
		default:
			return null;
	}
}

/** Big thinks come in bursts once prices climb; a banner for each would never leave the screen.
 *  One gets a banner when it is the match's first, or stakes at least half a wallet, and no
 *  other big-think banner went up in the last `gapMs`. The rest show in the card and the rail. */
export const BIG_THINK_GAP_MS = 20_000;

/** Moments among `events` newer than `afterId`, at most `max` (a seek or reconnect does not replay
 *  history). Decided from the whole list, so the same events always give the same banners. */
export function burnMoments(events: DocEvent[], afterId: number, seatName: (id: string | null) => string, seats: number, max = 3): Moment[] {
	let out = 0;
	let bigs = 0;
	let lastBig = -Infinity;
	const moments: Moment[] = [];
	for (const e of events) {
		let keep = true;
		if (e.kind === 'big_think') {
			const share = num(obj(e.data).share);
			keep = (bigs === 0 || share >= 0.5) && e.at_ms - lastBig >= BIG_THINK_GAP_MS;
			bigs += 1;
			if (keep) lastBig = e.at_ms;
		} else if (e.kind === 'big_think_verdict') {
			keep = obj(e.data).verdict === 'paid_off';
		}
		if (keep && e.id > afterId) {
			const m = burnMoment(e, { seatName, seats, outBefore: out });
			if (m) moments.push(m);
		}
		if (e.kind === 'eliminated') out += 1;
	}
	return moments.length > max ? moments.slice(moments.length - max) : moments;
}

// --- The event rail ---

const RAIL_KINDS = new Set(['stage_started', 'level_up', 'news', 'news_landed', 'decision', 'call_wasted', 'cannot_afford', 'big_think', 'big_think_verdict', 'eliminated', 'stage_ended', 'ruling']);

/** The events worth a line on the rail: everything but call starts (those show on the wallets). */
export function railEvents(events: DocEvent[]): DocEvent[] {
	return events.filter((e) => RAIL_KINDS.has(e.kind));
}

// --- The finish and the results ---

export interface FinalRow {
	seat_id: string;
	rank: number;
	status: SeatStatus;
	wallet: number;
	trading_pnl: number;
	spent_thinking: number;
	spent_desk: number;
	calls: Record<Tier, number>;
	out_at_ms: number | null;
}

/** The final table, from the live document (the results arrive a moment later). */
export function finalRows(pub: BurnPublic): FinalRow[] {
	const agents = new Map(pub.agents.map((a) => [a.seat_id, a]));
	return pub.board
		.map((r) => {
			const a = agents.get(r.seat_id);
			return {
				seat_id: r.seat_id,
				rank: r.rank,
				status: r.status,
				wallet: r.value,
				trading_pnl: a?.trading_pnl ?? 0,
				spent_thinking: a?.spent_thinking ?? 0,
				spent_desk: a?.spent_desk ?? 0,
				calls: a?.calls ?? { small: 0, medium: 0, large: 0 },
				out_at_ms: a?.out_at_ms ?? null
			};
		})
		.sort((x, y) => x.rank - y.rank);
}

export function readDetail(detail: Json): ResultDetail {
	const d = obj(detail);
	return {
		wallet: num(d.wallet),
		trading_pnl: num(d.trading_pnl),
		spent_thinking: num(d.spent_thinking),
		spent_desk: num(d.spent_desk),
		fees: num(d.fees),
		calls: perTier(d.calls),
		wasted: num(d.wasted),
		refused: num(d.refused),
		big_thinks: num(d.big_thinks),
		paid_off: num(d.paid_off),
		out_at_ms: numOrNull(d.out_at_ms),
		out_level: numOrNull(d.out_level)
	};
}

export function readSummary(summary: Json): ResultSummary {
	const s = obj(summary);
	const reads: ResultSummary['reads'] = {};
	for (const [cls, byTier] of Object.entries(obj(s.reads))) {
		const t = obj(byTier);
		reads[cls] = Object.fromEntries(TIERS.map((k) => [k, { right: num(obj(t[k]).right), total: num(obj(t[k]).total) }])) as Record<Tier, { right: number; total: number }>;
	}
	return {
		end: str(s.end, 'bell'),
		winner_seat_id: strOrNull(s.winner_seat_id),
		duration_ms: num(s.duration_ms),
		levels: num(s.levels, 1),
		calls: num(s.calls),
		credits_thinking: num(s.credits_thinking),
		credits_desk: num(s.credits_desk),
		news: arr(s.news)
			.map((v) => {
				const n = obj(v);
				return typeof n.id === 'string' && isSym(n.sym) ? { id: n.id, sym: n.sym, class: str(n.class), impact_pct: num(n.impact_pct), best_seat_id: strOrNull(n.best_seat_id) } : null;
			})
			.filter((n) => n != null),
		reads
	};
}

/** The last stage that counted, or null. */
export function finalResult(results: ModuleStageResult[] | null | undefined): ModuleStageResult | null {
	return [...(results ?? [])].reverse().find((r) => !r.voided) ?? null;
}

export const END_WORDS: Record<string, string> = {
	last_running: 'last agent running',
	bell: 'richest at the bell',
	all_out: 'everyone went out; the last out wins'
};

/** The reads table: a row per news class, a cell per tier, as "right of total" and a share. */
export function readsTable(reads: ResultSummary['reads']): { cls: string; cells: { tier: Tier; right: number; total: number; share: number | null }[] }[] {
	return CLASSES.map((cls) => ({
		cls,
		cells: TIERS.map((t) => {
			const c = reads[cls]?.[t] ?? { right: 0, total: 0 };
			return { tier: t, right: c.right, total: c.total, share: c.total ? c.right / c.total : null };
		})
	}));
}

/** The seat's options as label and value, in the entry form's order. */
export const OPTION_LABELS: [string, string][] = [
	['routine_every', 'Routine'],
	['routine_tier', 'Routine tier'],
	['news_tier', 'News tier'],
	['move_trigger', 'Move trigger'],
	['move_tier', 'Move tier'],
	['context', 'Context'],
	['large_floor', 'Large floor']
];

export function optionRows(options: Record<string, string | number>): { label: string; value: string }[] {
	return OPTION_LABELS.filter(([k]) => k in options).map(([k, label]) => {
		const v = options[k];
		const value = k === 'move_trigger' && v !== 'off' ? `${v}% in 10 s` : k === 'large_floor' ? credits(Number(v)) : String(v);
		return { label, value };
	});
}

// --- The big think ---

export interface BigThinkState {
	big: BigThink;
	/** Still thinking, answered and waiting for its verdict, or judged. */
	phase: 'thinking' | 'waiting' | 'paid_off' | 'did_not';
	verdictInMs: number | null;
	/** Trading made over the verdict window, once judged. */
	pnl: number | null;
	/** When the call started, for "how long ago". */
	at_ms: number | null;
}

export function bigThinkState(big: BigThink | null, events: DocEvent[], now: number, settings: BurnSettings): BigThinkState | null {
	if (!big) return null;
	let started: number | null = null;
	let answered: number | null = null;
	let pnl: number | null = null;
	for (const e of events) {
		const d = obj(e.data);
		if (d.call_id !== big.call_id) continue;
		if (e.kind === 'big_think') started = e.at_ms;
		else if (e.kind === 'decision') answered = e.at_ms;
		else if (e.kind === 'big_think_verdict') pnl = num(d.pnl);
	}
	if (big.verdict !== 'pending') return { big, phase: big.verdict, verdictInMs: null, pnl, at_ms: started };
	if (answered == null) return { big, phase: 'thinking', verdictInMs: null, pnl: null, at_ms: started };
	return { big, phase: 'waiting', verdictInMs: Math.max(0, answered + settings.verdict_ms - now), pnl: null, at_ms: started };
}

// --- The lobby ---

export interface LadderRow {
	n: number;
	mult: number;
	startsMs: number;
	deskPerS: number;
	/** Desk fees an agent that never thinks has paid by the end of this level. */
	idleTotal: number;
	/** What the longest large answer costs at this level, in credits. */
	largeAnswer: number;
}

/** The price ladder the match will climb: every level doubles the desk fee and model prices. */
export function priceLadder(settings: Settings | null | undefined): LadderRow[] {
	const s = obj(settings);
	const b = readSettings(settings);
	const levels = Math.max(1, Math.ceil(b.duration_ms / Math.max(1, b.level_ms)));
	const priceOut = num(s.price_large_out, 75);
	const maxOut = num(s.max_out_large, 3000);
	const rows: LadderRow[] = [];
	let idle = 0;
	for (let i = 0; i < Math.min(levels, 12); i++) {
		const mult = 2 ** i;
		const start = i * b.level_ms;
		const span = Math.min(b.level_ms, b.duration_ms - start);
		idle += (b.desk_fee * mult * span) / 1000;
		rows.push({ n: i + 1, mult, startsMs: start, deskPerS: b.desk_fee * mult, idleTotal: idle, largeAnswer: (mult * maxOut * priceOut) / 1000 });
	}
	return rows;
}

// --- The entry ---

const CONTEXT_BYTES: Record<string, number> = { lean: 3000, standard: 7000, rich: 16_000 };

/** The thinking policy in plain words, one sentence per trigger. */
export function policyWords(options: Record<string, unknown>): string[] {
	const o = (k: string) => String(options[k] ?? '');
	const out: string[] = [];
	out.push(o('news_tier') === 'ignore' || !o('news_tier') ? 'Ignores the news.' : `When news is published, asks a ${o('news_tier')} model.`);
	out.push(o('move_trigger') === 'off' || !o('move_trigger') ? 'Ignores price moves.' : `When a token moves ${o('move_trigger')}% in 10 s, asks a ${o('move_tier') || 'small'} model.`);
	out.push(o('routine_every') === 'off' || !o('routine_every') ? 'Never thinks on a timer.' : `Otherwise asks a ${o('routine_tier') || 'small'} model ${o('routine_every').replace(/s$/, ' s')} after its last call ends.`);
	const floor = num(options.large_floor);
	if (floor > 0) out.push(`Below ${credits(floor)} credits, a large call is made as medium.`);
	out.push(`Sends ${o('context') || 'standard'} context: up to ${credits((CONTEXT_BYTES[o('context')] ?? 7000) / 1000)} KB a call.`);
	return out;
}

/** The most one call can cost, per tier, at the first and the last level, with this context. */
export function callCosts(settings: Settings | null | undefined, context: string): { tier: Tier; first: number; last: number }[] {
	const s = obj(settings);
	const ladder = priceLadder(settings);
	const lastMult = ladder.at(-1)?.mult ?? 1;
	const bytes = (CONTEXT_BYTES[context] ?? 7000) + 1500;
	const maxOut: Record<Tier, number> = { small: 300, medium: 1500, large: 3000 };
	return TIERS.map((t) => {
		const pin = num(s[`price_${t}_in`], t === 'small' ? 2 : t === 'medium' ? 8 : 25);
		const pout = num(s[`price_${t}_out`], t === 'small' ? 6 : t === 'medium' ? 24 : 75);
		const out = num(s[`max_out_${t}`], maxOut[t]);
		const worst = (bytes * pin + out * pout) / 1000;
		return { tier: t, first: worst, last: worst * lastMult };
	});
}
