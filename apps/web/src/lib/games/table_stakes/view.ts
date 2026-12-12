// Table Stakes' document read into typed shapes with safe defaults, and the pure functions that
// turn it into what the components draw: where each seat sits, the price ladder against the true
// sum, the blind clock, the settlement's running sum, the bust pool, the tape, banner moments and
// the crowd's controls. No Svelte here, so all of it is unit-tested.

import type { DocEvent, Json, ModuleStageResult, Settings } from '../../api/types.ts';
import type { ChatMessage } from '../../show/ChatFeed.svelte';
import type { Moment } from '../../show/moments.ts';
import type {
	Bet,
	BoardRow,
	BookLevel,
	Crowd,
	LastCall,
	Order,
	Phase,
	ResultDetail,
	ResultSummary,
	SeatMine,
	SeatStatus,
	SeatView,
	Settlement,
	SpectatorMine,
	Trade,
	TsAdmin,
	TsPublic,
	TsSettings,
	Usage
} from './types.ts';

// --- Reading ---

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (v != null && typeof v === 'object' && !Array.isArray(v) ? (v as Obj) : {});
const arr = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
const num = (v: unknown, d = 0): number => (typeof v === 'number' && Number.isFinite(v) ? v : d);
const numOrNull = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null);
const str = (v: unknown, d = ''): string => (typeof v === 'string' ? v : d);
const strOrNull = (v: unknown): string | null => (typeof v === 'string' ? v : null);
const status = (v: unknown): SeatStatus => (v === 'out' || v === 'winner' ? v : 'in');
const PHASES: readonly Phase[] = ['deal', 'quotes', 'trading', 'settle', 'break', 'over'];
const phase = (v: unknown): Phase => (PHASES.includes(v as Phase) ? (v as Phase) : 'break');
const numbers = (v: unknown): Record<string, number> => {
	const out: Record<string, number> = {};
	for (const [k, x] of Object.entries(obj(v))) if (typeof x === 'number' && Number.isFinite(x)) out[k] = x;
	return out;
};

function readSeat(v: unknown): SeatView | null {
	const s = obj(v);
	if (typeof s.seat_id !== 'string') return null;
	const f = obj(s.forced);
	const say = obj(s.say);
	const st = obj(s.stats);
	return {
		seat_id: s.seat_id,
		name: str(s.name, s.seat_id),
		status: status(s.status),
		stack: num(s.stack),
		entry: str(s.entry),
		number: numOrNull(s.number),
		position: num(s.position),
		avg_price: numOrNull(s.avg_price),
		open_pnl: numOrNull(s.open_pnl),
		blind: s.blind === 'A' || s.blind === 'B' ? s.blind : null,
		forced: s.forced == null ? null : { bid: num(f.bid), ask: num(f.ask), size: num(f.size), default: f.default === true },
		thinking: s.thinking === true,
		reasoning: strOrNull(s.reasoning),
		say:
			typeof say.text === 'string'
				? { text: say.text, claimed: numOrNull(say.claimed), bluff: typeof say.bluff === 'boolean' ? say.bluff : null, at_ms: num(say.at_ms) }
				: null,
		busted_hand: numOrNull(s.busted_hand),
		stats: { defaults: num(st.defaults), bluffs: num(st.bluffs), fills: num(st.fills) }
	};
}

function readLevel(v: unknown): BookLevel | null {
	const l = obj(v);
	if (typeof l.price !== 'number') return null;
	return {
		price: l.price,
		size: num(l.size),
		by: arr(l.by)
			.map((b) => {
				const o = obj(b);
				return typeof o.seat_id === 'string' ? { seat_id: o.seat_id, size: num(o.size), forced: o.forced === true } : null;
			})
			.filter((b) => b != null)
	};
}

function readTrade(v: unknown): Trade | null {
	const t = obj(v);
	if (typeof t.price !== 'number' || typeof t.buyer !== 'string' || typeof t.seller !== 'string') return null;
	return { id: num(t.id), at_ms: num(t.at_ms), price: t.price, size: num(t.size), buyer: t.buyer, seller: t.seller, aggressor: t.aggressor === 'sell' ? 'sell' : 'buy' };
}

function readSettlement(v: unknown): Settlement | null {
	const s = obj(v);
	if (typeof s.hand !== 'number' || typeof s.sum !== 'number') return null;
	return {
		hand: s.hand,
		sum: s.sum,
		numbers: numbers(s.numbers),
		deltas: numbers(s.deltas),
		fees: numbers(s.fees),
		busts: arr(s.busts).filter((x): x is string => typeof x === 'string')
	};
}

