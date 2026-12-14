// The botshot HTTP and feed contract, as types.
//
// This file is the single definition of every JSON shape that crosses between the web app and
// `botshot-server`. The Rust server mirrors it with serde types; docs/api.md lists the routes
// that carry them. Change this file, the server and docs/api.md together.
//
// Conventions: field names are snake_case. Times are RFC 3339 UTC strings. Prices and account
// values are US dollars. Returns are fractions (0.012 is +1.2%). Absent values are `null`, never
// omitted, unless a field is marked optional because only some tiers receive it.

export type Iso = string;
export type MatchId = string;
export type SeatId = string;
export type ArenaId = string;
export type Digest = string; // lowercase hex SHA-256

/** The twelve formats of Games.md (docs/platform.md, section 2), plus `sandbox`: a small module
 *  game that exists to exercise the platform (the mock serves it; a real server may too). */
export type GameId =
	| 'the_squeeze'
	| 'stop_hunt'
	| 'pick_off'
	| 'the_pit'
	| 'secret_ingredient'
	| 'paper_trail'
	| 'fine_print'
	| 'fine_print_shared'
	| 'the_desk'
	| 'burn_rate'
	| 'earnings_call'
	| 'table_stakes'
	| 'last_call'
	| 'stop_hunt_full'
	| 'sandbox';

/** Every game id, in Games.md order, then `sandbox`. */
export const GAME_IDS: readonly GameId[] = [
	'the_squeeze',
	'stop_hunt',
	'pick_off',
	'the_pit',
	'secret_ingredient',
	'paper_trail',
	'fine_print',
	'fine_print_shared',
	'the_desk',
	'burn_rate',
	'earnings_call',
	'table_stakes',
	'last_call',
	'stop_hunt_full',
	'sandbox'
];

/** Arbitrary JSON, as module games publish it. */
export type Json = null | boolean | number | string | Json[] | { [key: string]: Json };
export type MarketKind = 'practice' | 'mtx';

// ---------------------------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------------------------

/** The body of every non-2xx response. */
export interface ApiError {
	error: { code: ErrorCode; message: string };
}

export type ErrorCode =
	| 'bad_request' // 400: the request is malformed or breaks a rule; `message` says which
	| 'unauthorized' // 401: no credential, or one the server does not know
	| 'forbidden' // 403: a valid credential that may not do this
	| 'not_found' // 404
	| 'conflict' // 409: not allowed in the match's current phase
	| 'too_large' // 413: entry over its size limit
	| 'unavailable' // 503: something this needs is not configured (a model, a simulator)
	| 'internal'; // 500

// ---------------------------------------------------------------------------------------------
// Status and catalog
// ---------------------------------------------------------------------------------------------

/** GET /api/status */
export interface Status {
	service: 'botshot';
	stage: string;
	version: string;
	revision: string | null;
	mtx_revision: string;
	started_at_unix: number;
	uptime_seconds: number;
	runs_matches: boolean;
	/** `open`: anyone who can reach the server is an organizer (local development). */
	admin_auth: 'open' | 'required';
	/** The model gateway's menu for module games, the default first. Never the endpoint or a key. */
	models: GatewayModel[];
	runtime: {
		cloud_run_service: string | null;
		cloud_run_revision: string | null;
		memory_limit_bytes: number | null;
	};
}

/** GET /api/admin/session: 200 with this, or 401. */
export interface AdminSession {
	/** How this caller was recognised as an organizer. */
	via: 'open' | 'key' | 'identity';
	/** The signed-in address when `via` is `identity`. */
	identity: string | null;
}

/** GET /api/catalog: everything needed to describe and configure a match. */
export interface Catalog {
	games: GameInfo[];
	markets: MarketInfo[];
	/** Language models that can back Fine Print prompts. */
	models: ModelInfo[];
	/** The model gateway's menu for module games, the default first; the same list as
	 *  `Status.models`. A module game that takes a model offers it as its `model` setting. */
	gateway_models: GatewayModel[];
	/** Built-in Stop Hunt traders that can fill a seat. */
	house_traders: HouseTraderInfo[];
	fine_print: {
		/** The fixed instructions every prompt is appended to. Public. */
		fixed_instructions: string;
		/** JSON Schema of the answer the model must give. */
		answer_schema: unknown;
	};
	stop_hunt: {
		layout_version: number;
		/** Largest model file accepted, in bytes. */
		max_model_bytes: number;
		tensors: { name: string; direction: 'input' | 'output'; shape: number[]; dtype: string }[];
		observation: { index: number; name: string; meaning: string }[];
		/** Sample model files a player can download to try the upload. */
		samples: { name: string; description: string; url: string }[];
	};
}

