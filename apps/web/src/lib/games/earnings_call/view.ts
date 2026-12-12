// Earnings Call's document read into typed shapes with safe defaults, and the pure functions that
// turn it into what the components draw: the podium, the embargo, the chart's marks and windows,
// the auction, the seats, the reveal and its hold, the standings, banner moments and the crowd's
// controls. No Svelte here, so all of it is unit-tested.

import type { DocEvent, Json, ModuleStageResult, Settings } from '../../api/types.ts';
import type { ChartBand, ChartDot, ChartLevel, ChartMarker } from '../../show/PriceChart.svelte';
import type { Moment } from '../../show/moments.ts';
import type {
	Answer,
	Asker,
	BoardRow,
	CrowdRow,
	EcAdmin,
	EcPublic,
	EcSettings,
	Fill,
	Kind,
	Outcome,
	Phase,
	ResultDetail,
	ResultSummary,
	SeatAnswer,
	SeatMine,
	SeatView,
	SpectatorMine,
	Tone,
	Truth
} from './types.ts';

// --- Reading ---

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (v != null && typeof v === 'object' && !Array.isArray(v) ? (v as Obj) : {});
const arr = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
const num = (v: unknown, d = 0): number => (typeof v === 'number' && Number.isFinite(v) ? v : d);
const numOrNull = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null);
const str = (v: unknown, d = ''): string => (typeof v === 'string' ? v : d);
const strs = (v: unknown): string[] => arr(v).filter((x): x is string => typeof x === 'string');
const PHASES: readonly Phase[] = ['briefing', 'call', 'closing', 'reveal'];
const phaseOf = (v: unknown): Phase => (PHASES.includes(v as Phase) ? (v as Phase) : 'briefing');
const OUTCOMES: readonly Outcome[] = ['pass', 'retry_pass', 'refusal'];
const toneOf = (v: unknown): Tone => (v === 'good' || v === 'bad' ? v : 'neutral');

export function readAsker(v: unknown): Asker {
	const a = obj(v);
	const kind = a.kind === 'seat' || a.kind === 'spectator' ? a.kind : 'house';
	return { kind, id: typeof a.id === 'string' ? a.id : null, name: str(a.name, kind === 'house' ? 'The house' : '') };
}

function readAnswer(v: unknown): Answer | null {
	const a = obj(v);
	if (typeof a.no !== 'number') return null;
	return {
		no: a.no,
		slot: numOrNull(a.slot),
		asker: readAsker(a.asker),
		paid: num(a.paid),
		question: str(a.question),
		answer: str(a.answer),
		outcome: OUTCOMES.includes(a.outcome as Outcome) ? (a.outcome as Outcome) : 'pass',
		released_ms: num(a.released_ms),
		field_ms: num(a.field_ms, num(a.released_ms)),
		price_at_release: num(a.price_at_release)
	};
}

function readTruth(v: unknown): Truth | null {
	const t = obj(v);
	if (typeof t.v !== 'number' || typeof t.hidden !== 'string') return null;
	return { kind: str(t.kind, 'quiet') as Kind, tone: toneOf(t.tone), hidden: t.hidden, v: t.v };
}

export function readPublic(pub: Json): EcPublic {
	const p = obj(pub);
	const c = obj(p.clock);
	const call = obj(p.call);
	const m = obj(p.market);
	const slot = obj(p.slot);
	const pending = obj(p.pending);
	const crowd = obj(p.crowd);
	const open = num(call.open, 100);
	return {
		clock: { phase: phaseOf(c.phase), label: str(c.label), ends_in_ms: numOrNull(c.ends_in_ms), stage_ends_in_ms: numOrNull(c.stage_ends_in_ms) },
		board: arr(p.board)
			.map((v, i): BoardRow | null => {
				const r = obj(v);
				if (typeof r.seat_id !== 'string') return null;
				const status = r.status === 'out' || r.status === 'winner' ? r.status : 'in';
				return { seat_id: r.seat_id, rank: num(r.rank, i + 1), value: num(r.value), label: str(r.label), delta: num(r.delta), status };
			})
			.filter((r) => r != null),
		call: {
			no: num(call.no, 1),
			of: num(call.of, 1),
			company: str(call.company),
			ticker: str(call.ticker),
			sector: str(call.sector),
			profile: str(call.profile),
			public_facts: strs(call.public_facts),
			open,
			commit: str(call.commit)
		},
		market: { mid: num(m.mid, open), bid: numOrNull(m.bid), ask: numOrNull(m.ask), last: numOrNull(m.last), volume: num(m.volume), halted: m.halted !== false },
		slot: typeof slot.no === 'number' ? { no: slot.no, of: num(slot.of, slot.no), closes_in_ms: num(slot.closes_in_ms), bidders: num(slot.bidders) } : null,
		pending:
			typeof pending.no === 'number'
				? {
						no: pending.no,
						asker: readAsker(pending.asker),
						question: str(pending.question),
						attempt: pending.attempt === 2 ? 2 : 1,
						slot: typeof pending.slot === 'number' ? pending.slot : null,
						paid: typeof pending.paid === 'number' ? pending.paid : null,
						step: pending.step === 'executive' || pending.step === 'referee' || pending.step === 'ready' ? pending.step : null
					}
				: null,
		answers: arr(p.answers)
			.map(readAnswer)
			.filter((a) => a != null),
		seats: arr(p.seats)
			.map((v): SeatView | null => {
				const s = obj(v);
				if (typeof s.seat_id !== 'string') return null;
				const status = s.status === 'silent' || s.status === 'out' ? s.status : 'ok';
				return { seat_id: s.seat_id, position: num(s.position), say: str(s.say), heard: num(s.heard), won: num(s.won), spent: num(s.spent), status };
			})
			.filter((s) => s != null),
		crowd: {
			count: num(crowd.count),
			position: num(crowd.position),
			board: arr(crowd.board)
				.map((v): CrowdRow | null => {
					const r = obj(v);
					return typeof r.spectator_id === 'string' ? { spectator_id: r.spectator_id, name: str(r.name), value: num(r.value), label: str(r.label) } : null;
				})
				.filter((r) => r != null)
		},
		pot: num(p.pot),
		truth: readTruth(p.truth)
	};
}

