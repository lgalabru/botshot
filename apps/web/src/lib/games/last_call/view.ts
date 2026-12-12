// Last Call's document read into typed shapes with safe defaults, and the pure functions that
// turn it into what the components draw: the chart of the launch and the hour after the cut, the
// fact sheet, the three answers with their base rates, the stake bars and what each would pay,
// the agents' race, the history of hands, banner moments and the spectator's stake control.
// No Svelte here, so all of it is unit-tested.

import type { DocEvent, Json, ModuleStageResult, Settings } from '../../api/types.ts';
import type { CandleBar } from '../../show/candles.ts';
import type { Moment } from '../../show/moments.ts';
import type {
	Agent,
	Answer,
	BoardRow,
	Candle,
	CrowdRow,
	FieldRow,
	Flow,
	Hand,
	HistoryRow,
	LargeTrade,
	LcAdmin,
	LcPublic,
	LcSettings,
	Payout,
	Phase,
	Pool,
	ResultDetail,
	ResultSummary,
	SeatMine,
	SpectatorMine,
	Split,
	Status,
	Usage,
	Wallet,
	Winner,
	Wrong
} from './types.ts';

// --- Reading ---

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (v != null && typeof v === 'object' && !Array.isArray(v) ? (v as Obj) : {});
const arr = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
const num = (v: unknown, d = 0): number => (typeof v === 'number' && Number.isFinite(v) ? v : d);
const numOrNull = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null);
const str = (v: unknown, d = ''): string => (typeof v === 'string' ? v : d);
const strOrNull = (v: unknown): string | null => (typeof v === 'string' ? v : null);
const status = (v: unknown): Status => (v === 'out' || v === 'winner' ? v : 'in');
const PHASES: readonly Phase[] = ['deal', 'betting', 'closed', 'playback', 'payout', 'break', 'over'];
const phase = (v: unknown): Phase => (PHASES.includes(v as Phase) ? (v as Phase) : 'break');

export const ANSWERS: readonly Answer[] = ['down', 'between', 'up'];
const answer = (v: unknown): Answer => (v === 'down' || v === 'up' ? v : 'between');

export function readSplit(v: unknown): Split {
	const s = obj(v);
	return { down: num(s.down), between: num(s.between), up: num(s.up) };
}
const splitOrNull = (v: unknown): Split | null => (v != null && typeof v === 'object' ? readSplit(v) : null);

/**
 * The game marks a player out as soon as their stack is zero, which from the close to the payout
 * includes anyone who staked everything. Chips still on the table mean all in, not out.
 */
function notOutWhileStaked<S extends string>(st: S | 'out', stakes: Split | null, busted: number | null): S | 'in' | 'out' {
	return st === 'out' && busted == null && stakes != null && stakes.down + stakes.between + stakes.up > 0 ? 'in' : st;
}
export const splitTotal = (s: Split): number => s.down + s.between + s.up;

function readCandle(v: unknown): Candle | null {
	const c = arr(v);
	if (c.length < 5 || !c.slice(0, 5).every((x) => typeof x === 'number' && Number.isFinite(x))) return null;
	return [c[0], c[1], c[2], c[3], c[4], num(c[5])] as Candle;
}

function readFlow(v: unknown): Flow {
	const f = obj(v);
	return {
		window_s: num(f.window_s),
		trades: num(f.trades),
		dust: num(f.dust),
		buys: num(f.buys),
		sells: num(f.sells),
		buy_usd: num(f.buy_usd),
		sell_usd: num(f.sell_usd),
		traders: num(f.traders),
		buyers: num(f.buyers),
		sellers: num(f.sellers),
		top3_buy_share: num(f.top3_buy_share),
		wallets: arr(f.wallets)
			.map((x): Wallet | null => {
				const w = obj(x);
				return typeof w.w === 'string'
					? { w: w.w, buys: num(w.buys), sells: num(w.sells), buy_usd: num(w.buy_usd), sell_usd: num(w.sell_usd), first_s: num(w.first_s) }
					: null;
			})
			.filter((w) => w != null),
		largest: arr(f.largest)
			.map((x): LargeTrade | null => {
				const t = obj(x);
				return typeof t.usd === 'number' ? { t_s: num(t.t_s), side: t.side === 'sell' ? 'sell' : 'buy', usd: t.usd, w: str(t.w, 'other') } : null;
			})
			.filter((t) => t != null)
	};
}

function readHand(v: unknown): Hand | null {
	const h = obj(v);
	if (typeof h.number !== 'number') return null;
	return {
		number: h.number,
		of: num(h.of, h.number),
		shown_min: num(h.shown_min, 10),
		candles: arr(h.candles)
			.map(readCandle)
			.filter((c) => c != null),
		flow: readFlow(h.flow)
	};
}

function readPool(v: unknown): Pool | null {
	if (v == null || typeof v !== 'object') return null;
	const p = obj(v);
	return { total: num(p.total), agents: readSplit(p.agents), crowd: readSplit(p.crowd), dead: num(p.dead), players: readSplit(p.players) };
}

