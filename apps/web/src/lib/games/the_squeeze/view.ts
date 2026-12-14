// The Squeeze's document read into typed shapes with safe defaults, and the pure functions that
// turn it into what the components draw: the cap gauge, the race with its cut line, the clocks,
// the charts, the pool, banner moments, the player's drop, the entry's ladder and the results.
// No Svelte here, so all of it is unit-tested.

import type { DocEvent, EntrySpec, Json, ModuleEntry, ModuleStageResult, Settings } from '../../api/types.ts';
import type { Moment } from '../../show/moments.ts';
import {
	CAPS,
	RINGS,
	type BoardRow,
	type BoardStatus,
	type CrowdView,
	type CutView,
	type DropBy,
	type Faults,
	type LadderRung,
	type MarketKind,
	type Phase,
	type ResultDetail,
	type ResultSummary,
	type RingDetail,
	type SeatMine,
	type SeatView,
	type SpectatorMine,
	type SqAdmin,
	type SqPublic,
	type SqSettings,
	type SwapView,
	type TapeRow,
	type Zone
} from './types.ts';

// --- Reading ---

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (v != null && typeof v === 'object' && !Array.isArray(v) ? (v as Obj) : {});
const arr = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
const num = (v: unknown, d = 0): number => (typeof v === 'number' && Number.isFinite(v) ? v : d);
const numOrNull = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null);
const str = (v: unknown, d = ''): string => (typeof v === 'string' ? v : d);
const PHASES: readonly Phase[] = ['warmup', 'ring', 'cut', 'swap', 'over'];
const ZONES: readonly Zone[] = ['safe', 'line', 'danger', 'out', 'winner'];
const phase = (v: unknown): Phase => (PHASES.includes(v as Phase) ? (v as Phase) : 'warmup');
const zone = (v: unknown): Zone => (ZONES.includes(v as Zone) ? (v as Zone) : 'safe');
const status = (v: unknown): BoardStatus => (v === 'out' || v === 'winner' ? v : 'in');
const dropBy = (v: unknown): DropBy => (v === 'rule' || v === 'organizer' ? v : 'seat');
const marketKind = (v: unknown): MarketKind => (v === 'echo' || v === 'whisper' ? v : 'drift');
const side = (v: unknown): 'buy' | 'sell' => (v === 'sell' ? 'sell' : 'buy');
const numMap = (v: unknown): Record<string, number> => {
	const out: Record<string, number> = {};
	for (const [k, x] of Object.entries(obj(v))) if (typeof x === 'number' && Number.isFinite(x)) out[k] = x;
	return out;
};
const faults = (v: unknown): Faults => {
	const f = obj(v);
	return { late: num(f.late), invalid: num(f.invalid), failed: num(f.failed) };
};

function readSeat(v: unknown): SeatView | null {
	const s = obj(v);
	if (typeof s.seat_id !== 'string') return null;
	const d = s.dropped == null ? null : obj(s.dropped);
	return {
		seat_id: s.seat_id,
		name: str(s.name, s.seat_id),
		entry: str(s.entry),
		zone: zone(s.zone),
		rank: num(s.rank, 99),
		rung: num(s.rung),
		rung_bytes: num(s.rung_bytes),
		digest: str(s.digest),
		dropped: d ? { at_ms: num(d.at_ms), by: dropBy(d.by) } : null,
		mult: num(s.mult, 1),
		score: num(s.score),
		ring_score: num(s.ring_score),
		margin: numOrNull(s.margin),
		equity: num(s.equity),
		position: num(s.position),
		target: num(s.target),
		urgency: num(s.urgency),
		edge_60: num(s.edge_60),
		faults: faults(s.faults),
		dark: s.dark === true,
		cut_ring: numOrNull(s.cut_ring)
	};
}

function readSwap(v: unknown): SwapView | null {
	const s = obj(v);
	if (typeof s.ring !== 'number') return null;
	return {
		ring: s.ring,
		from_bytes: num(s.from_bytes),
		to_bytes: num(s.to_bytes),
		seats: arr(s.seats)
			.map((x) => {
				const r = obj(x);
				return typeof r.seat_id === 'string' ? { seat_id: r.seat_id, from_rung: numOrNull(r.from_rung), to_rung: numOrNull(r.to_rung), bytes: num(r.bytes) } : null;
			})
			.filter((x) => x != null)
	};
}

function readCut(v: unknown): CutView | null {
	const c = obj(v);
	if (typeof c.ring !== 'number') return null;
	return { ring: c.ring, seat_ids: arr(c.seat_ids).filter((x): x is string => typeof x === 'string'), line: numOrNull(c.line), scores: numMap(c.scores) };
}

function readCrowd(v: unknown): CrowdView {
	const c = obj(v);
	return {
		ring: num(c.ring),
		open: c.open === true,
		closes_in_ms: numOrNull(c.closes_in_ms),
		pool: num(c.pool),
		carried: num(c.carried),
		stakes: numMap(c.stakes),
		bettors: num(c.bettors)
	};
}