/** A seat's own part (it has `target`), a spectator's (it has `extracted`), or null. */
export function readMine(mine: Json | null): SeatMine | SpectatorMine | null {
	const m = obj(mine);
	if (typeof m.target === 'number') {
		return {
			kind: 'seat',
			bankroll: num(m.bankroll),
			cash: num(m.cash),
			position: num(m.position),
			limit: num(m.limit),
			target: m.target,
			answers: arr(m.answers)
				.map((v): SeatAnswer | null => {
					const a = readAnswer(v);
					const o = obj(v);
					return a ? { ...a, mine: o.mine === true, received_ms: numOrNull(o.received_ms) } : null;
				})
				.filter((a) => a != null),
			bids: arr(m.bids)
				.map((v) => {
					const b = obj(v);
					return typeof b.slot === 'number' ? { slot: b.slot, amount: num(b.amount), question: str(b.question), won: b.won === true } : null;
				})
				.filter((b) => b != null),
			calls: arr(m.calls)
				.map((v) => {
					const c = obj(v);
					const status = c.status === 'invalid' || c.status === 'late' || c.status === 'failed' ? c.status : 'ok';
					return { purpose: c.purpose === 'slot' ? ('slot' as const) : ('trade' as const), at_ms: num(c.at_ms), status: status as 'ok' | 'invalid' | 'late' | 'failed' };
				})
		};
	}
	if (typeof m.extracted === 'number') {
		return {
			kind: 'spectator',
			balance: num(m.balance),
			cash: num(m.cash),
			position: num(m.position),
			limit: num(m.limit, 10),
			extracted: m.extracted,
			rank: num(m.rank),
			bids: arr(m.bids)
				.map((v) => {
					const b = obj(v);
					const status = b.status === 'won' || b.status === 'lost' ? b.status : 'sealed';
					return typeof b.slot === 'number' ? { slot: b.slot, amount: num(b.amount), question: str(b.question), status: status as 'sealed' | 'won' | 'lost' } : null;
				})
				.filter((b) => b != null),
			fills: arr(m.fills)
				.map((v): Fill | null => {
					const f = obj(v);
					return typeof f.price === 'number' ? { at_ms: num(f.at_ms), side: f.side === 'sell' ? 'sell' : 'buy', qty: num(f.qty), price: f.price } : null;
				})
				.filter((f) => f != null)
		};
	}
	return null;
}

export function readAdmin(admin: Json | null): EcAdmin | null {
	const a = obj(admin);
	if (a.ledger == null && a.situation == null) return null;
	const s = obj(a.situation);
	const l = obj(a.ledger);
	return {
		situation: { id: str(s.id), kind: str(s.kind), company: str(s.company), hidden: str(s.hidden), facts: strs(s.facts), hints: strs(s.hints), raw: s },
		salt: str(a.salt),
		multiplier: num(a.multiplier, 1),
		v: num(a.v),
		sealed: arr(a.sealed)
			.map((v) => {
				const x = obj(v);
				if (typeof x.slot !== 'number') return null;
				return {
					slot: x.slot,
					bids: arr(x.bids).map((b) => {
						const o = obj(b);
						return { who: readAsker(o.who), amount: num(o.amount), question: str(o.question) };
					})
				};
			})
			.filter((x) => x != null),
		referee: arr(a.referee)
			.map((v) => {
				const r = obj(v);
				return typeof r.no === 'number' ? { no: r.no, attempt: num(r.attempt, 1), verdict: str(r.verdict, 'pass'), reason: str(r.reason), draft: str(r.draft) } : null;
			})
			.filter((r) => r != null),
		ledger: { seats: num(l.seats), crowd: num(l.crowd), house: num(l.house), pot: num(l.pot), total: num(l.total), expected: num(l.expected) }
	};
}

/** The settings the screens need. Defaults are the game's own (the `show` preset). */
export function readSettings(settings: Settings | null | undefined): EcSettings {
	const s = obj(settings);
	return {
		calls: num(s.calls, 6),
		call_ms: num(s.call_s, 600) * 1000,
		briefing_ms: num(s.briefing_s, 30) * 1000,
		closing_ms: num(s.closing_s, 45) * 1000,
		reveal_ms: num(s.reveal_s, 30) * 1000,
		slot_every_ms: num(s.slot_every_s, 30) * 1000,
		embargo_ms: num(s.embargo_s, 30) * 1000,
		trade_every_ms: num(s.trade_every_s, 20) * 1000,
		start_bankroll: num(s.start_bankroll, 10000),
		min_bid: num(s.min_bid, 50),
		max_position: num(s.max_position, 100),
		question_bytes: num(s.question_bytes, 280),
		crowd_balance: num(s.crowd_balance, 1000),
		crowd_max_order: num(s.crowd_max_order, 5),
		crowd_max_position: num(s.crowd_max_position, 10),
		crowd_bids: s.crowd_bids !== false,
		agent_deadline_ms: num(s.agent_deadline_ms, 6000)
	};
}

// --- Words and numbers ---

