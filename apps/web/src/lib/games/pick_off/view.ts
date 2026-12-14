// Pick-Off's document read into typed shapes with safe defaults, and the pure functions that turn
// it into what the components draw: the book with its makers and fresh fills, the makers' board
// and their states, the clocks, the charts, banner moments, the phone's buttons and answers, the
// organizer's schedule, the entry and the results. No Svelte here, so all of it is unit-tested.

import type { DocEvent, EntrySpec, Json, ModuleEntry, ModuleStageResult, Settings } from '../../api/types.ts';
import type { Moment } from '../../show/moments.ts';
import type {
	BoardRow,
	BoardStatus,
	BonusView,
	CrowdView,
	Faults,
	JumpView,
	Level,
	PersonRow,
	Phase,
	PoAdmin,
	PoPublic,
	PoSeatMine,
	PoSettings,
	PoSpectatorMine,
	Quote,
	ResultDetail,
	ResultSummary,
	SeatPublic,
	Side,
	SpectatorTip,
	TipOut,
	Trade
} from './types.ts';

// --- Reading ---

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (v != null && typeof v === 'object' && !Array.isArray(v) ? (v as Obj) : {});
const arr = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
const num = (v: unknown, d = 0): number => (typeof v === 'number' && Number.isFinite(v) ? v : d);
const numOrNull = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null);
const str = (v: unknown, d = ''): string => (typeof v === 'string' ? v : d);
const strs = (v: unknown): string[] => arr(v).filter((x): x is string => typeof x === 'string');
const phase = (v: unknown): Phase => (v === 'trading' || v === 'over' ? v : 'warmup');
const status = (v: unknown): BoardStatus => (v === 'out' || v === 'winner' ? v : 'in');
const side = (v: unknown): Side => (v === 'sell' ? 'sell' : 'buy');
const faults = (v: unknown): Faults => {
	const f = obj(v);
	return { late: num(f.late), invalid: num(f.invalid), failed: num(f.failed) };
};
const quote = (v: unknown): Quote | null => {
	const q = obj(v);
	return typeof q.price === 'number' ? { price: round2(q.price), size: num(q.size) } : null;
};
const numMap = (v: unknown): Record<string, number> => {
	const out: Record<string, number> = {};
	for (const [k, x] of Object.entries(obj(v))) if (typeof x === 'number' && Number.isFinite(x)) out[k] = x;
	return out;
};
/** Prices come as floats; the book's tick is a cent. */
const round2 = (n: number): number => Math.round(n * 100) / 100;

function readLevel(v: unknown): Level | null {
	const l = obj(v);
	if (typeof l.price !== 'number') return null;
	return {
		price: round2(l.price),
		size: num(l.size),
		by: arr(l.by)
			.map((x) => {
				const b = obj(x);
				return typeof b.seat_id === 'string' ? { seat_id: b.seat_id, size: num(b.size) } : null;
			})
			.filter((b) => b != null)
	};
}

function readSeat(v: unknown): SeatPublic | null {
	const s = obj(v);
	if (typeof s.seat_id !== 'string') return null;
	const f = obj(s.flow_20);
	const p = obj(s.picked_off);
	return {
		seat_id: s.seat_id,
		name: str(s.name, s.seat_id),
		entry: str(s.entry),
		model_bytes: num(s.model_bytes),
		digest: str(s.digest),
		rank: num(s.rank, 99),
		status: status(s.status),
		score: num(s.score),
		profit: num(s.profit),
		bonus: num(s.bonus),
		inventory: num(s.inventory),
		bid: quote(s.bid),
		ask: quote(s.ask),
		width_ticks: numOrNull(s.width_ticks),
		clamped: s.clamped === true,
		full: s.full === 'bid' || s.full === 'ask' ? s.full : null,
		flow_20: { signed: num(f.signed), gross: num(f.gross), onesided: num(f.onesided), conc: num(f.conc) },
		share_20: num(s.share_20),
		picked_off: { lots: num(p.lots), loss: num(p.loss) },
		drain_60: num(s.drain_60),
		faults: faults(s.faults),
		dark: s.dark === true
	};
}

function readTrade(v: unknown): Trade | null {
	const t = obj(v);
	if (typeof t.seat_id !== 'string' || typeof t.price !== 'number') return null;
	return {
		id: num(t.id),
		at_ms: num(t.at_ms),
		seat_id: t.seat_id,
		side: side(t.side),
		price: round2(t.price),
		size: num(t.size),
		taker: t.taker === 'crowd' ? 'crowd' : 'backfill',
		name: typeof t.name === 'string' ? t.name : null
	};
}

function readPerson(v: unknown, i: number): PersonRow | null {
	const p = obj(v);
	if (typeof p.name !== 'string') return null;
	return { rank: num(p.rank, i + 1), name: p.name, extracted: num(p.extracted), trades: num(p.trades), tipped: num(p.tipped) };
}

function readJump(v: unknown): JumpView | null {
	const j = obj(v);
	if (typeof j.id !== 'number') return null;
	return {
		id: j.id,
		at_ms: num(j.at_ms),
		from: num(j.from),
		to: num(j.to),
		pct: num(j.pct),
		tipped_names: strs(j.tipped_names),
		tipped_backfill: num(j.tipped_backfill),
		tipped_take: num(j.tipped_take),
		picked_off: arr(j.picked_off)
			.map((x) => {
				const p = obj(x);
				return typeof p.seat_id === 'string' ? { seat_id: p.seat_id, lots: num(p.lots), loss: num(p.loss) } : null;
			})
			.filter((p) => p != null)
	};
}

function readTip(v: unknown): TipOut | null {
	const t = obj(v);
	if (typeof t.id !== 'number') return null;
	return { id: t.id, tipped: num(t.tipped), pool: num(t.pool), jump_in_ms: num(t.jump_in_ms) };
}