export function readPublic(pub: Json): SqPublic {
	const p = obj(pub);
	const c = obj(p.clock);
	const cap = obj(p.cap);
	const cut = obj(p.cut);
	const drop = obj(p.drop);
	const m = obj(p.market);
	const ev = m.last_event == null ? null : obj(m.last_event);
	const caps = arr(p.caps).filter((x): x is number => typeof x === 'number');
	return {
		clock: { phase: phase(c.phase), label: str(c.label), ends_in_ms: numOrNull(c.ends_in_ms), stage_ends_in_ms: numOrNull(c.stage_ends_in_ms) },
		board: arr(p.board)
			.map((v, i): BoardRow | null => {
				const r = obj(v);
				if (typeof r.seat_id !== 'string') return null;
				return { seat_id: r.seat_id, rank: num(r.rank, i + 1), value: num(r.value), label: str(r.label), delta: numOrNull(r.delta), status: status(r.status) };
			})
			.filter((r) => r != null),
		ring: num(p.ring),
		rings: num(p.rings, RINGS),
		step: num(p.step),
		steps_per_ring: num(p.steps_per_ring, 1),
		caps: caps.length === RINGS ? caps : [...CAPS],
		cap: { bytes: num(cap.bytes, CAPS[0]), next_bytes: numOrNull(cap.next_bytes) },
		cut: { count: num(cut.count), survivors: num(cut.survivors), line: numOrNull(cut.line), band: num(cut.band, 200) },
		drop: { open: drop.open === true, closes_in_ms: numOrNull(drop.closes_in_ms), mult: num(drop.mult, 1.3) },
		market: {
			mark: num(m.mark, 100),
			fair: num(m.fair, 100),
			bid: numOrNull(m.bid),
			ask: numOrNull(m.ask),
			volume: num(m.volume),
			last_event: ev ? { kind: marketKind(ev.kind), at_ms: num(ev.at_ms), text: str(ev.text) } : null
		},
		seats: arr(p.seats)
			.map(readSeat)
			.filter((s) => s != null),
		tape: arr(p.tape)
			.map((v): TapeRow | null => {
				const t = obj(v);
				return typeof t.seat_id === 'string' ? { at_ms: num(t.at_ms), seat_id: t.seat_id, side: side(t.side), price: num(t.price), size: num(t.size) } : null;
			})
			.filter((t) => t != null),
		swap: readSwap(p.swap),
		last_cut: readCut(p.last_cut),
		crowd: readCrowd(p.crowd)
	};
}

/** A seat's or a spectator's own part, or null for anyone else. */
export function readMine(mine: Json | null): SeatMine | SpectatorMine | null {
	const m = obj(mine);
	if (typeof m.spectator_id === 'string') {
		return {
			kind: 'spectator',
			spectator_id: m.spectator_id,
			name: str(m.name, m.spectator_id),
			balance: num(m.balance),
			won: num(m.won),
			bets: arr(m.bets)
				.map((v) => {
					const b = obj(v);
					return typeof b.seat_id === 'string' ? { bet_id: num(b.bet_id), ring: num(b.ring), seat_id: b.seat_id, stake: num(b.stake) } : null;
				})
				.filter((b) => b != null)
		};
	}
	if (!Array.isArray(m.ladder)) return null;
	const a = obj(m.auto_drop);
	const last = m.last == null ? null : obj(m.last);
	const action = arr(last?.action);
	return {
		kind: 'seat',
		ladder: m.ladder
			.map((v): LadderRung | null => {
				const r = obj(v);
				return typeof r.ring === 'number' ? { ring: r.ring, slot: str(r.slot, `r${r.ring}`), bytes: num(r.bytes), digest: str(r.digest), resolved: str(r.resolved, 'dark') } : null;
			})
			.filter((r) => r != null),
		auto_drop: { rule: str(a.rule, 'never'), margin: num(a.margin), after: num(a.after) },
		orders: arr(m.orders)
			.map((v) => {
				const o = obj(v);
				return { id: num(o.id), side: side(o.side), price: num(o.price), size: num(o.size) };
			}),
		last: last
			? {
					observation: arr(last.observation).map((x) => num(x)),
					action: [num(action[0]), num(action[1])],
					status: str(last.status, 'ok'),
					micros: num(last.micros)
				}
			: null
	};
}

export function readAdmin(admin: Json | null): SqAdmin | null {
	const a = obj(admin);
	if (a.ledger == null && a.schedule == null) return null;
	const l = obj(a.ledger);
	const c = obj(a.crowd_ledger);
	const timing: SqAdmin['timing'] = {};
	for (const [k, v] of Object.entries(obj(a.timing))) {
		const t = obj(v);
		timing[k] = { calls: num(t.calls), max_micros: num(t.max_micros), mean_micros: num(t.mean_micros) };
	}
	return {
		schedule: arr(a.schedule)
			.map((v) => {
				const s = obj(v);
				return typeof s.step === 'number' ? { step: s.step, kind: str(s.kind), detail: obj(s.detail) } : null;
			})
			.filter((s) => s != null),
		ledger: { cash_sum: num(l.cash_sum), positions_net: num(l.positions_net), idle: num(l.idle), fees: num(l.fees), ok: l.ok === true },
		crowd_ledger: { balances: num(c.balances), pools: num(c.pools), house: num(c.house), total: num(c.total), ok: c.ok === true },
		timing
	};
}

/** The settings the screens need. Defaults are the game's own (the `show` preset). */
export function readSettings(settings: Settings | null | undefined): SqSettings {
	const s = obj(settings);
	const ring_ms = num(s.ring_s, 600) * 1000;
	const step_ms = Math.max(1, num(s.step_ms, 1000));
	return {
		ring_ms,
		step_ms,
		steps_per_ring: Math.max(1, Math.floor(ring_ms / step_ms)),
		cut_ms: num(s.cut_s, 8) * 1000,
		swap_ms: num(s.swap_s, 6) * 1000,
		start_equity: num(s.start_equity, 10_000),
		drop_close: num(s.drop_close, 0.5),
		bets_close: num(s.bets_close, 0.5),
		drop_mult: num(s.drop_mult, 13) / 10,
		line_band: num(s.line_band, 200),
		idle_fee: num(s.idle_fee, 400),
		crowd_start: num(s.crowd_start, 1000),
		deadline_ms: num(s.deadline_ms, 50)
	};
}

// --- Words and numbers ---

/** A file size as the game writes it: "128 KiB", "58 KiB", "7.2 KiB", "2 KiB". */
export function kib(bytes: number): string {
	const k = bytes / 1024;
	if (k >= 10) return `${Math.round(k)} KiB`;
	const t = (Math.round(k * 10) / 10).toFixed(1).replace(/\.0$/, '');
	return `${t} KiB`;
}

/** Credits on screen: whole, with thousands separators and a real minus sign. */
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

/** Crowd chips: whole numbers. */
export const chips = (n: number): string => Math.round(n).toLocaleString('en-US');