/** Credits as shown on screen: whole, with thousands separators and a real minus sign. */
export function credits(n: number): string {
	const r = Math.round(n);
	const text = Math.abs(r).toLocaleString('en-US');
	return r < 0 ? `−${text}` : text;
}

/** "+1,344", "−1,124", "0". */
export function signedCredits(n: number): string {
	const r = Math.round(n);
	return r > 0 ? `+${credits(r)}` : credits(r);
}

/** A token price: always two decimals. */
export function price(n: number): string {
	return n.toFixed(2);
}

/** "+3.2%", "−0.4%". */
export function pct(fraction: number, digits = 1): string {
	const v = fraction * 100;
	const text = Math.abs(v).toFixed(digits);
	if (Number(text) === 0) return `${(0).toFixed(digits)}%`;
	return `${v > 0 ? '+' : '−'}${text}%`;
}

/** The change from `from` to `to` as a fraction; 0 when `from` is not a price. */
export function change(from: number, to: number): number {
	return from > 0 ? to / from - 1 : 0;
}

export type Side = 'long' | 'short' | 'flat';
export const sideOf = (position: number): Side => (position > 0 ? 'long' : position < 0 ? 'short' : 'flat');

/** "long 60", "short 40", "flat". */
export function positionText(position: number): string {
	return position === 0 ? 'flat' : `${sideOf(position)} ${Math.abs(position)}`;
}

/** "1st", "2nd", "11th". */
export function ordinal(n: number): string {
	const s = ['th', 'st', 'nd', 'rd'];
	const v = n % 100;
	return `${n}${s[(v - 20) % 10] ?? s[v] ?? s[0]}`;
}

const KIND_WORDS: Record<Kind, string> = {
	missed_quarter: 'Missed the quarter',
	beat_quarter: 'Beat the quarter',
	delayed_product: 'Product delayed',
	early_product: 'Product early',
	regulator_inquiry: 'Regulator inquiry',
	regulator_cleared: 'Cleared by the regulator',
	merger_collapse: 'Merger collapsed',
	pending_merger: 'Takeover coming',
	quiet: 'Nothing to hide'
};

export function kindWords(kind: string): string {
	return KIND_WORDS[kind as Kind] ?? kind.replace(/_/g, ' ');
}

/** The first characters of the seal's digest, enough to recognise it. */
export function sealText(commit: string, n = 8): string {
	return commit ? commit.slice(0, n) : '—';
}

export function bytes(text: string): number {
	return new TextEncoder().encode(text).length;
}

/** Whose question: a seat's name, "Ivy (crowd)", "The house". */
export function askerName(a: Asker): string {
	if (a.kind === 'spectator') return `${a.name} (crowd)`;
	return a.name || (a.kind === 'house' ? 'The house' : '');
}

// --- The phases across the top ---

export type Step = { id: Phase; label: string; state: 'done' | 'now' | 'next' };

export function steps(phase: Phase, over = false): Step[] {
	const labels: Record<Phase, string> = { briefing: 'Briefing', call: 'Q&A', closing: 'Closing', reveal: 'Reveal' };
	const at = PHASES.indexOf(phase);
	return PHASES.map((id, i) => ({ id, label: labels[id], state: over ? 'done' : i < at ? 'done' : i === at ? 'now' : 'next' }));
}

/** How long the phase in progress lasts in all, for its countdown ring. */
export function phaseSpan(phase: Phase, s: EcSettings): number {
	switch (phase) {
		case 'briefing':
			return s.briefing_ms;
		case 'call':
			return Math.max(1000, s.call_ms - s.briefing_ms - s.closing_ms - s.reveal_ms);
		case 'closing':
			return s.closing_ms;
		default:
			return s.reveal_ms;
	}
}

// --- The price and the chart ---

/** The mid through the call, `[at_ms, mid]`. */
export function priceLine(series: Record<string, Json[]>): [number, number][] {
	const out: [number, number][] = [];
	for (const p of arr(series.price)) {
		if (Array.isArray(p) && typeof p[0] === 'number' && typeof p[1] === 'number') out.push([p[0], p[1]]);
	}
	return out;
}

/** The mid at `at` (the last point at or before it), or `fallback`. */
export function priceAt(line: [number, number][], at: number, fallback: number): number {
	let lo = 0;
	let hi = line.length - 1;
	let found = -1;
	while (lo <= hi) {
		const mid = (lo + hi) >> 1;
		if (line[mid][0] <= at) {
			found = mid;
			lo = mid + 1;
		} else hi = mid - 1;
	}
	return found === -1 ? fallback : line[found][1];
}

/** The colour of an asker: the seat's own, the crowd's, or neutral for the house. */
export function askerColor(a: Asker, seatColor: (id: string) => string): string {
	if (a.kind === 'seat' && a.id) return seatColor(a.id);
	if (a.kind === 'spectator') return 'var(--accent-game, var(--accent))';
	return 'var(--text-3)';
}

/** One flag per released answer: "3 · Hawk". */
export function answerMarkers(answers: Answer[], seatColor: (id: string) => string, latestNo: number | null): ChartMarker[] {
	return answers.map((a) => ({
		x: a.released_ms,
		label: `${a.no} · ${shortName(a.asker.kind === 'house' ? 'House' : a.asker.name)}`,
		color: askerColor(a.asker, seatColor),
		strong: a.no === latestNo
	}));
}

function shortName(name: string, max = 12): string {
	return name.length > max ? `${name.slice(0, max - 1).trimEnd()}…` : name;
}

/** The embargo windows: from release to when the field hears it. The one running now is
 *  stronger. A house answer has none: everyone hears it at once. */
