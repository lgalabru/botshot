// Paper Trail's document read into typed shapes with safe defaults, and the pure functions that
// turn it into what the components draw: the room, the readers' board, the market, the tape, the
// moments, the trading phone, the insider's danger, the player's file and the results. No Svelte
// here, so all of it is unit-tested.
//
// Every number that is a rule (the line, the hold, the jumps, the caps, the taps) comes from the
// document or the match settings. Only words for the screen live here.

import type { DocEvent, Json, ModuleEntry, ModuleStageResult, Settings } from '../../api/types.ts';
import type {
	AdminInsider,
	BoardRow,
	Company,
	Crowd,
	Danger,
	Heat,
	HotCell,
	InsiderMine,
	MenuItem,
	Outcome,
	Phase,
	Position,
	PtAdmin,
	PtPublic,
	PtSettings,
	ResultDetail,
	ResultSummary,
	RevealView,
	SeatMine,
	SeatStatus,
	SeatView,
	SpectatorMine,
	TapeRow
} from './types.ts';

// --- Reading ---

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (v != null && typeof v === 'object' && !Array.isArray(v) ? (v as Obj) : {});
const arr = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
const num = (v: unknown, d = 0): number => (typeof v === 'number' && Number.isFinite(v) ? v : d);
const numOrNull = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null);
const str = (v: unknown, d = ''): string => (typeof v === 'string' ? v : d);
const nums = (v: unknown): number[] => arr(v).map((x) => num(x));
const numMap = (v: unknown): Record<string, number> => {
	const out: Record<string, number> = {};
	for (const [k, x] of Object.entries(obj(v))) if (typeof x === 'number' && Number.isFinite(x)) out[k] = x;
	return out;
};

export const OUTCOMES: readonly Outcome[] = ['none', 'ipo_filing', 'product_launch', 'earnings_beat', 'earnings_miss', 'merger', 'recall'];
const PHASES: readonly Phase[] = ['warmup', 'trading', 'reveal', 'break', 'over'];
const STATUSES: readonly SeatStatus[] = ['ok', 'late', 'invalid', 'failed', 'dark', 'out'];
const phase = (v: unknown): Phase => (PHASES.includes(v as Phase) ? (v as Phase) : 'warmup');
const outcome = (v: unknown): Outcome => (OUTCOMES.includes(v as Outcome) ? (v as Outcome) : 'none');
const pair = (v: unknown): [number, number] => {
	const a = nums(v);
	return [a[0] ?? 0, a[1] ?? 0];
};
const heat = (v: unknown): Heat => arr(v).map((row) => nums(row));

function readSeat(v: unknown): SeatView | null {
	const s = obj(v);
	if (typeof s.seat_id !== 'string') return null;
	const f = obj(s.faults);
	return {
		seat_id: s.seat_id,
		name: str(s.name, s.seat_id),
		entry: str(s.entry),
		digest: str(s.digest),
		bytes: num(s.bytes),
		heat: heat(s.heat),
		file: str(s.file),
		status: STATUSES.includes(s.status as SeatStatus) ? (s.status as SeatStatus) : 'ok',
		faults: { late: num(f.late), invalid: num(f.invalid), failed: num(f.failed) },
		score: num(s.score),
		round_scores: nums(s.round_scores),
		false_alarms: numOrNull(s.false_alarms),
		busts_joined: numOrNull(s.busts_joined)
	};
}

function readCompany(v: unknown, i: number): Company {
	const c = obj(v);
	const st = c.story == null ? null : obj(c.story);
	return {
		ticker: str(c.ticker, `#${i + 1}`),
		name: str(c.name),
		price: num(c.price),
		open: num(c.open),
		change_pct: num(c.change_pct),
		volume: num(c.volume),
		story: st ? { event: outcome(st.event), jump_pct: num(st.jump_pct), at_ms: num(st.at_ms) } : null
	};
}

function readTapeRow(v: unknown): TapeRow | null {
	const t = obj(v);
	if (typeof t.id !== 'number') return null;
	return {
		id: t.id,
		at_ms: num(t.at_ms),
		kind: t.kind === 'fill' ? 'fill' : 'order',
		company: num(t.company),
		side: t.side === 'sell' ? 'sell' : 'buy',
		price: num(t.price),
		size: num(t.size),
		trader: str(t.trader),
		counter: typeof t.counter === 'string' ? t.counter : null,
		filled: numOrNull(t.filled)
	};
}

function readCrowd(v: unknown): Crowd {
	const c = obj(v);
	return {
		real: num(c.real),
		real_active: num(c.real_active),
		backfill: num(c.backfill),
		pot: num(c.pot),
		people: arr(c.people).map((p, i) => {
			const x = obj(p);
			return { rank: num(x.rank, i + 1), name: str(x.name), equity: num(x.equity), profit: num(x.profit) };
		})
	};
}

function readReveal(v: unknown): RevealView | null {
	const r = obj(v);
	if (typeof r.round !== 'number') return null;
	const pot = obj(r.pot_paid);
	return {
		round: r.round,
		outcomes: arr(r.outcomes).map(outcome),
		jumps: nums(r.jumps),
		fair_end: nums(r.fair_end),
		closes: nums(r.closes),
		insiders: arr(r.insiders).map((x) => {
			const i = obj(x);
			return {
				slot: num(i.slot),
				trader: str(i.trader),
				kind: i.kind === 'person' ? 'person' : 'backfill',
				company: num(i.company),
				event: outcome(i.event),
				by: i.by === 'person' || i.by === 'auto' ? i.by : 'backfill',
				profit: num(i.profit),
				busted: i.busted === true,
				forfeit: num(i.forfeit)
			};
		}),
		scores: numMap(r.scores),
		pot_paid: { each: num(pot.each), to: num(pot.to) }
	};
}

