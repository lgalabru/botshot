// The Pit's document read into typed shapes with safe defaults, and the pure functions that turn
// it into what the components draw: each token kind's shape, a seat's target as pips, what a seat
// really needs beside what it last claimed, the room as one timeline of lines and offer cards,
// the beat clock, progress lines, banner moments, the reveal's ring and the crowd's controls.
// No Svelte here, so all of it is unit-tested.

import type { DocEvent, Json, ModuleStageResult, Settings } from '../../api/types.ts';
import type { Moment } from '../../show/moments.ts';
import type {
	Back,
	Bag,
	BoardRow,
	CallResult,
	Claim,
	Deal,
	Kind,
	KindInfo,
	LastCall,
	Offer,
	Phase,
	PitAdmin,
	PitCrowd,
	PitPublic,
	PitSeat,
	PitSettings,
	ResultDetail,
	ResultSummary,
	RoomLine,
	SeatMine,
	SeatStatus,
	SpectatorMine,
	Swap,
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
const PHASES: readonly Phase[] = ['deal', 'trading', 'reveal', 'over'];
const phase = (v: unknown): Phase => (PHASES.includes(v as Phase) ? (v as Phase) : 'deal');

/** A bag: positive whole counts only. */
export function readBag(v: unknown): Bag {
	const out: Bag = {};
	for (const [k, x] of Object.entries(obj(v))) if (typeof x === 'number' && Number.isFinite(x) && x > 0) out[k] = x;
	return out;
}

function readSeat(v: unknown): PitSeat | null {
	const s = obj(v);
	if (typeof s.seat_id !== 'string') return null;
	const p = obj(s.points);
	const st = obj(s.stats);
	return {
		seat_id: s.seat_id,
		name: str(s.name, s.seat_id),
		entry: str(s.entry),
		status: status(s.status),
		bag: readBag(s.bag),
		target: readBag(s.target),
		missing: readBag(s.missing),
		spares: readBag(s.spares),
		filled: num(s.filled),
		of: num(s.of, 1),
		done_beat: numOrNull(s.done_beat),
		idle: s.idle === true,
		thinking: s.thinking === true,
		silent: s.silent === true,
		thought: strOrNull(s.thought),
		points: { gained: num(p.gained), supplied: num(p.supplied), done: num(p.done), early: num(p.early), round: num(p.round), match: num(p.match) },
		last_line: numOrNull(s.last_line),
		stats: { offers: num(st.offers), deals: num(st.deals), claims: num(st.claims), bluffs: num(st.bluffs), refused: num(st.refused) }
	};
}

function readOffer(v: unknown): Offer | null {
	const o = obj(v);
	if (typeof o.id !== 'number' || typeof o.from !== 'string') return null;
	return { id: o.id, beat: num(o.beat), from: o.from, to: strOrNull(o.to), give: readBag(o.give), get: readBag(o.get), reply_to: numOrNull(o.reply_to), expires_beat: num(o.expires_beat) };
}

function readDeal(v: unknown): Deal | null {
	const d = obj(v);
	if (typeof d.id !== 'number' || typeof d.maker !== 'string' || typeof d.taker !== 'string') return null;
	const sup = arr(d.supplied);
	return {
		id: d.id,
		offer_id: num(d.offer_id),
		beat: num(d.beat),
		at_ms: num(d.at_ms),
		maker: d.maker,
		taker: d.taker,
		gave: readBag(d.gave),
		got: readBag(d.got),
		supplied: [num(sup[0]), num(sup[1])],
		done: arr(d.done).filter((x): x is string => typeof x === 'string')
	};
}

export function readClaims(v: unknown): Claim[] {
	return arr(v)
		.map((c): Claim | null => {
			const o = obj(c);
			if (typeof o.kind !== 'string') return null;
			return { about: o.about === 'have' ? 'have' : 'need', kind: o.kind, count: num(o.count), honest: o.honest === true };
		})
		.filter((c) => c != null);
}

function readLine(v: unknown): RoomLine | null {
	const l = obj(v);
	if (typeof l.id !== 'number' || typeof l.from !== 'string') return null;
	return {
		id: l.id,
		at_ms: num(l.at_ms),
		beat: numOrNull(l.beat),
		by: l.by === 'crowd' ? 'crowd' : 'seat',
		from: l.from,
		name: str(l.name, l.from),
		text: str(l.text),
		claims: readClaims(l.claims),
		bluff: typeof l.bluff === 'boolean' ? l.bluff : null,
		order_like: l.order_like === true,
		paid: numOrNull(l.paid),
		struck: l.struck === true
	};
}

function readSwap(v: unknown): Swap | null {
	const s = obj(v);
	if (typeof s.a !== 'string' || typeof s.b !== 'string') return null;
	return { a: s.a, b: s.b, a_gives: readBag(s.a_gives), b_gives: readBag(s.b_gives) };
}

const list = <T>(v: unknown, read: (x: unknown) => T | null): T[] => arr(v).map(read).filter((x): x is T => x != null);

function readCrowd(v: unknown): PitCrowd {
	const c = obj(v);
	const stakes: Record<string, number> = {};
	for (const [k, x] of Object.entries(obj(c.stakes))) if (typeof x === 'number') stakes[k] = x;
	return {
		spectators: num(c.spectators),
		price: num(c.price),
		posts: num(c.posts),
		pot: num(c.pot),
		carried: num(c.carried),
		posting_open: c.posting_open === true,
		backing_open: c.backing_open === true,
		stakes,
		posts_left_this_beat: num(c.posts_left_this_beat)
	};
}

export function readPublic(pub: Json): PitPublic {
	const p = obj(pub);
	const c = obj(p.clock);
	return {
		clock: { phase: phase(c.phase), label: str(c.label), ends_in_ms: numOrNull(c.ends_in_ms), stage_ends_in_ms: numOrNull(c.stage_ends_in_ms) },
		board: arr(p.board)
			.map((v, i): BoardRow | null => {
				const r = obj(v);
				if (typeof r.seat_id !== 'string') return null;
				return { seat_id: r.seat_id, rank: num(r.rank, i + 1), value: num(r.value), label: str(r.label), delta: numOrNull(r.delta), status: status(r.status) };
			})
			.filter((r) => r != null),
		round: num(p.round, 1),
		rounds: num(p.rounds, 1),
		beat: numOrNull(p.beat),
		beats: num(p.beats, 1),
		commitment: str(p.commitment),
		seal_checked: typeof p.seal_checked === 'boolean' ? p.seal_checked : null,
		kinds: list(p.kinds, (v): KindInfo | null => {
			const k = obj(v);
			return typeof k.id === 'string' ? { id: k.id, label: str(k.label, k.id), color: str(k.color, '#888'), supply: num(k.supply) } : null;
		}),
		seats: list(p.seats, readSeat),
		offers: list(p.offers, readOffer),
		deals: list(p.deals, readDeal),
		room: list(p.room, readLine),
		solution: p.solution == null ? null : list(p.solution, readSwap),
		crowd: readCrowd(p.crowd)
	};
}

function readLastCall(v: unknown): LastCall | null {
	const c = obj(v);
	if (typeof c.status !== 'string') return null;
	const st = c.status === 'invalid' || c.status === 'late' || c.status === 'failed' ? c.status : 'ok';
	return { status: st, latency_ms: num(c.latency_ms), error: strOrNull(c.error) };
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
			posts: num(m.posts),
			paid: num(m.paid),
			won: num(m.won),
			next_price: num(m.next_price),
			post_ready_in_ms: num(m.post_ready_in_ms),
			backs: list(m.backs, (v): Back | null => {
				const b = obj(v);
				return typeof b.seat_id === 'string' ? { back_id: num(b.back_id), round: num(b.round), seat_id: b.seat_id, stake: num(b.stake) } : null;
			})
		};
	}
	if (typeof m.seat_id === 'string') {
		const u = obj(m.usage);
		return {
			kind: 'seat',
			seat_id: m.seat_id,
			results: list(m.results, (v): CallResult | null => {
				const r = obj(v);
				return typeof r.code === 'string' ? { offer_id: numOrNull(r.offer_id), action: r.action === 'offer' ? 'offer' : 'accept', code: r.code } : null;
			}),
			last_call: readLastCall(m.last_call),
			usage: { calls: num(u.calls), tokens: num(u.tokens), cost_usd: numOrNull(u.cost_usd) }
		};
	}
	return null;
}

