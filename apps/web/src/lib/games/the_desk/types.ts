// The Desk's live document and results, typed. The authoritative shape is
// crates/botshot-games/src/the_desk/doc.rs and results.rs; docs/games/the-desk.md (sections 7 and
// 8) describes it.

import type { Json } from '../../api/types.ts';

export type Desk = 'A' | 'B' | 'C' | 'D';
export type Role = 'maker' | 'trend' | 'arb' | 'scout';
export type Look = 'trending_up' | 'trending_down' | 'ranging' | 'volatile' | 'halted' | 'unlisted';
export type Phase = 'setup' | 'trading' | 'over';
export type Control = 'house' | 'console';
export type AgentStatus = 'working' | 'moving' | 'closing' | 'gone';
export type GoneWhy = 'recall' | 'blown_out' | 'walkout' | 'disqualified';
export type Op = 'hire' | 'fund' | 'withdraw' | 'move' | 'recall';

export interface DeskClock {
	phase: Phase;
	label: string;
	ends_in_ms: number | null;
	stage_ends_in_ms: number | null;
}

export interface BoardRow {
	seat_id: string;
	rank: number;
	/** Worth. */
	value: number;
	label: string;
	/** Worth against the starting treasury. */
	delta: number | null;
	status: 'in' | 'out' | 'winner';
}

export interface StageInfo {
	/** 1-based. */
	n: number;
	kind: 'semi' | 'final';
	table: 'A' | 'B' | 'F';
	/** Seats that go through: 2 in a semi, 0 in the final. */
	advance: number;
}

export interface AgentView {
	/** Desk letter and count: "B3". */
	agent_id: string;
	role: Role;
	/** A market, a pair ("OIL/GAS") or a sector. */
	target: string;
	status: AgentStatus;
	capital: number;
	/** For a gone agent, what was swept back. */
	equity: number;
	pnl: number;
	pnl_60s: number;
	/** Share of what it may hold. */
	exposure: number;
	/** Per minute at tempo 1. */
	wage: number;
	wages_paid: number;
	hired_ms: number;
	gone_ms: number | null;
	gone_why: GoneWhy | null;
}

export interface DeskView {
	desk: Desk;
	/** Null: a house filler, not a seat. */
	seat_id: string | null;
	name: string;
	entry: string;
	control: Control;
	thinking: boolean;
	rank: number;
	arrears: boolean;
	orders: number;
	worth: number;
	treasury: number;
	trading_pnl: number;
	wages_paid: number;
	fees_paid: number;
	/** Working ones, then the last four gone. */
	agents: AgentView[];
}

export interface MarketAgent {
	agent_id: string;
	desk: Desk;
	role: Role;
}

export interface LastChange {
	kind: string;
	detail: Record<string, Json>;
	at_ms: number;
}

export interface MarketView {
	sym: string;
	name: string;
	sector: string;
	book: 'thick' | 'thin';
	pair: string | null;
	status: 'trading' | 'halted' | 'unlisted';
	look: Look;
	mark: number | null;
	/** Percent. */
	change_60s: number;
	change_5m: number;
	vol_60s: number;
	spread_bps: number | null;
	agents: MarketAgent[];
	last_change: LastChange | null;
}

export interface Upcoming {
	id: number;
	kind: string;
	target: string;
	lands_in_ms: number;
}

export interface RadioLine {
	at_ms: number;
	desk: Desk;
	by: Control;
	text: string;
	orders: string[];
}

export type Fees = Record<Op, number>;
export type Wages = Record<Role, number>;

export interface Leader {
	desk: Desk;
	since_ms: number;
	/** "trend NET +4,100". */
	why: string;
}

export interface DeskPublic {
	clock: DeskClock;
	board: BoardRow[];
	stage: StageInfo;
	desks: DeskView[];
	markets: MarketView[];
	upcoming: Upcoming[];
	radio: RadioLine[];
	fees: Fees;
	wages: Wages;
	leader: Leader | null;
}

export interface ScoutReport {
	id: number;
	kind: string;
	target: string;
	lands_at_ms: number;
	detail: Record<string, Json>;
}

export type CallStatus = 'ok' | 'invalid' | 'late' | 'failed' | 'superseded';

export interface LastCall {
	call_id: string;
	status: CallStatus;
	latency_ms: number;
	answer: Json;
	/** Show clock when the call ended. */
	at_ms: number;
}

/** A desk's house calls this stage (the organizer's document). */
export interface DeskUsage {
	calls: number;
	ok: number;
	late: number;
	invalid: number;
	failed: number;
	superseded: number;
	discarded: number;
	prompt_tokens: number;
	completion_tokens: number;
	cost_usd: number;
}

export interface DeskMine {
	/** Null when the seat has no desk at this table (or was disqualified). */
	desk: Desk | null;
	control: Control;
	/** What each agent could hand back now, by agent id. */
	free: Record<string, number>;
	scout_reports: ScoutReport[];
	last_call: LastCall | null;
}

export interface ScheduleItem {
	id: number;
	kind: string;
	target: string;
	at_ms: number;
	detail: Record<string, Json>;
	landed: boolean;
}

export interface LedgerCheck {
	treasuries: number;
	agents: number;
	wages: number;
	order_fees: number;
	total: number;
	exchange_cash_zero: boolean;
	positions_net_zero: boolean;
	mirrors: boolean;
	ok: boolean;
}

export interface DeskAdmin {
	characters: Record<string, string>;
	fair: Record<string, number>;
	/** Percent, by pair. */
	gaps: Record<string, number>;
	schedule: ScheduleItem[];
	ledger: LedgerCheck;
	last_prompts: Record<string, string>;
	usage: Partial<Record<Desk, DeskUsage>>;
	last_calls: Partial<Record<Desk, LastCall | null>>;
}

/** The match settings the screens use. */
export interface DeskSettings {
	tempo: number;
	setup_s: number;
	semi_s: number;
	final_s: number;
	max_agents: number;
	max_per_role: number;
	max_scouts: number;
	start_treasury: number;
	min_capital: number;
	max_capital: number;
	leverage: number;
	blowout_frac: number;
	public_lead_s: number;
	scout_lead_s: number;
	listing_notice_s: number;
	halt_s: number;
	console_idle_s: number;
	arrears_grace_s: number;
	model: string;
}

/** `ModuleResultRow.detail` (section 8). */
export interface ResultDetail {
	worth: number;
	treasury: number;
	agents_equity: number;
	trading_pnl: number;
	wages: number;
	fees: number;
	exchange_fees: number;
	hires: number;
	funds: number;
	withdraws: number;
	moves: number;
	recalls: number;
	blown_out: number;
	walkouts: number;
	rejected: number;
	peak_worth: number;
	console_ms: number;
	house_calls: number;
	late: number;
	invalid: number;
	failed: number;
	superseded: number;
	discarded: number;
	prompt_tokens: number;
	completion_tokens: number;
	cost_usd: number;
	scout_reports: number;
	gone: number;
	scouts: number;
}

export interface RankRow {
	desk: Desk;
	seat_id: string | null;
	name: string;
	worth: number;
}

/** `ModuleStageResult.summary`. */
export interface ResultSummary {
	kind: 'semi' | 'final';
	table: 'A' | 'B' | 'F';
	ranks: RankRow[];
	advance: string[];
	fillers: string[];
	changes: number;
	by_role: Record<Role, { agents: number; pnl: number; wages: number }>;
	house_calls: number;
	cost_usd: number;
}
