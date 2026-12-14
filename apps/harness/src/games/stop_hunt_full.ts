// Stop Hunt (docs/games/stop-hunt.md): a knockout bracket of model teams. Each team enters a
// Trader file that holds a leveraged position and a Hunter file that trades in the opponent's
// market to push the price through its stop. A liquidation is a knockout; without one the higher
// equity at the bell goes through. Each round is one stage. The crowd picks matches and fills in
// brackets. No language model is called.
//
// The field: the six house teams the organizer seats, then two teams that join with the code and
// upload files from apps/harness/fixtures/stop_hunt_full/. Before the lock `Upload rider` puts its
// Hunter file in the Trader slot and 200 KiB in the Hunter slot, expects each refusal and fixes
// both. Twenty-four spectators fill in brackets in round 1 (sixteen of them, leaning to the better
// seeds) and pick matches every round; a heckler sends every mistake of section 6 once and a seat
// sends a pick. The organizer features a match then hands back to auto, voids round 1 once its
// picks have closed and starts it again, pauses round 2 for three seconds and posts a ruling.
//
// The checks recompute from the record rather than taking the game's word: every file's size and
// digest; every market's cash and position replayed from its fills and bleed, so equity and
// maintenance at each mark say where the keeper had to act; every Hunter's caps; every decision;
// the bracket and the standings; the crowd's pools and the bracket pool. The voided attempt of
// round 1 must be the start of its re-run, frame for frame, and must leave the crowd as it was.
// Then a second match with the same seed and entries, no pause and no void (at a faster pace,
// which the page says changes nothing), must write the same market frames and standings.

import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { Api, ApiFailure } from '../api.ts';
import type { Json, MatchAdminView, ModuleEntry, Settings } from '../contract.ts';
import { Feed } from '../feed.ts';
import { verifyRecord } from '../record.ts';
import type { ActionBody, CheckResult, Ctx, Puppet, PuppetCtx, Scenario, SpectatorView } from '../scenario.ts';
import { REPO } from '../server.ts';

const GAME = 'stop_hunt_full';
const CAP = 131072;
const HOUSE_DIR = join(REPO, 'crates/botshot-games/src/stop_hunt_full/house');
const FIXTURES = join(REPO, 'apps/harness/fixtures/stop_hunt_full');

/** The house teams in the order the organizer seats them, with the files each runs. */
const HOUSES = [
	{ id: 'fortress', label: 'Fortress', trader: 'defender', hunter: 'grind' },
	{ id: 'brawler', label: 'Brawler', trader: 'holder', hunter: 'burst' },
	{ id: 'counterpuncher', label: 'Counterpuncher', trader: 'flipper', hunter: 'sniper' },
	{ id: 'rider', label: 'Rider', trader: 'rider', hunter: 'grind' },
	{ id: 'patient', label: 'Patient', trader: 'defender', hunter: 'sniper' },
	{ id: 'sitter', label: 'Sitter', trader: 'sitter', hunter: 'idle' }
] as const;

/** The teams that join and upload, last, so seats s1 to s6 are the houses as in the game's tests. */
const TEAMS = [
	{ name: 'Upload defender', dir: 'upload_defender' },
	{ name: 'Upload rider', dir: 'upload_rider' }
] as const;

type Slot = { team: (typeof TEAMS)[number] } | { house: (typeof HOUSES)[number]; name: string };

function roster(n: number): Slot[] {
	const houses = Math.max(0, n - TEAMS.length);
	const out: Slot[] = [];
	for (let i = 0; i < houses; i++) {
		const house = HOUSES[i % HOUSES.length]!;
		const round = Math.floor(i / HOUSES.length);
		out.push({ house, name: round === 0 ? house.label : `${house.label} ${round + 1}` });
	}
	for (const team of TEAMS.slice(0, n - houses)) out.push({ team });
	return out;
}

const read = (path: string) => new Uint8Array(readFileSync(path));
const houseFile = (role: 'trader' | 'hunter', id: string) => read(join(HOUSE_DIR, `${role}s`, `${id}.onnx`));
const teamFile = (dir: string, slot: 'trader' | 'hunter') => read(join(FIXTURES, dir, `${slot}.onnx`));
const sha = (bytes: Uint8Array) => createHash('sha256').update(bytes).digest('hex');

// ---- The live document, as far as the harness reads it ------------------------------------------

interface TraderPub {
	seat_id: string;
	equity: number;
	position: number;
	start_position: number;
	health: number;
	knocked_out: unknown;
}
interface HunterPub {
	seat_id: string;
	notional_used: number;
	notional_cap: number;
	loss: number;
	loss_cap: number;
	spent: { step: number; cause: string } | null;
}
interface MarketPub {
	mark: number;
	trader: TraderPub;
	hunter: HunterPub | null;
}
interface MatchPub {
	match: number;
	status: 'waiting' | 'live' | 'over';
	seats: Record<'a' | 'b', { seat_id: string; name: string; seed: number } | null>;
	winner: string | null;
	by: string | null;
	markets: Record<'a' | 'b', MarketPub> | null;
}
interface Pub {
	clock: { phase: string; ends_in_ms: number | null; stage_ends_in_ms: number | null };
	round: number;
	rounds: number;
	step: number;
	bout_steps: number;
	bracket: { size: number; seeds: (string | null)[]; rounds: { round: number; matches: { match: number; a: string | null; b: string | null; winner: string | null }[] }[] };
	matches: MatchPub[];
	featured: { match: number; by: string };
	crowd: {
		picks: { match: number; open: boolean; closes_in_ms: number | null; pool: number; stakes: Record<string, number> }[];
		bracket: { open: boolean; entries: number; pool: number };
		bettors: number;
	};
}
interface SpectatorMine {
	spectator_id: string;
	balance: number;
	won: number;
	picks: { pick_id: number; round: number; match: number; seat_id: string; stake: number }[];
	bracket: { entry_id: number; picks: string[] } | null;
}
interface AdminPart {
	ledgers?: { match: number; market: string; cash_sum: number; positions_net: number; ok: boolean }[];
	crowd_ledger?: { balances: number; pools: number; bracket_pool: number; house: number; total: number; ok: boolean };
	timing?: Record<string, { calls: number; max_micros: number; mean_micros: number }>;
}

const pubOf = (doc: { public: Json } | null | undefined) => (doc?.public ?? null) as Pub | null;

// ---- Run state ----------------------------------------------------------------------------------

/** Bumped by the organizer each time it voids a round, so the crowd decides again. */
let attempt = 0;
const decided = new Map<string, string>();
const bracketSent = new Map<string, number>();
const spectatorNames = new Map<string, string>();
/** Each spectator's first view of the re-run of round 1: what the void left it. */
const afterVoid = new Map<string, { balance: number; picks: number; bracket: boolean }>();
/** Each spectator's balance as the void came, from its last view before. */
const beforeVoid = new Map<string, { balance: number; picks: number; bracket: boolean }>();
let crowdStart = 1000;
let bracketFee = 100;
/** Spectators whose index is below this enter a bracket. */
const BRACKETEERS = 16;

const seedOf = (pub: Pub, seat: string | null) => (seat ? pub.bracket.seeds.indexOf(seat) + 1 || 99 : 99);

/** A bracket that leans to the better seed: each pick goes to it with probability 0.7. */
function bracketPicks(pub: Pub, rng: SpectatorView['rng']): string[] {
	const out: string[] = [];
	const choose = (x: string | null, y: string | null) => {
		if (!x) return y!;
		if (!y) return x;
		const [better, worse] = seedOf(pub, x) < seedOf(pub, y) ? [x, y] : [y, x];
		return rng.next() < 0.7 ? better : worse;
	};
	let prev = pub.bracket.rounds[0]!.matches.map((m) => choose(m.a, m.b));
	out.push(...prev);
	while (prev.length > 1) {
		const next: string[] = [];
		for (let i = 0; i < prev.length; i += 2) next.push(choose(prev[i]!, prev[i + 1]!));
		out.push(...next);
		prev = next;
	}
	return out;
}

function crowdAct(view: SpectatorView): ActionBody[] {
	spectatorNames.set(view.spectator_id, view.name);
	const pub = pubOf(view.doc);
	const mine = view.mine as SpectatorMine | null;
	if (!pub || !mine || view.match?.phase !== 'running') return [];
	const id = view.spectator_id;
	const snap = { balance: mine.balance, picks: mine.picks.length, bracket: mine.bracket !== null };
	if (attempt === 0 && pub.round === 1) beforeVoid.set(id, snap);
	// The re-run of round 1 starts in its picks phase; the voided attempt was well into its bout.
	if (attempt > 0 && pub.round === 1 && pub.clock.phase === 'picks' && !afterVoid.has(id) && (mine.balance > 0 || mine.picks.length > 0 || mine.bracket)) afterVoid.set(id, snap);
	const out: ActionBody[] = [];
	const nameIndex = [...'ABCDEFGHIJKLMNOPQRSTUVWXYZ'].indexOf(view.name[0] ?? 'Z');
	if (pub.round === 1 && pub.crowd.bracket.open && !mine.bracket && nameIndex >= 0 && nameIndex < BRACKETEERS && bracketSent.get(id) !== attempt && mine.balance >= bracketFee) {
		bracketSent.set(id, attempt);
		out.push({ type: 'pick_bracket', picks: bracketPicks(pub, view.rng) });
	}
	const key = `${pub.round}/${attempt}`;
	if (decided.get(id) === key) return out;
	const open = pub.crowd.picks.filter((p) => p.open && pub.matches.find((m) => m.match === p.match)?.status !== 'over');
	if (open.length === 0) return out;
	// Decide at a random moment while picks are open, so some pick in the bout with health on show.
	if (view.rng.next() > 0.35) return out;
	decided.set(id, key);
	if (view.rng.next() >= 0.6) return out;
	const choice = view.rng.pick(open);
	const m = pub.matches.find((x) => x.match === choice.match);
	if (!m || !m.seats.a || !m.seats.b) return out;
	const health = (c: 'a' | 'b') => m.markets?.[c]?.trader.health ?? 1;
	const ha = health('a');
	const hb = health('b');
	// The healthier corner; while health is level, before the first hit, the better seed six times
	// in ten, so a pool has money on both corners and a pick can win more than its stake back.
	const better = m.seats.a.seed <= m.seats.b.seed ? 'a' : 'b';
	const corner = ha > hb ? 'a' : hb > ha ? 'b' : view.rng.next() < 0.6 ? better : better === 'a' ? 'b' : 'a';
	const stake = view.rng.int(10, 80);
	if (stake <= mine.balance) out.push({ type: 'pick_match', match: m.match, seat_id: m.seats[corner]!.seat_id, stake });
	return out;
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
	data: Record<string, any>;
}
function events(frames: Frame[]): Ev[] {
	return frames
		.filter((f) => f.kind === 'doc_event')
		.map((f) => {
			const e = f.body.event as Record<string, any>;
			return { seq: f.seq, at_ms: Number(e.at_ms), kind: String(e.kind), text: String(e.text), data: e.data ?? {} };
		});
}