function readPayout(v: unknown): Payout | null {
	if (v == null || typeof v !== 'object') return null;
	const p = obj(v);
	return {
		answer: answer(p.answer),
		pool: num(p.pool),
		winning: num(p.winning),
		multiple: numOrNull(p.multiple),
		rolled: p.rolled === true,
		returned: p.returned === true,
		winners: num(p.winners),
		top: arr(p.top)
			.map((x): Winner | null => {
				const w = obj(x);
				return typeof w.pid === 'string' ? { pid: w.pid, name: str(w.name, w.pid), won: num(w.won) } : null;
			})
			.filter((w) => w != null),
		confidently_wrong: arr(p.confidently_wrong)
			.map((x): Wrong | null => {
				const w = obj(x);
				return typeof w.pid === 'string' ? { pid: w.pid, name: str(w.name, w.pid), lost: num(w.lost), share: num(w.share), on: answer(w.on) } : null;
			})
			.filter((w) => w != null)
	};
}

function readAgent(v: unknown): Agent | null {
	const a = obj(v);
	if (typeof a.seat_id !== 'string') return null;
	const st = obj(a.stats);
	return {
		seat_id: a.seat_id,
		name: str(a.name, a.seat_id),
		entry: str(a.entry),
		stack: num(a.stack),
		status: notOutWhileStaked(status(a.status), splitOrNull(a.stakes), numOrNull(a.busted_hand)),
		staked: a.staked === true,
		stakes: splitOrNull(a.stakes),
		dead: a.dead === true,
		reason: strOrNull(a.reason),
		say: strOrNull(a.say),
		last_net: numOrNull(a.last_net),
		busted_hand: numOrNull(a.busted_hand),
		stats: { right: num(st.right), wrong: num(st.wrong), dead: num(st.dead) }
	};
}

export function readPublic(pub: Json): LcPublic {
	const p = obj(pub);
	const c = obj(p.clock);
	const l = obj(p.level);
	const n = obj(p.counts);
	const r = obj(p.reveal);
	return {
		clock: { phase: phase(c.phase), label: str(c.label), ends_in_ms: numOrNull(c.ends_in_ms), stage_ends_in_ms: numOrNull(c.stage_ends_in_ms) },
		board: arr(p.board)
			.map((v, i): BoardRow | null => {
				const b = obj(v);
				if (typeof b.seat_id !== 'string') return null;
				return { seat_id: b.seat_id, rank: num(b.rank, i + 1), value: num(b.value), label: str(b.label), delta: numOrNull(b.delta), status: status(b.status) };
			})
			.filter((b) => b != null),
		hand: readHand(p.hand),
		level: { level: num(l.level, 1), blind: num(l.blind), next_blind: num(l.next_blind), hands_to_next: numOrNull(l.hands_to_next) },
		counts: {
			// Counted from the agents themselves so one who went all in is not counted out mid-hand.
			agents_in: arr(p.agents).length ? arr(p.agents).map(readAgent).filter((a) => a != null && a.status !== 'out').length : num(n.agents_in),
			agents_total: num(n.agents_total),
			humans_in: num(n.humans_in),
			humans_seated: num(n.humans_seated),
			staked_agents: num(n.staked_agents),
			staked_humans: num(n.staked_humans),
			late_join_open: n.late_join_open === true
		},
		prior: readSplit(p.prior),
		carry: num(p.carry),
		pool: readPool(p.pool),
		reveal: typeof r.answer === 'string' ? { id: str(r.id), answer: answer(r.answer), ratio: num(r.ratio), drained_at_min: numOrNull(r.drained_at_min) } : null,
		payout: readPayout(p.payout),
		agents: arr(p.agents)
			.map(readAgent)
			.filter((a) => a != null),
		crowd_board: arr(p.crowd_board)
			.map((v, i): CrowdRow | null => {
				const x = obj(v);
				return typeof x.name === 'string'
					? { spectator_id: str(x.spectator_id), name: x.name, rank: num(x.rank, i + 1), stack: num(x.stack), status: x.status === 'out' ? 'out' : 'in' }
					: null;
			})
			.filter((x) => x != null),
		field: arr(p.field)
			.map((v): FieldRow | null => {
				const x = obj(v);
				return typeof x.pid === 'string' ? { pid: x.pid, name: str(x.name, x.pid), kind: x.kind === 'agent' ? 'agent' : 'human', stack: num(x.stack) } : null;
			})
			.filter((x) => x != null),
		history: arr(p.history)
			.map((v): HistoryRow | null => {
				const h = obj(v);
				return typeof h.hand === 'number'
					? {
							hand: h.hand,
							answer: answer(h.answer),
							ratio: num(h.ratio),
							pool: num(h.pool),
							multiple: numOrNull(h.multiple),
							split_agents: readSplit(h.split_agents),
							split_crowd: readSplit(h.split_crowd)
						}
					: null;
			})
			.filter((h) => h != null)
	};
}

/** A seat's own part, a spectator's own part, or null for anyone else. */
export function readMine(mine: Json | null): SeatMine | SpectatorMine | null {
	const m = obj(mine);
	if (typeof m.spectator_id === 'string') {
		const last = obj(m.last);
		return {
			kind: 'spectator',
			spectator_id: m.spectator_id,
			name: str(m.name, m.spectator_id),
			status: m.status === 'in' || m.status === 'out' ? m.status : 'watching',
			stack: num(m.stack),
			stake: splitOrNull(m.stake),
			changes_left: num(m.changes_left),
			min_stake: num(m.min_stake),
			max_stake: num(m.max_stake),
			from_hand: numOrNull(m.from_hand),
			last: typeof last.hand === 'number' ? { hand: last.hand, staked: num(last.staked), won: num(last.won), net: num(last.net) } : null,
			rank_crowd: numOrNull(m.rank_crowd),
			rank_field: numOrNull(m.rank_field)
		};
	}
	if (typeof m.seat_id === 'string') {
		const u = obj(m.usage);
		const c = obj(m.last_call);
		const st = c.status;
		return {
			kind: 'seat',
			seat_id: m.seat_id,
			usage: { calls: num(u.calls), tokens: num(u.tokens), cost_usd: numOrNull(u.cost_usd) },
			last_call:
				typeof st === 'string'
					? { status: st === 'invalid' || st === 'late' || st === 'failed' ? st : 'ok', latency_ms: num(c.latency_ms), error: strOrNull(c.error) }
					: null
		};
	}
	return null;
}