export interface GameInfo {
	id: GameId;
	name: string;
	summary: string;
	/** What one stage is called on screen: Fine Print has heats, Stop Hunt has rounds. */
	stage_label: string;
	entry_kind: EntryKind;
	/** The settings form, in display order. */
	settings: SettingField[];
	presets: Preset[];
	/** `arena`: Fine Print and Stop Hunt, drawn from `tick`/`event`. `module`: publishes a `Doc`. */
	engine: 'arena' | 'module';
	/** Its number in Games.md, 1 to 12 (0 for `sandbox`). */
	number: number;
	/** One line, for cards. */
	tagline: string;
	seats: { min: number; max: number };
	/** Module games; null when a seat brings nothing (The Desk) and for arena games. */
	entry: EntrySpec | null;
	/** Null when spectators only watch. */
	crowd: CrowdSpec | null;
	/** Built-in entries an organizer can seat. */
	house: HouseOption[];
	/** A version kept so its recorded matches still open and replay, no longer offered when a
	 *  match is created: a later version under another id replaces it. Missing means false. */
	retired?: boolean;
}

/** `prompt` and `model` are the arena games'. */
export type EntryKind = 'prompt' | 'model' | 'module' | 'none';

/** What a module game's entry is made of (docs/platform.md, section 3). */
export interface EntrySpec {
	text: {
		label: string;
		help: string;
		max_bytes: number;
		placeholder: string;
		/** The fixed text the game wraps around every entry (what every seat's model reads before
		 *  it), shown wherever an entry is written or read. Missing or null: the game shows none. */
		house_text?: string | null;
	} | null;
	/** Knobs sent with the entry; the same field type as match settings. */
	options: SettingField[];
	files: FileSlot[];
	rewrite_between_stages: boolean;
	/** True: every posted entry is public at once. False: public when the match ends. */
	public: boolean;
}

export interface FileSlot {
	slot: string;
	label: string;
	help: string;
	max_bytes: number;
	required: boolean;
	/** As the `accept` attribute of a file input: ".onnx,.txt" or a media type. */
	accept: string;
}

export interface CrowdSpec {
	summary: string;
	start_balance: number | null;
}

export interface HouseOption {
	id: string;
	label: string;
	description: string;
}

export type SettingValue = number | string | boolean | string[];
/** A match's settings, by `SettingField.key`. Most keys only matter to the form the catalog
 *  describes. Clients read two by name: `prompt_cap_bytes` (Fine Print: the longest prompt, in
 *  bytes) and `house_choice` (Stop Hunt: whether a player may pick a built-in trader instead of
 *  uploading a model; organizers always may). */
export type Settings = Record<string, SettingValue>;

export interface SettingField {
	key: string;
	label: string;
	help: string;
	/** Fields with the same group are shown together under this heading. */
	group: string;
	kind: 'int' | 'float' | 'bool' | 'choice' | 'choice_list' | 'text';
	min: number | null;
	max: number | null;
	step: number | null;
	unit: string | null;
	/** For `choice` and `choice_list`. */
	choices: Choice[] | null;
	/** For `choice_list`: the key of the `int` setting that gives the list's length. */
	length_from: string | null;
	default: SettingValue;
}

export interface Choice {
	value: string;
	label: string;
	/** Shown under the choice. When `available` is false it says why. */
	note: string | null;
	available: boolean;
}

export interface Preset {
	id: string;
	label: string;
	description: string;
	settings: Settings;
}

export interface MarketInfo {
	id: MarketKind;
	label: string;
	description: string;
	available: boolean;
	note: string | null;
	scenarios: ScenarioInfo[];
}

export interface ScenarioInfo {
	id: string;
	label: string;
	description: string;
	/** The most steps the scenario can run for. Null when it can run for any length. */
	max_steps: number | null;
	/** Whether `max_steps` is the only length it runs for, as every MTX scenario does: a Fine
	 *  Print heat (turns × steps per turn, plus the stagger for each extra run) or a Stop Hunt
	 *  leg must then be exactly that long, or the match cannot be locked. */
	fixed_steps: boolean;
	/** Whether accounts can be liquidated. Fine Print plays only scenarios where this is false,
	 *  Stop Hunt only those where it is true. */
	has_margin: boolean;
}

