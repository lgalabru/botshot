// The Squeeze (docs/games/the-squeeze.md): every team enters a ladder of seven model files, one
// per ring, each under half the size of the last. All seats trade one market; each ring the
// bottom of the board is cut and the cap halves. A team may drop to its next rung early for ×1.5
// on what it makes after. The crowd bets on who is cut next. No language model is called.
//
// The field: the six house ladders the organizer seats, and two teams that join with the code
// and upload ladders made from the house files in the repository. `captain` enters the `full`
// files without its ring 4 model, so ring 4 runs its ring 5 file; before the lock it uploads a
// file too large for its slot and a file that is not a model, expects each refusal and fixes
// both; during the match its captain drops by hand when clear of the line. `gambler` enters the
// `trend` files and always drops. Twenty spectators bet in each open window, one of them on the
// lowest score every ring; a heckler sends bad actions on purpose and expects the game's errors.
// The organizer posts a ruling, then pauses in the middle of ring 3 and resumes.
//
// The checks recompute from the record rather than taking the game's word: every rung's size and
// digest, every ring score from its equities, every cut from the recomputed scores, the pool from
// the crowd's frames. Then a second match runs on the same server with the same seed and
// entries, the first run's hand drops sent as `drop { at_step }` at the start of their ring and
// its bets replayed; its ring, cut, action and fill frames and its standings must equal the first
// run's byte for byte. The second run has no pause: the pause holds the show clock and no step
// runs while it lasts, so a match with one and a match without must be the same match.

import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { Api, ApiFailure } from '../api.ts';
import type { Json, MatchAdminView, ModuleEntry, Settings } from '../contract.ts';
import { Feed } from '../feed.ts';
import { verifyRecord } from '../record.ts';
import type { ActionBody, CheckResult, Ctx, Puppet, PuppetCtx, Scenario, SpectatorView } from '../scenario.ts';
import { REPO } from '../server.ts';

const RINGS = 7;
const cap = (ring: number) => 131072 >> (ring - 1);
const HOUSE_DIR = join(REPO, 'crates/botshot-games/src/the_squeeze/house');

/** The house seats and the ladder each runs, in the order the organizer seats them. */
const HOUSES: { id: string; label: string; ladder: string }[] = [
	{ id: 'trend_rider', label: 'Trend rider', ladder: 'trend' },
	{ id: 'echo_fader', label: 'Echo fader', ladder: 'echo' },
	{ id: 'whisper_reader', label: 'Whisper reader', ladder: 'whisper' },
	{ id: 'full_stack', label: 'Full stack', ladder: 'full' },
	{ id: 'early_dropper', label: 'Early dropper', ladder: 'full' },
	{ id: 'scalper', label: 'Scalper', ladder: 'scalper' }
];

/** A team that uploads its ladder: which house files go in which slots, and its options. */
interface Team {
	name: string;
	ladder: string;
	slots: number[];
	options: Record<string, string | number>;
}

const CAPTAIN: Team = { name: 'Captain', ladder: 'full', slots: [1, 2, 3, 5, 6, 7], options: { auto_drop: 'never' } };
const GAMBLER: Team = { name: 'Gambler', ladder: 'trend', slots: [1, 2, 3, 4, 5, 6, 7], options: { auto_drop: 'always' } };

/** Seats in the order they are filled: the two teams join first, so they are s1 and s2. */
type Slot = { team: Team } | { house: (typeof HOUSES)[number]; name: string };

function roster(n: number): Slot[] {
	const out: Slot[] = [{ team: CAPTAIN }, { team: GAMBLER }];
	for (let i = 0; out.length < n; i++) {
		const house = HOUSES[i % HOUSES.length]!;
		const round = Math.floor(i / HOUSES.length);
		out.push({ house, name: round === 0 ? house.label : `${house.label} ${round + 1}` });
	}
	return out.slice(0, n);
}

const houseFile = (ladder: string, ring: number) => new Uint8Array(readFileSync(join(HOUSE_DIR, ladder, `r${ring}.onnx`)));
const sha = (bytes: Uint8Array | string) => createHash('sha256').update(bytes).digest('hex');

// ---- The live document, as far as the harness reads it ------------------------------------------

interface SeatPub {
	seat_id: string;
	name: string;
	zone: string;
	rank: number;
	rung: number;
	rung_bytes: number;
	dropped: { at_ms: number; by: string } | null;
	score: number;
	margin: number | null;
	cut_ring: number | null;
}

interface Pub {
	clock: { phase: string; ends_in_ms: number | null; stage_ends_in_ms: number | null };
	ring: number;
	step: number;
	steps_per_ring: number;
	cut: { count: number; survivors: number; line: number | null };
	drop: { open: boolean; mult: number };
	market: { mark: number };
	seats: SeatPub[];
	crowd: { ring: number; open: boolean; pool: number; carried: number; stakes: Record<string, number>; bettors: number };
}

interface SeatMine {
	ladder: { ring: number; slot: string; bytes: number; digest: string; resolved: string }[];
}

interface SpectatorMine {
	spectator_id: string;
	balance: number;
	won: number;
}

const pubOf = (doc: { public: Json } | null | undefined) => (doc?.public ?? null) as Pub | null;

// ---- Run state the checks read ------------------------------------------------------------------

/** Per spectator: the ring it last decided in. */
const decided = new Map<string, number>();
/** Spectator id → name, as the crowd saw itself; the replay joins spectators by these names. */
const spectatorNames = new Map<string, string>();
/** The spectator who bets on the lowest score as soon as each window opens. */
const OBVIOUS = 'Ada';

interface Upload {
	seat: number;
	slot: string;
	what: string;
	expect: string;
	got: string;
}

/** What each joined team uploaded last into each slot, for the digest checks and the replay. */
const uploads = new Map<string, Map<string, Uint8Array>>();

function crowdAct(view: SpectatorView): ActionBody[] {
	spectatorNames.set(view.spectator_id, view.name);
	const pub = pubOf(view.doc);
	const mine = view.mine as SpectatorMine | null;
	if (!pub || !mine || pub.clock.phase !== 'ring' || !pub.crowd.open || pub.cut.count === 0) return [];
	if (decided.get(view.spectator_id) === pub.ring) return [];
	decided.set(view.spectator_id, pub.ring);
	const live = pub.seats.filter((s) => s.zone !== 'out' && s.zone !== 'winner').sort((a, b) => a.score - b.score);
	if (live.length < 2) return [];
	if (view.name === OBVIOUS) {
		const stake = Math.min(50, mine.balance);
		return stake > 0 ? [{ type: 'bet_cut', seat_id: live[0]!.seat_id, stake }] : [];
	}
	if (view.rng.next() >= 0.5) return [];
	const seat = view.rng.pick(live.slice(0, 2));
	const stake = view.rng.int(10, 60);
	return stake <= mine.balance ? [{ type: 'bet_cut', seat_id: seat.seat_id, stake }] : [];
}

// ---- Reading the record -------------------------------------------------------------------------

interface Frame {
	seq: number;
	kind: string;
	body: Record<string, any>;
}

type RecordFrame = { seq: number; kind: string; visibility: string; body: Json };