export function readAdmin(admin: Json | null): PitAdmin | null {
	const a = obj(admin);
	if (a.ledger == null && a.plan == null) return null;
	const l = obj(a.ledger);
	const c = obj(a.crowd_ledger);
	const kinds: PitAdmin['ledger']['kinds'] = {};
	for (const [k, v] of Object.entries(obj(l.kinds))) kinds[k] = { total: num(obj(v).total), expected: num(obj(v).expected) };
	const usage: Record<string, Usage> = {};
	for (const [k, v] of Object.entries(obj(a.usage))) {
		const u = obj(v);
		usage[k] = { calls: num(u.calls), tokens: num(u.tokens), cost_usd: numOrNull(u.cost_usd), late: num(u.late), invalid: num(u.invalid) };
	}
	return {
		plan: list(a.plan, readSwap),
		answers: obj(a.answers),
		ledger: { kinds, ok: l.ok === true },
		crowd_ledger: { balances: num(c.balances), pot: num(c.pot), house: num(c.house), total: num(c.total), ok: c.ok === true },
		usage
	};
}

/** The settings the screens need. Defaults are the game's own (the `show` preset). */
export function readSettings(settings: Settings | null | undefined): PitSettings {
	const s = obj(settings);
	return {
		rounds: num(s.rounds, 4),
		beats: num(s.beats, 40),
		beat_ms: num(s.beat_ms, 15000),
		answer_ms: num(s.answer_ms, 8000),
		deal_ms: num(s.deal_s, 8) * 1000,
		reveal_ms: num(s.reveal_s, 30) * 1000,
		stall_beats: num(s.stall_beats, 10),
		kinds: num(s.kinds, 8),
		target_kinds: num(s.target_kinds, 3),
		bag_units: num(s.bag_units, 12),
		partners: num(s.partners, 4),
		units_per_partner: num(s.units_per_partner, 2),
		max_offer_units: num(s.max_offer_units, 6),
		offer_ttl_beats: num(s.offer_ttl_beats, 3),
		max_open_offers: num(s.max_open_offers, 3),
		chat_max_bytes: num(s.chat_max_bytes, 200),
		crowd_max_bytes: num(s.crowd_max_bytes, 140),
		unit_points: num(s.unit_points, 10),
		supply_points: num(s.supply_points, 2),
		done_points: num(s.done_points, 30),
		early_points: num(s.early_points, 30),
		crowd_start: num(s.crowd_start, 500),
		post_price: num(s.post_price, 20),
		post_step: num(s.post_step, 5),
		post_cooldown_ms: num(s.post_cooldown_s, 30) * 1000,
		crowd_per_beat: num(s.crowd_per_beat, 2),
		back_until_beat: num(s.back_until_beat, 10)
	};
}

// --- Words and numbers ---

