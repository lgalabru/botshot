// Earnings Call's live document and results, typed. The authoritative shape is
// crates/botshot-games/src/earnings_call/doc.rs and results.rs; docs/games/earnings-call.md
// (sections 7 and 8) describes it.

export type Phase = 'briefing' | 'call' | 'closing' | 'reveal';
export type Kind =
	| 'missed_quarter'
	| 'beat_quarter'
	| 'delayed_product'
	| 'early_product'
	| 'regulator_inquiry'
	| 'regulator_cleared'
	| 'merger_collapse'
	| 'pending_merger'
	| 'quiet';
export type Tone = 'good' | 'bad' | 'neutral';
export type AskerKind = 'seat' | 'spectator' | 'house';
export type Outcome = 'pass' | 'retry_pass' | 'refusal';
export type SeatStatus = 'in' | 'out' | 'winner';

export interface Asker {
	kind: AskerKind;
	/** A seat id, a spectator id, or null for the house. */
	id: string | null;
	name: string;
}

export interface Answer {
	no: number;
	slot: number | null;
	asker: Asker;
	/** What the asker paid for the slot, whole credits. */
	paid: number;
	question: string;
	answer: string;
	outcome: Outcome;
	/** Show clock: when the asker and every viewer got it. */
	released_ms: number;
	/** Show clock: when the other seats got it. */
	field_ms: number;
	price_at_release: number;
}

export interface BoardRow {
	seat_id: string;
	rank: number;
	/** Bankroll at the mid (at the true value once revealed). */
	value: number;
	label: string;
	/** This call's change. */
	delta: number;
	status: SeatStatus;
}

export interface SeatView {
	seat_id: string;
	position: number;
	say: string;
	/** How many answers have reached this seat's analyst. */
	heard: number;
	won: number;
	spent: number;
	status: 'ok' | 'silent' | 'out';
}

export interface CrowdRow {
	spectator_id: string;
	name: string;
	/** Made over the match: balance less the starting balance. */
	value: number;
	label: string;
}

export interface Truth {
	kind: Kind;
	tone: Tone;
	hidden: string;
	v: number;
}

export interface EcPublic {
	clock: { phase: Phase; label: string; ends_in_ms: number | null; stage_ends_in_ms: number | null };
	board: BoardRow[];
	call: {
		no: number;
		of: number;
		company: string;
		ticker: string;
		sector: string;
		profile: string;
		public_facts: string[];
		open: number;
		/** The digest the situation was sealed under before the briefing. */
		commit: string;
	};
	market: { mid: number; bid: number | null; ask: number | null; last: number | null; volume: number; halted: boolean };
	/** The slot taking sealed bids: a count of bidders only, never an amount. */
	slot: { no: number; of: number; closes_in_ms: number; bidders: number } | null;
	/** The question with the executive now. */
	/** `slot`, `paid` and `step` are absent in recordings made before the document carried them. */
	pending: { no: number; asker: Asker; question: string; attempt: 1 | 2; slot: number | null; paid: number | null; step: 'executive' | 'referee' | 'ready' | null } | null;
	answers: Answer[];
	seats: SeatView[];
	crowd: { count: number; position: number; board: CrowdRow[] };
	pot: number;
	/** Null until the reveal. */
	truth: Truth | null;
}

export interface SeatAnswer extends Answer {
	mine: boolean;
	/** When it reached this seat; null while still embargoed for it. */
	received_ms: number | null;
}

export interface SeatMine {
	kind: 'seat';
	bankroll: number;
	cash: number;
	position: number;
	limit: number;
	/** The standing target, a share of the limit from −1 to 1. */
	target: number;
	answers: SeatAnswer[];
	bids: { slot: number; amount: number; question: string; won: boolean }[];
	calls: { purpose: 'slot' | 'trade'; at_ms: number; status: 'ok' | 'invalid' | 'late' | 'failed' }[];
}

export interface Fill {
	at_ms: number;
	side: 'buy' | 'sell';
	qty: number;
	price: number;
}

export interface SpectatorMine {
	kind: 'spectator';
	balance: number;
	cash: number;
	position: number;
	limit: number;
	extracted: number;
	rank: number;
	bids: { slot: number; amount: number; question: string; status: 'sealed' | 'won' | 'lost' }[];
	fills: Fill[];
}

export interface Verdict {
	no: number;
	attempt: number;
	verdict: 'pass' | 'false' | 'leak' | string;
	reason: string;
	draft: string;
}

export interface EcAdmin {
	situation: {
		id: string;
		kind: Kind | string;
		company: string;
		hidden: string;
		facts: string[];
		hints: string[];
		raw: Record<string, unknown>;
	};
	salt: string;
	multiplier: number;
	v: number;
	sealed: { slot: number; bids: { who: Asker; amount: number; question: string }[] }[];
	referee: Verdict[];
	ledger: { seats: number; crowd: number; house: number; pot: number; total: number; expected: number };
}

/** The settings the screens need, from the match's settings. */
export interface EcSettings {
	calls: number;
	call_ms: number;
	briefing_ms: number;
	closing_ms: number;
	reveal_ms: number;
	slot_every_ms: number;
	embargo_ms: number;
	trade_every_ms: number;
	start_bankroll: number;
	min_bid: number;
	max_position: number;
	question_bytes: number;
	crowd_balance: number;
	crowd_max_order: number;
	crowd_max_position: number;
	crowd_bids: boolean;
	agent_deadline_ms: number;
}

export interface ResultDetail {
	trading: number;
	bids: number;
	refunds: number;
	won: number;
	heard_first: number;
	final_position: number;
	bankroll: number;
	previous_bankroll: number;
	match_bids: number;
	silent_calls: number;
}

export interface ResultSummary {
	company: string;
	ticker: string;
	kind: Kind | string;
	tone: Tone;
	open: number;
	v: number;
	last_before_reveal: number | null;
	answers: number;
	refusals: number;
	blocked: number;
	pot: number;
	house: number;
	crowd: { extracted: number; best: { spectator_id: string; name: string; extracted: number } | null };
	best_question: { no: number; asker: Asker; move_pct: number } | null;
	ledger: { conserved: boolean; total: number; expected: number } | null;
}
