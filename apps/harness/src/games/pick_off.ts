// Pick-Off (docs/games/pick-off.md): every team enters a maker, a small model file that quotes a
// bid and an ask in one market every step; the makers are the whole book and the crowd trades
// against it. Before each hidden jump in fair value a committed lottery tips a few traders. A
// maker that reads the tipped flow pulls in time; one that does not is picked off. No language
// model is called.
//
// The field (section 11): three teams join with the code and upload, then the organizer seats
// the five house makers. `captain` first uploads a file over the cap and a text file, expects
// each refusal, then enters the house flow reader's bytes; `reader_small` enters the kit's
// smaller flow reader; `twin_skewer` enters the house skewer's bytes, so the rotation can be
// judged against its twin. The crowd: most spectators trade at random, five swarm with the
// crowd's flow while a tip is out, a few never trade, and anyone holding a tip trades on it. A
// heckler draws every error the game gives a spectator; a bell ringer sends orders across the
// last step to meet `closed`; five phone spectators trade and give the phone still when one of
// them is tipped. The organizer posts a ruling, pauses once with no tip out and once while one
// is, and removes the heckler near the end.
//
// The checks recompute from the record rather than taking the game's word: the ledger, every
// order against the book replayed from the quotes, every profit from the fills, every bonus from
// the counting rule, the lottery from the opened salt, the schedule from its commitment, the
// people's board from the final balances.

import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { type Api, ApiFailure } from '../api.ts';
import type { Json, MatchAdminView, ModuleEntry, Settings } from '../contract.ts';
import { Feed } from '../feed.ts';
import type { ActionBody, CheckResult, Ctx, Puppet, PuppetCtx, Scenario, SpectatorView } from '../scenario.ts';
import { REPO } from '../server.ts';

const HOUSE_DIR = join(REPO, 'crates/botshot-games/src/pick_off/house');
const FIXTURES = join(REPO, 'apps/harness/fixtures/pick_off');

const HOUSES: { id: string; label: string }[] = [
	{ id: 'tight_quoter', label: 'Tight quoter' },
	{ id: 'wide_quoter', label: 'Wide quoter' },
	{ id: 'skewer', label: 'Inventory skewer' },
	{ id: 'momentum_leaner', label: 'Momentum leaner' },
	{ id: 'flow_reader', label: 'Flow reader' }
];

interface Team {
	name: string;
	file: () => Uint8Array;
	filename: string;
}

const houseFile = (id: string) => new Uint8Array(readFileSync(join(HOUSE_DIR, `${id}.onnx`)));
const fixture = (name: string) => new Uint8Array(readFileSync(join(FIXTURES, name)));
const sha = (bytes: Uint8Array | string) => createHash('sha256').update(bytes).digest('hex');

const CAPTAIN: Team = { name: 'Captain', file: () => houseFile('flow_reader'), filename: 'captain.onnx' };
const READER_SMALL: Team = { name: 'Reader small', file: () => fixture('reader_small.onnx'), filename: 'reader_small.onnx' };
const TWIN: Team = { name: 'Twin skewer', file: () => houseFile('skewer'), filename: 'twin_skewer.onnx' };

type Slot = { team: Team } | { house: (typeof HOUSES)[number]; name: string };

/** Seats in the order they are filled: the three teams join first, then the houses. */
function roster(n: number): Slot[] {
	const out: Slot[] = [{ team: CAPTAIN }, { team: READER_SMALL }, { team: TWIN }];
	for (let i = 0; out.length < n; i++) {
		const house = HOUSES[i % HOUSES.length]!;
		const round = Math.floor(i / HOUSES.length);
		out.push({ house, name: round === 0 ? house.label : `${house.label} ${round + 1}` });
	}
	return out.slice(0, n);
}

// ---- The live document, as far as the harness reads it ------------------------------------------

interface SeatPub {
	seat_id: string;
	name: string;
	score: number;
	profit: number;
	bonus: number;
	inventory: number;
	picked_off: { lots: number; loss: number };
}

interface Pub {
	clock: { phase: string; ends_in_ms: number | null; stage_ends_in_ms: number | null };
	step: number;
	market: { ref: number; bid: number | null; ask: number | null };
	seats: SeatPub[];
	tip: { id: number; tipped: number; pool: number; jump_in_ms: number } | null;
	last_jump: { id: number } | null;
	crowd: { joined: number; active: number; backfill_on: number; net_10s: number };
}

interface SpectatorMine {
	spectator_id: string;
	position: number;
	cooldown_ms: number;
	max_buy: number;
	max_sell: number;
	buy_at: number | null;
	sell_at: number | null;
	tip: { id: number; direction: 'up' | 'down'; size_band: [number, number]; jump_in_ms: number } | null;
	kicked: boolean;
}

interface AdminDoc {
	schedule: { jumps: { id: number; step: number; pct: number }[] };
	timing: Record<string, { calls: number; max_micros: number; mean_micros: number }>;
}

const pubOf = (doc: { public: Json } | null | undefined) => (doc?.public ?? null) as Pub | null;

// ---- Run state the checks read ------------------------------------------------------------------

type Role = 'random' | 'swarm' | 'idle' | 'phone';

const CROWD_NAMES = ['Ada', 'Bo', 'Cy', 'Dee', 'Eli', 'Fay', 'Gus', 'Hal', 'Ivy', 'Jo', 'Kai', 'Lux', 'Mo', 'Nia', 'Oz', 'Pip', 'Quin', 'Rae', 'Sol', 'Tam', 'Uma', 'Vic', 'Wren', 'Xan', 'Yul', 'Zed'];

/** The crowd's index from its name, as crowd.ts names spectators: Ada … Zed, then Ada2 …. */
function crowdIndex(name: string): number {
	const m = /^([A-Za-z]+)(\d*)$/.exec(name);
	const base = CROWD_NAMES.indexOf(m?.[1] ?? '');
	if (!m || base < 0) return -1;
	return base + (m[2] ? (Number(m[2]) - 1) * CROWD_NAMES.length : 0);
}

/** Roles by index: a sixth swarm, a fifteenth never trade, the rest trade at random. */
function roleOf(index: number, size: number): Role {
	const swarm = Math.round(size / 6);
	const idle = Math.max(1, Math.round(size / 15));
	if (index < swarm) return 'swarm';
	if (index < swarm + idle) return 'idle';
	return 'random';
}

interface Person {
	name: string;
	role: Role;
}

/** Spectator id → who it is, for every spectator the harness drives. */
const people = new Map<string, Person>();
/** Per spectator: when it may next trade at random, and the tip it last traded on. */
const nextRandom = new Map<string, number>();
const lastTip = new Map<string, number>();
let crowdSize = 30;

/** One crowd decision, shared by the crowd and the phone spectators. */
function decide(role: Role, id: string, pub: Pub, mine: SpectatorMine, rng: { next(): number; int(a: number, b: number): number }, now: number): ActionBody | null {
	if (role === 'idle' || mine.kicked || pub.clock.phase !== 'trading' || mine.cooldown_ms > 0) return null;
	const buy = (qty: number) => (mine.max_buy > 0 ? { type: 'trade', side: 'buy', qty: Math.min(qty, mine.max_buy) } : null);
	const sell = (qty: number) => (mine.max_sell > 0 ? { type: 'trade', side: 'sell', qty: Math.min(qty, mine.max_sell) } : null);
	// A holder of a tip trades it to the cap, then holds until the jump.
	if (mine.tip) {
		lastTip.set(id, mine.tip.id);
		return mine.tip.direction === 'up' ? buy(5) : sell(5);
	}
	// After a tip's jump, or a swarm's tip, back to flat.
	if (lastTip.has(id) && mine.position !== 0) return { type: 'flatten' };
	if (lastTip.has(id)) lastTip.delete(id);
	if (role === 'swarm') {
		if (pub.tip && pub.crowd.net_10s !== 0) {
			lastTip.set(id, pub.tip.id);
			return pub.crowd.net_10s > 0 ? buy(5) : sell(5);
		}
		return null;
	}
	// Random: 1 to 5 lots every 4 to 15 s, either way, within the cap.
	const at = nextRandom.get(id) ?? now + rng.int(0, 6000);
	if (!nextRandom.has(id)) nextRandom.set(id, at);
	if (now < at) return null;
	nextRandom.set(id, now + rng.int(4000, 15000));
	const qty = rng.int(1, 5);
	const side = rng.next() < 0.5 ? 'buy' : 'sell';
	return (side === 'buy' ? buy(qty) : sell(qty)) ?? (side === 'buy' ? sell(qty) : buy(qty));
}

function crowdAct(view: SpectatorView): ActionBody[] {
	const index = crowdIndex(view.name);
	const role = roleOf(index, crowdSize);
	if (!people.has(view.spectator_id)) people.set(view.spectator_id, { name: view.name, role });
	const pub = pubOf(view.doc);
	const mine = view.mine as SpectatorMine | null;
	if (!pub || !mine) return [];
	const action = decide(role, view.spectator_id, pub, mine, view.rng, Date.now());
	return action ? [action] : [];
}

// ---- Reading the record -------------------------------------------------------------------------

interface Frame {
	seq: number;
	kind: string;
	visibility: string;
	body: Record<string, any>;
}

type RecordFrame = { seq: number; kind: string; visibility: string; body: Json };

function gameFrames(record: RecordFrame[]): Frame[] {
	const out: Frame[] = [];
	for (const f of record) {
		if (f.kind !== 'game') continue;
		const body = f.body as { kind?: string; body?: Record<string, unknown> };
		if (typeof body?.kind !== 'string') continue;
		out.push({ seq: f.seq, kind: body.kind, visibility: f.visibility, body: (body.body ?? {}) as Record<string, any> });
	}
	return out;
}

