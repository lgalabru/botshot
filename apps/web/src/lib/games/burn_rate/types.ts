// Burn Rate's live document and results, typed. The authoritative shape is
// crates/botshot-games/src/burn_rate/doc.rs and results.rs; docs/games/burn-rate.md describes it.

export type Sym = 'ARC' | 'BEL' | 'CYN';
export type Tier = 'small' | 'medium' | 'large';
export type Trigger = 'news' | 'move' | 'routine';
export type SeatStatus = 'in' | 'out' | 'winner';

export const SYMS: readonly Sym[] = ['ARC', 'BEL', 'CYN'];
export const TIERS: readonly Tier[] = ['small', 'medium', 'large'];
export const CLASSES = ['plain', 'hedged', 'misleading', 'numeric'] as const;

export interface BoardRow {
	seat_id: string;
	rank: number;
	value: number;
	label: string;
	delta: number | null;
	status: SeatStatus;
}

export interface NewsView {
	id: string;
	sym: Sym;
	at_ms: number;
	headline: string;
	body: string;
	landed: null | { impact_pct: number; meaning: string; class: string };
}

export interface Thinking {
	call_id: string;
	tier: Tier;
	trigger: Trigger;
	started_ms: number;
	reserved: number;
}

export interface AgentView {
	seat_id: string;
	name: string;
	status: SeatStatus;
	/** The entry's summary line. */
	policy: string;
	wallet: number;
	cash: number;
	reserved: number;
	trading_pnl: number;
	spent_thinking: number;
	spent_desk: number;
	/** Spend over the last 60 s, per minute. */
	burn_per_min: number;
	positions: Record<Sym, number>;
	/** Fractions of the exposure limit, −1 to 1. */
	targets: Record<Sym, number>;
	calls: Record<Tier, number>;
	thinking: Thinking | null;
	last_say: string | null;
	out_at_ms: number | null;
}

export interface BigThink {
	call_id: string;
	seat_id: string;
	tier: Tier;
	reserved: number;
	/** Of the wallet, as a fraction. */
	share: number;
	charge: number | null;
	verdict: 'pending' | 'paid_off' | 'did_not';
}

export interface BurnPublic {
	clock: { phase: 'trading' | 'over'; label: string; ends_in_ms: number | null; stage_ends_in_ms: number | null };
	board: BoardRow[];
	level: { n: number; multiplier: number; next_at_ms: number | null };
	/** Credits per 1,000 tokens at this level. */
	prices: Record<Tier, { in: number; out: number }>;
	desk_fee_per_s: number;
	tokens: { sym: Sym; name: string; mark: number; change_60s: number }[];
	/** The last six, newest first. */
	news: NewsView[];
	/** Seat order. */
	agents: AgentView[];
	big_think: BigThink | null;
}

export interface LastCall {
	call_id: string;
	tier: Tier;
	trigger: Trigger;
	status: string;
	prompt_bytes: number;
	prompt_tokens: number;
	completion_tokens: number;
	reserved: number;
	charge: number;
	/** The raw answer text. */
	answer: string;
}

export interface BurnMine {
	brief: string;
	options: Record<string, string | number>;
	next_routine_in_ms: number | null;
	last_call: LastCall | null;
}

export interface BurnAdmin {
	fair: Record<Sym, number>;
	news_queue: { id: string; sym: Sym; class: string; at_ms: number; impact_pct: number }[];
	ledger: { seats: number; escrow: number; thinking: number; desk: number; fees: number; house: number; total: number; conserved: boolean };
	last_prompts: Record<string, string>;
}

/** The settings the screens need, from the match's settings. */
export interface BurnSettings {
	start_wallet: number;
	duration_ms: number;
	level_ms: number;
	verdict_ms: number;
	news_delay_ms: number;
	news_land_ms: number;
	big_think_share: number;
	desk_fee: number;
}

export interface ResultDetail {
	wallet: number;
	trading_pnl: number;
	spent_thinking: number;
	spent_desk: number;
	fees: number;
	calls: Record<Tier, number>;
	wasted: number;
	refused: number;
	big_thinks: number;
	paid_off: number;
	out_at_ms: number | null;
	out_level: number | null;
}

export interface ResultSummary {
	end: 'last_running' | 'bell' | 'all_out' | string;
	winner_seat_id: string | null;
	duration_ms: number;
	levels: number;
	calls: number;
	credits_thinking: number;
	credits_desk: number;
	news: { id: string; sym: Sym; class: string; impact_pct: number; best_seat_id: string | null }[];
	reads: Record<string, Record<Tier, { right: number; total: number }>>;
}
