// The mock's matches: seats, entries, the phase machine and the record, in memory. Phases and
// actions follow docs/api.md; what a stage does while it runs is in runner.ts.

import type {
	AddSeatRequest,
	AdminAction,
	Bracket,
	BracketRound,
	CreateMatchRequest,
	DocEvent,
	Entry,
	EntryRequest,
	FeedMessage,
	FeedTier,
	GameAction,
	GameId,
	Json,
	MediaInfo,
	ModuleEntry,
	ModuleEntryRequest,
	ModuleStageResult,
	Live,
	LiveEvent,
	MatchAdminView,
	MatchSummary,
	MatchView,
	Pairing,
	Phase,
	PromptEntry,
	RecordHead,
	Seat,
	SeatId,
	Settings,
	StageResult,
	Standing,
	UpdateMatchRequest
} from '../src/lib/api/types.ts';
import { catalog, defaults, game } from './catalog.ts';
import { fail, id, joinCode, now, secret, sha256, utf8Length } from './util.ts';

export interface Frame {
	seq: number;
	prev: string;
	hash: string;
	at: string;
	kind: string;
	data: unknown;
}

export interface MockMatch {
	id: string;
	name: string;
	game: GameId;
	phase: Phase;
	settings: Settings;
	stage: number;
	seats: Seat[];
	tokens: Record<SeatId, string>;
	entries: Entry[];
	results: StageResult[];
	standings: Standing[];
	bracket: Bracket | null;
	join_code: string;
	frames: Frame[];
	created_at: string;
	updated_at: string;
	/** Set at the first lock: seats are fixed from then on. */
	firstLocked: boolean;
	live: Live | null;
	nextEventId: number;
	/** Stops the stage running now, if any. */
	stopRunner: (() => void) | null;
	/** Holds or releases the running stage's clock. */
	holdRunner: ((held: boolean) => void) | null;
	tags: string[];
	media: Map<string, { bytes: Uint8Array; content_type: string; uploaded_at: string }>;
	/** Every feed message at the public and admin tiers since the first start. */
	replay: { startedAt: number; tracks: Record<'public' | 'admin', ReplayTrack> } | null;
	/** The crowd. */
	spectators: { id: string; name: string; token: string; joined_at: string }[];
	module_results: ModuleStageResult[];
	/** A module game's live document while a stage runs. */
	doc: ModuleDocState | null;
	/** Hands an action to the running module stage. */
	module: { act(actor: Actor, action: GameAction): Json } | null;
	/** What a module game carries from stage to stage. */
	carry: Record<string, unknown>;
	/** Clocks this many times faster than the mock's speed; for seeded demo runs. */
	speed: number | null;
}

/** Who is looking: a feed socket, or one tier's replay recording. Each keeps its own `seq`. */
export interface Viewer {
	tier: FeedTier;
	seatId: SeatId | null;
	spectatorId: string | null;
	seq: number;
}

export interface ReplayTrack {
	viewer: Viewer;
	lines: { t: number; msg: FeedMessage }[];
}

/** Who sent an action. */
export type Actor = { kind: 'seat'; seatId: SeatId } | { kind: 'spectator'; spectatorId: string } | { kind: 'organizer' };

/** A doc event as the mock holds it: `to` names the one viewer a private event is for. */
export interface HeldDocEvent extends DocEvent {
	to: string | null;
}

export interface ModuleDocState {
	stage: number;
	clock_ms: number;
	public: Json;
	admin: Json;
	/** By viewer key: `seat:<id>` or `spectator:<id>`. */
	mine: Map<string, Json>;
	series: Record<string, Json[]>;
	events: HeldDocEvent[];
	nextEventId: number;
}

/** What one publish changed. */
export interface DocChange {
	public: boolean;
	admin: boolean;
	mine: Set<string>;
	append: Record<string, Json[]>;
	events: HeldDocEvent[];
}

export const viewerKey = (v: Pick<Viewer, 'seatId' | 'spectatorId'>): string | null =>
	v.seatId ? `seat:${v.seatId}` : v.spectatorId ? `spectator:${v.spectatorId}` : null;

/** How the feed hears about changes. Set by feed.ts. */
export const listeners = {
	match: (_m: MockMatch) => {},
	snapshot: (_m: MockMatch) => {},
	event: (_m: MockMatch, _e: LiveEvent) => {},
	doc: (_m: MockMatch, _change: DocChange) => {}
};

const matches = new Map<string, MockMatch>();

// --- Record ---------------------------------------------------------------------------------

export function record(m: MockMatch, kind: string, data: unknown): void {
	const prev = m.frames.at(-1)?.hash ?? '0'.repeat(64);
	const seq = m.frames.length;
	const at = now();
	const hash = sha256(`${prev}\n${seq}\n${kind}\n${at}\n${JSON.stringify(data)}`);
	m.frames.push({ seq, prev, hash, at, kind, data });
}

export function recordHead(m: MockMatch): RecordHead | null {
	const last = m.frames.at(-1);
	return last ? { seq: last.seq, hash: last.hash } : null;
}

// --- Reading --------------------------------------------------------------------------------

export function getMatch(matchId: string): MockMatch {
	const m = matches.get(matchId);
	if (!m) throw fail.notFound('No match with that id.');
	return m;
}