export function readPublic(pub: Json): PoPublic {
	const p = obj(pub);
	const c = obj(p.clock);
	const m = obj(p.market);
	const book = obj(p.book);
	const b = obj(p.bonus);
	const cr = obj(p.crowd);
	const bonus: BonusView = { window: num(b.window), ends_in_ms: num(b.ends_in_ms), pool: num(b.pool), counted: numMap(b.counted) };
	const crowd: CrowdView = {
		joined: num(cr.joined),
		active: num(cr.active),
		backfill_on: num(cr.backfill_on),
		net_10s: num(cr.net_10s),
		top: arr(cr.top)
			.map(readPerson)
			.filter((x) => x != null)
	};
	return {
		clock: { phase: phase(c.phase), label: str(c.label), ends_in_ms: numOrNull(c.ends_in_ms), stage_ends_in_ms: numOrNull(c.stage_ends_in_ms) },
		board: arr(p.board)
			.map((v, i): BoardRow | null => {
				const r = obj(v);
				if (typeof r.seat_id !== 'string') return null;
				return { seat_id: r.seat_id, rank: num(r.rank, i + 1), value: num(r.value), label: str(r.label), delta: numOrNull(r.delta), status: status(r.status) };
			})
			.filter((r) => r != null),
		step: num(p.step),
		market: { ref: num(m.ref), bid: numOrNull(m.bid), ask: numOrNull(m.ask), volume: num(m.volume), counted: num(m.counted) },
		book: {
			bids: arr(book.bids)
				.map(readLevel)
				.filter((l) => l != null),
			asks: arr(book.asks)
				.map(readLevel)
				.filter((l) => l != null)
		},
		seats: arr(p.seats)
			.map(readSeat)
			.filter((s) => s != null),
		tip: readTip(p.tip),
		last_jump: readJump(p.last_jump),
		bonus,
		crowd,
		tape: arr(p.tape)
			.map(readTrade)
			.filter((t) => t != null)
	};
}

function readSpectatorTip(v: unknown): SpectatorTip | null {
	const t = obj(v);
	if (typeof t.id !== 'number') return null;
	const band = arr(t.size_band).filter((x): x is number => typeof x === 'number');
	return { id: t.id, direction: t.direction === 'down' ? 'down' : 'up', size_band: [band[0] ?? 0, band[1] ?? band[0] ?? 0], jump_in_ms: num(t.jump_in_ms) };
}

/** A seat's or a spectator's own part, or null for anyone else. */
export function readMine(mine: Json | null): PoSpectatorMine | PoSeatMine | null {
	const m = obj(mine);
	if (typeof m.spectator_id === 'string') {
		const last = m.last == null ? null : obj(m.last);
		return {
			kind: 'spectator',
			spectator_id: m.spectator_id,
			name: str(m.name, m.spectator_id),
			cash: num(m.cash),
			position: num(m.position),
			avg_price: numOrNull(m.avg_price),
			extracted: num(m.extracted),
			rank: numOrNull(m.rank),
			of: num(m.of),
			trades: num(m.trades),
			cooldown_ms: num(m.cooldown_ms),
			max_buy: num(m.max_buy),
			max_sell: num(m.max_sell),
			buy_at: numOrNull(m.buy_at),
			sell_at: numOrNull(m.sell_at),
			tip: readSpectatorTip(m.tip),
			tips: num(m.tips),
			kicked: m.kicked === true,
			last: last ? { order_id: num(last.order_id), side: side(last.side), filled: num(last.filled), avg_price: numOrNull(last.avg_price) } : null
		};
	}
	if (m.quote == null || typeof m.quote !== 'object') return null;
	const q = obj(m.quote);
	const last = m.last == null ? null : obj(m.last);
	return {
		kind: 'seat',
		last: last
			? {
					observation: arr(last.observation).map((x) => num(x)),
					action: arr(last.action).map((x) => num(x)),
					status: str(last.status, 'ok'),
					micros: num(last.micros)
				}
			: null,
		quote: { d_bid: num(q.d_bid), d_ask: num(q.d_ask), bid_size: num(q.bid_size), ask_size: num(q.ask_size), clamped: q.clamped === true }
	};
}

export function readAdmin(admin: Json | null): PoAdmin | null {
	if (admin == null) return null;
	const a = obj(admin);
	const s = obj(a.schedule);
	const tip = a.tip == null ? null : obj(a.tip);
	const bf = obj(a.backfill);
	const l = obj(a.ledger);
	const timing: PoAdmin['timing'] = {};
	for (const [k, v] of Object.entries(obj(a.timing))) {
		const t = obj(v);
		timing[k] = { calls: num(t.calls), max_micros: num(t.max_micros), mean_micros: num(t.mean_micros) };
	}
	return {
		schedule: {
			jumps: arr(s.jumps)
				.map((v) => {
					const j = obj(v);
					return typeof j.id === 'number' ? { id: j.id, step: num(j.step), pct: num(j.pct) } : null;
				})
				.filter((j) => j != null),
			herds: arr(s.herds)
				.map((v) => {
					const h = obj(v);
					return typeof h.step === 'number' ? { step: h.step, steps: num(h.steps), side: str(h.side) } : null;
				})
				.filter((h) => h != null)
		},
		tip: tip && typeof tip.id === 'number' ? { id: tip.id, direction: tip.direction === 'down' ? 'down' : 'up', drawn: strs(tip.drawn), pool: num(tip.pool) } : null,
		next_pool: num(a.next_pool),
		backfill: { on: num(bf.on), tipped: num(bf.tipped), extracted: num(bf.extracted) },
		ledger: { cash_sum: String(l.cash_sum ?? '0'), positions_net: num(l.positions_net), zero_sum: String(l.zero_sum ?? '0'), ok: l.ok !== false },
		timing,
		kicked: strs(a.kicked)
	};
}

/** The rules the screens show, from the match's settings; the design page's defaults fill gaps
 *  only so a page drawn before the settings arrive does not divide by zero. */
export function readSettings(settings: Settings | null | undefined): PoSettings {
	const s = (settings ?? {}) as Record<string, unknown>;
	const n = (k: string, d: number) => num(s[k], d);
	return {
		duration_s: n('duration_s', 3600),
		warmup_s: n('warmup_s', 20),
		step_ms: Math.max(1, n('step_ms', 500)),
		start_ref: n('start_ref', 25),
		jump_every_s: n('jump_every_s', 150),
		tip_lead_s: n('tip_lead_s', 20),
		jump_min_pct: n('jump_min_pct', 2),
		jump_max_pct: n('jump_max_pct', 5),
		tip_share: n('tip_share', 0.1),
		tip_min: n('tip_min', 3),
		maker_cash: Math.max(1, n('maker_cash', 10000)),
		max_inventory: Math.max(1, n('max_inventory', 200)),
		max_offset_ticks: Math.max(1, n('max_offset_ticks', 40)),
		max_quote_lots: Math.max(1, n('max_quote_lots', 50)),
		deadline_ms: n('deadline_ms', 20),
		model_cap_bytes: Math.max(1, n('model_cap_bytes', 65536)),
		bonus_window_s: Math.max(1, n('bonus_window_s', 60)),
		flow_pool: n('flow_pool', 60),
		count_cap: n('count_cap', 30),
		crowd_start: n('crowd_start', 1000),
		crowd_max_order: Math.max(1, n('crowd_max_order', 5)),
		crowd_max_position: n('crowd_max_position', 20),
		crowd_cooldown_ms: n('crowd_cooldown_ms', 1000),
		active_s: n('active_s', 120),
		backfill_target: n('backfill_target', 50)
	};
}