export function readPublic(pub: Json): PtPublic {
	const p = obj(pub);
	const c = obj(p.clock);
	const ins = obj(p.insiders);
	const sizes = nums(p.sizes).filter((x) => x > 0);
	return {
		clock: { phase: phase(c.phase), label: str(c.label), ends_in_ms: numOrNull(c.ends_in_ms), stage_ends_in_ms: numOrNull(c.stage_ends_in_ms) },
		board: arr(p.board)
			.map((v, i): BoardRow | null => {
				const r = obj(v);
				if (typeof r.seat_id !== 'string') return null;
				const status = r.status === 'out' || r.status === 'winner' ? r.status : 'in';
				return { seat_id: r.seat_id, rank: num(r.rank, i + 1), value: num(r.value), label: str(r.label), delta: numOrNull(r.delta), status };
			})
			.filter((r) => r != null),
		round: num(p.round),
		rounds: num(p.rounds, 1),
		prior: pair(p.prior),
		menu: arr(p.menu)
			.map((v): MenuItem | null => {
				const m = obj(v);
				const e = outcome(m.event);
				return e === 'none' ? null : { event: e, label: str(m.label, e), jump_pct: num(m.jump_pct) };
			})
			.filter((m) => m != null),
		companies: arr(p.companies).map(readCompany),
		insiders: { count: num(ins.count), chosen: num(ins.chosen), busted: num(ins.busted) },
		threshold: num(p.threshold, 1),
		hold_ms: num(p.hold_ms),
		pooled: heat(p.pooled),
		hot: arr(p.hot).map((v): HotCell => {
			const h = obj(v);
			return { company: num(h.company), outcome: num(h.outcome), pooled: num(h.pooled), over_ms: num(h.over_ms) };
		}),
		seats: arr(p.seats)
			.map(readSeat)
			.filter((s) => s != null),
		tape: arr(p.tape)
			.map(readTapeRow)
			.filter((t) => t != null),
		crowd: readCrowd(p.crowd),
		reveal: readReveal(p.reveal),
		sizes: sizes.length ? sizes : null
	};
}

function readDanger(v: unknown): Danger | null {
	if (v == null) return null;
	const d = obj(v);
	return { pooled: num(d.pooled), threshold: num(d.threshold, 1), over_ms: num(d.over_ms), bust_in_ms: numOrNull(d.bust_in_ms), by_seat: numMap(d.by_seat) };
}

function readInsider(v: unknown): InsiderMine | null {
	if (v == null) return null;
	const i = obj(v);
	const ch = i.choice == null ? null : obj(i.choice);
	return {
		round: num(i.round),
		slot: num(i.slot),
		shortlist: pair(i.shortlist),
		choose_ends_in_ms: numOrNull(i.choose_ends_in_ms),
		choice: ch
			? { company: num(ch.company), event: outcome(ch.event), jump_pct: num(ch.jump_pct), by: ch.by === 'auto' ? 'auto' : 'person', commitment: str(ch.commitment) }
			: null,
		danger: readDanger(i.danger),
		round_pnl: num(i.round_pnl),
		at_risk: num(i.at_risk),
		busted: i.busted === true,
		forfeit: numOrNull(i.forfeit)
	};
}

/** A spectator's or a seat's own part, or null for anyone else. */
export function readMine(mine: Json | null): SpectatorMine | SeatMine | null {
	const m = obj(mine);
	if (typeof m.spectator_id === 'string') {
		return {
			kind: 'spectator',
			spectator_id: m.spectator_id,
			name: str(m.name, m.spectator_id),
			trader: str(m.trader),
			cash: num(m.cash),
			equity: num(m.equity),
			profit: num(m.profit),
			rank: num(m.rank),
			positions: arr(m.positions).map((v): Position => {
				const p = obj(v);
				return { company: num(p.company), size: num(p.size), avg_price: numOrNull(p.avg_price), pnl: num(p.pnl) };
			}),
			max_lots: nums(m.max_lots),
			taps_left: num(m.taps_left),
			eligible_next: m.eligible_next === true,
			opted_out: m.opted_out === true,
			insider_rounds: nums(m.insider_rounds),
			insider: readInsider(m.insider)
		};
	}
	if (typeof m.seat_id === 'string') {
		const t = obj(m.timing);
		const l = obj(m.last);
		return {
			kind: 'seat',
			seat_id: m.seat_id,
			timing: { calls: num(t.calls), max_micros: num(t.max_micros), mean_micros: num(t.mean_micros) },
			last: { tick: num(l.tick), chunks: num(l.chunks), rows: num(l.rows), dropped: num(l.dropped), status: str(l.status, 'ok'), micros: num(l.micros) }
		};
	}
	return null;
}

export function readAdmin(admin: Json | null): PtAdmin | null {
	if (admin == null) return null;
	const a = obj(admin);
	const b = obj(a.backfill);
	const lot = obj(a.lottery);
	const led = obj(a.ledger);
	const org = obj(a.origins);
	return {
		fair: nums(a.fair),
		backfill: { active: num(b.active), by_character: numMap(b.by_character) },
		lottery: {
			round: num(lot.round),
			eligible: num(lot.eligible),
			real_eligible: num(lot.real_eligible),
			seed: str(lot.seed),
			insiders: arr(lot.insiders).map((v): AdminInsider => {
				const i = obj(v);
				const ch = i.choice == null ? null : obj(i.choice);
				return {
					slot: num(i.slot),
					trader: str(i.trader),
					spectator_id: typeof i.spectator_id === 'string' ? i.spectator_id : null,
					style: typeof i.style === 'string' ? i.style : null,
					shortlist: pair(i.shortlist),
					choice: ch ? { company: num(ch.company), event: outcome(ch.event), by: str(ch.by) } : null,
					pooled: num(i.pooled),
					over_ms: num(i.over_ms)
				};
			})
		},
		ledger: { cash_sum: num(led.cash_sum), positions_net: nums(led.positions_net), pot: num(led.pot), fees: num(led.fees), ok: led.ok !== false },
		origins: { distinct: num(org.distinct), max_accounts: num(org.max_accounts) }
	};
}

/** The settings the screens need. Defaults are the game's `show` preset, for a document read
 *  before the match's settings arrive. */
export function readSettings(settings: Settings | null | undefined): PtSettings {
	const s = obj(settings);
	return {
		warmup_ms: num(s.warmup_s, 60) * 1000,
		trading_ms: num(s.trading_s, 540) * 1000,
		choose_ms: num(s.choose_s, 45) * 1000,
		reveal_ms: num(s.reveal_s, 20) * 1000,
		break_ms: num(s.break_s, 40) * 1000,
		taps_per_10s: num(s.taps_per_10s, 6),
		start_balance: num(s.start_balance, 10_000),
		max_notional: num(s.max_notional, 20_000),
		max_model_bytes: num(s.max_model_bytes, 262_144),
		eligible_trades: num(s.eligible_trades, 3),
		deadline_ms: num(s.deadline_ms, 100),
		call_ms: num(s.call_ms, 3000)
	};
}

// --- Words and numbers ---

/** Short column words for the outcomes. The document carries each event's full label and jump;
 *  these only fit a narrow column. */