export function readAdmin(admin: Json | null): LcAdmin | null {
	if (admin == null || typeof admin !== 'object') return null;
	const a = obj(admin);
	const o = obj(a.hand_outcome);
	const l = obj(a.ledger);
	const stakes: Record<string, Split> = {};
	for (const [pid, s] of Object.entries(obj(a.stakes))) stakes[pid] = readSplit(s);
	const usage: Record<string, Usage> = {};
	for (const [seat, u] of Object.entries(obj(a.usage))) {
		const x = obj(u);
		usage[seat] = { calls: num(x.calls), tokens: num(x.tokens), cost_usd: numOrNull(x.cost_usd), late: num(x.late), invalid: num(x.invalid) };
	}
	return {
		deck: arr(a.deck).filter((x): x is string => typeof x === 'string'),
		hand_outcome: typeof o.answer === 'string' ? { ratio: num(o.ratio), drained_at_min: numOrNull(o.drained_at_min), answer: answer(o.answer) } : null,
		stakes,
		ledger: { stacks: num(l.stacks), pool: num(l.pool), carry: num(l.carry), minted: num(l.minted), ok: l.ok === true },
		usage
	};
}

export function readSettings(settings: Settings | null | undefined): LcSettings {
	const s = obj(settings);
	const sec = (k: string, d: number) => num(s[k], d) * 1000;
	return {
		hands: num(s.hands, 40),
		deal_ms: sec('deal_s', 8),
		betting_ms: sec('betting_s', 30),
		closed_ms: sec('closed_s', 5),
		playback_ms: sec('playback_s', 24),
		payout_ms: sec('payout_s', 12),
		break_ms: sec('break_s', 11),
		start_stack: num(s.start_stack, 1000),
		crowd_start: num(s.crowd_start, 1000),
		blind_start: num(s.blind_start, 20),
		hands_per_level: num(s.hands_per_level, 5),
		blind_max_level: num(s.blind_max_level, 10),
		late_join_hands: num(s.late_join_hands, 10),
		max_changes: num(s.max_changes, 5),
		mix_graduated: num(s.mix_graduated, 60),
		bank: str(s.bank, 'sample'),
		model: str(s.model, '')
	};
}

// --- Words and numbers ---

export function chips(n: number): string {
	return Math.round(n).toLocaleString('en-US');
}

/** "+120", "−45", "0", with a real minus sign so columns line up. */
export function signedChips(n: number): string {
	const r = Math.round(n);
	return r > 0 ? `+${chips(r)}` : r < 0 ? `−${chips(-r)}` : '0';
}

/** Chips in a tight space: 940 · 12.4k · 1.2M. */
export function shortChips(n: number): string {
	const a = Math.abs(n);
	if (a >= 1e6) return `${(n / 1e6).toFixed(a >= 1e7 ? 0 : 1)}M`;
	if (a >= 1e4) return `${(n / 1e3).toFixed(a >= 1e5 ? 0 : 1)}k`;
	return chips(n);
}

export function ordinal(n: number): string {
	const s = n % 100 >= 11 && n % 100 <= 13 ? 'th' : (['th', 'st', 'nd', 'rd'][n % 10] ?? 'th');
	return `${n}${s}`;
}

/** A price over the cut: "×0.96", "×3.8", "×12". */
export function ratioText(r: number): string {
	if (r <= 0) return '×0';
	if (r >= 10) return `×${Math.round(r)}`;
	if (r >= 1.995) return `×${r.toFixed(1)}`;
	return `×${r.toFixed(2)}`;
}

/** A payout multiple: "1.8×", "12×". */
export function multipleText(m: number): string {
	return m >= 10 ? `${Math.round(m)}×` : `${m.toFixed(1)}×`;
}

export function usd(n: number): string {
	const a = Math.abs(n);
	if (a >= 1e6) return `$${(n / 1e6).toFixed(1)}M`;
	if (a >= 1e4) return `$${Math.round(n / 1e3)}k`;
	return `$${Math.round(n).toLocaleString('en-US')}`;
}

/** Seconds into the launch as a clock: "3:11". */
export function mmss(s: number): string {
	const t = Math.max(0, Math.round(s));
	return `${Math.floor(t / 60)}:${String(t % 60).padStart(2, '0')}`;
}

const SMALL = ['zero', 'one', 'two', 'three', 'four', 'five', 'six', 'seven', 'eight', 'nine', 'ten', 'eleven', 'twelve'];
export const countWord = (n: number): string => SMALL[n] ?? String(n);

/** The three answers in the words a viewer reads. */
export const ANSWER_WORDS: Record<Answer, { title: string; short: string; band: string }> = {
	down: { title: 'Halved or worse', short: 'Down', band: 'below ×0.5' },
	between: { title: 'In between', short: 'Between', band: '×0.5 to ×2' },
	up: { title: 'Doubled or more', short: 'Up', band: 'above ×2' }
};

/** One colour per answer, everywhere: red for halved, blue for between, green for doubled. */
export const ANSWER_COLORS: Record<Answer, string> = { down: 'var(--down)', between: '#8ab4ff', up: 'var(--up)' };