// --- Words and numbers ---

/** "9.5 KiB", "64 KiB": as the game writes sizes. */
export function kib(bytes: number): string {
	// A file of a few bytes would read 0.0 KiB, which looks like nothing at all.
	if (bytes < 100) return `${bytes} B`;
	const k = bytes / 1024;
	return k >= 10 ? `${Math.round(k)} KiB` : `${k.toFixed(1)} KiB`;
}

/** Credits to two decimals: "1,204.50". */
export const credits = (n: number): string => Math.abs(n).toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 });

/** "+12.40", "−3.10", "0.00": a real minus sign, so columns line up. */
export function signedCredits(n: number): string {
	const r = Math.round(n * 100) / 100;
	if (r > 0) return `+${credits(r)}`;
	if (r < 0) return `−${credits(r)}`;
	return '0.00';
}

/** A price: "25.02". */
export const px = (n: number | null | undefined): string => (n == null ? '—' : n.toFixed(2));

/** "+3.6 %", "−2.5 %". */
export function signedPct(pct: number): string {
	const a = Math.abs(pct).toFixed(1);
	// Signed by what is shown: −0.04 % reads "0.0 %", not "−0.0 %".
	return Number(a) === 0 ? `${a} %` : pct > 0 ? `+${a} %` : `−${a} %`;
}

/** "+5", "−12", "0": lots. */
export const signedLots = (n: number): string => (n > 0 ? `+${n}` : n < 0 ? `−${-n}` : '0');

export function ordinal(n: number): string {
	const s = n % 100 >= 11 && n % 100 <= 13 ? 'th' : n % 10 === 1 ? 'st' : n % 10 === 2 ? 'nd' : n % 10 === 3 ? 'rd' : 'th';
	return `${n}${s}`;
}

const WORDS = ['No one', 'One', 'Two', 'Three', 'Four', 'Five', 'Six', 'Seven', 'Eight', 'Nine', 'Ten', 'Eleven', 'Twelve'];
/** "Six", "14": a count at the start of a sentence. */
export const countWord = (n: number): string => WORDS[n] ?? String(n);