export interface ModelInfo {
	/** `configured`: the endpoint the server was started with. `test`: a stand-in that gives
	 *  random valid answers and ignores the prompt, for trying the flow. */
	id: 'configured' | 'test';
	label: string;
	description: string;
	available: boolean;
	note: string | null;
}

/** One model on the model gateway's menu: what a module game's `model` setting names. */
export interface GatewayModel {
	/** `test` is always there; the others come from the server's `BOTSHOT_LLM_MENU`
	 *  (or `configured` for a single `BOTSHOT_LLM_MODEL`). */
	id: string;
	label: string;
	available: boolean;
	/** Why it is not available, in words. */
	note: string | null;
	/** Whether games use it when their settings name none. */
	default: boolean;
	/** US dollars per million tokens, when the endpoint publishes prices. */
	input_price: number | null;
	output_price: number | null;
}

export interface HouseTraderInfo {
	id: string;
	label: string;
	description: string;
}

// ---------------------------------------------------------------------------------------------
// Matches
// ---------------------------------------------------------------------------------------------

export type Phase =
	| 'draft' // being set up; nobody can join
	| 'registration' // seats can join and entries can be written for the first stage
	| 'locked' // entries for the next stage are frozen; ready to start
	| 'running' // a stage is live
	| 'paused' // a stage is live but its clock is held
	| 'intermission' // a stage has ended and the next one's entries are open
	| 'finished'
	| 'cancelled';

export type AdminAction =
	| 'open_registration' // draft -> registration
	| 'lock' // registration | intermission -> locked
	| 'unlock' // locked -> registration | intermission
	| 'start' // locked -> running
	| 'pause' // running -> paused
	| 'resume' // paused -> running
	| 'cancel_stage' // running | paused -> locked; the stage is void and can be started again
	| 'cancel'; // anything but finished -> cancelled

/** One row of GET /api/admin/matches and GET /api/matches. */
export interface MatchSummary {
	id: MatchId;
	name: string;
	game: GameId;
	phase: Phase;
	/** Index of the current stage, or of the next one to run. */
	stage: number;
	stage_count: number;
	seats: number;
	created_at: Iso;
	updated_at: Iso;
	/** Whether `GET /api/matches/:id/replay` has something to play. */
	has_replay: boolean;
	media: MediaInfo[];
	/** Free labels; the harness tags its runs `harness`. */
	tags: string[];
}

/** One file stored with a match: a run's video, its poster, its summary. */
export interface MediaInfo {
	name: string;
	bytes: number;
	content_type: string;
	uploaded_at: Iso;
}

/** A match as anyone may see it. */
export interface MatchView {
	id: MatchId;
	name: string;
	game: GameId;
	phase: Phase;
	settings: Settings;
	stage: number;
	stage_count: number;
	/** What one stage is called: "Heat" or "Round". */
	stage_label: string;
	/** Whether new seats can join with the join code right now. */
	join_open: boolean;
	seats: Seat[];
	/** The entry each seat has for each stage up to the current one. Prompts are public from the
	 *  moment they are submitted; model files are shown by digest only. */
	entries: Entry[];
	/** Finished stages, in order. */
	results: StageResult[];
	standings: Standing[];
	/** Stop Hunt only. */
	bracket: Bracket | null;
	/** Module games: finished stages, in order. Empty for arena games. */
	module_results: ModuleStageResult[];
	/** The last frame of the match record: its number and chain hash. */
	record_head: RecordHead | null;
	created_at: Iso;
	updated_at: Iso;
	has_replay: boolean;
	media: MediaInfo[];
	tags: string[];
}

/** A match as an organizer sees it: GET /api/admin/matches/:id and every admin response. */
export interface MatchAdminView extends MatchView {
	join_code: string | null;
	/** The secret each seat signs in with. Baseline and house seats have none. */
	seat_tokens: Record<SeatId, string>;
	/** What the organizer may do in this phase. The console shows exactly these. */
	allowed_actions: AdminAction[];
	/** Why `lock` or `start` would be refused right now, in words. Empty when nothing blocks. */
	blockers: string[];
}

export interface RecordHead {
	seq: number;
	hash: Digest;
}