export function readPublic(pub: Json): TsPublic {
	const p = obj(pub);
	const c = obj(p.clock);
	const l = obj(p.level);
	const b = obj(p.book);
	const cr = obj(p.crowd);
	const range = arr(p.range);
	return {
		clock: { phase: phase(c.phase), label: str(c.label), ends_in_ms: numOrNull(c.ends_in_ms), stage_ends_in_ms: numOrNull(c.stage_ends_in_ms) },
		board: arr(p.board)
			.map((v, i): BoardRow | null => {
				const r = obj(v);
				if (typeof r.seat_id !== 'string') return null;
				return { seat_id: r.seat_id, rank: num(r.rank, i + 1), value: num(r.value), label: str(r.label), delta: numOrNull(r.delta), status: status(r.status) };
			})
			.filter((r) => r != null),
		hand: num(p.hand),
		round: numOrNull(p.round),
		rounds: num(p.rounds, 1),
		range: [num(range[0], 4), num(range[1], 52)],
		level: { level: num(l.level, 1), blind: num(l.blind, 2), next_blind: num(l.next_blind, 4), next_in_ms: numOrNull(l.next_in_ms), due: l.due === true },
		sum: numOrNull(p.sum),
		seats: arr(p.seats)
			.map(readSeat)
			.filter((s) => s != null),
		book: {
			bids: arr(b.bids)
				.map(readLevel)
				.filter((x) => x != null),
			asks: arr(b.asks)
				.map(readLevel)
				.filter((x) => x != null),
			last: numOrNull(b.last),
			volume: num(b.volume)
		},
		tape: arr(p.tape)
			.map(readTrade)
			.filter((t) => t != null),
		settlement: readSettlement(p.settlement),
		crowd: {
			pool: num(cr.pool),
			carried: num(cr.carried),
			betting_open: cr.betting_open === true,
			stakes: numbers(cr.stakes),
			bettors: num(cr.bettors),
			advance_price: num(cr.advance_price, 1),
			advance_max_s: num(cr.advance_max_s, 20),
			advance_left_s: typeof cr.advance_left_s === 'number' ? cr.advance_left_s : null
		}
	};
}

function readLastCall(v: unknown): LastCall | null {
	const c = obj(v);
	if (typeof c.status !== 'string') return null;
	const st = c.status === 'invalid' || c.status === 'late' || c.status === 'failed' ? c.status : 'ok';
	return { purpose: c.purpose === 'quote' ? 'quote' : 'round', status: st, latency_ms: num(c.latency_ms), error: strOrNull(c.error) };
}

/** A seat's own part, a spectator's own part, or null for anyone else. */
export function readMine(mine: Json | null): SeatMine | SpectatorMine | null {
	const m = obj(mine);
	if (typeof m.spectator_id === 'string') {
		return {
			kind: 'spectator',
			spectator_id: m.spectator_id,
			name: str(m.name, m.spectator_id),
			balance: num(m.balance),
			won: num(m.won),
			paid_for_clock: num(m.paid_for_clock),
			bets: arr(m.bets)
				.map((v): Bet | null => {
					const b = obj(v);
					return typeof b.seat_id === 'string' ? { bet_id: num(b.bet_id), seat_id: b.seat_id, stake: num(b.stake), hand: num(b.hand) } : null;
				})
				.filter((b) => b != null),
			advance_ready_in_ms: num(m.advance_ready_in_ms)
		};
	}
	if (typeof m.seat_id === 'string') {
		const l = obj(m.limit);
		const range = arr(l.sum_range);
		const u = obj(m.usage);
		return {
			kind: 'seat',
			seat_id: m.seat_id,
			orders: arr(m.orders)
				.map((v): Order | null => {
					const o = obj(v);
					return typeof o.price === 'number' ? { id: num(o.id), side: o.side === 'sell' ? 'sell' : 'buy', price: o.price, size: num(o.size), forced: o.forced === true } : null;
				})
				.filter((o) => o != null),
			limit: { sum_range: [num(range[0]), num(range[1])], worst_loss: num(l.worst_loss), room: num(l.room) },
			last_call: readLastCall(m.last_call),
			usage: { calls: num(u.calls), tokens: num(u.tokens), cost_usd: numOrNull(u.cost_usd) }
		};
	}
	return null;
}

export function readAdmin(admin: Json | null): TsAdmin | null {
	const a = obj(admin);
	if (a.ledger == null && a.deal == null) return null;
	const l = obj(a.ledger);
	const c = obj(a.crowd_ledger);
	const usage: Record<string, Usage> = {};
	for (const [k, v] of Object.entries(obj(a.usage))) {
		const u = obj(v);
		usage[k] = { calls: num(u.calls), tokens: num(u.tokens), cost_usd: numOrNull(u.cost_usd), late: num(u.late), invalid: num(u.invalid), failed: num(u.failed) };
	}
	return {
		deal: numbers(a.deal),
		commitment: strOrNull(a.commitment),
		answers: obj(a.answers),
		ledger: { stacks: num(l.stacks), house: num(l.house), total: num(l.total), ok: l.ok === true },
		crowd_ledger: { balances: num(c.balances), pool: num(c.pool), house: num(c.house), total: num(c.total), ok: c.ok === true },
		usage
	};
}

/** The settings the screens need. Defaults are the game's own (the `show` preset). */
export function readSettings(settings: Settings | null | undefined): TsSettings {
	const s = obj(settings);
	return {
		start_stack: num(s.start_stack, 1000),
		bell_ms: num(s.bell_s, 3600) * 1000,
		trading_ms: num(s.trading_s, 90) * 1000,
		round_ms: num(s.round_s, 9) * 1000,
		settle_ms: num(s.settle_s, 8) * 1000,
		deal_ms: num(s.deal_s, 2) * 1000,
		break_ms: num(s.break_s, 2) * 1000,
		blind_start: num(s.blind_start, 2),
		level_ms: num(s.blind_level_s, 600) * 1000,
		max_level: num(s.blind_max_level, 10),
		max_width: num(s.max_width, 6),
		late_fee: num(s.late_fee, 3),
		crowd_start: num(s.crowd_start, 1000),
		advance_price: num(s.advance_price, 5),
		advance_max_s: num(s.advance_max_s, 120),
		advance_cooldown_ms: num(s.advance_cooldown_s, 30) * 1000
	};
}