export const SHORT: Record<Outcome, string> = {
	none: 'No news',
	ipo_filing: 'IPO',
	product_launch: 'Launch',
	earnings_beat: 'Beat',
	earnings_miss: 'Miss',
	merger: 'Merger',
	recall: 'Recall'
};

const MINUS = '−';
/** A price: "240.66". */
export const price = (n: number): string => (n < 0 ? MINUS : '') + Math.abs(n).toFixed(2);
/** A percent move: "+2.1 %", "−0.8 %", "0.0 %". */
export function pct(n: number, digits = 1): string {
	const t = Math.abs(n).toFixed(digits);
	if (Number(t) === 0) return `${(0).toFixed(digits)} %`;
	return `${n > 0 ? '+' : MINUS}${t} %`;
}
/** A jump in whole percent: "+20 %", "−12 %". */
export const jumpText = (p: number): string => (p > 0 ? `+${p} %` : p < 0 ? `${MINUS}${-p} %` : '0 %');
/** A probability as a whole percent: "14 %"; under one percent "<1 %". */
export function prob(p: number): string {
	const v = p * 100;
	if (v > 0 && v < 1) return '<1 %';
	return `${Math.round(v)} %`;
}
/** Credits: "2,948.36" with a real minus sign. */
export function credits(n: number, digits = 2): string {
	const t = Math.abs(n).toLocaleString('en-US', { minimumFractionDigits: digits, maximumFractionDigits: digits });
	return n < 0 && Number(t.replace(/,/g, '')) !== 0 ? `${MINUS}${t}` : t;
}
/** "+1,204", "−310", "0": whole credits with a sign. */
export function signedWhole(n: number): string {
	const r = Math.round(n);
	return r > 0 ? `+${credits(r, 0)}` : credits(r, 0);
}
/** A reader's score: "+214", "−31", "0". */
export const scoreText = signedWhole;
/** Seconds with one decimal: "2.9 s". */
export const secs = (ms: number): string => `${(Math.max(0, ms) / 1000).toFixed(1)} s`;
export function kib(bytes: number): string {
	if (bytes < 1024) return `${bytes.toLocaleString('en-US')} B`;
	const k = bytes / 1024;
	return `${k >= 100 ? Math.round(k) : k.toFixed(1)} KiB`;
}
export function ordinal(n: number): string {
	const s = n % 100 >= 11 && n % 100 <= 13 ? 'th' : n % 10 === 1 ? 'st' : n % 10 === 2 ? 'nd' : n % 10 === 3 ? 'rd' : 'th';
	return `${n}${s}`;
}
const WORDS = ['No', 'One', 'Two', 'Three', 'Four', 'Five', 'Six', 'Seven', 'Eight', 'Nine', 'Ten'];
export const countWord = (n: number): string => WORDS[n] ?? String(n);

export const eventLabel = (pub: Pick<PtPublic, 'menu'>, e: Outcome): string => (e === 'none' ? 'No news' : (pub.menu.find((m) => m.event === e)?.label ?? SHORT[e]));
export const eventJump = (pub: Pick<PtPublic, 'menu'>, e: Outcome): number => pub.menu.find((m) => m.event === e)?.jump_pct ?? 0;
export const tickerOf = (pub: Pick<PtPublic, 'companies'>, c: number): string => pub.companies[c]?.ticker ?? `#${c + 1}`;
/** "ORCA · Merger". */
export const cellName = (pub: Pick<PtPublic, 'companies'>, c: number, o: number): string => `${tickerOf(pub, c)} · ${SHORT[OUTCOMES[o] ?? 'none']}`;

/** The prior a reader that knows nothing holds for an outcome. */
export const priorOf = (pub: Pick<PtPublic, 'prior'>, o: number): number => (o === 0 ? pub.prior[0] : pub.prior[1]);

// --- The clock ---

/** How long the current phase lasts in all, from the settings. */
export function phaseSpanMs(p: Phase, s: PtSettings): number {
	switch (p) {
		case 'warmup':
			return s.warmup_ms;
		case 'trading':
			return s.trading_ms;
		case 'reveal':
			return s.reveal_ms;
		case 'break':
			return s.break_ms;
		default:
			return 0;
	}
}

/** How far into its phase the show is, at show time `now` (the document's clock moved on by the
 *  page since it arrived). An organizer's early end of a round shortens trading; then the share
 *  is only approximate, which nothing here relies on. */
export function phaseElapsedMs(pub: PtPublic, settings: PtSettings, docClock: number, now: number): number {
	const span = phaseSpanMs(pub.clock.phase, settings);
	if (pub.clock.ends_in_ms == null) return span;
	const left = Math.max(0, pub.clock.ends_in_ms - Math.max(0, now - docClock));
	return Math.max(0, span - left);
}

/** When the current round (or the warm-up) started on the show clock. */
/** When a round began, from its `round_started` event: once the match is over the clock no
 * longer says, and the final room and tape still need the last round's start. */
export function roundStartedAt(events: DocEvent[], round: number): number | null {
	for (let i = events.length - 1; i >= 0; i--) {
		const e = events[i];
		if (e.kind === 'round_started' && num(obj(e.data).round) === round) return e.at_ms;
	}
	return null;
}

export function roundStartMs(pub: PtPublic, settings: PtSettings, docClock: number): number {
	const left = pub.clock.ends_in_ms ?? 0;
	switch (pub.clock.phase) {
		case 'warmup':
			return docClock - (settings.warmup_ms - left);
		case 'trading':
			return docClock - (settings.trading_ms - left);
		case 'reveal':
			return docClock - (settings.reveal_ms - left) - settings.trading_ms;
		case 'break':
			return docClock - (settings.break_ms - left) - settings.reveal_ms - settings.trading_ms;
		default:
			return docClock;
	}
}

export interface StripSeg {
	key: string;
	label: string;
	state: 'done' | 'now' | 'later';
	/** 0–1, how much of it has played. */
	fill: number;
}

/** The warm-up and each round across the top bar. */
export function roundStrip(pub: PtPublic, elapsedShare: number): StripSeg[] {
	const over = pub.clock.phase === 'over';
	const segs: StripSeg[] = [];
	const now = pub.clock.phase === 'warmup' ? 0 : pub.round;
	for (let r = 0; r <= pub.rounds; r++) {
		const label = r === 0 ? 'Warm-up' : `R${r}`;
		let state: StripSeg['state'] = 'later';
		let fill = 0;
		if (over || r < now) {
			state = 'done';
			fill = 1;
		} else if (r === now) {
			state = 'now';
			fill = pub.clock.phase === 'trading' || pub.clock.phase === 'warmup' ? Math.min(1, Math.max(0, elapsedShare)) : 1;
		}
		segs.push({ key: `r${r}`, label, state, fill });
	}
	return segs;
}