export type SeatKind =
	| 'player' // a team; signs in with a seat token
	| 'baseline' // Fine Print: a fixed rule run for reference; never ranked
	| 'house'; // a built-in entry: a Stop Hunt trader, or one of a module game's `GameInfo.house`

export interface Seat {
	id: SeatId;
	name: string;
	kind: SeatKind;
	/** Whether the seat has an entry for the current or next stage. */
	has_entry: boolean;
	/** Stop Hunt: out of the bracket. */
	eliminated: boolean;
	joined_at: Iso;
}

// ---------------------------------------------------------------------------------------------
// Entries
// ---------------------------------------------------------------------------------------------

export type Entry = PromptEntry | ModelEntry | HouseEntry | ModuleEntry;

interface EntryBase {
	seat_id: SeatId;
	/** The stage this entry is for. Stop Hunt entries are for the whole bracket: always 0. */
	stage: number;
	submitted_at: Iso;
	/** Frozen: the stage it is for has been locked. */
	locked: boolean;
}

/** Fine Print: the whole entry is this text. */
export interface PromptEntry extends EntryBase {
	kind: 'prompt';
	text: string;
	/** UTF-8 length. The cap is on bytes, not characters. */
	bytes: number;
	digest: Digest;
	/** True when the seat wrote nothing new for this stage and its previous prompt carries over. */
	carried: boolean;
	/** The seat that posted byte-identical text earlier in the match, if any. A duplicate earns
	 *  no points. A seat's own earlier prompt does not count. */
	duplicate_of: SeatId | null;
}

/** Stop Hunt: an uploaded Trader model. The bytes are never served back. */
export interface ModelEntry extends EntryBase {
	kind: 'model';
	filename: string;
	bytes: number;
	digest: Digest;
	qualification: Qualification;
}

/** Stop Hunt: a built-in trader standing in for a model. */
export interface HouseEntry extends EntryBase {
	kind: 'house';
	house_id: string;
	label: string;
}

/** Whether a model loaded, matched the tensor contract and answered inside the deadline. */
export interface Qualification {
	status: 'pending' | 'passed' | 'failed';
	detail: string | null;
}

/** A module game's entry (docs/platform.md, section 3). In views other than the seat's own and the
 *  organizer's, `text`, `options` and file names are blanked unless the game's entries are public
 *  or the match is finished. */
export interface ModuleEntry {
	kind: 'module';
	seat_id: SeatId;
	stage: number;
	submitted_at: Iso;
	locked: boolean;
	/** SHA-256 over text, options and file digests. */
	digest: Digest;
	/** One line the game writes: "Brief, 412 bytes · thinks every 3rd step". */
	summary: string;
	text: string | null;
	options: Record<string, SettingValue>;
	files: EntryFile[];
	house_id: string | null;
	check: EntryCheck;
}

export interface EntryCheck {
	status: 'pending' | 'passed' | 'failed';
	detail: string | null;
}

export interface EntryFile {
	slot: string;
	filename: string;
	bytes: number;
	digest: Digest;
}

/** PUT /api/me/entry for a module game: text and options, or a built-in entry. */
export type ModuleEntryRequest =
	| { kind: 'module'; text?: string; options?: Record<string, SettingValue> }
	| { kind: 'house'; house_id: string };

/** PUT /api/me/entry and PUT /api/admin/matches/:id/seats/:seat/entry, as JSON.
 *  A model file is sent instead as the raw request body with
 *  `Content-Type: application/octet-stream` and an `X-Filename` header. */
export type EntryRequest = { kind: 'prompt'; text: string } | { kind: 'house'; house_id: string };

// ---------------------------------------------------------------------------------------------
// Requests
// ---------------------------------------------------------------------------------------------

/** POST /api/admin/matches */
export interface CreateMatchRequest {
	name: string;
	game: GameId;
	/** Any setting left out takes its default. */
	settings: Settings;
	/** Free labels; the harness sends `["harness"]`. */
	tags?: string[];
}

/** PATCH /api/admin/matches/:id (draft and registration only) */
export interface UpdateMatchRequest {
	name?: string;
	settings?: Settings;
}

/** POST /api/admin/matches/:id/seats */
export interface AddSeatRequest {
	name: string;
	kind: 'player' | 'house';
	/** Required when `kind` is `house`. */
	house_id?: string;
}

/** POST /api/admin/matches/:id/actions */
export interface ActionRequest {
	action: AdminAction;
}

/** POST /api/join */
export interface JoinRequest {
	code: string;
	team_name: string;
}