// --- Words and numbers ---

/** Chips as shown on screen: whole, with thousands separators and a real minus sign. */
export function chips(n: number): string {
	const r = Math.round(n);
	const text = Math.abs(r).toLocaleString('en-US');
	return r < 0 ? `−${text}` : text;
}

/** "+27", "−16", "0". */
export function signedChips(n: number): string {
	const r = Math.round(n);
	return r > 0 ? `+${chips(r)}` : chips(r);
}

/** "1st", "2nd", "11th". */
export function ordinal(n: number): string {
	const s = ['th', 'st', 'nd', 'rd'];
	const v = n % 100;
	return `${n}${s[(v - 20) % 10] ?? s[v] ?? s[0]}`;
}

/** A seat's position in words: "long 3 @ 54.2", "short 2 @ 60", "flat". */
export function positionText(position: number, avg: number | null, digits = 1): string {
	if (position === 0) return 'flat';
	const side = position > 0 ? 'long' : 'short';
	const at = avg == null ? '' : ` @ ${Number.isInteger(avg) ? avg : avg.toFixed(digits)}`;
	return `${side} ${Math.abs(position)}${at}`;
}

// --- Seats around the table ---

/** Where a seat sits: three down each side and two along the bottom; the book takes the top
 *  of the table, where a dealer would sit. `bc` is one seat in the middle of the bottom. */
export type Slot = 'l1' | 'l2' | 'l3' | 'r1' | 'r2' | 'r3' | 'b1' | 'b2' | 'bc';

/** Seat order runs clockwise from the top left, so the blind pair moves round the table the
 *  way it does in the rules. Fewer seats leave gaps where the table still looks balanced. */
export function seatSlots(n: number): Slot[] {
	switch (Math.max(0, Math.min(8, n))) {
		case 0:
			return [];
		case 1:
			return ['bc'];
		case 2:
			return ['r2', 'l2'];
		case 3:
			return ['r2', 'bc', 'l2'];
		case 4:
			return ['l1', 'r1', 'r3', 'l3'];
		case 5:
			return ['l1', 'r1', 'r3', 'bc', 'l3'];
		case 6:
			return ['l1', 'r1', 'r3', 'b2', 'b1', 'l3'];
		case 7:
			return ['l1', 'r1', 'r2', 'r3', 'bc', 'l3', 'l2'];
		default:
			return ['l1', 'r1', 'r2', 'r3', 'b2', 'b1', 'l3', 'l2'];
	}
}

/** The bust floor: a seat whose stack ends a hand below it is out. */
export const floorFor = (blind: number, maxWidth: number) => blind * maxWidth;

export type Danger = 'ok' | 'low' | 'critical' | 'out';

/** How close a seat is to the floor of the next hand: `critical` below it (out at the next
 *  settlement unless it wins chips), `low` within half as much again. */
export function danger(seat: Pick<SeatView, 'status' | 'stack'>, nextFloor: number): Danger {
	if (seat.status === 'out') return 'out';
	if (seat.status === 'winner') return 'ok';
	if (seat.stack < nextFloor) return 'critical';
	if (seat.stack < nextFloor * 1.5) return 'low';
	return 'ok';
}

export interface SeatPlace {
	seat: SeatView;
	slot: Slot;
	/** Place by stack, 1 = chip leader. */
	rank: number;
	danger: Danger;
	/** The seat's share of all chips at the table, 0 to 1. */
	share: number;
	/** Its index in seat order, for staggered motion. */
	index: number;
	/** What it said, tagged: BLUFF for a false claim, TRUE for an honest one. */
	tag: 'bluff' | 'true' | null;
}

export function seatPlaces(pub: TsPublic, settings: Pick<TsSettings, 'max_width'>): SeatPlace[] {
	const slots = seatSlots(pub.seats.length);
	const rank = new Map(pub.board.map((r) => [r.seat_id, r.rank]));
	const total = pub.seats.reduce((a, s) => a + Math.max(0, s.stack), 0) || 1;
	const next = nextFloor(pub, settings.max_width);
	return pub.seats.map((seat, index) => ({
		seat,
		slot: slots[index] ?? 'bc',
		rank: rank.get(seat.seat_id) ?? index + 1,
		danger: danger(seat, next),
		share: Math.max(0, seat.stack) / total,
		index,
		tag: seat.say?.bluff === true ? 'bluff' : seat.say?.bluff === false ? 'true' : null
	}));
}

/** The floor the next settlement checks against: the next blind's when the level is due. */
export function nextFloor(pub: Pick<TsPublic, 'level'>, maxWidth: number): number {
	return floorFor(pub.level.due ? pub.level.next_blind : pub.level.blind, maxWidth);
}