export function allMatches(): MockMatch[] {
	return [...matches.values()].sort((a, b) => b.created_at.localeCompare(a.created_at));
}

export function num(m: MockMatch, key: string): number {
	const v = m.settings[key];
	return typeof v === 'number' ? v : Number(defaults(m.game)[key]);
}

export function str(m: MockMatch, key: string): string {
	const v = m.settings[key];
	return typeof v === 'string' ? v : String(defaults(m.game)[key]);
}

export function seat(m: MockMatch, seatId: string): Seat {
	const s = m.seats.find((x) => x.id === seatId);
	if (!s) throw fail.notFound('No such seat in this match.');
	return s;
}

const teamSeats = (m: MockMatch) => m.seats.filter((s) => s.kind !== 'baseline');

function roundsFor(players: number): number {
	return Math.max(1, Math.ceil(Math.log2(Math.max(2, players))));
}

export const isModule = (m: Pick<MockMatch, 'game'>) => game(m.game)?.engine === 'module';

export function stageCount(m: MockMatch): number {
	if (isModule(m)) return 2;
	if (m.game === 'fine_print') return num(m, 'heats');
	if (m.bracket) return m.bracket.rounds.length;
	return roundsFor(teamSeats(m).length);
}

export function stageLabel(m: MockMatch): string {
	return game(m.game)?.stage_label ?? 'Stage';
}

/** The entry a seat plays with in a stage: its own for that stage, or the latest before it. */
export function entryFor(m: MockMatch, seatId: SeatId, stage: number): Entry | null {
	const own = m.entries.filter((e) => e.seat_id === seatId && e.stage <= stage);
	return own.sort((a, b) => b.stage - a.stage)[0] ?? null;
}

function hasEntry(m: MockMatch, s: Seat): boolean {
	if (s.kind === 'baseline') return true;
	if (isModule(m)) return entryFor(m, s.id, m.stage) != null;
	return entryFor(m, s.id, m.game === 'stop_hunt' ? 0 : m.stage) != null;
}

function joinOpen(m: MockMatch): boolean {
	return m.phase === 'registration' && teamSeats(m).length < num(m, 'max_seats');
}

/** Hides what a module entry keeps private (docs/platform.md, section 3). */
function entryFor_(m: MockMatch, e: Entry, as: { seatId?: SeatId | null; admin?: boolean }): Entry {
	if (e.kind !== 'module') return structuredClone(e);
	const open = as.admin || as.seatId === e.seat_id || game(m.game)?.entry?.public || m.phase === 'finished';
	if (open) return structuredClone(e);
	return { ...structuredClone(e), text: null, options: {}, files: e.files.map((f) => ({ ...f, filename: '' })) };
}

function mediaList(m: MockMatch): MediaInfo[] {
	return [...m.media.entries()].map(([name, f]) => ({ name, bytes: f.bytes.length, content_type: f.content_type, uploaded_at: f.uploaded_at }));
}

export function view(m: MockMatch, as: { seatId?: SeatId | null; admin?: boolean } = {}): MatchView {
	return {
		id: m.id,
		name: m.name,
		game: m.game,
		phase: m.phase,
		settings: structuredClone(m.settings),
		stage: m.stage,
		stage_count: stageCount(m),
		stage_label: stageLabel(m),
		join_open: joinOpen(m),
		seats: m.seats.map((s) => ({ ...s, has_entry: hasEntry(m, s) })),
		entries: m.entries.map((e) => entryFor_(m, e, as)),
		results: structuredClone(m.results),
		standings: structuredClone(m.standings),
		bracket: structuredClone(m.bracket),
		module_results: structuredClone(m.module_results),
		record_head: recordHead(m),
		created_at: m.created_at,
		updated_at: m.updated_at,
		has_replay: (m.replay?.tracks.public.lines.length ?? 0) > 0,
		media: mediaList(m),
		tags: [...m.tags]
	};
}

export function adminView(m: MockMatch): MatchAdminView {
	return {
		...view(m, { admin: true }),
		join_code: m.phase === 'draft' || m.phase === 'registration' ? m.join_code : null,
		seat_tokens: { ...m.tokens },
		allowed_actions: allowedActions(m),
		blockers: blockers(m)
	};
}

export function summary(m: MockMatch): MatchSummary {
	return {
		id: m.id,
		name: m.name,
		game: m.game,
		phase: m.phase,
		stage: m.stage,
		stage_count: stageCount(m),
		seats: teamSeats(m).length,
		created_at: m.created_at,
		updated_at: m.updated_at,
		has_replay: (m.replay?.tracks.public.lines.length ?? 0) > 0,
		media: mediaList(m),
		tags: [...m.tags]
	};
}

// --- Phase machine --------------------------------------------------------------------------

export function allowedActions(m: MockMatch): AdminAction[] {
	switch (m.phase) {
		case 'draft':
			return ['open_registration', 'cancel'];
		case 'registration':
		case 'intermission':
			return ['lock', 'cancel'];
		case 'locked':
			return ['start', 'unlock', 'cancel'];
		case 'running':
			// Only the practice market can hold its clock (docs/api.md).
			return str(m, 'market') === 'practice' ? ['pause', 'cancel_stage', 'cancel'] : ['cancel_stage', 'cancel'];
		case 'paused':
			return ['resume', 'cancel_stage', 'cancel'];
		default:
			return [];
	}
}