/** Which answer a price over the cut falls in. */
export function answerFor(ratio: number): Answer {
	return ratio < 0.5 ? 'down' : ratio > 2 ? 'up' : 'between';
}

// --- The hand's rhythm ---

export type Step = 'deal' | 'betting' | 'closed' | 'playback' | 'payout';
export const STEPS: { id: Step; label: string }[] = [
	{ id: 'deal', label: 'Deal' },
	{ id: 'betting', label: 'Betting' },
	{ id: 'closed', label: 'Close' },
	{ id: 'playback', label: 'The hour' },
	{ id: 'payout', label: 'Payout' }
];

export function steps(p: Phase): { id: Step; label: string; state: 'done' | 'now' | 'next' }[] {
	const at = p === 'break' || p === 'over' ? STEPS.length : STEPS.findIndex((s) => s.id === p);
	return STEPS.map((s, i) => ({ ...s, state: i < at ? 'done' : i === at ? 'now' : 'next' }));
}

/** The whole length of the phase now running, for the countdown ring. */
export function phaseSpan(p: Phase, s: LcSettings): number | null {
	switch (p) {
		case 'deal':
			return s.deal_ms;
		case 'betting':
			return s.betting_ms;
		case 'closed':
			return s.closed_ms;
		case 'playback':
			return s.playback_ms;
		case 'payout':
			return s.payout_ms;
		case 'break':
			return Math.max(s.break_ms, 1000);
		default:
			return null;
	}
}

/** What the clock means in each phase, in a word or two. */
export function clockWord(p: Phase, handNumber: number): string {
	switch (p) {
		case 'deal':
			return 'Betting opens';
		case 'betting':
			return 'Betting closes';
		case 'closed':
			return 'The hour plays';
		case 'playback':
			return 'The answer';
		case 'payout':
			return 'Next hand';
		case 'break':
			return handNumber === 0 ? 'First hand' : 'Next hand';
		default:
			return 'Final';
	}
}

/** The blind and when it next doubles, in words for the top bar. */
export function blindWords(level: LcPublic['level'], maxLevel: number, over: boolean): string {
	if (over) return 'Final level';
	if (level.level >= maxLevel || level.hands_to_next == null) return 'Top level: it stays here';
	if (level.hands_to_next <= 0) return `${chips(level.next_blind)} from the next hand`;
	const h = level.hands_to_next;
	return `${chips(level.next_blind)} in ${h} ${h === 1 ? 'hand' : 'hands'}`;
}

// --- The chart ---

export interface ChartModel {
	/** The launch, minute by minute, up to the cut. */
	launch: CandleBar[];
	/** The hour after the cut, as far as it has played, in the launch's price units. */
	after: CandleBar[];
	/** The last close before the cut: the price every answer is measured against. */
	pCut: number;
	cut: number;
	end: number;
	domain: [number, number];
	/** Minute after the cut where the pool drained, once the playback has reached it. */
	drainedAt: number | null;
	/** The last price played, over the cut. */
	nowRatio: number | null;
	/** Up since the first trade: the last close over the first open. */
	sinceLaunch: number;
}

/** The reveal series' points for one hand: `[hand, min, o, h, l, c, vol]`. */
export function revealFor(series: Record<string, Json[]>, hand: number): Candle[] {
	const out: Candle[] = [];
	for (const p of series.reveal ?? []) {
		if (!Array.isArray(p) || p[0] !== hand) continue;
		const c = readCandle(p.slice(1));
		if (c) out.push(c);
	}
	return out;
}

/** The chart for a hand: the launch's candles, the cut, the ×0.5 and ×2 lines, and as much of
 *  the hour after as has played. The price range is fixed at the deal (it always holds both lines
 *  with room to spare), so the chart never jumps while the hour plays; a price beyond it is
 *  pinned to the edge. */
export function chartModel(hand: Hand, reveal: Candle[], horizon = 60): ChartModel {
	const candles = hand.candles;
	const pCut = candles.length ? candles[candles.length - 1][4] : 1;
	const launch: CandleBar[] = candles.map(([x, o, h, l, c, v]) => ({ x, o, h, l, c, v }));
	const after: CandleBar[] = [];
	let drainedAt: number | null = null;
	for (const [m, o, h, l, c, v] of reveal) {
		after.push({ x: hand.shown_min + m, o: o * pCut, h: h * pCut, l: l * pCut, c: c * pCut, v });
		if (drainedAt == null && (c <= 0 || l <= 0)) drainedAt = m;
	}
	const lows = launch.map((b) => b.l).filter((v) => v > 0);
	const highs = launch.map((b) => b.h);
	const lo = Math.min(pCut * 0.3, ...lows.map((v) => v / 1.15));
	const hi = Math.max(pCut * 4.6, ...highs.map((v) => v * 1.15));
	const first = candles.length ? candles[0][1] : 1;
	return {
		launch,
		after,
		pCut,
		cut: hand.shown_min,
		end: hand.shown_min + horizon,
		domain: [lo > 0 ? lo : pCut * 0.3, hi],
		drainedAt,
		nowRatio: reveal.length ? reveal[reveal.length - 1][4] : null,
		sinceLaunch: first > 0 ? pCut / first : 1
	};
}

// --- The fact sheet ---

export interface Fact {
	label: string;
	value: string;
	/** A plain sentence beneath, or null. */
	note: string | null;
	/** Drawn in the warning colour: a fact worth a second look, never advice. */
	flag: boolean;
}