// --- The price ladder ---

export interface LadderRow {
	price: number;
	bids: BookLevel['by'];
	asks: BookLevel['by'];
	bidSize: number;
	askSize: number;
	/** A bid above the true sum or an ask below it: whoever rests there loses if it fills. */
	wrong: boolean;
	last: boolean;
}

export interface Ladder {
	rows: LadderRow[];
	/** The true sum's line goes before this row index (rows run from the highest price down);
	 *  `rows.length` puts it at the bottom. Null when the sum is not known. */
	sumAt: number | null;
	/** True when the sum falls exactly on a row's price. */
	sumOnRow: boolean;
	maxSize: number;
	bestBid: number | null;
	bestAsk: number | null;
}

/** One entry per seat at a price: a seat may rest more than one order there. */
function bySeat(by: BookLevel['by']): BookLevel['by'] {
	const out = new Map<string, BookLevel['by'][number]>();
	for (const b of by) {
		const had = out.get(b.seat_id);
		out.set(b.seat_id, had ? { seat_id: b.seat_id, size: had.size + b.size, forced: had.forced || b.forced } : { ...b });
	}
	return [...out.values()];
}

/** The book as rows from the highest price down, one per price with resting size, plus the
 *  prices next to the sum so the line has a place; at most `maxRows`, nearest the sum kept. */
export function ladder(book: TsPublic['book'], sum: number | null, maxRows = 12): Ladder {
	const rows = new Map<number, LadderRow>();
	const row = (price: number) => {
		let r = rows.get(price);
		if (!r) {
			r = { price, bids: [], asks: [], bidSize: 0, askSize: 0, wrong: false, last: false };
			rows.set(price, r);
		}
		return r;
	};
	for (const l of book.bids) {
		const r = row(l.price);
		r.bids = bySeat(l.by);
		r.bidSize = l.size;
	}
	for (const l of book.asks) {
		const r = row(l.price);
		r.asks = bySeat(l.by);
		r.askSize = l.size;
	}
	if (book.last != null) row(book.last).last = true;
	let list = [...rows.values()].sort((a, b) => b.price - a.price);
	const centre = sum ?? book.last ?? (list.length ? list[Math.floor(list.length / 2)].price : 0);
	if (list.length > maxRows) {
		list = [...list]
			.sort((a, b) => Math.abs(a.price - centre) - Math.abs(b.price - centre) || b.price - a.price)
			.slice(0, maxRows)
			.sort((a, b) => b.price - a.price);
	}
	for (const r of list) r.wrong = sum != null && ((r.bidSize > 0 && r.price > sum) || (r.askSize > 0 && r.price < sum));
	let sumAt: number | null = null;
	let sumOnRow = false;
	if (sum != null) {
		sumAt = list.findIndex((r) => r.price <= sum);
		if (sumAt === -1) sumAt = list.length;
		sumOnRow = list[sumAt]?.price === sum;
	}
	const maxSize = Math.max(1, ...list.map((r) => Math.max(r.bidSize, r.askSize)));
	return {
		rows: list,
		sumAt,
		sumOnRow,
		maxSize,
		bestBid: book.bids[0]?.price ?? null,
		bestAsk: book.asks[0]?.price ?? null
	};
}

// --- The tape ---

export interface TapeRow extends Trade {
	/** What the buyer makes at the true sum (the seller makes the opposite). */
	buyerPnl: number | null;
}

export function tapeRows(tape: Trade[], sum: number | null, limit = 10): TapeRow[] {
	return tape
		.slice(-limit)
		.reverse()
		.map((t) => ({ ...t, buyerPnl: sum == null ? null : (sum - t.price) * t.size }));
}

// --- The clock ---

export type Step = 'deal' | 'quotes' | 'trading' | 'settle';
export const STEPS: { id: Step; label: string }[] = [
	{ id: 'deal', label: 'Deal' },
	{ id: 'quotes', label: 'Quotes' },
	{ id: 'trading', label: 'Trade' },
	{ id: 'settle', label: 'Settle' }
];

/** The events to raise moments from while a hand's cards are still turning: everything before
 *  that hand's settlement, so its banners (a bust, a swing) wait until the turn is over. */
export function heldEvents(events: DocEvent[], holdHand: number | null): DocEvent[] {
	if (holdHand == null) return events;
	const at = events.findIndex((e) => e.kind === 'settled' && (e.data as { hand?: unknown } | null)?.hand === holdHand);
	return at === -1 ? events : events.slice(0, at);
}

/** Each step of a hand as done, now or next. Between hands every step is next. */
export function steps(p: Phase): { id: Step; label: string; state: 'done' | 'now' | 'next' }[] {
	const at = STEPS.findIndex((s) => s.id === p);
	return STEPS.map((s, i) => ({ ...s, state: p === 'over' ? 'done' : at === -1 ? 'next' : i < at ? 'done' : i === at ? 'now' : 'next' }));
}

/** How long the phase in progress lasts in all, for its countdown ring. */
export function phaseSpan(p: Phase, settings: TsSettings): number | null {
	switch (p) {
		case 'deal':
			return settings.deal_ms;
		case 'quotes':
			return null;
		case 'trading':
			return settings.round_ms;
		case 'settle':
			return settings.settle_ms;
		case 'break':
			return settings.break_ms || null;
		default:
			return null;
	}
}