/** What the top bar's countdown is counting to. */
export function clockWord(p: Phase): string {
	return p === 'warmup' ? 'start' : p === 'trading' ? 'reveal' : p === 'reveal' ? 'reveal' : p === 'break' ? 'next' : '';
}

// --- The room ---

export type CellState = 'quiet' | 'warm' | 'hot' | 'broken' | 'true' | 'false-alarm';

export interface RoomCell {
	outcome: number;
	p: number;
	/** 0–1, how far from the prior to the line (1 at the line and beyond). */
	heat: number;
	state: CellState;
	/** Over the line: ms held so far and the share of the hold. */
	overMs: number | null;
	holdShare: number;
}

export interface RoomRow {
	company: number;
	ticker: string;
	name: string;
	price: number;
	changePct: number;
	/** A story that broke: its event and jump. */
	story: { event: Outcome; jumpPct: number } | null;
	/** After its reveal flip: the true outcome. Null before, and always null for a company not
	 *  yet flipped. */
	truth: Outcome | null;
	cells: RoomCell[];
}

/** The pooled map as the stage draws it. `flipped` companies (the reveal, one at a time) show
 *  their true outcome; before that, nothing marks a cell true unless its story broke. `crossed`
 *  are the cells whose line was crossed this round, so a flip can call a wrong one a false alarm.
 *  `holdExtraMs` moves hot cells' timers on between updates. */
/** The outcomes of a round from its public `reveal` event. Once the match is over the document
 * clears `reveal`, and this event is the only place the last round's truth is left. */
export function revealedOutcomes(events: DocEvent[], round: number): Outcome[] | null {
	for (let i = events.length - 1; i >= 0; i--) {
		const e = events[i];
		if (e.kind !== 'reveal' || e.private) continue;
		const d = obj(e.data);
		if (num(d.round) !== round || !Array.isArray(d.outcomes)) continue;
		return d.outcomes.map((o) => outcome(o));
	}
	return null;
}

export function roomRows(
	pub: PtPublic,
	flipped: number,
	crossed: Set<string> = new Set(),
	holdExtraMs = 0,
	fallback: Outcome[] | null = null
): RoomRow[] {
	const line = pub.threshold;
	const outcomes = pub.reveal && pub.reveal.round === pub.round ? pub.reveal.outcomes : fallback;
	return pub.companies.map((co, c) => {
		const row = pub.pooled[c] ?? [];
		const truth = outcomes && c < flipped ? (outcomes[c] ?? 'none') : null;
		const story = co.story ? { event: co.story.event, jumpPct: co.story.jump_pct } : null;
		const cells = OUTCOMES.map((_, o): RoomCell => {
			const p = row[o] ?? priorOf(pub, o);
			const base = priorOf(pub, o);
			const hot = pub.hot.find((h) => h.company === c && h.outcome === o) ?? null;
			let state: CellState = 'quiet';
			if (o > 0 && p >= line * 0.7) state = 'warm';
			if (hot && !story) state = 'hot';
			if (story && OUTCOMES[o] === story.event) state = 'broken';
			if (truth != null) {
				if (OUTCOMES[o] === truth && (o > 0 || !story)) state = 'true';
				else if (crossed.has(`${c}:${o}`) && o > 0) state = 'false-alarm';
				else if (state === 'hot' || state === 'warm') state = 'quiet';
			}
			const overMs = state === 'hot' && hot ? hot.over_ms + holdExtraMs : null;
			return {
				outcome: o,
				p,
				heat: o === 0 ? p : Math.max(0, Math.min(1, (p - base) / Math.max(1e-9, line - base))),
				state,
				overMs,
				holdShare: overMs != null && pub.hold_ms > 0 ? Math.min(1, overMs / pub.hold_ms) : 0
			};
		});
		return { company: c, ticker: co.ticker, name: co.name, price: co.price, changePct: co.change_pct, story, truth, cells };
	});
}

/** The cell the room most suspects, among companies whose story has not broken. */
export function hottest(pub: PtPublic): { company: number; outcome: number; p: number } | null {
	let best: { company: number; outcome: number; p: number } | null = null;
	pub.pooled.forEach((row, c) => {
		if (pub.companies[c]?.story) return;
		for (let o = 1; o < row.length; o++) if (!best || row[o] > best.p) best = { company: c, outcome: o, p: row[o] };
	});
	return best;
}

/** Cells whose line was crossed in the round that began at `since`, from the events. */
export function crossedCells(events: DocEvent[], since: number): Set<string> {
	const out = new Set<string>();
	for (const e of events) {
		if (e.kind !== 'line_crossed' || e.at_ms < since) continue;
		const d = obj(e.data);
		const o = OUTCOMES.indexOf(outcome(d.outcome));
		if (o > 0) out.add(`${num(d.company)}:${o}`);
	}
	return out;
}

/** How many companies the reveal has turned over: one at a time across the first three quarters
 *  of the reveal, all of them from then on and through the break. */
export function flippedCount(p: Phase, elapsedMs: number, revealMs: number, companies: number): number {
	if (p === 'break' || p === 'over') return companies;
	if (p !== 'reveal') return 0;
	const each = (revealMs * 0.75) / Math.max(1, companies);
	return Math.max(1, Math.min(companies, Math.floor(elapsedMs / Math.max(1, each)) + 1));
}

// --- The readers ---

export interface ReaderCard {
	seat_id: string;
	name: string;
	rank: number;
	score: number;
	delta: number | null;
	/** The cell its own map suspects most, outside broken stories. */
	top: { company: number; outcome: number; p: number } | null;
	/** Cells over the line on its own map right now. */
	crying: number;
	baseline: boolean;
	status: SeatStatus;
	out: boolean;
	winner: boolean;
	faults: number;
	bytes: number;
	heat: Heat;
	falseAlarms: number | null;
	bustsJoined: number | null;
	/** At a reveal, before the board moves: the score it had going in. */
	before: number;
}

/** True when a reader's whole map sits on the prior: the reader that knows nothing. */
export function isBaseline(seat: SeatView, pub: Pick<PtPublic, 'prior' | 'clock'>): boolean {
	// In the warm-up every reader starts on the prior; only one that stays there through
	// trading, scoring nothing, is the baseline.
	if (!seat.heat.length || seat.round_scores.some((r) => r !== 0)) return false;
	if (!seat.round_scores.length && pub.clock.phase !== 'trading') return false;
	return seat.heat.every((row) => row.every((p, o) => Math.abs(p - priorOf(pub, o)) < 0.0015));
}