interface Ev {
	seq: number;
	at_ms: number;
	kind: string;
	text: string;
	seat_id: string | null;
	data: Record<string, any>;
	visibility: string;
}

function events(frames: Frame[]): Ev[] {
	return frames
		.filter((f) => f.kind === 'doc_event')
		.map((f) => {
			const e = f.body.event as Record<string, any>;
			return { seq: f.seq, at_ms: Number(e.at_ms), kind: String(e.kind), text: String(e.text), seat_id: e.seat_id ?? null, data: e.data ?? {}, visibility: JSON.stringify(e.visibility ?? f.body.visibility ?? f.visibility) };
		});
}

const UNITS = 100_000_000n;
const TICK_UNITS = 1_000_000n;
const ticks = (price: unknown) => Math.round(Number(price) * 100);
const big = (v: unknown) => BigInt(String(v));
const credits = (units: bigint) => Number(units) / 1e8;
const cents = (units: bigint) => Math.round(Number(units) / 1e6);
const money = (x: number) => `${x >= 0 ? '+' : '−'}${Math.abs(x).toFixed(2)}`;

const pass = (name: string, message: string): CheckResult => ({ name, status: 'pass', message });
const fail = (name: string, message: string): CheckResult => ({ name, status: 'fail', message });
const check = (name: string, ok: boolean, good: string, bad: string): CheckResult => (ok ? pass(name, good) : fail(name, bad));
const clock = (ms: number) => `${Math.floor(ms / 60_000)}:${String(Math.floor((ms % 60_000) / 1000)).padStart(2, '0')}`;

function setting(ctx: Ctx, final: MatchAdminView | null, key: string): number {
	const v = (final?.settings as Settings | undefined)?.[key] ?? ctx.settings[key];
	const field = ctx.game.settings.find((f) => f.key === key);
	return v === undefined || v === null || v === '' ? Number(field?.default ?? NaN) : Number(v);
}

/** The commitment digest as botshot_kit::commit computes it: SHA-256 of the salt bytes, then
 *  the value as JSON with keys sorted at every depth. A jump's fraction is an f64, written with
 *  a decimal point even when whole. */
function canonical(value: unknown, key = ''): string {
	if (Array.isArray(value)) return `[${value.map((v) => canonical(v)).join(',')}]`;
	if (value && typeof value === 'object') {
		const entries = Object.entries(value as Record<string, unknown>).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
		return `{${entries.map(([k, v]) => `${JSON.stringify(k)}:${canonical(v, k)}`).join(',')}}`;
	}
	if (typeof value === 'number' && key === 'fraction' && Number.isInteger(value)) return `${value}.0`;
	return JSON.stringify(value);
}

const unhex = (hex: string) => new Uint8Array((hex.match(/../g) ?? []).map((h) => parseInt(h, 16)));

/** The lottery's ticket: SHA-256 of the 32 salt bytes, then `"<jump>:<account>"`. */
function ticket(salt: Uint8Array, jump: number, account: string): string {
	return createHash('sha256').update(salt).update(`${jump}:${account}`).digest('hex');
}

// ---- Seating ------------------------------------------------------------------------------------

interface Upload {
	what: string;
	expect: string;
	got: string;
}

interface Seated {
	seat_id: string;
	name: string;
	token: string | null;
	how: 'joined' | 'house';
	summary: string;
	note: string | null;
	/** The bytes the seat plays and the host's digest of them, for the makers check. */
	bytes: Uint8Array;
	hostDigest: string | null;
}

async function upload(api: Api, token: string, team: Team, dance: Upload[]): Promise<ModuleEntry> {
	await api.putMyModuleEntry(token, { kind: 'module', options: {} });
	if (team === CAPTAIN) {
		// A file over the 64 KiB cap: the host refuses the upload itself, before the game's own
		// over_cap check could see it.
		let got = 'accepted';
		try {
			await api.putMyEntryFile(token, 'maker', 'over_cap.onnx', fixture('over_cap.onnx'));
		} catch (error) {
			got = error instanceof ApiFailure ? `${error.status} ${error.code}` : String(error);
		}
		dance.push({ what: 'a model over the cap', expect: '413 too_large', got });
		// A text file: the host takes it and the game's check names it.
		const junk = await api.putMyEntryFile(token, 'maker', 'not_a_model.txt', fixture('not_a_model.txt'));
		const detail = junk.check.detail ?? '';
		dance.push({ what: 'a text file', expect: 'failed not_a_model', got: `${junk.check.status} ${/not_a_model|over_cap|slow|invalid/.exec(detail)?.[0] ?? detail.slice(0, 60)}` });
	}
	const entry = await api.putMyEntryFile(token, 'maker', team.filename, team.file());
	if (team === CAPTAIN) dance.push({ what: 'the flow reader after both refusals', expect: 'passed', got: entry.check.status });
	return entry;
}

async function seatRoster(ctx: Ctx, n: number, dance: Upload[]): Promise<Seated[]> {
	const out: Seated[] = [];
	for (const slot of roster(n)) {
		if ('team' in slot) {
			const joined = await ctx.api.join(ctx.joinCode!, slot.team.name);
			const entry = await upload(ctx.api, joined.token, slot.team, dance);
			out.push({ seat_id: joined.seat_id, name: slot.team.name, token: joined.token, how: 'joined', summary: entry.summary, note: entry.check.status, bytes: slot.team.file(), hostDigest: entry.files.find((f) => f.slot === 'maker')?.digest ?? null });
		} else {
			const before = new Set((await ctx.api.adminMatch(ctx.matchId)).seats.map((s) => s.id));
			const view = await ctx.api.addSeat(ctx.matchId, { name: slot.name, kind: 'house', house_id: slot.house.id });
			const seat = view.seats.find((s) => !before.has(s.id))!;
			out.push({ seat_id: seat.id, name: slot.name, token: null, how: 'house', summary: `House: ${slot.house.label}`, note: null, bytes: houseFile(slot.house.id), hostDigest: null });
		}
	}
	return out;
}

// ---- Live roles ---------------------------------------------------------------------------------

/** The heckler's spectator id once it has joined, and when the organizer may remove it. */
const heckle = { id: null as string | null, readyForKick: false, kicked: false };

interface Sample {
	wall: number;
	clock_ms: number;
	step: number;
	stage_ends_in_ms: number | null;
	ref_points: number;
	scores: number[];
	tip_jump_in_ms: number | null;
}

function sample(doc: { clock_ms: number; public: Json; series: Record<string, Json[]> } | null): Sample | null {
	const pub = pubOf(doc);
	if (!doc || !pub) return null;
	return {
		wall: Date.now(),
		clock_ms: doc.clock_ms,
		step: pub.step,
		stage_ends_in_ms: pub.clock.stage_ends_in_ms,
		ref_points: (doc.series.ref ?? []).length,
		scores: pub.seats.map((s) => s.score),
		tip_jump_in_ms: pub.tip?.jump_in_ms ?? null
	};
}

interface PauseNote {
	label: 'no_tip' | 'tip_out';
	tip_id: number | null;
	at: Sample | null;
	held: Sample | null;
	before_resume: Sample | null;
	after: Sample | null;
	/** Wall times the organizer's feed saw the tip go out and its jump land. */
	tip_wall: number | null;
	jump_wall: number | null;
}