/** The seq of each `stage_void` ruling the host wrote. */
function voids(record: RecordFrame[]): number[] {
	return record.filter((f) => f.kind === 'ruling' && (f.body as { ruling?: string })?.ruling === 'stage_void').map((f) => f.seq);
}

const UNITS = 100_000_000n;
/** The contract's liquidation penalty, section 2: not a setting. */
const LIQUIDATION_PENALTY = 0.01;
const big = (v: unknown) => BigInt(String(v));
const unitsOf = (x: number) => BigInt(Math.round(x * 1e8));
const credits = (u: bigint) => Number(u) / 1e8;

const pass = (name: string, message: string): CheckResult => ({ name, status: 'pass', message });
const fail = (name: string, message: string): CheckResult => ({ name, status: 'fail', message });
const check = (name: string, ok: boolean, good: string, bad: string): CheckResult => (ok ? pass(name, good) : fail(name, bad));
const clock = (ms: number) => `${Math.floor(ms / 60_000)}:${String(Math.floor((ms % 60_000) / 1000)).padStart(2, '0')}`;

function setting(ctx: Ctx, final: MatchAdminView | null, key: string, fallback: number): number {
	const v = (final?.settings as Settings | undefined)?.[key] ?? ctx.settings[key];
	return v === undefined || v === null || v === '' ? fallback : Number(v);
}

/** Standard bracket positions: 1 v n, … as the game draws them. */
function positions(n: number): number[] {
	let order = [1];
	while (order.length < n) {
		const m = order.length * 2;
		order = order.flatMap((s) => [s, m + 1 - s]);
	}
	return order;
}

// ---- Seating, shared by the match and its replay ------------------------------------------------

interface Seated {
	seat_id: string;
	name: string;
	token: string | null;
	how: 'joined' | 'house';
	summary: string;
	note: string | null;
}
interface Upload {
	what: string;
	expect: string;
	got: string;
}

async function uploadTeam(api: Api, token: string, dir: string, dance: Upload[] | null): Promise<ModuleEntry> {
	await api.putMyModuleEntry(token, { kind: 'module', options: {} });
	let entry: ModuleEntry | null = null;
	if (dance) {
		// The Hunter file in the Trader slot: the host takes it and the game's check names it.
		const wrong = await api.putMyEntryFile(token, 'trader', 'hunter.onnx', teamFile(dir, 'hunter'));
		const detail = wrong.check.detail ?? '';
		dance.push({ what: 'its Hunter file in the Trader slot', expect: 'failed trader: not_a_model', got: `${wrong.check.status} ${/trader: [a-z_]+/.exec(detail)?.[0] ?? detail.slice(0, 80)}` });
		// 200 KiB in the Hunter slot: over the slot's cap, refused by the host itself.
		let got = 'accepted';
		try {
			await api.putMyEntryFile(token, 'hunter', 'big.onnx', new Uint8Array(200 * 1024));
		} catch (error) {
			got = error instanceof ApiFailure ? `${error.status} ${error.code}` : String(error);
		}
		dance.push({ what: '200 KiB in the Hunter slot', expect: '413', got });
	}
	entry = await api.putMyEntryFile(token, 'trader', 'trader.onnx', teamFile(dir, 'trader'));
	entry = await api.putMyEntryFile(token, 'hunter', 'hunter.onnx', teamFile(dir, 'hunter'));
	if (dance) dance.push({ what: 'both files after the fixes', expect: 'passed', got: entry.check.status });
	return entry;
}