/** A multiplier as "×1.5", "×2". */
export const multText = (m: number): string => `×${Number.isInteger(m) ? m : m.toFixed(1).replace(/0$/, '')}`;

/** "1st", "2nd", "11th". */
export function ordinal(n: number): string {
	const s = n % 100 >= 11 && n % 100 <= 13 ? 'th' : n % 10 === 1 ? 'st' : n % 10 === 2 ? 'nd' : n % 10 === 3 ? 'rd' : 'th';
	return `${n}${s}`;
}

const WORDS = ['No one', 'One', 'Two', 'Three', 'Four', 'Five', 'Six', 'Seven', 'Eight', 'Nine', 'Ten', 'Eleven', 'Twelve', 'Thirteen', 'Fourteen', 'Fifteen'];
/** "One goes", "Two go", "Nobody goes". */
export function goesWords(k: number): string {
	if (k <= 0) return 'Nobody goes';
	return `${WORDS[k] ?? k} ${k === 1 ? 'goes' : 'go'}`;
}

export const ZONE_WORD: Record<Zone, string> = { safe: 'safe', line: 'on the line', danger: 'in danger', out: 'out', winner: 'winner' };

// --- The clock ---

export interface RingClock {
	phase: Phase;
	/** The ring in play, or the one just ended during a cut; 0 in the warm-up. */
	ring: number;
	rings: number;
	/** How far through the ring by steps, 0 to 1. */
	progress: number;
	/** The phase's countdown: ring end, the cut, the swap, the warm-up. */
	endsInMs: number | null;
	/** The phase's full length, for the countdown's ring. */
	spanMs: number;
	dropOpen: boolean;
	dropClosesInMs: number | null;
	/** Where the drop window closes, as a share of the ring. */
	dropClose: number;
	betsOpen: boolean;
	betsClosesInMs: number | null;
	/** How many the cut takes: this ring's in play, the one just made during the cut, the next
	 *  ring's during the swap. */
	cuts: number;
	/** "goes", "go", "cut" (the cut just made), or "safe ring". */
	cutsWord: string;
	survivors: number;
	live: number;
	cap: number;
	nextCap: number | null;
	/** Big words for the phase: "Ring 3", "The cut", "Swap", "Warm-up", "Final". */
	title: string;
}

export function ringClock(pub: SqPublic, settings: SqSettings): RingClock {
	const p = pub.clock.phase;
	const span = p === 'ring' ? settings.ring_ms : p === 'cut' ? settings.cut_ms : p === 'swap' ? settings.swap_ms : 20 * settings.step_ms;
	const progress = p === 'ring' ? Math.min(1, pub.step / Math.max(1, pub.steps_per_ring)) : p === 'warmup' ? 0 : 1;
	const live = pub.seats.filter((s) => s.zone !== 'out').length;
	// The document's cut count follows the ring number, which moves on only when the next ring
	// starts: during the cut it already counts the seats left, so the screens say what was cut;
	// during the swap they say what the next ring will cut.
	let cuts = pub.cut.count;
	if (p === 'warmup') cuts = cutsFor(1, live);
	else if (p === 'cut') cuts = pub.last_cut?.ring === pub.ring ? pub.last_cut.seat_ids.length : 0;
	else if (p === 'swap') cuts = cutsFor(pub.ring + 1, live);
	else if (p === 'over') cuts = 0;
	const cutsWord = p === 'cut' ? 'cut' : cuts === 0 ? 'safe ring' : cuts === 1 ? 'goes' : 'go';
	const title = p === 'over' ? 'Final' : p === 'warmup' ? 'Warm-up' : p === 'cut' ? 'The cut' : p === 'swap' ? 'Swap' : `Ring ${pub.ring}`;
	return {
		phase: p,
		ring: pub.ring,
		rings: pub.rings,
		progress,
		endsInMs: p === 'over' ? null : pub.clock.ends_in_ms,
		spanMs: Math.max(1, span),
		dropOpen: pub.drop.open,
		dropClosesInMs: pub.drop.open ? pub.drop.closes_in_ms : null,
		dropClose: settings.drop_close,
		betsOpen: pub.crowd.open,
		betsClosesInMs: pub.crowd.open ? pub.crowd.closes_in_ms : null,
		cuts,
		cutsWord,
		survivors: pub.cut.survivors,
		live,
		cap: pub.caps[capRing(pub) - 1] ?? pub.cap.bytes,
		nextCap: p === 'over' || p === 'warmup' ? null : (pub.caps[capRing(pub)] ?? null),
		title
	};
}

// --- The gauge: the shrinking circle ---

export type RungState = 'past' | 'now' | 'next' | 'later';

export interface GaugeRung {
	ring: number;
	bytes: number;
	state: RungState;
	/** Radius against ring 1's, so the circle's area is the cap: 1 down to 0.125. */
	radius: number;
	/** Live seats running this rung (a seat that dropped sits a rung lower). */
	seats: SeatView[];
}

/** The ring whose cap is in force: ring 1 in the warm-up, the next ring once its swap has run. */
export function capRing(pub: SqPublic): number {
	if (pub.clock.phase === 'warmup' || pub.ring < 1) return 1;
	if (pub.clock.phase === 'swap') return Math.min(pub.rings, pub.ring + 1);
	return Math.min(pub.rings, pub.ring);
}

export function gauge(pub: SqPublic): GaugeRung[] {
	const now = capRing(pub);
	const over = pub.clock.phase === 'over';
	const top = pub.caps[0] || CAPS[0];
	return pub.caps.map((bytes, i) => {
		const ring = i + 1;
		const state: RungState = ring < now ? 'past' : ring === now ? 'now' : ring === now + 1 && !over && pub.clock.phase !== 'warmup' ? 'next' : 'later';
		return {
			ring,
			bytes,
			state,
			radius: Math.sqrt(bytes / top),
			seats: pub.seats.filter((s) => s.zone !== 'out' && s.rung === ring)
		};
	});
}

/** Live seats with no model at all. */
export const darkSeats = (pub: SqPublic): SeatView[] => pub.seats.filter((s) => s.zone !== 'out' && (s.dark || s.rung === 0));