export function readerCards(pub: PtPublic): ReaderCard[] {
	const rankOf = new Map(pub.board.map((b) => [b.seat_id, b]));
	const cards = pub.seats.map((s): ReaderCard => {
		const b = rankOf.get(s.seat_id);
		let top: ReaderCard['top'] = null;
		let crying = 0;
		s.heat.forEach((row, c) => {
			if (pub.companies[c]?.story) return;
			for (let o = 1; o < row.length; o++) {
				if (!top || row[o] > top.p) top = { company: c, outcome: o, p: row[o] };
				if (row[o] >= pub.threshold) crying++;
			}
		});
		const delta = b?.delta ?? null;
		return {
			seat_id: s.seat_id,
			name: s.name,
			rank: b?.rank ?? 99,
			score: b?.value ?? s.score,
			delta,
			top,
			crying,
			baseline: isBaseline(s, pub),
			status: s.status,
			out: b?.status === 'out' || s.status === 'out',
			winner: b?.status === 'winner',
			faults: s.faults.late + s.faults.invalid + s.faults.failed,
			bytes: s.bytes,
			heat: s.heat,
			falseAlarms: s.false_alarms,
			bustsJoined: s.busts_joined,
			before: (b?.value ?? s.score) - (pub.reveal && pub.reveal.round === pub.round ? (delta ?? 0) : 0)
		};
	});
	return cards.sort((a, b) => a.rank - b.rank || a.name.localeCompare(b.name));
}

/** While a reveal turns over, the board must not give the new order away: rank by the totals
 * going in, ties sharing a place. */
export function heldOrder(cards: ReaderCard[]): ReaderCard[] {
	const sorted = [...cards].sort((a, b) => Number(a.out) - Number(b.out) || b.before - a.before || a.name.localeCompare(b.name));
	let place = 0;
	return sorted.map((c, i) => {
		if (i === 0 || c.before !== sorted[i - 1].before || c.out !== sorted[i - 1].out) place = i + 1;
		return { ...c, rank: place };
	});
}

// --- The market ---

export interface PricePoint {
	t: number;
	prices: number[];
}

export function pricePoints(series: Record<string, Json[]>): PricePoint[] {
	const out: PricePoint[] = [];
	for (const p of series.prices ?? []) {
		if (!Array.isArray(p) || typeof p[0] !== 'number') continue;
		out.push({ t: p[0], prices: p.slice(1).map((x) => num(x)) });
	}
	return out;
}

/** One company's prices since `since`, for a sparkline; the price now closes it. */
export function sparkFor(points: PricePoint[], c: number, since: number, now: number | null = null, max = 90): number[] {
	const vals = points.filter((p) => p.t >= since && (p.prices[c] ?? 0) > 0).map((p) => p.prices[c]);
	if (now != null && now > 0) vals.push(now);
	if (vals.length <= max) return vals;
	const step = vals.length / max;
	const out: number[] = [];
	for (let i = 0; i < max - 1; i++) out.push(vals[Math.floor(i * step)]);
	out.push(vals[vals.length - 1]);
	return out;
}

/** Orders and fills per minute over the last minute, from the `flow` series. */
export function flowSpark(series: Record<string, Json[]>, max = 40): number[] {
	const out: number[] = [];
	for (const p of series.flow ?? []) if (Array.isArray(p)) out.push(num(p[1]) + num(p[2]));
	return out.slice(-max);
}

// --- The tape ---

/** The codes the room has reason to watch: who has been trading the most suspected cells'
 *  companies in their events' direction on the tape shown. At most `max`, biggest first. */
export function watchedCodes(pub: PtPublic, max = 3): string[] {
	const cells: { company: number; dir: number }[] = [];
	pub.pooled.forEach((row, c) => {
		if (pub.companies[c]?.story) return;
		for (let o = 1; o < row.length; o++) {
			if (row[o] >= pub.threshold * 0.7) cells.push({ company: c, dir: Math.sign(eventJump(pub, OUTCOMES[o])) });
		}
	});
	if (!cells.length) return [];
	const size = new Map<string, number>();
	for (const r of pub.tape) {
		if (r.kind !== 'fill' || r.trader === 'house') continue;
		const dir = r.side === 'buy' ? 1 : -1;
		if (!cells.some((x) => x.company === r.company && x.dir === dir)) continue;
		size.set(r.trader, (size.get(r.trader) ?? 0) + r.size * r.price);
	}
	return [...size.entries()]
		.sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))
		.slice(0, max)
		.map(([code]) => code);
}

export interface TapeLine {
	id: number;
	time: string;
	trader: string;
	side: 'buy' | 'sell';
	size: number;
	ticker: string;
	price: string;
	kind: 'order' | 'fill';
	watched: boolean;
	note: string;
}

/** The tape, newest first: an order with what it filled, a fill with its maker. */
export function tapeLines(pub: PtPublic, watched: string[], roundStart: number, max = 40): TapeLine[] {
	return pub.tape
		.slice(-max)
		.reverse()
		.map((r) => ({
			id: r.id,
			time: clockText(Math.max(0, r.at_ms - roundStart)),
			trader: r.trader,
			side: r.side,
			size: r.size,
			ticker: tickerOf(pub, r.company),
			price: price(r.price),
			kind: r.kind,
			watched: watched.includes(r.trader),
			note: r.kind === 'fill' ? (r.counter ? `from ${r.counter}` : 'fill') : r.filled != null && r.filled < 1 ? `${Math.round(r.filled * 100)} % filled` : 'order'
		}));
}

/** "5:11", minutes into the round. */
export function clockText(ms: number): string {
	const s = Math.floor(ms / 1000);
	return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}

// --- Moments ---

export type MomentTone = 'round' | 'line' | 'cleared' | 'bust' | 'pot' | 'fault' | 'ruling' | 'start';

export interface Ribbon {
	id: number;
	tone: MomentTone;
	title: string;
	text: string;
	at_ms: number;
	ms: number;
}

/** How long each kind holds the screen, in show time. */
export const HOLD_MS: Record<string, number> = {
	stage_started: 4500,
	round_started: 5000,
	line_crossed: 5000,
	line_cleared: 4000,
	busted: 8000,
	pot_paid: 5000,
	model_fault: 4000,
	eliminated: 4000,
	ruling: 4000
};