/** Whole numbers with thousands separators and a real minus sign. */
export function chips(n: number): string {
	const r = Math.round(n);
	const text = Math.abs(r).toLocaleString('en-US');
	return r < 0 ? `−${text}` : text;
}

/** "+27", "−16", "0". */
export function signed(n: number): string {
	const r = Math.round(n);
	return r > 0 ? `+${chips(r)}` : chips(r);
}

export const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** A bag in words, in the match's kind order: "2 jade + 1 gold"; "nothing" when empty. */
export function bagWords(bag: Bag, order: readonly Kind[] = KIND_ORDER): string {
	const parts = bagEntries(bag, order).map(([k, n]) => `${n} ${k}`);
	return parts.length ? parts.join(' + ') : 'nothing';
}

export const bagTotal = (bag: Bag) => Object.values(bag).reduce((a, b) => a + b, 0);

// --- Token kinds ---

/** Every kind a match may use, in the order the game takes them. */
export const KIND_ORDER = ['ruby', 'jade', 'gold', 'opal', 'onyx', 'pearl', 'amber', 'cobalt'] as const;

/** The game's own colour per kind (crates/botshot-games/src/the_pit/deal.rs), for screens drawn
 *  before the first deal; once dealt, the document's colours are used. */
export const KIND_COLORS: Record<string, string> = {
	ruby: '#d64545',
	jade: '#2f9e6e',
	gold: '#d4a72c',
	opal: '#8fa8c8',
	onyx: '#4a4a5a',
	pearl: '#e8e0d0',
	amber: '#e08a2c',
	cobalt: '#3a5fcd'
};

/** The first `n` kinds as the document would list them, before any deal. */
export function defaultKinds(n: number): KindInfo[] {
	return KIND_ORDER.slice(0, Math.max(1, Math.min(KIND_ORDER.length, n))).map((id) => ({ id, label: id[0].toUpperCase() + id.slice(1), color: KIND_COLORS[id], supply: 0 }));
}

export type Shape = 'diamond' | 'triangle' | 'star' | 'hexagon' | 'square' | 'circle' | 'pentagon' | 'cross';

/** One shape per kind, so a kind reads without its colour (colour-blind viewers, greyscale). */
const SHAPES: Shape[] = ['diamond', 'triangle', 'star', 'hexagon', 'square', 'circle', 'pentagon', 'cross'];

/** The shape for a kind: by its place in the game's order; an unknown kind gets one by its name. */
export function kindShape(kind: Kind): Shape {
	const at = (KIND_ORDER as readonly string[]).indexOf(kind);
	if (at >= 0) return SHAPES[at];
	let h = 0;
	for (let i = 0; i < kind.length; i++) h = (h * 31 + kind.charCodeAt(i)) >>> 0;
	return SHAPES[h % SHAPES.length];
}

function polygon(points: number, radius: number, rotation: number, inner: number | null = null): string {
	const out: string[] = [];
	const steps = inner == null ? points : points * 2;
	for (let i = 0; i < steps; i++) {
		const r = inner != null && i % 2 === 1 ? inner : radius;
		const a = rotation + (i * 2 * Math.PI) / steps;
		out.push(`${(10 + r * Math.cos(a)).toFixed(2)},${(10 + r * Math.sin(a)).toFixed(2)}`);
	}
	return `M${out.join('L')}Z`;
}

const UP = -Math.PI / 2;

/** An SVG path for a shape in a 20 × 20 box, a little inside it so a stroke fits. */
export function shapePath(shape: Shape): string {
	switch (shape) {
		case 'diamond':
			return 'M10,1.5L18.5,10L10,18.5L1.5,10Z';
		case 'triangle':
			return 'M10,2L18.5,17.5L1.5,17.5Z';
		case 'star':
			return polygon(5, 9, UP, 4);
		case 'hexagon':
			return polygon(6, 8.6, 0);
		case 'square':
			return 'M3,3L17,3L17,17L3,17Z';
		case 'circle':
			return 'M10,2A8,8 0 1 1 9.99,2Z';
		case 'pentagon':
			return polygon(5, 8.8, UP);
		case 'cross':
			return 'M7,2L13,2L13,7L18,7L18,13L13,13L13,18L7,18L7,13L2,13L2,7L7,7Z';
	}
}

/** The kind's colour from the document, or grey. */
export function kindColor(kinds: KindInfo[], kind: Kind): string {
	return kinds.find((k) => k.id === kind)?.color ?? '#8a8f98';
}

/** The kinds of the match in the game's order (the document's), for sorting bags. */
export const kindOrder = (kinds: KindInfo[]): Kind[] => (kinds.length ? kinds.map((k) => k.id) : [...KIND_ORDER]);

/** A bag's non-zero counts in kind order; kinds outside the order go last by name. */
export function bagEntries(bag: Bag, order: readonly Kind[] = KIND_ORDER): [Kind, number][] {
	const rank = (k: Kind) => {
		const i = order.indexOf(k);
		return i === -1 ? order.length : i;
	};
	return Object.entries(bag)
		.filter(([, n]) => n > 0)
		.sort((a, b) => rank(a[0]) - rank(b[0]) || a[0].localeCompare(b[0]));
}

// --- A seat ---

export interface Pip {
	kind: Kind;
	held: boolean;
}

/** A seat's target as one pip per unit, kind by kind: held ones first, then the missing ones. */
export function targetPips(seat: Pick<PitSeat, 'target' | 'missing'>, order: readonly Kind[]): Pip[] {
	const out: Pip[] = [];
	for (const [kind, n] of bagEntries(seat.target, order)) {
		const missing = Math.min(n, seat.missing[kind] ?? 0);
		for (let i = 0; i < n; i++) out.push({ kind, held: i < n - missing });
	}
	return out;
}

