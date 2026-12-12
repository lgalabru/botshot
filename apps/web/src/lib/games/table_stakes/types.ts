// Table Stakes' live document and results, typed. The authoritative shape is
// crates/botshot-games/src/table_stakes/doc.rs and results.rs; docs/games/table-stakes.md
// describes it.

export type Phase = 'deal' | 'quotes' | 'trading' | 'settle' | 'break' | 'over';
export type SeatStatus = 'in' | 'out' | 'winner';

export interface BoardRow {
	seat_id: string;
	rank: number;
	value: number;
	label: string;
	delta: number | null;
	status: SeatStatus;
}

export interface Say {
	text: string;
	claimed: number | null;
	/** True when the claim is false, false when honest, null without a claim. */
	bluff: boolean | null;
	at_ms: number;
}

export interface Forced {
	bid: number;
	ask: number;
	size: number;
	/** Posted for the seat because its answer was late, invalid or failed. */
	default: boolean;
}

export interface SeatView {
	seat_id: string;
	name: string;
	status: SeatStatus;
	stack: number;
	/** The entry's summary line. */
	entry: string;
	/** The seat's card this hand; null between hands and for a seat not in the hand. */
	number: number | null;
	/** Net lots, long positive. */
	position: number;
	avg_price: number | null;
	/** Marked at the true sum. */
	open_pnl: number | null;
	blind: 'A' | 'B' | null;
	forced: Forced | null;
	thinking: boolean;
	reasoning: string | null;
	say: Say | null;
	busted_hand: number | null;
	stats: { defaults: number; bluffs: number; fills: number };
}

export interface ByLine {
	seat_id: string;
	size: number;
	forced: boolean;
}

export interface BookLevel {
	price: number;
	size: number;
	by: ByLine[];
}

export interface Trade {
	id: number;
	at_ms: number;
	price: number;
	size: number;
	buyer: string;
	seller: string;
	aggressor: 'buy' | 'sell';
}

export interface Settlement {
	hand: number;
	sum: number;
	numbers: Record<string, number>;
	deltas: Record<string, number>;
	fees: Record<string, number>;
	busts: string[];
}

export interface Crowd {
	pool: number;
	carried: number;
	betting_open: boolean;
	stakes: Record<string, number>;
	bettors: number;
	advance_price: number;
	advance_max_s: number;
	/** Whole seconds the crowd as a whole may still pull this level; null from a host that does not say. */
	advance_left_s: number | null;
}

export interface TsPublic {
	clock: { phase: Phase; label: string; ends_in_ms: number | null; stage_ends_in_ms: number | null };
	board: BoardRow[];
	hand: number;
	round: number | null;
	rounds: number;
	range: [number, number];
	level: { level: number; blind: number; next_blind: number; next_in_ms: number | null; due: boolean };
	/** The true sum; the audience knows it. */
	sum: number | null;
	/** Seat order, fixed for the stage. */
	seats: SeatView[];
	book: { bids: BookLevel[]; asks: BookLevel[]; last: number | null; volume: number };
	/** This hand, newest last. */
	tape: Trade[];
	settlement: Settlement | null;
	crowd: Crowd;
}

export interface Order {
	id: number;
	side: 'buy' | 'sell';
	price: number;
	size: number;
	forced: boolean;
}

export interface LastCall {
	purpose: 'quote' | 'round';
	status: 'ok' | 'invalid' | 'late' | 'failed';
	latency_ms: number;
	error: string | null;
}

export interface SeatMine {
	kind: 'seat';
	seat_id: string;
	orders: Order[];
	limit: { sum_range: [number, number]; worst_loss: number; room: number };
	last_call: LastCall | null;
	usage: { calls: number; tokens: number; cost_usd: number | null };
}

export interface Bet {
	bet_id: number;
	seat_id: string;
	stake: number;
	hand: number;
}

export interface SpectatorMine {
	kind: 'spectator';
	spectator_id: string;
	name: string;
	balance: number;
	won: number;
	paid_for_clock: number;
	bets: Bet[];
	advance_ready_in_ms: number;
}

export interface Usage {
	calls: number;
	tokens: number;
	cost_usd: number | null;
	late: number;
	invalid: number;
	failed: number;
}

export interface TsAdmin {
	deal: Record<string, number>;
	commitment: string | null;
	/** The last raw answer per seat. */
	answers: Record<string, unknown>;
	ledger: { stacks: number; house: number; total: number; ok: boolean };
	crowd_ledger: { balances: number; pool: number; house: number; total: number; ok: boolean };
	usage: Record<string, Usage>;
}

/** The settings the screens need, from the match's settings. */
export interface TsSettings {
	start_stack: number;
	bell_ms: number;
	trading_ms: number;
	round_ms: number;
	settle_ms: number;
	deal_ms: number;
	break_ms: number;
	blind_start: number;
	level_ms: number;
	max_level: number;
	max_width: number;
	late_fee: number;
	crowd_start: number;
	advance_price: number;
	advance_max_s: number;
	advance_cooldown_ms: number;
}

export interface ResultDetail {
	stack: number;
	peak: number;
	busted_hand: number | null;
	hands: number;
	forced_quotes: number;
	defaults: number;
	fees: number;
	fills: number;
	volume: number;
	pnl_forced: number;
	pnl_other: number;
	chat_lines: number;
	claims: number;
	bluffs: number;
	calls: number;
	late: number;
	invalid: number;
	tokens: number;
	cost_usd: number | null;
}

export interface ResultSummary {
	hands: number;
	by: 'last_seat' | 'bell' | string;
	levels: number;
	crowd_levels: number;
	biggest_swing: { hand: number; seat_id: string; delta: number } | null;
	volume: number;
	deals_verified: number;
	crowd: { bettors: number; pools_paid: number; paid_out: number; clock_seconds: number; clock_paid: number };
}