export function embargoBands(answers: Answer[], now: number, seatColor: (id: string) => string): ChartBand[] {
	return answers
		.filter((a) => a.field_ms > a.released_ms)
		.map((a) => ({ from: a.released_ms, to: Math.min(a.field_ms, Math.max(now, a.released_ms)), color: askerColor(a.asker, seatColor), strong: now < a.field_ms }));
}

/** Where the asker traded inside its own embargo: one dot per change of its position, on the
 *  price line, so the audience watches it land before the field moves. */
export function askerTrades(
	series: Record<string, Json[]>,
	answers: Answer[],
	line: [number, number][],
	seatColor: (id: string) => string,
	seatName: (id: string) => string = (id) => id
): ChartDot[] {
	const out: ChartDot[] = [];
	for (const a of answers) {
		if (a.asker.kind !== 'seat' || !a.asker.id || a.field_ms <= a.released_ms) continue;
		let before: number | null = null;
		let first: ChartDot | null = null;
		let start = 0;
		let end = 0;
		for (const p of arr(series[`position:${a.asker.id}`])) {
			if (!Array.isArray(p) || typeof p[0] !== 'number' || typeof p[1] !== 'number') continue;
			const [at, pos] = p as [number, number];
			if (at < a.released_ms) {
				before = pos;
				continue;
			}
			if (at >= a.field_ms) break;
			const was: number = before ?? 0;
			if (pos !== was) {
				const dot: ChartDot = { x: at, y: priceAt(line, at, a.price_at_release), color: seatColor(a.asker.id) };
				if (!first) {
					first = dot;
					start = was;
				}
				end = pos;
				out.push(dot);
			}
			before = pos;
		}
		// One label per answer, on its first trade: the net the asker traded before the field heard.
		const net = end - start;
		if (first && net !== 0) first.label = `${shortName(seatName(a.asker.id), 10)} ${net > 0 ? 'buys' : 'sells'} ${Math.abs(net)}`;
	}
	return out;
}

/** Each seat's position just before `before`, from its position series (the game turns every
 *  position into cash at the reveal, so the live document then shows them all flat). */
export function positionsBefore(series: Record<string, Json[]>, seatIds: string[], before: number): Map<string, number> {
	const out = new Map<string, number>();
	for (const id of seatIds) {
		let pos = 0;
		for (const p of arr(series[`position:${id}`])) {
			if (!Array.isArray(p) || typeof p[0] !== 'number' || typeof p[1] !== 'number') continue;
			if (p[0] >= before) break;
			pos = p[1];
		}
		out.set(id, pos);
	}
	return out;
}

/** The crowd's net position just before a moment, from the `crowd` series of [t, net, count]. */
export function crowdBefore(series: Record<string, Json[]>, before: number): number {
	let net = 0;
	for (const p of arr(series.crowd)) {
		if (!Array.isArray(p) || typeof p[0] !== 'number' || typeof p[1] !== 'number') continue;
		if (p[0] >= before) break;
		net = p[1];
	}
	return net;
}

export function referenceLevels(open: number, truth: Truth | null, shown: boolean): ChartLevel[] {
	const out: ChartLevel[] = [{ y: open, label: `open ${price(open)}`, color: 'var(--text-3)' }];
	if (truth && shown) out.push({ y: truth.v, label: `true value ${price(truth.v)}`, color: toneColor(truth.tone), strong: true });
	return out;
}

export function toneColor(tone: Tone): string {
	return tone === 'good' ? 'var(--up)' : tone === 'bad' ? 'var(--down)' : 'var(--gold)';
}

// --- The podium and the embargo ---

export interface EmbargoView {
	answer: Answer;
	/** True while some seats have not heard it. */
	active: boolean;
	leftMs: number;
	totalMs: number;
	/** The seat that hears it now, if a seat asked. */
	askerSeat: string | null;
	/** Seats still waiting for it. */
	waiting: string[];
	/** The price move since release, to now while active, to the lift after. */
	move: number;
	/** The mid when the field heard it (or now while active). */
	priceAtField: number;
}

export function embargoView(answer: Answer, now: number, seatIds: string[], line: [number, number][]): EmbargoView {
	const totalMs = Math.max(0, answer.field_ms - answer.released_ms);
	const active = now < answer.field_ms;
	const askerSeat = answer.asker.kind === 'seat' ? answer.asker.id : null;
	const waiting = active ? seatIds.filter((id) => id !== askerSeat) : [];
	const until = active ? now : answer.field_ms;
	const at = priceAt(line, until, answer.price_at_release);
	return { answer, active, leftMs: active ? answer.field_ms - now : 0, totalMs, askerSeat, waiting, move: change(answer.price_at_release, at), priceAtField: at };
}

export type Podium =
	| { mode: 'briefing' }
	| { mode: 'waiting' }
	| { mode: 'pending'; pending: NonNullable<EcPublic['pending']>; last: Answer | null }
	| { mode: 'answer'; answer: Answer; next: EcPublic['pending'] }
	| { mode: 'reveal' };

/** What the podium shows. An answer still under embargo stays up even when the next question
 *  is already with the executive: the embargo is the moment to watch. */
export function podium(pub: EcPublic, now: number): Podium {
	const phase = pub.clock.phase;
	if (phase === 'reveal' && pub.truth) return { mode: 'reveal' };
	if (phase === 'briefing') return { mode: 'briefing' };
	const last = pub.answers.at(-1) ?? null;
	const pending = pub.pending && (!last || pub.pending.no > last.no) ? pub.pending : null;
	if (last && (!pending || now < last.field_ms)) return { mode: 'answer', answer: last, next: pending };
	if (pending) return { mode: 'pending', pending, last };
	return { mode: 'waiting' };
}

/** How big the answer is set: it is the largest text on screen, but a 400-character answer must
 *  still fit the podium. */