/** The trades before the cut as a short fact sheet: plain statements, never advice. */
export function factSheet(hand: Hand): Fact[] {
	const f = hand.flow;
	const out: Fact[] = [];
	const mins = Math.max(1, Math.round(f.window_s / 60));
	out.push({ label: 'Traders', value: chips(f.traders), note: `${chips(f.buyers)} bought, ${chips(f.sellers)} sold`, flag: false });
	out.push({
		label: 'Buys · sells',
		value: `${chips(f.buys)} · ${chips(f.sells)}`,
		note: `${usd(f.buy_usd)} in, ${usd(f.sell_usd)} out`,
		flag: false
	});
	const top3 = Math.round(f.top3_buy_share * 100);
	out.push({
		label: 'Top 3 buyers',
		value: `${top3} %`,
		note: top3 >= 50 ? `three wallets did ${top3 >= 95 ? 'nearly all' : 'most'} of the buying` : 'of all the buying',
		flag: top3 >= 50
	});
	const dustShare = f.dust + f.trades > 0 ? f.dust / (f.dust + f.trades) : 0;
	out.push({
		label: 'Dust',
		value: chips(f.dust),
		note: f.dust ? `trades under $1${dustShare >= 0.3 ? `, ${Math.round(dustShare * 100)} % of the tape` : ''}` : 'no trades under $1',
		flag: dustShare >= 0.4
	});
	const big = largestTrade(f);
	if (big) out.push({ label: 'Largest trade', value: `${big.side === 'buy' ? 'Buy' : 'Sell'} ${usd(big.usd)}`, note: `${big.w === 'other' ? 'a wallet' : big.w} at ${mmss(big.t_s)}`, flag: false });
	else out.push({ label: 'Trades', value: chips(f.trades), note: `in ${mins} min`, flag: false });
	return out;
}

export function largestTrade(f: Flow): LargeTrade | null {
	return f.largest.reduce<LargeTrade | null>((best, t) => (!best || t.usd > best.usd ? t : best), null);
}

/** The biggest wallet in a sentence, or null: "W1 bought $6,020 and sold $5,800". */
export function walletLine(f: Flow): string | null {
	const w = [...f.wallets].sort((a, b) => b.buy_usd + b.sell_usd - (a.buy_usd + a.sell_usd))[0];
	if (!w) return null;
	const parts = [];
	if (w.buy_usd > 0) parts.push(`bought ${usd(w.buy_usd)}`);
	if (w.sell_usd > 0) parts.push(`sold ${usd(w.sell_usd)}`);
	if (!parts.length) return null;
	return `Largest wallet ${w.w} ${parts.join(' and ')}, from ${mmss(w.first_s)}`;
}

// --- The answers and the pool ---

export interface AnswerRow {
	answer: Answer;
	title: string;
	band: string;
	/** The bank's share, %. */
	prior: number;
	agents: number;
	crowd: number;
	total: number;
	players: number;
	/** What one chip on this answer pays if it is right: pool over the chips on it. Null with none. */
	pays: number | null;
	/** Of the largest answer's chips, 0 to 1, for the bar. */
	scale: number;
	right: boolean | null;
}

export function answerRows(prior: Split, pool: Pool | null, right: Answer | null): AnswerRow[] {
	const totals = ANSWERS.map((a) => (pool ? pool.agents[a] + pool.crowd[a] : 0));
	const top = Math.max(1, ...totals);
	return ANSWERS.map((a, i) => ({
		answer: a,
		title: ANSWER_WORDS[a].title,
		band: ANSWER_WORDS[a].band,
		prior: prior[a],
		agents: pool?.agents[a] ?? 0,
		crowd: pool?.crowd[a] ?? 0,
		total: totals[i],
		players: pool?.players[a] ?? 0,
		pays: pool && totals[i] > 0 ? pool.total / totals[i] : null,
		scale: totals[i] / top,
		right: right == null ? null : right === a
	}));
}

// --- Agents ---

export interface AgentRow extends Agent {
	rank: number;
	/** Stack over the largest stack in, 0 to 1, for the race bar. */
	share: number;
	/** The answer it put the most on this hand, once stakes are shown. */
	pick: Answer | null;
	total: number;
}

export function agentRows(pub: LcPublic): AgentRow[] {
	const rank = new Map(pub.board.map((b) => [b.seat_id, b.rank]));
	const top = Math.max(1, ...pub.agents.map((a) => a.stack));
	return pub.agents
		.map((a) => {
			const total = a.stakes ? splitTotal(a.stakes) : 0;
			const pick = a.stakes && total > 0 ? ANSWERS.reduce((best, x) => (a.stakes![x] > a.stakes![best] ? x : best), 'down' as Answer) : null;
			return { ...a, rank: rank.get(a.seat_id) ?? 99, share: a.stack / top, pick, total };
		})
		.sort((x, y) => x.rank - y.rank);
}

/** Each agent's stack after every payout: x is the hand, from 0 (the start). */
export function stackLines(series: Record<string, Json[]>, seatIds: string[]): Map<string, [number, number][]> {
	const out = new Map<string, [number, number][]>(seatIds.map((id) => [id, []]));
	for (const p of series.stacks ?? []) {
		if (!Array.isArray(p) || typeof p[0] !== 'number') continue;
		const hand = p[0];
		seatIds.forEach((id, i) => {
			const v = p[1 + i];
			if (typeof v !== 'number') return;
			const line = out.get(id)!;
			if (line.length && line[line.length - 1][0] === hand) line[line.length - 1] = [hand, v];
			else line.push([hand, v]);
		});
	}
	return out;
}