function playable(m: MockMatch): Seat[] {
	return teamSeats(m).filter((s) => {
		if (s.eliminated) return false;
		const entry = entryFor(m, s.id, m.game === 'stop_hunt' ? 0 : m.stage);
		if (!entry) return false;
		if (entry.kind === 'model') return entry.qualification.status === 'passed';
		if (entry.kind === 'module') return entry.check.status === 'passed';
		return true;
	});
}

export function blockers(m: MockMatch): string[] {
	if (!['registration', 'intermission', 'locked'].includes(m.phase)) return [];
	const out: string[] = [];
	const g = game(m.game)!;
	for (const field of g.settings) {
		if (field.kind !== 'choice' && field.kind !== 'choice_list') continue;
		const values = ([] as unknown[]).concat(m.settings[field.key] ?? field.default);
		for (const value of values) {
			const choice = field.choices?.find((c) => c.value === value);
			if (choice && !choice.available) out.push(`${field.label}: ${choice.label} is not available. ${choice.note ?? ''}`.trim());
		}
	}
	if (m.game === 'stop_hunt' && !m.firstLocked) {
		const pending = teamSeats(m).filter((s) => {
			const e = entryFor(m, s.id, 0);
			return e?.kind === 'model' && e.qualification.status === 'pending';
		});
		for (const s of pending) out.push(`${s.name}’s model is still being checked.`);
	}
	if (isModule(m)) {
		for (const s of teamSeats(m)) {
			const e = entryFor(m, s.id, m.stage);
			if (e?.kind !== 'module' || s.eliminated) continue;
			if (e.check.status === 'pending') out.push(`${s.name}’s entry is still being checked.`);
			if (e.check.status === 'failed') out.push(`${s.name}’s entry failed its check: ${e.check.detail ?? 'no detail'}.`);
		}
	}
	if (m.game === 'stop_hunt' && m.firstLocked) return out;
	const ready = playable(m).length;
	if (ready < 2) out.push(`Needs at least two seats with an entry; ${ready === 0 ? 'none has' : 'only one has'} one.`);
	return out;
}

function touch(m: MockMatch): void {
	m.updated_at = now();
	listeners.match(m);
}

export function pushEvent(m: MockMatch, partial: Omit<LiveEvent, 'id' | 'at' | 'stage'>): LiveEvent {
	const event: LiveEvent = { id: m.nextEventId++, at: now(), stage: m.stage, ...partial };
	if (m.live) {
		m.live.events.push(event);
		if (m.live.events.length > 100) m.live.events.shift();
	}
	listeners.event(m, event);
	return event;
}

// --- Creating and changing matches ----------------------------------------------------------

function validateSettings(gameId: GameId, incoming: Settings, base: Settings): Settings {
	const g = game(gameId)!;
	const out: Settings = { ...base };
	for (const [key, value] of Object.entries(incoming)) {
		const field = g.settings.find((s) => s.key === key);
		if (!field) throw fail.badRequest(`Unknown setting “${key}”.`);
		const ok =
			(field.kind === 'int' && Number.isInteger(value)) ||
			(field.kind === 'float' && typeof value === 'number' && Number.isFinite(value)) ||
			(field.kind === 'bool' && typeof value === 'boolean') ||
			(field.kind === 'text' && typeof value === 'string') ||
			(field.kind === 'choice' && typeof value === 'string' && field.choices!.some((c) => c.value === value)) ||
			(field.kind === 'choice_list' && Array.isArray(value) && value.every((v) => field.choices!.some((c) => c.value === v)));
		if (!ok) throw fail.badRequest(`${field.label}: not a valid value.`);
		if (typeof value === 'number' && ((field.min != null && value < field.min) || (field.max != null && value > field.max))) {
			throw fail.badRequest(`${field.label}: must be between ${field.min} and ${field.max}.`);
		}
		out[key] = value;
	}
	for (const field of g.settings) {
		if (field.kind === 'choice_list' && field.length_from) {
			const list = out[field.key] as string[];
			if (list.length !== out[field.length_from]) {
				throw fail.badRequest(`${field.label}: needs one choice for each of the ${out[field.length_from]}.`);
			}
		}
	}
	return out;
}

const BASELINES = ['Baseline: do nothing', 'Baseline: always long', 'Baseline: fade moves'];

function syncBaselines(m: MockMatch): void {
	if (m.game !== 'fine_print') return;
	const want = m.settings.baselines === true;
	const has = m.seats.some((s) => s.kind === 'baseline');
	if (want && !has) {
		for (const name of BASELINES) {
			m.seats.push({ id: id('seat'), name, kind: 'baseline', has_entry: true, eliminated: false, joined_at: now() });
		}
	} else if (!want && has) {
		m.seats = m.seats.filter((s) => s.kind !== 'baseline');
	}
}