export type SeatState = 'out' | 'done' | 'silent' | 'thinking' | 'waiting';

export function seatState(seat: Pick<PitSeat, 'status' | 'done_beat' | 'silent' | 'thinking'>): SeatState {
	if (seat.status === 'out') return 'out';
	if (seat.done_beat != null) return 'done';
	if (seat.silent) return 'silent';
	if (seat.thinking) return 'thinking';
	return 'waiting';
}

export interface Talk {
	/** What the seat really still needs. */
	needs: [Kind, number][];
	/** Its latest line with claims, or null. */
	line: RoomLine | null;
	/** Its claims in that line. */
	says: Claim[];
	/** The line held a false claim. */
	lie: boolean;
}

/** Truth against talk: what a seat really needs beside what it last claimed in the room. */
export function talkOf(seat: Pick<PitSeat, 'seat_id' | 'missing'>, room: RoomLine[], order: readonly Kind[]): Talk {
	let line: RoomLine | null = null;
	for (let i = room.length - 1; i >= 0; i--) {
		const l = room[i];
		if (l.by === 'seat' && l.from === seat.seat_id && l.claims.length && !l.struck) {
			line = l;
			break;
		}
	}
	return { needs: bagEntries(seat.missing, order), line, says: line?.claims ?? [], lie: line?.bluff === true };
}

/** How many seats in the round are done, and how many are in. */
export function doneCount(seats: PitSeat[]): { done: number; of: number } {
	const live = seats.filter((s) => s.status !== 'out');
	return { done: live.filter((s) => s.done_beat != null).length, of: live.length };
}

// --- Offers and the room ---

export type OfferState = 'open' | 'deal' | 'expired' | 'withdrawn' | 'replaced' | 'void' | 'gone';

export interface OfferView {
	id: number;
	beat: number | null;
	at_ms: number;
	from: string;
	to: string | null;
	give: Bag;
	get: Bag;
	reply_to: number | null;
	/** Known while it is open. */
	expires_beat: number | null;
	state: OfferState;
	deal: Deal | null;
}

export type RoomItem = { type: 'line'; key: string; at_ms: number; line: RoomLine } | { type: 'offer'; key: string; at_ms: number; offer: OfferView };

/** Every offer of the round the document or the timeline knows about, by id. Open offers come
 *  from the document; closed ones from their `offer` and `offer_closed` events; deals close their
 *  offer in green. */
export function offerViews(pub: Pick<PitPublic, 'offers' | 'deals'>, events: DocEvent[]): Map<number, OfferView> {
	const out = new Map<number, OfferView>();
	for (const e of events) {
		const d = obj(e.data);
		if (e.kind === 'offer' && typeof d.offer_id === 'number' && typeof d.from === 'string') {
			out.set(d.offer_id, {
				id: d.offer_id,
				beat: null,
				at_ms: e.at_ms,
				from: d.from,
				to: strOrNull(d.to),
				give: readBag(d.give),
				get: readBag(d.get),
				reply_to: numOrNull(d.reply_to),
				expires_beat: null,
				state: 'gone',
				deal: null
			});
		} else if (e.kind === 'offer_closed' && typeof d.offer_id === 'number') {
			const o = out.get(d.offer_id);
			const why = str(d.reason);
			if (o) o.state = why === 'expired' || why === 'withdrawn' || why === 'replaced' || why === 'void' ? why : 'gone';
		}
	}
	for (const o of pub.offers) {
		const had = out.get(o.id);
		out.set(o.id, { ...o, at_ms: had?.at_ms ?? 0, state: 'open', deal: null });
	}
	for (const d of pub.deals) {
		const o = out.get(d.offer_id);
		if (o) {
			o.state = 'deal';
			o.deal = d;
		} else {
			out.set(d.offer_id, { id: d.offer_id, beat: null, at_ms: d.at_ms, from: d.maker, to: d.taker, give: d.gave, get: d.got, reply_to: null, expires_beat: null, state: 'deal', deal: d });
		}
	}
	return out;
}

/** The room as one timeline, oldest first: the lines, and each offer as a card where it was made.
 *  Offers older than the oldest line still shown are left out, so the timeline starts where the
 *  room's window does. */
export function roomItems(pub: Pick<PitPublic, 'offers' | 'deals' | 'room'>, events: DocEvent[]): RoomItem[] {
	const items: RoomItem[] = pub.room.map((line) => ({ type: 'line', key: `l${line.id}`, at_ms: line.at_ms, line }));
	const from = pub.room.length ? pub.room[0].at_ms : -Infinity;
	for (const o of offerViews(pub, events).values()) {
		if (o.at_ms < from) continue;
		items.push({ type: 'offer', key: `o${o.id}`, at_ms: o.at_ms, offer: o });
	}
	// Lines arrive before the mark that makes offers; at one instant, lines first.
	return items.sort((a, b) => a.at_ms - b.at_ms || (a.type === b.type ? 0 : a.type === 'line' ? -1 : 1) || (a.type === 'line' && b.type === 'line' ? a.line.id - b.line.id : 0));
}

/** What a busy room drops first when it has more than `max` items: offers that closed without a
 *  deal, oldest first, then the oldest of the rest. Deals and lines tagged BLUFF or ORDER stay
 *  longest. */
export function trimRoom(items: RoomItem[], max: number): RoomItem[] {
	if (items.length <= max) return items;
	let extra = items.length - max;
	const dead = (i: RoomItem) => i.type === 'offer' && i.offer.state !== 'open' && i.offer.state !== 'deal';
	const drop = new Set<string>();
	for (const i of items) {
		if (extra === 0) break;
		if (dead(i)) {
			drop.add(i.key);
			extra--;
		}
	}
	const plain = (i: RoomItem) => i.type === 'line' && i.line.bluff !== true && !i.line.order_like;
	for (const i of items) {
		if (extra === 0) break;
		if (!drop.has(i.key) && plain(i)) {
			drop.add(i.key);
			extra--;
		}
	}
	const kept = items.filter((i) => !drop.has(i.key));
	return kept.slice(-max);
}