// --- History ---

export interface HistoryTile extends HistoryRow {
	drained: boolean;
	ratioLabel: string;
}

export function historyTiles(rows: HistoryRow[]): HistoryTile[] {
	return rows.map((h) => ({ ...h, drained: h.answer === 'down' && h.ratio <= 0, ratioLabel: h.ratio <= 0 ? 'drained' : ratioText(h.ratio) }));
}

/** How the answers have come up so far, from the `pool` series (`[hand, pool, answer_index,
 *  multiple]`, every payout of the match), so it counts past the ten hands the history keeps.
 *  A hand paid twice (never, but a replay seek can repeat a point) counts once. */
export function tally(series: Record<string, Json[]>): Split {
	const out: Split = { down: 0, between: 0, up: 0 };
	const seen = new Set<number>();
	for (const p of series.pool ?? []) {
		if (!Array.isArray(p) || typeof p[0] !== 'number' || typeof p[2] !== 'number' || seen.has(p[0])) continue;
		const a = ANSWERS[p[2]];
		if (!a) continue;
		seen.add(p[0]);
		out[a] += 1;
	}
	return out;
}

// --- The moment the pool drained, on the chart ---

/** The drain stamp's words: "Pool drained at +33 min". */
export const drainWords = (min: number): string => `Pool drained at +${min} min`;

// --- Moments ---

const HOLD = { stage: 2600, level: 2600, out: 3000, crowd: 2600, roll: 3000, big: 3200, wrong: 3200, drain: 2800, seating: 2200, last: 3400, winner: 6000, ruling: 2600 };

/**
 * Banners among the events newer than `afterId`: a rollover, a payout of five times or more,
 * confidently wrong, a drained pool (told at the payout, so the playback is not spoiled), an
 * agent out, a wave of people out, the blind going up, seating closing, the last agent standing,
 * a ruling and the winner with the best human. When more arrive at once than can be shown (a
 * busy payout, a reconnect or a seek), the ones that matter most are kept.
 */
export function lcMoments(events: DocEvent[], afterId: number, agents: Pick<Agent, 'seat_id' | 'name' | 'status'>[], max = 3): Moment[] {
	const out: Moment[] = [];
	for (let i = 0; i < events.length; i++) {
		const e = events[i];
		if (e.id <= afterId) continue;
		const d = obj(e.data);
		const id = `lc-${e.id}`;
		switch (e.kind) {
			case 'stage_started':
				out.push({ id, kind: 'stage', title: 'Last call', subtitle: e.text, seatId: null, ms: HOLD.stage });
				break;
			case 'blind_up':
				out.push({
					id,
					kind: 'level',
					title: `Blind up · ${chips(num(d.blind))}`,
					subtitle: d.cause === 'organizer' ? 'Set by the organizer. Everyone stakes at least this much.' : `Level ${num(d.level, 1)}. Everyone stakes at least this much.`,
					seatId: null,
					ms: HOLD.level
				});
				break;
			case 'late_join_closed':
				out.push({ id, kind: 'info', title: 'Seating closed', subtitle: 'No new players from here on.', seatId: null, ms: HOLD.seating });
				break;
			case 'rollover':
				out.push({ id, kind: 'news', title: 'Rollover', subtitle: e.text.replace(/\.$/, ''), seatId: null, ms: HOLD.roll });
				break;
			case 'paid': {
				// A drained pool is told here, once the playback has shown it.
				const hand = num(d.hand);
				const drained = events.slice(0, i).findLast((x) => x.kind === 'revealed' && num(obj(x.data).hand) === hand);
				const dmin = drained ? numOrNull(obj(drained.data).drained_at_min) : null;
				if (dmin != null) out.push({ id: `${id}-drain`, kind: 'eliminated', title: 'Pool drained', subtitle: `At +${dmin} min the liquidity was pulled. The answer is down.`, seatId: null, ms: HOLD.drain });
				const m = numOrNull(d.multiple);
				if (m != null && m >= 5) out.push({ id, kind: 'good', title: `${multipleText(m)} payout`, subtitle: e.text.replace(/\.$/, ''), seatId: null, ms: HOLD.big });
				break;
			}
			case 'confidently_wrong': {
				// One banner per hand: the first (largest) of the three.
				const hand = num(d.hand);
				const earlier = events.slice(0, i).some((x) => x.kind === 'confidently_wrong' && num(obj(x.data).hand) === hand && x.id > afterId);
				if (earlier) break;
				const pid = str(d.pid);
				const seat = pid.startsWith('seat:') ? pid.slice(5) : null;
				out.push({ id, kind: 'think', title: 'Confidently wrong', subtitle: e.text.replace(/\.$/, ''), seatId: seat, ms: HOLD.wrong });
				break;
			}
			case 'eliminated': {
				const seat = strOrNull(d.seat_id) ?? e.seat_id;
				out.push({ id, kind: 'eliminated', title: 'Agent out', subtitle: e.text.replace(/\.$/, ''), seatId: seat, ms: HOLD.out });
				if (num(d.rank) === 2) {
					const last = agents.find((a) => a.status !== 'out' && a.seat_id !== seat);
					if (last) out.push({ id: `${id}-last`, kind: 'winner', title: 'Last agent standing', subtitle: `${last.name} is the only agent left`, seatId: last.seat_id, ms: HOLD.last });
				}
				break;
			}
			case 'crowd_out': {
				const count = num(d.count);
				if (count >= 5) out.push({ id, kind: 'news', title: `${chips(count)} people out`, subtitle: `${chips(num(d.humans_in))} still in`, seatId: null, ms: HOLD.crowd });
				break;
			}
			case 'ruling':
				out.push({ id, kind: 'ruling', title: 'Ruling', subtitle: str(d.text, e.text), seatId: strOrNull(d.seat_id), ms: HOLD.ruling });
				break;
			case 'stage_ended':
				out.push({ id, kind: 'winner', title: 'Winner', subtitle: e.text.replace(/\.$/, ''), seatId: strOrNull(d.winner), ms: HOLD.winner });
				break;
		}
	}
	if (out.length <= max) return out;
	// Too many at once (a busy payout, a reconnect): keep the ones that matter most, newest first
	// among equals, and show them in the order they happened. The winner always stays.
	const keep = out
		.map((m, i) => ({ i, w: weight(m) }))
		.sort((a, b) => b.w - a.w || b.i - a.i)
		.filter((x, k) => k < max || out[x.i].kind === 'winner')
		.map((x) => x.i)
		.sort((a, b) => a - b);
	return keep.map((i) => out[i]);
}