/** The short name a crowded screen can afford: the first word, or the first 12 letters. */
export function shortName(name: string, max = 12): string {
	if (name.length <= max) return name;
	const first = name.split(/\s+/)[0];
	if (first.length >= 3 && first.length <= max) return first.replace(/[’']s$/, '');
	return `${name.slice(0, max - 1)}…`;
}

// --- The clocks ---

export interface TopView {
	phase: Phase;
	/** Big words for the phase. */
	title: string;
	/** Time left in the phase; null when over. */
	endsInMs: number | null;
	spanMs: number;
	ref: number;
	/** `ref` against the start of the match, percent. */
	sinceStartPct: number;
	tip: TipOut | null;
	/** A tip's full lead, for the countdown's ring. */
	tipSpanMs: number;
	lastJump: JumpView | null;
	bonus: BonusView;
	bonusSpanMs: number;
}

export function topView(pub: PoPublic, settings: PoSettings): TopView {
	const p = pub.clock.phase;
	const span = p === 'warmup' ? settings.warmup_s * 1000 : (settings.duration_s - settings.warmup_s) * 1000;
	return {
		phase: p,
		title: p === 'over' ? 'Final' : p === 'warmup' ? 'Warm-up' : 'Trading',
		endsInMs: p === 'over' ? null : pub.clock.ends_in_ms,
		spanMs: Math.max(1, span),
		ref: pub.market.ref,
		sinceStartPct: settings.start_ref > 0 ? ((pub.market.ref - settings.start_ref) / settings.start_ref) * 100 : 0,
		tip: p === 'trading' ? pub.tip : null,
		tipSpanMs: Math.max(1, settings.tip_lead_s * 1000),
		lastJump: pub.last_jump,
		bonus: pub.bonus,
		bonusSpanMs: settings.bonus_window_s * 1000
	};
}

// --- The book ---

/** How long a fill lights up the level it hit. */
export const FLASH_MS = 2000;

export interface BookSeg {
	seat_id: string;
	size: number;
	/** Lots this maker sold (asks) or bought (bids) at this price in the last two seconds. */
	hit: number;
}

export interface BookRow {
	side: 'bid' | 'ask';
	price: number;
	size: number;
	/** Ticks from `ref`: positive away from it on either side. */
	ticks: number;
	segs: BookSeg[];
	/** All lots filled at this level in the last two seconds. */
	hit: number;
	/** The best price on its side. */
	best: boolean;
}

export interface AwayChip {
	seat_id: string;
	/** `full`: at the inventory cap; `far`: quoting well out or past the levels shown;
	 *  `pulled`: just moved its quote out (a `pulled` event in the last ten seconds). */
	why: 'full' | 'far' | 'pulled' | 'none';
	price: number | null;
	ticks: number | null;
}

export interface BookView {
	/** Farthest first, so the best ask sits just above the reference line. */
	asks: BookRow[];
	/** Best first. */
	bids: BookRow[];
	/** The largest level, for the bars' scale. */
	scale: number;
	ref: number;
	spreadTicks: number | null;
	away: { bid: AwayChip[]; ask: AwayChip[] };
}

const tickOf = (n: number) => Math.round(n * 100);

/** Fills in the last two seconds by level and maker: a buy takes from the asks. */
export function freshHits(tape: Trade[], now: number, windowMs = FLASH_MS): Map<string, Map<string, number>> {
	const out = new Map<string, Map<string, number>>();
	for (const t of tape) {
		if (t.at_ms < now - windowMs || t.at_ms > now + 50) continue;
		const key = `${t.side === 'buy' ? 'ask' : 'bid'}:${tickOf(t.price)}`;
		const m = out.get(key) ?? new Map<string, number>();
		m.set(t.seat_id, (m.get(t.seat_id) ?? 0) + t.size);
		out.set(key, m);
	}
	return out;
}

/** Seats whose last `pulled` event is under ten seconds old, with the side they pulled. */
export function recentPulls(events: DocEvent[], now: number, withinMs = 10_000): Map<string, 'bid' | 'ask'> {
	const out = new Map<string, 'bid' | 'ask'>();
	for (const e of events) {
		if (e.kind !== 'pulled' || e.at_ms < now - withinMs || e.at_ms > now) continue;
		const d = obj(e.data);
		const seat = str(d.seat_id, e.seat_id ?? '');
		if (seat) out.set(seat, d.side === 'bid' ? 'bid' : 'ask');
	}
	return out;
}

/** The book's levels nearest the reference, `levels` a side; makers resting farther out are
 *  listed as away. */
export function bookView(pub: PoPublic, settings: PoSettings, now: number, pulls: Map<string, 'bid' | 'ask'> = new Map(), levels = 6): BookView {
	const ref = pub.market.ref;
	// Well out: a quarter of the widest quote allowed, which jumps pass straight through. Those
	// levels stay out of the ladder, so it never shows a gap of dozens of ticks; their makers are
	// listed as away instead.
	const far = Math.max(3, Math.round(settings.max_offset_ticks / 4));
	const near = (l: Level) => Math.abs(tickOf(l.price) - tickOf(ref)) < far;
	const shownAsks = pub.book.asks.filter(near).slice(0, levels);
	const shownBids = pub.book.bids.filter(near).slice(0, levels);
	const hits = freshHits(pub.tape, now);
	const row = (s: 'bid' | 'ask', l: Level, i: number): BookRow => {
		const h = hits.get(`${s}:${tickOf(l.price)}`);
		const segs = l.by.map((b) => ({ seat_id: b.seat_id, size: b.size, hit: h?.get(b.seat_id) ?? 0 }));
		// A maker that was hit and then left the level still flashes there.
		for (const [seat, lots] of h ?? []) if (!segs.some((x) => x.seat_id === seat)) segs.push({ seat_id: seat, size: 0, hit: lots });
		return {
			side: s,
			price: l.price,
			size: l.size,
			ticks: s === 'ask' ? tickOf(l.price) - tickOf(ref) : tickOf(ref) - tickOf(l.price),
			segs,
			hit: [...(h?.values() ?? [])].reduce((a, b) => a + b, 0),
			best: i === 0
		};
	};
	const asks = shownAsks.map((l, i) => row('ask', l, i)).reverse();
	const bids = shownBids.map((l, i) => row('bid', l, i));
	const scale = Math.max(1, ...asks.map((r) => r.size), ...bids.map((r) => r.size));
	const shownAsk = new Set(shownAsks.map((l) => tickOf(l.price)));
	const shownBid = new Set(shownBids.map((l) => tickOf(l.price)));
	const away: BookView['away'] = { bid: [], ask: [] };
	for (const s of pub.seats) {
		if (s.status === 'out') continue;
		for (const sd of ['bid', 'ask'] as const) {
			const q = s[sd];
			const ticks = q ? (sd === 'ask' ? tickOf(q.price) - tickOf(ref) : tickOf(ref) - tickOf(q.price)) : null;
			let why: AwayChip['why'] | null = null;
			if (s.full === sd) why = 'full';
			else if (!q) why = 'none';
			// A maker back in the ladder since its pull is not away.
			else if (!(sd === 'ask' ? shownAsk : shownBid).has(tickOf(q.price))) why = pulls.get(s.seat_id) === sd ? 'pulled' : 'far';
			if (why) away[sd].push({ seat_id: s.seat_id, why, price: q?.price ?? null, ticks });
		}
	}
	// The news first: a fresh pull, then a full side, then a missing quote, then the far ones.
	const weight = { pulled: 0, full: 1, none: 2, far: 3 };
	for (const sd of ['bid', 'ask'] as const) away[sd].sort((a, b) => weight[a.why] - weight[b.why]);
	const spread = pub.market.bid != null && pub.market.ask != null ? tickOf(pub.market.ask) - tickOf(pub.market.bid) : null;
	return { asks, bids, scale, ref, spreadTicks: spread, away };
}

// --- The makers' board ---

export type MakerState = 'winner' | 'out' | 'hit' | 'draining' | 'starving' | 'best' | 'steady';

export const STATE_WORD: Record<MakerState, string> = {
	winner: 'winner',
	out: 'out',
	hit: 'picked off',
	draining: 'draining',
	starving: 'starving',
	best: 'best',
	steady: ''
};

/** How long a picked-off maker's row looks hit after the jump. */
export const HIT_MS = 12_000;

export interface MakerRow {
	seat: SeatPublic;
	rank: number;
	state: MakerState;
	/** The score's change over the last 60 s. */
	delta: number | null;
	/** Inventory against the cap, −1 to 1. */
	inv: number;
	/** This window's counted lots against all counted. */
	windowShare: number;
	/** The last jump's damage, while the row looks hit; `big` for the losses that matter (at
	 *  least a fifth of the worst). */
	hit: { lots: number; loss: number; big: boolean } | null;
}

export function makerRows(pub: PoPublic, settings: PoSettings, now: number): MakerRow[] {
	const bySeat = new Map(pub.seats.map((s) => [s.seat_id, s]));
	const counted = Object.values(pub.bonus.counted).reduce((a, b) => a + b, 0);
	const trading = pub.clock.phase === 'trading';
	const over = pub.clock.phase === 'over';
	const drainLimit = -0.01 * settings.maker_cash;
	const jump = pub.last_jump;
	const fresh = jump && now - jump.at_ms >= 0 && now - jump.at_ms < HIT_MS && !over;
	const live = pub.seats.filter((s) => s.status !== 'out');
	const top = live.reduce<SeatPublic | null>((b, s) => (!b || s.drain_60 > b.drain_60 ? s : b), null);
	const best = top && top.drain_60 > 0 && live.filter((s) => s.drain_60 === top.drain_60).length === 1 ? top.seat_id : null;
	const worstLoss = fresh ? Math.max(0, ...jump.picked_off.map((p) => p.loss)) : 0;
	const order = pub.board.length ? pub.board.map((b) => b.seat_id) : [...pub.seats].sort((a, b) => a.rank - b.rank).map((s) => s.seat_id);
	const rows: MakerRow[] = [];
	for (const id of order) {
		const seat = bySeat.get(id);
		if (!seat) continue;
		const b = pub.board.find((r) => r.seat_id === id);
		const picked = fresh ? (jump.picked_off.find((p) => p.seat_id === id) ?? null) : null;
		const windowShare = counted > 0 ? (pub.bonus.counted[id] ?? 0) / counted : 0;
		let state: MakerState = 'steady';
		if (seat.status === 'out') state = 'out';
		else if (seat.status === 'winner') state = 'winner';
		else if (over) state = 'steady';
		else if (picked && picked.loss > 0) state = 'hit';
		else if (seat.drain_60 < drainLimit) state = 'draining';
		// Starving: almost none of the flow now, nor in this bonus window so far.
		else if (trading && seat.share_20 < 0.02 && windowShare < 0.02 && pub.bonus.window > 0) state = 'starving';
		else if (id === best) state = 'best';
		rows.push({
			seat,
			rank: b?.rank ?? seat.rank,
			state,
			delta: b?.delta ?? null,
			inv: Math.max(-1, Math.min(1, seat.inventory / settings.max_inventory)),
			windowShare,
			hit: picked ? { lots: picked.lots, loss: picked.loss, big: picked.loss >= worstLoss / 5 } : null
		});
	}
	return rows;
}

// --- The charts ---

export interface RefPoint {
	t: number;
	ref: number;
	bid: number | null;
	ask: number | null;
}

export function refPoints(series: Record<string, Json[]>): RefPoint[] {
	const out: RefPoint[] = [];
	for (const p of series.ref ?? []) {
		if (!Array.isArray(p) || typeof p[0] !== 'number' || typeof p[1] !== 'number') continue;
		out.push({ t: p[0], ref: p[1], bid: numOrNull(p[2]), ask: numOrNull(p[3]) });
	}
	return out;
}

export interface JumpFlag {
	t: number;
	id: number;
	pct: number;
	tipped: number;
}

export function jumpFlags(series: Record<string, Json[]>): JumpFlag[] {
	const out: JumpFlag[] = [];
	for (const p of series.jumps ?? []) {
		if (!Array.isArray(p) || typeof p[0] !== 'number') continue;
		out.push({ t: p[0], id: num(p[1]), pct: num(p[2]), tipped: num(p[3]) });
	}
	return out;
}

export interface TipWindow {
	id: number;
	from: number;
	to: number;
	tipped: number;
}

/** Each tip's window, from its announcement to its jump; the one out now runs to its jump. */
export function tipWindows(events: DocEvent[], tip: TipOut | null, now: number): TipWindow[] {
	const out: TipWindow[] = [];
	for (const e of events) {
		if (e.kind !== 'tip_out') continue;
		const d = obj(e.data);
		out.push({ id: num(d.id), from: e.at_ms, to: e.at_ms + num(d.jump_in_ms), tipped: num(d.tipped) });
	}
	if (tip && !out.some((w) => w.id === tip.id)) out.push({ id: tip.id, from: now, to: now + tip.jump_in_ms, tipped: tip.tipped });
	return out;
}

export interface FlowBar {
	t: number;
	/** Lots people bought and sold in the bucket. */
	buy: number;
	sell: number;
	/** The same for backfill. */
	bfBuy: number;
	bfSell: number;
}

/** The `flow` series summed into buckets of `bucketMs`, oldest first. The game's series has so
 *  far carried only backfill: people's orders arrive between steps and their count is reset
 *  before the step is published. While its people columns are all zero, people's lots come from
 *  the fills this page has seen (`seen`), which a late joiner lacks for the time before it came. */
export function flowBars(series: Record<string, Json[]>, bucketMs: number, seen: Trade[] = []): FlowBar[] {
	const out: FlowBar[] = [];
	const size = Math.max(1, bucketMs);
	let cur: FlowBar | null = null;
	for (const p of series.flow ?? []) {
		if (!Array.isArray(p) || typeof p[0] !== 'number') continue;
		const t = Math.floor(p[0] / size) * size;
		if (!cur || cur.t !== t) {
			cur = { t, buy: 0, sell: 0, bfBuy: 0, bfSell: 0 };
			out.push(cur);
		}
		cur.buy += num(p[1]);
		cur.sell += num(p[2]);
		cur.bfBuy += num(p[3]);
		cur.bfSell += num(p[4]);
	}
	if (out.some((b) => b.buy > 0 || b.sell > 0)) return out;
	const at = new Map(out.map((b) => [b.t, b]));
	for (const t of seen) {
		if (t.taker !== 'crowd') continue;
		const b = at.get(Math.floor(t.at_ms / size) * size);
		if (!b) continue;
		if (t.side === 'buy') b.buy += t.size;
		else b.sell += t.size;
	}
	return out;
}

/** A bucket size that gives about `bars` bars over `spanMs`, in whole steps. */
export function bucketFor(spanMs: number, stepMs: number, bars = 90): number {
	const steps = Math.max(1, Math.ceil(spanMs / stepMs / bars));
	return steps * stepMs;
}

export interface ScoreLine {
	seat_id: string;
	points: [number, number][];
}

/** One line per maker from the `scores` series, whose columns are in seat order. */
export function scoreLines(series: Record<string, Json[]>, seatIds: string[]): ScoreLine[] {
	const lines: ScoreLine[] = seatIds.map((id) => ({ seat_id: id, points: [] }));
	for (const p of series.scores ?? []) {
		if (!Array.isArray(p) || typeof p[0] !== 'number') continue;
		for (let i = 0; i < lines.length; i++) {
			const v = p[i + 1];
			if (typeof v === 'number') lines[i].points.push([p[0], v]);
		}
	}
	return lines;
}

/** Keeps every trade seen, by id, oldest first; the tape carries only the last 40. A trade id
 *  lower than any kept means a new stage or a seek back: start again from the tape. */
export function mergeTape(seen: Trade[], tape: Trade[], max = 6000): Trade[] {
	if (!tape.length) return seen;
	const lastId = seen.length ? seen[seen.length - 1].id : -1;
	if (seen.length && tape[tape.length - 1].id < lastId) return [...tape];
	const fresh = tape.filter((t) => t.id > lastId);
	if (!fresh.length) return seen;
	const next = [...seen, ...fresh];
	return next.length > max ? next.slice(next.length - max) : next;
}

/** Thins a long series to about `n` points, keeping each bucket's extremes. */
export function thin<T>(points: T[], n: number, y: (p: T) => number): T[] {
	if (points.length <= n) return points;
	const step = points.length / n;
	const out: T[] = [];
	for (let i = 0; i < n; i++) {
		const a = Math.floor(i * step);
		const b = Math.min(points.length, Math.floor((i + 1) * step));
		let lo = points[a];
		let hi = points[a];
		for (let k = a; k < b; k++) {
			if (y(points[k]) < y(lo)) lo = points[k];
			if (y(points[k]) > y(hi)) hi = points[k];
		}
		if (lo === hi) out.push(lo);
		else if (points.indexOf(lo) < points.indexOf(hi)) out.push(lo, hi);
		else out.push(hi, lo);
	}
	out.push(points[points.length - 1]);
	return out;
}

// --- The crowd and the tape ---

export interface TapeLine {
	key: string;
	at_ms: number;
	seat_id: string;
	/** "ana", or "backfill". */
	who: string;
	person: boolean;
	side: Side;
	size: number;
	price: number;
	/** Fresh: under two seconds old. */
	fresh: boolean;
}

/** Newest first. */
export function tapeLines(tape: Trade[], now: number, limit = 40): TapeLine[] {
	const out: TapeLine[] = [];
	for (let i = tape.length - 1; i >= 0 && out.length < limit; i--) {
		const t = tape[i];
		out.push({
			key: String(t.id),
			at_ms: t.at_ms,
			seat_id: t.seat_id,
			who: t.taker === 'crowd' ? (t.name ?? 'someone') : 'backfill',
			person: t.taker === 'crowd',
			side: t.side,
			size: t.size,
			price: t.price,
			fresh: now - t.at_ms < FLASH_MS
		});
	}
	return out;
}

/** "Six of 44 know · jump in". */
export function tipWords(tip: TipOut): string {
	return `${countWord(tip.tipped)} of ${tip.pool} know`;
}

// --- Moments ---

export interface MomentCtx {
	seatName: (id: string | null) => string;
	/** A seat's model size, when known. */
	bytesOf: (seatId: string) => number | null;
	/** Every event of the stage the page holds, to find what goes with a jump. */
	all: DocEvent[];
}

const shareWords = (paid: { seat_id: string; amount: number }[], seatName: (id: string) => string): string =>
	paid
		.filter((p) => p.amount > 0)
		.slice(0, 3)
		.map((p) => `${shortName(seatName(p.seat_id), 14)} ${credits(p.amount)}`)
		.join(' · ');

function namesWords(names: string[], bots: number): string {
	const shown = names.slice(0, 3);
	const more = names.length - shown.length;
	const parts = [...shown];
	if (more > 0) parts.push(`${more} more`);
	if (bots > 0) parts.push(`${bots} backfill`);
	return parts.length ? parts.join(', ') : 'nobody';
}

/** Makers that pulled the side the jump hit while its tip was out, and lost under a fifth of the
 *  worst loss at that jump. */
export function pulledInTime(jump: DocEvent, all: DocEvent[]): { seat_id: string; side: string; secs: number; loss: number }[] {
	const d = obj(jump.data);
	const id = num(d.id);
	const up = num(d.pct) > 0;
	const tip = all.find((e) => e.kind === 'tip_out' && num(obj(e.data).id) === id);
	if (!tip) return [];
	const losses = new Map<string, number>();
	for (const e of all) {
		if (e.kind !== 'picked_off') continue;
		const p = obj(e.data);
		if (num(p.jump) === id) losses.set(str(p.seat_id), num(p.loss));
	}
	const worst = Math.max(0, ...losses.values());
	const out: { seat_id: string; side: string; secs: number; loss: number }[] = [];
	const seen = new Set<string>();
	for (const e of all) {
		if (e.kind !== 'pulled' || e.at_ms < tip.at_ms || e.at_ms > jump.at_ms) continue;
		const p = obj(e.data);
		const seat = str(p.seat_id, e.seat_id ?? '');
		const sideHit = up ? 'ask' : 'bid';
		if (!seat || p.side !== sideHit || seen.has(seat)) continue;
		const loss = losses.get(seat) ?? 0;
		if (worst > 0 && loss >= worst / 5) continue;
		seen.add(seat);
		out.push({ seat_id: seat, side: sideHit, secs: Math.max(0, Math.round((jump.at_ms - e.at_ms) / 1000)), loss });
	}
	return out;
}

/** The banners one event makes (a jump can bring a pull in time with it). */
export function poMoments(e: DocEvent, ctx: MomentCtx): Moment[] {
	const d = obj(e.data);
	const id = `po-${e.id}`;
	const seat = e.seat_id ?? (str(d.seat_id) || null);
	const who = ctx.seatName(seat);
	switch (e.kind) {
		case 'stage_started':
			return [{ id, kind: 'stage', title: 'Pick-Off', subtitle: e.text.replace(/\.$/, ''), seatId: null, ms: 2800 }];
		case 'tip_out': {
			const secs = Math.ceil(num(d.jump_in_ms) / 1000);
			return [{ id, kind: 'alert', title: 'Tip out', subtitle: `${countWord(num(d.tipped))} of ${num(d.pool)} traders know where PICK goes next · jump in ${secs} s`, seatId: null, ms: 2800 }];
		}
		case 'jump': {
			const pct = num(d.pct);
			const bots = backfillTipped(ctx.all, num(d.id));
			const out: Moment[] = [
				{
					id,
					kind: pct > 0 ? 'good' : 'hit',
					title: `PICK ${signedPct(pct)}`,
					subtitle: `${px(num(d.from))} → ${px(num(d.to))} · tipped: ${namesWords(strs(d.tipped_names), bots)} · they took ${credits(num(d.tipped_take))}`,
					seatId: null,
					ms: 3000
				}
			];
			// The worst pick-off of this jump, if it was a real hit, then a maker that pulled in time.
			const worst = ctx.all.filter((x) => x.kind === 'picked_off' && num(obj(x.data).jump) === num(d.id)).sort((a, b) => num(obj(b.data).loss) - num(obj(a.data).loss))[0];
			const w = worst ? obj(worst.data) : null;
			if (worst && w && num(w.lots) >= 10) {
				const ws = str(w.seat_id, worst.seat_id ?? '');
				out.push({
					id: `po-${worst.id}`,
					kind: 'hit',
					title: 'Picked off',
					subtitle: `${ctx.seatName(ws)} ${pct > 0 ? 'sold' : 'bought'} ${num(w.lots)} lots into the jump · ${signedCredits(-num(w.loss))}`,
					seatId: ws || null,
					ms: 3000
				});
			}
			for (const p of pulledInTime(e, ctx.all).slice(0, 1)) {
				out.push({
					id: `${id}-pull-${p.seat_id}`,
					kind: 'good',
					title: 'Pulled in time',
					subtitle: `${ctx.seatName(p.seat_id)} pulled its ${p.side} ${p.secs} s before the jump · ${p.loss > 0 ? `lost only ${credits(p.loss)}` : 'lost nothing'}`,
					seatId: p.seat_id,
					ms: 2600
				});
			}
			return out;
		}
		// The jump's banner carries its worst pick-off, so the two always come in order.
		case 'picked_off':
			return [];
		case 'swarm':
			return [
				{
					id,
					kind: 'level',
					title: 'Swarm',
					subtitle: `${num(d.takers)} traders pile onto ${who} · ${num(d.lots)} lots, ${Math.round(num(d.share) * 100)} % of the flow`,
					seatId: seat,
					ms: 2400
				}
			];
		case 'bonus_paid': {
			const paid = arr(d.paid)
				.map((x) => {
					const p = obj(x);
					return { seat_id: str(p.seat_id), amount: num(p.amount) };
				})
				.filter((p) => p.seat_id);
			const words = shareWords(paid, ctx.seatName);
			if (!words) return [];
			return [{ id, kind: 'news', title: `Flow bonus ${credits(num(d.pool))}`, subtitle: words, seatId: null, ms: 2200 }];
		}
		case 'model_fault':
			return [{ id, kind: 'info', title: 'Model fault', subtitle: e.text, seatId: seat, ms: 2600 }];
		case 'eliminated':
			return [{ id, kind: 'eliminated', title: 'Disqualified', subtitle: e.text, seatId: seat, ms: 2800 }];
		case 'ruling':
			return [{ id, kind: 'ruling', title: 'Ruling', subtitle: e.text, seatId: seat, ms: 2600 }];
		case 'stage_ended': {
			const w = str(d.winner);
			if (!w) return [];
			const bytes = ctx.bytesOf(w);
			const people = typeof d.people_winner === 'string' ? ` · ${d.people_winner} tops the crowd` : '';
			return [
				{
					id,
					kind: 'winner',
					title: 'Winner',
					subtitle: `${ctx.seatName(w)}${bytes ? ` on ${kib(bytes)}` : ''} · ${signedCredits(num(d.score))}${people}`,
					seatId: w,
					ms: 5600
				}
			];
		}
		default:
			return [];
	}
}

/** Backfill accounts tipped for jump `id`: the tip's count less the people named at the jump. */
function backfillTipped(all: DocEvent[], id: number): number {
	const tip = all.find((x) => x.kind === 'tip_out' && num(obj(x.data).id) === id);
	const jump = all.find((x) => x.kind === 'jump' && num(obj(x.data).id) === id);
	if (!tip || !jump) return 0;
	return Math.max(0, num(obj(tip.data).tipped) - strs(obj(jump.data).tipped_names).length);
}

/** Moments among `events` newer than `afterId`; a burst (a reconnect, a seek) keeps the last
 *  `max`, so the screen does not replay history. */
export function freshPoMoments(events: DocEvent[], afterId: number, ctx: MomentCtx, max = 4): Moment[] {
	const out: Moment[] = [];
	for (const e of events) if (e.id > afterId) out.push(...poMoments(e, ctx));
	return out.length > max ? out.slice(out.length - max) : out;
}

// --- The phone ---

export interface ButtonState {
	/** Lots this tap sends. */
	qty: number;
	price: number | null;
	ok: boolean;
	/** Why not, in a word or two: "cooldown", "at the cap", "no quote", "closed". */
	why: string | null;
}

export interface TradeButtons {
	buy: ButtonState;
	sell: ButtonState;
	flatten: { ok: boolean; why: string | null; qty: number };
	/** True while the cooldown runs. */
	cooling: boolean;
}

export function tradeButtons(me: PoSpectatorMine, pub: PoPublic, qty: number, coolingMs: number, enabled: boolean): TradeButtons {
	const closed = !enabled || pub.clock.phase !== 'trading' || me.kicked;
	// The last few milliseconds are not worth a greyed button that reads "wait 0.0 s".
	const cooling = coolingMs >= 50;
	const closedWhy = me.kicked ? 'removed' : pub.clock.phase === 'warmup' ? 'opens soon' : pub.clock.phase === 'over' ? 'closed' : 'closed';
	const one = (room: number, price: number | null): ButtonState => {
		const n = Math.max(0, Math.min(qty, room));
		let why: string | null = null;
		if (closed) why = closedWhy;
		else if (room <= 0) why = 'at the cap';
		else if (price == null) why = 'no quote';
		else if (cooling) why = 'cooldown';
		return { qty: n || qty, price, ok: why == null, why };
	};
	const toFlat = Math.abs(me.position);
	let flatWhy: string | null = null;
	if (closed) flatWhy = closedWhy;
	else if (toFlat === 0) flatWhy = 'flat';
	else if (cooling) flatWhy = 'cooldown';
	return {
		buy: one(me.max_buy, me.buy_at),
		sell: one(me.max_sell, me.sell_at),
		flatten: { ok: flatWhy == null, why: flatWhy, qty: toFlat },
		cooling
	};
}

/** The quantity chips: every size up to the largest order when that is a few, else a spread. */
export function qtyChips(maxOrder: number): number[] {
	if (maxOrder <= 5) return Array.from({ length: maxOrder }, (_, i) => i + 1);
	const out = new Set([1, 2, 5, Math.round(maxOrder / 2), maxOrder].filter((n) => n >= 1 && n <= maxOrder));
	return [...out].sort((a, b) => a - b);
}

/** "position +5 @ 24.99", or "flat". */
export function positionWords(me: PoSpectatorMine): string {
	if (me.position === 0) return 'flat';
	return `position ${signedLots(me.position)}${me.avg_price != null ? ` @ ${px(me.avg_price)}` : ''}`;
}

/** What an answer says on the phone: "filled 5 @ 25.02", "3 of 5 @ 25.01". */
export function fillWords(filled: number, asked: number, avg: number | null): string {
	if (filled <= 0) return `nothing filled: the quote moved`;
	const at = avg != null ? ` @ ${px(avg)}` : '';
	return filled >= asked ? `filled ${filled}${at}` : `${filled} of ${asked}${at}`;
}

/** A refusal ("conflict: cooldown: retry_in_ms 420: …") in plain words, with the rules read
 *  from the settings. */
export function refusalWords(message: string, settings: PoSettings): string {
	const m = /\b(bad_side|kicked|closed|cooldown|bad_qty|position_limit|funds|no_quote|flat|forbidden|not_allowed|unknown_action)\b:?\s*(.*)$/s.exec(message);
	if (!m) return message;
	const detail = m[2] ?? '';
	switch (m[1]) {
		case 'cooldown': {
			const ms = /retry_in_ms (\d+)/.exec(detail);
			return `Too fast: one order every ${(settings.crowd_cooldown_ms / 1000).toFixed(settings.crowd_cooldown_ms % 1000 ? 1 : 0)} s.${ms ? ` Try again in ${(Number(ms[1]) / 1000).toFixed(1)} s.` : ''}`;
		}
		case 'position_limit': {
			const q = /max_qty (\d+)/.exec(detail);
			return `You can hold at most ${settings.crowd_max_position} lots either way${q ? `: ${q[1]} more this way` : ''}.`;
		}
		case 'bad_qty':
			return `An order is 1 to ${settings.crowd_max_order} lots.`;
		case 'funds':
			return 'Your money is nearly gone: you can only close your position.';
		case 'no_quote':
			return 'Nobody is quoting that side right now. Try again in a moment.';
		case 'closed':
			return 'The market is not open to the crowd right now.';
		case 'kicked':
			return 'The organizer has removed you from trading.';
		case 'flat':
			return 'You hold nothing to flatten.';
		case 'bad_side':
			return 'Choose buy or sell.';
		default:
			return 'Only the crowd trades here.';
	}
}

/** "UP 3–5 %" for a tip. */
export function tipBand(tip: SpectatorTip): string {
	const [a, b] = tip.size_band;
	return `${tip.direction === 'up' ? 'UP' : 'DOWN'} ${a}–${b} %`;
}

// --- The organizer ---

export interface ScheduleRow {
	id: number;
	at_ms: number;
	pct: number;
	/** When its tip goes out. */
	tip_at_ms: number;
	state: 'done' | 'tipped' | 'next' | 'later';
}

export function scheduleRows(admin: PoAdmin, step: number, settings: PoSettings): ScheduleRow[] {
	const lead = settings.tip_lead_s * 1000;
	let nextSet = false;
	return admin.schedule.jumps.map((j) => {
		const at = j.step * settings.step_ms;
		let state: ScheduleRow['state'] = 'later';
		if (j.step <= step) state = 'done';
		else if (admin.tip?.id === j.id) state = 'tipped';
		else if (!nextSet) state = 'next';
		if (state === 'tipped' || state === 'next') nextSet = true;
		return { id: j.id, at_ms: at, pct: j.pct, tip_at_ms: at - lead, state };
	});
}

// --- The entry ---

export interface SlotView {
	state: 'empty' | 'pending' | 'passed' | 'failed' | 'house';
	file: { filename: string; bytes: number; digest: string } | null;
	cap: number;
	/** The check's name for a failure ("not_a_model") and the rest of its line. */
	code: string | null;
	message: string;
}

const FAILS: Record<string, string> = {
	over_cap: 'Over the cap',
	not_a_model: 'Not a maker model',
	slow: 'Too slow',
	invalid: 'Bad output',
	missing: 'No file',
	no_runner: 'Cannot run models here',
	unknown_house: 'Unknown built-in'
};
export const failWord = (code: string | null): string => (code ? (FAILS[code] ?? 'Failed') : 'Failed');

export function slotView(spec: EntrySpec | null, entry: ModuleEntry | null, settings: PoSettings): SlotView {
	const slot = spec?.files[0];
	const cap = slot?.max_bytes ?? settings.model_cap_bytes;
	if (entry?.house_id) return { state: 'house', file: null, cap, code: null, message: '' };
	const file = entry?.files.find((f) => f.slot === (slot?.slot ?? 'maker')) ?? null;
	const detail = entry?.check.detail ?? '';
	const m = /^([a-z_]+):\s*(.*)$/s.exec(detail);
	if (!entry || (!file && entry.check.status !== 'failed')) return { state: 'empty', file: null, cap, code: null, message: '' };
	if (entry.check.status === 'pending') return { state: 'pending', file, cap, code: null, message: '' };
	if (entry.check.status === 'failed') return { state: 'failed', file, cap, code: m?.[1] ?? null, message: m ? m[2] : detail };
	return { state: 'passed', file, cap, code: null, message: detail.replace(/^\d+ bytes · /, '') };
}

// --- Results ---

export function finalResult(results: ModuleStageResult[] | null | undefined): ModuleStageResult | null {
	return results?.filter((r) => !r.voided).at(-1) ?? null;
}

export function readDetail(detail: Json): ResultDetail {
	const d = obj(detail);
	const p = obj(d.picked_off);
	return {
		profit: num(d.profit),
		bonus: num(d.bonus),
		counted: num(d.counted),
		share: num(d.share),
		volume: num(d.volume),
		picked_off: { lots: num(p.lots), loss: num(p.loss) },
		jumps: arr(d.jumps).map((x) => {
			const j = obj(x);
			return { id: num(j.id), position_before: num(j.position_before), loss: num(j.loss) };
		}),
		inventory_end: num(d.inventory_end),
		uptime: num(d.uptime),
		faults: faults(d.faults),
		dark: d.dark === true,
		model_bytes: num(d.model_bytes),
		digest: str(d.digest),
		house_id: typeof d.house_id === 'string' ? d.house_id : null
	};
}

export function readSummary(summary: Json): ResultSummary {
	const s = obj(summary);
	const t = obj(s.tips);
	const c = obj(s.crowd);
	const b = obj(s.backfill);
	return {
		jumps: arr(s.jumps).map((x) => {
			const j = obj(x);
			return { id: num(j.id), step: num(j.step), pct: num(j.pct), from: num(j.from), to: num(j.to), tipped: num(j.tipped), tipped_take: num(j.tipped_take) };
		}),
		tips: { count: num(t.count), tipped_people: num(t.tipped_people), tipped_backfill: num(t.tipped_backfill), tipped_take: num(t.tipped_take) },
		herds: arr(s.herds).length,
		crowd: {
			joined: num(c.joined),
			traded: num(c.traded),
			orders: num(c.orders),
			volume: num(c.volume),
			extracted_total: num(c.extracted_total),
			people: arr(c.people)
				.map(readPerson)
				.filter((p) => p != null)
		},
		backfill: { peak_on: num(b.peak_on), volume: num(b.volume), extracted: num(b.extracted) },
		zero_sum_ok: s.zero_sum_ok !== false,
		tiebreak: typeof s.tiebreak === 'string' ? s.tiebreak : null
	};
}