export interface JoinResponse {
	match_id: MatchId;
	seat_id: SeatId;
	/** Shown once. The player's browser keeps it; it is the seat's only credential. */
	token: string;
}

/** GET /api/me, signed in with a seat token. */
export interface Me {
	seat_id: SeatId;
	match: MatchView;
}

// ---------------------------------------------------------------------------------------------
// The crowd (docs/platform.md, section 4)
// ---------------------------------------------------------------------------------------------

/** POST /api/matches/:id/crowd */
export interface CrowdJoinRequest {
	name: string;
}

export interface CrowdJoinResponse {
	match_id: MatchId;
	spectator_id: string;
	/** Used exactly like a seat token: `X-Botshot-Token`, and `token` in the feed hello. */
	token: string;
	name: string;
}

/** GET /api/crowd/me, with a spectator token. */
export interface CrowdMe {
	spectator_id: string;
	name: string;
	match: MatchView;
}

// ---------------------------------------------------------------------------------------------
// Actions while a stage runs (docs/platform.md, section 5)
// ---------------------------------------------------------------------------------------------

/** One thing a seat, a spectator or an organizer does. Each game lists its own types. */
export interface GameAction {
	type: string;
	[key: string]: Json;
}

/** POST /api/matches/:id/act */
export interface ActRequest {
	action: GameAction;
}

export interface ActResponse {
	result: Json;
}

// ---------------------------------------------------------------------------------------------
// Replay and media (docs/platform.md, section 8)
// ---------------------------------------------------------------------------------------------

/** Line 1 of GET /api/matches/:id/replay. */
export interface ReplayHeader {
	match_id: MatchId;
	game: GameId;
	tier: FeedTier;
	duration_ms: number;
	/** How many message lines follow. */
	messages: number;
}

/** Every later line: `t` is milliseconds since the first message. */
export interface ReplayLine {
	t: number;
	msg: FeedMessage;
}

// ---------------------------------------------------------------------------------------------
// Results
// ---------------------------------------------------------------------------------------------

export type ArenaStatus =
	| 'starting'
	| 'running'
	| 'knocked_out' // liquidated (Stop Hunt)
	| 'stopped_out' // closed by the scenario's drawdown limit
	| 'done'
	| 'failed'; // the simulator failed; the arena has no result

export interface StageResult {
	stage: number;
	/** "Heat 1", "Quarter-finals". */
	label: string;
	scenario: string;
	/** The market seed, published once the stage is over. */
	seed: string;
	/** Fine Print: one row per seat, best first, baselines after the ranked seats. */
	rows: StageRow[];
	/** Stop Hunt: this round's pairings. Empty for Fine Print. */
	pairings: Pairing[];
	record_head: RecordHead;
	ended_at: Iso;
}

export interface StageRow {
	seat_id: SeatId;
	/** Null for seats that are not ranked. */
	rank: number | null;
	ranked: boolean;
	points: number;
	/** Mean return over the seat's runs. */
	mean_return: number;
	/** Highest run return minus lowest. */
	spread: number;
	runs: RunResult[];
	/** Why this row is unusual: "identical to an earlier prompt: no points", "sat out". */
	note: string | null;
}

export interface RunResult {
	arena_id: ArenaId;
	run: number;
	status: ArenaStatus;
	start_equity: number;
	final_equity: number;
	return: number;
	max_drawdown: number;
	fills: number;
	decisions: { accepted: number; rejected: number; late: number };
	/** Rules the simulator's own audit says the run broke. Empty when it passed. */
	audit_failures: string[];
}

export interface Standing {
	seat_id: SeatId;
	rank: number | null;
	ranked: boolean;
	points: number;
	/** Fine Print: the sum of the seat's stage returns, used to break ties. */
	total_return: number;
	eliminated: boolean;
}

/** One finished stage of a module game (docs/platform.md, section 7). */
export interface ModuleStageResult {
	stage: number;
	label: string;
	ended_at: Iso;
	voided: boolean;
	rows: ModuleResultRow[];
	summary: Json;
	record_head: RecordHead;
}

export interface ModuleResultRow {
	seat_id: SeatId;
	rank: number | null;
	score: number;
	headline: string;
	eliminated: boolean;
	detail: Json;
}

// --- Stop Hunt ---

export interface Bracket {
	rounds: BracketRound[];
	champion: SeatId | null;
}