/** How much a banner matters when only a few can be shown. */
function weight(m: Moment): number {
	if (m.kind === 'winner') return 9;
	if (m.id.endsWith('-drain') || m.kind === 'ruling') return 7;
	if (m.kind === 'eliminated' || m.kind === 'good' || m.title === 'Rollover') return 6;
	if (m.kind === 'level') return 5;
	if (m.kind === 'think') return 4;
	if (m.kind === 'info') return 3;
	return 2;
}

/** Events the banners must not see yet: the answer is held back until the hour has played. */
export function heldEvents(events: DocEvent[], phase: Phase): DocEvent[] {
	if (phase !== 'playback') return events;
	return events.filter((e) => e.kind !== 'revealed');
}

// --- The spectator's stake ---

export type StakeMode = 'one' | 'split';

/** The reason a stake cannot be sent, in plain words, or null when it can. */
export function stakeProblem(me: SpectatorMine, phase: Phase, stake: Split): string | null {
	if (me.status === 'watching') return 'Take a seat to play.';
	if (me.status === 'out') return 'You are out of chips.';
	if (phase !== 'betting') return 'Stakes are taken while betting is open.';
	if (me.changes_left <= 0) return 'You have used every change for this hand.';
	const total = splitTotal(stake);
	if (ANSWERS.some((a) => stake[a] < 0 || !Number.isInteger(stake[a]))) return 'Stakes are whole chips.';
	if (total <= 0) return 'Put some chips on an answer.';
	if (total < me.min_stake) return `Stake at least ${chips(me.min_stake)}: the blind.`;
	if (total > me.max_stake) return `You have ${chips(me.max_stake)} chips.`;
	return null;
}

/** Quick amounts for the stake: the blind, twice it, half the stack, all in. Unique, in range. */
export function quickAmounts(min: number, max: number): { label: string; value: number }[] {
	const raw = [
		{ label: 'Blind', value: min },
		{ label: '2× blind', value: min * 2 },
		{ label: 'Half', value: Math.floor(max / 2) },
		{ label: 'All in', value: max }
	];
	const seen = new Set<number>();
	return raw.filter((q) => {
		if (q.value < min || q.value > max || seen.has(q.value)) return false;
		seen.add(q.value);
		return true;
	});
}

/** A stake in words: "300 on In between", "200 down · 100 up". */
export function stakeWords(s: Split): string {
	const parts = ANSWERS.filter((a) => s[a] > 0);
	if (parts.length === 1) return `${chips(s[parts[0]])} on ${ANSWER_WORDS[parts[0]].title.toLowerCase()}`;
	return parts.map((a) => `${chips(s[a])} ${ANSWER_WORDS[a].short.toLowerCase()}`).join(' · ');
}

/** A stake in a few characters, for the organizer's long list: "237 down", "100 up · 40 between". */
export function stakeShort(s: Split): string {
	return ANSWERS.filter((a) => s[a] > 0)
		.map((a) => `${chips(s[a])} ${ANSWER_WORDS[a].short.toLowerCase()}`)
		.join(' · ');
}

const REFUSALS: Record<string, string> = {
	already_seated: 'You already have a seat.',
	late_join_closed: 'Seating is closed for this match. You can still watch.',
	stage_over: 'The match is over.',
	not_seated: 'Take a seat first.',
	out: 'You are out of chips.',
	betting_closed: 'Betting is closed. Wait for the next hand.',
	bad_stake: 'Put whole chips on at least one answer.',
	below_blind: 'That is below the blind.',
	over_stack: 'That is more than you have.',
	too_many_changes: 'You have used every change for this hand.'
};

/** The game's refusal in plain words. Messages are `code: detail`. */
export function refusalWords(message: string): string {
	const m = /^\s*(?:[A-Za-z ]+:\s*)?([a-z_]+):\s*(.*)$/s.exec(message);
	if (!m) return message;
	const [, code, rest] = m;
	const base = REFUSALS[code];
	if (!base) return message;
	if (code === 'below_blind') {
		const n = /min_stake\s+(\d+)/.exec(rest);
		return n ? `Stake at least ${chips(Number(n[1]))}: the blind.` : base;
	}
	if (code === 'over_stack') {
		const n = /stack\s+(\d+)/.exec(rest);
		return n ? `You have ${chips(Number(n[1]))} chips.` : base;
	}
	if (code === 'betting_closed' && /play from hand (\d+)/.test(rest)) {
		return `You play from hand ${/play from hand (\d+)/.exec(rest)![1]}.`;
	}
	return base;
}