// --- The race ---

export interface RaceRow {
	seat: SeatView;
	rank: number;
	zone: Zone;
	/** The board's change over the last 60 steps. */
	delta: number | null;
	/** The bar, as shares of the bar's width: from the zero axis to the score. */
	bar: { from: number; to: number };
	/** True for the last row above the cut line. */
	lastSafe: boolean;
}

export interface Race {
	live: RaceRow[];
	out: RaceRow[];
	/** Where the zero axis and the cut line sit on the bars, as shares; null when not drawn. */
	zeroAt: number;
	lineAt: number | null;
	line: number | null;
	/** How many live rows sit above the line; null when nobody is cut this ring. */
	cutAfter: number | null;
	cuts: number;
}

export function race(pub: SqPublic): Race {
	const delta = new Map(pub.board.map((r) => [r.seat_id, r.delta]));
	const order = new Map(pub.board.map((r, i) => [r.seat_id, i]));
	const sorted = [...pub.seats].sort((a, b) => (order.get(a.seat_id) ?? a.rank + 100) - (order.get(b.seat_id) ?? b.rank + 100));
	const over = pub.clock.phase === 'over';
	const liveSeats = over ? sorted : sorted.filter((s) => s.zone !== 'out');
	const scores = liveSeats.filter((s) => s.zone !== 'out').map((s) => s.score);
	const line = pub.clock.phase === 'ring' || pub.clock.phase === 'warmup' ? pub.cut.line : null;
	const lo = Math.min(0, ...scores, line ?? 0);
	const hi = Math.max(0, ...scores, line ?? 0);
	const span = hi - lo || 1;
	const at = (v: number) => (v - lo) / span;
	const zeroAt = at(0);
	const cutting = pub.cut.count > 0 && pub.clock.phase !== 'over' && pub.clock.phase !== 'cut' && pub.clock.phase !== 'swap';
	const cutAfter = cutting ? Math.max(0, Math.min(liveSeats.length, pub.cut.survivors)) : null;
	const row = (s: SeatView, i: number): RaceRow => ({
		seat: s,
		rank: s.rank,
		zone: s.zone,
		delta: delta.get(s.seat_id) ?? null,
		bar: s.zone === 'out' ? { from: zeroAt, to: zeroAt } : { from: Math.min(zeroAt, at(s.score)), to: Math.max(zeroAt, at(s.score)) },
		lastSafe: cutAfter != null && i === cutAfter - 1
	});
	return {
		live: liveSeats.map(row),
		out: over ? [] : sorted.filter((s) => s.zone === 'out').map((s) => row(s, -1)),
		zeroAt,
		lineAt: line == null ? null : at(line),
		line,
		cutAfter,
		cuts: pub.cut.count
	};
}

/** Seats that crossed into danger in the last fifth of a ring: before → after. A seat counts once
 *  per ring. */
export function intoTheRed(before: Map<string, Zone>, pub: SqPublic): SeatView[] {
	if (pub.clock.phase !== 'ring' || pub.cut.count === 0) return [];
	if (pub.step / Math.max(1, pub.steps_per_ring) < 0.8) return [];
	return pub.seats.filter((s) => s.zone === 'danger' && (before.get(s.seat_id) === 'safe' || before.get(s.seat_id) === 'line'));
}

// --- Series ---

/** The `mark` series: `[t_ms, mark, fair]`. */
export function markPoints(series: Record<string, Json[]>): { t: number; mark: number; fair: number }[] {
	const out: { t: number; mark: number; fair: number }[] = [];
	for (const p of series.mark ?? []) {
		if (Array.isArray(p) && typeof p[0] === 'number' && typeof p[1] === 'number') out.push({ t: p[0], mark: p[1], fair: num(p[2], p[1]) });
	}
	return out;
}

export interface RingBand {
	ring: number;
	from: number;
	to: number;
	/** Still being played. */
	open: boolean;
}

/** Each ring's span on the show clock, from the `scores` series (`[t_ms, ring, …]`): from its first
 *  point to its last. The ring in play runs to `now`. */
export function ringBands(series: Record<string, Json[]>, now: number, playing: boolean): RingBand[] {
	const bands = new Map<number, RingBand>();
	for (const p of series.scores ?? []) {
		if (!Array.isArray(p) || typeof p[0] !== 'number' || typeof p[1] !== 'number' || p[1] < 1) continue;
		const b = bands.get(p[1]);
		if (b) b.to = Math.max(b.to, p[0]);
		else bands.set(p[1], { ring: p[1], from: p[0], to: p[0], open: false });
	}
	const list = [...bands.values()].sort((a, b) => a.ring - b.ring);
	const last = list.at(-1);
	if (last && playing) {
		last.to = Math.max(last.to, now);
		last.open = true;
	}
	return list;
}

export interface ScoreLine {
	seat_id: string;
	points: [number, number][];
	/** Cut: the line ends in a cross at its last point. */
	cut: boolean;
}

/** One line per seat from the `scores` series: `[t_ms, ring, score_0, …]` in seat order, null
 *  once cut. */
export function scoreLines(series: Record<string, Json[]>, seatIds: string[]): ScoreLine[] {
	const lines = seatIds.map((id) => ({ seat_id: id, points: [] as [number, number][], cut: false }));
	for (const p of series.scores ?? []) {
		if (!Array.isArray(p) || typeof p[0] !== 'number') continue;
		for (let i = 0; i < lines.length; i++) {
			const v = p[i + 2];
			if (typeof v === 'number') lines[i].points.push([p[0], v]);
			else if (v === null && lines[i].points.length) lines[i].cut = true;
		}
	}
	return lines;
}

export interface MarketFlag {
	x: number;
	/** 0, 1 or 2: which row of chips, so flags close together do not overlap. */
	level: number;
	kind: MarketKind;
	/** "+2.1 %"; empty for a drift. */
	size: string;
	up: boolean;
	decoy: boolean;
	text: string;
}

