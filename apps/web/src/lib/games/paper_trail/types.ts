// Paper Trail's live document as the screens read it (docs/games/paper-trail.md, section 7;
// the authority is crates/botshot-games/src/paper_trail/doc.rs). Every read fills safe defaults,
// so a half-written or older document still draws.

export type Phase = 'warmup' | 'trading' | 'reveal' | 'break' | 'over';
export type Outcome = 'none' | 'ipo_filing' | 'product_launch' | 'earnings_beat' | 'earnings_miss' | 'merger' | 'recall';
/** `[company][outcome]` of a reader's (or the room's) probability. */
export type Heat = number[][];
export type Side = 'buy' | 'sell';
export type SeatStatus = 'ok' | 'late' | 'invalid' | 'failed' | 'dark' | 'out';

export interface Clock {
	phase: Phase;
	label: string;
	ends_in_ms: number | null;
	stage_ends_in_ms: number | null;
}

export interface BoardRow {
	seat_id: string;
	rank: number;
	value: number;
	label: string;
	delta: number | null;
	status: 'in' | 'out' | 'winner';
}

export interface MenuItem {
	event: Outcome;
	label: string;
	jump_pct: number;
}

export interface Story {
	event: Outcome;
	jump_pct: number;
	at_ms: number;
}

export interface Company {
	ticker: string;
	name: string;
	price: number;
	open: number;
	change_pct: number;
	volume: number;
	story: Story | null;
}

export interface HotCell {
	company: number;
	outcome: number;
	pooled: number;
	over_ms: number;
}

export interface Faults {
	late: number;
	invalid: number;
	failed: number;
}

export interface SeatView {
	seat_id: string;
	name: string;
	entry: string;
	digest: string;
	bytes: number;
	heat: Heat;
	/** Base64 of the 1,024 bytes: 256 little-endian float32 values. */
	file: string;
	status: SeatStatus;
	faults: Faults;
	score: number;
	round_scores: number[];
	/** Not in the document yet; drawn when a later version adds them. */
	false_alarms: number | null;
	busts_joined: number | null;
}

export interface TapeRow {
	id: number;
	at_ms: number;
	kind: 'order' | 'fill';
	company: number;
	side: Side;
	price: number;
	size: number;
	trader: string;
	counter: string | null;
	filled: number | null;
}

export interface Person {
	rank: number;
	name: string;
	equity: number;
	profit: number;
}

export interface Crowd {
	real: number;
	real_active: number;
	backfill: number;
	pot: number;
	people: Person[];
}

export interface RevealInsider {
	slot: number;
	trader: string;
	kind: 'person' | 'backfill';
	company: number;
	event: Outcome;
	by: 'person' | 'auto' | 'backfill';
	profit: number;
	busted: boolean;
	forfeit: number;
}

export interface RevealView {
	round: number;
	outcomes: Outcome[];
	jumps: number[];
	fair_end: number[];
	closes: number[];
	insiders: RevealInsider[];
	scores: Record<string, number>;
	pot_paid: { each: number; to: number };
}

export interface PtPublic {
	clock: Clock;
	board: BoardRow[];
	round: number;
	rounds: number;
	/** `[none, each event]`. */
	prior: [number, number];
	menu: MenuItem[];
	companies: Company[];
	insiders: { count: number; chosen: number; busted: number };
	threshold: number;
	hold_ms: number;
	pooled: Heat;
	hot: HotCell[];
	seats: SeatView[];
	tape: TapeRow[];
	crowd: Crowd;
	reveal: RevealView | null;
	/** Lot sizes a tap may send; null in records made before the document carried them. */
	sizes: number[] | null;
}

export interface Position {
	company: number;
	size: number;
	avg_price: number | null;
	pnl: number;
}

export interface Choice {
	company: number;
	event: Outcome;
	jump_pct: number;
	by: 'person' | 'auto';
	commitment: string;
}

export interface Danger {
	pooled: number;
	threshold: number;
	over_ms: number;
	bust_in_ms: number | null;
	by_seat: Record<string, number>;
}

export interface InsiderMine {
	round: number;
	slot: number;
	shortlist: [number, number];
	choose_ends_in_ms: number | null;
	choice: Choice | null;
	danger: Danger | null;
	round_pnl: number;
	at_risk: number;
	busted: boolean;
	forfeit: number | null;
}

export interface SpectatorMine {
	kind: 'spectator';
	spectator_id: string;
	name: string;
	trader: string;
	cash: number;
	equity: number;
	profit: number;
	rank: number;
	positions: Position[];
	max_lots: number[];
	taps_left: number;
	eligible_next: boolean;
	opted_out: boolean;
	insider_rounds: number[];
	insider: InsiderMine | null;
}

export interface SeatMine {
	kind: 'seat';
	seat_id: string;
	timing: { calls: number; max_micros: number; mean_micros: number };
	last: { tick: number; chunks: number; rows: number; dropped: number; status: string; micros: number };
}

export interface AdminInsider {
	slot: number;
	trader: string;
	spectator_id: string | null;
	style: string | null;
	shortlist: [number, number];
	choice: { company: number; event: Outcome; by: string } | null;
	pooled: number;
	over_ms: number;
}

export interface PtAdmin {
	fair: number[];
	backfill: { active: number; by_character: Record<string, number> };
	lottery: { round: number; eligible: number; real_eligible: number; seed: string; insiders: AdminInsider[] };
	ledger: { cash_sum: number; positions_net: number[]; pot: number; fees: number; ok: boolean };
	origins: { distinct: number; max_accounts: number };
}

/** The settings the screens need: phase lengths, to place a moment inside its phase. */
export interface PtSettings {
	warmup_ms: number;
	trading_ms: number;
	choose_ms: number;
	reveal_ms: number;
	break_ms: number;
	taps_per_10s: number;
	start_balance: number;
	max_notional: number;
	max_model_bytes: number;
	eligible_trades: number;
	deadline_ms: number;
	call_ms: number;
}

export interface ResultDetail {
	score: number;
	round_scores: number[];
	bytes: number;
	digest: string;
	calls: number;
	late: number;
	invalid: number;
	failed: number;
	busts_joined: number;
	false_alarms: number | null;
	max_micros: number;
}

export interface ResultPerson {
	rank: number;
	name: string;
	trader: string;
	profit: number;
	rounds_traded: number;
	insider_rounds: number[];
	busted: number[];
}

export interface ResultInsider {
	round: number;
	slot: number;
	trader: string;
	kind: 'person' | 'backfill';
	style: string | null;
	by: string;
	company: number;
	event: Outcome;
	busted: boolean;
}

export interface ResultSummary {
	rounds: number;
	insiders: { total: number; people: number; backfill: number; auto: number; busted: number };
	pot: { forfeited: number; paid: number };
	people: ResultPerson[];
	insider_list: ResultInsider[];
	ledger_ok: boolean;
}