// --- Results ---

export function readDetail(detail: Json): ResultDetail {
	const d = obj(detail);
	const b = obj(d.best_hand);
	return {
		stack: num(d.stack),
		peak: num(d.peak),
		busted_hand: numOrNull(d.busted_hand),
		played: num(d.played),
		right: num(d.right),
		wrong: num(d.wrong),
		dead: num(d.dead),
		staked: num(d.staked),
		won: num(d.won),
		best_hand: typeof b.hand === 'number' ? { hand: b.hand, won: num(b.won) } : null,
		confidently_wrong: num(d.confidently_wrong),
		calls: num(d.calls),
		late: num(d.late),
		invalid: num(d.invalid),
		failed: num(d.failed),
		tokens: num(d.tokens),
		cost_usd: numOrNull(d.cost_usd)
	};
}

export function readSummary(summary: Json): ResultSummary {
	const s = obj(summary);
	const bp = obj(s.biggest_pool);
	const bank = obj(s.bank);
	const crowd = obj(s.crowd);
	const best = obj(crowd.best_human);
	return {
		hands: num(s.hands),
		dealt: num(s.dealt),
		voided: num(s.voided),
		by: str(s.by, 'hands'),
		levels: num(s.levels, 1),
		rollovers: num(s.rollovers),
		returns: num(s.returns),
		biggest_pool: typeof bp.hand === 'number' ? { hand: bp.hand, pool: num(bp.pool), multiple: numOrNull(bp.multiple) } : null,
		outcomes: readSplit(s.outcomes),
		bank: { name: str(bank.name), digest: str(bank.digest) },
		deck_verified: s.deck_verified === true,
		hands_verified: num(s.hands_verified),
		ledger_ok: s.ledger_ok === true,
		agents_right_pct: numOrNull(s.agents_right_pct),
		crowd_right_pct: numOrNull(s.crowd_right_pct),
		crowd: {
			seated: num(crowd.seated),
			out: num(crowd.out),
			best_human: typeof best.name === 'string' ? { pid: str(best.pid), name: best.name, stack: num(best.stack) } : null,
			top: arr(crowd.top)
				.map((x) => {
					const t = obj(x);
					return typeof t.name === 'string' ? { pid: str(t.pid), name: t.name, stack: num(t.stack), right: num(t.right), played: num(t.played) } : null;
				})
				.filter((t) => t != null)
		}
	};
}

export function finalResult(results: ModuleStageResult[] | null | undefined): ModuleStageResult | null {
	return (results ?? []).findLast((r) => !r.voided) ?? null;
}

export const BY_WORDS: Record<string, string> = {
	hands: 'every hand was played',
	field: 'fewer than two players were left'
};

// --- The lobby and the entry ---

export interface BlindRow {
	level: number;
	fromHand: number;
	blind: number;
}

/** The blind schedule over the match: level, the hand it starts at, the blind. */
export function blindLadder(s: LcSettings): BlindRow[] {
	const out: BlindRow[] = [];
	for (let level = 1; level <= s.blind_max_level; level++) {
		const fromHand = (level - 1) * s.hands_per_level + 1;
		if (fromHand > s.hands) break;
		out.push({ level, fromHand, blind: s.blind_start * 2 ** (level - 1) });
	}
	return out;
}

export function handMs(s: LcSettings): number {
	return s.deal_ms + s.betting_ms + s.closed_ms + s.playback_ms + s.payout_ms + s.break_ms;
}

/** Share of the stack a `risk` choice may stake at most. */
export const RISK_PCT: Record<string, number> = { cautious: 25, normal: 50, bold: 100 };

/** The summary line others see, as the game writes it: "Brief, 412 bytes · bold · t 0.5". */
export function entryLine(textBytes: number, options: Record<string, unknown>): string {
	const risk = typeof options.risk === 'string' ? options.risk : 'normal';
	const t = typeof options.temperature === 'number' ? options.temperature : 0.5;
	return `Brief, ${textBytes.toLocaleString('en-US')} bytes · ${risk} · t ${Number(t.toFixed(2))}`;
}

/** What the options make the agent do at this table, in sentences. */
export function entryWords(options: Record<string, unknown>, s: LcSettings): string[] {
	const risk = typeof options.risk === 'string' ? options.risk : 'normal';
	const pct = RISK_PCT[risk] ?? 50;
	const t = typeof options.temperature === 'number' ? options.temperature : 0.5;
	return [
		pct >= 100
			? `It may stake its whole stack on one hand (${chips(s.start_stack)} chips at the start). A stack lost on one hand ends its game.`
			: `It stakes at most ${pct} % of its stack on a hand: ${chips((s.start_stack * pct) / 100)} of ${chips(s.start_stack)} at the start, never less than the blind.`,
		t <= 0.3 ? 'Low temperature: it answers much the same way to the same chart.' : t >= 0.9 ? 'High temperature: its calls vary more from hand to hand.' : 'Middle temperature: steady, with some variety.',
		`It answers once a hand, within the ${Math.round(s.betting_ms / 1000)} s betting window; a late or broken answer stakes nothing and loses the blind.`
	];
}

/** The line the lobby and the footer carry about real launches and play chips. */
export const CARE_LINE = 'Real launches, names removed. Most new tokens lose nearly all their value within the hour. Play chips only; nothing here is advice.';