function ribbonOf(e: DocEvent, pub: PtPublic): Ribbon | null {
	const d = obj(e.data);
	const base = { id: e.id, at_ms: e.at_ms, ms: HOLD_MS[e.kind] ?? 3000 };
	switch (e.kind) {
		case 'stage_started':
			return { ...base, tone: 'start', title: 'Paper Trail', text: e.text };
		case 'round_started': {
			const k = num(d.insiders);
			return { ...base, tone: 'round', title: `Round ${num(d.round)}`, text: k ? `${countWord(k)} insider${k === 1 ? '' : 's'} drawn. Nobody knows who.` : 'Nobody was drawn: no news this round.' };
		}
		case 'line_crossed': {
			const o = OUTCOMES.indexOf(outcome(d.outcome));
			return { ...base, tone: 'line', title: 'Over the line', text: `The room reads ${cellName(pub, num(d.company), o)} at ${prob(num(d.pooled))}. ${secs(pub.hold_ms)} there and someone is busted.` };
		}
		case 'line_cleared': {
			const o = OUTCOMES.indexOf(outcome(d.outcome));
			return { ...base, tone: 'cleared', title: 'The room backs off', text: `${cellName(pub, num(d.company), o)} fell under the line after ${secs(num(d.over_ms))}.` };
		}
		case 'pot_paid':
			return { ...base, tone: 'pot', title: 'The pot is paid', text: num(d.to) ? `${credits(num(d.pot))} forfeited · ${credits(num(d.each))} to each of ${num(d.to)} traders.` : `${credits(num(d.pot))} forfeited · it waits in the pot.` };
		case 'model_fault':
		case 'eliminated':
			return { ...base, tone: 'fault', title: e.kind === 'eliminated' ? 'Disqualified' : 'Reader fault', text: e.text };
		case 'ruling':
			return { ...base, tone: 'ruling', title: 'Ruling', text: e.text };
		default:
			return null;
	}
}

/** The ribbon on air at show time `now`: the newest event still inside its hold. Chosen from the
 *  show clock alone, so a screen that joins late or a replay scrubbed here shows the same one.
 *  `delays` hold a kind back: the pot is paid at the reveal's start, but announced once the
 *  reveal has turned every company over. */
export function ribbonAt(events: DocEvent[], pub: PtPublic, now: number, delays: Record<string, number> = {}): Ribbon | null {
	for (let i = events.length - 1; i >= 0; i--) {
		const e = events[i];
		if (e.private || e.kind === 'busted') continue;
		const hold = HOLD_MS[e.kind];
		if (hold == null) continue;
		const at = e.at_ms + (delays[e.kind] ?? 0);
		if (at > now) continue;
		if (now - at >= hold) {
			// Older events can only be further out of their holds, save a longer hold behind.
			if (now - e.at_ms > 9000 + (delays[e.kind] ?? 0)) break;
			continue;
		}
		const r = ribbonOf(e, pub);
		if (r) return { ...r, at_ms: at };
	}
	return null;
}

export interface BustMoment {
	id: number;
	at_ms: number;
	company: number;
	ticker: string;
	name: string;
	event: Outcome;
	eventLabel: string;
	jumpPct: number;
	pooled: number;
	threshold: number;
	/** The price at the bust, and where the jump takes it: the price now once it has moved,
	 *  else the price at the bust moved by the jump (it lands the step after). */
	from: number | null;
	to: number;
	/** True while `to` is the jump worked out, not yet a price seen. */
	expected: boolean;
	/** 0–1 through its hold. */
	progress: number;
}

/** BUSTED on air at `now`, if any. `points` give the price at the moment of the bust. */
export function bustAt(events: DocEvent[], pub: PtPublic, now: number, points: PricePoint[]): BustMoment | null {
	const hold = HOLD_MS.busted;
	for (let i = events.length - 1; i >= 0; i--) {
		const e = events[i];
		if (e.kind !== 'busted' || e.at_ms > now) continue;
		if (now - e.at_ms >= hold) return null;
		const d = obj(e.data);
		const c = num(d.company);
		const ev = outcome(d.event);
		const before = [...points].reverse().find((p) => p.t <= e.at_ms);
		const from = before?.prices[c] ?? null;
		const jumpPct = num(d.jump_pct, eventJump(pub, ev));
		const nowPx = pub.companies[c]?.price ?? 0;
		const moved = from == null || Math.abs(nowPx - from) >= Math.abs(from * jumpPct) / 200;
		return {
			id: e.id,
			at_ms: e.at_ms,
			company: c,
			ticker: tickerOf(pub, c),
			name: pub.companies[c]?.name ?? '',
			event: ev,
			eventLabel: eventLabel(pub, ev),
			jumpPct,
			pooled: num(d.pooled),
			threshold: pub.threshold,
			from,
			to: moved || from == null ? nowPx : Math.round(from * (1 + jumpPct / 100) * 100) / 100,
			expected: !moved && from != null,
			progress: Math.min(1, (now - e.at_ms) / hold)
		};
	}
	return null;
}

// --- The reveal ---

/** The menu's label without its asides, for a row with little room: "Merger (it is the
 * target)" reads "Merger", "Leaked earnings: miss" reads "Earnings: miss". */
export function plainLabel(label: string): string {
	const s = label.replace(/\s*\([^)]*\)\s*$/, '').replace(/^Leaked\s+/i, '');
	return s.charAt(0).toUpperCase() + s.slice(1);
}

export interface RevealLine {
	company: number;
	ticker: string;
	name: string;
	flipped: boolean;
	outcome: Outcome;
	label: string;
	jumpPct: number;
	close: number;
	fairEnd: number;
	/** The insider on it, if any: code, how, and profit or forfeit. */
	insider: { trader: string; kind: string; by: string; profit: number; busted: boolean; forfeit: number } | null;
	broke: boolean;
}

export function revealLines(pub: PtPublic, flipped: number): RevealLine[] {
	const r = pub.reveal;
	if (!r) return [];
	return pub.companies.map((co, c) => {
		const o = r.outcomes[c] ?? 'none';
		const ins = r.insiders.find((i) => i.company === c && i.event === o) ?? null;
		return {
			company: c,
			ticker: co.ticker,
			name: co.name,
			flipped: c < flipped,
			outcome: o,
			label: plainLabel(eventLabel(pub, o)),
			jumpPct: o === 'none' ? 0 : eventJump(pub, o),
			close: r.closes[c] ?? co.price,
			fairEnd: r.fair_end[c] ?? co.price,
			insider: ins ? { trader: ins.trader, kind: ins.kind, by: ins.by, profit: ins.profit, busted: ins.busted, forfeit: ins.forfeit } : null,
			broke: co.story != null
		};
	});
}

