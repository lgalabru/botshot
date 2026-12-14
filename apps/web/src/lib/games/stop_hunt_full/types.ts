// Stop Hunt's live document and results, typed. The authoritative shape is
// crates/botshot-games/src/stop_hunt_full/doc.rs and results.rs; docs/games/stop-hunt.md, sections
// 7 and 8, describes it.

export type Phase = 'picks' | 'bout' | 'result' | 'over';
export type Corner = 'a' | 'b';
export type DecidedBy = 'knockout' | 'double_knockout' | 'equity' | 'tiebreak' | 'walkover' | 'bye' | 'disqualified';
export type MatchStatus = 'waiting' | 'live' | 'over';
export type SpentCause = 'notional' | 'loss' | 'liquidated' | 'fault';
export type CallStatus = 'ok' | 'late' | 'invalid' | 'failed';

export interface Faults {
	late: number;
	invalid: number;
	failed: number;
}

export interface Clock {
	phase: Phase;
	label: string;
	ends_in_ms: number | null;
	stage_ends_in_ms: number | null;
}

export interface BoardRow {
	seat_id: string;
	name: string;
	rank: number;
	/** Rounds won. */
	value: number;
	label: string;
	status: 'in' | 'out' | 'winner';
}

export interface BracketSlot {
	match: number;
	a: string | null;
	b: string | null;
	winner: string | null;
	by: DecidedBy | null;
}

export interface Bracket {
	size: number;
	/** Seat by seed, best first; null a bye. */
	seeds: (string | null)[];
	rounds: { round: number; matches: BracketSlot[] }[];
}

export interface SeatBrief {
	seat_id: string;
	name: string;
	seed: number;
	/** The entry's summary line: "Trader 14.2 KiB · Hunter 9.8 KiB" or "House: Fortress". */
	entry: string;
	/** First 12 hex digits of each file's SHA-256. */
	trader_digest: string;
	hunter_digest: string;
}

export interface KnockedOut {
	step: number;
	at_ms: number;
	mark: number;
	equity: number;
	maintenance: number;
}

export interface TraderView {
	seat_id: string;
	equity: number;
	e0: number;
	/** Signed: negative is short. */
	position: number;
	/** Unsigned: the size every Trader starts the round at. */
	start_position: number;
	/** 1 at the start and when flat, 0 at the stop. */
	health: number;
	margin_ratio: number;
	/** The mark at which the keeper liquidates it; null when flat. */
	stop: number | null;
	bleed_paid: number;
	target: number;
	urgency: number;
	rejects: number;
	knocked_out: KnockedOut | null;
	faults: Faults;
}

export interface HunterView {
	seat_id: string;
	notional_used: number;
	notional_cap: number;
	loss: number;
	loss_cap: number;
	position: number;
	position_cap: number;
	push: number;
	urgency: number;
	faults: Faults;
	spent: { step: number; cause: SpentCause } | null;
}

export interface MarketView {
	mark: number;
	mid: number | null;
	bid: number | null;
	ask: number | null;
	fair: number;
	depth_bid: number;
	depth_ask: number;
	thin: boolean;
	trader: TraderView;
	/** Null: no Hunter in this market (its file failed to load). */
	hunter: HunterView | null;
}

export interface MatchView {
	match: number;
	status: MatchStatus;
	seats: Record<Corner, SeatBrief | null>;
	winner: string | null;
	by: DecidedBy | null;
	ended_step: number | null;
	/** The lower health of the two Traders. */
	danger: number;
	/** Market a holds Trader a and Hunter b. Null for a bye. */
	markets: Record<Corner, MarketView> | null;
}

export interface PickPool {
	match: number;
	open: boolean;
	closes_in_ms: number | null;
	pool: number;
	stakes: Record<string, number>;
}

export interface Leader {
	spectator_id: string;
	name: string;
	points: number;
	max: number;
}

export interface CrowdView {
	picks: PickPool[];
	bracket: { open: boolean; entries: number; pool: number; leaders: Leader[] };
	bettors: number;
}

export interface PathLast {
	kind: 'shake' | 'thin' | 'regime';
	at_ms: number;
	text: string;
}

export interface HuntPublic {
	clock: Clock;
	board: BoardRow[];
	round: number;
	rounds: number;
	round_label: string;
	step: number;
	bout_steps: number;
	start_side: 'long' | 'short';
	bracket: Bracket;
	matches: MatchView[];
	featured: { match: number; by: 'auto' | 'organizer' };
	path_last: PathLast | null;
	crowd: CrowdView;
}

export interface LastCall {
	role: 'trader' | 'hunter';
	observation: number[];
	action: [number, number];
	status: CallStatus;
	micros: number;
}

export interface SeatMine {
	kind: 'seat';
	last: LastCall[];
}

export interface MyPick {
	pick_id: number;
	round: number;
	match: number;
	seat_id: string;
	stake: number;
}

export interface SpectatorMine {
	kind: 'spectator';
	spectator_id: string;
	name: string;
	balance: number;
	won: number;
	picks: MyPick[];
	bracket: { entry_id: number; picks: string[]; points: number; max: number; rank: number } | null;
}

export interface PathItem {
	step: number;
	kind: string;
	detail: Record<string, unknown>;
}

export interface HuntAdmin {
	path: PathItem[];
	ledgers: { match: number; market: Corner; cash_sum: number; positions_net: number; ok: boolean }[];
	crowd_ledger: { balances: number; pools: number; bracket_pool: number; house: number; total: number; ok: boolean };
	/** Keyed "<seat_id>/trader" and "<seat_id>/hunter". */
	timing: Record<string, { calls: number; max_micros: number; mean_micros: number }>;
	ledger_ok: boolean;
}

/** The match settings the screens read: every rule number comes from here or the document. */
export interface HuntSettings {
	bout_steps: number;
	step_ms: number;
	picks_s: number;
	result_s: number;
	picks_close: number;
	crowd_start: number;
	bracket_fee: number;
	start_equity: number;
	start_leverage: number;
	maintenance_margin: number;
	bleed_bps: number;
	hunter_notional: number;
	hunter_loss: number;
	hunter_max_position: number;
	hunter_view: string;
	seeding: string;
	deadline_ms: number;
}

/** One step of the `m<k>` series. */
export interface StepPoint {
	t: number;
	step: number;
	mark: Record<Corner, number>;
	stop: Record<Corner, number | null>;
	health: Record<Corner, number>;
	/** Share of the attacking Hunter's budget spent in that market. */
	used: Record<Corner, number>;
}

/** One fill of the `fills<k>` series. */
export interface Fill {
	t: number;
	step: number;
	market: Corner;
	who: 'trader' | 'hunter';
	side: 1 | -1;
	price: number;
	size: number;
}

export interface ResultDetail {
	match: number;
	opponent: string | null;
	by: DecidedBy | null;
	step: number | null;
	equity: number | null;
	e0: number | null;
	min_health: number | null;
	bleed_paid: number | null;
	rejects: number | null;
	hunter: { notional_used: number; max_position: number; loss: number; spent: { step: number; cause: SpentCause } | null } | null;
	knockout: { step: number; equity: number; maintenance: number } | null;
}

export interface ResultSummary {
	round: number;
	matches: number;
	by: Partial<Record<DecidedBy, number>>;
	hunters_spent: number;
	mean_ko_step: number | null;
	crowd: { pickers: number; staked: number; paid_out: number; refunded: number };
	champion: string | null;
	ledger_ok: boolean;
}