function gameFrames(record: RecordFrame[]): Frame[] {
	const out: Frame[] = [];
	for (const f of record) {
		if (f.kind !== 'game') continue;
		const body = f.body as { kind?: string; body?: Record<string, unknown> };
		if (typeof body?.kind !== 'string') continue;
		out.push({ seq: f.seq, kind: body.kind, body: (body.body ?? {}) as Record<string, any> });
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
}

function events(frames: Frame[]): Ev[] {
	return frames
		.filter((f) => f.kind === 'doc_event')
		.map((f) => {
			const e = f.body.event as Record<string, any>;
			return { seq: f.seq, at_ms: Number(e.at_ms), kind: String(e.kind), text: String(e.text), seat_id: e.seat_id ?? null, data: e.data ?? {} };
		});
}

const U = 100_000_000n;
const big = (v: unknown) => BigInt(String(v));
/** Floor division, as Rust's `div_euclid` with a positive divisor. */
const floorDiv = (a: bigint, b: bigint) => (a >= 0n ? a / b : -((-a + b - 1n) / b));
const credits = (units: bigint) => Number(units) / 1e8;
const fmt = (units: bigint) => {
	const c = Math.round(credits(units));
	return `${c >= 0 ? '+' : '−'}${Math.abs(c).toLocaleString('en-US')}`;
};

const pass = (name: string, message: string): CheckResult => ({ name, status: 'pass', message });
const fail = (name: string, message: string): CheckResult => ({ name, status: 'fail', message });
const check = (name: string, ok: boolean, good: string, bad: string): CheckResult => (ok ? pass(name, good) : fail(name, bad));
const clock = (ms: number) => `${Math.floor(ms / 60_000)}:${String(Math.floor((ms % 60_000) / 1000)).padStart(2, '0')}`;

function setting(ctx: Ctx, final: MatchAdminView | null, key: string, fallback: number): number {
	const v = (final?.settings as Settings | undefined)?.[key] ?? ctx.settings[key];
	return v === undefined || v === null || v === '' ? fallback : Number(v);
}

/** `ceil(share × steps)`, as the game rounds a share of a ring. */
const shareOf = (share: number, steps: number) => Math.max(0, Math.ceil(share * steps - 1e-9));

// ---- Seating, shared by the match and its replay ------------------------------------------------

interface Seated {
	seat_id: string;
	name: string;
	token: string | null;
	how: 'joined' | 'house';
	summary: string;
	note: string | null;
}

/** Uploads a team's ladder. With `dance`, the captain first sends a file too large for its slot
 *  and a file that is not a model, expects each refusal, then fixes both. */
async function uploadLadder(api: Api, token: string, team: Team, dance: Upload[] | null, seatIndex: number): Promise<ModuleEntry> {
	await api.putMyModuleEntry(token, { kind: 'module', options: team.options });
	const files = new Map<string, Uint8Array>();
	let entry: ModuleEntry | null = null;
	const put = async (slot: string, name: string, bytes: Uint8Array) => {
		entry = await api.putMyEntryFile(token, slot, name, bytes);
		files.set(slot, bytes);
		return entry;
	};
	for (const k of team.slots) {
		if (dance && (k === 3 || k === 6)) continue;
		await put(`r${k}`, `${team.ladder}_r${k}.onnx`, houseFile(team.ladder, k));
	}
	if (dance) {
		// Ring 5's model in ring 6's slot: 7 KiB against a 4 KiB cap. The host refuses the upload
		// itself, before the game's own over_cap check could see it.
		let got = 'accepted';
		try {
			await api.putMyEntryFile(token, 'r6', 'full_r5.onnx', houseFile('full', 5));
		} catch (error) {
			got = error instanceof ApiFailure ? `${error.status} ${error.code}` : String(error);
		}
		dance.push({ seat: seatIndex, slot: 'r6', what: "ring 5's model in ring 6's slot", expect: '413 too_large', got });
		// A text file in ring 3's slot: the host takes it and the game's check names it.
		const text = new TextEncoder().encode('These are the captain notes, not weights.\n');
		const junk = await api.putMyEntryFile(token, 'r3', 'notes.onnx', text);
		const detail = junk.check.detail ?? '';
		dance.push({ seat: seatIndex, slot: 'r3', what: 'a text file in ring 3\'s slot', expect: 'failed r3: not_a_model', got: `${junk.check.status} ${/r3: [a-z_]+/.exec(detail)?.[0] ?? detail.slice(0, 60)}` });
		// Both fixed with the right files.
		await put('r3', 'full_r3.onnx', houseFile('full', 3));
		const fixed = await put('r6', 'full_r6.onnx', houseFile('full', 6));
		dance.push({ seat: seatIndex, slot: 'all', what: 'the ladder after both fixes', expect: 'passed', got: fixed.check.status });
	}
	return entry!;
}

async function seatRoster(api: Api, matchId: string, joinCode: string, n: number, dance: Upload[] | null, onEntry: (seat: string, entry: ModuleEntry) => void): Promise<Seated[]> {
	const out: Seated[] = [];
	for (const [i, slot] of roster(n).entries()) {
		if ('team' in slot) {
			const joined = await api.join(joinCode, slot.team.name);
			const entry = await uploadLadder(api, joined.token, slot.team, slot.team === CAPTAIN ? dance : null, i);
			onEntry(joined.seat_id, entry);
			out.push({ seat_id: joined.seat_id, name: slot.team.name, token: joined.token, how: 'joined', summary: entry.summary, note: entry.check.status });
		} else {
			const before = new Set((await api.adminMatch(matchId)).seats.map((s) => s.id));
			const view = await api.addSeat(matchId, { name: slot.name, kind: 'house', house_id: slot.house.id });
			const seat = view.seats.find((s) => !before.has(s.id))!;
			out.push({ seat_id: seat.id, name: slot.name, token: null, how: 'house', summary: `House: ${slot.house.label}`, note: null });
		}
	}
	return out;
}

/** The file each seat's slot holds, by seat id: uploads for the teams, the repository's for houses. */
function expectedFiles(n: number, seated: { seat_id: string }[]): Map<string, (slot: string) => Uint8Array | null> {
	const out = new Map<string, (slot: string) => Uint8Array | null>();
	for (const [i, slot] of roster(n).entries()) {
		const id = seated[i]?.seat_id;
		if (!id) continue;
		if ('team' in slot) out.set(id, (s) => uploads.get(id)?.get(s) ?? null);
		else out.set(id, (s) => houseFile(slot.house.ladder, Number(s.slice(1))));
	}
	return out;
}

// ---- Live roles ---------------------------------------------------------------------------------

/** What the organizer saw of the pause. */
interface PauseSample {
	clock_ms: number;
	stage_ends_in_ms: number | null;
	ring: number;
	step: number;
	mark_points: number;
	scores: number[];
	pool: number;
}

function pauseSample(doc: { clock_ms: number; public: Json; series: Record<string, Json[]> } | null): PauseSample | null {
	const pub = pubOf(doc);
	if (!doc || !pub) return null;
	return {
		clock_ms: doc.clock_ms,
		stage_ends_in_ms: pub.clock.stage_ends_in_ms,
		ring: pub.ring,
		step: pub.step,
		mark_points: (doc.series.mark ?? []).length,
		scores: pub.seats.map((s) => s.score),
		pool: pub.crowd.pool
	};
}

interface LedgerWatch {
	samples: number;
	bad: string[];
	odds: number;
}

async function organizer(p: PuppetCtx): Promise<void> {
	// Every organizer document: the exchange and crowd ledgers balance, and the odds the crowd is
	// shown come from a pool that is exactly the open stakes plus what carried.
	const watch: LedgerWatch = { samples: 0, bad: [], odds: 0 };
	p.ctx.notes.ledger_watch = watch as unknown as Json;
	p.feed.options.onMessage = (msg) => {
		if (msg.type !== 'doc' || !('admin' in msg) || msg.admin === undefined) return;
		const admin = p.feed.doc?.admin as { ledger?: Record<string, number | boolean>; crowd_ledger?: Record<string, number | boolean> } | null;
		const l = admin?.ledger;
		const c = admin?.crowd_ledger;
		if (!l || !c) return;
		watch.samples++;
		const at = p.feed.doc?.clock_ms;
		const bad = (text: string) => watch.bad.length < 6 && watch.bad.push(`at ${at} ms: ${text}`);
		if (l.ok !== true || Number(l.cash_sum) !== 0 || Number(l.positions_net) !== 0) bad(`exchange ledger cash ${l.cash_sum}, net ${l.positions_net}, ok ${l.ok}`);
		if (c.ok !== true || Number(c.balances) + Number(c.pools) + Number(c.house) !== Number(c.total)) bad(`crowd ${c.balances} + ${c.pools} + ${c.house} against ${c.total}`);
		const pub = pubOf(p.feed.doc);
		if (pub) {
			const staked = Object.values(pub.crowd.stakes).reduce((a, b) => a + b, 0);
			if (pub.crowd.pool !== staked + pub.crowd.carried) bad(`pool ${pub.crowd.pool} is not stakes ${staked} plus carry ${pub.crowd.carried}`);
			if (Object.values(pub.crowd.stakes).some((s) => s > pub.crowd.pool)) bad('a seat holds more stakes than the pool: odds under 1');
			if (staked > 0) watch.odds++;
		}
	};
	await p.ctx.untilPhase(['running'], 120_000);
	while (!p.ctx.done() && pubOf(p.feed.doc)?.clock.phase !== 'ring') await p.ctx.sleep(100);
	if (p.ctx.done()) return;
	p.ctx.notes.ruling = await p.act({ type: 'ruling', text: 'Welcome to The Squeeze: seven rings, the cap halves each one, one model left standing.' });
	// Pause in the middle of ring 3 (or the last ring a small field reaches).
	const target = 3;
	while (!p.ctx.done()) {
		const pub = pubOf(p.feed.doc);
		if (pub && pub.clock.phase === 'ring' && pub.ring >= target && pub.step >= pub.steps_per_ring * 0.45 && pub.step <= pub.steps_per_ring * 0.6) break;
		await p.ctx.sleep(50);
	}
	if (p.ctx.done() || p.feed.match?.phase !== 'running') return;
	const before = pauseSample(p.feed.doc);
	await p.ctx.api.action(p.ctx.matchId, 'pause');
	p.ctx.log.line(`organizer paused the stage in ring ${before?.ring} at step ${before?.step}`);
	// A publish already under way may land; after that nothing may move.
	await p.ctx.sleep(1500);
	const held = pauseSample(p.feed.doc);
	await p.ctx.sleep(5000);
	const beforeResume = pauseSample(p.feed.doc);
	await p.ctx.api.action(p.ctx.matchId, 'resume');
	p.ctx.log.line('organizer resumed the stage');
	await p.ctx.sleep(3000);
	const after = pauseSample(p.feed.doc);
	p.ctx.notes.pause = { at: before, held, before_resume: beforeResume, after_resume: after } as unknown as Json;
}

interface CaptainDrop {
	ring: number;
	sent_at_step: number;
	at_step: number;
	margin: number;
	result: string;
}

/** The captain drops by hand: once a ring, between 15 and 40 % of it, when 400 clear of the line,
 *  four steps ahead so the drop's step is fixed and the replay can send it. */
async function captain(p: PuppetCtx): Promise<void> {
	const sent: CaptainDrop[] = [];
	p.ctx.notes.captain_drops = sent as unknown as Json;
	const me = p.seat!.seat_id;
	const tried = new Set<number>();
	await p.ctx.untilPhase(['running'], 120_000);
	while (!p.ctx.done()) {
		await p.ctx.sleep(100);
		const pub = pubOf(p.feed.doc);
		const mine = p.feed.doc?.mine as SeatMine | null;
		if (!pub || pub.clock.phase !== 'ring' || pub.ring >= RINGS || tried.has(pub.ring) || !pub.drop.open) continue;
		const seat = pub.seats.find((s) => s.seat_id === me);
		if (!seat || seat.zone === 'out' || seat.dropped) continue;
		const share = pub.step / pub.steps_per_ring;
		if (share < 0.15 || share > 0.4 || seat.margin === null || seat.margin < 400) continue;
		// Its ring 4 slot is empty, so in ring 3 the next file is ring 5's, and in ring 4 there is
		// nothing smaller to drop to: it does not ask.
		const next = mine?.ladder.find((r) => r.ring === pub.ring + 1)?.resolved;
		const running = mine?.ladder.find((r) => r.ring === pub.ring)?.resolved;
		tried.add(pub.ring);
		if (next && running && next === running) {
			sent.push({ ring: pub.ring, sent_at_step: pub.step, at_step: 0, margin: seat.margin, result: 'skipped: no smaller rung' });
			continue;
		}
		const atStep = pub.step + 4;
		let result = 'ok';
		try {
			await p.act({ type: 'drop', at_step: atStep });
		} catch (error) {
			const message = error instanceof ApiFailure ? error.message : String(error);
			result = /: ([a-z_]+):/.exec(message)?.[1] ?? message;
		}
		sent.push({ ring: pub.ring, sent_at_step: pub.step, at_step: atStep, margin: seat.margin, result });
		p.ctx.log.line(`captain: drop in ring ${pub.ring} at step ${atStep} with margin ${Math.round(seat.margin)}: ${result}`);
	}
}

interface Heckle {
	what: string;
	expect: string;
	got: string;
}

async function heckler(p: PuppetCtx): Promise<void> {
	const tried: Heckle[] = [];
	p.ctx.notes.heckler = tried as unknown as Json;
	await p.ctx.untilPhase(['running'], 120_000);
	const joined = await p.ctx.api.joinCrowd(p.ctx.matchId, 'Heckler');
	const token = joined.token;
	const send = async (what: string, expect: string, action: ActionBody) => {
		let got = 'ok';
		try {
			await p.ctx.api.act(p.ctx.matchId, token, action);
		} catch (error) {
			const message = error instanceof ApiFailure ? error.message : String(error);
			got = /: ([a-z_]+):/.exec(message)?.[1] ?? message;
		}
		tried.push({ what, expect, got });
		p.ctx.log.line(`heckler: ${what}: expected ${expect}, got ${got}`);
		return got;
	};
	const until = async (pred: (pub: Pub) => boolean) => {
		while (!p.ctx.done()) {
			const pub = pubOf(p.feed.doc);
			if (pub && p.feed.match?.phase === 'running' && pred(pub)) return pub;
			await p.ctx.sleep(100);
		}
		return null;
	};
	const live = (pub: Pub) => pub.seats.find((s) => s.zone !== 'out')!.seat_id;
	let pub = await until((x) => x.clock.phase === 'ring' && x.crowd.open && x.cut.count > 0 && x.step < x.steps_per_ring * 0.3);
	if (!pub) return;
	await send('a drop with a spectator token', 'forbidden', { type: 'drop' });
	await send('a stake beyond its balance', 'insufficient', { type: 'bet_cut', seat_id: live(pub), stake: 1_000_000 });
	await send('a bet on a seat that does not exist', 'unknown_seat', { type: 'bet_cut', seat_id: 'nobody', stake: 10 });
	await send('a stake of nothing', 'bad_stake', { type: 'bet_cut', seat_id: live(pub), stake: 0 });
	await send("the organizer's ruling", 'forbidden', { type: 'ruling', text: 'I rule that I win.' });
	pub = await until((x) => x.clock.phase === 'ring' && !x.crowd.open && x.cut.count > 0 && x.step > x.steps_per_ring * 0.55 && x.step < x.steps_per_ring * 0.9);
	if (!pub) return;
	await send('a bet after the window closed', 'betting_closed', { type: 'bet_cut', seat_id: live(pub), stake: 10 });
	pub = await until((x) => x.clock.phase === 'ring' && x.crowd.open && x.step < x.steps_per_ring * 0.3 && x.seats.some((s) => s.zone === 'out'));
	if (!pub) return;
	await send('a bet on a seat already cut', 'seat_out', { type: 'bet_cut', seat_id: pub.seats.find((s) => s.zone === 'out')!.seat_id, stake: 10 });
}

// ---- The scenario -------------------------------------------------------------------------------

/** The seats as seated, for the checks and the replay. */
let seatedNow: Seated[] = [];
const entryDigests = new Map<string, Map<string, string>>();
const dance: Upload[] = [];

export const scenario: Scenario = {
	game: 'the_squeeze',
	presets: ['demo', 'show', 'quick_test'],
	defaultSeats: 8,
	defaultCrowd: 20,

	settings(opts, _catalog, game) {
		const preset = game.presets.find((p) => p.id === opts.preset);
		if (!preset) throw new Error(`the_squeeze has no preset ${opts.preset}; it has ${game.presets.map((p) => p.id).join(', ')}`);
		// The match seed comes from the harness seed, so a run can be repeated exactly.
		return { ...preset.settings, seed: `harness-${opts.seed}` };
	},

	async setup(ctx) {
		decided.clear();
		spectatorNames.clear();
		uploads.clear();
		entryDigests.clear();
		dance.length = 0;
		if (ctx.opts.model) {
			const note = `--model ${ctx.opts.model} means nothing to The Squeeze: its seats trade with the model files they enter and no language model is called. Ignored.`;
			ctx.log.line(note);
			ctx.notes.model_option = note;
		}
		const n = Math.min(16, Math.max(4, ctx.opts.seats ?? 8));
		seatedNow = await seatRoster(ctx.api, ctx.matchId, ctx.joinCode!, n, dance, (seat, entry) => {
			entryDigests.set(seat, new Map(entry.files.map((f) => [f.slot, f.digest])));
		});
		// What each team holds in each slot now, for the digest checks and the replay.
		for (const [i, slot] of roster(n).entries()) {
			if (!('team' in slot)) continue;
			const files = new Map<string, Uint8Array>();
			for (const k of slot.team.slots) files.set(`r${k}`, houseFile(slot.team.ladder, k));
			uploads.set(seatedNow[i]!.seat_id, files);
		}
		for (const s of seatedNow) {
			ctx.seats.push({ seat_id: s.seat_id, name: s.name, token: s.token, persona: null, how: s.how, entries: [{ stage: 0, summary: s.summary, text: null, source: s.how === 'house' ? 'house' : 'upload', note: s.note }] });
			ctx.log.line(`${s.name}: ${s.summary}`);
		}
		for (const d of dance) ctx.log.line(`captain uploads ${d.what}: expected ${d.expect}, got ${d.got}`);
		ctx.notes.uploads = dance as unknown as Json;
	},

	crowd: { everyMs: 1500, act: crowdAct },

	puppets: (): Puppet[] => [
		{ name: 'organizer', role: 'admin', run: organizer },
		{ name: 'captain', role: 'seat', seatIndex: 0, run: captain },
		// The heckler acts with its own crowd token; the organizer's feed only tells it the phase.
		{ name: 'heckler', role: 'admin', run: heckler }
	],

	moment(event, ctx) {
		if (event.kind === 'phase') return event.phase === 'paused' ? 'paused' : null;
		const msg = event.msg as { type: string; events?: { kind: string; data?: Record<string, any> }[] };
		if (msg.type !== 'doc') return null;
		const has = (kind: string) => msg.events?.find((e) => e.kind === kind);
		if (has('stage_ended')) return 'winner';
		const cut = has('cut');
		if (cut) return `cut-ring-${cut.data?.ring}`;
		const ring = has('ring_started');
		if (ring && Number(ring.data?.ring) === RINGS) return 'gauge-2kib';
		if (has('dropped')) return 'first-drop';
		if (has('rung_swapped')) return 'first-swap';
		if (has('stage_started')) return 'warmup-ladders';
		// A seat on the line late in a ring: the board says so in its zones.
		const pub = pubOf(ctx.feed.doc);
		if (pub && pub.clock.phase === 'ring' && pub.cut.count > 0 && pub.step >= pub.steps_per_ring * 0.8 && pub.seats.some((s) => s.zone === 'line')) return 'on-the-line';
		return null;
	},

	stageTimeoutMs: (settings) => {
		const ring = Number(settings.ring_s ?? 600) * 1000;
		const step = Number(settings.step_ms ?? 1000);
		const breaks = (Number(settings.cut_s ?? 8) + Number(settings.swap_s ?? 6)) * 1000;
		return 20 * step + RINGS * (ring + breaks) + 240_000;
	},
	// The poster in ring 4, at the heart of the squeeze.
	posterDelayMs: (settings) => Math.round(Number(settings.ring_s ?? 600) * 1000 * 3.6),

	headline(final) {
		const result = final.module_results[0];
		const name = (id: string | null | undefined) => final.seats.find((s) => s.id === id)?.name ?? id ?? '?';
		const top = result?.rows.find((r) => r.rank === 1);
		if (!result || !top) return 'No winner';
		return `${name(top.seat_id)}: ${top.headline}`;
	},

	async checks(ctx, final) {
		const out = squeezeChecks(ctx, final);
		out.push(...(await replayCheck(ctx, final)));
		return out;
	}
};

// ---- The checks ---------------------------------------------------------------------------------

function squeezeChecks(ctx: Ctx, final: MatchAdminView): CheckResult[] {
	const out: CheckResult[] = [];
	const frames = gameFrames(ctx.record);
	const evs = events(frames);
	const of = (kind: string) => frames.filter((f) => f.kind === kind);
	const name = (id: unknown) => ctx.seats.find((s) => s.seat_id === id)?.name ?? String(id);
	const result = final.module_results[0];
	const steps = Math.floor((setting(ctx, final, 'ring_s', 600) * 1000) / setting(ctx, final, 'step_ms', 1000));
	const dropSteps = shareOf(setting(ctx, final, 'drop_close', 0.5), steps);
	const multSetting = setting(ctx, final, 'drop_mult', 15);
	const crowdStart = setting(ctx, final, 'crowd_start', 1000);

	// 1. The ladders: each resolved rung within its ring's cap, its digest the SHA-256 of the file
	// the team uploaded (or the repository's house file) and the digest the host kept for it.
	const ladders = new Map<string, Record<string, any>>();
	{
		const bad: string[] = [];
		const body = of('sq.ladders')[0]?.body;
		const expected = expectedFiles(ctx.seats.length, ctx.seats);
		let rungs = 0;
		for (const seat of (body?.seats ?? []) as Record<string, any>[]) {
			ladders.set(seat.seat_id, seat);
			const files = expected.get(seat.seat_id);
			for (const r of seat.rungs as Record<string, any>[]) {
				if (!r.resolved) {
					bad.push(`${name(seat.seat_id)} ring ${r.ring}: nothing resolved`);
					continue;
				}
				rungs++;
				const ring = Number(r.ring);
				const resolved = Number(String(r.resolved).slice(1));
				if (resolved < ring) bad.push(`${name(seat.seat_id)} ring ${ring} resolves to a larger rung ${r.resolved}`);
				if (Number(r.bytes) > cap(ring) || Number(r.cap) !== cap(ring)) bad.push(`${name(seat.seat_id)} ring ${ring}: ${r.bytes} bytes against cap ${r.cap}`);
				const file = files?.(r.resolved);
				if (!file) bad.push(`${name(seat.seat_id)} ring ${ring}: no file for ${r.resolved}`);
				else {
					if (sha(file) !== r.digest) bad.push(`${name(seat.seat_id)} ring ${ring}: digest ${String(r.digest).slice(0, 12)}…, the file's ${sha(file).slice(0, 12)}…`);
					if (file.length !== Number(r.bytes)) bad.push(`${name(seat.seat_id)} ring ${ring}: ${r.bytes} bytes, the file has ${file.length}`);
				}
				const kept = entryDigests.get(seat.seat_id)?.get(String(r.resolved));
				if (entryDigests.has(seat.seat_id) && kept !== r.digest) bad.push(`${name(seat.seat_id)} ring ${ring}: the host's EntryFile.digest is ${String(kept).slice(0, 12)}…`);
			}
		}
		const captainId = ctx.seats[0]?.seat_id;
		const fallback = ladders.get(captainId ?? '')?.rungs?.[3]?.resolved;
		if (fallback !== 'r5') bad.push(`the captain's ring 4 resolves to ${fallback}, not r5`);
		out.push(check('ladders', ladders.size === ctx.seats.length && rungs === ctx.seats.length * RINGS && bad.length === 0,
			`${rungs} rungs of ${ladders.size} ladders each within its ring's cap, digests equal to the files' SHA-256 and the host's EntryFile.digest; the captain's ring 4 falls back to r5`,
			bad.slice(0, 4).join('; ') || 'no ladders frame'));
	}
	const slotDigest = (seat: string, rung: number) => {
		const r = (ladders.get(seat)?.rungs as Record<string, any>[] | undefined)?.find((x) => x.slot === `r${rung}`);
		if (!r) return null;
		return r.uploaded?.digest ?? null;
	};

	// 2. Swaps and drops run the files the ladders frame named.
	{
		const bad: string[] = [];
		let n = 0;
		for (const f of of('sq.swap')) {
			for (const s of f.body.seats as Record<string, any>[]) {
				n++;
				if (s.rung === null) continue;
				if (slotDigest(s.seat_id, Number(s.rung)) !== s.digest) bad.push(`ring ${f.body.ring} ${name(s.seat_id)}: swap to r${s.rung} digest ${String(s.digest).slice(0, 12)}…`);
				if (Number(s.bytes) > cap(Number(f.body.ring))) bad.push(`ring ${f.body.ring} ${name(s.seat_id)}: ${s.bytes} bytes over the cap`);
			}
		}
		for (const d of of('sq.drop')) {
			n++;
			if (slotDigest(d.body.seat_id, Number(d.body.to_rung)) !== d.body.digest) bad.push(`ring ${d.body.ring} ${name(d.body.seat_id)}: drop to r${d.body.to_rung} digest ${String(d.body.digest).slice(0, 12)}…`);
		}
		out.push(check('swap_digests', n > 0 && bad.length === 0, `${n} swaps and drops each run the file the ladders frame named`, bad.slice(0, 3).join('; ') || 'no swaps'));
	}

	// 3. Ring scores from equities, scores as their sums.
	const ringRows = of('sq.ring').map((f) => f.body);
	const drops = of('sq.drop').map((f) => f.body);
	const scoreAfter = new Map<string, bigint>(); // `${seat}/${ring}` → recomputed score
	{
		const bad: string[] = [];
		const running = new Map<string, bigint>();
		for (const r of ringRows) {
			const seat = String(r.seat_id);
			const ring = Number(r.ring);
			const e0 = big(r.E0);
			const e1 = big(r.E1);
			const pre = big(r.pre);
			const post = big(r.post);
			const where = `ring ${ring} ${name(seat)}`;
			const drop = drops.find((d) => d.seat_id === seat && Number(d.ring) === ring);
			if (pre + post !== e1 - e0) bad.push(`${where}: pre + post ≠ E1 − E0`);
			if (drop) {
				if (r.Ed === null || big(r.Ed) !== big(drop.equity_at_drop)) bad.push(`${where}: Ed ${r.Ed}, the drop says ${drop.equity_at_drop}`);
				if (Number(r.mult) !== multSetting) bad.push(`${where}: mult ${r.mult} after a drop`);
				if (r.Ed !== null && pre !== big(r.Ed) - e0) bad.push(`${where}: pre ≠ Ed − E0`);
			} else if (post !== 0n || Number(r.mult) !== 10 || r.Ed !== null) bad.push(`${where}: no drop, yet post ${r.post}, mult ${r.mult}`);
			const ringScore = pre + floorDiv(post * BigInt(Number(r.mult)), 10n);
			if (ringScore !== big(r.ring_score)) bad.push(`${where}: ring score ${r.ring_score}, recomputed ${ringScore}`);
			const score = (running.get(seat) ?? 0n) + ringScore;
			running.set(seat, score);
			scoreAfter.set(`${seat}/${ring}`, score);
			if (score !== big(r.score)) bad.push(`${where}: score ${r.score}, recomputed ${score}`);
		}
		out.push(check('ring_scores', ringRows.length > 0 && bad.length === 0,
			`${ringRows.length} ring rows: pre + post = E1 − E0, ring score = pre + ⌊post × mult / 10⌋ with mult 10 and no post where nobody dropped, scores the sums`,
			bad.slice(0, 4).join('; ') || 'no ring rows'));
	}

	// 4. Drops: rings 1 to 6, inside the window, one per seat per ring.
	{
		const bad: string[] = [];
		const seen = new Set<string>();
		for (const d of drops) {
			const key = `${d.seat_id}/${d.ring}`;
			if (seen.has(key)) bad.push(`${name(d.seat_id)} dropped twice in ring ${d.ring}`);
			seen.add(key);
			if (!(Number(d.ring) >= 1 && Number(d.ring) <= 6)) bad.push(`${name(d.seat_id)} dropped in ring ${d.ring}`);
			if (!(Number(d.step) >= 1 && Number(d.step) <= dropSteps)) bad.push(`${name(d.seat_id)} dropped at step ${d.step}; the window is steps 1 to ${dropSteps}`);
			if (Number(d.to_rung) <= Number(d.from_rung)) bad.push(`${name(d.seat_id)} dropped from r${d.from_rung} to r${d.to_rung}`);
		}
		const sent = (ctx.notes.captain_drops ?? []) as unknown as CaptainDrop[];
		const captainId = ctx.seats[0]?.seat_id;
		for (const c of sent.filter((c) => c.result === 'ok')) {
			const d = drops.find((x) => x.seat_id === captainId && Number(x.ring) === c.ring);
			if (!d || Number(d.step) !== c.at_step || d.by !== 'seat') bad.push(`the captain's drop in ring ${c.ring} at step ${c.at_step} is ${d ? `at step ${d.step} by ${d.by}` : 'not on the record'}`);
		}
		const refused = sent.filter((c) => c.result !== 'ok' && !c.result.startsWith('skipped'));
		if (refused.length) bad.push(`the captain's drops refused: ${refused.map((c) => `ring ${c.ring}: ${c.result}`).join(', ')}`);
		const by = (b: string) => drops.filter((d) => d.by === b).length;
		out.push(check('drops', drops.length > 0 && bad.length === 0,
			`${drops.length} drops (${by('rule')} by rule, ${by('seat')} by hand), each in rings 1 to 6, inside steps 1 to ${dropSteps}, one per seat per ring; the captain's ${sent.filter((c) => c.result === 'ok').length} live drops each played at the step it asked for`,
			bad.slice(0, 4).join('; ') || 'no drops'));
	}

	// 5. Cuts: the bottom k of the recomputed scores by the formula and the tie order.
	const cuts = of('sq.cut').map((f) => f.body);
	{
		const bad: string[] = [];
		const live = new Set(ctx.seats.map((s) => s.seat_id));
		for (const c of cuts) {
			const ring = Number(c.ring);
			const rows = ringRows.filter((r) => Number(r.ring) === ring);
			const seats = rows.map((r) => String(r.seat_id));
			if (seats.length !== live.size || seats.some((s) => !live.has(s))) bad.push(`ring ${ring}: ${seats.length} seats scored, ${live.size} live`);
			const s = seats.length;
			const k = ring >= RINGS ? s - 1 : Math.floor((s - 1) / (RINGS + 1 - ring));
			if (Number(c.k) !== k) bad.push(`ring ${ring}: k ${c.k}, the formula gives ${k}`);
			const scored = rows.map((r) => ({ seat: String(r.seat_id), score: scoreAfter.get(`${r.seat_id}/${ring}`) ?? 0n, equity: big(r.E1), faults: Number(r.faults.late) + Number(r.faults.invalid) + Number(r.faults.failed) }));
			const cmp = (a: (typeof scored)[number], b: (typeof scored)[number]) => (a.score !== b.score ? (a.score < b.score ? -1 : 1) : a.equity !== b.equity ? (a.equity < b.equity ? -1 : 1) : b.faults - a.faults);
			const worst = [...scored].sort(cmp);
			const theirs = [...(c.ranked as [string, string, string, number][])].reverse();
			for (const [i, row] of theirs.entries()) {
				const mine = worst[i];
				if (!mine) break;
				if (mine.seat !== row[0]) {
					const tied = cmp(mine, scored.find((x) => x.seat === row[0])!) === 0;
					if (!(tied && c.tiebreak === 'draw')) bad.push(`ring ${ring}: place ${i + 1} from the bottom is ${name(row[0])}, recomputed ${name(mine.seat)}`);
				}
				if (big(row[1]) !== scored.find((x) => x.seat === row[0])?.score) bad.push(`ring ${ring}: ${name(row[0])} ranked on ${row[1]}`);
			}
			const cutIds = (c.cut as string[]).slice().sort();
			const expectCut = theirs.slice(0, k).map((r) => r[0]).sort();
			if (cutIds.join() !== expectCut.join()) bad.push(`ring ${ring}: cut ${cutIds.map(name)}, the bottom ${k} are ${expectCut.map(name)}`);
			const line = k > 0 && k < s ? floorDiv(big(theirs[k - 1]![1]) + big(theirs[k]![1]), 2n) : null;
			if ((line === null ? null : line.toString()) !== (c.line ?? null)) bad.push(`ring ${ring}: line ${c.line}, recomputed ${line}`);
			for (const id of c.cut as string[]) live.delete(id);
		}
		if (cuts.length !== RINGS && ctx.seats.length > 1) bad.push(`${cuts.length} cut frames for ${RINGS} rings`);
		if (live.size !== 1) bad.push(`${live.size} seats left after the last cut`);
		out.push(check('cuts', cuts.length > 0 && bad.length === 0,
			`${cuts.length} cuts (${cuts.map((c) => c.k).join('')}) each the bottom k = ⌊(s − 1) / (8 − r)⌋ of the recomputed scores in the tie order, lines the midpoints; one seat left`,
			bad.slice(0, 4).join('; ') || 'no cuts'));
	}

	// 6. A cut seat never trades again once its close is flat, and only closes until then.
	{
		const bad: string[] = [];
		const fillFrames = of('sq.fills').map((f) => f.body);
		const closes = of('sq.close').map((f) => f.body);
		for (const c of cuts) {
			for (const id of c.cut as string[]) {
				const close = closes.find((x) => x.seat_id === id);
				if (!close) {
					bad.push(`${name(id)} was cut in ring ${c.ring} and has no close frame`);
					continue;
				}
				const closing = new Set((close.fills as Json[]).map((f) => JSON.stringify(f)));
				for (const ff of fillFrames.filter((x) => Number(x.ring) > Number(c.ring))) {
					for (const fill of ff.fills as [number, string, string, string, number, number][]) {
						if (fill[1] !== id && fill[2] !== id) continue;
						if (close.flat_step !== null && fill[0] > Number(close.flat_step)) bad.push(`${name(id)} filled at step ${fill[0]} after flat at ${close.flat_step}`);
						else if (!closing.has(JSON.stringify(fill))) bad.push(`${name(id)} filled at step ${fill[0]} outside its close`);
					}
				}
			}
		}
		out.push(check('cut_seats_stop', cuts.length > 0 && bad.length === 0, `${closes.length} cut seats closed to flat; none filled after its close`, bad.slice(0, 3).join('; ') || 'no cuts'));
	}

	// 7. Conservation: every check frame and every organizer document.
	{
		const bad: string[] = [];
		const checks = of('sq.checks').map((f) => f.body);
		for (const c of checks) {
			if (String(c.cash_sum) !== '0' || Number(c.positions_net) !== 0 || c.ok !== true || c.crowd?.ok !== true) bad.push(`step ${c.step}: cash ${c.cash_sum}, net ${c.positions_net}, crowd ok ${c.crowd?.ok}`);
		}
		const watch = ctx.notes.ledger_watch as unknown as LedgerWatch | undefined;
		if (watch?.bad.length) bad.push(...watch.bad.map((b) => `live: ${b}`));
		out.push(check('conservation', checks.length > 0 && (watch?.samples ?? 0) > 0 && bad.length === 0,
			`${checks.length} check frames with cash summing to 0 and positions netting to 0; ${watch?.samples ?? 0} organizer documents balanced, the pool equal to open stakes plus carry in each (${watch?.odds ?? 0} with odds on show)`,
			bad.slice(0, 4).join('; ') || 'nothing sampled'));
	}

	// 8. The crowd's pool, replayed from its frames.
	const nets = new Map<string, number>();
	{
		const bad: string[] = [];
		let pool = 0;
		let open: { spectator: string; seat: string; stake: number }[] = [];
		let house = 0;
		let bets = 0;
		let payouts = 0;
		let carries = 0;
		const cutBy = new Map(cuts.map((c) => [Number(c.ring), c.cut as string[]]));
		for (const f of of('sq.crowd')) {
			const c = f.body;
			if (c.kind === 'bet') {
				bets++;
				pool += Number(c.stake);
				open.push({ spectator: c.spectator_id, seat: c.seat_id, stake: Number(c.stake) });
				nets.set(c.spectator_id, (nets.get(c.spectator_id) ?? 0) - Number(c.stake));
				if (Number(c.pool) !== pool) bad.push(`bet ${c.bet_id}: pool ${c.pool}, replayed ${pool}`);
				const k = cuts.find((x) => Number(x.ring) === Number(c.ring))?.k;
				if (k === 0) bad.push(`bet ${c.bet_id} taken in ring ${c.ring}, which cuts nobody`);
			} else if (c.kind === 'cut') {
				payouts++;
				const ring = Number(c.ring);
				const cut = cutBy.get(ring) ?? [];
				if (Number(c.pool) !== pool) bad.push(`ring ${ring}: pool ${c.pool}, replayed ${pool}`);
				const winning = open.filter((b) => cut.includes(b.seat));
				const total = winning.reduce((a, b) => a + b.stake, 0);
				const expect: Record<string, number> = {};
				for (const b of winning) expect[b.spectator] = (expect[b.spectator] ?? 0) + Math.floor((pool * b.stake) / total);
				const paid = (c.paid ?? {}) as Record<string, number>;
				const paidSum = Object.values(paid).reduce((a, b) => a + Number(b), 0);
				const same = JSON.stringify(Object.entries(expect).sort()) === JSON.stringify(Object.entries(paid).map(([k, v]) => [k, Number(v)]).sort());
				if (!same) bad.push(`ring ${ring}: paid ${JSON.stringify(paid)}, the stakes split ${JSON.stringify(expect)}`);
				for (const [s, v] of Object.entries(paid)) nets.set(s, (nets.get(s) ?? 0) + Number(v));
				if (total > 0 || ring === RINGS) {
					if (Number(c.remainder) !== pool - paidSum || Number(c.carried) !== 0) bad.push(`ring ${ring}: remainder ${c.remainder}, carried ${c.carried}; replayed ${pool - paidSum}, 0`);
					house += pool - paidSum;
					pool = 0;
				} else {
					carries++;
					if (Number(c.carried) !== pool || paidSum !== 0) bad.push(`ring ${ring}: nobody called it, yet ${paidSum} paid and ${c.carried} carried of ${pool}`);
				}
				open = [];
			} else if (c.kind === 'close') {
				if (open.length || Number(c.kept) !== pool) bad.push(`close: kept ${c.kept} of ${pool} with ${open.length} open bets`);
				house += pool;
				pool = 0;
			}
		}
		const summary = (result?.summary ?? {}) as { crowd?: { staked?: number; paid_out?: number } };
		const staked = of('sq.crowd').filter((f) => f.body.kind === 'bet').reduce((a, f) => a + Number(f.body.stake), 0);
		if (summary.crowd && Number(summary.crowd.staked) !== staked) bad.push(`the summary says ${summary.crowd.staked} staked, the frames ${staked}`);
		ctx.notes.crowd_pool = { bets, payouts, carries, house, staked } as unknown as Json;
		out.push(check('crowd_pool', bets > 0 && payouts > 0 && bad.length === 0,
			`${bets} bets replayed into ${payouts} settlements (${carries} carried), each the pool split pro rata among stakes on the seats cut; the crowd house took ${house}`,
			bad.slice(0, 4).join('; ') || `${bets} bets, ${payouts} settlements`));
	}
	// How the spectators did, by name: the one on the obvious seat every ring and the rest.
	{
		const rows = [...nets.entries()].map(([id, net]) => ({ name: spectatorNames.get(id) ?? id, net })).sort((a, b) => b.net - a.net);
		ctx.notes.crowd_nets = rows as unknown as Json;
		ctx.notes.crowd_obvious = (rows.find((r) => r.name === OBVIOUS)?.net ?? null) as Json;
		ctx.notes.crowd_start = crowdStart;
	}

	// 9. One winner, ranks 1 to n, the same in the end event, the results, the standings and the last cut.
	{
		const bad: string[] = [];
		const ended = evs.find((e) => e.kind === 'stage_ended');
		const winner = ended?.data.winner;
		const ranks = final.standings.map((s) => s.rank).sort((a, b) => Number(a) - Number(b));
		const n = ctx.seats.length;
		if (ranks.join() !== Array.from({ length: n }, (_, i) => i + 1).join()) bad.push(`ranks ${ranks.join(',')}`);
		const top = final.standings.find((s) => s.rank === 1)?.seat_id;
		const row = result?.rows.find((r) => r.rank === 1)?.seat_id;
		const lastCut = cuts.at(-1);
		const survivor = lastCut ? (lastCut.ranked as [string][])[0]?.[0] : null;
		if (!winner || winner !== top || top !== row || survivor !== winner) bad.push(`end event ${name(winner)}, standings ${name(top)}, results ${name(row)}, last survivor ${name(survivor)}`);
		out.push(check('one_winner', bad.length === 0, `${name(winner)} wins on a ${ended?.data.rung_bytes}-byte model; ranks 1 to ${n}; end event, results, standings and the last cut agree`, bad.join('; ')));
	}

	// 10. No late calls: every call of every seat answered in time.
	{
		const acts = of('sq.actions').map((f) => f.body);
		const sum = (k: string) => acts.reduce((a, b) => a + Number(b.calls?.[k] ?? 0), 0);
		const slowest = (result?.rows ?? []).map((r) => ({ seat: name(r.seat_id), micros: Number((r.detail as { max_micros?: number }).max_micros ?? 0) })).sort((a, b) => b.micros - a.micros)[0];
		ctx.notes.calls = { ok: sum('ok'), late: sum('late'), invalid: sum('invalid'), failed: sum('failed'), slowest } as unknown as Json;
		out.push(check('no_late_calls', acts.length > 0 && sum('late') === 0 && sum('invalid') === 0 && sum('failed') === 0,
			`${sum('ok')} model calls, none late, invalid or failed; slowest ${slowest?.micros} µs (${slowest?.seat})`,
			`${sum('late')} late, ${sum('invalid')} invalid, ${sum('failed')} failed of ${sum('ok') + sum('late') + sum('invalid') + sum('failed')}`));
	}

	// 11. The captain's uploads were refused as expected, then passed.
	{
		const wrong = dance.filter((d) => !d.got.startsWith(d.expect));
		out.push(check('entry_refusals', dance.length === 3 && wrong.length === 0,
			`over-cap upload refused by the host (${dance[0]?.got}); the text file failed the game's check (${dance[1]?.got}); fixed, the ladder ${dance[2]?.got}`,
			wrong.map((d) => `${d.what}: expected ${d.expect}, got ${d.got}`).join('; ') || `${dance.length} uploads tried`));
	}

	// 12. The pause: the clock, the step and the scores held, no game frame while paused, the
	// clock ran again after.
	{
		const p = ctx.notes.pause as { at: PauseSample | null; held: PauseSample | null; before_resume: PauseSample | null; after_resume: PauseSample | null } | undefined;
		const phases = ctx.record.filter((f) => f.kind === 'phase_changed').map((f) => ({ seq: f.seq, body: f.body as { by?: string; to?: string } }));
		const paused = phases.find((f) => f.body.to === 'paused');
		const resumed = phases.find((f) => paused && f.seq > paused.seq && f.body.by === 'resume');
		const bad: string[] = [];
		if (!p?.at || !p.held || !p.before_resume || !p.after_resume) bad.push('the organizer did not sample the pause');
		else {
			const { held, before_resume: b, after_resume: a } = p;
			if (held.clock_ms !== b.clock_ms) bad.push(`the clock moved while paused (${held.clock_ms} → ${b.clock_ms})`);
			if (held.stage_ends_in_ms !== b.stage_ends_in_ms) bad.push('the time to the end moved while paused');
			if (held.step !== b.step || held.mark_points !== b.mark_points) bad.push(`steps ran while paused (step ${held.step} → ${b.step})`);
			if (held.scores.join() !== b.scores.join() || held.pool !== b.pool) bad.push('scores or the pool changed while paused');
			if (!(a.clock_ms > b.clock_ms && (a.step > b.step || a.ring > b.ring))) bad.push('the match did not run on after the resume');
		}
		if (!paused || !resumed) bad.push('the record lacks the pause or the resume');
		else {
			const inside = ctx.record.filter((f) => f.seq > paused.seq && f.seq < resumed.seq && f.kind === 'game');
			if (inside.length) bad.push(`${inside.length} game frames while paused (${(inside[0]!.body as { kind?: string }).kind})`);
		}
		out.push(check('pause_holds', bad.length === 0,
			`paused in ring ${p?.held?.ring} at step ${p?.held?.step} (${clock(p?.held?.clock_ms ?? 0)}) for about six seconds: clock, step, scores and pool held, no game frame while paused; it ran on after the resume`,
			bad.join('; ')));
	}

	// 13. The heckler's mistakes were refused with the errors it expected; the ruling is on record.
	{
		const tried = (ctx.notes.heckler ?? []) as unknown as Heckle[];
		const wrong = tried.filter((t) => t.got !== t.expect);
		out.push(check('bad_actions_refused', tried.length >= 7 && wrong.length === 0,
			`${tried.length} deliberate mistakes each refused with the expected error: ${tried.map((t) => t.expect).join(', ')}`,
			wrong.length ? wrong.map((t) => `${t.what}: expected ${t.expect}, got ${t.got}`).slice(0, 3).join('; ') : `only ${tried.length} mistakes sent`));
		const ruling = evs.find((e) => e.kind === 'ruling' && String(e.text).startsWith('Welcome'));
		out.push(check('ruling', !!ruling, `the organizer's ruling is on the record at ${clock(ruling?.at_ms ?? 0)}`, 'no organizer ruling in the record'));
	}

	// ---- Numbers for the summary: per ring the cap, the cut, the line, drops and ring scores.
	ctx.notes.rings = cuts.map((c) => {
		const ring = Number(c.ring);
		const rows = ringRows.filter((r) => Number(r.ring) === ring);
		return {
			ring,
			cap: cap(ring),
			cut: (c.cut as string[]).map(name),
			line: c.line === null ? null : Math.round(credits(big(c.line))),
			drops: drops.filter((d) => Number(d.ring) === ring).map((d) => {
				const post = big(rows.find((r) => r.seat_id === d.seat_id)?.post ?? '0');
				return `${name(d.seat_id)} by ${d.by} r${d.from_rung}→r${d.to_rung} at step ${d.step}: ${post > 0n ? 'paid' : 'cost'} ${fmt(post)}`;
			}),
			ring_scores: Object.fromEntries(rows.map((r) => [name(r.seat_id), Math.round(credits(big(r.ring_score)))])),
			idle_paid: Object.fromEntries(rows.map((r) => [name(r.seat_id), Math.round(credits(big(r.idle_paid)))]))
		};
	}) as unknown as Json;
	const winnerRow = result?.rows.find((r) => r.rank === 1);
	ctx.notes.winner = { seat: name(winnerRow?.seat_id), headline: winnerRow?.headline ?? null, rung_bytes: ((result?.summary as { winner?: { rung_bytes?: number } })?.winner?.rung_bytes ?? null) } as unknown as Json;
	ctx.notes.drop_summary = ((result?.summary as { drops?: Json })?.drops ?? null) as Json;
	return out;
}

// ---- The determinism replay ---------------------------------------------------------------------

/** The frames that must repeat byte for byte. */
const SAME = ['sq.ring', 'sq.cut', 'sq.actions', 'sq.fills'];

async function replayCheck(ctx: Ctx, final: MatchAdminView): Promise<CheckResult[]> {
	const name = 'determinism';
	if (final.phase !== 'finished') return [fail(name, `the first run ended ${final.phase}; nothing to repeat`)];
	const api = ctx.api;
	const frames1 = gameFrames(ctx.record);
	const handDrops = frames1.filter((f) => f.kind === 'sq.drop' && f.body.by !== 'rule').map((f) => f.body);
	const bets = frames1.filter((f) => f.kind === 'sq.crowd' && f.body.kind === 'bet').map((f) => f.body);
	const started = Date.now();
	let feed: Feed | null = null;
	try {
		const created = await api.createMatch({ name: `${final.name} (replay)`, game: 'the_squeeze', settings: ctx.settings, tags: ['harness', 'replay'] });
		const id = created.id;
		ctx.notes.replay_match = id;
		const opened = await api.action(id, 'open_registration');
		const digests = new Map<string, Map<string, string>>();
		const seated = await seatRoster(api, id, opened.join_code!, ctx.seats.length, null, (seat, entry) => digests.set(seat, new Map(entry.files.map((f) => [f.slot, f.digest]))));
		const ids1 = ctx.seats.map((s) => s.seat_id).join();
		if (seated.map((s) => s.seat_id).join() !== ids1) return [fail(name, `the replay seated ${seated.map((s) => s.seat_id).join()}, the run ${ids1}`)];
		// The same spectators by name, each with its own token.
		const tokens = new Map<string, string>();
		for (const spectator of [...new Set(bets.map((b) => String(b.spectator_id)))]) {
			const joined = await api.joinCrowd(id, spectatorNames.get(spectator) ?? spectator);
			tokens.set(spectator, joined.token);
		}
		feed = new Feed(api.base, id, { label: 'replay' });
		await feed.whenReady();
		await api.action(id, 'lock');
		await api.action(id, 'start');
		const sent = new Set<number>();
		const refusals: string[] = [];
		const deadline = Date.now() + scenario.stageTimeoutMs(ctx.settings);
		while (true) {
			const view = feed.match;
			if (view?.phase === 'finished' || view?.phase === 'cancelled') break;
			if (Date.now() > deadline) throw new Error('the replay overran its timeout');
			const pub = pubOf(feed.doc);
			if (pub && pub.clock.phase === 'ring' && !sent.has(pub.ring)) {
				sent.add(pub.ring);
				const ring = pub.ring;
				for (const d of handDrops.filter((x) => Number(x.ring) === ring)) {
					const seat = seated.find((s) => s.seat_id === d.seat_id);
					try {
						if (d.by === 'seat' && seat?.token) await api.act(id, seat.token, { type: 'drop', at_step: Number(d.step) });
						else await api.act(id, ctx.api.adminKey, { type: 'drop', seat_id: String(d.seat_id), at_step: Number(d.step) });
					} catch (error) {
						refusals.push(`drop ring ${ring}: ${(error as Error).message}`);
					}
				}
				for (const b of bets.filter((x) => Number(x.ring) === ring)) {
					try {
						await api.act(id, tokens.get(String(b.spectator_id))!, { type: 'bet_cut', seat_id: String(b.seat_id), stake: Number(b.stake) });
					} catch (error) {
						refusals.push(`bet ring ${ring}: ${(error as Error).message}`);
					}
				}
			}
			await Bun.sleep(100);
		}
		const final2 = await api.adminMatch(id);
		const text = await api.record(id);
		const chain = verifyRecord(text);
		const record2 = text.split('\n').filter(Boolean).map((line) => JSON.parse(line)) as RecordFrame[];
		const frames2 = gameFrames(record2);
		const bad: string[] = [];
		if (!chain.ok) bad.push(`the replay's record does not verify: ${chain.error}`);
		if (refusals.length) bad.push(`refused in the replay: ${refusals.slice(0, 2).join('; ')}`);
		const counts: string[] = [];
		for (const kind of SAME) {
			const a = frames1.filter((f) => f.kind === kind).map((f) => JSON.stringify(f.body));
			const b = frames2.filter((f) => f.kind === kind).map((f) => JSON.stringify(f.body));
			counts.push(`${a.length} ${kind}`);
			const at = a.findIndex((x, i) => x !== b[i]);
			if (a.length !== b.length || at >= 0) bad.push(`${kind}: ${a.length} against ${b.length} frames${at >= 0 ? `, first difference at frame ${at + 1}` : ''}`);
		}
		const s1 = JSON.stringify(final.standings);
		const s2 = JSON.stringify(final2.standings);
		if (s1 !== s2) bad.push('the standings differ');
		// The crowd's payouts repeat too, spectator by spectator under the name mapping.
		const payouts = (frames: Frame[], ids: (s: string) => string) => frames.filter((f) => f.kind === 'sq.crowd' && f.body.kind === 'cut').map((f) => JSON.stringify([f.body.ring, f.body.pool, Object.entries(f.body.paid as Record<string, number>).map(([k, v]) => [ids(k), v]).sort(), f.body.remainder, f.body.carried]));
		const byName2 = new Map<string, string>();
		// The replay sends the bets one at a time in the run's order, so the n-th bet is the n-th bet.
		for (const [i, f] of frames2.filter((x) => x.kind === 'sq.crowd' && x.body.kind === 'bet').entries()) {
			const original = bets[i];
			if (original && original.seat_id === f.body.seat_id && Number(original.stake) === Number(f.body.stake)) byName2.set(String(f.body.spectator_id), String(original.spectator_id));
			else bad.push(`bet ${i + 1} of the replay is not the run's`);
		}
		const p1 = payouts(frames1, (s) => s);
		const p2 = payouts(frames2, (s) => byName2.get(s) ?? s);
		if (JSON.stringify(p1) !== JSON.stringify(p2)) bad.push('the crowd payouts differ');
		ctx.notes.replay = { match: id, seconds: Math.round((Date.now() - started) / 1000), hand_drops: handDrops.length, bets: bets.length, refusals } as unknown as Json;
		return [check(name, bad.length === 0,
			`a second match with the same seed and entries, ${handDrops.length} hand drops sent as drop { at_step } and ${bets.length} bets replayed, no pause: ${counts.join(', ')} and the standings equal byte for byte; payouts equal`,
			bad.slice(0, 4).join('; '))];
	} catch (error) {
		return [fail(name, `the replay failed: ${(error as Error).message}`)];
	} finally {
		feed?.close();
	}
}