async function organizer(p: PuppetCtx): Promise<void> {
	const pauses: PauseNote[] = [];
	const errors: { what: string; expect: string; got: string }[] = [];
	p.ctx.notes.pauses = pauses as unknown as Json;
	p.ctx.notes.organizer_errors = errors as unknown as Json;
	const tipWall = new Map<number, number>();
	const jumpWall = new Map<number, number>();
	p.feed.options.onMessage = (msg) => {
		if (msg.type !== 'doc') return;
		for (const e of (msg as { events?: { kind: string; data?: Record<string, any> }[] }).events ?? []) {
			if (e.kind === 'tip_out') tipWall.set(Number(e.data?.id), Date.now());
			if (e.kind === 'jump') jumpWall.set(Number(e.data?.id), Date.now());
		}
		const admin = p.feed.doc?.admin as AdminDoc | null;
		if (admin?.timing) p.ctx.notes.timing = admin.timing as unknown as Json;
	};
	const pub = () => pubOf(p.feed.doc);
	const running = () => !p.ctx.done() && p.feed.match?.phase === 'running';
	const until = async (pred: (x: Pub) => boolean) => {
		while (!p.ctx.done()) {
			const x = pub();
			if (x && p.feed.match?.phase === 'running' && pred(x)) return x;
			await p.ctx.sleep(50);
		}
		return null;
	};
	const tryAct = async (what: string, expect: string, action: ActionBody) => {
		let got = 'ok';
		try {
			await p.act(action);
		} catch (error) {
			got = errorName(error);
		}
		errors.push({ what, expect, got });
	};
	await p.ctx.untilPhase(['running'], 120_000);
	if (!(await until((x) => x.clock.phase === 'trading'))) return;
	p.ctx.notes.ruling = await p.act({ type: 'ruling', text: 'Welcome to Pick-Off: the makers are the book, and a few of you will know where PICK goes next.' });
	await tryAct('a ruling with no text', 'bad_text', { type: 'ruling', text: '   ' });
	await tryAct('removing a spectator who is not there', 'unknown_spectator', { type: 'kick', spectator_id: 'nobody', reason: 'test' });

	const steps = (ms: number) => Math.round(ms / setting(p.ctx, null, 'step_ms'));
	const lead = steps(setting(p.ctx, null, 'tip_lead_s') * 1000);
	const doPause = async (label: PauseNote['label'], holdMs: number) => {
		const note: PauseNote = { label, tip_id: pub()?.tip?.id ?? null, at: sample(p.feed.doc), held: null, before_resume: null, after: null, tip_wall: null, jump_wall: null };
		await p.ctx.api.action(p.ctx.matchId, 'pause');
		p.ctx.log.line(`organizer paused at step ${note.at?.step} (${label})`);
		// A publish already under way may land; after that nothing may move.
		await p.ctx.sleep(1200);
		note.held = sample(p.feed.doc);
		await p.ctx.sleep(holdMs);
		note.before_resume = sample(p.feed.doc);
		await p.ctx.api.action(p.ctx.matchId, 'resume');
		p.ctx.log.line('organizer resumed');
		await p.ctx.sleep(2500);
		note.after = sample(p.feed.doc);
		pauses.push(note);
		return note;
	};

	// First pause: trading under way, no tip out and none due for ten seconds.
	const admin = () => p.feed.doc?.admin as AdminDoc | null;
	const quiet = (x: Pub) => {
		const jumps = admin()?.schedule.jumps ?? [];
		const soon = jumps.some((j) => j.step - lead > x.step && j.step - lead - x.step < steps(12_000));
		return x.tip === null && x.last_jump !== null && !soon;
	};
	if (!(await until(quiet)) || !running()) return;
	await doPause('no_tip', 4000);

	// Second pause: while a tip is out, early enough that the jump is still ahead after it.
	const tipOut = await until((x) => x.tip !== null && x.tip.jump_in_ms >= 6000);
	if (!tipOut || !running()) return;
	const note = await doPause('tip_out', 4000);
	const id = note.tip_id;
	if (id !== null) {
		await until((x) => (x.last_jump?.id ?? 0) >= id);
		note.tip_wall = tipWall.get(id) ?? null;
		note.jump_wall = jumpWall.get(id) ?? null;
	}

	// The heckler is removed once it has made every mistake it can while trading.
	while (!p.ctx.done() && !heckle.readyForKick) await p.ctx.sleep(200);
	if (p.ctx.done() || !heckle.id) return;
	const kicked = await p.act({ type: 'kick', spectator_id: heckle.id, reason: 'Sent bad orders on purpose' });
	p.ctx.notes.kick = { result: kicked, step: pub()?.step ?? null } as unknown as Json;
	heckle.kicked = true;
	await tryAct('removing the heckler again', 'already_kicked', { type: 'kick', spectator_id: heckle.id, reason: 'again' });
	await tryAct('a seat that does not exist', 'unknown_seat', { type: 'disqualify', seat_id: 'nobody', reason: 'test' });
}

function errorName(error: unknown): string {
	const message = error instanceof ApiFailure ? error.message : String(error);
	if (/paused/i.test(message)) return 'paused';
	return /: ([a-z_]+):/.exec(message)?.[1] ?? message.slice(0, 80);
}

interface Heckle {
	what: string;
	expect: string;
	got: string;
}

async function heckler(p: PuppetCtx): Promise<void> {
	const tried: Heckle[] = [];
	p.ctx.notes.heckler = tried as unknown as Json;
	const joined = await p.ctx.api.joinCrowd(p.ctx.matchId, 'Heckler');
	heckle.id = joined.spectator_id;
	people.set(joined.spectator_id, { name: 'Heckler', role: 'random' });
	const feed = new Feed(p.ctx.api.base, p.ctx.matchId, { token: joined.token, label: 'heckler' });
	await feed.whenReady();
	// The position after the last order that went through, from its reply: the feed may lag.
	let position = 0;
	const send = async (what: string, expect: string, action: ActionBody, token: string | null = joined.token) => {
		let got = 'ok';
		try {
			const reply = await p.ctx.api.act(p.ctx.matchId, token, action);
			const after = (reply.result as { position?: number } | null)?.position;
			if (token === joined.token && typeof after === 'number') position = after;
		} catch (error) {
			got = errorName(error);
		}
		tried.push({ what, expect, got });
		p.ctx.log.line(`heckler: ${what}: expected ${expect}, got ${got}`);
		return got;
	};
	const until = async (pred: (x: Pub) => boolean) => {
		while (!p.ctx.done()) {
			const x = pubOf(feed.doc);
			if (x && feed.match?.phase === 'running' && pred(x)) return x;
			await p.ctx.sleep(50);
		}
		return null;
	};
	try {
		await p.ctx.untilPhase(['running'], 120_000);
		if (!(await until((x) => x.clock.phase === 'warmup' && x.step >= 2))) return;
		await send('a trade in the warm-up', 'closed', { type: 'trade', side: 'buy', qty: 1 });
		await send('a flatten in the warm-up', 'closed', { type: 'flatten' });
		if (!(await until((x) => x.clock.phase === 'trading' && x.step > 0))) return;
		await p.ctx.sleep(1500);
		await send('a trade with no side', 'bad_side', { type: 'trade', side: 'up', qty: 1 });
		await send('an order over the largest order', 'bad_qty', { type: 'trade', side: 'buy', qty: 6 });
		await send('an order of nothing', 'bad_qty', { type: 'trade', side: 'buy', qty: 0 });
		await send('a flatten while flat', 'flat', { type: 'flatten' });
		await send('an action the game does not have', 'unknown_action', { type: 'dance' });
		await send("the organizer's ruling", 'forbidden', { type: 'ruling', text: 'I rule that I win.' });
		const seatToken = p.ctx.seats.find((s) => s.token)?.token ?? null;
		await send('a trade with a seat token', 'not_allowed', { type: 'trade', side: 'buy', qty: 1 }, seatToken);
		await send('a trade', 'ok', { type: 'trade', side: 'buy', qty: 5 });
		await send('a second trade in the cooldown', 'cooldown', { type: 'trade', side: 'buy', qty: 5 });
		await send('a flatten in the cooldown', 'cooldown', { type: 'flatten' });
		for (let i = 0; i < 3; i++) {
			await p.ctx.sleep(1150);
			await send('a trade toward the cap', 'ok', { type: 'trade', side: 'buy', qty: 5 });
		}
		await p.ctx.sleep(1150);
		await send('a trade past the position cap', 'position_limit', { type: 'trade', side: 'buy', qty: 1 });
		while (!p.ctx.done() && position !== 0) {
			await p.ctx.sleep(1150);
			await send('a flatten back toward flat', 'ok', { type: 'flatten' });
		}
		// During a pause the host answers for the stage.
		while (!p.ctx.done() && feed.match?.phase !== 'paused') await p.ctx.sleep(50);
		if (p.ctx.done()) return;
		await send('a trade during the pause', 'paused', { type: 'trade', side: 'buy', qty: 1 });
		// Removed from trading by the organizer, after the pauses.
		while (!p.ctx.done() && (p.ctx.notes.pauses as unknown as PauseNote[] | undefined)?.length !== 2) await p.ctx.sleep(200);
		await p.ctx.sleep(1500);
		heckle.readyForKick = true;
		while (!p.ctx.done() && !heckle.kicked) await p.ctx.sleep(100);
		if (p.ctx.done()) return;
		await send('a trade after being removed', 'kicked', { type: 'trade', side: 'buy', qty: 1 });
		await send('a flatten after being removed', 'kicked', { type: 'flatten' });
	} finally {
		feed.close();
	}
}

interface Bell {
	sent_ms: number;
	got: string;
	order_id: number | null;
}

/** Orders sent across the last step, a few milliseconds apart: the ones that arrive while the
 *  last step runs are answered by the game with `closed`, and recorded. */
async function bellRinger(p: PuppetCtx): Promise<void> {
	const joined = await p.ctx.api.joinCrowd(p.ctx.matchId, 'Bell');
	people.set(joined.spectator_id, { name: 'Bell', role: 'random' });
	p.ctx.notes.bell_id = joined.spectator_id;
	const rings: Bell[] = [];
	p.ctx.notes.bell = rings as unknown as Json;
	// The show clock against the wall: the smallest gap seen is the closest to the true one. A
	// pause stops the show clock and not the wall, so the gap is measured afresh after each.
	let offset = Number.POSITIVE_INFINITY;
	const feed = new Feed(p.ctx.api.base, p.ctx.matchId, {
		token: joined.token,
		label: 'bell',
		onMessage: (msg, f) => {
			if (f.match && f.match.phase !== 'running') offset = Number.POSITIVE_INFINITY;
			else if (msg.type === 'doc' && f.doc) offset = Math.min(offset, Date.now() - f.doc.clock_ms);
		}
	});
	await feed.whenReady();
	try {
		await p.ctx.untilPhase(['running'], 120_000);
		const total = setting(p.ctx, null, 'duration_s') * 1000;
		while (!p.ctx.done() && !(pubOf(feed.doc)?.clock.phase === 'trading' && (pubOf(feed.doc)?.clock.stage_ends_in_ms ?? Infinity) < 15_000)) await p.ctx.sleep(100);
		if (p.ctx.done()) return;
		// One order first, as a person who trades.
		await p.ctx.api.act(p.ctx.matchId, joined.token, { type: 'trade', side: 'buy', qty: 1 }).catch(() => null);
		while (!p.ctx.done() && Date.now() < offset + total - 400) await Bun.sleep(5);
		const end = offset + total;
		const sends: Promise<void>[] = [];
		for (let at = end - 30; at <= end + 90; at += 2) {
			while (Date.now() < at) await Bun.sleep(0);
			const sent = Date.now() - end;
			sends.push(
				p.ctx.api
					.act(p.ctx.matchId, joined.token, { type: 'trade', side: 'sell', qty: 1 })
					.then((r) => {
						rings.push({ sent_ms: sent, got: 'ok', order_id: Number((r.result as { order_id?: number })?.order_id ?? null) });
					})
					.catch((error) => {
						rings.push({ sent_ms: sent, got: errorName(error), order_id: null });
					})
			);
		}
		await Promise.all(sends);
		rings.sort((a, b) => a.sent_ms - b.sent_ms);
		const tally: Record<string, number> = {};
		for (const r of rings) tally[r.got] = (tally[r.got] ?? 0) + 1;
		p.ctx.log.line(`bell: ${rings.length} orders across the last step: ${JSON.stringify(tally)}`);
	} finally {
		feed.close();
	}
}