export interface BlindClock {
	level: number;
	blind: number;
	nextBlind: number;
	/** Null at the top level, when the stage is over, or when the next level is already due. */
	nextInMs: number | null;
	/** How far through this level, 0 to 1. */
	progress: number;
	/** The next level starts with the next hand. */
	due: boolean;
	top: boolean;
	floor: number;
	nextFloor: number;
	/** The latest crowd pull within the last few seconds, for a flash on the clock. */
	pull: { name: string; seconds: number; paid: number; at_ms: number } | null;
}

export function blindClock(pub: TsPublic, settings: TsSettings, events: DocEvent[], now: number): BlindClock {
	const l = pub.level;
	const over = pub.clock.phase === 'over';
	const top = l.level >= settings.max_level;
	const nextIn = over || top || l.due ? null : l.next_in_ms;
	const span = Math.max(1, settings.level_ms);
	let pull: BlindClock['pull'] = null;
	if (!over) {
		for (let i = events.length - 1; i >= 0; i--) {
			const e = events[i];
			if (e.at_ms < now - 6000) break;
			if (e.kind !== 'clock_advanced') continue;
			const d = obj(e.data);
			const name = str(d.name) || e.text.split(' pulls ')[0] || 'The crowd';
			pull = { name, seconds: num(d.seconds), paid: num(d.paid), at_ms: e.at_ms };
			break;
		}
	}
	return {
		level: l.level,
		blind: l.blind,
		nextBlind: l.next_blind,
		nextInMs: nextIn,
		progress: l.due ? 1 : nextIn == null ? (top ? 1 : 0) : Math.min(1, Math.max(0, 1 - nextIn / span)),
		due: l.due && !over,
		top,
		floor: floorFor(l.blind, settings.max_width),
		nextFloor: floorFor(l.next_blind, settings.max_width),
		pull
	};
}

// --- Settlement ---

export interface SettleStep {
	seat_id: string;
	number: number;
	/** The sum of the cards opened so far, this one included. */
	running: number;
	delta: number;
	fee: number;
	bust: boolean;
}

/** The cards opened in seat order with the running sum, and each seat's chips. */
export function settleSteps(s: Settlement, seatOrder: string[]): SettleStep[] {
	let running = 0;
	const out: SettleStep[] = [];
	for (const id of seatOrder) {
		const n = s.numbers[id];
		if (n == null) continue;
		running += n;
		out.push({ seat_id: id, number: n, running, delta: s.deltas[id] ?? 0, fee: s.fees[id] ?? 0, bust: s.busts.includes(id) });
	}
	return out;
}

/** The settlement on show: only during this hand's settle phase. */
export function liveSettlement(pub: TsPublic): Settlement | null {
	const s = pub.settlement;
	return pub.clock.phase === 'settle' && s && s.hand === pub.hand ? s : null;
}

/** How long each card takes to open, so the whole turn fits the settle phase with time left to
 *  read the result. */
export function flipStepMs(settleMs: number, cards: number): number {
	if (cards <= 0) return 0;
	return Math.max(90, Math.min(420, (settleMs * 0.5) / cards));
}

// --- The bust pool ---

export interface PoolRow {
	seat_id: string;
	name: string;
	stake: number;
	/** What one chip on this seat would return if it bust now, as a multiple; null with no stake. */
	pays: number | null;
	danger: Danger;
}

export function poolRows(crowd: Crowd, places: SeatPlace[]): PoolRow[] {
	return places
		.filter((p) => p.seat.status === 'in')
		.map((p) => {
			const stake = crowd.stakes[p.seat.seat_id] ?? 0;
			return { seat_id: p.seat.seat_id, name: p.seat.name, stake, pays: stake > 0 ? crowd.pool / stake : null, danger: p.danger };
		})
		.sort((a, b) => b.stake - a.stake || a.name.localeCompare(b.name));
}

// --- Series ---

/** Each seat's stack after every hand: x is the hand, from 0 (the start). */
export function stackLines(series: Record<string, Json[]>, seatIds: string[]): Map<string, [number, number][]> {
	const out = new Map<string, [number, number][]>(seatIds.map((id) => [id, []]));
	for (const p of series.stacks ?? []) {
		if (!Array.isArray(p) || typeof p[1] !== 'number') continue;
		const hand = p[1];
		seatIds.forEach((id, i) => {
			const v = p[2 + i];
			if (typeof v !== 'number') return;
			const line = out.get(id)!;
			// One point per hand: a later point for the same hand replaces the earlier one.
			if (line.length && line[line.length - 1][0] === hand) line[line.length - 1] = [hand, v];
			else line.push([hand, v]);
		});
	}
	return out;
}

export interface HandRow {
	hand: number;
	sum: number;
	last: number | null;
	/** How far the last trade was from the truth. */
	miss: number | null;
}