export interface BracketRound {
	/** The stage index this round is played as. */
	stage: number;
	label: string;
	pairings: Pairing[];
}

export interface Pairing {
	index: number;
	/** Null where the seat is not known yet (it comes from an earlier pairing). */
	seats: [SeatId | null, SeatId | null];
	winner: SeatId | null;
	/** How it was decided, once it has been. A `bye` has one seat. */
	decided_by: 'knockouts' | 'value' | 'sudden_death' | 'earliest_entry' | 'bye' | null;
	legs: Leg[];
}

export interface Leg {
	/** 1 and 2, then 3 for a sudden-death leg. */
	leg: number;
	results: LegResult[];
}

export interface LegResult {
	seat_id: SeatId;
	arena_id: ArenaId;
	knocked_out: boolean;
	knocked_out_step: number | null;
	final_equity: number;
	/** The minimum-exposure charge, taken from the score and not from the account. */
	charge: number;
	/** `final_equity - charge`: what the leg counts for. */
	score: number;
}

// ---------------------------------------------------------------------------------------------
// Live state and the feed
// ---------------------------------------------------------------------------------------------

/** The stage in progress. Null in every phase but `running` and `paused`. */
export interface Live {
	stage: number;
	/** Fine Print: "heat". Stop Hunt: "leg1", "break", "leg2", "sudden_death". */
	segment: string;
	segment_label: string;
	/** The latest step in this segment, counted from 0, and the segment's length. */
	step: number;
	steps: number;
	/** Fine Print: the turn in progress and the number of turns. Null for Stop Hunt. */
	turn: number | null;
	turns: number | null;
	/** How long each step is held, in milliseconds. */
	step_ms: number;
	/** During a Stop Hunt break: when the next leg starts. Otherwise null. */
	resumes_at: Iso | null;
	arenas: ArenaLive[];
	leaderboard: LeaderRow[];
	/** The most recent events, oldest first, capped by the server. */
	events: LiveEvent[];
}

export interface ArenaLive {
	id: ArenaId;
	seat_id: SeatId;
	/** Fine Print: the run number, from 1. Stop Hunt: always 1. */
	run: number;
	/** Arenas with the same group share a market seed and are drawn on one price chart. Fine
	 *  Print: "run 1". Stop Hunt: "pairing 0, seed A". */
	group: string;
	/** Stop Hunt: which pairing this world belongs to. Null for Fine Print. */
	pairing: number | null;
	status: ArenaStatus;
	start_equity: number;
	max_position: number;
	/** Everything so far, one element per completed step, so a client that connects late can
	 *  draw the whole chart. Parallel arrays. `margin_ratio` holds nulls without margin. */
	series: {
		step: number[];
		mark: number[];
		equity: number[];
		position: number[];
		margin_ratio: (number | null)[];
	};
}

/** One arena at one step. */
export interface ArenaTick {
	arena_id: ArenaId;
	step: number;
	status: ArenaStatus;
	mark: number;
	bid: number;
	ask: number;
	equity: number;
	/** Signed, in base units. */
	position: number;
	/** Maintenance requirement divided by equity: 1.0 is liquidation. Null without margin. */
	margin_ratio: number | null;
	/** Orders resting in the book. */
	resting: number;
}

export interface LeaderRow {
	seat_id: SeatId;
	rank: number | null;
	ranked: boolean;
	/** Fine Print: mean return so far across the seat's runs. Stop Hunt: score so far in dollars. */
	value: number;
	/** Fine Print: highest run minus lowest. Null for Stop Hunt. */
	spread: number | null;
	/** Stop Hunt: knockouts so far in this round. 0 for Fine Print. */
	knockouts: number;
}

export type LiveEventKind =
	| 'segment_started'
	| 'segment_ended'
	| 'decision' // a valid answer; it takes effect at `data.effective_step`
	| 'rejected' // an answer that failed validation; the previous decision stands
	| 'late' // no answer by the deadline; the previous decision stands
	| 'knockout' // Stop Hunt: a Trader was liquidated
	| 'stop_out'
	| 'arena_failed'
	| 'ruling'; // pause, resume, void turn, cancelled stage

export interface LiveEvent {
	/** Increases by one per event within a match. */
	id: number;
	at: Iso;
	stage: number;
	segment: string;
	step: number;
	kind: LiveEventKind;
	seat_id: SeatId | null;
	arena_id: ArenaId | null;
	/** One line a person can read: "Kestrel run 2: long 0.6, quoting 8/12 bps". */
	text: string;
	/** Present for `decision`, `rejected` and `late`. */
	decision: DecisionData | null;
}