export function createMatch(body: CreateMatchRequest): MockMatch {
	if (!body || typeof body.name !== 'string' || !body.name.trim()) throw fail.badRequest('Give the match a name.');
	if (!game(body.game)) throw fail.badRequest('Unknown game.');
	if (body.tags !== undefined && (!Array.isArray(body.tags) || body.tags.some((t) => typeof t !== 'string'))) {
		throw fail.badRequest('Tags are a list of strings.');
	}
	const settings = validateSettings(body.game, body.settings ?? {}, defaults(body.game) as Settings);
	const at = now();
	const m: MockMatch = {
		id: id('m'),
		name: body.name.trim().slice(0, 80),
		game: body.game,
		phase: 'draft',
		settings,
		stage: 0,
		seats: [],
		tokens: {},
		entries: [],
		results: [],
		standings: [],
		bracket: null,
		join_code: joinCode(),
		frames: [],
		created_at: at,
		updated_at: at,
		firstLocked: false,
		live: null,
		nextEventId: 1,
		stopRunner: null,
		holdRunner: null,
		tags: [...new Set((body.tags ?? []).map((t) => t.trim()).filter(Boolean))].slice(0, 16),
		media: new Map(),
		replay: null,
		spectators: [],
		module_results: [],
		doc: null,
		module: null,
		carry: {},
		speed: null
	};
	syncBaselines(m);
	record(m, 'match_created', { name: m.name, game: m.game, settings });
	matches.set(m.id, m);
	return m;
}

export function updateMatch(m: MockMatch, body: UpdateMatchRequest): void {
	if (m.phase !== 'draft' && m.phase !== 'registration') throw fail.conflict('Settings can change only in draft or registration.');
	if (body.name !== undefined) {
		if (typeof body.name !== 'string' || !body.name.trim()) throw fail.badRequest('Give the match a name.');
		m.name = body.name.trim().slice(0, 80);
	}
	if (body.settings) m.settings = validateSettings(m.game, body.settings, m.settings);
	syncBaselines(m);
	record(m, 'settings_changed', { name: m.name, settings: m.settings });
	touch(m);
}

export function deleteMatch(m: MockMatch): void {
	if (m.phase === 'running' || m.phase === 'paused') throw fail.conflict('Cancel the stage before deleting the match.');
	m.stopRunner?.();
	matches.delete(m.id);
}

function addSeatRaw(m: MockMatch, name: string, kind: 'player' | 'house'): Seat {
	const trimmed = name.trim().slice(0, 40);
	if (!trimmed) throw fail.badRequest('Give the seat a name.');
	if (m.seats.some((s) => s.name.toLowerCase() === trimmed.toLowerCase())) throw fail.conflict(`A seat called “${trimmed}” already exists.`);
	const s: Seat = { id: id('seat'), name: trimmed, kind, has_entry: false, eliminated: false, joined_at: now() };
	m.seats.push(s);
	if (kind === 'player') m.tokens[s.id] = secret();
	return s;
}

export function addSeat(m: MockMatch, body: AddSeatRequest): void {
	if (m.firstLocked || !['draft', 'registration', 'locked'].includes(m.phase)) throw fail.conflict('Seats are fixed after the first lock.');
	if (teamSeats(m).length >= num(m, 'max_seats')) throw fail.conflict('The match is full.');
	if (body.kind === 'house' && isModule(m)) {
		const option = game(m.game)!.house.find((h) => h.id === body.house_id);
		if (!option) throw fail.badRequest('Unknown built-in entry.');
		const s = addSeatRaw(m, body.name || option.label, 'house');
		m.entries.push(moduleEntry(m, s.id, { text: null, options: {}, files: [], house_id: option.id }, 'passed'));
	} else if (body.kind === 'house') {
		if (m.game !== 'stop_hunt') throw fail.badRequest('Built-in traders play only in Stop Hunt.');
		const trader = catalog.house_traders.find((h) => h.id === body.house_id);
		if (!trader) throw fail.badRequest('Unknown built-in trader.');
		const s = addSeatRaw(m, body.name || trader.label, 'house');
		m.entries.push({ kind: 'house', seat_id: s.id, stage: 0, submitted_at: now(), locked: false, house_id: trader.id, label: trader.label });
	} else if (body.kind === 'player') {
		addSeatRaw(m, body.name, 'player');
	} else {
		throw fail.badRequest('A seat is a player or a built-in trader.');
	}
	record(m, 'seat_added', { name: body.name, kind: body.kind });
	touch(m);
}

export function removeSeat(m: MockMatch, seatId: string): void {
	if (m.firstLocked || !['draft', 'registration', 'locked'].includes(m.phase)) throw fail.conflict('Seats are fixed after the first lock.');
	const s = seat(m, seatId);
	if (s.kind === 'baseline') throw fail.badRequest('Baselines follow the Baselines setting.');
	m.seats = m.seats.filter((x) => x.id !== seatId);
	m.entries = m.entries.filter((e) => e.seat_id !== seatId);
	delete m.tokens[seatId];
	record(m, 'seat_removed', { seat_id: seatId });
	touch(m);
}

export function join(code: string, teamName: string): { m: MockMatch; seat: Seat; token: string } {
	const m = [...matches.values()].find((x) => x.join_code === String(code ?? '').trim().toUpperCase());
	if (!m || m.phase === 'draft') throw fail.notFound('No match has that join code.');
	if (m.phase !== 'registration') throw fail.conflict('This match is not taking new teams.');
	if (!joinOpen(m)) throw fail.conflict('This match is full.');
	if (typeof teamName !== 'string' || !teamName.trim()) throw fail.badRequest('Give your team a name.');
	const s = addSeatRaw(m, teamName, 'player');
	record(m, 'seat_joined', { seat_id: s.id, name: s.name });
	touch(m);
	return { m, seat: s, token: m.tokens[s.id] };
}