/** Five spectators who trade like the random crowd and act on a tip. The first time one of them
 *  holds a tip, the run takes its phone still. */
async function phones(p: PuppetCtx): Promise<void> {
	const members: { id: string; name: string; token: string; feed: Feed; rng: ReturnType<typeof p.ctx.rng.fork> }[] = [];
	for (let i = 1; i <= 5; i++) {
		const name = `Phone ${i}`;
		const joined = await p.ctx.api.joinCrowd(p.ctx.matchId, name);
		people.set(joined.spectator_id, { name, role: 'phone' });
		const feed = new Feed(p.ctx.api.base, p.ctx.matchId, { token: joined.token, label: `phone:${i}` });
		await feed.whenReady();
		members.push({ id: joined.spectator_id, name, token: joined.token, feed, rng: p.ctx.rng.fork(`phone:${i}`) });
	}
	let shot = false;
	try {
		await p.ctx.untilPhase(['running'], 120_000);
		while (!p.ctx.done()) {
			await p.ctx.sleep(400);
			for (const m of members) {
				const pub = pubOf(m.feed.doc);
				const mine = m.feed.doc?.mine as SpectatorMine | null;
				if (!pub || !mine || m.feed.match?.phase !== 'running') continue;
				if (!shot && mine.tip) {
					shot = true;
					p.ctx.notes.phone_still = { name: m.name, tip: mine.tip.id } as unknown as Json;
					void p.ctx.phoneShot('tipped-phone', { spectator_id: m.id, token: m.token, name: m.name });
				}
				const action = decide('phone', m.id, pub, mine, m.rng, Date.now());
				if (action) await p.ctx.api.act(p.ctx.matchId, m.token, action).catch(() => null);
			}
		}
	} finally {
		for (const m of members) m.feed.close();
	}
}

// ---- The scenario -------------------------------------------------------------------------------

let seatedNow: Seated[] = [];
const dance: Upload[] = [];

export const scenario: Scenario = {
	game: 'pick_off',
	presets: ['demo', 'show', 'quick_test'],
	defaultSeats: 8,
	defaultCrowd: 30,

	settings(opts, _catalog, game) {
		const preset = game.presets.find((p) => p.id === opts.preset);
		if (!preset) throw new Error(`pick_off has no preset ${opts.preset}; it has ${game.presets.map((p) => p.id).join(', ')}`);
		return { ...preset.settings, seed: `harness-${opts.seed}` };
	},

	async setup(ctx) {
		people.clear();
		nextRandom.clear();
		lastTip.clear();
		dance.length = 0;
		heckle.id = null;
		heckle.readyForKick = false;
		heckle.kicked = false;
		crowdSize = ctx.opts.crowd ?? 30;
		if (ctx.opts.model) {
			const note = `--model ${ctx.opts.model} means nothing to Pick-Off: its makers are the model files the teams enter, and no language model is called. Ignored.`;
			ctx.log.line(note);
			ctx.notes.model_option = note;
		}
		const n = Math.min(12, Math.max(4, ctx.opts.seats ?? 8));
		seatedNow = await seatRoster(ctx, n, dance);
		for (const s of seatedNow) {
			ctx.seats.push({ seat_id: s.seat_id, name: s.name, token: s.token, persona: null, how: s.how, entries: [{ stage: 0, summary: s.summary, text: null, source: s.how === 'house' ? 'house' : 'upload', note: s.note }] });
			ctx.log.line(`${s.name}: ${s.summary}`);
		}
		for (const d of dance) ctx.log.line(`captain uploads ${d.what}: expected ${d.expect}, got ${d.got}`);
		ctx.notes.uploads = dance as unknown as Json;
	},

	crowd: { everyMs: 1000, act: crowdAct },

	puppets: (): Puppet[] => [
		{ name: 'organizer', role: 'admin', run: organizer },
		// These act with their own crowd tokens; the organizer's feed only tells them the phase.
		{ name: 'heckler', role: 'admin', run: heckler },
		{ name: 'bell', role: 'admin', run: bellRinger },
		{ name: 'phones', role: 'admin', run: phones }
	],

	moment(event, ctx) {
		if (event.kind === 'phase') return event.phase === 'paused' ? 'paused' : null;
		const msg = event.msg as { type: string; events?: { kind: string; seat_id?: string; data?: Record<string, any> }[] };
		if (msg.type !== 'doc') return null;
		const has = (kind: string) => msg.events?.find((e) => e.kind === kind);
		const seatName = (id: unknown) => ctx.seats.find((s) => s.seat_id === id)?.name ?? '';
		if (has('stage_ended')) return 'winner';
		if (has('jump')) return 'first-jump';
		const picked = msg.events?.find((e) => e.kind === 'picked_off' && Number(e.data?.lots) >= 10);
		if (picked) return 'picked-off';
		const swarm = has('swarm');
		if (swarm && seatName(swarm.data?.seat_id).startsWith('Tight quoter')) return 'swarm-tight-quoter';
		if (swarm) return 'swarm';
		if (has('tip_out')) return 'tip-out';
		const pub = pubOf(ctx.feed.doc);
		if (has('pulled') && pub?.tip) return 'pulled-in-time';
		if (has('bonus_paid')) return 'bonus';
		if (pub?.clock.phase === 'warmup' && pub.step >= 8) return 'warmup-book';
		if (pub?.clock.phase === 'trading' && (pub.clock.stage_ends_in_ms ?? Infinity) < 40_000) return 'crowd-board';
		return null;
	},

	stageTimeoutMs: (settings) => Number(settings.duration_s ?? 3600) * 1000 + 180_000,
	// The poster a third of the way in, when the board has a shape.
	posterDelayMs: (settings) => Math.round(Number(settings.duration_s ?? 3600) * 1000 * 0.35),

	headline(final) {
		const result = final.module_results[0];
		const name = (id: string | null | undefined) => final.seats.find((s) => s.id === id)?.name ?? id ?? '?';
		const top = result?.rows.find((r) => r.rank === 1);
		if (!result || !top) return 'No winner';
		return `${name(top.seat_id)}: ${top.headline}`;
	},

	async checks(ctx, final) {
		return pickOffChecks(ctx, final);
	}
};

// ---- The checks ---------------------------------------------------------------------------------

interface QuoteRow {
	step: number;
	seat: string;
	bid: number | null;
	bidSize: number;
	ask: number | null;
	askSize: number;
	status: string;
}

interface OrderRow {
	at_ms: number;
	step: number;
	account: string;
	side: 'buy' | 'sell';
	qty: number;
	met: number | null;
	filled: number;
	avg: number | null;
	error: string | null;
	window: number;
}

interface FillRow {
	seq: number;
	step: number;
	taker: string;
	maker: string;
	side: 'buy' | 'sell';
	price: number;
	size: number;
	counted: number;
	window: number;
}

function rows<T>(frames: Frame[], kind: string, map: (r: any[], window: number) => T): T[] {
	const out: T[] = [];
	for (const f of frames.filter((x) => x.kind === kind)) for (const r of f.body.rows as any[][]) out.push(map(r, Number(f.body.window)));
	return out;
}