/** The last hands settled, newest first: the sum and where the market last traded. */
export function handHistory(series: Record<string, Json[]>, limit = 6): HandRow[] {
	const out: HandRow[] = [];
	for (const p of series.sums ?? []) {
		if (!Array.isArray(p) || typeof p[0] !== 'number' || typeof p[1] !== 'number') continue;
		const last = typeof p[2] === 'number' ? p[2] : null;
		out.push({ hand: p[0], sum: p[1], last, miss: last == null ? null : last - p[1] });
	}
	return out.slice(-limit).reverse();
}

// --- Chat ---

export interface ChatLine extends ChatMessage {
	claimed: number | null;
	bluff: boolean | null;
}

/** Table talk from the events, tagged BLUFF or TRUE where a number was claimed. */
export function chatLines(events: DocEvent[], seatName: (id: string | null) => string, limit = 60): ChatLine[] {
	const out: ChatLine[] = [];
	for (const e of events) {
		if (e.kind !== 'chat') continue;
		const d = obj(e.data);
		const from = strOrNull(d.from) ?? e.seat_id;
		const bluff = typeof d.bluff === 'boolean' ? d.bluff : null;
		const claimed = numOrNull(d.claimed_number);
		out.push({
			id: e.id,
			seat_id: from,
			from: seatName(from),
			text: str(d.text, e.text),
			at_ms: e.at_ms,
			claimed,
			bluff,
			tag: bluff === true ? { label: `bluff · said ${claimed}`, tone: 'bad' } : bluff === false ? { label: 'true', tone: 'good' } : null
		});
	}
	return out.slice(-limit);
}

// --- Moments ---

const HOLD = { bust: 3200, level: 2800, swing: 2600, bluff: 3000, pool: 2400, winner: 5200, stage: 2400, ruling: 2600 };

/**
 * Banners among the events newer than `afterId`: busts, the blind going up (and whether the
 * crowd brought it forward), a bluff that paid, a big swing, the pool paid, a ruling, the winner.
 * A burst (a reconnect or a seek) keeps only the last few so history is not replayed.
 */
export function tableMoments(
	events: DocEvent[],
	afterId: number,
	seatName: (id: string | null) => string,
	seats: Pick<SeatView, 'seat_id' | 'stack'>[],
	maxWidth: number,
	max = 3
): Moment[] {
	const out: Moment[] = [];
	const stackOf = new Map(seats.map((s) => [s.seat_id, s.stack]));
	for (let i = 0; i < events.length; i++) {
		const e = events[i];
		if (e.id <= afterId) continue;
		const d = obj(e.data);
		const id = `ts-${e.id}`;
		switch (e.kind) {
			case 'stage_started':
				out.push({ id, kind: 'stage', title: 'Shuffle up', subtitle: e.text, seatId: null, ms: HOLD.stage });
				break;
			case 'eliminated': {
				const seat = strOrNull(d.seat_id) ?? e.seat_id;
				out.push({ id, kind: 'eliminated', title: 'Busted', subtitle: e.text.replace(/\.$/, ''), seatId: seat, ms: HOLD.bust });
				break;
			}
			case 'blind_up': {
				const blind = num(d.blind);
				const cause = str(d.cause, 'clock');
				const floor = chips(floorFor(blind, maxWidth));
				const why = cause === 'crowd' ? 'Brought forward by the crowd' : cause === 'organizer' ? 'Set by the organizer' : `Level ${num(d.level, 1)}`;
				out.push({ id, kind: 'level', title: `Blind up · ${blind}`, subtitle: `${why} · bust floor ${floor} chips`, seatId: null, ms: HOLD.level });
				break;
			}
			case 'settled': {
				const deltas = numbers(d.deltas);
				const fees = numbers(d.fees);
				// Bluffs this hand: chat since the hand was dealt.
				const liars = new Map<string, number | null>();
				for (let j = i - 1; j >= 0; j--) {
					const x = events[j];
					if (x.kind === 'hand_dealt') break;
					const xd = obj(x.data);
					if (x.kind === 'chat' && xd.bluff === true) {
						const from = strOrNull(xd.from) ?? x.seat_id;
						if (from && !liars.has(from)) liars.set(from, numOrNull(xd.claimed_number));
					}
				}
				let paid: { seat: string; gain: number; claimed: number | null } | null = null;
				for (const [seat, claimed] of liars) {
					const gain = (deltas[seat] ?? 0) - (fees[seat] ?? 0);
					if (gain >= 50 && (!paid || gain > paid.gain)) paid = { seat, gain, claimed };
				}
				if (paid) {
					const said = paid.claimed != null ? `claimed a ${paid.claimed}, lied, and ` : 'lied and ';
					out.push({ id: `${id}-bluff`, kind: 'good', title: 'The bluff paid', subtitle: `${seatName(paid.seat)} ${said}took ${chips(paid.gain)} chips`, seatId: paid.seat, ms: HOLD.bluff });
				}
				let swing: { seat: string; delta: number; share: number } | null = null;
				for (const [seat, delta] of Object.entries(deltas)) {
					const after = stackOf.get(seat);
					if (after == null) continue;
					const before = after - delta + (fees[seat] ?? 0);
					const share = before > 0 ? Math.abs(delta) / before : 0;
					if (share >= 0.25 && (!swing || Math.abs(delta) > Math.abs(swing.delta))) swing = { seat, delta, share };
				}
				if (swing && swing.seat !== paid?.seat) {
					const word = swing.delta > 0 ? 'wins' : 'loses';
					out.push({
						id: `${id}-swing`,
						kind: 'think',
						title: 'Big swing',
						subtitle: `${seatName(swing.seat)} ${word} ${chips(Math.abs(swing.delta))} chips, ${Math.round(swing.share * 100)} % of its stack, on hand ${num(d.hand)}`,
						seatId: swing.seat,
						ms: HOLD.swing
					});
				}
				break;
			}
			case 'bets_paid':
				if (num(d.winners) > 0) out.push({ id, kind: 'good', title: 'Pool paid', subtitle: e.text.replace(/\.$/, ''), seatId: null, ms: HOLD.pool });
				break;
			case 'ruling':
				out.push({ id, kind: 'ruling', title: 'Ruling', subtitle: e.text, seatId: strOrNull(d.seat_id), ms: HOLD.ruling });
				break;
			case 'stage_ended': {
				const winner = strOrNull(d.winner);
				out.push({ id, kind: 'winner', title: 'Winner', subtitle: e.text.replace(/\.$/, ''), seatId: winner, ms: HOLD.winner });
				break;
			}
		}
	}
	// One settlement can bring several: the bust first, then a bluff that paid, a swing, the pool.
	const order: Record<string, number> = { stage: 0, level: 1, eliminated: 2, good: 3, think: 4, ruling: 5, winner: 9 };
	out.sort((a, b) => (order[a.kind] ?? 5) - (order[b.kind] ?? 5));
	if (out.length <= max) return out;
	// A burst: keep the winner if there is one, then the newest.
	const winner = out.find((m) => m.kind === 'winner');
	const rest = out.filter((m) => m !== winner).slice(-(winner ? max - 1 : max));
	return winner ? [...rest, winner] : rest;
}