async function seatRoster(api: Api, matchId: string, joinCode: string, n: number, dance: Upload[] | null, onEntry: (seat: string, entry: ModuleEntry) => void): Promise<Seated[]> {
	const out: Seated[] = [];
	for (const slot of roster(n)) {
		if ('team' in slot) {
			const joined = await api.join(joinCode, slot.team.name);
			const entry = await uploadTeam(api, joined.token, slot.team.dir, slot.team.dir === 'upload_rider' ? dance : null);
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

/** The bytes each seat's slot must hold, by seat id. */
function expectedFiles(n: number, seated: { seat_id: string }[]): Map<string, Record<'trader' | 'hunter', Uint8Array>> {
	const out = new Map<string, Record<'trader' | 'hunter', Uint8Array>>();
	for (const [i, slot] of roster(n).entries()) {
		const id = seated[i]?.seat_id;
		if (!id) continue;
		if ('team' in slot) out.set(id, { trader: teamFile(slot.team.dir, 'trader'), hunter: teamFile(slot.team.dir, 'hunter') });
		else out.set(id, { trader: houseFile('trader', slot.house.trader), hunter: houseFile('hunter', slot.house.hunter) });
	}
	return out;
}

// ---- Live roles ---------------------------------------------------------------------------------

interface PauseSample {
	clock_ms: number;
	stage_ends_in_ms: number | null;
	round: number;
	step: number;
	points: number;
	marks: number[];
	pools: number[];
}
function pauseSample(doc: { clock_ms: number; public: Json; series: Record<string, Json[]> } | null): PauseSample | null {
	const pub = pubOf(doc);
	if (!doc || !pub) return null;
	return {
		clock_ms: doc.clock_ms,
		stage_ends_in_ms: pub.clock.stage_ends_in_ms,
		round: pub.round,
		step: pub.step,
		points: Object.entries(doc.series).filter(([k]) => /^m\d+$/.test(k)).reduce((a, [, v]) => a + v.length, 0),
		marks: pub.matches.flatMap((m) => (m.markets ? [m.markets.a.mark, m.markets.b.mark] : [])),
		pools: pub.crowd.picks.map((p) => p.pool)
	};
}

interface Watch {
	samples: number;
	bad: string[];
	odds: number;
	timing: Record<string, { calls: number; max_micros: number }>;
	crowd_after_void: AdminPart['crowd_ledger'] | null;
	bracket_after_void: Pub['crowd']['bracket'] | null;
}

interface Tried {
	who: string;
	what: string;
	expect: string;
	got: string;
}

const errName = (error: unknown) => {
	const message = error instanceof ApiFailure ? error.message : String(error);
	return /: ([a-z_]+):/.exec(message)?.[1] ?? message;
};

async function organizer(p: PuppetCtx): Promise<void> {
	const ctx = p.ctx;
	const watch: Watch = { samples: 0, bad: [], odds: 0, timing: {}, crowd_after_void: null, bracket_after_void: null };
	ctx.notes.watch = watch as unknown as Json;
	const tried: Tried[] = [];
	ctx.notes.organizer_mistakes = tried as unknown as Json;
	p.feed.options.onMessage = (msg) => {
		if (msg.type !== 'doc') return;
		const admin = p.feed.doc?.admin as AdminPart | null;
		const pub = pubOf(p.feed.doc);
		if (!admin?.crowd_ledger || !pub) return;
		watch.samples++;
		const at = `round ${pub.round} step ${pub.step}`;
		const bad = (text: string) => watch.bad.length < 8 && watch.bad.push(`${at}: ${text}`);
		for (const l of admin.ledgers ?? []) if (!l.ok || l.cash_sum !== 0 || l.positions_net !== 0) bad(`match ${l.match} market ${l.market}: cash ${l.cash_sum}, net ${l.positions_net}`);
		const c = admin.crowd_ledger;
		// The re-run's first document, published before anyone can act in it: what the void left.
		if (attempt > 0 && pub.round === 1 && pub.clock.phase === 'picks' && !watch.crowd_after_void) {
			watch.crowd_after_void = c;
			watch.bracket_after_void = pub.crowd.bracket;
		}
		if (!c.ok || c.balances + c.pools + c.bracket_pool + c.house !== c.total) bad(`crowd ${c.balances} + ${c.pools} + ${c.bracket_pool} + ${c.house} against ${c.total}`);
		let pools = 0;
		for (const pk of pub.crowd.picks) {
			const staked = Object.values(pk.stakes).reduce((a, b) => a + b, 0);
			pools += pk.pool;
			if (pk.pool !== staked) bad(`match ${pk.match}: pool ${pk.pool}, stakes ${staked}`);
			if (Object.values(pk.stakes).some((s) => s > pk.pool || s <= 0)) bad(`match ${pk.match}: a stake outside the pool, odds under 1`);
			if (staked > 0) watch.odds++;
			if (pk.open && pk.closes_in_ms === null) bad(`match ${pk.match}: open with no closing time`);
		}
		if (pools !== c.pools) bad(`pools on show ${pools}, the ledger's ${c.pools}`);
		if (pub.crowd.bracket.pool !== c.bracket_pool) bad(`bracket pool on show ${pub.crowd.bracket.pool}, the ledger's ${c.bracket_pool}`);
		for (const [k, t] of Object.entries(admin.timing ?? {})) {
			const w = (watch.timing[`${pub.round}:${k}`] ??= { calls: 0, max_micros: 0 });
			w.calls = Math.max(w.calls, t.calls);
			w.max_micros = Math.max(w.max_micros, t.max_micros);
		}
	};
	const send = async (what: string, expect: string, action: ActionBody) => {
		let got = 'ok';
		let result: Json = null;
		try {
			result = (await p.act(action)) as Json;
		} catch (error) {
			got = errName(error);
		}
		tried.push({ who: 'organizer', what, expect, got });
		ctx.log.line(`organizer: ${what}: expected ${expect}, got ${got}`);
		return { got, result };
	};
	const until = async (pred: (pub: Pub) => boolean, phases = ['running']) => {
		while (!ctx.done()) {
			const pub = pubOf(p.feed.doc);
			if (pub && phases.includes(p.feed.match?.phase ?? '') && pred(pub)) return pub;
			await ctx.sleep(50);
		}
		return null;
	};
	const pickSteps = Math.ceil(Number(ctx.settings.picks_close ?? 0.2) * Number(ctx.settings.bout_steps ?? 600) - 1e-9);

	await ctx.untilPhase(['running'], 120_000);
	// Round 1, picks: the mistakes that need no bout, then the featured match and back to auto.
	if (!(await until((x) => x.round === 1 && x.clock.phase === 'picks'))) return;
	await send('end_bout before the bout', 'not_in_bout', { type: 'end_bout' });
	await send('feature a match that does not exist', 'unknown_match', { type: 'feature', match: 99 });
	await send('an empty ruling', 'bad_text', { type: 'ruling', text: '   ' });
	await send('disqualify a seat that does not exist', 'unknown_seat', { type: 'disqualify', seat_id: 'nobody', reason: 'test' });
	const featured: Record<string, Json> = {};
	ctx.notes.featured = featured;
	const f2 = await send('feature match 2', 'ok', { type: 'feature', match: 2 });
	featured.organizer = f2.result;
	await ctx.sleep(1500);
	featured.shown_after_organizer = (pubOf(p.feed.doc)?.featured ?? null) as Json;
	await ctx.sleep(1500);
	const auto = await send('hand the featured match back to auto', 'ok', { type: 'feature', auto: true });
	featured.auto = auto.result;
	await ctx.sleep(1000);
	featured.shown_after_auto = (pubOf(p.feed.doc)?.featured ?? null) as Json;
	if (!(await until((x) => x.round === 1 && x.clock.phase === 'bout' && x.step > 5))) return;
	await send('end_bout on a match that does not exist', 'unknown_match', { type: 'end_bout', match: 99 });

	// The void: once round 1's picks and brackets have closed, cancel the stage and start it again.
	if (!(await until((x) => x.round === 1 && x.clock.phase === 'bout' && x.step >= pickSteps + 40))) return;
	const before = { pub: pubOf(p.feed.doc), crowd: (p.feed.doc?.admin as AdminPart | null)?.crowd_ledger ?? null };
	await ctx.api.action(ctx.matchId, 'cancel_stage');
	attempt++;
	ctx.log.line(`organizer voided round 1 at step ${before.pub?.step}`);
	ctx.notes.void = { at_step: before.pub?.step ?? null, crowd_before: (before.crowd ?? null) as Json, bracket_before: (before.pub?.crowd.bracket ?? null) as Json, matches_over: before.pub?.matches.filter((m) => m.status === 'over').length ?? 0 } as unknown as Json;
	await ctx.untilPhase(['locked'], 30_000);
	await ctx.sleep(1000);
	await ctx.api.action(ctx.matchId, 'start');
	ctx.log.line('organizer started round 1 again');
	if (!(await until((x) => x.round === 1 && x.clock.phase === 'picks'))) return;

	// Mistakes that need a finished match: in any bout, a match over early; in a result phase,
	// a seat whose match is over.
	const overMistakes = (async () => {
		let doneBout = false;
		let doneSeat = false;
		while (!ctx.done() && !(doneBout && doneSeat)) {
			const pub = pubOf(p.feed.doc);
			if (pub && p.feed.match?.phase === 'running' && attempt > 0) {
				const over = pub.matches.find((m) => m.status === 'over' && m.seats.a && m.seats.b);
				if (over && pub.clock.phase === 'bout' && !doneBout && pub.matches.some((m) => m.status === 'live')) {
					doneBout = true;
					await send('end_bout on a match already over', 'match_over', { type: 'end_bout', match: over.match });
				}
				if (over && pub.clock.phase === 'result' && !doneSeat) {
					doneSeat = true;
					await send('disqualify a seat whose match is over', 'seat_out', { type: 'disqualify', seat_id: over.seats.a!.seat_id, reason: 'test' });
				}
			}
			await ctx.sleep(100);
		}
	})();

	// Round 2: a ruling, then a three-second pause in the middle of the bout.
	const two = await until((x) => x.round === 2 && x.clock.phase === 'bout' && x.step >= 200 && x.step <= 320);
	if (two) {
		ctx.notes.ruling = (await send('a ruling', 'ok', { type: 'ruling', text: 'Semi-final rules: a knockout ends the match at once; at the bell the higher equity goes through.' })).result;
		const at = pauseSample(p.feed.doc);
		await ctx.api.action(ctx.matchId, 'pause');
		ctx.log.line(`organizer paused round ${at?.round} at step ${at?.step}`);
		await ctx.sleep(600);
		const held = pauseSample(p.feed.doc);
		await ctx.sleep(2400);
		const beforeResume = pauseSample(p.feed.doc);
		await ctx.api.action(ctx.matchId, 'resume');
		ctx.log.line('organizer resumed');
		await ctx.sleep(2500);
		ctx.notes.pause = { at, held, before_resume: beforeResume, after_resume: pauseSample(p.feed.doc) } as unknown as Json;
	}
	await overMistakes;
}

async function heckler(p: PuppetCtx): Promise<void> {
	const ctx = p.ctx;
	const tried: Tried[] = [];
	ctx.notes.heckler = tried as unknown as Json;
	await ctx.untilPhase(['running'], 120_000);
	const joined = await ctx.api.joinCrowd(ctx.matchId, 'Heckler');
	const token = joined.token;
	const send = async (what: string, expect: string, action: ActionBody, as: string | null = token, who = 'heckler') => {
		let got = 'ok';
		try {
			await ctx.api.act(ctx.matchId, as, action);
		} catch (error) {
			got = errName(error);
		}
		tried.push({ who, what, expect, got });
		ctx.log.line(`${who}: ${what}: expected ${expect}, got ${got}`);
		return got;
	};
	const until = async (pred: (pub: Pub) => boolean) => {
		while (!ctx.done()) {
			const pub = pubOf(p.feed.doc);
			if (pub && p.feed.match?.phase === 'running' && pred(pub)) return pub;
			await ctx.sleep(100);
		}
		return null;
	};
	// In the re-run of round 1, so the void does not undo what it shows.
	let pub = await until((x) => attempt > 0 && x.round === 1 && x.clock.phase === 'picks' && x.crowd.bracket.open);
	if (!pub) return;
	await ctx.sleep(1500);
	const m1 = pub.matches.find((m) => m.seats.a && m.seats.b)!;
	const other = pub.matches.find((m) => m.match !== m1.match && m.seats.a)!;
	await send('a bracket one pick short', 'bad_bracket', { type: 'pick_bracket', picks: pub.bracket.seeds.filter(Boolean).slice(0, pub.bracket.size - 2) as string[] });
	await send('a pick on match 99', 'unknown_match', { type: 'pick_match', match: 99, seat_id: m1.seats.a!.seat_id, stake: 10 });
	await send('a pick on a seat from another match', 'unknown_seat', { type: 'pick_match', match: m1.match, seat_id: other.seats.a!.seat_id, stake: 10 });
	await send('a stake of nothing', 'bad_stake', { type: 'pick_match', match: m1.match, seat_id: m1.seats.a!.seat_id, stake: 0 });
	await send('a stake beyond its chips', 'insufficient', { type: 'pick_match', match: m1.match, seat_id: m1.seats.a!.seat_id, stake: 1_000_000 });
	await send("the organizer's feature", 'forbidden', { type: 'feature', match: 1 });
	const seat = ctx.seats.find((s) => s.token);
	if (seat) await send("a pick with a seat's token", 'forbidden', { type: 'pick_match', match: m1.match, seat_id: m1.seats.a!.seat_id, stake: 10 }, seat.token, 'seat');
	// Everything on one pick, then a bracket it cannot pay for.
	await send('all its chips on one pick', 'ok', { type: 'pick_match', match: m1.match, seat_id: m1.seats.a!.seat_id, stake: crowdStart });
	const picks = bracketPicks(pub, { next: () => 0, int: (a: number) => a, pick: <T>(xs: T[]) => xs[0]!, fork: () => null } as unknown as SpectatorView['rng']);
	await send('a bracket with no chips left', 'insufficient', { type: 'pick_bracket', picks });
	pub = await until((x) => x.round === 1 && x.clock.phase === 'bout' && !x.crowd.bracket.open && x.matches.some((m) => m.status === 'live' && !x.crowd.picks.find((q) => q.match === m.match)?.open));
	if (!pub) return;
	const live = pub.matches.find((m) => m.status === 'live')!;
	await send('a pick after picks closed', 'picks_closed', { type: 'pick_match', match: live.match, seat_id: live.seats.a!.seat_id, stake: 10 });
	await send('a bracket after brackets closed', 'bracket_closed', { type: 'pick_bracket', picks });
	pub = await until((x) => x.clock.phase === 'result' || x.matches.some((m) => m.status === 'over' && m.seats.a && m.seats.b));
	if (!pub) return;
	const over = pub.matches.find((m) => m.status === 'over' && m.seats.a && m.seats.b)!;
	await send('a pick on a match that is over', 'match_over', { type: 'pick_match', match: over.match, seat_id: over.seats.a!.seat_id, stake: 10 });
}

// ---- The scenario -------------------------------------------------------------------------------

const entryDigests = new Map<string, Map<string, string>>();
const dance: Upload[] = [];
let startedAt = 0;

export const scenario: Scenario = {
	game: GAME,
	presets: ['demo', 'show', 'quick_test'],
	defaultSeats: 8,
	defaultCrowd: 24,

	settings(opts, _catalog, game) {
		const preset = game.presets.find((p) => p.id === opts.preset);
		if (!preset) throw new Error(`${GAME} has no preset ${opts.preset}; it has ${game.presets.map((p) => p.id).join(', ')}`);
		return { ...preset.settings, seed: `harness-${opts.seed}` };
	},

	async setup(ctx) {
		attempt = 0;
		decided.clear();
		bracketSent.clear();
		spectatorNames.clear();
		afterVoid.clear();
		beforeVoid.clear();
		entryDigests.clear();
		dance.length = 0;
		startedAt = Date.now();
		crowdStart = Number(ctx.settings.crowd_start ?? 1000);
		bracketFee = Number(ctx.settings.bracket_fee ?? 100);
		if (ctx.opts.model) {
			const note = `--model ${ctx.opts.model} means nothing to Stop Hunt: its teams play the model files they enter and no language model is called. Ignored.`;
			ctx.log.line(note);
			ctx.notes.model_option = note;
		}
		const n = Math.min(16, Math.max(2, ctx.opts.seats ?? 8));
		const seated = await seatRoster(ctx.api, ctx.matchId, ctx.joinCode!, n, dance, (seat, entry) => {
			entryDigests.set(seat, new Map(entry.files.map((f) => [f.slot, f.digest])));
		});
		for (const s of seated) {
			ctx.seats.push({ seat_id: s.seat_id, name: s.name, token: s.token, persona: null, how: s.how, entries: [{ stage: 0, summary: s.summary, text: null, source: s.how === 'house' ? 'house' : 'upload', note: s.note }] });
			ctx.log.line(`${s.name}: ${s.summary}`);
		}
		for (const d of dance) ctx.log.line(`Upload rider uploads ${d.what}: expected ${d.expect}, got ${d.got}`);
		ctx.notes.uploads = dance as unknown as Json;
	},

	async between(ctx) {
		// Five seconds of results and bracket between rounds.
		await ctx.sleep(2500);
	},

	crowd: { everyMs: 1800, act: crowdAct },

	puppets: (): Puppet[] => [
		{ name: 'organizer', role: 'admin', run: organizer },
		{ name: 'heckler', role: 'admin', run: heckler }
	],

	moment(event, ctx) {
		if (event.kind === 'phase') return event.phase === 'paused' ? 'paused' : null;
		const msg = event.msg as { type: string; events?: { kind: string; data?: Record<string, any> }[] };
		if (msg.type !== 'doc' || !msg.events?.length) return null;
		const pub = pubOf(ctx.feed.doc);
		const round = pub?.round ?? 0;
		const has = (kind: string) => msg.events!.find((e) => e.kind === kind);
		const ended = has('stage_ended');
		if (ended) return round >= (pub?.rounds ?? 99) ? 'champion' : `bracket-after-round-${round}`;
		const ko = has('knockout');
		if (ko) return `knockout-r${round}${attempt > 0 || round > 1 ? '' : '-voided'}-m${ko.data?.match}`;
		const bell = msg.events.find((e) => e.kind === 'match_ended' && e.data?.by === 'equity');
		if (bell) return 'bell-on-equity';
		if (has('danger')) return 'trader-under-25';
		if (has('push')) return 'first-push';
		if (has('bracket_drawn')) return 'bracket-drawn';
		return null;
	},

	stageTimeoutMs: (settings) => {
		const stage = Number(settings.picks_s ?? 45) * 1000 + Number(settings.bout_steps ?? 600) * Number(settings.step_ms ?? 700) + Number(settings.result_s ?? 20) * 1000;
		// Round 1 is played once and a half: voided after its picks close, then again.
		return 2 * stage + 120_000;
	},
	posterDelayMs: (settings) => Number(settings.picks_s ?? 45) * 1000 + Math.round(Number(settings.bout_steps ?? 600) * Number(settings.step_ms ?? 700) * 0.4),

	headline(final) {
		const name = (id: string | null | undefined) => final.seats.find((s) => s.id === id)?.name ?? id ?? '?';
		const top = final.standings.find((s) => s.rank === 1);
		const last = final.module_results.filter((r) => !r.voided).at(-1);
		const row = last?.rows.find((r) => r.seat_id === top?.seat_id);
		return top ? `${name(top.seat_id)} is the champion: ${row?.headline ?? ''}` : 'No champion';
	},

	async checks(ctx, final) {
		const out = huntChecks(ctx, final);
		out.push(...(await replayCheck(ctx, final)));
		return out;
	}
};

// ---- The checks ---------------------------------------------------------------------------------

interface Replayed {
	round: number;
	match: number;
	market: 'a' | 'b';
	trader: string;
	hunter: string | null;
	/** Equity and maintenance at each step, and the step the keeper had to act, if any. */
	firstBreach: number | null;
	equityEnd: bigint;
	hunterNotional: bigint;
	hunterMaxPos: number;
	hunterLossBreach: number | null;
	bleedBad: string[];
	lastStep: number;
}

/** Replays one market from its fills and its steps' bleed. */
export function replayMarket(fills: any[][], steps: any[][], start: Record<string, any>, settings: Record<string, any>, stopAt: number | null): Omit<Replayed, 'round' | 'match' | 'market' | 'trader' | 'hunter'> {
	const takerPpm = BigInt(Math.round(Number(settings.taker_fee_bps) * 100));
	const mm = Number(settings.maintenance_margin);
	const e0 = big(start.e0);
	const startPos = Number(start.start_position);
	const bleedBps = Number(settings.bleed_bps);
	const hunterCash0 = 100_000n * UNITS;
	const lossCap = Number(settings.hunter_loss);
	const acct: Record<string, { cash: bigint; pos: number }> = { trader: { cash: e0, pos: 0 }, hunter: { cash: hunterCash0, pos: 0 } };
	let fi = 0;
	let firstBreach: number | null = null;
	let hunterLossBreach: number | null = null;
	let notional = 0n;
	let maxPos = 0;
	const bleedBad: string[] = [];
	let lastMark = 100;
	const apply = (f: any[]) => {
		const [, , taker, maker, side, price, size, liq] = f as [number, number, string, string, string, number, number, boolean];
		const n = BigInt(Math.round(price * 100)) * BigInt(size) * 1_000_000n;
		const buyer = side === 'buy' ? taker : maker;
		const seller = side === 'buy' ? maker : taker;
		if (acct[buyer]) {
			acct[buyer]!.cash -= n;
			acct[buyer]!.pos += size;
		}
		if (acct[seller]) {
			acct[seller]!.cash += n;
			acct[seller]!.pos -= size;
		}
		if (!liq && acct[taker]) acct[taker]!.cash -= (n * takerPpm) / 1_000_000n;
		if (taker === 'hunter' || maker === 'hunter') {
			notional += n;
			maxPos = Math.max(maxPos, Math.abs(acct.hunter!.pos));
		}
	};
	// The opening and anything before step 1.
	while (fi < fills.length && Number(fills[fi]![0]) < 1) apply(fills[fi++]!);
	for (const [stepRaw, mark, bleedRaw] of steps as [number, number, string][]) {
		const step = Number(stepRaw);
		const t = acct.trader!;
		const want = bleedUnits(bleedBps, e0, t.pos, startPos);
		if (big(bleedRaw) !== want && bleedBad.length < 3) bleedBad.push(`step ${step}: bleed ${bleedRaw}, the formula ${want}`);
		t.cash -= big(bleedRaw);
		// The step's fills, the keeper's own excepted: the keeper acts after the mark.
		const keeper: any[][] = [];
		while (fi < fills.length && Number(fills[fi]![0]) === step) {
			const f = fills[fi++]!;
			if (f[7] === true) keeper.push(f);
			else apply(f);
		}
		lastMark = Number(mark);
		const e = credits(t.cash) + t.pos * lastMark;
		const m = mm * Math.abs(t.pos) * lastMark;
		if (firstBreach === null && t.pos !== 0 && e < m) firstBreach = step;
		const h = acct.hunter!;
		const loss = 100_000 - (credits(h.cash) + h.pos * lastMark);
		if (hunterLossBreach === null && loss >= lossCap) hunterLossBreach = step;
		for (const f of keeper) apply(f);
		// The keeper charges 1 % of the value it closed out of what equity is left, and pays any
		// shortfall so a flat account ends at zero, as the exchange's run_keeper does.
		for (const who of ['trader', 'hunter'] as const) {
			const closed = keeper.filter((f) => f[2] === who || f[3] === who);
			if (!closed.length) continue;
			const a = acct[who]!;
			const charge = closed.reduce((s, f) => s + BigInt(Math.round(Number(f[6]) * Number(f[5]) * LIQUIDATION_PENALTY * 1e8)), 0n);
			const left = a.cash + BigInt(a.pos) * BigInt(Math.round(lastMark * 1e8));
			a.cash -= charge < left ? charge : left > 0n ? left : 0n;
			if (a.pos === 0 && a.cash < 0n) a.cash = 0n;
		}
		if (stopAt !== null && step >= stopAt) break;
	}
	const t = acct.trader!;
	const equityEnd = t.cash + BigInt(t.pos) * BigInt(Math.round(lastMark * 1e8));
	return { firstBreach, equityEnd, hunterNotional: notional, hunterMaxPos: maxPos, hunterLossBreach, bleedBad, lastStep: steps.length ? Number(steps.at(-1)![0]) : 0 };
}

function bleedUnits(bps: number, e0: bigint, pos: number, start: number): bigint {
	if (start <= 0) return 0n;
	const share = Math.max(0, 1 - Math.abs(pos) / start);
	if (share <= 0) return 0n;
	return BigInt(Math.round(bps * 1e-4 * Number(e0) * share));
}

function huntChecks(ctx: Ctx, final: MatchAdminView): CheckResult[] {
	const out: CheckResult[] = [];
	const all = gameFrames(ctx.record);
	const voidSeqs = voids(ctx.record);
	const lastVoid = voidSeqs.at(-1) ?? -1;
	// The frames that count: everything after the last void. The voided attempt is checked apart.
	const frames = all.filter((f) => f.seq > lastVoid);
	const voided = all.filter((f) => f.seq < lastVoid);
	const evs = events(frames);
	const of = (kind: string, from = frames) => from.filter((f) => f.kind === kind);
	const name = (id: unknown) => ctx.seats.find((s) => s.seat_id === id)?.name ?? String(id);
	const results = final.module_results.filter((r) => !r.voided);
	const boutSteps = setting(ctx, final, 'bout_steps', 600);
	const stepMs = setting(ctx, final, 'step_ms', 700);
	const picksMs = setting(ctx, final, 'picks_s', 45) * 1000;
	const pickSteps = Math.ceil(setting(ctx, final, 'picks_close', 0.2) * boutSteps - 1e-9);
	const notionalCap = setting(ctx, final, 'hunter_notional', 150000);
	const posCap = setting(ctx, final, 'hunter_max_position', 600);

	// 1. Files: each within the cap, its SHA-256 the file's, the host's EntryFile.digest and the
	// hunt.entries frame's, and that frame written before any match starts in its round.
	{
		const bad: string[] = [];
		const expected = expectedFiles(ctx.seats.length, ctx.seats);
		let files = 0;
		for (const f of of('hunt.entries')) {
			const round = Number(f.body.round);
			const firstStart = of('hunt.match_start').find((s) => Number(s.body.round) === round);
			if (firstStart && firstStart.seq < f.seq) bad.push(`round ${round}: hunt.entries after a match started`);
			for (const seat of f.body.seats as Record<string, any>[]) {
				const want = expected.get(seat.seat_id);
				for (const file of seat.files as Record<string, any>[]) {
					files++;
					const slot = file.slot as 'trader' | 'hunter';
					const bytes = want?.[slot];
					if (!bytes) {
						bad.push(`${name(seat.seat_id)} ${slot}: no file expected`);
						continue;
					}
					if (bytes.length > CAP || Number(file.bytes) !== bytes.length) bad.push(`${name(seat.seat_id)} ${slot}: ${file.bytes} bytes, the file ${bytes.length}`);
					if (file.digest !== sha(bytes)) bad.push(`${name(seat.seat_id)} ${slot}: digest ${String(file.digest).slice(0, 12)}…, the file's ${sha(bytes).slice(0, 12)}…`);
					const kept = entryDigests.get(seat.seat_id)?.get(slot);
					if (entryDigests.has(seat.seat_id) && kept !== file.digest) bad.push(`${name(seat.seat_id)} ${slot}: the host kept ${String(kept).slice(0, 12)}…`);
					if (file.qualify !== 'loaded') bad.push(`${name(seat.seat_id)} ${slot}: ${file.qualify}`);
				}
			}
		}
		const firstEntries = of('hunt.entries')[0];
		const bracketFrame = of('hunt.bracket')[0];
		if (!firstEntries || !bracketFrame || bracketFrame.seq < firstEntries.seq) bad.push('round 1: hunt.entries is not before the draw');
		out.push(check('entry_files', files > 0 && bad.length === 0, `${files} files across ${of('hunt.entries').length} rounds, each within ${CAP} bytes, its SHA-256 equal to the file, the host's EntryFile.digest and hunt.entries, loaded, and written before its round's first match`, bad.slice(0, 4).join('; ') || 'no entries frame'));
	}

	// 2-4. Every market replayed from its fills and bleed.
	const replays: Replayed[] = [];
	const starts = of('hunt.match_start');
	const ends = of('hunt.match_end');
	const kos = of('hunt.knockout');
	{
		const bad: string[] = [];
		const hunterBad: string[] = [];
		const bleedBad: string[] = [];
		for (const s of starts) {
			const round = Number(s.body.round);
			const match = Number(s.body.match);
			const end = ends.find((e) => Number(e.body.round) === round && Number(e.body.match) === match);
			for (const market of ['a', 'b'] as const) {
				const fillsF = of('hunt.fills').find((f) => Number(f.body.round) === round && Number(f.body.match) === match && f.body.market === market);
				const stepsF = of('hunt.steps').find((f) => Number(f.body.round) === round && Number(f.body.match) === match && f.body.market === market);
				const where = `round ${round} match ${match} market ${market}`;
				if (!fillsF || !stepsF || !end) {
					bad.push(`${where}: fills, steps or end missing`);
					continue;
				}
				const r = replayMarket(fillsF.body.fills, stepsF.body.steps, s.body, s.body.settings, null);
				const trader = market === 'a' ? s.body.a : s.body.b;
				const hunter = s.body.accounts?.[market]?.hunter == null ? null : market === 'a' ? s.body.b : s.body.a;
				replays.push({ round, match, market, trader, hunter, ...r });
				const ko = kos.find((k) => Number(k.body.round) === round && Number(k.body.match) === match && k.body.market === market);
				if (ko) {
					if (r.firstBreach !== Number(ko.body.step)) bad.push(`${where}: knocked out at step ${ko.body.step}, the replay's first e < m at ${r.firstBreach}`);
					if (ko.body.seat_id !== trader) bad.push(`${where}: the knockout names ${name(ko.body.seat_id)}`);
				} else if (r.firstBreach !== null && r.firstBreach <= Number(end.body.step ?? boutSteps)) bad.push(`${where}: e < m at step ${r.firstBreach} and no knockout`);
				const endStep = Number(end.body.step ?? 0);
				for (const f of fillsF.body.fills as any[][]) {
					if (Number(f[0]) > endStep && end.body.step !== null) bad.push(`${where}: a fill at step ${f[0]} after the match ended at ${endStep}`);
				}
				const eq = market === 'a' ? end.body.equity_a : end.body.equity_b;
				if (eq !== null && big(eq) !== r.equityEnd) bad.push(`${where}: equity ${eq} at the end, replayed ${r.equityEnd}`);
				bleedBad.push(...r.bleedBad.map((b) => `${where} ${b}`));
				// The Hunter: notional, position and no fill after it was spent.
				if (hunter) {
					const h = end.body.hunters?.[market === 'a' ? 'b' : 'a'];
					if (r.hunterNotional > BigInt(notionalCap) * UNITS) hunterBad.push(`${where}: Hunter notional ${credits(r.hunterNotional)} over ${notionalCap}`);
					if (r.hunterMaxPos > posCap) hunterBad.push(`${where}: Hunter position ${r.hunterMaxPos} over ${posCap}`);
					if (h && big(h.notional_used) !== r.hunterNotional) hunterBad.push(`${where}: Hunter notional ${h.notional_used}, replayed ${r.hunterNotional}`);
					const spent = h?.spent as { step: number; cause: string } | null;
					if (spent) {
						const late = (fillsF.body.fills as any[][]).find((f) => Number(f[0]) > spent.step && (f[2] === 'hunter' || f[3] === 'hunter') && f[7] !== true);
						if (late) hunterBad.push(`${where}: a Hunter fill at step ${late[0]} after it was spent at ${spent.step}`);
						if (spent.cause === 'loss' && r.hunterLossBreach !== spent.step) hunterBad.push(`${where}: spent on loss at ${spent.step}, the replay's loss passes the cap at ${r.hunterLossBreach}`);
					} else if (r.hunterLossBreach !== null && r.hunterLossBreach < endStep) hunterBad.push(`${where}: the Hunter's loss passed its cap at step ${r.hunterLossBreach} and it was not spent`);
				}
			}
		}
		out.push(check('keeper_replay', replays.length > 0 && bad.length === 0, `${replays.length} markets replayed from hunt.fills and the bleed in hunt.steps: each knockout at the first step with e < m and no other; no fill after a match ended; every final equity equal to the replay`, bad.slice(0, 4).join('; ') || 'no markets'));
		out.push(check('hunter_caps', replays.length > 0 && hunterBad.length === 0, `every Hunter's fill notional within ${notionalCap}, its position within ${posCap}, its notional equal to hunt.match_end, no fill after it was spent, and every loss stop at the step its replayed loss passed the cap`, hunterBad.slice(0, 4).join('; ')));
		out.push(check('bleed', replays.length > 0 && bleedBad.length === 0, `every step's bleed equals bleed_bps × 10⁻⁴ × E0 × the shortfall of the replayed position (6.00 a step flat at the defaults)`, bleedBad.slice(0, 4).join('; ')));
	}

	// 5. Each decision follows section 2.
	{
		const bad: string[] = [];
		for (const e of ends) {
			const round = Number(e.body.round);
			const match = Number(e.body.match);
			const s = starts.find((x) => Number(x.body.round) === round && Number(x.body.match) === match);
			const k = kos.filter((x) => Number(x.body.round) === round && Number(x.body.match) === match);
			const where = `round ${round} match ${match}`;
			const by = String(e.body.by);
			if (by === 'bye' || by === 'walkover' || by === 'disqualified') continue;
			if (!s) {
				bad.push(`${where}: decided ${by} with no markets`);
				continue;
			}
			const a = s.body.a;
			const b = s.body.b;
			if (by === 'knockout') {
				if (k.length !== 1) bad.push(`${where}: knockout with ${k.length} knockout frames`);
				else {
					const loser = k[0]!.body.seat_id;
					if (e.body.winner !== (loser === a ? b : a)) bad.push(`${where}: ${name(e.body.winner)} won, ${name(loser)} was knocked out`);
					if (Number(e.body.step) !== Number(k[0]!.body.step)) bad.push(`${where}: ended at ${e.body.step}, knocked out at ${k[0]!.body.step}`);
				}
			} else if (by === 'double_knockout') {
				const ka = k.find((x) => x.body.market === 'a');
				const kb = k.find((x) => x.body.market === 'b');
				if (!ka || !kb) bad.push(`${where}: double knockout without two frames`);
				else {
					const left = unitsOf(ka.body.equity) * unitsOf(kb.body.maintenance);
					const right = unitsOf(kb.body.equity) * unitsOf(ka.body.maintenance);
					if (e.body.winner !== (left > right ? a : b) || left === right) bad.push(`${where}: double knockout to ${name(e.body.winner)}, margins ${left} against ${right}`);
				}
			} else if (by === 'tiebreak' && k.length) {
				// Both knocked out in one step with the same margin left: the better seed.
				const ka = k.find((x) => x.body.market === 'a');
				const kb = k.find((x) => x.body.market === 'b');
				if (!ka || !kb || Number(ka.body.step) !== Number(kb.body.step)) bad.push(`${where}: tiebreak after ${k.length} knockouts in different steps`);
				else if (unitsOf(ka.body.equity) * unitsOf(kb.body.maintenance) !== unitsOf(kb.body.equity) * unitsOf(ka.body.maintenance) || e.body.winner !== a) bad.push(`${where}: tiebreak on a double knockout to ${name(e.body.winner)} with unequal margins`);
			} else if (by === 'equity' || by === 'tiebreak') {
				if (k.length) bad.push(`${where}: decided ${by} after a knockout`);
				const ea = big(e.body.equity_a);
				const eb = big(e.body.equity_b);
				if (by === 'equity' && (ea === eb || e.body.winner !== (ea > eb ? a : b))) bad.push(`${where}: equity ${ea} against ${eb}, winner ${name(e.body.winner)}`);
				if (by === 'tiebreak' && (ea !== eb || e.body.winner !== a)) bad.push(`${where}: tiebreak with ${ea} against ${eb}`);
				if (by === 'equity' && Number(e.body.step) !== boutSteps) bad.push(`${where}: the bell at step ${e.body.step}`);
			}
		}
		const counts: Record<string, number> = {};
		for (const e of ends) counts[e.body.by] = (counts[e.body.by] ?? 0) + 1;
		out.push(check('decisions', ends.length > 0 && bad.length === 0, `${ends.length} matches decided as section 2 says: ${Object.entries(counts).map(([k, v]) => `${v} ${k}`).join(', ')}`, bad.slice(0, 4).join('; ')));
		out.push(check('knockout_and_bell', (counts.knockout ?? 0) + (counts.double_knockout ?? 0) > 0 && (counts.equity ?? 0) > 0, `${(counts.knockout ?? 0) + (counts.double_knockout ?? 0)} knockouts and ${counts.equity ?? 0} decisions on equity`, `knockouts ${counts.knockout ?? 0}, equity ${counts.equity ?? 0}`));
	}

	// 6. The bracket: n − 1 matches, positions by seed, winners advance with the better seed in
	// corner a, one champion, standings as section 8.
	{
		const bad: string[] = [];
		const br = of('hunt.bracket')[0]?.body;
		const seeds = (br?.seeds ?? []) as (string | null)[];
		const size = Number(br?.size ?? 0);
		const seedOf = (id: string | null) => (id ? seeds.indexOf(id) + 1 : 0);
		const order = positions(size);
		let pairs: [string | null, string | null][] = [];
		for (let i = 0; i < order.length; i += 2) {
			const x = Math.min(order[i]!, order[i + 1]!);
			const y = Math.max(order[i]!, order[i + 1]!);
			pairs.push([seeds[x - 1] ?? null, seeds[y - 1] ?? null]);
		}
		const exitRound = new Map<string, number>();
		let champion: string | null = null;
		const rounds = Math.log2(size);
		for (let r = 1; r <= rounds; r++) {
			const winners: (string | null)[] = [];
			for (const [k, [a, b]] of pairs.entries()) {
				const end = ends.find((e) => Number(e.body.round) === r && Number(e.body.match) === k + 1);
				if (!a && !b) {
					winners.push(null);
					continue;
				}
				if (!end) {
					bad.push(`round ${r} match ${k + 1}: no end`);
					winners.push(null);
					continue;
				}
				const start = starts.find((s) => Number(s.body.round) === r && Number(s.body.match) === k + 1);
				if (start && (start.body.a !== a || start.body.b !== b)) bad.push(`round ${r} match ${k + 1}: ${name(start.body.a)} v ${name(start.body.b)}, the bracket says ${name(a)} v ${name(b)}`);
				if (a && b && seedOf(a) > seedOf(b)) bad.push(`round ${r} match ${k + 1}: corner a is the worse seed`);
				const w = end.body.winner as string;
				if (w !== a && w !== b) bad.push(`round ${r} match ${k + 1}: ${name(w)} won and did not play`);
				const loser = w === a ? b : a;
				if (loser) exitRound.set(loser, r);
				winners.push(w);
				if (r === rounds) champion = w;
			}
			const next: [string | null, string | null][] = [];
			for (let i = 0; i < winners.length; i += 2) {
				const x = winners[i] ?? null;
				const y = winners[i + 1] ?? null;
				next.push(x && y && seedOf(y) < seedOf(x) ? [y, x] : !x ? [y, null] : [x, y]);
			}
			pairs = next;
		}
		const matchCount = ends.filter((e) => e.body.by !== 'bye').length;
		const seated = seeds.filter(Boolean).length;
		if (matchCount !== seated - 1) bad.push(`${matchCount} matches played for ${seated} teams`);
		// Section 8: champion 1, finalist 2, then by round of exit, later first, ties sharing.
		const key = (id: string) => (id === champion ? 99 : exitRound.get(id) ?? 0);
		for (const s of final.standings) {
			const k = key(s.seat_id);
			const rank = 1 + final.standings.filter((x) => key(x.seat_id) > k).length;
			if (s.rank !== rank) bad.push(`${name(s.seat_id)} ranked ${s.rank}, section 8 gives ${rank}`);
		}
		const summaryChampion = (results.at(-1)?.summary as { champion?: string } | undefined)?.champion;
		if (!champion || summaryChampion !== champion) bad.push(`champion ${name(champion)}, the summary says ${name(summaryChampion)}`);
		ctx.notes.champion = name(champion);
		out.push(check('bracket', bad.length === 0 && !!champion, `${matchCount} matches for ${seated} teams in ${rounds} rounds, pairings by seed position, winners through with the better seed in corner a; ${name(champion)} the one champion; standings as section 8`, bad.slice(0, 4).join('; ')));
	}

	// 7. Conservation in the record and in every organizer document.
	{
		const bad: string[] = [];
		const checks = of('hunt.checks');
		for (const c of checks) if (String(c.body.cash_sum) !== '0' || Number(c.body.positions_net) !== 0 || c.body.crowd?.ok !== true) bad.push(`round ${c.body.round} match ${c.body.match} ${c.body.market} step ${c.body.step}: cash ${c.body.cash_sum}, net ${c.body.positions_net}`);
		const watch = ctx.notes.watch as unknown as Watch | undefined;
		if (watch?.bad.length) bad.push(...watch.bad.map((b) => `live: ${b}`));
		for (const r of results) if ((r.summary as { ledger_ok?: boolean }).ledger_ok !== true) bad.push(`${r.label}: ledger_ok false`);
		out.push(check('ledgers', checks.length > 0 && (watch?.samples ?? 0) > 0 && bad.length === 0, `${checks.length} check frames with cash 0 and positions net 0; ${watch?.samples ?? 0} organizer documents with every market and the crowd balanced and the pools on show equal to their stakes (${watch?.odds ?? 0} with odds on show)`, bad.slice(0, 4).join('; ') || 'nothing sampled'));
	}

	// 8. The crowd, replayed from hunt.crowd: pools, payouts pro rata, refunds when nobody called
	// it, the bracket pool to the top score with ties split; picks and brackets only while open.
	{
		const bad: string[] = [];
		const balances = new Map<string, number>();
		const pools = new Map<string, { spectator: string; seat: string; stake: number }[]>();
		let house = 0;
		let picks = 0;
		let payouts = 0;
		let refunds = 0;
		const entries = new Map<string, string[]>();
		let bracketPool = 0;
		const bal = (id: string) => balances.get(id) ?? crowdStart;
		const crowd = of('hunt.crowd');
		const ended = new Map(ends.map((e) => [`${e.body.round}/${e.body.match}`, e]));
		const closedAt = new Map(evs.filter((e) => e.kind === 'picks_closed').map((e) => [`${roundAt(frames, e.seq)}/${e.data.match}`, e]));
		const firstClose = evs.find((e) => e.kind === 'picks_closed');
		for (const f of crowd) {
			const c = f.body;
			if (c.kind === 'pick') {
				picks++;
				const key = `${c.round}/${c.match}`;
				balances.set(c.spectator_id, bal(c.spectator_id) - Number(c.stake));
				if (bal(c.spectator_id) < 0) bad.push(`pick ${c.pick_id}: below zero`);
				(pools.get(key) ?? pools.set(key, []).get(key)!).push({ spectator: c.spectator_id, seat: c.seat_id, stake: Number(c.stake) });
				const closed = closedAt.get(key);
				if (closed && f.seq > closed.seq) bad.push(`pick ${c.pick_id} after match ${c.match}'s picks closed`);
				const end = ended.get(key);
				if (end && f.seq > end.seq) bad.push(`pick ${c.pick_id} after match ${c.match} ended`);
			} else if (c.kind === 'bracket') {
				if (!entries.has(c.spectator_id)) {
					if (Number(c.paid) !== bracketFee) bad.push(`bracket ${c.entry_id}: paid ${c.paid}`);
					balances.set(c.spectator_id, bal(c.spectator_id) - bracketFee);
					bracketPool += bracketFee;
				} else if (Number(c.paid) !== 0) bad.push(`bracket ${c.entry_id}: a resend paid ${c.paid}`);
				entries.set(c.spectator_id, c.picks);
				if (firstClose && f.seq > firstClose.seq) bad.push(`bracket ${c.entry_id} after round 1's picks closed`);
			} else if (c.kind === 'payout' || c.kind === 'refund') {
				const key = `${c.round}/${c.match}`;
				const list = pools.get(key) ?? [];
				const pool = list.reduce((a, b) => a + b.stake, 0);
				if (Number(c.pool) !== pool) bad.push(`match ${key}: pool ${c.pool}, replayed ${pool}`);
				const end = ended.get(key);
				const winner = end?.body.winner;
				if (c.winner !== winner) bad.push(`match ${key}: settled to ${name(c.winner)}, the end says ${name(winner)}`);
				const onWinner = list.filter((x) => x.seat === winner).reduce((a, b) => a + b.stake, 0);
				const refund = ['walkover', 'bye', 'disqualified'].includes(String(end?.body.by)) || onWinner === 0;
				const expectPaid: Record<string, number> = {};
				const expectRefund: Record<string, number> = {};
				if (refund) for (const x of list) expectRefund[x.spectator] = (expectRefund[x.spectator] ?? 0) + x.stake;
				else for (const x of list.filter((y) => y.seat === winner)) expectPaid[x.spectator] = (expectPaid[x.spectator] ?? 0) + Math.floor((pool * x.stake) / onWinner);
				const same = (x: Record<string, number>, y: Record<string, unknown>) => JSON.stringify(Object.entries(x).sort()) === JSON.stringify(Object.entries(y ?? {}).map(([k, v]) => [k, Number(v)]).sort());
				if (!same(expectPaid, c.paid) || !same(expectRefund, c.refunded)) bad.push(`match ${key}: paid ${JSON.stringify(c.paid)} refunded ${JSON.stringify(c.refunded)}, replayed ${JSON.stringify(expectPaid)} and ${JSON.stringify(expectRefund)}`);
				const paidSum = Object.values(expectPaid).reduce((a, b) => a + b, 0);
				for (const [s, v] of Object.entries(expectPaid)) balances.set(s, bal(s) + v);
				for (const [s, v] of Object.entries(expectRefund)) balances.set(s, bal(s) + v);
				const remainder = refund ? 0 : pool - paidSum;
				if (Number(c.remainder) !== remainder) bad.push(`match ${key}: remainder ${c.remainder}, replayed ${remainder}`);
				house += remainder;
				pools.delete(key);
				if (refund) refunds++;
				else payouts++;
			} else if (c.kind === 'bracket_payout') {
				const scores: Record<string, number> = {};
				for (const [s, list] of entries) scores[s] = bracketScore(list, ends, ctx.seats.length);
				const theirs = (c.scores ?? {}) as Record<string, number>;
				if (JSON.stringify(Object.entries(scores).sort()) !== JSON.stringify(Object.entries(theirs).map(([k, v]) => [k, Number(v)]).sort())) bad.push(`bracket scores ${JSON.stringify(theirs)}, recomputed ${JSON.stringify(scores)}`);
				const top = Math.max(...Object.values(scores));
				const winners = Object.keys(scores).filter((s) => scores[s] === top);
				const share = Math.floor(bracketPool / winners.length);
				const expectPaid = Object.fromEntries(winners.map((w) => [w, share]));
				if (Number(c.pool) !== bracketPool) bad.push(`bracket pool ${c.pool}, replayed ${bracketPool}`);
				if (JSON.stringify(Object.entries(expectPaid).sort()) !== JSON.stringify(Object.entries(c.paid ?? {}).map(([k, v]) => [k, Number(v)]).sort())) bad.push(`bracket paid ${JSON.stringify(c.paid)}, recomputed ${JSON.stringify(expectPaid)}`);
				if (Number(c.remainder) !== bracketPool - share * winners.length) bad.push(`bracket remainder ${c.remainder}`);
				for (const w of winners) balances.set(w, bal(w) + share);
				house += bracketPool - share * winners.length;
				ctx.notes.bracket_payout = { pool: bracketPool, entries: entries.size, top, winners: winners.map((w) => spectatorNames.get(w) ?? w), share, remainder: bracketPool - share * winners.length } as unknown as Json;
				bracketPool = 0;
			}
		}
		if (pools.size) bad.push(`${pools.size} pools never settled`);
		if (entries.size > 0 && !crowd.some((f) => f.body.kind === 'bracket_payout')) bad.push('no bracket payout');
		// Picks close when the page says: pick_steps into the bout.
		const late: string[] = [];
		for (const e of evs.filter((x) => x.kind === 'picks_closed')) {
			const want = picksMs + pickSteps * stepMs;
			if (Math.abs(e.at_ms - want) > 3 * stepMs) late.push(`match ${e.data.match} closed at ${e.at_ms} ms, the page says ${want}`);
		}
		bad.push(...late);
		const summary = results.reduce((acc, r) => {
			const c = (r.summary as { crowd?: { staked?: number; paid_out?: number; refunded?: number } }).crowd ?? {};
			acc.staked += Number(c.staked ?? 0);
			return acc;
		}, { staked: 0 });
		const staked = crowd.filter((f) => f.body.kind === 'pick').reduce((a, f) => a + Number(f.body.stake), 0);
		if (summary.staked !== staked) bad.push(`the summaries say ${summary.staked} staked, the frames ${staked}`);
		ctx.notes.crowd = { picks, staked, payouts, refunds, house, brackets: entries.size } as unknown as Json;
		out.push(check('crowd', picks > 0 && bad.length === 0, `${picks} picks (${staked} chips) replayed into ${payouts} payouts pro rata and ${refunds} refunds; ${entries.size} brackets for ${bracketFee} each paid to the top score, ties split; picks closed ${pickSteps} steps into each bout and none came after; the crowd house took ${house}`, bad.slice(0, 4).join('; ') || 'no picks'));
	}

	// 9. Model calls: none late, invalid or failed.
	{
		const acts = of('hunt.actions');
		const sum = (k: string) => acts.reduce((a, f) => a + Number(f.body.faults?.[k] ?? 0), 0);
		const calls = acts.reduce((a, f) => a + Number(f.body.calls ?? 0), 0);
		const watch = ctx.notes.watch as unknown as Watch | undefined;
		const slow = Object.entries(watch?.timing ?? {}).sort((a, b) => b[1].max_micros - a[1].max_micros)[0];
		const slowest = slow ? { model: slow[0], micros: slow[1].max_micros } : null;
		ctx.notes.calls = { calls, late: sum('late'), invalid: sum('invalid'), failed: sum('failed'), slowest } as unknown as Json;
		out.push(check('no_late_calls', calls > 0 && sum('late') + sum('invalid') + sum('failed') === 0, `${calls} model calls, none late, invalid or failed; slowest ${slowest?.micros ?? '?'} µs (${slowest?.model ?? '?'}) against a ${setting(ctx, final, 'deadline_ms', 50)} ms deadline`, `${sum('late')} late, ${sum('invalid')} invalid, ${sum('failed')} failed of ${calls}`));
	}

	// 10. The uploads were refused as expected, then passed.
	{
		const wrong = dance.filter((d) => !d.got.startsWith(d.expect));
		out.push(check('entry_refusals', dance.length === 3 && wrong.length === 0, `Hunter file in the Trader slot: ${dance[0]?.got}; 200 KiB in the Hunter slot: ${dance[1]?.got}; fixed: ${dance[2]?.got}`, wrong.map((d) => `${d.what}: expected ${d.expect}, got ${d.got}`).join('; ') || `${dance.length} uploads tried`));
	}

	// 11. The void: the voided attempt is the start of its re-run, frame for frame; the crowd's
	// chips, picks and brackets came back.
	{
		const bad: string[] = [];
		const v = ctx.notes.void as Record<string, any> | undefined;
		if (!v || voidSeqs.length !== 1) bad.push(`${voidSeqs.length} voids on the record`);
		const kinds = ['hunt.entries', 'hunt.bracket', 'hunt.path_commit', 'hunt.match_start', 'hunt.fills', 'hunt.steps', 'hunt.knockout', 'hunt.actions', 'hunt.match_end'];
		const counts: string[] = [];
		for (const kind of kinds) {
			const a = voided.filter((f) => f.kind === kind).map((f) => JSON.stringify(f.body));
			const b = frames.filter((f) => f.kind === kind && (f.body.round === undefined || Number(f.body.round) === 1)).map((f) => JSON.stringify(f.body));
			if (a.length) counts.push(`${a.length} ${kind}`);
			const at = a.findIndex((x, i) => x !== b[i]);
			if (at >= 0) bad.push(`${kind}: the voided attempt's frame ${at + 1} differs from the re-run's`);
		}
		const voidFrame = of('hunt.crowd', voided).find((f) => f.body.kind === 'void') ?? of('hunt.crowd', all).find((f) => f.body.kind === 'void');
		const voidedPicks = of('hunt.crowd', voided).filter((f) => f.body.kind === 'pick');
		const voidedBrackets = of('hunt.crowd', voided).filter((f) => f.body.kind === 'bracket');
		if (voidedPicks.length === 0 || voidedBrackets.length === 0) bad.push(`the voided attempt had ${voidedPicks.length} picks and ${voidedBrackets.length} brackets: nothing to give back`);
		const lost = [...afterVoid.entries()].filter(([, s]) => s.balance !== crowdStart || s.picks !== 0 || s.bracket);
		if (lost.length) bad.push(`after the void ${lost.length} spectators did not start again from ${crowdStart} with no picks and no bracket (${lost.slice(0, 2).map(([id, s]) => `${spectatorNames.get(id) ?? id}: ${s.balance}`).join(', ')})`);
		const spentBefore = [...beforeVoid.values()].filter((s) => s.balance < crowdStart).length;
		const watch = ctx.notes.watch as unknown as Watch | undefined;
		const c = watch?.crowd_after_void;
		if (!c || c.pools !== 0 || c.bracket_pool !== 0 || c.house !== 0) bad.push(`the crowd ledger after the void: ${JSON.stringify(c)}`);
		if (!watch?.bracket_after_void || watch.bracket_after_void.entries !== 0 || watch.bracket_after_void.pool !== 0) bad.push(`brackets after the void: ${JSON.stringify(watch?.bracket_after_void)}`);
		if (afterVoid.size < 10) bad.push(`only ${afterVoid.size} spectators seen after the void`);
		ctx.notes.void_check = { void_frame: voidFrame ? 'on the record' : 'not on the record: the host drops what a cancelled stage writes after the cancel', voided_picks: voidedPicks.length, voided_brackets: voidedBrackets.length, spectators_seen_after: afterVoid.size, spectators_down_before: spentBefore } as unknown as Json;
		out.push(check('void_and_rerun', bad.length === 0, `round 1 voided at step ${v?.at_step} (${v?.matches_over ?? 0} matches already over) and started again: the voided attempt's ${counts.join(', ')} equal the start of the re-run byte for byte; its ${voidedPicks.length} picks and ${voidedBrackets.length} bracket entries undone, every one of ${afterVoid.size} spectators back to ${crowdStart} chips with no pick and no bracket, pools, bracket pool and crowd house at 0`, bad.slice(0, 4).join('; ')));
	}

	// 12. The pause held everything; no game frame while paused; it ran on after.
	{
		const p = ctx.notes.pause as { at: PauseSample | null; held: PauseSample | null; before_resume: PauseSample | null; after_resume: PauseSample | null } | undefined;
		const phases = ctx.record.filter((f) => f.kind === 'phase_changed').map((f) => ({ seq: f.seq, body: f.body as { by?: string; to?: string } }));
		const paused = phases.find((f) => f.body.to === 'paused');
		const resumed = phases.find((f) => paused && f.seq > paused.seq && f.body.by === 'resume');
		const bad: string[] = [];
		if (!p?.held || !p.before_resume || !p.after_resume) bad.push('the organizer did not sample the pause');
		else {
			const { held, before_resume: b, after_resume: a } = p;
			if (held.clock_ms !== b.clock_ms || held.stage_ends_in_ms !== b.stage_ends_in_ms) bad.push(`the clock moved while paused (${held.clock_ms} → ${b.clock_ms})`);
			if (held.step !== b.step || held.points !== b.points || held.marks.join() !== b.marks.join()) bad.push(`steps ran while paused (step ${held.step} → ${b.step})`);
			if (held.pools.join() !== b.pools.join()) bad.push('pools moved while paused');
			if (!(a.clock_ms > b.clock_ms && a.step > b.step)) bad.push('the round did not run on after the resume');
		}
		if (!paused || !resumed) bad.push('the record lacks the pause or the resume');
		else {
			const inside = ctx.record.filter((f) => f.seq > paused.seq && f.seq < resumed.seq && f.kind === 'game');
			if (inside.length) bad.push(`${inside.length} game frames while paused (${(inside[0]!.body as { kind?: string }).kind})`);
		}
		out.push(check('pause_holds', bad.length === 0, `paused in round ${p?.held?.round} at step ${p?.held?.step} (${clock(p?.held?.clock_ms ?? 0)}) for three seconds on the live server: clock, step, marks, series and pools held, no game frame while paused; it ran on after the resume`, bad.join('; ')));
	}

	// 13. Mistakes refused as expected; the featured match; the ruling.
	{
		const tried = [...((ctx.notes.heckler ?? []) as unknown as Tried[]), ...((ctx.notes.organizer_mistakes ?? []) as unknown as Tried[])];
		const wrong = tried.filter((t) => t.got !== t.expect);
		const expected = ['bad_bracket', 'unknown_match', 'unknown_seat', 'bad_stake', 'insufficient', 'forbidden', 'picks_closed', 'bracket_closed', 'match_over', 'not_in_bout', 'bad_text', 'seat_out'];
		const missing = expected.filter((e) => !tried.some((t) => t.expect === e));
		out.push(check('bad_actions_refused', wrong.length === 0 && missing.length === 0, `${tried.filter((t) => t.expect !== 'ok').length} deliberate mistakes each refused with the expected error (${[...new Set(tried.filter((t) => t.expect !== 'ok').map((t) => t.expect))].join(', ')}); the organizer's own actions went through`, [...wrong.map((t) => `${t.who} ${t.what}: expected ${t.expect}, got ${t.got}`), ...(missing.length ? [`never tried: ${missing.join(', ')}`] : [])].slice(0, 4).join('; ')));
		const f = ctx.notes.featured as Record<string, any> | undefined;
		const okFeature = f?.shown_after_organizer?.match === 2 && f?.shown_after_organizer?.by === 'organizer' && f?.shown_after_auto?.by === 'auto';
		out.push(check('featured', okFeature, `the organizer featured match 2 and the page showed it, then handed back to auto (now match ${f?.shown_after_auto?.match})`, `featured after the organizer ${JSON.stringify(f?.shown_after_organizer)}, after auto ${JSON.stringify(f?.shown_after_auto)}`));
		const ruling = evs.find((e) => e.kind === 'ruling' && e.text.startsWith('Semi-final rules'));
		out.push(check('ruling', !!ruling, `the organizer's ruling is on the record at ${clock(ruling?.at_ms ?? 0)}`, 'no organizer ruling in the record'));
	}

	// 14. The whole match in under ten minutes.
	{
		const minutes = (Date.now() - startedAt) / 60_000;
		out.push(check('under_ten_minutes', minutes < 10, `the match took ${minutes.toFixed(1)} minutes, the void and re-run included`, `the match took ${minutes.toFixed(1)} minutes`));
	}

	// ---- Numbers for the summary: every match, how it ended, the Hunters, the crowd.
	ctx.notes.matches = ends.map((e) => {
		const round = Number(e.body.round);
		const match = Number(e.body.match);
		const s = starts.find((x) => Number(x.body.round) === round && Number(x.body.match) === match);
		const hunters: Record<string, Json> = {};
		for (const corner of ['a', 'b'] as const) {
			const h = e.body.hunters?.[corner];
			const seat = corner === 'a' ? s?.body.a : s?.body.b;
			if (!seat) continue;
			hunters[name(seat)] = h ? { used: Math.round(credits(big(h.notional_used))), max_position: h.max_abs_position, max_loss: Math.round(credits(big(h.max_loss))), stopped: h.spent ? `${h.spent.cause} at step ${h.spent.step}` : `match ended (${e.body.by}) at step ${e.body.step}` } : 'no Hunter';
		}
		return { round, match, a: name(s?.body.a), b: name(s?.body.b), winner: name(e.body.winner), by: e.body.by, step: e.body.step, equity_a: e.body.equity_a === null ? null : Math.round(credits(big(e.body.equity_a))), equity_b: e.body.equity_b === null ? null : Math.round(credits(big(e.body.equity_b))), hunters } as unknown as Json;
	}) as unknown as Json;
	return out;
}

/** The round a frame belongs to: the last stage_started event at or before it. */
function roundAt(frames: Frame[], seq: number): number {
	let round = 1;
	for (const f of frames) {
		if (f.seq > seq) break;
		if (f.kind === 'doc_event' && f.body.event?.kind === 'stage_started') round = Number(f.body.event.data?.round ?? round);
	}
	return round;
}

/** A bracket entry's points: a right round-r pick scores 2^(r−1). */
function bracketScore(picks: string[], ends: Frame[], seats: number): number {
	const size = Math.max(2, 2 ** Math.ceil(Math.log2(Math.max(2, seats))));
	let points = 0;
	let offset = 0;
	for (let r = 1, matches = size / 2; matches >= 1; r++, matches /= 2) {
		for (let k = 0; k < matches; k++) {
			const end = ends.find((e) => Number(e.body.round) === r && Number(e.body.match) === k + 1);
			if (end && picks[offset + k] === end.body.winner) points += 2 ** (r - 1);
		}
		offset += matches;
	}
	return points;
}

// ---- The determinism replay ---------------------------------------------------------------------

/** The frames that must repeat byte for byte. */
const SAME = ['hunt.match_start', 'hunt.fills', 'hunt.steps', 'hunt.knockout', 'hunt.actions', 'hunt.match_end'];

async function replayCheck(ctx: Ctx, final: MatchAdminView): Promise<CheckResult[]> {
	const name = 'determinism';
	if (final.phase !== 'finished') return [fail(name, `the first run ended ${final.phase}; nothing to repeat`)];
	const api = ctx.api;
	const lastVoid = voids(ctx.record).at(-1) ?? -1;
	const frames1 = gameFrames(ctx.record).filter((f) => f.seq > lastVoid);
	const started = Date.now();
	let feed: Feed | null = null;
	// The pace is not the market: the page defines it per step, so the replay runs faster.
	const settings: Settings = { ...ctx.settings, step_ms: 100, picks_s: 2, result_s: 1 };
	try {
		const created = await api.createMatch({ name: `${final.name} (replay)`, game: GAME, settings, tags: ['harness', 'replay'] });
		const id = created.id;
		const opened = await api.action(id, 'open_registration');
		const seated = await seatRoster(api, id, opened.join_code!, ctx.seats.length, null, () => {});
		const ids1 = ctx.seats.map((s) => s.seat_id).join();
		if (seated.map((s) => s.seat_id).join() !== ids1) return [fail(name, `the replay seated ${seated.map((s) => s.seat_id).join()}, the run ${ids1}`)];
		feed = new Feed(api.base, id, { label: 'replay' });
		await feed.whenReady();
		const deadline = Date.now() + 4 * scenario.stageTimeoutMs(settings);
		for (let stage = 0; stage < 8; stage++) {
			const view = await api.adminMatch(id);
			if (view.phase === 'finished' || view.phase === 'cancelled') break;
			await api.action(id, 'lock');
			await api.action(id, 'start');
			while (true) {
				const phase = (await api.adminMatch(id)).phase;
				if (phase === 'intermission' || phase === 'finished' || phase === 'cancelled') break;
				if (Date.now() > deadline) throw new Error('the replay overran its timeout');
				await Bun.sleep(250);
			}
		}
		const final2 = await api.adminMatch(id);
		const text = await api.record(id);
		const chain = verifyRecord(text);
		const record2 = text.split('\n').filter(Boolean).map((line) => JSON.parse(line)) as RecordFrame[];
		const frames2 = gameFrames(record2);
		const bad: string[] = [];
		if (!chain.ok) bad.push(`the replay's record does not verify: ${chain.error}`);
		const counts: string[] = [];
		for (const kind of SAME) {
			const a = frames1.filter((f) => f.kind === kind).map((f) => JSON.stringify(f.body));
			const b = frames2.filter((f) => f.kind === kind).map((f) => JSON.stringify(f.body));
			counts.push(`${a.length} ${kind}`);
			const at = a.findIndex((x, i) => x !== b[i]);
			if (a.length !== b.length || at >= 0) bad.push(`${kind}: ${a.length} against ${b.length} frames${at >= 0 ? `, first difference at frame ${at + 1}` : ''}`);
		}
		if (JSON.stringify(final.standings) !== JSON.stringify(final2.standings)) bad.push('the standings differ');
		ctx.notes.replay = { match: id, seconds: Math.round((Date.now() - started) / 1000) } as unknown as Json;
		return [check(name, bad.length === 0, `a second match with the same seed and entries, no pause and no void, at 100 ms a step: ${counts.join(', ')} and the standings equal the first run's byte for byte`, bad.slice(0, 4).join('; '))];
	} catch (error) {
		return [fail(name, `the replay failed: ${(error as Error).message}`)];
	} finally {
		feed?.close();
	}
}