export function answerSize(text: string): 'xl' | 'lg' | 'md' | 'sm' {
	const n = text.length;
	if (n <= 110) return 'xl';
	if (n <= 200) return 'lg';
	if (n <= 300) return 'md';
	return 'sm';
}

export const SPEECH_WPS = 9;

/** How many words of an answer have been spoken `elapsedMs` after its release. */
export function wordsSpoken(text: string, elapsedMs: number, wps = SPEECH_WPS): number {
	const total = text.split(/\s+/).filter(Boolean).length;
	if (elapsedMs <= 0) return 0;
	return Math.min(total, Math.floor((elapsedMs / 1000) * wps) + 1);
}

/** Words for how an answer got out. */
export function outcomeWords(o: Outcome): { tag: string; tone: 'ok' | 'warn' | 'bad' } {
	if (o === 'retry_pass') return { tag: 'Second try: the referee stopped the first answer', tone: 'warn' };
	if (o === 'refusal') return { tag: 'Refused: the referee stopped both answers', tone: 'bad' };
	return { tag: 'Passed the referee', tone: 'ok' };
}

// --- The seats ---

export type Heard = 'asked' | 'heard' | 'waiting' | 'none';

export interface SeatRow {
	seat_id: string;
	name: string;
	rank: number;
	value: number;
	delta: number;
	position: number;
	say: string;
	heard: Heard;
	/** Until it hears the latest answer, while waiting. */
	waitMs: number;
	/** An analyst call started for the latest answer and its line has not come back. */
	reading: boolean;
	/** Holding against the price move since the open (or against the truth, once known). */
	wrong: boolean;
	won: number;
	spent: number;
	status: 'ok' | 'silent' | 'out';
	winner: boolean;
}

/** When each seat received an answer: the asker at release, everyone else at the field time. */
export function receivedAt(a: Answer, seatId: string): number {
	return a.asker.kind === 'seat' && a.asker.id === seatId ? a.released_ms : a.field_ms;
}

export function seatRows(opts: {
	pub: EcPublic;
	now: number;
	events: DocEvent[];
	seatName: (id: string) => string;
	/** Seat id → whether its analyst trades on every answer (the entry's "reacts"). */
	reacts: (id: string) => boolean;
	agentDeadlineMs: number;
	/** The board to show: the held one while the truth card turns. */
	board: BoardRow[];
	/** The true value, when the viewer may know it. */
	truthV: number | null;
	/** Positions to show instead of the live ones: those held into the reveal. */
	positions?: Map<string, number> | null;
	/** The price the positions are judged from: the last trade before the reveal, else the mid. */
	mark?: number;
}): SeatRow[] {
	const { pub, now, events, seatName, reacts, agentDeadlineMs, board, truthV, positions = null } = opts;
	const mark = opts.mark ?? pub.market.mid;
	const last = pub.answers.at(-1) ?? null;
	const byId = new Map(pub.seats.map((s) => [s.seat_id, s]));
	const lastSay = new Map<string, number>();
	for (const e of events) if (e.kind === 'say' && e.seat_id) lastSay.set(e.seat_id, e.at_ms);
	const trading = pub.clock.phase === 'call' || pub.clock.phase === 'closing';
	const move = change(pub.call.open, pub.market.mid);
	return board.map((r) => {
		const s = byId.get(r.seat_id);
		const position = positions?.get(r.seat_id) ?? s?.position ?? 0;
		let heard: Heard = 'none';
		let waitMs = 0;
		let reading = false;
		if (last) {
			const at = receivedAt(last, r.seat_id);
			if (last.asker.kind === 'seat' && last.asker.id === r.seat_id) heard = 'asked';
			else if (now >= at) heard = 'heard';
			else {
				heard = 'waiting';
				waitMs = at - now;
			}
			if (trading && s?.status === 'ok' && heard !== 'waiting' && reacts(r.seat_id)) {
				const said = lastSay.get(r.seat_id) ?? -1;
				reading = now - at < agentDeadlineMs && said < at;
			}
		}
		const wrong =
			position !== 0 &&
			(truthV != null ? Math.sign(truthV - mark) !== 0 && Math.sign(position) !== Math.sign(truthV - mark) : Math.abs(move) >= 0.01 && Math.sign(position) !== Math.sign(move));
		return {
			seat_id: r.seat_id,
			name: seatName(r.seat_id),
			rank: r.rank,
			value: r.value,
			delta: r.delta,
			position,
			say: s?.say ?? '',
			heard,
			waitMs,
			reading,
			wrong,
			won: s?.won ?? 0,
			spent: s?.spent ?? 0,
			status: s?.status ?? 'ok',
			winner: r.status === 'winner'
		};
	});
}

/** Whether each seat's entry trades on every answer: its summary ends in "reacts" or "waits". */
export function reactsFrom(entries: { seat_id: string; summary: string }[]): (id: string) => boolean {
	const map = new Map(entries.map((e) => [e.seat_id, !/\bwaits\b/.test(e.summary)]));
	return (id) => map.get(id) ?? true;
}

// --- The reveal and its hold ---

/** How long the board waits after the truth event before it settles: the card turns, then the
 *  chart gaps to the true value. */
export const REVEAL_HOLD_MS = 2800;

export interface RevealView {
	truthAt: number | null;
	/** The card has not finished turning: hold the board at its last pre-reveal values. */
	holding: boolean;
	/** The card shows its face. */
	turned: boolean;
}