/** A flag per market event on the chart. */
export function marketFlags(events: DocEvent[]): MarketFlag[] {
	const out: MarketFlag[] = [];
	for (const e of events) {
		if (e.kind !== 'market') continue;
		const d = obj(e.data);
		const sign = num(d.sign, 1);
		const pct = num(d.size_pct);
		out.push({
			x: e.at_ms,
			level: 0,
			kind: marketKind(d.kind),
			size: pct ? `${sign < 0 ? '−' : '+'}${Math.abs(pct).toFixed(1)} %` : '',
			up: sign >= 0,
			decoy: d.decoy === true,
			text: e.text
		});
	}
	return out;
}

/** Rows for flags whose chips would touch: a flag closer than `gap` (in x units) to the last one
 *  on a row goes to the next row. */
export function stackFlags(flags: MarketFlag[], gap: number, rows = 3): MarketFlag[] {
	const last: number[] = Array(rows).fill(-Infinity);
	return flags.map((f) => {
		let level = last.findIndex((x) => f.x - x >= gap);
		if (level < 0) level = last.indexOf(Math.min(...last));
		last[level] = f.x;
		return { ...f, level };
	});
}

/** Every seat trade of the stage, from the `trades` series: `[at_ms, seat_id, side, price, size]`.
 *  Empty for a match recorded before the series existed; the page then falls back to the tape. */
export function tradePoints(series: Record<string, Json[]>): TapeRow[] {
	const out: TapeRow[] = [];
	for (const p of series.trades ?? []) {
		if (!Array.isArray(p) || typeof p[1] !== 'string') continue;
		out.push({ at_ms: num(p[0]), seat_id: p[1], side: p[2] === 'sell' ? 'sell' : 'buy', price: num(p[3]), size: num(p[4]) });
	}
	return out;
}

/** The trades seen so far, without repeats: the tape is the last 30 and is resent whole. */
export function mergeTape(seen: TapeRow[], tape: TapeRow[], max = 4000): TapeRow[] {
	const key = (t: TapeRow) => `${t.at_ms}|${t.seat_id}|${t.side}|${t.price}|${t.size}`;
	const have = new Set(seen.map(key));
	const fresh = [...tape].reverse().filter((t) => !have.has(key(t)));
	if (!fresh.length) return seen;
	const all = [...seen, ...fresh];
	return all.length > max ? all.slice(all.length - max) : all;
}

/** Points thinned to about `n`, keeping each bucket's first, last, highest and lowest so spikes
 *  survive. */
export function thin<T>(points: T[], n: number, y: (p: T) => number): T[] {
	if (points.length <= n * 2) return points;
	const size = Math.ceil(points.length / n);
	const out: T[] = [];
	for (let i = 0; i < points.length; i += size) {
		const bucket = points.slice(i, i + size);
		let lo = bucket[0];
		let hi = bucket[0];
		for (const p of bucket) {
			if (y(p) < y(lo)) lo = p;
			if (y(p) > y(hi)) hi = p;
		}
		const keep = new Set([bucket[0], lo, hi, bucket[bucket.length - 1]]);
		for (const p of bucket) if (keep.has(p)) out.push(p);
	}
	return out;
}

// --- The crowd's pool ---

export interface PoolRow {
	seat: SeatView;
	stake: number;
	/** Of the pool. */
	share: number;
	/** What a chip on this seat pays back if it is cut: pool / stakes on it. */
	odds: number | null;
}

/** Every live seat, the most backed first; seats nobody backs last, worst score first. */
export function poolRows(crowd: CrowdView, seats: SeatView[]): PoolRow[] {
	const pool = crowd.pool + 0;
	return seats
		.filter((s) => s.zone !== 'out')
		.map((s) => {
			const stake = crowd.stakes[s.seat_id] ?? 0;
			return { seat: s, stake, share: pool > 0 ? stake / pool : 0, odds: stake > 0 ? pool / stake : null };
		})
		.sort((a, b) => b.stake - a.stake || a.seat.score - b.seat.score);
}

/** The last ring's payout, from the events: "640 paid to 5 who called Echo fader." */
export function lastPayout(events: DocEvent[]): { ring: number; text: string } | null {
	const e = events.findLast((x) => x.kind === 'bets_paid');
	return e ? { ring: num(obj(e.data).ring), text: e.text } : null;
}

/** Why a bet cannot go in right now, in plain words, or null when it can. */
export function betProblem(me: SpectatorMine, pub: SqPublic, seatId: string | null, stake: number): string | null {
	if (pub.clock.phase === 'over') return 'The match has finished.';
	if (pub.clock.phase !== 'ring') return 'Bets open at the start of the next ring.';
	if (pub.cut.count === 0) return `Nobody is cut in ring ${pub.ring}, so there is nothing to bet on.`;
	if (!pub.crowd.open) return 'Bets for this ring have closed. They open again when the next ring starts.';
	if (!seatId) return 'Pick the seat you think is cut next.';
	const seat = pub.seats.find((s) => s.seat_id === seatId);
	if (!seat) return 'That seat is not playing.';
	if (seat.zone === 'out') return `${seat.name} is already out.`;
	if (!Number.isInteger(stake) || stake < 1) return 'Stake a whole number of chips, at least one.';
	if (stake > me.balance) return `You have ${chips(me.balance)} crowd chips.`;
	return null;
}

const REFUSALS: Record<string, string> = {
	betting_closed: 'Bets for this ring have closed. They open again when the next ring starts.',
	no_cut_this_ring: 'Nobody is cut this ring, so there is nothing to bet on.',
	unknown_seat: 'That seat is not playing.',
	seat_out: 'That seat is already out.',
	bad_stake: 'Stake a whole number of chips, at least one.',
	insufficient: 'You do not have that many crowd chips.',
	drop_closed: 'The drop window has closed for this ring.',
	already_dropped: 'You have already dropped this ring.',
	no_smaller_rung: 'Your next ring would run the same file you are running: there is nothing smaller to drop to.',
	bad_step: 'That step is outside the drop window.',
	not_in_ring: 'No ring is being played right now.',
	bad_text: 'Write a ruling of 1 to 280 characters.'
};