// --- The crowd's phone ---

/** Lot sizes a tap may send. The document does not carry them yet; the game takes 5, 20 and
 *  50 (docs/games/paper-trail.md, section 6). Used only when neither carries them. */
export const DEFAULT_SIZES: readonly number[] = [5, 20, 50];
export const tradeSizes = (pub: PtPublic): number[] => pub.sizes ?? [...DEFAULT_SIZES];

/** The error name at the head of a refusal ("over_cap: …"), and the words after it. */
export function refusalParts(message: string): { name: string; text: string } {
	const m = /^([a-z_]+):\s*(.*)$/s.exec(message.trim());
	return m ? { name: m[1], text: m[2] } : { name: '', text: message.trim() };
}

const ERROR_WORDS: Record<string, string> = {
	market_closed: 'The markets are closed until the next round starts.',
	unknown_company: 'That company is not on the board.',
	bad_size: 'That size cannot be traded.',
	insufficient: 'Not enough credits for that order.',
	no_liquidity: 'Nobody is quoting that company right now. Try again in a moment.',
	flat: 'You hold nothing there to close.',
	not_insider: 'You are not an insider this round.',
	already_chosen: 'Your choice is already made.',
	choose_closed: 'The time to choose has passed: a choice was made for you.',
	not_on_shortlist: 'Pick one of your two companies.',
	unknown_event: 'Pick an event from the menu.',
	forbidden: 'Join the crowd to trade.'
};

/** A refusal in plain words. The game's own sentence is kept where it says more (a cap's lots,
 *  a wait's seconds). */
export function refusalWords(message: string): string {
	const { name, text } = refusalParts(message);
	if (name === 'over_cap' || name === 'rate_limited') return text.endsWith('.') ? text : `${text}.`;
	return ERROR_WORDS[name] ?? (text || 'That did not go through.');
}

/** The wait a `rate_limited` refusal names, in ms. */
export function retryMs(message: string): number | null {
	const m = /again in ([\d.]+)\s*s/.exec(message);
	return m ? Math.round(Number(m[1]) * 1000) : null;
}

export interface TradeAnswer {
	order_id: number;
	filled: number;
	avg_price: number | null;
	position: number;
	cash: number;
	equity: number;
}

export function readTradeAnswer(v: Json): TradeAnswer | null {
	const r = obj(v);
	if (typeof r.position !== 'number') return null;
	return { order_id: num(r.order_id), filled: num(r.filled), avg_price: numOrNull(r.avg_price), position: r.position, cash: num(r.cash), equity: num(r.equity) };
}

/** "Long 40 at 240.62" / "Short 20 at 98.10" / "Flat". */
export function positionWords(size: number, avg: number | null): string {
	if (!size) return 'Flat';
	return `${size > 0 ? 'Long' : 'Short'} ${Math.abs(size)}${avg != null ? ` at ${price(avg)}` : ''}`;
}

/** What a filled tap says in place of the position line. */
export function answerWords(side: 'buy' | 'sell' | 'close', ans: TradeAnswer): string {
	const did = side === 'close' ? 'Closed' : side === 'buy' ? 'Bought' : 'Sold';
	const at = ans.avg_price != null ? ` at ${price(ans.avg_price)}` : '';
	const now = ans.position ? `now ${ans.position > 0 ? 'long' : 'short'} ${Math.abs(ans.position)}` : 'now flat';
	return `${did} ${ans.filled}${at} · ${now}`;
}

export interface TokenCard {
	company: number;
	ticker: string;
	name: string;
	price: number;
	changePct: number;
	size: number;
	avg: number | null;
	pnl: number;
	cap: number;
	/** Lots each side can still add before the cap. */
	roomBuy: number;
	roomSell: number;
	story: { event: Outcome; jumpPct: number } | null;
}

export function tokenCards(pub: PtPublic, me: SpectatorMine | null): TokenCard[] {
	return pub.companies.map((co, c) => {
		const pos = me?.positions.find((p) => p.company === c) ?? null;
		const size = pos?.size ?? 0;
		const cap = me?.max_lots[c] ?? 0;
		return {
			company: c,
			ticker: co.ticker,
			name: co.name,
			price: co.price,
			changePct: co.change_pct,
			size,
			avg: pos?.avg_price ?? null,
			pnl: pos?.pnl ?? 0,
			cap,
			roomBuy: Math.max(0, cap - size),
			roomSell: Math.max(0, cap + size),
			story: co.story ? { event: co.story.event, jumpPct: co.story.jump_pct } : null
		};
	});
}

// --- The insider ---

export type InsiderStage = 'pick' | 'waiting' | 'secret' | 'busted' | 'clean' | 'none';

export interface InsiderView {
	stage: InsiderStage;
	round: number;
	shortlist: { company: number; ticker: string; name: string; price: number }[];
	chooseMs: number | null;
	secret: { company: number; ticker: string; event: Outcome; label: string; jumpPct: number; by: string } | null;
	/** The room on your cell against the line. */
	pooled: number;
	line: number;
	/** 'calm' under 70 % of the line, 'amber' above it, 'red' over the line. */
	level: 'calm' | 'amber' | 'red';
	bustInMs: number | null;
	overMs: number;
	bySeat: { seat_id: string; p: number }[];
	roundPnl: number;
	atRisk: number;
	forfeit: number | null;
	/** Which way to trade it: buy on a rise, sell on a fall. */
	side: 'buy' | 'sell' | null;
}

/** The insider's screen from the spectator's own part. 'none' for everyone who is not one. */
export function insiderView(me: SpectatorMine | null, pub: PtPublic): InsiderView | null {
	const ins = me?.insider;
	if (!ins) return null;
	const p = pub.clock.phase;
	const ch = ins.choice;
	const secret = ch ? { company: ch.company, ticker: tickerOf(pub, ch.company), event: ch.event, label: eventLabel(pub, ch.event), jumpPct: ch.jump_pct, by: ch.by } : null;
	let stage: InsiderStage;
	if (ins.busted) stage = 'busted';
	else if (p === 'reveal' || p === 'break' || p === 'over') stage = ch ? 'clean' : 'none';
	else if (!ch) stage = ins.choose_ends_in_ms != null ? 'pick' : 'waiting';
	else stage = 'secret';
	const d = ins.danger;
	const line = d?.threshold ?? pub.threshold;
	const pooled = d?.pooled ?? (ch ? (pub.pooled[ch.company]?.[OUTCOMES.indexOf(ch.event)] ?? 0) : 0);
	const level = pooled >= line ? 'red' : pooled >= 0.7 * line ? 'amber' : 'calm';
	return {
		stage,
		round: ins.round,
		shortlist: ins.shortlist.map((c) => ({ company: c, ticker: tickerOf(pub, c), name: pub.companies[c]?.name ?? '', price: pub.companies[c]?.price ?? 0 })),
		chooseMs: ins.choose_ends_in_ms,
		secret,
		pooled,
		line,
		level,
		bustInMs: d?.bust_in_ms ?? null,
		overMs: d?.over_ms ?? 0,
		bySeat: Object.entries(d?.by_seat ?? {})
			.map(([seat_id, v]) => ({ seat_id, p: v }))
			.sort((a, b) => b.p - a.p),
		roundPnl: ins.round_pnl,
		atRisk: ins.at_risk,
		forfeit: ins.forfeit,
		side: secret ? (secret.jumpPct >= 0 ? 'buy' : 'sell') : null
	};
}