// --- The crowd's controls ---

/** Why a bust bet cannot be placed right now, in plain words, or null when it can. */
export function betProblem(me: SpectatorMine, pub: TsPublic, seatId: string | null, stake: number): string | null {
	if (pub.clock.phase === 'over') return 'The table has finished.';
	if (!pub.crowd.betting_open) return 'Betting is closed while the hand trades and settles. It opens again between hands.';
	if (!seatId) return 'Pick the seat you think busts next.';
	const seat = pub.seats.find((s) => s.seat_id === seatId);
	if (!seat) return 'That seat is not at this table.';
	if (seat.status !== 'in') return `${seat.name} is already out.`;
	if (!Number.isInteger(stake) || stake < 1) return 'Stake at least one chip.';
	if (stake > me.balance) return `You have ${chips(me.balance)} crowd chips.`;
	return null;
}

/** Why the blind cannot be pulled forward right now, in plain words, or null when it can. */
export function advanceProblem(me: SpectatorMine, pub: TsPublic, settings: TsSettings, seconds: number, readyInMs: number): string | null {
	if (pub.clock.phase === 'over') return 'The table has finished.';
	if (pub.level.level >= settings.max_level || pub.level.next_in_ms == null) return 'The blind is at its top level: there is nothing to pull forward.';
	if (pub.level.due) return 'The next level is already due: it starts with the next hand.';
	// The crowd as a whole may bring a level forward only so far, whoever pays.
	const left = pub.crowd.advance_left_s;
	if (left === 0) return 'The crowd has pulled this level as far as it may. The next level can be pulled again.';
	if (readyInMs > 0) return `You can pull again in ${Math.ceil(readyInMs / 1000)} s.`;
	const max = pub.crowd.advance_max_s;
	if (!Number.isInteger(seconds) || seconds < 5 || seconds > max) return `Pull 5 to ${max} seconds.`;
	const cost = seconds * pub.crowd.advance_price;
	if (cost > me.balance) return `${seconds} s costs ${chips(cost)}; you have ${chips(me.balance)} crowd chips.`;
	return null;
}

const REFUSALS: Record<string, string> = {
	betting_closed: 'Betting is closed until the next hand is dealt.',
	unknown_seat: 'That seat is not at this table.',
	seat_out: 'That seat is already out.',
	bad_stake: 'The stake must be a whole number of chips, at least one.',
	insufficient: 'You do not have enough crowd chips.',
	cooldown: 'You pulled the clock a moment ago.',
	crowd_limit: 'The crowd has pulled this level as far as it may. The next level can be pulled again.',
	bad_seconds: 'That is not a number of seconds you can pull.',
	level_due: 'The next level is already due: it starts with the next hand.',
	max_level: 'The blind is at its top level.'
};

/** The game's refusal ("cooldown: retry_in_ms 4200. …") in plain words. */
export function refusalWords(message: string): string {
	const m = /^\s*(?:[A-Za-z ]+:\s*)?([a-z_]+):\s*(.*)$/s.exec(message);
	if (!m) return message;
	const [, code, rest] = m;
	const base = REFUSALS[code];
	if (!base) return message;
	if (code === 'cooldown') {
		const ms = /retry_in_ms\s+(\d+)/.exec(rest);
		return ms ? `${base} Try again in ${Math.ceil(Number(ms[1]) / 1000)} s.` : base;
	}
	const detail = rest.replace(/retry_in_ms\s+\d+\.?\s*/, '').trim();
	return detail && code === 'insufficient' ? `${base} ${detail}.`.replace(/\.\.$/, '.') : base;
}