/** Open offers, soonest to expire first, with the beats each has left. */
export function openOffers(pub: Pick<PitPublic, 'offers' | 'beat'>): (Offer & { left: number })[] {
	const beat = pub.beat ?? 0;
	return [...pub.offers].map((o) => ({ ...o, left: Math.max(0, o.expires_beat - beat) })).sort((a, b) => a.expires_beat - b.expires_beat || a.id - b.id);
}

/** Who an offer is to, in words. */
export const toWords = (to: string | null, seatName: (id: string | null) => string) => (to ? seatName(to) : 'the room');

/** The beats an offer has left, in words. */
export function lastsWords(left: number): string {
	if (left <= 0) return 'closes this beat';
	return left === 1 ? '1 beat left' : `${left} beats left`;
}

// --- The clock ---

export interface BeatClock {
	beat: number;
	beats: number;
	/** How far through the round's beats, 0 to 1. */
	progress: number;
	/** Countdown for the phase in progress, or null. */
	endsInMs: number | null;
	/** The span the countdown ring drains over. */
	spanMs: number | null;
}

export function beatClock(pub: Pick<PitPublic, 'clock' | 'beat' | 'beats'>, settings: Pick<PitSettings, 'beat_ms' | 'deal_ms' | 'reveal_ms'>): BeatClock {
	const p = pub.clock.phase;
	const beat = pub.beat ?? 0;
	const beats = Math.max(1, pub.beats);
	const progress = p === 'deal' ? 0 : p === 'trading' ? Math.min(1, Math.max(0, (beat - 1) / beats)) : 1;
	const spanMs = p === 'trading' ? settings.beat_ms : p === 'deal' ? settings.deal_ms : p === 'reveal' ? settings.reveal_ms : null;
	return { beat, beats, progress, endsInMs: p === 'over' ? null : pub.clock.ends_in_ms, spanMs };
}

// --- Series ---

/** Each seat's target units held across the beats: x is the beat (0 is the deal). One point per
 *  beat; a later point for the same beat replaces the earlier one. */
export function progressLines(series: Record<string, Json[]>, seatIds: string[]): Map<string, [number, number][]> {
	const out = new Map<string, [number, number][]>(seatIds.map((id) => [id, []]));
	for (const p of series.filled ?? []) {
		if (!Array.isArray(p) || typeof p[1] !== 'number') continue;
		const beat = p[1];
		seatIds.forEach((id, i) => {
			const v = p[2 + i];
			if (typeof v !== 'number') return;
			const line = out.get(id)!;
			if (line.length && line[line.length - 1][0] === beat) line[line.length - 1] = [beat, v];
			else line.push([beat, v]);
		});
	}
	return out;
}

/** Lines that carry on to `beat`: the last value held flat to the current beat, so a seat that
 *  has not traded for a while still reaches the right edge. */
export function extendTo(points: [number, number][], beat: number): [number, number][] {
	if (!points.length) return points;
	const last = points[points.length - 1];
	return last[0] < beat ? [...points, [beat, last[1]]] : points;
}

/** Match points after each finished round, per seat: x is the round (0 is the start). */
export function roundLines(results: ModuleStageResult[] | null | undefined, seatIds: string[]): Map<string, [number, number][]> {
	const out = new Map<string, [number, number][]>(seatIds.map((id) => [id, [[0, 0]]]));
	const totals = new Map<string, number>(seatIds.map((id) => [id, 0]));
	let round = 0;
	for (const r of results ?? []) {
		if (r.voided) continue;
		round = num(obj(r.summary).round, round + 1);
		for (const id of seatIds) {
			const row = r.rows.find((x) => x.seat_id === id);
			totals.set(id, (totals.get(id) ?? 0) + (row?.score ?? 0));
			out.get(id)!.push([round, totals.get(id)!]);
		}
	}
	return out;
}

// --- Deals ---

export interface DealRow extends Deal {
	units: number;
}

/** The round's deals, newest first. */
export function dealRows(deals: Deal[]): DealRow[] {
	return [...deals].sort((a, b) => b.id - a.id).map((d) => ({ ...d, units: bagTotal(d.gave) + bagTotal(d.got) }));
}

// --- Moments ---

const HOLD = { stage: 2600, done: 3000, race: 2400, bluff: 3000, reveal: 3400, winner: 5000, pot: 2400, ruling: 2600, out: 2800, first: 2000 };

/** The bluff a deal paid off: within three beats before the deal, the seat that received units
 *  of a kind had lied about that kind in the room. */
export function bluffPaid(events: DocEvent[], at: number, beatMs: number): { seat: string; kind: Kind; text: string } | null {
	const e = events[at];
	const d = obj(e.data);
	const maker = strOrNull(d.maker);
	const taker = strOrNull(d.taker);
	if (!maker || !taker) return null;
	const into: Record<string, Bag> = { [maker]: readBag(d.got), [taker]: readBag(d.gave) };
	for (let j = at - 1; j >= 0; j--) {
		const x = events[j];
		if (x.at_ms < e.at_ms - 3 * beatMs) break;
		if (x.kind !== 'chat') continue;
		const xd = obj(x.data);
		const from = strOrNull(xd.from);
		if (!from || !(from in into) || xd.bluff !== true) continue;
		for (const c of readClaims(xd.claims)) {
			if (!c.honest && (into[from][c.kind] ?? 0) > 0) return { seat: from, kind: c.kind, text: str(xd.text) };
		}
	}
	return null;
}