export function findByToken(token: string): { m: MockMatch; seatId: SeatId } | null {
	for (const m of matches.values()) {
		for (const [seatId, t] of Object.entries(m.tokens)) if (t === token) return { m, seatId };
	}
	return null;
}

export function findSpectator(token: string): { m: MockMatch; spectator: MockMatch['spectators'][number] } | null {
	for (const m of matches.values()) {
		const spectator = m.spectators.find((s) => s.token === token);
		if (spectator) return { m, spectator };
	}
	return null;
}

// --- The crowd --------------------------------------------------------------------------------

export function joinCrowd(m: MockMatch, name: unknown) {
	if (!game(m.game)?.crowd) throw fail.conflict('This game has no crowd: spectators only watch.');
	if (m.phase === 'draft' || m.phase === 'finished' || m.phase === 'cancelled') throw fail.conflict(`The crowd is closed while the match is ${m.phase}.`);
	const trimmed = typeof name === 'string' ? name.trim().slice(0, 32) : '';
	if (!trimmed) throw fail.badRequest('Give yourself a name.');
	const spectator = { id: id('spec'), name: trimmed, token: secret(), joined_at: now() };
	m.spectators.push(spectator);
	record(m, 'crowd_joined', { spectator_id: spectator.id, name: spectator.name });
	return spectator;
}

// --- Media -------------------------------------------------------------------------------------

export function putMedia(m: MockMatch, name: string, bytes: Uint8Array, contentType: string): MediaInfo {
	if (!/^[\w][\w.-]{0,99}$/.test(name)) throw fail.badRequest('A media name is letters, digits, dots, dashes and underscores.');
	if (bytes.length > 64 * 1024 * 1024) throw fail.tooLarge('The mock keeps files up to 64 MiB.');
	const uploaded_at = now();
	m.media.set(name, { bytes, content_type: contentType || 'application/octet-stream', uploaded_at });
	m.updated_at = uploaded_at;
	return { name, bytes: bytes.length, content_type: contentType, uploaded_at };
}

// --- Module entries ----------------------------------------------------------------------------

type ModuleParts = Pick<ModuleEntry, 'text' | 'options' | 'files' | 'house_id'>;

function moduleSummary(m: MockMatch, parts: ModuleParts): string {
	if (parts.house_id) return `Built-in: ${game(m.game)?.house.find((h) => h.id === parts.house_id)?.label ?? parts.house_id}`;
	const bits: string[] = [];
	if (parts.text) bits.push(`Persona, ${utf8Length(parts.text)} bytes`);
	const values = Object.values(parts.options).map(String);
	if (values.length) bits.push(values.join(' · '));
	if (parts.files.length) bits.push(`${parts.files.length} file${parts.files.length === 1 ? '' : 's'}`);
	return bits.join(' · ') || 'Empty entry';
}

function moduleEntry(m: MockMatch, seatId: SeatId, parts: ModuleParts, status: ModuleEntry['check']['status']): ModuleEntry {
	const digest = sha256(JSON.stringify([parts.text, parts.options, parts.files.map((f) => f.digest), parts.house_id]));
	return {
		kind: 'module',
		seat_id: seatId,
		stage: m.stage,
		submitted_at: now(),
		locked: false,
		digest,
		summary: moduleSummary(m, parts),
		...parts,
		check: { status, detail: status === 'passed' ? 'Built-in entry.' : status === 'pending' ? 'Checking the entry.' : null }
	};
}

function moduleEntriesOpen(m: MockMatch): void {
	const spec = game(m.game)?.entry;
	if (!spec) throw fail.badRequest('Seats bring nothing to this game.');
	const ok = m.phase === 'draft' || m.phase === 'registration' || (m.phase === 'intermission' && spec.rewrite_between_stages);
	if (!ok) throw fail.conflict('Entries are closed in this phase.');
}

/** The seat's entry for the stage open now, starting from its latest one. */
function draftFor(m: MockMatch, seatId: SeatId): ModuleParts {
	const latest = entryFor(m, seatId, m.stage);
	if (latest?.kind === 'module' && !latest.house_id) return { text: latest.text, options: { ...latest.options }, files: [...latest.files], house_id: null };
	return { text: null, options: {}, files: [], house_id: null };
}

/** Stores an entry change and runs the mock's check: pending at once, then passed or failed.
 *  The mock fails any text containing the word FAIL, so the failed state can be seen. */