function pickOffChecks(ctx: Ctx, final: MatchAdminView): CheckResult[] {
	const out: CheckResult[] = [];
	const frames = gameFrames(ctx.record);
	const evs = events(frames);
	const of = (kind: string) => frames.filter((f) => f.kind === kind);
	const name = (id: unknown) => ctx.seats.find((s) => s.seat_id === id)?.name ?? people.get(String(id))?.name ?? String(id);
	const result = final.module_results[0];
	const seatIds = new Set(ctx.seats.map((s) => s.seat_id));
	const stepMs = setting(ctx, final, 'step_ms');
	const totalSteps = Math.floor((setting(ctx, final, 'duration_s') * 1000) / stepMs);
	const warmSteps = Math.floor((setting(ctx, final, 'warmup_s') * 1000) / stepMs);
	const leadSteps = Math.max(1, Math.floor((setting(ctx, final, 'tip_lead_s') * 1000) / stepMs));
	const windowSteps = Math.max(1, Math.floor((setting(ctx, final, 'bonus_window_s') * 1000) / stepMs));
	const countCap = setting(ctx, final, 'count_cap');
	const flowPool = BigInt(setting(ctx, final, 'flow_pool'));
	const makerCash = BigInt(setting(ctx, final, 'maker_cash'));
	const crowdStart = BigInt(setting(ctx, final, 'crowd_start'));
	const activeMs = setting(ctx, final, 'active_s') * 1000;

	const quotes = rows<QuoteRow>(frames, 'po.quotes', (r) => ({ step: r[0], seat: r[1], bid: r[2] === null ? null : ticks(r[2]), bidSize: r[3], ask: r[4] === null ? null : ticks(r[4]), askSize: r[5], status: r[7] }));
	const orders = rows<OrderRow>(frames, 'po.orders', (r, window) => ({ at_ms: r[0], step: r[1], account: r[2], side: r[3], qty: r[4], met: r[5] === null ? null : ticks(r[5]), filled: r[6], avg: r[7], error: r[8], window }));
	const fills = rows<FillRow>(frames, 'po.fills', (r, window) => ({ seq: r[0], step: r[1], taker: r[2], maker: r[3], side: r[4], price: ticks(r[5]), size: r[6], counted: r[7], window }));
	const finalFrame = of('po.final')[0]?.body;
	const refTicks = BigInt(finalFrame?.ref_ticks ?? 0);
	const accounts = new Map<string, Record<string, any>>(((finalFrame?.accounts ?? []) as Record<string, any>[]).map((a) => [String(a.account), a]));

	// 1. The ledger: every check frame balanced, and the final frame sums to zero exactly.
	{
		const bad: string[] = [];
		const checks = of('po.checks').map((f) => f.body);
		for (const c of checks) if (String(c.cash_sum) !== '0' || Number(c.positions_net) !== 0 || String(c.zero_sum) !== '0' || c.ok !== true) bad.push(`step ${c.step}: cash ${c.cash_sum}, net ${c.positions_net}, zero-sum ${c.zero_sum}`);
		let sum = 0n;
		for (const a of accounts.values()) sum += big(a.profit_units ?? a.extracted_units);
		if (!finalFrame) bad.push('no po.final frame');
		else if (sum !== 0n || finalFrame.zero_sum_ok !== true) bad.push(`Σ profit + Σ extracted = ${sum} units`);
		out.push(check('ledger', checks.length > 0 && bad.length === 0, `${checks.length} check frames with cash summing to 0, positions netting to 0 and zero-sum 0; Σ profit + Σ extracted over ${accounts.size} accounts is exactly 0 in po.final`, bad.slice(0, 4).join('; ')));
	}

	// 2. The book, replayed: each step's book from its quotes, less the step's earlier fills; every
	// order met the best opposite price on arrival and filled there, makers in time priority.
	{
		const bad: string[] = [];
		const byStep = new Map<number, QuoteRow[]>();
		for (const q of quotes) {
			if (!byStep.has(q.step)) byStep.set(q.step, []);
			byStep.get(q.step)!.push(q);
		}
		type Rest = { seat: string; price: number; size: number };
		let book: { bids: Rest[]; asks: Rest[] } = { bids: [], asks: [] };
		let bookStep = -1;
		let cursor = 0;
		let filledOrders = 0;
		const sortedFills = [...fills].sort((a, b) => a.seq - b.seq);
		for (const o of orders) {
			if (o.step !== bookStep) {
				const qs = byStep.get(o.step) ?? [];
				book = {
					bids: qs.filter((q) => q.bid !== null && q.bidSize > 0).map((q) => ({ seat: q.seat, price: q.bid!, size: q.bidSize })),
					asks: qs.filter((q) => q.ask !== null && q.askSize > 0).map((q) => ({ seat: q.seat, price: q.ask!, size: q.askSize }))
				};
				bookStep = o.step;
			}
			const side = o.side === 'buy' ? book.asks : book.bids;
			const live = side.filter((r) => r.size > 0);
			const best = live.length === 0 ? null : o.side === 'buy' ? Math.min(...live.map((r) => r.price)) : Math.max(...live.map((r) => r.price));
			const where = `order at step ${o.step} by ${name(o.account)}`;
			if (o.error === null && o.filled > 0) {
				if (o.met !== best) bad.push(`${where}: met ${o.met}, the replayed best is ${best}`);
				let left = o.filled;
				let notional = 0;
				const queue = live.filter((r) => r.price === best);
				while (left > 0) {
					const f = sortedFills[cursor];
					if (!f || f.taker !== o.account || f.step !== o.step) {
						bad.push(`${where}: ${left} lots of its fills are missing`);
						break;
					}
					cursor++;
					const head = queue.find((r) => r.size > 0);
					if (f.price !== best) bad.push(`${where}: a fill at ${f.price}, not the best ${best}`);
					if (!head || head.seat !== f.maker) bad.push(`${where}: filled by ${name(f.maker)}, time priority says ${name(head?.seat)}`);
					const rest = queue.find((r) => r.seat === f.maker && r.size > 0);
					if (rest) rest.size -= f.size;
					if (rest && rest.size < 0) bad.push(`${where}: ${name(f.maker)} filled more than it showed`);
					left -= f.size;
					notional += f.price * f.size;
				}
				if (o.avg !== null && Math.abs(notional / o.filled / 100 - o.avg) > 0.006) bad.push(`${where}: average ${o.avg}, the fills give ${(notional / o.filled / 100).toFixed(4)}`);
				const avail = queue.reduce((a, r) => a + Math.max(0, r.size), 0);
				if (o.filled < o.qty && avail > 0) bad.push(`${where}: ${o.qty - o.filled} lots cancelled with ${avail} still at ${best}`);
				filledOrders++;
			} else if (o.met !== best && o.error !== null) {
				bad.push(`${where}: refused (${o.error}) with best ${o.met}, the replayed best is ${best}`);
			} else if (o.error === null && o.filled === 0) {
				bad.push(`${where}: accepted with nothing filled`);
			}
		}
		if (cursor !== sortedFills.length) bad.push(`${sortedFills.length - cursor} fills belong to no order`);
		out.push(check('book_replay', filledOrders > 0 && bad.length === 0, `${orders.length} orders (${filledOrders} filled) replayed against ${byStep.size} steps' books from ${quotes.length} quote rows: each met the best opposite price on arrival, filled there in time priority, and its ${fills.length} fills account for every lot`, bad.slice(0, 4).join('; ')));
	}

	// 3. Profits from the fills and the final ref; bonuses from the fills by the counting rule;
	// scores; the board.
	const recomputed = new Map<string, { cash: bigint; pos: number }>();
	for (const f of fills) {
		const units = BigInt(f.price) * TICK_UNITS * BigInt(f.size);
		const buys = f.side === 'buy';
		const m = recomputed.get(f.maker) ?? { cash: 0n, pos: 0 };
		m.cash += buys ? units : -units;
		m.pos += buys ? -f.size : f.size;
		recomputed.set(f.maker, m);
		const t = recomputed.get(f.taker) ?? { cash: 0n, pos: 0 };
		t.cash += buys ? -units : units;
		t.pos += buys ? f.size : -f.size;
		recomputed.set(f.taker, t);
	}
	const pnl = (id: string) => {
		const r = recomputed.get(id) ?? { cash: 0n, pos: 0 };
		return r.cash + BigInt(r.pos) * refTicks * TICK_UNITS;
	};
	const kickStep = Number((ctx.notes.kick as { step?: number } | undefined)?.step ?? Infinity);
	const bonus = new Map<string, bigint>();
	{
		const bad: string[] = [];
		for (const a of accounts.values()) {
			const id = String(a.account);
			const start = a.kind === 'seat' ? makerCash : crowdStart;
			const got = big(a.profit_units ?? a.extracted_units);
			if (pnl(id) !== got) bad.push(`${name(id)}: ${a.kind === 'seat' ? 'profit' : 'extracted'} ${got} units, the fills give ${pnl(id)}`);
			if (big(a.cash_units) - start * UNITS !== (recomputed.get(id)?.cash ?? 0n)) bad.push(`${name(id)}: cash ${a.cash_units} units, the fills give ${start * UNITS + (recomputed.get(id)?.cash ?? 0n)}`);
			if (Number(a.position) !== (recomputed.get(id)?.pos ?? 0)) bad.push(`${name(id)}: position ${a.position}, the fills give ${recomputed.get(id)?.pos ?? 0}`);
		}
		let carry = 0n;
		let windows = 0;
		for (const b of of('po.bonus').map((f) => f.body)) {
			const w = Number(b.window);
			if (w === 0) continue;
			windows++;
			const inWindow = fills.filter((f) => f.window === w);
			const lots = new Map<string, number>();
			for (const f of inWindow) {
				const key = `${f.taker}|${f.maker}`;
				const so = lots.get(key) ?? 0;
				const counted = Math.min(f.size, Math.max(0, countCap - so));
				if (counted !== f.counted) bad.push(`window ${w}: fill ${f.seq} counted ${f.counted}, the rule gives ${counted}`);
				lots.set(key, so + f.size);
			}
			const counted = new Map<string, bigint>();
			const kickedNow = heckle.id && Number(b.last_step) >= kickStep ? heckle.id : null;
			for (const [key, n] of lots) {
				const [taker, maker] = key.split('|') as [string, string];
				if (taker === kickedNow) continue;
				counted.set(maker, (counted.get(maker) ?? 0n) + BigInt(Math.min(countCap, n)));
			}
			const steps = BigInt(Number(b.last_step) - Number(b.first_step) + 1);
			const pool = (flowPool * UNITS * steps) / BigInt(windowSteps) + carry;
			if (cents(pool) !== Math.round(Number(b.pool) * 100)) bad.push(`window ${w}: pool ${b.pool}, recomputed ${credits(pool)}`);
			const total = [...counted.values()].reduce((a, c) => a + c, 0n);
			for (const seat of seatIds) {
				const c = counted.get(seat) ?? 0n;
				if (Number(b.counted?.[seat] ?? 0) !== Number(c)) bad.push(`window ${w}: ${name(seat)} counted ${b.counted?.[seat]}, recomputed ${c}`);
				const paid = total === 0n ? 0n : (pool * c) / total;
				bonus.set(seat, (bonus.get(seat) ?? 0n) + paid);
				if (cents(paid) !== Math.round(Number(b.paid?.[seat] ?? 0) * 100)) bad.push(`window ${w}: ${name(seat)} paid ${b.paid?.[seat]}, recomputed ${credits(paid)}`);
			}
			carry = total === 0n ? pool : 0n;
		}
		const ranked = [...seatIds].map((seat) => {
			const counted = fills.filter((f) => f.maker === seat).reduce((a, f) => a + f.counted, 0);
			return { seat, score: pnl(seat) + (bonus.get(seat) ?? 0n), counted, loss: Number((result?.rows.find((r) => r.seat_id === seat)?.detail as any)?.picked_off?.loss ?? 0) };
		});
		ranked.sort((a, b) => (a.score !== b.score ? (a.score > b.score ? -1 : 1) : b.counted - a.counted || a.loss - b.loss));
		for (const [i, r] of ranked.entries()) {
			const row = result?.rows.find((x) => x.seat_id === r.seat);
			const detail = (row?.detail ?? {}) as Record<string, any>;
			if (!row) {
				bad.push(`${name(r.seat)} has no result row`);
				continue;
			}
			if (Math.abs(Number(row.score) - credits(r.score)) > 0.006) bad.push(`${name(r.seat)}: score ${row.score}, recomputed ${credits(r.score).toFixed(2)}`);
			if (Math.abs(Number(detail.bonus) - credits(bonus.get(r.seat) ?? 0n)) > 0.006) bad.push(`${name(r.seat)}: bonus ${detail.bonus}, recomputed ${credits(bonus.get(r.seat) ?? 0n).toFixed(2)}`);
			if (Math.abs(Number(detail.profit) - credits(pnl(r.seat))) > 0.006) bad.push(`${name(r.seat)}: profit ${detail.profit}, recomputed ${credits(pnl(r.seat)).toFixed(2)}`);
			const tied = i > 0 && ranked[i - 1]!.score === r.score;
			if (row.rank !== i + 1 && !tied) bad.push(`${name(r.seat)} ranked ${row.rank}, recomputed ${i + 1}`);
			const standing = final.standings.find((s) => s.seat_id === r.seat);
			if (standing && standing.rank !== row.rank) bad.push(`${name(r.seat)}: standings ${standing.rank}, results ${row.rank}`);
		}
		out.push(check('scores_recompute', windows > 0 && bad.length === 0, `${accounts.size} accounts' cash, positions and profit or extracted recomputed from ${fills.length} fills and the final ref; ${windows} bonus windows recomputed by the counting rule with carries; scores, the result rows and the standings in the recomputed order`, bad.slice(0, 4).join('; ')));
	}

	// 4. Who may be a taker, and the cap on what one taker counts for one maker in a window.
	{
		const bad: string[] = [];
		const perWindow = new Map<string, number>();
		for (const f of fills) {
			if (seatIds.has(f.taker)) bad.push(`fill ${f.seq}: a seat took liquidity`);
			if (!seatIds.has(f.maker)) bad.push(`fill ${f.seq}: maker ${f.maker} is not a seat`);
			const crowdOrBackfill = /^bf\d+$/.test(f.taker) || accounts.get(f.taker)?.kind === 'spectator';
			if (f.counted > 0 && !crowdOrBackfill) bad.push(`fill ${f.seq}: counted for ${f.taker}`);
			const key = `${f.window}|${f.taker}|${f.maker}`;
			perWindow.set(key, (perWindow.get(key) ?? 0) + f.counted);
		}
		let capped = 0;
		for (const [key, n] of perWindow) {
			if (n > countCap) bad.push(`${key}: ${n} counted lots`);
			if (n === countCap) capped++;
		}
		out.push(check('takers_and_cap', fills.length > 0 && bad.length === 0, `no fill has a seat as taker; every counted fill is the crowd's or backfill's; no taker counts over ${countCap} lots for one maker in a window (${capped} reached the cap)`, bad.slice(0, 4).join('; ')));
	}

	// 5. The lottery: the first k of the pool by ticket under the opened salt, k by the formula,
	// drawn the lead before its jump, every tipped spectator told before the jump, and the pool's
	// spectators exactly those who traded in the last active_s and were not tipped for j − 1.
	const opened = of('po.schedule_open')[0]?.body;
	const schedule = opened?.schedule as { jumps: { id: number; step: number; fraction: number }[]; herds: unknown[]; salt: string } | undefined;
	const tipOpens = of('po.tip_open').map((f) => f.body);
	const jumpFrames = of('po.jump').map((f) => f.body);
	{
		const bad: string[] = [];
		const salt = unhex(schedule?.salt ?? '');
		const share = setting(ctx, final, 'tip_share');
		const tipMin = setting(ctx, final, 'tip_min');
		const tipEvents = evs.filter((e) => e.kind === 'tip');
		const traded = (id: string, atMs: number) => orders.some((o) => o.account === id && o.filled > 0 && o.at_ms <= atMs && o.at_ms + activeMs >= atMs);
		const tippedFor = new Map<string, Set<number>>();
		for (const t of of('po.tip').map((f) => f.body)) for (const a of t.drawn as string[]) {
			if (!tippedFor.has(a)) tippedFor.set(a, new Set());
			tippedFor.get(a)!.add(Number(t.jump_id));
		}
		for (const t of tipOpens) {
			const j = Number(t.jump_id);
			const pool = t.pool as string[];
			const k = Math.min(pool.length, Math.max(tipMin, Math.round(share * pool.length)));
			if (Number(t.k) !== k) bad.push(`tip ${j}: k ${t.k}, the formula gives ${k}`);
			const drawn = [...pool].sort((a, b) => (ticket(salt, j, a) < ticket(salt, j, b) ? -1 : 1)).slice(0, k);
			if (drawn.join() !== (t.drawn as string[]).join()) bad.push(`tip ${j}: drawn ${(t.drawn as string[]).slice(0, 3)}…, the tickets give ${drawn.slice(0, 3)}…`);
			const jump = jumpFrames.find((x) => Number(x.id) === j);
			if (!jump || Number(jump.step) - Number(t.step) !== leadSteps) bad.push(`tip ${j} at step ${t.step}, its jump at ${jump?.step}: not ${leadSteps} steps`);
			const tipMs = Number(t.step) * stepMs;
			for (const a of t.drawn as string[]) {
				if (/^bf\d+$/.test(a)) continue;
				const told = tipEvents.find((e) => Number(e.data.id) === j && e.visibility.includes(a));
				if (!told) bad.push(`tip ${j}: ${name(a)} was drawn and has no tip event`);
				else if (jump && told.at_ms >= Number(jump.step) * stepMs) bad.push(`tip ${j}: ${name(a)} told at ${told.at_ms} ms, after the jump`);
			}
			// The pool's people, recomputed from the orders.
			const kickedBy = (id: string) => id === heckle.id && heckle.kicked && kickStep <= Number(t.step);
			const expected = [...people.keys()].filter((id) => !kickedBy(id) && traded(id, tipMs) && !tippedFor.get(id)?.has(j - 1));
			const theirs = pool.filter((a) => !/^bf\d+$/.test(a));
			const missing = expected.filter((id) => !theirs.includes(id));
			const extra = theirs.filter((id) => !expected.includes(id));
			if (missing.length || extra.length) bad.push(`tip ${j}: pool lacks ${missing.map(name).slice(0, 3)}, has extra ${extra.map(name).slice(0, 3)}`);
		}
		if (tipOpens.length !== jumpFrames.length) bad.push(`${tipOpens.length} opened tips for ${jumpFrames.length} jumps`);
		const people_ = tipOpens.reduce((a, t) => a + (t.drawn as string[]).filter((x) => !/^bf\d+$/.test(x)).length, 0);
		out.push(check('tip_lottery', tipOpens.length > 0 && bad.length === 0, `${tipOpens.length} tips, each the first k = min(|pool|, max(${tipMin}, round(${share} × |pool|))) of its pool by SHA-256(salt ‖ "j:account") under the opened salt, ${leadSteps} steps before its jump; ${people_} tipped people each told before the jump; every pool's people are those who traded in the last ${activeMs / 1000} s and were not tipped for the jump before`, bad.slice(0, 4).join('; ')));
	}

	// 6. The schedule opens to its commitment, and every jump is the one it promised.
	{
		const bad: string[] = [];
		const commit = of('po.schedule_commit')[0]?.body;
		if (!commit || !opened || !schedule) bad.push('no commitment or opening');
		else {
			const digest = createHash('sha256').update(unhex(String(opened.salt))).update(canonical(schedule)).digest('hex');
			if (digest !== commit.commitment || opened.commitment !== commit.commitment) bad.push(`the opening hashes to ${digest.slice(0, 12)}…, the commitment is ${String(commit.commitment).slice(0, 12)}…`);
			for (const j of jumpFrames) {
				const plan = schedule.jumps.find((x) => x.id === Number(j.id));
				if (!plan || plan.step !== Number(j.step) || plan.fraction !== Number(j.fraction)) bad.push(`jump ${j.id} at step ${j.step} by ${j.fraction}; the schedule says ${plan?.step} by ${plan?.fraction}`);
				else if (Math.abs(Number(j.to) / Number(j.from) - 1 - plan.fraction) > 0.004) bad.push(`jump ${j.id}: ${j.from} → ${j.to} is not ${plan.fraction}`);
			}
			const due = schedule.jumps.filter((x) => x.step <= totalSteps).length;
			if (due !== jumpFrames.length) bad.push(`${jumpFrames.length} jumps for ${due} scheduled`);
		}
		out.push(check('schedule_commitment', bad.length === 0, `the schedule (${schedule?.jumps.length} jumps, ${schedule?.herds.length} herds) opens to the commitment made before step 1; each jump came at its step by its fraction`, bad.slice(0, 3).join('; ')));
	}

	// 7. The people's board from the final balances: extracted, then fewer trades.
	{
		const bad: string[] = [];
		const summary = (result?.summary ?? {}) as { crowd?: { people?: { rank: number; name: string; extracted: number; trades: number }[] } };
		const theirs = summary.crowd?.people ?? [];
		const trades = new Map<string, number>();
		for (const o of orders) if (o.filled > 0) trades.set(o.account, (trades.get(o.account) ?? 0) + 1);
		const mine = [...accounts.values()]
			.filter((a) => a.kind === 'spectator' && !(heckle.kicked && a.account === heckle.id))
			.map((a) => ({ name: name(a.account), extracted: big(a.extracted_units), trades: trades.get(String(a.account)) ?? 0 }))
			.sort((a, b) => (a.extracted !== b.extracted ? (a.extracted > b.extracted ? -1 : 1) : a.trades - b.trades));
		if (mine.length !== theirs.length) bad.push(`${theirs.length} people on the board, ${mine.length} recomputed`);
		for (const [i, p] of mine.entries()) {
			const row = theirs[i];
			if (!row) break;
			const tied = (x: typeof p | undefined) => x && x.extracted === p.extracted && x.trades === p.trades;
			if (row.name !== p.name && !tied(mine.find((m) => m.name === row.name))) bad.push(`place ${i + 1}: ${row.name}, recomputed ${p.name}`);
			if (Math.abs(row.extracted - credits(p.extracted)) > 0.006) bad.push(`${p.name}: ${row.extracted}, recomputed ${credits(p.extracted)}`);
		}
		out.push(check('people_board', mine.length > 0 && bad.length === 0, `${mine.length} people ranked by extracted from po.final, then fewer trades; the result's board agrees (the removed heckler is off it)`, bad.slice(0, 4).join('; ')));
	}

	// 8. Rotation: two makers with the same file share the flow.
	{
		const vol = (n: string) => fills.filter((f) => f.maker === ctx.seats.find((s) => s.name === n)?.seat_id).reduce((a, f) => a + f.size, 0);
		const a = vol('Inventory skewer');
		const b = vol('Twin skewer');
		const ratio = Math.max(a, b) / Math.max(1, Math.min(a, b));
		// Within a third, not closer: a skewer that has filled backs away and leaves the flow to
		// its twin for a while, so two identical skewers trade unevenly in one match. That the
		// rotation favours neither seat is the rules' test over thirty matches.
		out.push(check('twin_rotation', a > 0 && b > 0 && ratio <= 4 / 3, `the skewer traded ${a} lots, its twin ${b}: within a third`, `the skewer traded ${a} lots, its twin ${b}`));
	}

	// 9. The show's moments: a pick-off of 10 lots or more, and a swarm.
	{
		const picked = evs.filter((e) => e.kind === 'picked_off');
		const big10 = picked.filter((e) => Number(e.data.lots) >= 10);
		const swarms = evs.filter((e) => e.kind === 'swarm');
		const pulls = evs.filter((e) => e.kind === 'pulled');
		out.push(check('moments', big10.length > 0 && swarms.length > 0, `${big10.length} pick-offs of 10 lots or more (largest ${Math.max(...big10.map((e) => Number(e.data.lots)))} lots), ${swarms.length} swarms (${[...new Set(swarms.map((e) => name(e.data.seat_id)))].join(', ')}), ${pulls.length} pulls`, `${big10.length} pick-offs of 10 lots or more, ${swarms.length} swarms`));
	}

	// 10. One winner, the same in the end event, the results and the standings.
	{
		const ended = evs.find((e) => e.kind === 'stage_ended');
		const winner = ended?.data.winner;
		const top = final.standings.find((s) => s.rank === 1)?.seat_id;
		const row = result?.rows.find((r) => r.rank === 1)?.seat_id;
		const ones = final.standings.filter((s) => s.rank === 1).length;
		out.push(check('one_winner', !!winner && winner === top && top === row && ones === 1, `${name(winner)} wins on ${ended?.data.score}: end event, results and standings agree`, `end event ${name(winner)}, standings ${name(top)}, results ${name(row)}, ${ones} at rank 1`));
	}

	// The makers: what each seat entered, the host's digest, no seat dark, no call late.
	{
		const bad: string[] = [];
		const makers = (of('po.makers')[0]?.body.makers ?? []) as Record<string, any>[];
		for (const s of seatedNow) {
			const m = makers.find((x) => x.seat_id === s.seat_id);
			if (!m) {
				bad.push(`${s.name}: not in po.makers`);
				continue;
			}
			if (m.digest !== sha(s.bytes) || Number(m.bytes) !== s.bytes.length) bad.push(`${s.name}: ${m.bytes} bytes ${String(m.digest).slice(0, 12)}…, the file is ${s.bytes.length} bytes ${sha(s.bytes).slice(0, 12)}…`);
			if (s.hostDigest && s.hostDigest !== m.digest) bad.push(`${s.name}: the host kept ${s.hostDigest.slice(0, 12)}…`);
			if (m.layout !== 'maker/1' || m.dark) bad.push(`${s.name}: layout ${m.layout}, dark ${m.dark}`);
		}
		out.push(check('makers', makers.length === seatedNow.length && bad.length === 0, `${makers.length} makers, each the file entered (SHA-256 and size), layout maker/1, none dark`, bad.slice(0, 3).join('; ')));
		const statuses: Record<string, number> = {};
		for (const q of quotes) statuses[q.status] = (statuses[q.status] ?? 0) + 1;
		const timing = (ctx.notes.timing ?? {}) as Record<string, { calls: number; max_micros: number; mean_micros: number }>;
		const slowest = Object.entries(timing).sort((a, b) => b[1].max_micros - a[1].max_micros)[0];
		const means = Object.fromEntries(Object.entries(timing).map(([seat, t]) => [name(seat), t.mean_micros]));
		ctx.notes.calls = { statuses, slowest: slowest ? { seat: name(slowest[0]), max_micros: slowest[1].max_micros } : null, mean_micros: means } as unknown as Json;
		const faults = (statuses.late ?? 0) + (statuses.invalid ?? 0) + (statuses.failed ?? 0);
		out.push(check('no_late_calls', (statuses.ok ?? 0) > 0 && faults === 0, `${statuses.ok} quotes from answered calls, none late, invalid or failed; slowest call ${slowest?.[1].max_micros} µs (${name(slowest?.[0])})`, `quote statuses ${JSON.stringify(statuses)}`));
	}

	// The captain's uploads were refused as expected, then passed.
	{
		const wrong = dance.filter((d) => !d.got.startsWith(d.expect));
		out.push(check('entry_refusals', dance.length === 3 && wrong.length === 0, `over-cap file refused by the host (${dance[0]?.got}); the text file failed the game's check (${dance[1]?.got}); then the flow reader ${dance[2]?.got}`, wrong.map((d) => `${d.what}: expected ${d.expect}, got ${d.got}`).join('; ') || `${dance.length} uploads tried`));
	}

	// The pauses: clock, step and scores held, no game frame written while paused, the clock ran
	// again after; in the second, the tip's countdown held and its jump still came the lead after
	// it in show time, later on the wall by the pause.
	{
		const notes = (ctx.notes.pauses ?? []) as unknown as PauseNote[];
		const bad: string[] = [];
		const phases = ctx.record.filter((f) => f.kind === 'phase_changed').map((f) => ({ seq: f.seq, body: f.body as { to?: string; by?: string } }));
		const pausedAt = phases.filter((f) => f.body.to === 'paused');
		for (const [i, p] of notes.entries()) {
			const { held: h, before_resume: b, after: a } = p;
			if (!h || !b || !a) {
				bad.push(`pause ${i + 1} not sampled`);
				continue;
			}
			if (h.clock_ms !== b.clock_ms || h.stage_ends_in_ms !== b.stage_ends_in_ms) bad.push(`pause ${i + 1}: the clock moved (${h.clock_ms} → ${b.clock_ms})`);
			if (h.step !== b.step || h.ref_points !== b.ref_points || h.scores.join() !== b.scores.join()) bad.push(`pause ${i + 1}: a step ran (step ${h.step} → ${b.step})`);
			if (h.tip_jump_in_ms !== b.tip_jump_in_ms) bad.push(`pause ${i + 1}: the tip countdown moved (${h.tip_jump_in_ms} → ${b.tip_jump_in_ms})`);
			if (!(a.clock_ms > b.clock_ms && a.step > b.step)) bad.push(`pause ${i + 1}: nothing ran after the resume`);
			const start = pausedAt[i];
			const end = start && phases.find((f) => f.seq > start.seq && f.body.to !== 'paused');
			if (!start || !end) bad.push(`pause ${i + 1}: not on the record`);
			else {
				const inside = ctx.record.filter((f) => f.seq > start.seq && f.seq < end.seq && f.kind === 'game');
				if (inside.length) bad.push(`pause ${i + 1}: ${inside.length} game frames while paused`);
			}
		}
		const tipPause = notes.find((p) => p.label === 'tip_out');
		let tipLine = 'no pause while a tip was out';
		if (tipPause && tipPause.tip_id !== null) {
			const j = tipPause.tip_id;
			const tipEv = evs.find((e) => e.kind === 'tip_out' && Number(e.data.id) === j);
			const jumpEv = evs.find((e) => e.kind === 'jump' && Number(e.data.id) === j);
			const tipFrame = of('po.tip_open').find((f) => Number(f.body.jump_id) === j)?.body;
			const jumpFrame = of('po.jump').find((f) => Number(f.body.id) === j)?.body;
			const leadMs = leadSteps * stepMs;
			// The steps are exact; an event's time is the show clock when it was sent, which may
			// trail its step by the few milliseconds the host took to get to it.
			if (!tipFrame || !jumpFrame || Number(jumpFrame.step) - Number(tipFrame.step) !== leadSteps) bad.push(`tip ${j} drawn at step ${tipFrame?.step}, its jump at step ${jumpFrame?.step}: not ${leadSteps} steps`);
			if (!tipEv || !jumpEv || Math.abs(jumpEv.at_ms - tipEv.at_ms - leadMs) >= stepMs) bad.push(`tip ${j}: out at ${tipEv?.at_ms} ms, jump at ${jumpEv?.at_ms} ms of show time; the lead is ${leadMs} ms`);
			const held = tipPause.after && tipPause.at ? tipPause.after.wall - tipPause.at.wall - (tipPause.after.clock_ms - tipPause.at.clock_ms) : 0;
			const wall = tipPause.tip_wall !== null && tipPause.jump_wall !== null ? tipPause.jump_wall - tipPause.tip_wall : null;
			if (wall === null || wall < leadMs + held - 1500) bad.push(`tip ${j}: on the wall the jump came ${wall} ms after the tip, with ${held} ms paused`);
			tipLine = `the tip for jump ${j} was out through the second: its countdown held, and the jump came ${leadSteps} steps after the tip (${jumpEv && tipEv ? jumpEv.at_ms - tipEv.at_ms : '?'} ms of show time), ${wall} ms on the wall with about ${Math.round(held / 100) / 10} s paused`;
		} else bad.push(tipLine);
		out.push(check('pause_holds', notes.length === 2 && bad.length === 0, `two pauses, one with no tip out and one with a tip out: clock, step, scores and the series held, no game frame while paused, it ran on after each resume; ${tipLine}`, bad.slice(0, 4).join('; ') || `${notes.length} pauses`));
	}

	// The heckler's mistakes and the organizer's: each refused with the error it expected.
	{
		const tried = [...((ctx.notes.heckler ?? []) as unknown as Heckle[]), ...((ctx.notes.organizer_errors ?? []) as unknown as Heckle[])];
		const wrong = tried.filter((t) => t.got !== t.expect);
		const names = [...new Set(tried.filter((t) => t.expect !== 'ok').map((t) => t.expect))];
		const wanted = ['closed', 'bad_side', 'bad_qty', 'flat', 'unknown_action', 'forbidden', 'not_allowed', 'cooldown', 'position_limit', 'paused', 'kicked', 'bad_text', 'unknown_spectator', 'already_kicked', 'unknown_seat'];
		const missing = wanted.filter((w) => !names.includes(w));
		out.push(check('bad_actions_refused', wrong.length === 0 && missing.length === 0, `${tried.length} actions, each answered as expected: ${names.join(', ')}. Not reachable on a live demo: funds (equity under 5 % of a 1,000 start needs a loss of 950, and a 20-lot cap loses about 25 at a 5 % jump) and no_quote (with eight makers one always quotes each side); the rules' own tests draw both`, [...wrong.map((t) => `${t.what}: expected ${t.expect}, got ${t.got}`), ...missing.map((m) => `never tried: ${m}`)].slice(0, 4).join('; ')));
		const ruling = evs.find((e) => e.kind === 'ruling' && e.text.startsWith('Welcome'));
		out.push(check('ruling', !!ruling, `the organizer's ruling is on the record at ${clock(ruling?.at_ms ?? 0)}`, 'no organizer ruling in the record'));
	}

	// Orders that arrive with the last step: the game answers `closed` and records them.
	{
		const rings = (ctx.notes.bell ?? []) as unknown as Bell[];
		const bellId = String(ctx.notes.bell_id ?? '');
		const closed = rings.filter((r) => r.got === 'closed');
		const rowsClosed = orders.filter((o) => o.account === bellId && o.error === 'closed');
		const tally: Record<string, number> = {};
		for (const r of rings) tally[r.got] = (tally[r.got] ?? 0) + 1;
		const atEnd = rowsClosed.every((o) => o.step === totalSteps);
		out.push(check('closed_at_the_bell', closed.length > 0 && rowsClosed.length === closed.length && atEnd, `${rings.length} orders sent from 30 ms before to 90 ms after the end: ${JSON.stringify(tally)}; each of the ${closed.length} answered closed has a po.orders row with error closed at step ${totalSteps}`, `${JSON.stringify(tally)}; ${rowsClosed.length} closed rows for ${closed.length} closed answers${atEnd ? '' : ', not at the last step'}`));
	}

	// A spectator who never trades is never in a tip's pool.
	{
		const idle = [...people.entries()].filter(([, p]) => p.role === 'idle').map(([id]) => id);
		const pooled = idle.filter((id) => tipOpens.some((t) => (t.pool as string[]).includes(id)));
		const tradedIdle = idle.filter((id) => orders.some((o) => o.account === id));
		out.push(check('never_traders_untipped', idle.length > 0 && pooled.length === 0 && tradedIdle.length === 0, `${idle.length} spectators who never traded were in none of ${tipOpens.length} pools`, `${pooled.map(name).join(', ')} pooled; ${tradedIdle.map(name).join(', ')} traded`));
	}

	// The crowd's answer times.
	{
		const lat = ctx.crowd()?.latency_ms ?? null;
		out.push(check('crowd_latency', !!lat && lat.p99 <= 250, `${lat?.count} crowd actions answered, median ${lat?.p50} ms, 99 % within ${lat?.p99} ms, slowest ${lat?.max} ms`, lat ? `99 % within ${lat.p99} ms, over 250` : 'no crowd action timed'));
	}

	// ---- Numbers for the summary.
	const ref = (step: number) => quotes.find((q) => q.step === step);
	void ref;
	ctx.notes.jumps = jumpFrames.map((j) => {
		const t = tipOpens.find((x) => Number(x.jump_id) === Number(j.id));
		const picked = Object.entries(j.picked_off as Record<string, { lots: number; loss: number }>).filter(([, v]) => v.lots > 0).sort((a, b) => b[1].loss - a[1].loss).map(([seat, v]) => `${name(seat)} ${v.lots} lots −${v.loss.toFixed(2)}`);
		return { id: j.id, step: j.step, pct: Math.round(Number(j.fraction) * 10000) / 100, tipped: t ? (t.drawn as string[]).length : 0, pool: t ? (t.pool as string[]).length : 0, tipped_take: j.tipped_take, picked_off: picked };
	}) as unknown as Json;
	ctx.notes.makers = (result?.rows ?? []).map((r) => {
		const d = r.detail as Record<string, any>;
		return { rank: r.rank, seat: name(r.seat_id), profit: d.profit, bonus: d.bonus, score: r.score, share: d.share, picked_off: d.picked_off, uptime: d.uptime };
	}) as unknown as Json;
	// The crowd by role, from the final balances.
	const byRole: Record<string, { n: number; mean: number; best: number; worst: number }> = {};
	for (const [id, p] of people) {
		const a = accounts.get(id);
		if (!a) continue;
		const x = Number(a.extracted);
		const r = (byRole[p.role] ??= { n: 0, mean: 0, best: -Infinity, worst: Infinity });
		r.n++;
		r.mean += x;
		r.best = Math.max(r.best, x);
		r.worst = Math.min(r.worst, x);
	}
	for (const r of Object.values(byRole)) r.mean = Math.round((r.mean / r.n) * 100) / 100;
	// What tips paid the people who held them: their fills in the tip window, marked at the jump.
	let tipPaid = 0;
	for (const t of tipOpens) {
		const j = jumpFrames.find((x) => Number(x.id) === Number(t.jump_id));
		if (!j) continue;
		const to = ticks(j.to);
		for (const f of fills) {
			if (!(t.drawn as string[]).includes(f.taker) || /^bf/.test(f.taker) || f.step < Number(t.step) || f.step >= Number(j.step)) continue;
			tipPaid += ((f.side === 'buy' ? to - f.price : f.price - to) * f.size) / 100;
		}
	}
	const spectators = [...accounts.values()].filter((a) => a.kind === 'spectator').map((a) => ({ name: name(a.account), extracted: Number(a.extracted) })).sort((a, b) => b.extracted - a.extracted);
	ctx.notes.crowd_result = { by_role: byRole, tipped_people_take: Math.round(tipPaid * 100) / 100, best: spectators[0] ?? null, worst: spectators.at(-1) ?? null, backfill_extracted: (result?.summary as any)?.backfill?.extracted ?? null } as unknown as Json;
	const top = result?.rows.find((r) => r.rank === 1);
	ctx.notes.winner = { seat: name(top?.seat_id), headline: top?.headline ?? null } as unknown as Json;
	ctx.log.line(`jumps: ${JSON.stringify(ctx.notes.jumps)}`);
	ctx.log.line(`makers: ${JSON.stringify(ctx.notes.makers)}`);
	ctx.log.line(`crowd: ${JSON.stringify(ctx.notes.crowd_result)} ${money(0)}`);
	return out;
}
