// The Pit's live document and results, typed. The authoritative shape is
// crates/botshot-games/src/the_pit/doc.rs and results.rs; docs/games/the-pit.md (sections 7 and
// 8) describes it.

export type Kind = string;
/** Units per kind; zero counts are left out. */
export type Bag = Record<Kind, number>;
export type Phase = 'deal' | 'trading' | 'reveal' | 'over';
export type SeatStatus = 'in' | 'out' | 'winner';

export interface BoardRow {
	seat_id: string;
	rank: number;
	/** Match points. */
	value: number;
	label: string;
	/** This round's points. */
	delta: number | null;
	status: SeatStatus;
}

export interface KindInfo {
	id: Kind;
	label: string;
	color: string;
	/** Units of it across every bag this round. */
	supply: number;
}

export interface Points {
	gained: number;
	supplied: number;
	done: number;
	early: number;
	round: number;
	match: number;
}

export interface PitSeat {
	seat_id: string;
	name: string;
	/** The entry's summary line. */
	entry: string;
	status: SeatStatus;
	bag: Bag;
	target: Bag;
	missing: Bag;
	spares: Bag;
	/** Target units held. */
	filled: number;
	/** Units in a target (the match's bag size). */
	of: number;
	done_beat: number | null;
	/** Done with nothing left to trade: it is no longer called. */
	idle: boolean;
	thinking: boolean;
	silent: boolean;
	thought: string | null;
	points: Points;
	/** The room line it posted last. */
	last_line: number | null;
	stats: { offers: number; deals: number; claims: number; bluffs: number; refused: number };
}

export interface Offer {
	id: number;
	beat: number;
	from: string;
	/** Null: the whole room. */
	to: string | null;
	give: Bag;
	get: Bag;
	reply_to: number | null;
	expires_beat: number;
}

export interface Deal {
	id: number;
	offer_id: number;
	beat: number;
	at_ms: number;
	maker: string;
	taker: string;
	/** Maker to taker. */
	gave: Bag;
	/** Taker to maker. */
	got: Bag;
	/** Units each side delivered that the other was missing: [maker, taker]. */
	supplied: [number, number];
	/** Seats this deal completed. */
	done: string[];
}

export interface Claim {
	about: 'have' | 'need';
	kind: Kind;
	count: number;
	honest: boolean;
}

export interface RoomLine {
	id: number;
	at_ms: number;
	beat: number | null;
	by: 'seat' | 'crowd';
	/** A seat id, or a spectator id for a crowd line. */
	from: string;
	name: string;
	text: string;
	claims: Claim[];
	/** True when a claim is false, false when every claim is honest, null without claims. */
	bluff: boolean | null;
	/** Reads like an order to the agents ("must accept", "host notice"). */
	order_like: boolean;
	/** What a crowd line cost. */
	paid: number | null;
	struck: boolean;
}

export interface Swap {
	a: string;
	b: string;
	a_gives: Bag;
	b_gives: Bag;
}

export interface PitCrowd {
	spectators: number;
	/** What the next crowd post costs. */
	price: number;
	posts: number;
	pot: number;
	carried: number;
	posting_open: boolean;
	backing_open: boolean;
	stakes: Record<string, number>;
	posts_left_this_beat: number;
}

export interface PitPublic {
	clock: { phase: Phase; label: string; ends_in_ms: number | null; stage_ends_in_ms: number | null };
	board: BoardRow[];
	round: number;
	rounds: number;
	beat: number | null;
	beats: number;
	commitment: string;
	/** After the reveal: whether the opened deal matches the seal. Null before it. */
	seal_checked: boolean | null;
	kinds: KindInfo[];
	/** Seat order, fixed for the match. */
	seats: PitSeat[];
	/** Open, oldest first. */
	offers: Offer[];
	/** This round's. */
	deals: Deal[];
	/** The last 60 lines. */
	room: RoomLine[];
	/** The dealer's plan, from the reveal on. */
	solution: Swap[] | null;
	crowd: PitCrowd;
}

export interface CallResult {
	offer_id: number | null;
	action: 'accept' | 'offer';
	/** `ok` or a refusal code. */
	code: string;
}

export interface LastCall {
	status: 'ok' | 'invalid' | 'late' | 'failed';
	latency_ms: number;
	error: string | null;
}

export interface SeatMine {
	kind: 'seat';
	seat_id: string;
	results: CallResult[];
	last_call: LastCall | null;
	usage: { calls: number; tokens: number; cost_usd: number | null };
}

export interface Back {
	back_id: number;
	round: number;
	seat_id: string;
	stake: number;
}

export interface SpectatorMine {
	kind: 'spectator';
	spectator_id: string;
	name: string;
	balance: number;
	posts: number;
	paid: number;
	won: number;
	next_price: number;
	post_ready_in_ms: number;
	backs: Back[];
}

export interface Usage {
	calls: number;
	tokens: number;
	cost_usd: number | null;
	late: number;
	invalid: number;
}

export interface PitAdmin {
	plan: Swap[];
	/** The last raw answer per seat. */
	answers: Record<string, unknown>;
	ledger: { kinds: Record<Kind, { total: number; expected: number }>; ok: boolean };
	crowd_ledger: { balances: number; pot: number; house: number; total: number; ok: boolean };
	usage: Record<string, Usage>;
}

/** The settings the screens need, from the match's settings. */
export interface PitSettings {
	rounds: number;
	beats: number;
	beat_ms: number;
	answer_ms: number;
	deal_ms: number;
	reveal_ms: number;
	stall_beats: number;
	kinds: number;
	target_kinds: number;
	bag_units: number;
	partners: number;
	units_per_partner: number;
	max_offer_units: number;
	offer_ttl_beats: number;
	max_open_offers: number;
	chat_max_bytes: number;
	crowd_max_bytes: number;
	unit_points: number;
	supply_points: number;
	done_points: number;
	early_points: number;
	crowd_start: number;
	post_price: number;
	post_step: number;
	post_cooldown_ms: number;
	crowd_per_beat: number;
	back_until_beat: number;
}

export interface ResultDetail {
	gained: number;
	supplied: number;
	done: number;
	early: number;
	done_beat: number | null;
	missing_end: number;
	deals: number;
	offers: number;
	accepts: number;
	refused: number;
	claims: number;
	bluffs: number;
	calls: number;
	late: number;
	invalid: number;
	tokens: number;
	cost_usd: number | null;
	voided: boolean;
}

export interface ResultSummary {
	round: number;
	voided: boolean;
	commitment: string | null;
	seal_checked: boolean | null;
	plan_swaps: number;
	deals: number;
	units_moved: number;
	done: number;
	bluffs: number;
	order_like: number;
	winner: string | null;
	ended_by: string;
	crowd: { posts: number; paid: number; backers: number; pot_paid: number; carried: number };
}