function storeModule(m: MockMatch, seatId: SeatId, parts: ModuleParts): ModuleEntry {
	const entry = moduleEntry(m, seatId, parts, parts.house_id ? 'passed' : 'pending');
	m.entries = m.entries.filter((e) => !(e.seat_id === seatId && e.stage === m.stage));
	m.entries.push(entry);
	record(m, 'entry', { seat_id: seatId, stage: m.stage, digest: entry.digest });
	touch(m);
	if (entry.check.status === 'pending') {
		setTimeout(() => {
			if (!m.entries.includes(entry)) return;
			const failed = /\bfail\b/i.test(entry.text ?? '');
			entry.check = failed
				? { status: 'failed', detail: 'Mock check: the persona contains the word FAIL.' }
				: { status: 'passed', detail: 'Mock check: accepted.' };
			record(m, 'entry_check', { seat_id: seatId, ...entry.check });
			touch(m);
		}, 700);
	}
	return entry;
}

export function writeModuleEntry(m: MockMatch, seatId: SeatId, body: ModuleEntryRequest): ModuleEntry {
	moduleEntriesOpen(m);
	const s = seat(m, seatId);
	const g = game(m.game)!;
	const spec = g.entry!;
	if (body?.kind === 'house') {
		const option = g.house.find((h) => h.id === body.house_id);
		if (!option) throw fail.badRequest('Unknown built-in entry.');
		return storeModule(m, seatId, { text: null, options: {}, files: [], house_id: option.id });
	}
	if (body?.kind !== 'module') throw fail.badRequest('A module entry is { kind: "module", text?, options? } or { kind: "house", house_id }.');
	if (s.kind !== 'player') throw fail.badRequest('Only player seats write entries.');
	const parts = draftFor(m, seatId);
	if (body.text !== undefined) {
		if (!spec.text) throw fail.badRequest('This game’s entry has no text.');
		if (typeof body.text !== 'string') throw fail.badRequest('The text must be a string.');
		const size = utf8Length(body.text);
		if (size > spec.text.max_bytes) throw fail.tooLarge(`The text is ${size} bytes; the limit is ${spec.text.max_bytes}.`);
		parts.text = body.text.trim() ? body.text : null;
	}
	if (body.options !== undefined) {
		for (const [key, value] of Object.entries(body.options ?? {})) {
			const field = spec.options.find((f) => f.key === key);
			if (!field) throw fail.badRequest(`Unknown option “${key}”.`);
			if (field.kind === 'choice' && !field.choices?.some((c) => c.value === value)) throw fail.badRequest(`${field.label}: not a valid choice.`);
		}
		parts.options = { ...parts.options, ...body.options };
	}
	return storeModule(m, seatId, parts);
}

export function writeModuleFile(m: MockMatch, seatId: SeatId, slot: string, filename: string, bytes: Uint8Array): ModuleEntry {
	moduleEntriesOpen(m);
	const s = seat(m, seatId);
	if (s.kind !== 'player') throw fail.badRequest('Only player seats upload files.');
	const def = game(m.game)!.entry!.files.find((f) => f.slot === slot);
	if (!def) throw fail.notFound(`This game has no file slot “${slot}”.`);
	if (bytes.length === 0) throw fail.badRequest('The file is empty.');
	if (bytes.length > def.max_bytes) throw fail.tooLarge(`The file is ${bytes.length} bytes; the limit is ${def.max_bytes}.`);
	const parts = draftFor(m, seatId);
	parts.files = [...parts.files.filter((f) => f.slot !== slot), { slot, filename: filename || slot, bytes: bytes.length, digest: sha256(bytes) }];
	return storeModule(m, seatId, parts);
}

export function removeModuleFile(m: MockMatch, seatId: SeatId, slot: string): ModuleEntry {
	moduleEntriesOpen(m);
	const parts = draftFor(m, seatId);
	if (!parts.files.some((f) => f.slot === slot)) throw fail.notFound('No file in that slot.');
	parts.files = parts.files.filter((f) => f.slot !== slot);
	return storeModule(m, seatId, parts);
}

export function latestModuleEntry(m: MockMatch, seatId: SeatId): ModuleEntry {
	const e = entryFor(m, seatId, m.stage);
	if (e?.kind !== 'module') throw fail.notFound('No entry.');
	return e;
}

// --- Entries --------------------------------------------------------------------------------

function entriesOpen(m: MockMatch): void {
	if (m.game === 'stop_hunt' && m.firstLocked) throw fail.conflict('Stop Hunt entries are fixed once the bracket is drawn.');
	if (m.phase !== 'registration' && m.phase !== 'intermission' && m.phase !== 'draft') {
		throw fail.conflict('Entries are closed in this phase.');
	}
}

