// Secret Ingredient's live document and results, typed. The authoritative shape is
// crates/botshot-games/src/secret_ingredient/doc.rs and results.rs; docs/games/secret-ingredient.md,
// sections 7 and 8, describes it.

export type Phase = 'reveal' | 'training' | 'buzzer' | 'service' | 'over';
export type SeatStatus = 'cooking' | 'locked' | 'trading' | 'pit' | 'dark' | 'out' | 'winner';
export type UploadStatus = 'pending' | 'passed' | 'failed';
export type UploadBy = 'seat' | 'house' | 'organizer';
export type TwistKind = 'flip' | 'move' | 'vanish';

/** A model file's public shape: weights, ops by type, layers, whether it keeps state. */
export interface Shape {
	params: number;
	ops: Record<string, number>;
	depth: number;
	stateful: boolean;
}

export interface Upload {
	upload_id: number;
	seat_id: string;
	/** Show clock; 0 for a file put before the lock. */
	at_ms: number;
	bytes: number;
	digest: string;
	by: UploadBy;
	in_pit: boolean;
	status: UploadStatus;
	/** `over_cap`, `not_a_model`, `slow` for a failed one. */
	code: string | null;
	shape: Shape | null;
	/** Mean profit a slice over the open slices, once scored. */
	val: number | null;
}

export interface BoardRow {
	seat_id: string;
	rank: number;
	/** Training: val (0 when none). Service: profit. */
	value: number;
	label: string;
	status: 'in' | 'out' | 'winner';
}

export interface CardFile {
	name: string;
	bytes: number;
	digest: string;
}

export interface Card {
	feeds: { id: string; name: string }[];
	structures: number;
	twist: boolean;
	/** The sealed commitment's digest. */
	commit: string;
	files: CardFile[];
}

export interface Market {
	step: number;
	steps: number;
	mark: number;
	fair: number;
	bid: number | null;
	ask: number | null;
	volume: number;
	/** A to J at this step, unit variance. */
	feeds: number[];
}

export interface Faults {
	late: number;
	invalid: number;
	failed: number;
}

export interface SeatView {
	seat_id: string;
	name: string;
	/** The entry's summary: "Menu note · no model", "#17 · 9.2 KiB · val +12.0", "House: Line cook". */
	entry: string;
	note: string;
	house_id: string | null;
	status: SeatStatus;
	rank: number;
	uploads: number;
	failed: number;
	/** Show clock of the last counted upload. */
	last_upload_ms: number | null;
	best_val: number | null;
	current: { upload_id: number; bytes: number; digest: string; shape: Shape | null; val: number | null } | null;
	locked: { upload_id: number; digest: string; bytes: number; val: number | null } | null;
	running: { upload_id: number; digest: string } | null;
	profit: number;
	equity: number;
	position: number;
	target: number;
	urgency: number;
	idle_paid: number;
	pit: { start_step: number; end_step: number; stop_uploads: number[] } | null;
	stops_left: number;
	faults: Faults;
}

export interface Opened {
	/** Each structure as the game wrote it: `{ kind: 'lead', feed: 'C', lag: 2, … }`. */
	kinds: Record<string, unknown>[];
	twist: { kind: TwistKind; step: number } | null;
}

export interface SiPublic {
	clock: { phase: Phase; label: string; ends_in_ms: number | null; stage_ends_in_ms: number | null };
	/** Best first. */
	board: BoardRow[];
	card: Card | null;
	tasting: { k: number; of: number; next_in_ms: number | null; slice_steps: number };
	/** Seat order. */
	seats: SeatView[];
	/** The last 30, newest first. */
	uploads: Upload[];
	market: Market | null;
	pit: { open: boolean; opens_in_ms: number | null; closes_in_ms: number | null; tapes: { name: string; step: number }[] };
	crowd: { open: boolean; pool: number; stakes: Record<string, number>; backers: number };
	opened: Opened | null;
}

export interface MyUpload extends Upload {
	filename: string;
	/** The check's words: why a failed one failed, or the qualification's timing. */
	detail: string | null;
	/** Profit on each open slice, in slice order. */
	slices: number[];
}

export interface SeatMine {
	kind: 'seat';
	next_upload_in_ms: number;
	uploads_left: number;
	/** Every upload of this seat, oldest first. */
	uploads: MyUpload[];
	orders: { id: number; side: 'buy' | 'sell'; price: number; size: number }[];
	last: { observation: number[]; action: [number, number]; status: string } | null;
}

export interface SpectatorMine {
	kind: 'spectator';
	spectator_id: string;
	name: string;
	balance: number;
	won: number;
	backing: { backing_id: number; seat_id: string; stake: number }[];
}

export interface SiAdmin {
	ingredient: { structures: Record<string, unknown>[]; decoys: { feed: string; source: string }[]; phi: number[]; signal: number };
	twist: { kind: string; step: number } | null;
	scorer: { queued: number; busy: number; mean_ms: number };
	ledger: { cash_sum: number; positions_net: number; idle: number; fees: number; ok: boolean };
	crowd_ledger: { balances: number; pool: number; house: number; total: number; ok: boolean };
}

/** The rules the screens show, from the match's settings: never copied from the game's code. */
export interface SiSettings {
	reveal_ms: number;
	training_ms: number;
	tasting_ms: number;
	lock_ms: number;
	service_ms: number;
	over_ms: number;
	step_ms: number;
	service_steps: number;
	max_model_bytes: number;
	deadline_ms: number;
	upload_gap_ms: number;
	max_uploads: number;
	start_equity: number;
	max_position: number;
	taker_fee_bps: number;
	idle_fee: number;
	min_exposure: number;
	pit_stops: number;
	pit_ms: number;
	pit_open: number;
	pit_close: number;
	crowd_start: number;
	structures: number;
	twist: boolean;
}

export interface ResultDetail {
	profit: number;
	equity: number;
	fees: number;
	idle_paid: number;
	volume: number;
	uploads: number;
	failed: number;
	locked: { upload_id: number; digest: string; bytes: number; val: number | null } | null;
	pit: { start_step: number; end_step: number; upload_id: number | null; profit_before: number; profit_after: number } | null;
	faults: Faults;
	profit_at_twist: number | null;
	slowest_call_us: number;
}

export interface ResultSummary {
	ingredient: { structures: Record<string, unknown>[]; decoys: { feed: string; source: string }[] } | null;
	twist: { kind: string; step: number; lead: Record<string, unknown> | null } | null;
	uploads: { total: number; failed: number; by_seat: Record<string, number> };
	val_vs_profit: number | null;
	pits: { called: number; paid_off: number };
	/** `refunded`: stakes given back because nobody backed the winner. */
	crowd: { backers: number; staked: number; paid_out: number; refunded: number };
	winner: string | null;
	ledger_ok: boolean;
}