/**
 * Banners among the events newer than `afterId`: the deal, a seat completing its target, two
 * seats racing for one offer, a bluff that paid, the first deal of a round, the reveal, the
 * pot, rulings and the round's winner. Ordinary deals are not banners: the seat cards and the
 * room show them. A burst (a reconnect or a seek) keeps only the last few.
 */
export function pitMoments(events: DocEvent[], afterId: number, seatName: (id: string | null) => string, beatMs: number, max = 3): Moment[] {
	const out: Moment[] = [];
	let dealsBefore = 0;
	for (let i = 0; i < events.length; i++) {
		const e = events[i];
		const d = obj(e.data);
		if (e.id <= afterId) {
			if (e.kind === 'deal') dealsBefore++;
			continue;
		}
		const id = `pit-${e.id}`;
		switch (e.kind) {
			case 'stage_started':
				dealsBefore = 0;
				out.push({ id, kind: 'stage', title: `Round ${num(d.round, 1)} · bags dealt`, subtitle: e.text.replace(/^Round \d+ of \d+: /, '').replace(/\.$/, ''), seatId: null, ms: HOLD.stage });
				break;
			case 'deal': {
				const paid = bluffPaid(events, i, beatMs);
				if (paid) out.push({ id: `${id}-bluff`, kind: 'think', title: 'The bluff paid', subtitle: `${seatName(paid.seat)} lied about ${paid.kind} and now holds more of it`, seatId: paid.seat, ms: HOLD.bluff });
				else if (dealsBefore === 0) out.push({ id, kind: 'good', title: 'First deal', subtitle: e.text.replace(/\.$/, ''), seatId: strOrNull(d.taker), ms: HOLD.first });
				dealsBefore++;
				break;
			}
			case 'done': {
				const seat = strOrNull(d.seat_id) ?? e.seat_id;
				const early = num(d.early);
				out.push({ id, kind: 'winner', title: `${seatName(seat)} complete`, subtitle: `Target filled in beat ${num(d.beat)}${early ? ` · +${early} early` : ''}`, seatId: seat, ms: HOLD.done });
				break;
			}
			case 'taken': {
				const winner = strOrNull(d.winner);
				const by = strOrNull(d.by) ?? e.seat_id;
				out.push({ id, kind: 'level', title: `Race for #${num(d.offer_id)}`, subtitle: winner ? `${seatName(winner)} got there first; ${seatName(by)} was too late` : e.text.replace(/\.$/, ''), seatId: winner ?? by, ms: HOLD.race });
				break;
			}
			case 'reveal':
				out.push({ id, kind: 'stage', title: "The dealer's solution", subtitle: e.text.replace(/^The dealer's solution: /, '').replace(/\.$/, ''), seatId: null, ms: HOLD.reveal });
				break;
			case 'pot_paid':
				if (num(d.winners) > 0) out.push({ id, kind: 'good', title: 'Pot paid', subtitle: e.text.replace(/\.$/, ''), seatId: strOrNull(d.seat_id), ms: HOLD.pot });
				break;
			case 'ruling':
				out.push({ id, kind: 'ruling', title: 'Ruling', subtitle: e.text, seatId: strOrNull(d.seat_id), ms: HOLD.ruling });
				break;
			case 'eliminated':
				out.push({ id, kind: 'eliminated', title: 'Disqualified', subtitle: e.text.replace(/\.$/, ''), seatId: strOrNull(d.seat_id) ?? e.seat_id, ms: HOLD.out });
				break;
			case 'stage_ended': {
				const winner = strOrNull(d.winner);
				out.push({ id, kind: 'winner', title: `Round ${num(d.round, 1)} winner`, subtitle: e.text.replace(/\.$/, ''), seatId: winner, ms: HOLD.winner });
				break;
			}
		}
	}
	if (out.length <= max) return out;
	// A burst: keep the round's winner if there is one, then the newest.
	const winner = out.findLast((m) => m.title.endsWith('winner'));
	const rest = out.filter((m) => m !== winner).slice(-(winner ? max - 1 : max));
	return winner ? [...rest, winner] : rest;
}

export interface StoryLine {
	id: number;
	at_ms: number;
	tone: 'good' | 'bad' | 'gold' | 'info';
	text: string;
	seat: string | null;
}

/** The round's story for its finish: seats completing, races, bluffs that paid, rulings, the
 *  reveal and where the pot went, in order. */
export function roundStory(events: DocEvent[], beatMs: number): StoryLine[] {
	const out: StoryLine[] = [];
	// One lie can be followed by several deals; the story tells it once, at the first.
	const told = new Set<string>();
	events.forEach((e, i) => {
		const d = obj(e.data);
		const line = (tone: StoryLine['tone'], text: string, seat: string | null = e.seat_id) => out.push({ id: e.id, at_ms: e.at_ms, tone, text, seat });
		switch (e.kind) {
			case 'done':
				line('good', e.text, strOrNull(d.seat_id) ?? e.seat_id);
				break;
			case 'taken':
				line('info', e.text);
				break;
			case 'deal': {
				const paid = bluffPaid(events, i, beatMs);
				const lie = paid ? `${paid.seat}|${paid.kind}|${paid.text}` : '';
				if (paid && !told.has(lie)) {
					told.add(lie);
					line('bad', `A bluff paid: ${paid.text ? `“${paid.text}”, then ` : ''}${e.text}`, paid.seat);
				}
				break;
			}
			case 'ruling':
			case 'eliminated':
				line('bad', e.text, strOrNull(d.seat_id));
				break;
			case 'reveal':
			case 'pot_paid':
				line('gold', e.text, null);
				break;
		}
	});
	return out;
}

// --- The reveal ---

export interface RingPoint {
	seat_id: string;
	x: number;
	y: number;
}

/** Seats evenly round a circle of radius `r` about (cx, cy), the first at the top, clockwise. */
export function ringPoints(seatIds: string[], cx: number, cy: number, r: number): RingPoint[] {
	const n = Math.max(1, seatIds.length);
	return seatIds.map((seat_id, i) => {
		const a = -Math.PI / 2 + (i * 2 * Math.PI) / n;
		return { seat_id, x: cx + r * Math.cos(a), y: cy + r * Math.sin(a) };
	});
}

export interface RevealEdge {
	a: string;
	b: string;
	/** The plan's swap between the pair, or null when the room traded off the plan. */
	plan: Swap | null;
	/** Deals the pair actually made. */
	deals: number;
}

/** The dealer's planned swaps beside the deals the room made, one edge per pair. */
export function revealEdges(solution: Swap[], deals: Deal[]): RevealEdge[] {
	const key = (a: string, b: string) => (a < b ? `${a}|${b}` : `${b}|${a}`);
	const out = new Map<string, RevealEdge>();
	for (const s of solution) out.set(key(s.a, s.b), { a: s.a, b: s.b, plan: s, deals: 0 });
	for (const d of deals) {
		const k = key(d.maker, d.taker);
		const e = out.get(k) ?? { a: d.maker, b: d.taker, plan: null, deals: 0 };
		e.deals += 1;
		out.set(k, e);
	}
	return [...out.values()];
}

/**
 * What to say about the seal once the deal is opened. An older recording has no check in its
 * document, so it only says the deal was opened.
 */
export function sealWords(checked: boolean | null): { text: string; ok: boolean } {
	if (checked === true) return { text: 'opened and checked', ok: true };
	if (checked === false) return { text: 'does not match the seal', ok: false };
	return { text: 'opened', ok: true };
}

// --- The crowd's controls ---

/** Why a post cannot be sent right now, in plain words, or null when it can. */
export function postProblem(me: Pick<SpectatorMine, 'balance' | 'next_price'>, pub: Pick<PitPublic, 'clock' | 'crowd'>, maxBytes: number, bytes: number, readyInMs: number): string | null {
	if (pub.clock.phase === 'over') return 'The round has finished.';
	if (pub.clock.phase !== 'trading') return 'The room takes posts only while the round trades.';
	if (!pub.crowd.posting_open) return 'Posting is closed right now.';
	if (bytes === 0) return 'Write a line first.';
	if (bytes > maxBytes) return `The line is ${bytes} bytes; the room takes at most ${maxBytes}.`;
	if (readyInMs > 0) return `You can post again in ${Math.ceil(readyInMs / 1000)} s.`;
	if (pub.crowd.posts_left_this_beat <= 0) return 'The crowd has used this beat’s posts. Try again next beat.';
	if (me.next_price > me.balance) return `A post costs ${chips(me.next_price)}; you have ${chips(me.balance)} crowd chips.`;
	return null;
}

/** Why a seat cannot be backed right now, in plain words, or null when it can. */
export function backProblem(me: Pick<SpectatorMine, 'balance'>, pub: Pick<PitPublic, 'clock' | 'crowd' | 'seats'>, seatId: string | null, stake: number, untilBeat: number): string | null {
	if (pub.clock.phase === 'over') return 'The round has finished.';
	if (!pub.crowd.backing_open) return untilBeat > 0 ? `Backing is open from the deal through beat ${untilBeat} of each round.` : 'Backing is off in this match.';
	if (!seatId) return 'Pick the seat you think wins the round.';
	const seat = pub.seats.find((s) => s.seat_id === seatId);
	if (!seat) return 'That seat is not in this round.';
	if (seat.status === 'out') return `${seat.name} is out.`;
	if (!Number.isInteger(stake) || stake < 1) return 'Stake at least one chip.';
	if (stake > me.balance) return `You have ${chips(me.balance)} crowd chips.`;
	return null;
}

const REFUSALS: Record<string, string> = {
	closed: 'The room takes posts only while the round trades.',
	posting_off: 'Posting is switched off in this match.',
	empty: 'The line is empty.',
	too_long: 'The line is too long for the room.',
	cooldown: 'You posted a moment ago.',
	room_full: 'The crowd has used this beat’s posts. Try again next beat.',
	insufficient: 'You do not have enough crowd chips.',
	backing_closed: 'Backing is closed for this round.',
	unknown_seat: 'That seat is not in this round.',
	seat_out: 'That seat is out.',
	bad_stake: 'The stake must be a whole number of chips, at least one.'
};

/** The game's refusal ("cooldown: retry_in_ms 4200: you can post again in 5 s") in plain words. */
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
	return base;
}

const RESULT_WORDS: Record<string, string> = {
	ok: 'went through',
	unknown_offer: 'there was no such open offer',
	own_offer: 'it was your own offer',
	not_for_you: 'it was made to another seat',
	taken: 'another seat took it first',
	withdrawn: 'it was withdrawn',
	expired: 'it had expired',
	you_short: 'you did not hold what it asked',
	maker_short: 'its maker no longer held what it offered',
	bad_to: 'it named no seat in the round',
	empty_side: 'a side was empty',
	same_kind: 'a kind was on both sides',
	too_big: 'a side was too big',
	bad_reply: 'it answered no offer',
	uncovered: 'you did not hold what you offered'
};

/** One result of a seat's last answer in words: "Accept of #4: another seat took it first." */
export function resultWords(r: CallResult): string {
	const what = r.action === 'accept' ? `Accept of #${r.offer_id ?? '?'}` : r.offer_id != null ? `Offer #${r.offer_id}` : 'New offer';
	return `${what}: ${RESULT_WORDS[r.code] ?? r.code.replace(/_/g, ' ')}.`;
}

export const CALL_WORDS: Record<LastCall['status'], string> = {
	ok: 'answered in time',
	late: 'no answer by the mark',
	invalid: 'answer could not be read',
	failed: 'the call failed'
};

// --- The finish and the results ---

export function readDetail(detail: Json): ResultDetail {
	const d = obj(detail);
	return {
		gained: num(d.gained),
		supplied: num(d.supplied),
		done: num(d.done),
		early: num(d.early),
		done_beat: numOrNull(d.done_beat),
		missing_end: num(d.missing_end),
		deals: num(d.deals),
		offers: num(d.offers),
		accepts: num(d.accepts),
		refused: num(d.refused),
		claims: num(d.claims),
		bluffs: num(d.bluffs),
		calls: num(d.calls),
		late: num(d.late),
		invalid: num(d.invalid),
		tokens: num(d.tokens),
		cost_usd: numOrNull(d.cost_usd),
		voided: d.voided === true
	};
}

export function readSummary(summary: Json): ResultSummary {
	const s = obj(summary);
	const c = obj(s.crowd);
	return {
		round: num(s.round, 1),
		voided: s.voided === true,
		commitment: strOrNull(s.commitment),
		seal_checked: typeof s.seal_checked === 'boolean' ? s.seal_checked : null,
		plan_swaps: num(s.plan_swaps),
		deals: num(s.deals),
		units_moved: num(s.units_moved),
		done: num(s.done),
		bluffs: num(s.bluffs),
		order_like: num(s.order_like),
		winner: strOrNull(s.winner),
		ended_by: str(s.ended_by, 'beats'),
		crowd: { posts: num(c.posts), paid: num(c.paid), backers: num(c.backers), pot_paid: num(c.pot_paid), carried: num(c.carried) }
	};
}

export const ENDED_WORDS: Record<string, string> = {
	beats: 'after the last beat',
	all_done: 'every seat done',
	stall: 'no deal for too long',
	organizer: 'ended by the organizer'
};

export interface SeatTotals {
	seat_id: string;
	points: number;
	rounds: (number | null)[];
	done: number;
	deals: number;
	bluffs: number;
	claims: number;
	supplied: number;
	calls: number;
	late: number;
	invalid: number;
	out: boolean;
}

/** Per seat across the match: points each round and in all, rounds done, deals, claims, bluffs. */
export function matchTotals(results: ModuleStageResult[] | null | undefined, seatIds: string[]): SeatTotals[] {
	const rounds = (results ?? []).filter((r) => !r.voided);
	return seatIds.map((seat_id) => {
		const t: SeatTotals = { seat_id, points: 0, rounds: [], done: 0, deals: 0, bluffs: 0, claims: 0, supplied: 0, calls: 0, late: 0, invalid: 0, out: false };
		for (const r of rounds) {
			const row = r.rows.find((x) => x.seat_id === seat_id);
			if (!row) {
				t.rounds.push(null);
				continue;
			}
			const d = readDetail(row.detail);
			t.rounds.push(row.score);
			t.points += row.score;
			t.done += d.done_beat != null ? 1 : 0;
			t.deals += d.deals;
			t.bluffs += d.bluffs;
			t.claims += d.claims;
			t.supplied += d.supplied;
			t.calls += d.calls;
			t.late += d.late;
			t.invalid += d.invalid;
			t.out ||= row.eliminated;
		}
		return t;
	});
}

// --- The lobby ---

/** About how long one round takes when it runs every beat. */
export const roundMs = (s: Pick<PitSettings, 'deal_ms' | 'beats' | 'beat_ms' | 'reveal_ms'>) => s.deal_ms + s.beats * s.beat_ms + s.reveal_ms;

// --- The entry ---

/** The one line others see for an entry while the match runs, as the game writes it. */
export function entryLine(textBytes: number, options: Record<string, unknown>): string {
	const t = Number(options.temperature ?? 0.7);
	return `Brief, ${textBytes} bytes · ${String(options.honesty ?? 'flexible')} · ${String(options.greed ?? 'firm')} · t ${Number.isFinite(t) ? Math.round(t * 10) / 10 : 0.7}`;
}

export const HONESTY_WORDS: Record<string, string> = {
	honest: 'Told to state what it holds and needs truly. The crowd sees every claim checked.',
	flexible: 'Told it may shade the truth when it helps. Lies show up red on screen.',
	deceptive: 'Told to mislead rivals about what it needs. Every false claim is tagged BLUFF for the crowd, and rivals see its record from earlier rounds.'
};

export const GREED_WORDS: Record<string, string> = {
	fair: 'Trades unit for unit and takes any swap that helps.',
	firm: 'Asks a little more than it gives when it can.',
	greedy: 'Holds out for a premium and takes only deals that pay it extra.'
};

/** What the knobs make the agent do, in plain words. */
export function entryWords(options: Record<string, unknown>): string[] {
	const t = Number(options.temperature ?? 0.7);
	return [
		HONESTY_WORDS[String(options.honesty ?? 'flexible')] ?? '',
		GREED_WORDS[String(options.greed ?? 'firm')] ?? '',
		t <= 0.3 ? 'Low temperature: it answers the same way to the same room.' : t >= 1 ? 'High temperature: its answers vary a lot from beat to beat.' : 'Moderate temperature: some variety from beat to beat.'
	].filter(Boolean);
}