// --- The finish and the results ---

export interface FinalRow {
	seat: SeatView;
	rank: number;
	label: string;
}

export function finalRows(pub: TsPublic): FinalRow[] {
	const byId = new Map(pub.seats.map((s) => [s.seat_id, s]));
	return pub.board
		.map((r) => {
			const seat = byId.get(r.seat_id);
			return seat ? { seat, rank: r.rank, label: seat.busted_hand != null ? `out in hand ${seat.busted_hand}` : r.status === 'winner' ? 'winner' : 'at the bell' } : null;
		})
		.filter((r) => r != null);
}

export function readDetail(detail: Json): ResultDetail {
	const d = obj(detail);
	return {
		stack: num(d.stack),
		peak: num(d.peak),
		busted_hand: numOrNull(d.busted_hand),
		hands: num(d.hands),
		forced_quotes: num(d.forced_quotes),
		defaults: num(d.defaults),
		fees: num(d.fees),
		fills: num(d.fills),
		volume: num(d.volume),
		pnl_forced: num(d.pnl_forced),
		pnl_other: num(d.pnl_other),
		chat_lines: num(d.chat_lines),
		claims: num(d.claims),
		bluffs: num(d.bluffs),
		calls: num(d.calls),
		late: num(d.late),
		invalid: num(d.invalid),
		tokens: num(d.tokens),
		cost_usd: numOrNull(d.cost_usd)
	};
}

export function readSummary(summary: Json): ResultSummary {
	const s = obj(summary);
	const sw = obj(s.biggest_swing);
	const c = obj(s.crowd);
	return {
		hands: num(s.hands),
		by: str(s.by, 'bell'),
		levels: num(s.levels, 1),
		crowd_levels: num(s.crowd_levels),
		biggest_swing: typeof sw.seat_id === 'string' ? { hand: num(sw.hand), seat_id: sw.seat_id, delta: num(sw.delta) } : null,
		volume: num(s.volume),
		deals_verified: num(s.deals_verified),
		crowd: { bettors: num(c.bettors), pools_paid: num(c.pools_paid), paid_out: num(c.paid_out), clock_seconds: num(c.clock_seconds), clock_paid: num(c.clock_paid) }
	};
}

/** The last stage that counted, or null. */
export function finalResult(results: ModuleStageResult[] | null | undefined): ModuleStageResult | null {
	return [...(results ?? [])].reverse().find((r) => !r.voided) ?? null;
}

export const BY_WORDS: Record<string, string> = {
	last_seat: 'last seat at the table',
	bell: 'largest stack at the bell'
};

// --- The lobby ---

export interface BlindRow {
	level: number;
	blind: number;
	floor: number;
	/** When the level starts on the show clock, if nobody pulls it forward. */
	startsMs: number;
}

/** The blind schedule: doubling each level up to the top, cut at the bell. */
export function blindLadder(settings: TsSettings): BlindRow[] {
	const rows: BlindRow[] = [];
	for (let level = 1; level <= Math.max(1, settings.max_level); level++) {
		const startsMs = (level - 1) * settings.level_ms;
		if (level > 1 && startsMs >= settings.bell_ms) break;
		const blind = settings.blind_start * 2 ** (level - 1);
		rows.push({ level, blind, floor: floorFor(blind, settings.max_width), startsMs });
	}
	return rows;
}

/** About how long one hand takes, with the forced quotes at their longest. */
export function handMs(settings: TsSettings): number {
	return settings.deal_ms + 7000 + settings.trading_ms + settings.settle_ms + settings.break_ms;
}

// --- The entry ---

export const RISK_PCT: Record<string, number> = { cautious: 40, normal: 70, bold: 100 };

/** The one line others see for an entry while the match runs, as the game writes it. */
export function entryLine(textBytes: number, options: Record<string, unknown>): string {
	const risk = String(options.risk ?? 'normal');
	const talk = options.table_talk === false ? 'silent' : 'talks';
	const t = Number(options.temperature ?? 0.7);
	return `Brief, ${textBytes} bytes · ${risk} · ${talk} · t ${Number.isFinite(t) ? Math.round(t * 10) / 10 : 0.7}`;
}

/** What the knobs make the agent do, in plain words, for a table of `startStack` chips. */
export function entryWords(options: Record<string, unknown>, startStack: number): string[] {
	const risk = String(options.risk ?? 'normal');
	const pct = RISK_PCT[risk] ?? 70;
	const t = Number(options.temperature ?? 0.7);
	return [
		`Its own orders may put at most ${pct} % of its stack at risk: ${chips((startStack * pct) / 100)} of ${chips(startStack)} chips at the start. Forced quotes may use the whole stack.`,
		options.table_talk === false ? 'It never speaks and never claims a number.' : 'It may talk in the public chat and claim a number. The crowd sees whether each claim is true.',
		t <= 0.3 ? 'Low temperature: it answers the same way to the same table.' : t >= 1 ? 'High temperature: its answers vary a lot from call to call.' : 'Moderate temperature: some variety from call to call.'
	];
}