/** A refusal from the game ("conflict: betting_closed: Bets are…") in plain words. */
export function refusalWords(message: string): string {
	const m = /([a-z_]+):\s*(.*)$/s.exec(message.replace(/^\s*[A-Za-z ]+:\s*(?=[a-z_]+:)/, ''));
	if (!m) return message;
	const base = REFUSALS[m[1]];
	if (!base) return message;
	const detail = m[2].trim();
	if (m[1] === 'insufficient' && detail) return `${base} ${detail.replace(/\.?$/, '.')}`;
	if (m[1] === 'drop_closed' && detail) return `${detail.replace(/\.?$/, '.')}`;
	return base;
}

// --- The player's drop ---

export interface DropPreview {
	/** Why Drop now would be refused, or null when it would go through. */
	why: string | null;
	ring: number;
	fromRung: number;
	toRung: number | null;
	fromBytes: number;
	toBytes: number | null;
	mult: number;
	closesInMs: number | null;
	/** Steps of this ring the smaller model would play. */
	stepsLeft: number;
	margin: number | null;
}

/** The slot a ring runs, from the ladder's `resolved` ("r5"), or null when dark. */
const slotOf = (r: LadderRung | undefined): number | null => {
	const m = /^r(\d)$/.exec(r?.resolved ?? '');
	return m ? Number(m[1]) : null;
};

export function dropPreview(pub: SqPublic, seat: SeatView | null, mine: SeatMine | null): DropPreview {
	const ring = pub.ring;
	const fromRung = seat?.rung ?? 0;
	const nextSlot = slotOf(mine?.ladder.find((r) => r.ring === ring + 1));
	const toBytes = nextSlot != null ? (mine?.ladder.find((r) => r.ring === nextSlot)?.bytes ?? null) : null;
	const base = {
		ring,
		fromRung,
		toRung: nextSlot,
		fromBytes: seat?.rung_bytes ?? 0,
		toBytes,
		mult: pub.drop.mult,
		closesInMs: pub.drop.open ? pub.drop.closes_in_ms : null,
		stepsLeft: Math.max(0, pub.steps_per_ring - pub.step - 1),
		margin: seat?.margin ?? null
	};
	let why: string | null = null;
	if (!seat) why = 'You are not playing in this match.';
	else if (seat.zone === 'out' || seat.zone === 'winner') why = seat.zone === 'out' ? 'You are out.' : 'The match is won.';
	else if (pub.clock.phase !== 'ring') why = pub.clock.phase === 'over' ? 'The match has finished.' : 'You can drop once the next ring starts.';
	else if (ring >= pub.rings) why = 'Nobody drops in the last ring: there is no smaller rung.';
	else if (!pub.drop.open) why = 'The drop window has closed for this ring. It opens again at the start of the next.';
	else if (seat.dropped) why = 'You have already dropped this ring.';
	else if (nextSlot == null || nextSlot === fromRung) why = `Ring ${ring + 1} would run the file you are running: there is nothing smaller to drop to.`;
	return { ...base, why };
}

// --- Moments: what gets a full-width banner ---

export interface MomentCtx {
	seatName: (id: string | null) => string;
	/** A rung's size for a seat, when known. */
	bytesOf: (seatId: string, rung: number) => number | null;
	caps: readonly number[];
	/** What a drop multiplies the rest of the ring by, from the document. */
	mult?: number;
}

const sizeOf = (ctx: MomentCtx, seatId: string, rung: number): string => {
	const b = ctx.bytesOf(seatId, rung);
	if (b != null && b > 0) return kib(b);
	const cap = ctx.caps[rung - 1];
	return cap ? `≤ ${kib(cap)}` : `rung ${rung}`;
};

/** A banner for one event, or null. The cut and the swap have their own curtains (the phases
 *  last long enough to read them), so they are not banners. */
export function sqMoment(e: DocEvent, ctx: MomentCtx): Moment | null {
	const d = obj(e.data);
	const id = `sq-${e.id}`;
	const who = ctx.seatName(e.seat_id ?? (str(d.seat_id) || null));
	switch (e.kind) {
		case 'stage_started':
			return { id, kind: 'stage', title: 'The Squeeze', subtitle: e.text, seatId: null, ms: 2800 };
		case 'ring_started': {
			const ring = num(d.ring);
			if (ring !== 1) return null;
			const cuts = num(d.cuts);
			return { id, kind: 'level', title: `Ring 1 · ${kib(num(d.cap, CAPS[0]))}`, subtitle: `${goesWords(cuts)} at the end of the ring. Drops are open.`, seatId: null, ms: 2600 };
		}
		case 'dropped': {
			const seat = str(d.seat_id, e.seat_id ?? '');
			// The event names both sizes; one recorded before it did falls back to what the page has seen.
			const from = num(d.from_bytes) > 0 ? kib(num(d.from_bytes)) : sizeOf(ctx, seat, num(d.from_rung));
			const to = num(d.bytes) > 0 ? kib(num(d.bytes)) : sizeOf(ctx, seat, num(d.to_rung));
			const margin = numOrNull(d.margin);
			const where = margin == null ? 'nobody is cut this ring' : margin >= 0 ? `${credits(margin)} above the line` : `${credits(-margin)} below the line`;
			const how = d.by === 'rule' ? ' · by its rule' : d.by === 'organizer' ? ' · by the organizer' : '';
			return { id, kind: 'think', title: `Drop · ${from} → ${to}`, subtitle: `${who} · ${multText(ctx.mult ?? 1.3)} from here · ${where}${how}`, seatId: seat || null, ms: 2600 };
		}
		case 'model_fault': {
			const st = str(d.status);
			return { id, kind: 'info', title: st === 'load_failed' ? 'Model would not load' : 'Model fault', subtitle: e.text, seatId: e.seat_id, ms: 2600 };
		}
		case 'eliminated':
			return d.cause === 'disqualified' ? { id, kind: 'eliminated', title: 'Disqualified', subtitle: e.text, seatId: e.seat_id, ms: 2800 } : null;
		case 'ruling':
			return { id, kind: 'ruling', title: 'Ruling', subtitle: e.text, seatId: e.seat_id, ms: 2600 };
		case 'stage_ended': {
			const w = str(d.winner);
			if (!w) return null;
			const bytes = numOrNull(d.rung_bytes);
			return {
				id,
				kind: 'winner',
				title: 'Winner',
				subtitle: `${ctx.seatName(w)} wins on a ${bytes ? kib(bytes) : '2 KiB'} model · ${signedCredits(num(d.score))}`,
				seatId: w,
				ms: 5200
			};
		}
		default:
			return null;
	}
}