export function writeEntry(m: MockMatch, seatId: SeatId, body: EntryRequest): void {
	entriesOpen(m);
	const s = seat(m, seatId);
	if (s.kind !== 'player') throw fail.badRequest('Only player seats write entries.');
	if (body?.kind === 'prompt') {
		if (m.game !== 'fine_print') throw fail.badRequest('This game takes a model, not a prompt.');
		const text = String(body.text ?? '');
		if (!text.trim()) throw fail.badRequest('The prompt is empty.');
		const size = utf8Length(text);
		const cap = num(m, 'prompt_cap_bytes');
		if (size > cap) throw fail.tooLarge(`The prompt is ${size} bytes; the cap is ${cap}.`);
		const earlier = m.entries.find((e) => e.kind === 'prompt' && e.seat_id !== seatId && e.text === text && !e.carried);
		m.entries = m.entries.filter((e) => !(e.seat_id === seatId && e.stage === m.stage));
		const entry: PromptEntry = {
			kind: 'prompt',
			seat_id: seatId,
			stage: m.stage,
			submitted_at: now(),
			locked: false,
			text,
			bytes: size,
			digest: sha256(text),
			carried: false,
			duplicate_of: earlier?.seat_id ?? null
		};
		m.entries.push(entry);
		record(m, 'prompt', { seat_id: seatId, stage: m.stage, digest: entry.digest, bytes: size });
	} else if (body?.kind === 'house') {
		if (m.game !== 'stop_hunt') throw fail.badRequest('Built-in traders play only in Stop Hunt.');
		if (m.settings.house_choice !== true) throw fail.forbidden('This match does not allow built-in traders.');
		const trader = catalog.house_traders.find((h) => h.id === body.house_id);
		if (!trader) throw fail.badRequest('Unknown built-in trader.');
		m.entries = m.entries.filter((e) => e.seat_id !== seatId);
		m.entries.push({ kind: 'house', seat_id: seatId, stage: 0, submitted_at: now(), locked: false, house_id: trader.id, label: trader.label });
		record(m, 'house_entry', { seat_id: seatId, house_id: trader.id });
	} else {
		throw fail.badRequest('An entry is a prompt or a built-in trader, or a model file as the raw body.');
	}
	touch(m);
}

export function writeModel(m: MockMatch, seatId: SeatId, filename: string, bytes: Uint8Array): void {
	entriesOpen(m);
	if (m.game !== 'stop_hunt') throw fail.badRequest('This game takes a prompt, not a model.');
	const s = seat(m, seatId);
	if (s.kind !== 'player') throw fail.badRequest('Only player seats upload models.');
	const max = catalog.stop_hunt.max_model_bytes;
	if (bytes.length > max) throw fail.tooLarge(`The file is ${bytes.length} bytes; the limit is ${max}.`);
	if (bytes.length === 0) throw fail.badRequest('The file is empty.');
	const digest = sha256(bytes);
	m.entries = m.entries.filter((e) => e.seat_id !== seatId);
	const entry: Entry = {
		kind: 'model',
		seat_id: seatId,
		stage: 0,
		submitted_at: now(),
		locked: false,
		filename: filename || 'model.onnx',
		bytes: bytes.length,
		digest,
		qualification: { status: 'pending', detail: 'Loading the model and running it on the practice market.' }
	};
	m.entries.push(entry);
	record(m, 'model_uploaded', { seat_id: seatId, digest, bytes: bytes.length });
	touch(m);
	// The mock does not run models. It stands in for the check with a delay and a simple rule,
	// so the screen's pending, passed and failed states can all be seen.
	setTimeout(() => {
		if (!m.entries.includes(entry)) return;
		const passed = entry.filename.toLowerCase().endsWith('.onnx') && bytes.length >= 16;
		entry.qualification = passed
			? { status: 'passed', detail: 'Mock check: accepted without running the model.' }
			: { status: 'failed', detail: 'Mock check: the file must end in .onnx and be at least 16 bytes.' };
		record(m, 'qualification', { seat_id: seatId, ...entry.qualification });
		touch(m);
	}, 1200);
}

// --- Actions --------------------------------------------------------------------------------

export interface StageHooks {
	start(m: MockMatch): void;
}

let stageHooks: StageHooks | null = null;
export function setStageHooks(hooks: StageHooks): void {
	stageHooks = hooks;
}

function drawBracket(m: MockMatch): void {
	const players = playable(m);
	// Shuffle by digest so the draw is fixed by the entries and not by join order.
	const order = [...players].sort((a, b) => sha256(m.id + a.id).localeCompare(sha256(m.id + b.id)));
	for (const s of teamSeats(m)) if (!players.includes(s)) s.eliminated = true;
	const rounds = roundsFor(order.length);
	const size = 2 ** rounds;
	const slots: (SeatId | null)[] = [...order.map((s) => s.id), ...Array(size - order.length).fill(null)];
	// Spread the byes: pair the top half against the reversed bottom half.
	const firstPairs: [SeatId | null, SeatId | null][] = [];
	for (let i = 0; i < size / 2; i++) firstPairs.push([slots[i], slots[size - 1 - i]]);
	const labels = (r: number) => {
		const left = rounds - r;
		if (left === 1) return 'Final';
		if (left === 2) return 'Semi-finals';
		if (left === 3) return 'Quarter-finals';
		return `Round of ${2 ** left}`;
	};
	const bracketRounds: BracketRound[] = [];
	for (let r = 0; r < rounds; r++) {
		const count = size / 2 ** (r + 1);
		const pairings: Pairing[] = [];
		for (let i = 0; i < count; i++) {
			pairings.push({ index: i, seats: r === 0 ? firstPairs[i] : [null, null], winner: null, decided_by: null, legs: [] });
		}
		bracketRounds.push({ stage: r, label: labels(r), pairings });
	}
	m.bracket = { rounds: bracketRounds, champion: null };
	for (const p of bracketRounds[0].pairings) {
		const present = p.seats.filter((x): x is SeatId => x != null);
		if (present.length === 1) settlePairing(m, 0, p, present[0], 'bye');
	}
}

