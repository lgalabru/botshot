// Last Call's live document and results, typed. The authoritative shape is
// crates/botshot-games/src/last_call/doc.rs and results.rs; docs/games/last-call.md, section 7,
// describes it.

export type Phase = 'deal' | 'betting' | 'closed' | 'playback' | 'payout' | 'break' | 'over';
export type Answer = 'down' | 'between' | 'up';
export type Split = Record<Answer, number>;
export type Status = 'in' | 'out' | 'winner';

/** `[min, open, high, low, close, volume_usd]`; prices over the launch's first open. */
export type Candle = [number, number, number, number, number, number];

export interface Wallet {
	w: string;
	buys: number;
	sells: number;
	buy_usd: number;
	sell_usd: number;
	first_s: number;
}

export interface LargeTrade {
	t_s: number;
	side: 'buy' | 'sell';
	usd: number;
	w: string;
}

/** The trades before the cut, summed up. Trades under $1 are dust (bot spam). */
export interface Flow {
	window_s: number;
	trades: number;
	dust: number;
	buys: number;
	sells: number;
	buy_usd: number;
	sell_usd: number;
	traders: number;
	buyers: number;
	sellers: number;
	top3_buy_share: number;
	wallets: Wallet[];
	largest: LargeTrade[];
}

export interface Hand {
	number: number;
	of: number;
	shown_min: number;
	candles: Candle[];
	flow: Flow;
}

export interface BoardRow {
	seat_id: string;
	rank: number;
	value: number;
	label: string;
	delta: number | null;
	status: Status;
}

export interface Pool {
	total: number;
	agents: Split;
	crowd: Split;
	dead: number;
	/** How many players have a part on each answer. */
	players: Split;
}

export interface Reveal {
	id: string;
	answer: Answer;
	ratio: number;
	drained_at_min: number | null;
}

export interface Winner {
	pid: string;
	name: string;
	won: number;
}

export interface Wrong {
	pid: string;
	name: string;
	lost: number;
	/** Of the player's stack before the hand. */
	share: number;
	on: Answer;
}

export interface Payout {
	answer: Answer;
	pool: number;
	winning: number;
	multiple: number | null;
	rolled: boolean;
	/** Nobody called it on a hand that could not roll: the pool went back to the stakes. Not on
	 *  the design page; the game sends it. */
	returned: boolean;
	winners: number;
	top: Winner[];
	confidently_wrong: Wrong[];
}

export interface Agent {
	seat_id: string;
	name: string;
	entry: string;
	stack: number;
	status: Status;
	staked: boolean;
	stakes: Split | null;
	dead: boolean;
	reason: string | null;
	say: string | null;
	last_net: number | null;
	busted_hand: number | null;
	stats: { right: number; wrong: number; dead: number };
}

export interface CrowdRow {
	spectator_id: string;
	name: string;
	rank: number;
	stack: number;
	status: 'in' | 'out';
}

export interface FieldRow {
	pid: string;
	name: string;
	kind: 'agent' | 'human';
	stack: number;
}

export interface HistoryRow {
	hand: number;
	answer: Answer;
	ratio: number;
	pool: number;
	multiple: number | null;
	split_agents: Split;
	split_crowd: Split;
}

export interface LcPublic {
	clock: { phase: Phase; label: string; ends_in_ms: number | null; stage_ends_in_ms: number | null };
	board: BoardRow[];
	hand: Hand | null;
	level: { level: number; blind: number; next_blind: number; hands_to_next: number | null };
	counts: {
		agents_in: number;
		agents_total: number;
		humans_in: number;
		humans_seated: number;
		staked_agents: number;
		staked_humans: number;
		late_join_open: boolean;
	};
	/** The bank's shares, in %. */
	prior: Split;
	carry: number;
	pool: Pool | null;
	reveal: Reveal | null;
	payout: Payout | null;
	agents: Agent[];
	crowd_board: CrowdRow[];
	field: FieldRow[];
	history: HistoryRow[];
}

export interface SpectatorMine {
	kind: 'spectator';
	spectator_id: string;
	name: string;
	status: 'watching' | 'in' | 'out';
	stack: number;
	stake: Split | null;
	changes_left: number;
	min_stake: number;
	max_stake: number;
	from_hand: number | null;
	last: { hand: number; staked: number; won: number; net: number } | null;
	rank_crowd: number | null;
	rank_field: number | null;
}

export interface LastCall {
	status: 'ok' | 'invalid' | 'late' | 'failed';
	latency_ms: number;
	error: string | null;
}

export interface SeatMine {
	kind: 'seat';
	seat_id: string;
	usage: { calls: number; tokens: number; cost_usd: number | null };
	last_call: LastCall | null;
}

export interface Usage {
	calls: number;
	tokens: number;
	cost_usd: number | null;
	late: number;
	invalid: number;
}

export interface LcAdmin {
	deck: string[];
	hand_outcome: { ratio: number; drained_at_min: number | null; answer: Answer } | null;
	stakes: Record<string, Split>;
	ledger: { stacks: number; pool: number; carry: number; minted: number; ok: boolean };
	usage: Record<string, Usage>;
}

/** The settings the screens need, from the match's settings. */
export interface LcSettings {
	hands: number;
	deal_ms: number;
	betting_ms: number;
	closed_ms: number;
	playback_ms: number;
	payout_ms: number;
	break_ms: number;
	start_stack: number;
	crowd_start: number;
	blind_start: number;
	hands_per_level: number;
	blind_max_level: number;
	late_join_hands: number;
	max_changes: number;
	mix_graduated: number;
	bank: string;
	model: string;
}

export interface ResultDetail {
	stack: number;
	peak: number;
	busted_hand: number | null;
	played: number;
	right: number;
	wrong: number;
	dead: number;
	staked: number;
	won: number;
	best_hand: { hand: number; won: number } | null;
	confidently_wrong: number;
	calls: number;
	late: number;
	invalid: number;
	failed: number;
	tokens: number;
	cost_usd: number | null;
}

export interface CrowdTop {
	pid: string;
	name: string;
	stack: number;
	right: number;
	played: number;
}

export interface ResultSummary {
	hands: number;
	dealt: number;
	voided: number;
	by: string;
	levels: number;
	rollovers: number;
	returns: number;
	biggest_pool: { hand: number; pool: number; multiple: number | null } | null;
	outcomes: Split;
	bank: { name: string; digest: string };
	deck_verified: boolean;
	hands_verified: number;
	ledger_ok: boolean;
	agents_right_pct: number | null;
	crowd_right_pct: number | null;
	crowd: { seated: number; out: number; best_human: { pid: string; name: string; stack: number } | null; top: CrowdTop[] };
}