/** Moments among `events` newer than `afterId`, at most `max` (a seek or reconnect does not replay
 *  history). Drops in one burst (several rules firing together) keep only the first two. */
export function sqMoments(events: DocEvent[], afterId: number, ctx: MomentCtx, max = 3): Moment[] {
	const out: Moment[] = [];
	let dropsAt = -1;
	let drops = 0;
	for (const e of events) {
		if (e.id <= afterId) continue;
		if (e.kind === 'dropped') {
			if (e.at_ms - dropsAt > 1500) drops = 0;
			dropsAt = e.at_ms;
			drops += 1;
			if (drops > 2) continue;
		}
		const m = sqMoment(e, ctx);
		if (m) out.push(m);
	}
	return out.length > max ? out.slice(out.length - max) : out;
}

/** The moment for a seat that went into the red late in a ring. */
export function redMoment(seat: SeatView, pub: SqPublic, n: number): Moment {
	const line = pub.cut.line;
	return {
		id: `red-${pub.ring}-${seat.seat_id}-${n}`,
		kind: 'level',
		title: 'Into the red',
		subtitle: `${seat.name} falls below the line in ring ${pub.ring}${line != null ? ` · ${signedCredits(seat.score)} against ${signedCredits(line)}` : ''}`,
		seatId: seat.seat_id,
		ms: 2400
	};
}

// --- The cut and the swap curtains ---

export interface CutRow {
	seat_id: string;
	name: string;
	score: number;
	cut: boolean;
}

/** The ring-end scores, best first, with the cut seats marked. */
export function cutRows(cut: CutView, seatName: (id: string) => string): CutRow[] {
	const ids = new Set(cut.seat_ids);
	return Object.entries(cut.scores)
		.map(([seat_id, score]) => ({ seat_id, name: seatName(seat_id), score, cut: ids.has(seat_id) }))
		.sort((a, b) => b.score - a.score);
}

// --- The organizer's schedule ---

/** A scheduled market structure in words: "Echo +2.2 % · echoes", "Whisper decoy", "Drift −8 bp". */
export function scheduleWords(item: { kind: string; detail: Record<string, unknown> }): string {
	const d = item.detail;
	const pct = (f: unknown) => {
		const v = num(f) * 100;
		return `${v < 0 ? '−' : '+'}${Math.abs(v).toFixed(1)} %`;
	};
	if (item.kind === 'drift') {
		const bp = num(d.drift) * 10_000;
		return bp === 0 ? 'Drift: flat' : `Drift: ${bp < 0 ? '−' : '+'}${Math.abs(bp).toFixed(0)} bp a step`;
	}
	if (item.kind === 'echo') return `Echo ${pct(d.fraction)}${d.decoy ? ' · decoy' : d.echo ? ' · echoes' : ' · no echo'}`;
	if (item.kind === 'whisper') return `Whisper ${num(d.sign) < 0 ? 'selling' : 'buying'}${d.decoy ? ' · decoy' : ` · ${pct(d.fraction)}`}`;
	return item.kind;
}

// --- The lobby ---

/** The house ladders' file sizes by ring, as the training kit wrote them
 *  (crates/botshot-games/src/the_squeeze/house/manifest.json). Entries are not public before the
 *  end, so the lobby shows a house seat's sizes from here. */
export const HOUSE_LADDERS: Record<string, number[]> = {
	trend: [117891, 58922, 29490, 14719, 7331, 3583, 1815],
	echo: [117890, 58921, 29489, 14718, 7330, 3582, 1814],
	whisper: [117893, 58924, 29388, 14721, 7333, 3585, 1817],
	full: [117890, 58921, 29489, 14718, 7330, 3582, 1814],
	scalper: [117893, 58924, 29388, 14721, 7333, 3585, 1817]
};
export const HOUSE_LADDER_OF: Record<string, string> = {
	trend_rider: 'trend',
	echo_fader: 'echo',
	whisper_reader: 'whisper',
	full_stack: 'full',
	early_dropper: 'full',
	scalper: 'scalper'
};

/** A seat's ladder sizes by ring (null for an empty slot), from its entry or its house ladder. */
export function ladderSizes(entry: Pick<ModuleEntry, 'house_id' | 'files'> | null | undefined): (number | null)[] | null {
	if (!entry) return null;
	if (entry.house_id) {
		const ladder = HOUSE_LADDERS[HOUSE_LADDER_OF[entry.house_id] ?? ''];
		return ladder ? [...ladder] : null;
	}
	return Array.from({ length: RINGS }, (_, i) => entry.files.find((f) => f.slot === `r${i + 1}`)?.bytes ?? null);
}

/** How long a match runs: the warm-up, seven rings, the cuts and six swaps. */
export function matchLengthMs(settings: SqSettings): number {
	return 20 * settings.step_ms + RINGS * (settings.ring_ms + settings.cut_ms) + (RINGS - 1) * settings.swap_ms;
}

/** How many ring `ring` cuts with `live` seats: floor((s − 1) / (8 − r)), ring 7 all but one. */
export function cutsFor(ring: number, live: number): number {
	if (live <= 1) return 0;
	return ring >= RINGS ? live - 1 : Math.floor((live - 1) / (8 - ring));
}

/** How many are cut at each ring's end with `seats` seats: floor((s − 1) / (8 − r)), ring 7 all
 *  but one. */
