// Pick-Off's live document and results, typed. The authoritative shape is
// crates/botshot-games/src/pick_off/doc.rs and results.rs; docs/games/pick-off.md, sections 7
// and 8, describes it.

export type Phase = 'warmup' | 'trading' | 'over';
export type BoardStatus = 'in' | 'out' | 'winner';
export type Side = 'buy' | 'sell';

export interface BoardRow {
	seat_id: string;
	rank: number;
	/** The score. */
	value: number;
	label: string;
	/** The score's change over the last 60 s. */
	delta: number | null;
	status: BoardStatus;
}

export interface Level {
	price: number;
	size: number;
	/** Makers resting at this price, in time priority. */
	by: { seat_id: string; size: number }[];
}

/** One fill. `side` is the taker's; `name` is a person's, null for backfill. */
export interface Trade {
	id: number;
	at_ms: number;
	seat_id: string;
	side: Side;
	price: number;
	size: number;
	taker: 'crowd' | 'backfill';
	name: string | null;
}

export interface Faults {
	late: number;
	invalid: number;
	failed: number;
}

export interface Quote {
	price: number;
	size: number;
}

export interface SeatPublic {
	seat_id: string;
	name: string;
	/** The entry's summary line: "Maker · 9.5 KiB", "House: Flow reader". */
	entry: string;
	model_bytes: number;
	/** First 12 hex digits of the model's SHA-256. */
	digest: string;
	rank: number;
	status: BoardStatus;
	score: number;
	profit: number;
	bonus: number;
	inventory: number;
	bid: Quote | null;
	ask: Quote | null;
	width_ticks: number | null;
	/** A quote moved by the rule that keeps makers from crossing each other. */
	clamped: boolean;
	/** The side the maker cannot quote because its inventory is at the cap. */
	full: 'bid' | 'ask' | null;
	flow_20: { signed: number; gross: number; onesided: number; conc: number };
	share_20: number;
	picked_off: { lots: number; loss: number };
	/** Profit change over the last 60 s. */
	drain_60: number;
	faults: Faults;
	dark: boolean;
}

export interface PersonRow {
	rank: number;
	name: string;
	extracted: number;
	trades: number;
	/** Tips this person has held. */
	tipped: number;
}

export interface TipOut {
	id: number;
	tipped: number;
	pool: number;
	jump_in_ms: number;
}

export interface JumpView {
	id: number;
	at_ms: number;
	from: number;
	to: number;
	pct: number;
	tipped_names: string[];
	tipped_backfill: number;
	tipped_take: number;
	/** Worst first. */
	picked_off: { seat_id: string; lots: number; loss: number }[];
}

export interface BonusView {
	window: number;
	ends_in_ms: number;
	pool: number;
	/** Counted lots this window, by seat. */
	counted: Record<string, number>;
}

export interface CrowdView {
	joined: number;
	active: number;
	backfill_on: number;
	/** Net lots the crowd bought over the last 10 s (negative: sold). */
	net_10s: number;
	top: PersonRow[];
}

export interface PoPublic {
	clock: { phase: Phase; label: string; ends_in_ms: number | null; stage_ends_in_ms: number | null };
	board: BoardRow[];
	step: number;
	market: { ref: number; bid: number | null; ask: number | null; volume: number; counted: number };
	/** Best first on each side. */
	book: { bids: Level[]; asks: Level[] };
	/** Seat order. */
	seats: SeatPublic[];
	tip: TipOut | null;
	last_jump: JumpView | null;
	bonus: BonusView;
	crowd: CrowdView;
	/** Newest last. */
	tape: Trade[];
}

export interface SpectatorTip {
	id: number;
	direction: 'up' | 'down';
	size_band: [number, number];
	jump_in_ms: number;
}

export interface PoSpectatorMine {
	kind: 'spectator';
	spectator_id: string;
	name: string;
	cash: number;
	position: number;
	avg_price: number | null;
	extracted: number;
	rank: number | null;
	of: number;
	trades: number;
	cooldown_ms: number;
	/** How many lots one order may buy or sell now (0: closed or at the cap). */
	max_buy: number;
	max_sell: number;
	/** The best ask and the best bid. */
	buy_at: number | null;
	sell_at: number | null;
	tip: SpectatorTip | null;
	tips: number;
	kicked: boolean;
	last: { order_id: number; side: Side; filled: number; avg_price: number | null } | null;
}

export interface PoSeatMine {
	kind: 'seat';
	last: { observation: number[]; action: number[]; status: string; micros: number } | null;
	quote: { d_bid: number; d_ask: number; bid_size: number; ask_size: number; clamped: boolean };
}

export interface PoAdmin {
	schedule: { jumps: { id: number; step: number; pct: number }[]; herds: { step: number; steps: number; side: string }[] };
	/** The tip out now, with its direction and who holds it. */
	tip: { id: number; direction: 'up' | 'down'; drawn: string[]; pool: number } | null;
	/** How many would be in the next tip's lottery if it were drawn now. */
	next_pool: number;
	backfill: { on: number; tipped: number; extracted: number };
	/** Sums in the exchange's smallest units, as text: 0 when the books balance. */
	ledger: { cash_sum: string; positions_net: number; zero_sum: string; ok: boolean };
	timing: Record<string, { calls: number; max_micros: number; mean_micros: number }>;
	kicked: string[];
}

/** The settings the screens read rules from. */
export interface PoSettings {
	duration_s: number;
	warmup_s: number;
	step_ms: number;
	start_ref: number;
	jump_every_s: number;
	tip_lead_s: number;
	jump_min_pct: number;
	jump_max_pct: number;
	tip_share: number;
	tip_min: number;
	maker_cash: number;
	max_inventory: number;
	max_offset_ticks: number;
	max_quote_lots: number;
	deadline_ms: number;
	model_cap_bytes: number;
	bonus_window_s: number;
	flow_pool: number;
	count_cap: number;
	crowd_start: number;
	crowd_max_order: number;
	crowd_max_position: number;
	crowd_cooldown_ms: number;
	active_s: number;
	backfill_target: number;
}

export interface ResultDetail {
	profit: number;
	bonus: number;
	counted: number;
	share: number;
	volume: number;
	picked_off: { lots: number; loss: number };
	jumps: { id: number; position_before: number; loss: number }[];
	inventory_end: number;
	uptime: number;
	faults: Faults;
	dark: boolean;
	model_bytes: number;
	digest: string;
	house_id: string | null;
}

export interface ResultSummary {
	jumps: { id: number; step: number; pct: number; from: number; to: number; tipped: number; tipped_take: number }[];
	tips: { count: number; tipped_people: number; tipped_backfill: number; tipped_take: number };
	herds: number;
	crowd: { joined: number; traded: number; orders: number; volume: number; extracted_total: number; people: PersonRow[] };
	backfill: { peak_on: number; volume: number; extracted: number };
	zero_sum_ok: boolean;
	tiebreak: string | null;
}