export interface DecisionData {
	turn: number;
	run: number;
	/** The validated actions. Empty for `rejected` and `late`. */
	actions: Action[];
	/** Fine Print: the line the model wrote for spectators. */
	say: string | null;
	/** The step the decision takes effect at. Null when there is no new decision. */
	effective_step: number | null;
	latency_ms: number | null;
	/** Why the answer was refused. Null for a valid decision. */
	reason: string | null;
	/** Only the seat itself and organizers receive these two. */
	memo?: string | null;
	raw?: string | null;
}

export type Action =
	| { type: 'target'; position: number; urgency: 'passive' | 'normal' | 'aggressive' }
	| { type: 'quote'; bid_bps: number; ask_bps: number; size: number }
	| { type: 'cancel_all' };

/** The first message a client sends on WS /api/matches/:id/feed. */
export interface FeedHello {
	type: 'hello';
	/** A seat token, a spectator token (the crowd) or an organizer key. Null or absent watches
	 *  at the public tier. When the server
	 *  recognises organizers by identity or is open, an organizer sends `as: 'admin'` instead. */
	token?: string | null;
	as?: 'admin' | null;
}

export type FeedTier = 'public' | 'seat' | 'spectator' | 'admin';

// ---------------------------------------------------------------------------------------------
// The live document of a module game (docs/platform.md, section 6)
// ---------------------------------------------------------------------------------------------

export interface Doc {
	stage: number;
	/** Show clock: milliseconds of stage time, pauses excluded. */
	clock_ms: number;
	/** What everyone sees. Small: replaced whole on every change. */
	public: Json;
	/** This seat's or spectator's private part. */
	mine: Json | null;
	/** Organizers only: everything, including what is hidden. */
	admin: Json | null;
	/** Append-only streams, for charts: points are short arrays. */
	series: Record<string, Json[]>;
	/** The timeline, oldest first; a snapshot carries the last 500. */
	events: DocEvent[];
}

export interface DocEvent {
	id: number;
	/** Show clock. */
	at_ms: number;
	/** The game's own vocabulary: "fill", "chat", "bust", … Shared treatment for
	 *  `stage_started`, `stage_ended`, `eliminated`, `chat` (`data: { from, text }`), `ruling`. */
	kind: string;
	/** A plain sentence, ready to show. */
	text: string;
	seat_id: SeatId | null;
	data: Json | null;
	/** True: only this viewer's tier received it. */
	private: boolean;
}

/** `public.clock`, by convention. */
export interface DocClock {
	phase: string;
	label: string;
	ends_in_ms: number | null;
	stage_ends_in_ms: number | null;
}

/** One row of `public.board`, by convention, best first. */
export interface DocBoardRow {
	seat_id: SeatId;
	rank: number | null;
	/** The number ranked on. */
	value: number;
	/** `value` as text. */
	label: string;
	delta?: number | null;
	status: 'in' | 'out' | 'winner';
}

/** A `doc` feed message: each present field replaces (`public`, `mine`, `admin`) or appends
 *  (`append`, `events`). */
export interface DocMessage {
	type: 'doc';
	seq: number;
	stage: number;
	clock_ms: number;
	public?: Json;
	mine?: Json;
	admin?: Json;
	append?: Record<string, Json[]>;
	events?: DocEvent[];
}

/** Everything the server sends on the feed. `seq` increases by one per message on a connection's
 *  match, so a client can tell it missed something and reconnect for a fresh snapshot. */
export type FeedMessage =
	| {
			type: 'snapshot';
			seq: number;
			tier: FeedTier;
			seat_id: SeatId | null;
			/** Set at the `spectator` tier. */
			spectator_id: string | null;
			match: MatchView | MatchAdminView;
			/** Arena games; null for module games. */
			live: Live | null;
			/** Module games; null for arena games. */
			doc: Doc | null;
	  }
	| { type: 'match'; seq: number; match: MatchView | MatchAdminView }
	| { type: 'tick'; seq: number; stage: number; segment: string; step: number; turn: number | null; ticks: ArenaTick[]; leaderboard: LeaderRow[] }
	| { type: 'event'; seq: number; event: LiveEvent }
	| DocMessage
	| { type: 'error'; code: ErrorCode; message: string };