export function cutsPlan(seats: number): number[] {
	const out: number[] = [];
	let s = seats;
	for (let r = 1; r <= RINGS; r++) {
		const k = cutsFor(r, s);
		out.push(k);
		s -= k;
	}
	return out;
}

// --- The entry ---

export type SlotState = 'ok' | 'failed' | 'empty' | 'missing' | 'pending';

export interface SlotRow {
	slot: string;
	ring: number;
	cap: number;
	label: string;
	required: boolean;
	file: { filename: string; bytes: number; digest: string } | null;
	state: SlotState;
	/** The check's words for this slot, without the slot name. */
	message: string;
	/** For an empty or failing slot: the ring whose model runs instead, or null when none does. */
	fallback: number | null;
}

/** Each slot's line from the check's detail: "r3: not_a_model: …", "r1: 117890 bytes · 12 µs". */
export function checkLines(detail: string | null | undefined): Map<string, string> {
	const out = new Map<string, string>();
	for (const line of (detail ?? '').split('\n')) {
		const m = /^(r\d):\s*(.*)$/.exec(line.trim());
		if (m) out.set(m[1], m[2]);
	}
	return out;
}

const FAIL = /^(over_cap|not_a_model|slow|missing_r7)\b/;

export function slotRows(spec: EntrySpec, entry: ModuleEntry | null): SlotRow[] {
	const lines = checkLines(entry?.house_id ? null : entry?.check.detail);
	const pending = entry?.check.status === 'pending';
	const rows: SlotRow[] = spec.files.map((f, i) => {
		const ring = Number(/^r(\d)$/.exec(f.slot)?.[1] ?? i + 1);
		const file = entry?.files.find((x) => x.slot === f.slot) ?? null;
		const line = lines.get(f.slot) ?? '';
		let state: SlotState;
		if (!file) state = f.required ? 'missing' : 'empty';
		else if (pending && !line) state = 'pending';
		else if (FAIL.test(line)) state = 'failed';
		else state = 'ok';
		return {
			slot: f.slot,
			ring,
			cap: f.max_bytes,
			label: f.label,
			required: f.required,
			file: file ? { filename: file.filename, bytes: file.bytes, digest: file.digest } : null,
			state,
			message: line.replace(/^empty\s*/, ''),
			fallback: null
		};
	});
	// The nearest smaller rung that would load runs instead; never a larger one.
	for (let i = 0; i < rows.length; i++) {
		if (rows[i].state === 'ok' || rows[i].state === 'pending') continue;
		const next = rows.slice(i + 1).find((r) => r.state === 'ok' || r.state === 'pending');
		rows[i].fallback = next?.ring ?? null;
	}
	return rows;
}

/** The auto-drop rule in plain words. */
export function autoDropWords(rule: string, margin: number, after: number): string {
	const when = after > 0 ? ` once ${Math.round(after * 100)} % of the ring has run` : '';
	if (rule === 'always') return `Drops a rung every ring${when}, whatever the score.`;
	if (rule === 'when_safe') return `Drops a rung${when} when ${credits(margin)} or more above the cut line, or when nobody is cut.`;
	return 'Never drops on its own: only when you press Drop now.';
}

// --- The finish and the results ---

/** The last stage that counted, or null. */
export function finalResult(results: ModuleStageResult[] | null | undefined): ModuleStageResult | null {
	return [...(results ?? [])].reverse().find((r) => !r.voided) ?? null;
}

export function readDetail(detail: Json): ResultDetail {
	const d = obj(detail);
	const dq = d.disqualified == null ? null : obj(d.disqualified);
	return {
		score: num(d.score),
		equity: num(d.equity),
		cut_ring: numOrNull(d.cut_ring),
		disqualified: dq ? { ring: num(dq.ring), reason: str(dq.reason) } : null,
		drops: arr(d.drops).map((v) => {
			const x = obj(v);
			return { ring: num(x.ring), by: dropBy(x.by), post: num(x.post) };
		}),
		volume: num(d.volume),
		max_micros: num(d.max_micros),
		rings: arr(d.rings).map((v): RingDetail => {
			const r = obj(v);
			return {
				ring: num(r.ring),
				rung: numOrNull(r.rung),
				bytes: num(r.bytes),
				digest: str(r.digest),
				pre: num(r.pre),
				post: num(r.post),
				mult: num(r.mult, 1),
				ring_score: num(r.ring_score),
				idle_paid: num(r.idle_paid),
				fees: num(r.fees),
				faults: faults(r.faults)
			};
		})
	};
}

export function readSummary(summary: Json): ResultSummary {
	const s = obj(summary);
	const d = obj(s.drops);
	const m = obj(s.market);
	const c = obj(s.crowd);
	const w = s.winner == null ? null : obj(s.winner);
	return {
		seats: num(s.seats),
		cuts_per_ring: arr(s.cuts_per_ring).map((x) => num(x)),
		drops: { count: num(d.count), by_rule: num(d.by_rule), by_seat: num(d.by_seat), by_organizer: num(d.by_organizer), paid_off: num(d.paid_off) },
		market: { echoes: num(m.echoes), whispers: num(m.whispers), decoys: num(m.decoys) },
		crowd: { bettors: num(c.bettors), staked: num(c.staked), paid_out: num(c.paid_out) },
		winner: w && typeof w.seat_id === 'string' ? { seat_id: w.seat_id, rung_bytes: num(w.rung_bytes) } : null,
		ledger_ok: s.ledger_ok !== false
	};
}

/** The exchange's step count now: 240 unseen settling steps and the 20 of the warm-up come first,
 *  then each ring's steps. Assumes no ring was ended early. */
export function exchangeStep(pub: SqPublic): number {
	const before = 240 + 20;
	if (pub.ring < 1) return before;
	return before + (pub.ring - 1) * pub.steps_per_ring + pub.step;
}

/** How long until a scheduled step, on the show clock; null once past. */
export function scheduleInMs(pub: SqPublic, settings: SqSettings, step: number): number | null {
	const d = step - exchangeStep(pub);
	return d < 0 ? null : d * settings.step_ms;
}
