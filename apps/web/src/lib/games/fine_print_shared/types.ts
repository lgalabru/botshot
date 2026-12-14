// Fine Print's live document and results, typed. The authoritative shape is
// crates/botshot-games/src/fine_print_shared/doc.rs and results.rs; docs/games/fine-print.md,
// sections 7 and 8, describes it. Returns are fractions (0.0179 = +1.79%), chips integers.

export type Phase = 'opening' | 'heat' | 'window' | 'over';
export type CopyStatus = 'thinking' | 'ok' | 'invalid' | 'late' | 'failed' | 'voided' | 'busted';
export type By = 'entry' | 'team' | 'organizer' | 'house_rewrite' | 'copycat' | 'crowd';
export type SeatKind = 'team' | 'house' | 'crowd';
export type BoardStatus = 'in' | 'out' | 'winner';

export interface Clock {
	phase: Phase;
	/** "Heat 2 of 3 · turn 14/60", "Rewrite window 1 of 2". */
	label: string;
	ends_in_ms: number | null;
	stage_ends_in_ms: number | null;
}

export interface BoardRow {
	seat_id: string;
	rank: number;
	/** Points banked plus the points the live heat scores would give. */
	value: number;
	label: string;
	/** The live heat's points, during a heat. */
	delta: number | null;
	status: BoardStatus;
}

export interface HeatView {
	n: number;
	of: number;
	try: number;
	turn: number;
	turns: number;
	picks_open: boolean;
	picks_close_in_ms: number | null;
}

export interface MarketView {
	mark: number;
	change_heat: number;
	fair_end: number | null;
}

export interface PromptRef {
	version: number;
	bytes: number;
	digest: string;
	by: By;
	/** The seat whose earlier, byte-identical prompt this is. */
	copy_of: string | null;
}

export interface CopyView {
	k: number;
	ret: number;
	/** Share of the largest position, −1 to 1. */
	pos: number;
	target: number | null;
	/** [bid, ask, size] resting. */
	quote: [number, number, number] | null;
	status: CopyStatus;
}

export interface Answers {
	ok: number;
	invalid: number;
	late: number;
	failed: number;
	voided: number;
}

export interface SeatView {
	seat_id: string;
	name: string;
	kind: SeatKind;
	house_id: string | null;
	status: BoardStatus;
	points: number;
	heat_ranks: (number | null)[];
	/** The version playing now. */
	prompt: PromptRef;
	/** A version posted to play from the next heat. */
	next: Omit<PromptRef, 'digest'> | null;
	/** This heat's score at the mark, and its copies' lowest and highest. */
	score: number | null;
	band: [number, number] | null;
	copies: CopyView[];
	answers: Answers;
	say: { k: number; text: string; at_ms: number } | null;
}

export interface CrowdLine {
	line: number;
	version: number;
	/** Live text; empty for an empty or blanked line. */
	text: string;
	/** The spectator id that wrote the live text; null for a seed line or an empty one. */
	author: string | null;
	since_ms: number;
	next_fee: number;
	pending: { by: string; live_at_ms: number } | null;
}

export interface CrowdView {
	seat_id: string;
	bytes: number;
	version: number;
	pot: number;
	fees: number;
	spectators: number;
	/** The most bytes one line may be. Absent in matches recorded before the game published it. */
	line_bytes?: number;
	lines: CrowdLine[];
	/** The latest accepted overwrite. */
	last: { line: number; version: number; by: string; at_ms: number; live: boolean; fee: number } | null;
	pool: { heat: number; total: number; carried: number; stakes: Record<string, number>; pickers: number };
}

export interface FinishedHeat {
	n: number;
	winner: string[];
	scores: Record<string, number>;
	fair_end: number;
	regimes: string[];
	pool_paid: number;
}

export interface FpPublic {
	clock: Clock;
	board: BoardRow[];
	heat: HeatView | null;
	market: MarketView | null;
	seats: SeatView[];
	crowd: CrowdView | null;
	/** An open rewrite window and the seats that posted in it. */
	window: { n: number; posted: string[] } | null;
	last_rewrite: { seat_id: string; version: number; at_ms: number } | null;
	heats: FinishedHeat[];
}

export interface CopyLast {
	turn: number;
	status: CopyStatus;
	raw: string;
	memo: string;
}

export interface SeatMine {
	kind: 'seat';
	seat_id: string;
	/** The playing prompt's text; null when it is the crowd's lines. */
	text: string | null;
	next_text: string | null;
	posts_left: number;
	copies: { k: number; last: CopyLast | null }[];
}

export interface SpectatorMine {
	kind: 'spectator';
	spectator_id: string;
	name: string;
	balance: number;
	blocked: boolean;
	held: number[];
	pending: { line: number; text: string; live_at_ms: number } | null;
	cooldown_in_ms: number;
	fees_paid: number;
	won: number;
	shares: number;
	picks: { pick_id: number; heat: number; seat_id: string; stake: number }[];
}

export interface FpAdmin {
	fair: number | null;
	regimes: { at_ms: number; kind: string }[];
	blocked: string[];
	pending: { line: number; text: string; spectator_id: string; live_at_ms: number }[];
	exchange: { cash_sum_zero: boolean; positions_net_zero: boolean; bank_ok: boolean };
	crowd_ledger: { balances: number; pool: number; pot: number; house: number; minted: number; ok: boolean } | null;
	usage: Record<string, { calls: number; tokens: number; cost_usd: number | null }>;
}

/** The settings the screens read rules from. Every value comes from the match's settings. */
export interface FpSettings {
	heats: number;
	copies: number;
	heat_ms: number;
	window_ms: number;
	opening_ms: number;
	turn_ms: number;
	start_cash: number;
	crowd_start: number;
	line_fee: number;
	fee_window_ms: number;
	line_hold_ms: number;
	cooldown_ms: number;
	hold_max: number;
	picks_close_ms: number;
	model: string;
}

/** One version of a seat's prompt, from the `prompts` series. */
export interface PromptVersion {
	at_ms: number;
	seat_id: string;
	version: number;
	by: By;
	/** Null for the crowd seat's versions, whose lines are shown apart, and for a copy of them. */
	text: string | null;
	copy_of: string | null;
	note: string | null;
}

// --- Results (section 8) ---

export interface HeatDetail {
	heat: number;
	score: number;
	band: [number, number];
	rank: number;
	points: number;
	prompt_version: number;
	prompt_digest: string;
	copy_of: string | null;
	copies: { copy_id: string; return: number; fills: number; volume: number; fees: number; busted: boolean }[];
}

export interface RowDetail {
	points: number;
	versions: number;
	slippage_bps: number | null;
	answers: Answers;
	heats: HeatDetail[];
	calls: number;
	tokens: number;
	cost_usd: number | null;
}

export interface ResultSummary {
	calls: { decide: number; rewrite: number };
	heats: { heat: number; tries: number; winner: string[]; fair_start: number; fair_end: number; regimes: string[]; pool: number; paid: number }[];
	copycat: { heat: number; copier: string; leader: string; leader_score: number | null; copier_score: number | null; leader_slippage_bps: number | null; field_slippage_bps: number | null }[];
	crowd: { spectators: number; overwrites: number; fees: number; pot: number; pot_paid: number; picks_staked: number; picks_paid: number; blanked: number; blocked: number } | null;
	usage: Record<string, { calls: number; tokens: number; cost_usd: number | null }>;
}