export function revealView(pub: EcPublic, events: DocEvent[], now: number, reduced: boolean): RevealView {
	if (pub.clock.phase !== 'reveal' || !pub.truth) return { truthAt: null, holding: false, turned: false };
	const e = events.findLast((x) => x.kind === 'truth');
	const at = e?.at_ms ?? null;
	if (reduced || at == null) return { truthAt: at, holding: false, turned: true };
	const since = now - at;
	return { truthAt: at, holding: since < REVEAL_HOLD_MS, turned: since >= 600 };
}

/** The board as it stood just before the truth: each seat's value from its equity series, ranked
 *  again. Used while the card turns so the settled board does not give the truth away. */
export function boardBefore(board: BoardRow[], series: Record<string, Json[]>, before: number, startOf: (id: string) => number): BoardRow[] {
	const rows = board.map((r) => {
		let value = r.value;
		for (const p of arr(series[`equity:${r.seat_id}`])) {
			if (!Array.isArray(p) || typeof p[0] !== 'number' || typeof p[1] !== 'number') continue;
			if (p[0] >= before) break;
			value = p[1];
		}
		const start = startOf(r.seat_id);
		return { ...r, value, delta: value - start, label: credits(value) };
	});
	rows.sort((a, b) => b.value - a.value || a.rank - b.rank);
	return rows.map((r, i) => ({ ...r, rank: i + 1 }));
}

/** The call's best and worst seats by this call's change, among those still in. */
export function bestWorst(board: BoardRow[]): { best: BoardRow | null; worst: BoardRow | null } {
	const live = board.filter((r) => r.status !== 'out');
	if (!live.length) return { best: null, worst: null };
	let best = live[0];
	let worst = live[0];
	for (const r of live) {
		if (r.delta > best.delta) best = r;
		if (r.delta < worst.delta) worst = r;
	}
	return { best, worst: worst === best ? null : worst };
}

export interface SettleRow {
	seat_id: string;
	position: number;
	/** What the position made or lost from the last price before the reveal to the true value. */
	gain: number;
}

/** Each position held into the reveal settled at the true value, biggest swing first. */
export function settleRows(positions: Map<string, number>, lastPrice: number, v: number): SettleRow[] {
	return [...positions]
		.filter(([, p]) => p !== 0)
		.map(([seat_id, position]) => ({ seat_id, position, gain: position * (v - lastPrice) }))
		.sort((a, b) => Math.abs(b.gain) - Math.abs(a.gain));
}

/** The last traded price before the halt: the end of the price line, else the mid. */
export function lastBeforeReveal(line: [number, number][], truthAt: number | null, fallback: number): number {
	if (!line.length) return fallback;
	return truthAt == null ? line[line.length - 1][1] : priceAt(line, truthAt - 1, line[line.length - 1][1]);
}

// --- The auction ---

export interface SlotRow {
	slot: number;
	at_ms: number;
	amount: number;
	bidders: number;
	kind: 'seat' | 'spectator' | 'house';
	name: string;
	seatId: string | null;
	/** Won for more than twice the slot before it. */
	big: boolean;
	second: number | null;
}

/** Closed slots, newest first, from the `slot_won` and `slot_house` events. */
export function slotRows(events: DocEvent[]): SlotRow[] {
	const out: SlotRow[] = [];
	let prev: number | null = null;
	for (const e of events) {
		const d = obj(e.data);
		if (e.kind === 'slot_won') {
			const asker = readAsker(d.asker);
			const amount = num(d.amount);
			out.push({
				slot: num(d.slot),
				at_ms: e.at_ms,
				amount,
				bidders: num(d.bidders, 1),
				kind: asker.kind,
				name: asker.name,
				seatId: asker.kind === 'seat' ? asker.id : null,
				big: prev != null && prev > 0 && amount > 2 * prev,
				second: numOrNull(d.second)
			});
			prev = amount;
		} else if (e.kind === 'slot_house') {
			out.push({ slot: num(d.slot), at_ms: e.at_ms, amount: 0, bidders: 0, kind: 'house', name: 'The house', seatId: null, big: false, second: null });
		}
	}
	return out.reverse();
}

// --- The transcript ---

export interface TranscriptRow {
	answer: Answer;
	/** The mid's move from release to when the field heard it. */
	move: number;
	embargoed: boolean;
	blocked: number;
}

export function transcript(answers: Answer[], line: [number, number][], now: number, events: DocEvent[]): TranscriptRow[] {
	const blocked = new Map<number, number>();
	for (const e of events) if (e.kind === 'blocked') blocked.set(num(obj(e.data).no), (blocked.get(num(obj(e.data).no)) ?? 0) + 1);
	return [...answers].reverse().map((a) => {
		const until = Math.min(now, a.field_ms);
		return { answer: a, move: change(a.price_at_release, priceAt(line, until, a.price_at_release)), embargoed: now < a.field_ms, blocked: blocked.get(a.no) ?? 0 };
	});
}

// --- The crowd ---

export function crowdLean(position: number): { side: Side; words: string } {
	const side = sideOf(position);
	return { side, words: side === 'flat' ? 'flat' : `net ${side} ${Math.abs(Math.round(position))}` };
}

// --- Banner moments ---

const HOLD = { stage: 2600, big: 2800, block: 2600, lift: 3000, out: 2600, end: 3400, winner: 4600 };