/** The danger bar's scale: the line sits at 2/3 of the bar, so there is room to show it passed. */
export const dangerScale = (line: number): number => line * 1.5;

// --- The player's file ---

/** The 256 values of a case file from its base64. Empty when it is not 1,024 bytes. */
export function decodeFile(b64: string): number[] {
	if (!b64) return [];
	let bin: string;
	try {
		bin = atob(b64);
	} catch {
		return [];
	}
	if (bin.length !== 1024) return [];
	const buf = new ArrayBuffer(1024);
	const bytes = new Uint8Array(buf);
	for (let i = 0; i < 1024; i++) bytes[i] = bin.charCodeAt(i);
	const view = new DataView(buf);
	const out: number[] = [];
	for (let i = 0; i < 256; i++) out.push(view.getFloat32(i * 4, true));
	return out;
}

/** Where a value of the file sits: the answer (0–41), reserved (42–47) or notes. */
export const fileRegion = (i: number): 'answer' | 'reserved' | 'notes' => (i < 42 ? 'answer' : i < 48 ? 'reserved' : 'notes');

/** A colour strength 0–1 for a note value: signed, on a log scale, so small and large both show. */
export function noteShade(v: number): number {
	if (!Number.isFinite(v) || v === 0) return 0;
	const s = Math.min(1, Math.log10(1 + Math.abs(v)) / 3);
	return v > 0 ? s : -s;
}

// --- The end ---

/** The last stage that counted, or null. */
export function finalResult(results: ModuleStageResult[] | null | undefined): ModuleStageResult | null {
	return [...(results ?? [])].reverse().find((r) => !r.voided) ?? null;
}

export function readDetail(detail: Json): ResultDetail {
	const d = obj(detail);
	return {
		score: num(d.score),
		round_scores: nums(d.round_scores),
		bytes: num(d.bytes),
		digest: str(d.digest),
		calls: num(d.calls),
		late: num(d.late),
		invalid: num(d.invalid),
		failed: num(d.failed),
		busts_joined: num(d.busts_joined),
		false_alarms: numOrNull(d.false_alarms),
		max_micros: num(d.max_micros)
	};
}

export function readSummary(summary: Json): ResultSummary {
	const s = obj(summary);
	const i = obj(s.insiders);
	const pot = obj(s.pot);
	return {
		rounds: num(s.rounds),
		insiders: { total: num(i.total), people: num(i.people), backfill: num(i.backfill), auto: num(i.auto), busted: num(i.busted) },
		pot: { forfeited: num(pot.forfeited), paid: num(pot.paid) },
		people: arr(s.people).map((v, k) => {
			const p = obj(v);
			return {
				rank: num(p.rank, k + 1),
				name: str(p.name),
				trader: str(p.trader),
				profit: num(p.profit),
				rounds_traded: num(p.rounds_traded),
				insider_rounds: nums(p.insider_rounds),
				busted: nums(p.busted)
			};
		}),
		insider_list: arr(s.insider_list).map((v) => {
			const x = obj(v);
			return {
				round: num(x.round),
				slot: num(x.slot),
				trader: str(x.trader),
				kind: x.kind === 'person' ? 'person' : 'backfill',
				style: typeof x.style === 'string' ? x.style : null,
				by: str(x.by),
				company: num(x.company),
				event: outcome(x.event),
				busted: x.busted === true
			};
		}),
		ledger_ok: s.ledger_ok !== false
	};
}

/** The scores series as one line per seat: total after each reveal. */
export function scoreHistory(series: Record<string, Json[]>, seatIds: string[]): { round: number; totals: Record<string, number> }[] {
	return (series.scores ?? [])
		.filter((p): p is Json[] => Array.isArray(p))
		.map((p) => {
			const totals: Record<string, number> = {};
			seatIds.forEach((id, k) => (totals[id] = num(p[2 + k])));
			return { round: num(p[1]), totals };
		});
}

/** The stage_ended event's data, if the match is over. */
export function endedWith(events: DocEvent[]): { winner: string | null; score: number; people_winner: string | null; text: string } | null {
	const e = events.findLast((x) => x.kind === 'stage_ended');
	if (!e) return null;
	const d = obj(e.data);
	return { winner: typeof d.winner === 'string' ? d.winner : null, score: num(d.score), people_winner: typeof d.people_winner === 'string' ? d.people_winner : null, text: e.text };
}

/** An entry's reader file, for the lobby and the entry form. A built-in reader has no file in
 *  the entry; its size is the first figure of its check ("5247 bytes · …"). */
export function readerFile(entry: Pick<ModuleEntry, 'files' | 'house_id' | 'check' | 'digest'> | null | undefined): { bytes: number; digest: string; filename: string } | null {
	if (!entry) return null;
	const f = entry.files.find((x) => x.slot === 'reader') ?? entry.files[0];
	if (f) return { bytes: f.bytes, digest: f.digest, filename: f.filename };
	const m = /^(\d+) bytes/.exec(entry.check.detail ?? '');
	return m ? { bytes: Number(m[1]), digest: entry.digest, filename: '' } : null;
}

/** The check's words: the error name dropped, "slowest 3740 µs" kept. */
export function checkWords(detail: string | null | undefined): { name: string; text: string } {
	return refusalParts(detail ?? '');
}

/** What a failed check's error name means, in a few words. */
export const CHECK_WORDS: Record<string, string> = {
	over_cap: 'Over the size cap',
	not_a_model: 'Not a model',
	bad_contract: 'Not a reader',
	slow: 'Too slow',
	not_pure: 'Not repeatable',
	no_reader: 'No file',
	unknown_house: 'Unknown built-in'
};
