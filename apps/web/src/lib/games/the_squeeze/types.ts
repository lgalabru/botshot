// The Squeeze's live document and results, typed. The authoritative shape is
// crates/botshot-games/src/the_squeeze/doc.rs and results.rs; docs/games/the-squeeze.md, sections
// 7 and 8, describes it.

export type Phase = 'warmup' | 'ring' | 'cut' | 'swap' | 'over';
export type Zone = 'safe' | 'line' | 'danger' | 'out' | 'winner';
export type BoardStatus = 'in' | 'out' | 'winner';
export type DropBy = 'seat' | 'rule' | 'organizer';
export type MarketKind = 'drift' | 'echo' | 'whisper';

export const RINGS = 7;
/** Bytes per ring, 128 KiB halving to 2 KiB: fixed for every preset (the house ladders are built
 *  to them), so the screens can draw them before the first document arrives. */
export const CAPS: readonly number[] = [131072, 65536, 32768, 16384, 8192, 4096, 2048];

export interface BoardRow {
	seat_id: string;
	rank: number;
	value: number;
	label: string;
	delta: number | null;
	status: BoardStatus;
}

export interface Faults {
	late: number;
	invalid: number;
	failed: number;
}

export interface SeatView {
	seat_id: string;
	name: string;
	/** The entry's summary line: "House: Full stack", "Ladder 6/7 · 227 KiB · drop never". */
	entry: string;
	zone: Zone;
	rank: number;
	/** The rung running, 1 to 7; 0 when dark. */
	rung: number;
	rung_bytes: number;
	/** First 12 hex digits of the running file's SHA-256. */
	digest: string;
	/** This ring's drop, if any. */
	dropped: { at_ms: number; by: DropBy } | null;
	/** The drop multiplier after a drop this ring, else 1. */
	mult: number;
	score: number;
	ring_score: number;
	/** score − line; null when nobody is cut this ring or the seat is out. */
	margin: number | null;
	equity: number;
	position: number;
	target: number;
	urgency: number;
	/** Equity made over the last 60 steps. */
	edge_60: number;
	faults: Faults;
	dark: boolean;
	cut_ring: number | null;
}

export interface TapeRow {
	at_ms: number;
	seat_id: string;
	side: 'buy' | 'sell';
	price: number;
	size: number;
}

export interface SwapView {
	ring: number;
	from_bytes: number;
	to_bytes: number;
	seats: { seat_id: string; from_rung: number | null; to_rung: number | null; bytes: number }[];
}

export interface CutView {
	ring: number;
	seat_ids: string[];
	line: number | null;
	/** Ring-end scores of every seat that was live, cut or not. */
	scores: Record<string, number>;
}

export interface CrowdView {
	ring: number;
	open: boolean;
	closes_in_ms: number | null;
	pool: number;
	carried: number;
	/** Chips staked this ring, by seat. */
	stakes: Record<string, number>;
	bettors: number;
}

export interface SqPublic {
	clock: { phase: Phase; label: string; ends_in_ms: number | null; stage_ends_in_ms: number | null };
	/** Best first. */
	board: BoardRow[];
	/** 0 in the warm-up, then 1 to 7. */
	ring: number;
	rings: number;
	step: number;
	steps_per_ring: number;
	caps: number[];
	cap: { bytes: number; next_bytes: number | null };
	/** `count` is how many are cut at this ring's end. */
	cut: { count: number; survivors: number; line: number | null; band: number };
	drop: { open: boolean; closes_in_ms: number | null; mult: number };
	market: {
		mark: number;
		fair: number;
		bid: number | null;
		ask: number | null;
		volume: number;
		last_event: { kind: MarketKind; at_ms: number; text: string } | null;
	};
	/** Seat order. */
	seats: SeatView[];
	/** Seats' trades, newest first. */
	tape: TapeRow[];
	swap: SwapView | null;
	last_cut: CutView | null;
	crowd: CrowdView;
}

export interface LadderRung {
	ring: number;
	slot: string;
	/** 0 for an empty slot. */
	bytes: number;
	digest: string;
	/** The slot that runs in this ring ("r5" when r4 is missing), or "dark". */
	resolved: string;
}

export interface SeatMine {
	kind: 'seat';
	ladder: LadderRung[];
	auto_drop: { rule: string; margin: number; after: number };
	orders: { id: number; side: 'buy' | 'sell'; price: number; size: number }[];
	last: { observation: number[]; action: [number, number]; status: string; micros: number } | null;
}

export interface Bet {
	bet_id: number;
	ring: number;
	seat_id: string;
	stake: number;
}

export interface SpectatorMine {
	kind: 'spectator';
	spectator_id: string;
	name: string;
	balance: number;
	won: number;
	bets: Bet[];
}

export interface ScheduleItem {
	step: number;
	kind: string;
	detail: Record<string, unknown>;
}

export interface SqAdmin {
	schedule: ScheduleItem[];
	ledger: { cash_sum: number; positions_net: number; idle: number; fees: number; ok: boolean };
	crowd_ledger: { balances: number; pools: number; house: number; total: number; ok: boolean };
	timing: Record<string, { calls: number; max_micros: number; mean_micros: number }>;
}

/** The settings the screens need, from the match's settings. */
export interface SqSettings {
	ring_ms: number;
	step_ms: number;
	steps_per_ring: number;
	cut_ms: number;
	swap_ms: number;
	start_equity: number;
	drop_close: number;
	bets_close: number;
	drop_mult: number;
	line_band: number;
	idle_fee: number;
	crowd_start: number;
	deadline_ms: number;
}

export interface RingDetail {
	ring: number;
	rung: number | null;
	bytes: number;
	digest: string;
	pre: number;
	post: number;
	mult: number;
	ring_score: number;
	idle_paid: number;
	fees: number;
	faults: Faults;
}

export interface ResultDetail {
	score: number;
	equity: number;
	cut_ring: number | null;
	disqualified: { ring: number; reason: string } | null;
	drops: { ring: number; by: DropBy; post: number }[];
	volume: number;
	max_micros: number;
	rings: RingDetail[];
}

export interface ResultSummary {
	seats: number;
	cuts_per_ring: number[];
	drops: { count: number; by_rule: number; by_seat: number; by_organizer: number; paid_off: number };
	market: { echoes: number; whispers: number; decoys: number };
	crowd: { bettors: number; staked: number; paid_out: number };
	winner: { seat_id: string; rung_bytes: number } | null;
	ledger_ok: boolean;
}