export function ecMoments(
	events: DocEvent[],
	afterId: number,
	opts: { seatName: (id: string | null) => string; line: [number, number][]; answers: Answer[]; winner: string | null; max?: number }
): Moment[] {
	const out: Moment[] = [];
	let prevWin: number | null = null;
	for (const e of events) {
		const d = obj(e.data);
		if (e.kind === 'slot_won') {
			const amount = num(d.amount);
			const big = prevWin != null && prevWin > 0 && amount > 2 * prevWin;
			prevWin = amount;
			if (e.id <= afterId || !big) continue;
			const who = readAsker(d.asker);
			out.push({ id: `ec-${e.id}`, kind: 'good', title: `Slot ${num(d.slot)} · ${credits(amount)}`, subtitle: `${askerName(who)} pays over twice the last slot · ${num(d.bidders, 1)} sealed bids`, seatId: who.kind === 'seat' ? who.id : null, ms: HOLD.big });
			continue;
		}
		if (e.id <= afterId) continue;
		const id = `ec-${e.id}`;
		switch (e.kind) {
			case 'stage_started':
				out.push({ id, kind: 'stage', title: e.text.split(':')[0] || 'New call', subtitle: e.text.split(':').slice(1).join(':').trim() || e.text, seatId: null, ms: HOLD.stage });
				break;
			case 'blocked': {
				const attempt = num(d.attempt, 1);
				out.push({
					id,
					kind: 'ruling',
					title: 'Referee stops the answer',
					subtitle: attempt >= 2 ? `Answer ${num(d.no)}: stopped twice, the executive must refuse` : `Answer ${num(d.no)}: not true or gives the secret away · one more try`,
					seatId: null,
					ms: HOLD.block
				});
				break;
			}
			case 'embargo_lifted': {
				const a = opts.answers.find((x) => x.no === num(d.no));
				if (!a) break;
				const move = change(a.price_at_release, priceAt(opts.line, e.at_ms, a.price_at_release));
				if (Math.abs(move) < 0.03) break;
				const knew = a.asker.kind === 'seat' ? `only ${a.asker.name} and the crowd knew` : 'only the crowd knew';
				out.push({ id, kind: 'news', title: `${pct(move)} before the field heard`, subtitle: `Answer ${a.no}: ${knew}`, seatId: a.asker.kind === 'seat' ? a.asker.id : null, ms: HOLD.lift });
				break;
			}
			case 'eliminated': {
				const seat = typeof d.seat_id === 'string' ? d.seat_id : e.seat_id;
				out.push({ id, kind: 'eliminated', title: 'Out', subtitle: e.text.replace(/\.$/, ''), seatId: seat, ms: HOLD.out });
				break;
			}
			case 'stage_ended': {
				const best = obj(d.best);
				const worst = obj(d.worst);
				const parts = [best.name ? `best ${str(best.name)} ${signedCredits(num(best.change))}` : '', worst.name ? `worst ${str(worst.name)} ${signedCredits(num(worst.change))}` : ''].filter(Boolean);
				out.push({ id, kind: 'info', title: `Call ${num(d.call, 1)} over`, subtitle: parts.join(' · '), seatId: null, ms: HOLD.end });
				if (opts.winner) out.push({ id: `${id}-win`, kind: 'winner', title: 'Winner', subtitle: opts.winner, seatId: null, ms: HOLD.winner });
				break;
			}
		}
	}
	return out.slice(-(opts.max ?? 3));
}

// --- Between calls and the finish ---

export interface StandingRow {
	seat_id: string;
	name: string;
	rank: number;
	bankroll: number;
	/** The latest call's change. */
	last: number;
	/** Over the match, against the starting bankroll. */
	total: number;
	/** Bankroll after each call so far, from the start. */
	path: number[];
	out: boolean;
	winner: boolean;
}

/** Standings after the calls that have ended (`upTo` stages, counted from 0), from the match's
 *  results, falling back to the live board for the call that just ended. */
export function standings(
	results: ModuleStageResult[] | null | undefined,
	upTo: number,
	board: BoardRow[],
	seatName: (id: string) => string,
	start: number,
	finished: boolean
): StandingRow[] {
	const done = (results ?? []).filter((r) => !r.voided && r.stage <= upTo).sort((a, b) => a.stage - b.stage);
	const paths = new Map<string, number[]>();
	for (const r of done) {
		for (const row of r.rows) {
			const d = readDetail(row.detail);
			const p = paths.get(row.seat_id) ?? [start];
			p.push(d.bankroll);
			paths.set(row.seat_id, p);
		}
	}
	const latest = done.at(-1);
	const haveLatest = latest && latest.stage === upTo;
	const rows = board.map((b) => {
		const path = paths.get(b.seat_id) ?? [start];
		const fromResult = haveLatest ? latest.rows.find((r) => r.seat_id === b.seat_id) : null;
		const bankroll = fromResult ? readDetail(fromResult.detail).bankroll : b.value;
		if (!haveLatest) path.push(bankroll);
		return {
			seat_id: b.seat_id,
			name: seatName(b.seat_id),
			rank: fromResult?.rank ?? b.rank,
			bankroll,
			last: fromResult ? fromResult.score : b.delta,
			total: bankroll - start,
			path,
			out: b.status === 'out' || (fromResult?.eliminated ?? false),
			winner: false
		};
	});
	rows.sort((a, b) => a.rank - b.rank);
	if (finished && rows.length) rows[0].winner = true;
	return rows;
}

export function readDetail(detail: Json): ResultDetail {
	const d = obj(detail);
	return {
		trading: num(d.trading),
		bids: num(d.bids),
		refunds: num(d.refunds),
		won: num(d.won),
		heard_first: num(d.heard_first),
		final_position: num(d.final_position),
		bankroll: num(d.bankroll),
		previous_bankroll: num(d.previous_bankroll),
		match_bids: num(d.match_bids),
		silent_calls: num(d.silent_calls)
	};
}