/** Records a pairing's winner and moves it into the next round. */
export function settlePairing(m: MockMatch, round: number, p: Pairing, winner: SeatId, by: Pairing['decided_by']): void {
	p.winner = winner;
	p.decided_by = by;
	for (const sid of p.seats) if (sid && sid !== winner) seat(m, sid).eliminated = true;
	const next = m.bracket!.rounds[round + 1];
	if (next) next.pairings[Math.floor(p.index / 2)].seats[p.index % 2] = winner;
	else m.bracket!.champion = winner;
}

export function act(m: MockMatch, action: AdminAction): void {
	if (!allowedActions(m).includes(action)) throw fail.conflict(`Cannot ${action.replace('_', ' ')} while the match is ${m.phase}.`);
	switch (action) {
		case 'open_registration':
			m.phase = 'registration';
			break;
		case 'lock': {
			const reasons = blockers(m);
			if (reasons.length) throw fail.conflict(reasons.join(' '));
			if (isModule(m)) {
				for (const e of m.entries) e.locked = true;
			} else if (m.game === 'fine_print') {
				for (const s of teamSeats(m)) {
					const own = m.entries.find((e) => e.seat_id === s.id && e.stage === m.stage);
					const previous = entryFor(m, s.id, m.stage);
					if (!own && previous && previous.kind === 'prompt') {
						m.entries.push({ ...previous, stage: m.stage, carried: true, locked: true, submitted_at: now() });
					}
				}
				for (const e of m.entries) if (e.stage === m.stage) e.locked = true;
			} else {
				if (!m.firstLocked) drawBracket(m);
				for (const e of m.entries) e.locked = true;
			}
			m.firstLocked = true;
			m.phase = 'locked';
			break;
		}
		case 'unlock':
			if (m.results.length === 0) {
				m.phase = 'registration';
				m.firstLocked = false;
				m.entries = m.entries.filter((e) => !(e.kind === 'prompt' && e.carried));
				for (const e of m.entries) e.locked = false;
				if (m.game === 'stop_hunt') {
					m.bracket = null;
					for (const s of m.seats) s.eliminated = false;
				}
			} else {
				m.phase = 'intermission';
				m.entries = m.entries.filter((e) => !(e.kind === 'prompt' && e.carried && e.stage === m.stage));
				for (const e of m.entries) if (e.stage === m.stage && m.game === 'fine_print') e.locked = false;
			}
			break;
		case 'start':
			m.phase = 'running';
			record(m, 'stage_started', { stage: m.stage });
			stageHooks?.start(m);
			touch(m);
			return;
		case 'pause':
			m.phase = 'paused';
			m.holdRunner?.(true);
			if (!isModule(m)) pushEvent(m, { segment: m.live?.segment ?? '', step: m.live?.step ?? 0, kind: 'ruling', seat_id: null, arena_id: null, text: 'Paused by the organizer.', decision: null });
			break;
		case 'resume':
			m.phase = 'running';
			m.holdRunner?.(false);
			if (!isModule(m)) pushEvent(m, { segment: m.live?.segment ?? '', step: m.live?.step ?? 0, kind: 'ruling', seat_id: null, arena_id: null, text: 'Resumed by the organizer.', decision: null });
			break;
		case 'cancel_stage':
			m.stopRunner?.();
			m.stopRunner = m.holdRunner = null;
			m.doc = null;
			m.module = null;
			pushEvent(m, { segment: m.live?.segment ?? '', step: m.live?.step ?? 0, kind: 'ruling', seat_id: null, arena_id: null, text: `${stageLabel(m)} ${m.stage + 1} cancelled by the organizer. Its results are void.`, decision: null });
			m.live = null;
			m.phase = 'locked';
			record(m, 'ruling', { stage: m.stage, text: 'stage cancelled' });
			touch(m);
			listeners.snapshot(m);
			return;
		case 'cancel':
			m.stopRunner?.();
			m.stopRunner = m.holdRunner = null;
			m.live = null;
			m.doc = null;
			m.module = null;
			m.phase = 'cancelled';
			record(m, 'cancelled', {});
			touch(m);
			listeners.snapshot(m);
			return;
	}
	record(m, action, { phase: m.phase, stage: m.stage });
	touch(m);
}

/** Called by a module game's runner when a stage is over. */
export function finishModuleStage(m: MockMatch, result: ModuleStageResult, standings: Standing[]): void {
	m.module_results.push(result);
	m.standings = standings;
	m.doc = null;
	m.module = null;
	m.stopRunner = m.holdRunner = null;
	const last = m.stage + 1 >= stageCount(m);
	m.phase = last ? 'finished' : 'intermission';
	if (!last) m.stage += 1;
	record(m, 'stage_result', { stage: result.stage, rows: result.rows.map((r) => [r.seat_id, r.rank, r.score]) });
	m.updated_at = now();
	listeners.snapshot(m);
}

/** Called by the runner when a stage's results are in. */
export function finishStage(m: MockMatch, result: StageResult, standings: Standing[]): void {
	m.results.push(result);
	m.standings = standings;
	m.live = null;
	m.stopRunner = m.holdRunner = null;
	const last = m.stage + 1 >= stageCount(m);
	m.phase = last ? 'finished' : 'intermission';
	if (!last) m.stage += 1;
	m.updated_at = now();
	listeners.snapshot(m);
}