export function readSummary(summary: Json): ResultSummary {
	const s = obj(summary);
	const c = obj(s.crowd);
	const best = obj(c.best);
	const bq = obj(s.best_question);
	const l = obj(s.ledger);
	return {
		company: str(s.company),
		ticker: str(s.ticker),
		kind: str(s.kind, 'quiet'),
		tone: toneOf(s.tone),
		open: num(s.open),
		v: num(s.v),
		last_before_reveal: numOrNull(s.last_before_reveal),
		answers: num(s.answers),
		refusals: num(s.refusals),
		blocked: num(s.blocked),
		pot: num(s.pot),
		house: num(s.house),
		crowd: {
			extracted: num(c.extracted),
			best: typeof best.spectator_id === 'string' ? { spectator_id: best.spectator_id, name: str(best.name), extracted: num(best.extracted) } : null
		},
		best_question: typeof bq.no === 'number' ? { no: bq.no, asker: readAsker(bq.asker), move_pct: num(bq.move_pct) } : null,
		ledger: s.ledger != null ? { conserved: l.conserved === true, total: num(l.total), expected: num(l.expected) } : null
	};
}

/** Whether the stage on screen has ended: its `stage_ended` event is in. */
export function stageEnded(events: DocEvent[]): boolean {
	return events.some((e) => e.kind === 'stage_ended');
}

// --- The crowd's controls ---

/** Why a trade cannot be sent, in plain words, or null. */
export function tradeProblem(me: SpectatorMine, pub: EcPublic, side: 'buy' | 'sell', qty: number, s: EcSettings): string | null {
	if (pub.clock.phase !== 'call' && pub.clock.phase !== 'closing') return pub.clock.phase === 'briefing' ? 'Trading opens when the questions start.' : 'Trading has stopped for the reveal.';
	if (!Number.isInteger(qty) || qty < 1 || qty > s.crowd_max_order) return `An order is 1 to ${s.crowd_max_order} tokens.`;
	const after = me.position + (side === 'buy' ? qty : -qty);
	if (Math.abs(after) > me.limit && Math.abs(after) > Math.abs(me.position)) return `You may hold at most ${me.limit} tokens either way.`;
	return null;
}

/** Why a bid cannot be sent, in plain words, or null. */
export function bidProblem(pub: EcPublic, s: EcSettings, slot: number | null, amount: number, question: string): string | null {
	if (!s.crowd_bids) return 'The crowd cannot bid in this match.';
	if (slot == null || !pub.slot) return 'No slot is open for bids right now.';
	if (!Number.isInteger(amount) || amount < 0) return 'A bid is a whole number of credits.';
	if (amount > 0 && amount < s.min_bid) return `The least bid is ${credits(s.min_bid)}.`;
	if (amount > 0 && !question.trim()) return 'Write the question you want asked.';
	if (bytes(question) > s.question_bytes) return `The question is too long: ${bytes(question)} of ${s.question_bytes} bytes.`;
	return null;
}

/** The slots a spectator may still bid on: the open one and those after it in this call. */
export function biddableSlots(pub: EcPublic): number[] {
	if (!pub.slot) return [];
	const out: number[] = [];
	for (let n = pub.slot.no; n <= pub.slot.of; n++) out.push(n);
	return out;
}

const REFUSALS: Record<string, string> = {
	closed: 'Trading is closed right now.',
	limit: 'That would take you past your position limit, or risk more than your balance could cover at the worst true value.',
	qty: 'That order size is not allowed.',
	slot_closed: 'That slot has already closed.',
	min_bid: 'That bid is below the least bid.',
	funds: 'You could not pay that bid at every possible true value. Bid less, or close some of your position.',
	question: 'The question is empty once cleaned up. Write it in plain words.',
	crowd_bids_off: 'The crowd cannot bid in this match.',
	not_open: 'That slot is not open.',
	phase: 'Not in this part of the call.',
	not_allowed: 'Seats act only through their analyst.'
};

/** The game's refusal ("funds: you could not pay…") in plain words. */
export function refusalWords(message: string): string {
	const m = /^\s*(?:[A-Za-z ]+:\s*)?([a-z_]+):\s*(.*)$/s.exec(message);
	if (!m) return message;
	return REFUSALS[m[1]] ?? message;
}

// --- The entry ---

export interface EntryOptions {
	max_bid_pct: number;
	position_pct: number;
	react: boolean;
}

export function readEntryOptions(options: Record<string, unknown> | null | undefined): EntryOptions {
	const o = obj(options);
	return {
		max_bid_pct: Math.max(0, Math.min(25, Math.round(num(o.max_bid_pct, 5)))),
		position_pct: Math.max(10, Math.min(100, Math.round(num(o.position_pct, 100)))),
		react: o.react !== false
	};
}

/** The summary the game will give the entry: "Brief, 412 bytes · bids ≤ 5% · position 100% · reacts",
 *  or "never bids" at 0%. */
export function entrySummary(textBytes: number, o: EntryOptions): string {
	return `Brief, ${textBytes} bytes · ${o.max_bid_pct === 0 ? 'never bids' : `bids ≤ ${o.max_bid_pct}%`} · position ${o.position_pct}% · ${o.react ? 'reacts' : 'waits'}`;
}

/** What the knobs mean for a given bankroll and position cap, in plain words. */
export function entryWords(o: EntryOptions, bankroll: number, maxPosition: number): string[] {
	return [
		o.max_bid_pct === 0 ? 'Never bids: it only listens and trades.' : `Bids at most ${credits((bankroll * o.max_bid_pct) / 100)} for a question at a ${credits(bankroll)} bankroll.`,
		`Holds at most ${Math.max(1, Math.round((maxPosition * o.position_pct) / 100))} tokens long or short.`,
		o.react ? 'Trades on every answer the moment it hears it, and on the regular clock.' : 'Trades only on the regular clock, not on each answer.'
	];
}
