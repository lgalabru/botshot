// Paper Trail (docs/games/paper-trail.md): six fictional companies trade on the exchange; each
// round a committed lottery secretly makes a few traders insiders, who pick a company from a
// shortlist of two and an event, and trade on it. Teams enter readers, ONNX files that read the
// tape and rewrite a 1 KB case file of probabilities. If the readers' pooled belief in an
// insider's event stays over the line, the insider is busted and its profit goes to the pot.
// No language model is called: `--model` means nothing here.
//
// The field: the five house readers and `Fixer`, a team that joins with the code first (so it is
// seat 1) and uploads a text file, the Stop Hunt sample, a 300 KiB file and then Flow reader's
// file; each refusal is checked. With `--seats 7` or `8`, Copycat and Doubter upload Whale
// watcher's and Skeptic's files. `PAPER_TRAIL_FILES=<dir>` seats only teams instead, each
// uploading the next `.onnx` file of the directory: the start-of-stage measurement with files
// near the size cap.
//
// The crowd: 30 spectators act (22 from the runner's crowd and 8 "phones" the scenario drives
// itself, so a drawn one can be filmed at phone width), with the game's backfill to 100. Of
// every 30, 20 tap at random every 8–20 s, 6 follow the room's hottest cell, 4 fade it; the first
// opts out in the warm-up. A drawn spectator chooses after 3–15 s and trades its event obviously
// (50 lots every 3 s) or carefully (20 every 20 s), alternately, the first drawn obviously; round
// 1's slot 1 makes every chooser's mistake first and round 2's slot 1 chooses too late. The same
// crowd plays in `paper_trail_sim sweep`, so a sweep measures this room.
//
// Live roles: the organizer posts a ruling, pauses once with nothing over the line and once while
// an insider's cell is over the line and its hold is counting, and draws each organizer error; a
// heckler with four accounts draws every spectator error a live server can give; an early bird
// taps from the first instant of the stage. After the match a second short match uses
// `end_round`, `forfeit` and `disqualify`, each checked from its record.
//
// The checks: `paper_trail_sim verify` reruns every reader call and rechecks what needs the model
// runner, each of its checks reported as its own; the arithmetic is recomputed here as well
// (ledger, closes, forfeits and pot shares, insiders' profits from the tape, the people's
// ranking, bust windows from the pooled belief, lotteries redrawn from their opened seeds,
// choices opened to their commitments); and no public, replay or other spectator's document
// holds an insider, a choice or a true cell before it is out.

import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { Api, ApiFailure } from '../api.ts';
import type { Json, MatchAdminView, ModuleEntry, Settings } from '../contract.ts';
import { crowdName } from '../crowd.ts';
import { Feed } from '../feed.ts';
import { verifyRecord } from '../record.ts';
import { rng as makeRng } from '../rng.ts';
import type { ActionBody, CheckResult, Ctx, Puppet, PuppetCtx, Scenario, SpectatorView, StillView } from '../scenario.ts';
import { REPO } from '../server.ts';

// ---- The game's fixed tables --------------------------------------------------------------------

const TICKERS = ['HALO', 'MRSH', 'KITE', 'PLUM', 'VOLT', 'ORCA'];
const COMPANIES = TICKERS.length;
const OUTCOMES = ['none', 'ipo_filing', 'product_launch', 'earnings_beat', 'earnings_miss', 'merger', 'recall'];
const JUMPS = [0, 0.15, 0.1, 0.08, -0.12, 0.2, -0.15];
const outcomeIndex = (key: string) => OUTCOMES.indexOf(key);

const HOUSE_DIR = join(REPO, 'crates/botshot-games/src/paper_trail/house');
const SAMPLE = join(REPO, 'crates/botshot-runner/samples/hold.onnx');
const SIM = join(REPO, 'target/release/examples/paper_trail_sim');

const HOUSES: { id: string; label: string }[] = [
	{ id: 'prior', label: 'Prior' },
	{ id: 'flow_reader', label: 'Flow reader' },
	{ id: 'whale_watcher', label: 'Whale watcher' },
	{ id: 'hothead', label: 'Hothead' },
	{ id: 'skeptic', label: 'Skeptic' }
];

const houseFile = (id: string) => new Uint8Array(readFileSync(join(HOUSE_DIR, `${id}.onnx`)));
const sha = (bytes: Uint8Array | string) => createHash('sha256').update(bytes).digest('hex');
const errName = (message: string) => /: ([a-z_]+):/.exec(message)?.[1] ?? message.slice(0, 80);
const failureOf = (error: unknown) => (error instanceof ApiFailure ? errName(error.message) : String(error));

/** Who sits where: a team uploads `file`; a house seat is added by the organizer. */
type Slot = { team: string; file: () => Uint8Array; fileName: string; dance?: boolean } | { house: string; label: string };

function roster(n: number): Slot[] {
	const heavy = process.env.PAPER_TRAIL_FILES;
	if (heavy) {
		// Only teams, each with the next heavy file: the start of the stage with near-cap files.
		const files = readdirSync(heavy).filter((f) => f.endsWith('.onnx')).sort();
		if (!files.length) throw new Error(`PAPER_TRAIL_FILES has no .onnx files`);
		return Array.from({ length: n }, (_, i) => {
			const f = files[i % files.length]!;
			return { team: i === 0 ? 'Fixer' : `Team ${i + 1}`, file: () => new Uint8Array(readFileSync(join(heavy, f))), fileName: f, dance: i === 0 };
		});
	}
	const out: Slot[] = [{ team: 'Fixer', file: () => houseFile('flow_reader'), fileName: 'flow_reader.onnx', dance: true }];
	for (const h of HOUSES) out.push({ house: h.id, label: h.label });
	out.push({ team: 'Copycat', file: () => houseFile('whale_watcher'), fileName: 'whale_watcher.onnx' });
	out.push({ team: 'Doubter', file: () => houseFile('skeptic'), fileName: 'skeptic.onnx' });
	return out.slice(0, n);
}

// ---- The live document, as far as the harness reads it ------------------------------------------

interface Company {
	ticker: string;
	price: number;
	story: { event: string; jump_pct: number; at_ms: number } | null;
}

interface Pub {
	clock: { phase: string; label: string; ends_in_ms: number | null; stage_ends_in_ms: number | null };
	round: number;
	rounds: number;
	companies: Company[];
	insiders: { count: number; chosen: number; busted: number };
	threshold: number;
	hold_ms: number;
	hot: { company: number; outcome: number; pooled: number; over_ms: number }[];
	seats: { seat_id: string; name: string; status: string; score: number }[];
	tape: { id: number }[];
	crowd: { real: number; real_active: number; backfill: number; pot: number };
	reveal: Json | null;
}

interface Insider {
	round: number;
	slot: number;
	shortlist: [number, number];
	choose_ends_in_ms: number | null;
	choice: { company: number; event: string; by: string; commitment: string } | null;
	danger: { pooled: number; threshold: number; over_ms: number; bust_in_ms: number | null } | null;
	busted: boolean;
}

interface Mine {
	spectator_id: string;
	trader: string;
	cash: number;
	equity: number;
	positions: { company: number; size: number }[];
	max_lots: number[];
	taps_left: number;
	opted_out: boolean;
	insider: Insider | null;
}

interface AdminPart {
	lottery: { round: number; seed: string; insiders: { slot: number; trader: string; spectator_id: string | null; shortlist: number[]; choice: { company: number; event: string } | null; pooled: number; over_ms: number }[] };
	ledger: { cash_sum: number; positions_net: number[]; ok: boolean };
}

const pubOf = (doc: { public: Json } | null | undefined) => (doc?.public ?? null) as Pub | null;

// ---- The crowd ------------------------------------------------------------------------------------

type Habit = 'random' | 'follow' | 'fade';
/** Of every 30 spectators, 20 random, 6 followers and 4 faders, as `paper_trail_sim` plays them. */
const habitOf = (i: number): Habit => (i % 30 < 20 ? 'random' : i % 30 < 26 ? 'follow' : 'fade');

interface Person {
	index: number;
	habit: Habit;
	nextMs: number;
	optsOut: boolean;
	round: number;
	script: number;
	styled: boolean;
	chooseAt: number | null;
	obvious: boolean;
}

/** Run state the checks and stills read; reset in `setup`. */
const state = {
	people: new Map<string, Person>(),
	byName: new Map<string, number>(),
	runnerCrowd: 22,
	drawn: 0,
	/** Per drawn spectator, `round/trader`: whether it traded obviously. */
	styles: new Map<string, boolean>(),
	/** Every error a crowd spectator was answered with, by name. */
	crowdErrors: new Map<string, number>(),
	optedOut: [] as string[],
	phones: [] as { spectator_id: string; token: string; name: string; index: number }[],
	/** Stills the phones asked for, waiting for the next public message. */
	phoneShots: [] as string[],
	shot: new Set<string>(),
	seal: { docs: 0, mine: 0, bad: [] as string[], own: new Map<string, Set<string>>() },
	uploads: [] as { what: string; expect: string; got: string }[],
	digests: new Map<string, string>(),
	seated: [] as { seat_id: string; name: string; token: string | null; house: string | null; file: Uint8Array | null }[],
	early: null as { spectator_id: string; token: string } | null,
	heckleTokens: [] as string[]
};

const DANGER_FRACTION = 0.7;

function held(mine: Mine, c: number): number {
	return mine.positions.find((p) => p.company === c)?.size ?? 0;
}

/** The largest size up to `wanted` under the cap and inside the free margin, as a person reads both
 *  off the screen; null if nothing fits. */
function fits(pub: Pub, mine: Mine, c: number, buy: boolean, wanted: number): number | null {
	const h = held(mine, c) * (buy ? 1 : -1);
	const room = (mine.max_lots[c] ?? 0) - h;
	const price = (k: number) => pub.companies[k]?.price ?? 0;
	let used = 0;
	for (let k = 0; k < COMPANIES; k++) used += 0.5 * Math.abs(held(mine, k)) * price(k);
	const free = mine.equity - used;
	const need = (size: number) => 0.5 * size * price(c) * 1.02;
	return [50, 20, 5].find((s) => s <= wanted && s <= room && ((h < 0 && s <= -h) || need(s) <= free)) ?? null;
}

function hottest(pub: Pub): [number, number] | null {
	let best: Pub['hot'][number] | null = null;
	for (const h of pub.hot ?? []) if (!best || h.pooled > best.pooled) best = h;
	return best ? [best.company, best.outcome] : null;
}

function person(id: string, name: string, view: { rng: { next(): number } }): Person {
	let p = state.people.get(id);
	if (!p) {
		const index = state.byName.get(name) ?? state.people.size;
		p = { index, habit: habitOf(index), nextMs: Date.now() + 1000 + Math.floor(view.rng.next() * 8000), optsOut: index === 0, round: 0, script: 0, styled: false, chooseAt: null, obvious: false };
		state.people.set(id, p);
	}
	return p;
}

/** One spectator's turn: the same rules as `paper_trail_sim`'s crowd. */
function crowdAct(view: SpectatorView): ActionBody[] {
	const pub = pubOf(view.doc);
	const mine = view.mine as Mine | null;
	if (!pub || !mine) return [];
	const p = person(view.spectator_id, view.name, view);
	const now = Date.now();
	const phase = pub.clock.phase;
	const open = phase === 'warmup' || phase === 'trading';
	const rand = (n: number) => Math.floor(view.rng.next() * n);
	const due = p.nextMs <= now;
	const out: ActionBody[] = [];
	const insider = mine.insider;
	if (p.optsOut && phase === 'warmup') {
		p.optsOut = false;
		state.optedOut.push(view.spectator_id);
		return [{ type: 'opt_out', out: true }];
	}
	if (phase === 'trading' && insider && !insider.busted) {
		const role = insider.round === 1 && insider.slot === 1 ? 'mistakes' : insider.round === 2 && insider.slot === 1 ? 'late' : 'normal';
		if (p.round !== insider.round) {
			p.round = insider.round;
			p.chooseAt = null;
			p.script = 0;
			p.styled = false;
		}
		if (!insider.choice) {
			if (p.chooseAt === null) {
				p.chooseAt = role === 'late' ? now + (insider.choose_ends_in_ms ?? 0) + 1000 : now + 3000 + rand(12_000);
			} else if (p.chooseAt <= now && role !== 'late') {
				const pick = insider.shortlist[rand(2)]!;
				const event = OUTCOMES[1 + rand(6)]!;
				const off = [0, 1, 2, 3, 4, 5].find((c) => !insider.shortlist.includes(c)) ?? 0;
				const step = p.script++;
				if (role === 'mistakes' && step === 0) out.push({ type: 'choose', company: TICKERS[off]!, event });
				else if (role === 'mistakes' && step === 1) out.push({ type: 'choose', company: TICKERS[pick]!, event: 'rumor' });
				else out.push({ type: 'choose', company: TICKERS[pick]!, event });
			}
			return out;
		}
		if (!p.styled) {
			p.styled = true;
			p.obvious = state.drawn % 2 === 0;
			state.drawn++;
			state.styles.set(`${insider.round}/${mine.trader}`, p.obvious);
		}
		// The first's second choice, and the late one's only.
		const again = role === 'mistakes' ? p.script === 3 : role === 'late' ? p.script === 0 && p.chooseAt !== null && p.chooseAt <= now : false;
		if (again) {
			p.script = 4;
			return [{ type: 'choose', company: TICKERS[insider.choice.company]!, event: insider.choice.event }];
		}
		if (due) {
			const c = insider.choice.company;
			const side = (JUMPS[outcomeIndex(insider.choice.event)] ?? 0) > 0 ? 'buy' : 'sell';
			const wanted = p.obvious ? 50 : 20;
			const room = (mine.max_lots[c] ?? 0) - Math.abs(held(mine, c));
			const size = [50, 20, 5].find((s) => s <= wanted && s <= room) ?? 0;
			if (size > 0) out.push({ type: 'trade', company: TICKERS[c]!, side, size });
			p.nextMs = now + (p.obvious ? 3000 : 20_000);
		}
		return out;
	}
	if (!open || !due) return out;
	p.nextMs = now + 8000 + rand(12_000);
	const holdings = [0, 1, 2, 3, 4, 5].filter((c) => held(mine, c) !== 0);
	const closeOne = () => (holdings.length ? holdings[rand(holdings.length)]! : null);
	const hot = hottest(pub);
	let plan: { c: number; buy: boolean | null } | null = null;
	if (p.habit === 'random') {
		const c = view.rng.next() < 0.25 ? closeOne() : null;
		plan = c !== null ? { c, buy: null } : { c: rand(COMPANIES), buy: view.rng.next() < 0.5 };
	} else if (hot) {
		const up = (JUMPS[hot[1]] ?? 0) > 0;
		plan = { c: hot[0], buy: p.habit === 'follow' ? up : !up };
	} else {
		const c = closeOne();
		plan = c !== null ? { c, buy: null } : null;
	}
	if (!plan) return out;
	if (plan.buy === null) return [{ type: 'close', company: TICKERS[plan.c]! }];
	const wanted = [5, 20, 50][rand(3)]!;
	const size = fits(pub, mine, plan.c, plan.buy, wanted);
	if (size !== null) out.push({ type: 'trade', company: TICKERS[plan.c]!, side: plan.buy ? 'buy' : 'sell', size });
	return out;
}

/** Sealed: a spectator's feed holds no other insider's secret, no organizer part, and its own
 *  insider part only when the lottery drew it. */
function crowdWatch(seen: { spectator_id: string; name: string; doc: { public: Json; mine?: Json | null; admin?: Json | null } | null }): void {
	const doc = seen.doc;
	if (!doc) return;
	state.seal.docs++;
	const bad = (text: string) => state.seal.bad.length < 8 && state.seal.bad.push(`${seen.name}: ${text}`);
	if (doc.admin !== undefined && doc.admin !== null) bad('an organizer part on a spectator feed');
	sealedPublic(doc.public as unknown as Pub | null, bad);
	const mine = doc.mine as Mine | null | undefined;
	if (mine?.insider) {
		state.seal.mine++;
		const key = `${mine.insider.round}/${mine.insider.slot}/${mine.trader}/${mine.insider.shortlist.join(',')}`;
		let set = state.seal.own.get(seen.spectator_id);
		if (!set) state.seal.own.set(seen.spectator_id, (set = new Set()));
		set.add(key);
	}
}

/** Keys that hold a secret and must never be in a public document before the reveal. */
const SECRET_KEYS = new Set(['shortlist', 'choice', 'danger', 'insider', 'outcomes', 'style', 'lottery', 'fair', 'spectator_id', 'by_seat', 'at_risk']);

function walk(value: unknown, at: string, hit: (path: string) => void): void {
	if (Array.isArray(value)) value.forEach((v, i) => walk(v, `${at}[${i}]`, hit));
	else if (value && typeof value === 'object') {
		for (const [k, v] of Object.entries(value)) {
			if (SECRET_KEYS.has(k)) hit(`${at}.${k}`);
			walk(v, `${at}.${k}`, hit);
		}
	}
}

/** What a public document may show: before the reveal no answer, no insider and no choice; a
 *  company's story only once its insider was busted. */
function sealedPublic(pub: Pub | null, bad: (text: string) => void): boolean {
	if (!pub) return false;
	const phase = pub.clock?.phase;
	if ((phase === 'warmup' || phase === 'trading') && pub.reveal !== null && pub.reveal !== undefined) bad(`${pub.clock.label}: the reveal in ${phase}`);
	const { reveal: _reveal, ...rest } = pub as unknown as Record<string, unknown>;
	walk(rest, 'public', (path) => bad(`${pub.clock?.label}: ${path}`));
	const stories = (pub.companies ?? []).filter((c) => c.story).length;
	if (stories > (pub.insiders?.busted ?? 0)) bad(`${pub.clock?.label}: ${stories} stories broken with ${pub.insiders?.busted} busted`);
	return true;
}

function crowdSettled(outcome: { action: ActionBody; ok: boolean; error: string | null }): void {
	if (outcome.ok || !outcome.error) return;
	const name = errName(outcome.error);
	state.crowdErrors.set(name, (state.crowdErrors.get(name) ?? 0) + 1);
}

/** The eight phones: spectators the scenario drives with the crowd's rules, so whichever is drawn
 *  can be filmed. */
async function phones(p: PuppetCtx): Promise<void> {
	const feeds = state.phones.map((ph) => ({ ph, feed: new Feed(p.ctx.api.base, p.ctx.matchId, { token: ph.token, label: `phone:${ph.name}` }), rng: makeRng(p.ctx.opts.seed).fork(`phone:${ph.index}`), next: 0, seen: 0 }));
	try {
		await Promise.all(feeds.map((f) => f.feed.whenReady()));
		while (!p.ctx.done()) {
			const now = Date.now();
			for (const f of feeds) {
				const doc = f.feed.doc;
				const mine = (doc?.mine ?? null) as Mine | null;
				if (f.feed.messages !== f.seen) {
					f.seen = f.feed.messages;
					crowdWatch({ spectator_id: f.ph.spectator_id, name: f.ph.name, doc: doc as never });
				}
				const ins = mine?.insider;
				const k = state.phones.indexOf(f.ph) + 1;
				if (ins && pubOf(doc)?.clock.phase === 'trading' && !ins.busted) {
					if (!ins.choice) state.phoneShots.push(`phone${k}:choosing`);
					else if (ins.danger && ins.danger.pooled >= DANGER_FRACTION * ins.danger.threshold) state.phoneShots.push(`phone${k}:danger`);
				}
				if (f.next > now || p.feed.match?.phase !== 'running') continue;
				f.next = now + 1500 * (0.5 + f.rng.next());
				const actions = crowdAct({ spectator_id: f.ph.spectator_id, name: f.ph.name, match: f.feed.match, doc: doc ?? null, mine: mine as unknown as Json, rng: f.rng });
				for (const action of actions) {
					try {
						await p.ctx.api.act(p.ctx.matchId, f.ph.token, action);
					} catch (error) {
						crowdSettled({ action, ok: false, error: (error as Error).message });
					}
				}
			}
			await p.ctx.sleep(100);
		}
	} finally {
		for (const f of feeds) f.feed.close();
	}
}

// ---- The organizer --------------------------------------------------------------------------------

interface PauseSample {
	at: number;
	clock_ms: number;
	phase: string;
	round: number;
	ends_in_ms: number | null;
	stage_ends_in_ms: number | null;
	tape_id: number;
	hot: { cell: string; over_ms: number }[];
	insiders_over: { slot: number; over_ms: number; pooled: number }[];
	prices: number;
}

function sample(feed: Feed): PauseSample | null {
	const doc = feed.doc as { clock_ms: number; public: Json; admin?: Json; series: Record<string, Json[]> } | null;
	const pub = pubOf(doc);
	if (!doc || !pub) return null;
	const admin = (doc.admin ?? null) as AdminPart | null;
	return {
		at: Date.now(),
		clock_ms: doc.clock_ms,
		phase: pub.clock.phase,
		round: pub.round,
		ends_in_ms: pub.clock.ends_in_ms,
		stage_ends_in_ms: pub.clock.stage_ends_in_ms,
		tape_id: pub.tape.at(-1)?.id ?? 0,
		hot: (pub.hot ?? []).map((h) => ({ cell: `${TICKERS[h.company]}·${OUTCOMES[h.outcome]}`, over_ms: h.over_ms })),
		insiders_over: (admin?.lottery.insiders ?? []).filter((i) => i.choice).map((i) => ({ slot: i.slot, over_ms: i.over_ms, pooled: i.pooled })),
		prices: (doc.series?.prices ?? []).length
	};
}

interface PauseRun {
	kind: 'calm' | 'busy' | 'hold';
	before: PauseSample | null;
	held: PauseSample | null;
	before_resume: PauseSample | null;
	after: PauseSample | null;
}

async function pauseOnce(p: PuppetCtx, kind: PauseRun['kind']): Promise<PauseRun> {
	const before = sample(p.feed);
	await p.ctx.api.action(p.ctx.matchId, 'pause');
	p.ctx.log.line(`organizer paused (${kind}) in round ${before?.round} with ${before?.ends_in_ms} ms left`);
	// A publish already under way may land; after that nothing may move.
	await p.ctx.sleep(1500);
	const held = sample(p.feed);
	await p.ctx.sleep(5000);
	const beforeResume = sample(p.feed);
	await p.ctx.api.action(p.ctx.matchId, 'resume');
	p.ctx.log.line('organizer resumed');
	await p.ctx.sleep(2500);
	return { kind, before, held, before_resume: beforeResume, after: sample(p.feed) };
}

async function organizer(p: PuppetCtx): Promise<void> {
	const ctx = p.ctx;
	const pauses: PauseRun[] = [];
	const errors: { what: string; expect: string; got: string }[] = [];
	ctx.notes.pauses = pauses as unknown as Json;
	ctx.notes.organizer_errors = errors as unknown as Json;
	// Every organizer document: the exchange ledger balances.
	const ledger = { samples: 0, bad: [] as string[] };
	ctx.notes.ledger_watch = ledger as unknown as Json;
	p.feed.options.onMessage = () => {
		const admin = (p.feed.doc?.admin ?? null) as AdminPart | null;
		if (!admin?.ledger) return;
		ledger.samples++;
		const l = admin.ledger;
		if (!l.ok || Number(l.cash_sum) !== 0 || l.positions_net.some((n) => Number(n) !== 0)) ledger.bad.length < 5 && ledger.bad.push(`cash ${l.cash_sum}, nets ${l.positions_net.join(',')}`);
	};
	const act = async (what: string, expect: string, action: ActionBody) => {
		let got = 'ok';
		try {
			await ctx.api.act(ctx.matchId, ctx.api.adminKey, action);
		} catch (error) {
			got = failureOf(error);
		}
		errors.push({ what, expect, got });
		ctx.log.line(`organizer: ${what}: expected ${expect}, got ${got}`);
	};
	await ctx.untilPhase(['running'], 120_000);
	const pub = () => pubOf(p.feed.doc);
	const until = async (pred: (x: Pub) => boolean) => {
		while (!ctx.done()) {
			const x = pub();
			if (x && p.feed.match?.phase === 'running' && pred(x)) return x;
			await ctx.sleep(50);
		}
		return null;
	};
	if (!(await until((x) => x.clock.phase === 'warmup'))) return;
	await act('end_round in the warm-up', 'not_trading', { type: 'end_round' });
	await act('a ruling with no text', 'bad_text', { type: 'ruling', text: '' });
	await act('a forfeit of a trader who does not exist', 'unknown_trader', { type: 'forfeit', trader: '#99999', reason: 'test' });
	await act('a disqualification of a seat that does not exist', 'unknown_seat', { type: 'disqualify', seat_id: 'nobody', reason: 'test' });
	if (!(await until((x) => x.clock.phase === 'trading' && x.round === 1))) return;
	const ruling = await ctx.api.act(ctx.matchId, ctx.api.adminKey, { type: 'ruling', text: 'Welcome to Paper Trail: somebody in this room knows something.' });
	ctx.notes.ruling = ruling.result;
	// The first pause: round 1 past a third, nothing over the line.
	const length = Number(ctx.settings.trading_s ?? 120) * 1000;
	// A big room may never be calm: then it pauses at the window's end with cells over the line.
	const first = await until((x) => x.clock.phase === 'trading' && x.round === 1 && (x.clock.ends_in_ms ?? 0) < length * 0.65 && (x.hot.length === 0 || (x.clock.ends_in_ms ?? 0) <= length * 0.25));
	if (!first) return;
	pauses.push(await pauseOnce(p, first.hot.length === 0 ? 'calm' : 'busy'));
	// The second: while an insider's cell is over the line and its hold is counting.
	const hold = await until((x) => {
		if (x.clock.phase !== 'trading' || (x.clock.ends_in_ms ?? 0) < 12_000) return false;
		const admin = (p.feed.doc?.admin ?? null) as AdminPart | null;
		return (admin?.lottery.insiders ?? []).some((i) => i.choice && i.over_ms >= 300 && i.over_ms <= x.hold_ms - 1200);
	});
	if (hold) pauses.push(await pauseOnce(p, 'hold'));
	if (!(await until((x) => x.clock.phase === 'break'))) return;
	await act('end_round in a break', 'not_trading', { type: 'end_round' });
	// A real trader, so the refusal is for the phase and not the code.
	const someone = (p.feed.doc?.public as { tape?: { trader: string }[] } | undefined)?.tape?.find((r) => r.trader !== '#0000')?.trader ?? '#0001';
	await act('a forfeit in a break', 'not_trading', { type: 'forfeit', trader: someone, reason: 'test' });
}

// ---- The heckler and the early bird ---------------------------------------------------------------

interface Heckle {
	what: string;
	expect: string;
	got: string;
}

async function heckler(p: PuppetCtx): Promise<void> {
	const ctx = p.ctx;
	const tried: Heckle[] = [];
	ctx.notes.heckler = tried as unknown as Json;
	const [a, b, c, d] = state.heckleTokens as [string, string, string, string];
	const send = async (token: string, what: string, expect: string, action: ActionBody) => {
		let got = 'ok';
		try {
			await ctx.api.act(ctx.matchId, token, action);
		} catch (error) {
			got = failureOf(error);
		}
		tried.push({ what, expect, got });
		ctx.log.line(`heckler: ${what}: expected ${expect}, got ${got}`);
		return got;
	};
	const until = async (pred: (x: Pub) => boolean) => {
		while (!ctx.done()) {
			const x = pubOf(p.feed.doc);
			if (x && p.feed.match?.phase === 'running' && pred(x)) return x;
			await ctx.sleep(50);
		}
		return null;
	};
	if (!(await until((x) => x.clock.phase === 'warmup'))) return;
	// The four accounts opt out first: they trade to draw errors, not to be drawn.
	for (const t of [a, b, c, d]) await ctx.api.act(ctx.matchId, t, { type: 'opt_out', out: true });
	await send(d, 'a size of 7 lots', 'bad_size', { type: 'trade', company: 'HALO', side: 'buy', size: 7 });
	await send(d, 'a company that does not trade', 'unknown_company', { type: 'trade', company: 'ACME', side: 'buy', size: 5 });
	await send(d, 'a side that is neither', 'bad_side', { type: 'trade', company: 'HALO', side: 'hold', size: 5 });
	await send(d, 'a close with nothing held', 'flat', { type: 'close', company: 'KITE' });
	await send(d, 'a choice when not an insider', 'not_insider', { type: 'choose', company: 'ORCA', event: 'merger' });
	await send(d, "the organizer's ruling", 'forbidden', { type: 'ruling', text: 'I rule that I win.' });
	await send(d, 'an action the game does not have', 'unknown_action', { type: 'short_squeeze' });
	// ORCA's asks swept within one step by three accounts: the book is empty for the fourth order.
	await send(a, 'ORCA 50 lots', 'ok', { type: 'trade', company: 'ORCA', side: 'buy', size: 50 });
	await send(b, 'ORCA 50 lots', 'ok', { type: 'trade', company: 'ORCA', side: 'buy', size: 50 });
	await send(c, 'ORCA 50 lots', 'ok', { type: 'trade', company: 'ORCA', side: 'buy', size: 50 });
	await send(a, 'ORCA 20 lots into an empty book', 'no_liquidity', { type: 'trade', company: 'ORCA', side: 'buy', size: 20 });
	// Then 20 lots at a time until the cap refuses: a busy room fills less of each order. Two
	// seconds apart, so the account stays inside its taps.
	await ctx.sleep(5000);
	let capped = 'never refused';
	for (let i = 0; i < 6 && capped !== 'over_cap'; i++) {
		try {
			await ctx.api.act(ctx.matchId, a, { type: 'trade', company: 'ORCA', side: 'buy', size: 20 });
		} catch (error) {
			capped = failureOf(error);
		}
		await ctx.sleep(2000);
	}
	tried.push({ what: 'ORCA 20 lots at a time until past its cap', expect: 'over_cap', got: capped });
	ctx.log.line(`heckler: ORCA past its cap: ${capped}`);
	// The game looks at the book before the margin, and a room of hundreds can leave VOLT's asks
	// empty for a step: then it answers `no_liquidity`. The makers refill every step, so ask again.
	let margin = 'no_liquidity';
	for (let i = 0; i < 5 && margin === 'no_liquidity'; i++) {
		if (i) await ctx.sleep(2000);
		margin = 'ok';
		try {
			await ctx.api.act(ctx.matchId, a, { type: 'trade', company: 'VOLT', side: 'buy', size: 50 });
		} catch (error) {
			margin = failureOf(error);
		}
	}
	tried.push({ what: 'VOLT 50 lots beyond its margin', expect: 'insufficient', got: margin });
	ctx.log.line(`heckler: VOLT beyond its margin: ${margin}`);
	// Eleven taps in ten seconds from one account.
	await ctx.sleep(10_500);
	let limited = 'ok';
	for (let i = 0; i < 11; i++) {
		try {
			await ctx.api.act(ctx.matchId, b, { type: 'trade', company: 'HALO', side: i % 2 ? 'sell' : 'buy', size: 5 });
		} catch (error) {
			const name = failureOf(error);
			if (name === 'rate_limited') limited = name;
			else if (limited === 'ok') limited = name;
		}
	}
	tried.push({ what: 'eleven taps in ten seconds', expect: 'rate_limited', got: limited });
	ctx.log.line(`heckler: eleven taps: ${limited}`);
	if (!(await until((x) => x.clock.phase === 'reveal' || x.clock.phase === 'break'))) return;
	await send(c, 'a trade after trading ended', 'market_closed', { type: 'trade', company: 'HALO', side: 'buy', size: 5 });
	await send(c, 'a close after trading ended', 'market_closed', { type: 'close', company: 'ORCA' });
}

/** Taps from the first instant of the stage: what a person who taps at once is told. */
async function earlyBird(p: PuppetCtx): Promise<void> {
	const ctx = p.ctx;
	const me = state.early;
	if (!me) return;
	const started = Date.now();
	const answers: { at_ms: number; took_ms: number; action: string; got: string }[] = [];
	const firstDoc: { at_ms: number | null; mine: boolean; phase: string | null } = { at_ms: null, mine: false, phase: null };
	ctx.notes.first_seconds = { answers, first_doc: firstDoc } as unknown as Json;
	const feed = new Feed(ctx.api.base, ctx.matchId, { token: me.token, label: 'early' });
	feed.options.onMessage = () => {
		const pub = pubOf(feed.doc);
		if (firstDoc.at_ms === null && pub) {
			firstDoc.at_ms = Date.now() - started;
			firstDoc.mine = !!feed.doc?.mine;
			firstDoc.phase = pub.clock.phase;
		}
	};
	try {
		let tapped = false;
		while (Date.now() - started < 6000 && !ctx.done()) {
			// One trade at the first second; otherwise the opt-out switch, which costs no tap.
			const trade = !tapped && Date.now() - started >= 900;
			const action: ActionBody = trade ? { type: 'trade', company: 'KITE', side: 'buy', size: 5 } : { type: 'opt_out', out: true };
			if (trade) tapped = true;
			const sent = Date.now();
			let got = 'ok';
			try {
				await ctx.api.act(ctx.matchId, me.token, action);
			} catch (error) {
				got = error instanceof ApiFailure ? `${error.status} ${errName(error.message)}` : String(error);
			}
			answers.push({ at_ms: sent - started, took_ms: Date.now() - sent, action: action.type, got });
			await Bun.sleep(100);
		}
	} finally {
		feed.close();
	}
}

// ---- Seating --------------------------------------------------------------------------------------

/** Puts a file in the reader slot and reads what the game's check said. */
async function upload(api: Api, token: string, name: string, bytes: Uint8Array): Promise<{ status: string; detail: string; entry: ModuleEntry | null }> {
	try {
		const entry = await api.putMyEntryFile(token, 'reader', name, bytes);
		return { status: entry.check.status, detail: entry.check.detail ?? '', entry };
	} catch (error) {
		const e = error as ApiFailure;
		return { status: `refused ${e.status ?? ''} ${e.code ?? ''}`.trim(), detail: e.message, entry: null };
	}
}

/** 300 KiB of text: over the 256 KiB cap. Written here so it is the same bytes every run. */
const overCap = () => new TextEncoder().encode('Paper Trail: a file over the cap.\n'.repeat(Math.ceil((300 * 1024) / 34))).slice(0, 300 * 1024);

async function seatAll(ctx: Ctx, n: number): Promise<void> {
	for (const slot of roster(n)) {
		if ('house' in slot) {
			const before = new Set((await ctx.admin()).seats.map((s) => s.id));
			const view = await ctx.api.addSeat(ctx.matchId, { name: slot.label, kind: 'house', house_id: slot.house });
			const seat = view.seats.find((s) => !before.has(s.id))!;
			state.seated.push({ seat_id: seat.id, name: slot.label, token: null, house: slot.house, file: null });
			ctx.seats.push({ seat_id: seat.id, name: slot.label, token: null, persona: null, how: 'house', entries: [{ stage: 0, summary: `House: ${slot.label}`, text: null, source: 'house', note: null }] });
			continue;
		}
		const joined = await ctx.api.join(ctx.joinCode!, slot.team);
		await ctx.api.putMyModuleEntry(joined.token, { kind: 'module' });
		if (slot.dance) {
			const tries: [string, string, Uint8Array, string][] = [
				['a text file', 'notes.onnx', new TextEncoder().encode('These are the fixer notes, not a reader.\n'), 'not_a_model'],
				["Stop Hunt's sample trader", 'hold.onnx', new Uint8Array(readFileSync(SAMPLE)), 'bad_contract'],
				// Over the slot's size the host refuses the body itself, before the game's own
				// over_cap check could see it.
				['a 300 KiB file', 'big.onnx', overCap(), 'too_large']
			];
			for (const [what, name, bytes, expect] of tries) {
				const r = await upload(ctx.api, joined.token, name, bytes);
				const got = r.status.endsWith(expect) ? r.status : r.detail.includes(expect) ? `${r.status} ${expect}` : `${r.status} ${r.detail.slice(0, 80)}`;
				state.uploads.push({ what, expect, got });
			}
		}
		const file = slot.file();
		const r = await upload(ctx.api, joined.token, slot.fileName, file);
		if (slot.dance) state.uploads.push({ what: `the reader (${slot.fileName})`, expect: 'passed', got: r.status });
		const digest = r.entry?.files.find((f) => f.slot === 'reader')?.digest ?? '';
		state.digests.set(joined.seat_id, digest);
		state.seated.push({ seat_id: joined.seat_id, name: slot.team, token: joined.token, house: null, file });
		ctx.seats.push({ seat_id: joined.seat_id, name: slot.team, token: joined.token, persona: null, how: 'joined', entries: [{ stage: 0, summary: r.entry?.summary ?? r.status, text: null, source: 'upload', note: r.status }] });
	}
}

// ---- The scenario ---------------------------------------------------------------------------------

export const scenario: Scenario = {
	game: 'paper_trail',
	presets: ['demo', 'show', 'quick_test'],
	defaultSeats: 6,
	defaultCrowd: 22,
	settings(opts, _catalog, game) {
		const preset = game.presets.find((p) => p.id === opts.preset);
		if (!preset) throw new Error(`paper_trail has no preset ${opts.preset}; it has ${game.presets.map((p) => p.id).join(', ')}`);
		return { ...preset.settings, seed: `harness-${opts.seed}` };
	},
	async setup(ctx) {
		state.people.clear();
		state.byName.clear();
		state.styles.clear();
		state.crowdErrors.clear();
		state.optedOut.length = 0;
		state.phones.length = 0;
		state.phoneShots.length = 0;
		state.shot.clear();
		state.seal = { docs: 0, mine: 0, bad: [], own: new Map() };
		state.uploads.length = 0;
		state.digests.clear();
		state.seated.length = 0;
		state.heckleTokens.length = 0;
		state.drawn = 0;
		if (ctx.opts.model) {
			const note = `--model ${ctx.opts.model} means nothing to Paper Trail: its seats are reader files and no language model is called. Ignored.`;
			ctx.log.line(note);
			ctx.notes.model_option = note;
		}
		state.runnerCrowd = ctx.opts.crowd ?? scenario.defaultCrowd;
		for (let i = 0; i < state.runnerCrowd; i++) state.byName.set(crowdName(i), i);
		const n = Math.min(8, Math.max(2, ctx.opts.seats ?? scenario.defaultSeats));
		await seatAll(ctx, n);
		for (const s of ctx.seats) ctx.log.line(`${s.name}: ${s.entries[0]!.summary}`);
		for (const u of state.uploads) ctx.log.line(`Fixer uploads ${u.what}: expected ${u.expect}, got ${u.got}`);
		ctx.notes.uploads = state.uploads as unknown as Json;
		// The phones, the heckler's four accounts and the early bird join before the stage.
		for (let k = 0; k < 8; k++) {
			const index = state.runnerCrowd + k;
			const name = `Phone ${k + 1}`;
			const joined = await ctx.api.joinCrowd(ctx.matchId, name);
			state.byName.set(name, index);
			state.phones.push({ spectator_id: joined.spectator_id, token: joined.token, name, index });
		}
		for (const name of ['Heckler', 'Heckler 2', 'Heckler 3', 'Heckler 4']) state.heckleTokens.push((await ctx.api.joinCrowd(ctx.matchId, name)).token);
		const early = await ctx.api.joinCrowd(ctx.matchId, 'Early bird');
		state.early = { spectator_id: early.spectator_id, token: early.token };
	},
	crowd: { everyMs: 1500, act: crowdAct, watch: (seen) => crowdWatch(seen as never), settled: crowdSettled },
	puppets: (): Puppet[] => [
		{ name: 'early', role: 'admin', run: earlyBird },
		{ name: 'organizer', role: 'admin', run: organizer },
		{ name: 'heckler', role: 'admin', run: heckler },
		{ name: 'phones', role: 'admin', run: phones }
	],
	views(ctx): StillView[] {
		const out: StillView[] = [{ id: 'organizer', path: `/admin/matches/${encodeURIComponent(ctx.matchId)}`, viewport: { width: 1440, height: 900 }, admin: true }];
		for (const [k, ph] of state.phones.entries()) {
			const held = JSON.stringify([{ match_id: ctx.matchId, spectator_id: ph.spectator_id, token: ph.token, name: ph.name, saved_at: new Date().toISOString() }]);
			out.push({ id: `phone${k + 1}`, path: `/watch/${encodeURIComponent(ctx.matchId)}`, viewport: { width: 390, height: 844 }, storage: { 'botshot.crowd': held } });
		}
		return out;
	},
	moment(event, ctx) {
		const names: string[] = [];
		const views: string[] = [];
		if (event.kind === 'phase') {
			if (event.phase === 'paused') names.push('paused'), views.push('organizer:paused');
		} else {
			const msg = event.msg as { type: string; public?: Json; events?: { kind: string; data?: Record<string, any> }[] };
			if (msg.type === 'doc') {
				const evs = msg.events ?? [];
				const has = (kind: string) => evs.find((e) => e.kind === kind);
				const pub = pubOf(ctx.feed.doc);
				if (has('stage_ended')) names.push('winner');
				const reveal = has('reveal');
				if (reveal) names.push(`reveal-${reveal.data?.round}`), views.push('organizer:reveal');
				if (has('round_scored')) names.push(`board-${has('round_scored')!.data?.round}`);
				if (has('busted')) names.push('first-busted'), views.push('organizer:busted');
				if (has('line_cleared')) names.push('false-alarm');
				if (has('line_crossed')) names.push('line-crossed');
				if (has('insider_chosen')) names.push('insider-choosing');
				if (pub && pub.clock.phase === 'warmup' && (pub.clock.ends_in_ms ?? 0) < 15_000) names.push('warmup-room');
				if (pub && pub.clock.phase === 'trading' && pub.round === 1) views.push('organizer:trading');
			}
		}
		for (const s of state.phoneShots.splice(0)) views.push(s);
		const name = names.find((n) => !state.shot.has(n)) ?? null;
		const out = [...(name ? [name] : []), ...new Set(views.filter((v) => !state.shot.has(v)))];
		for (const n of out) state.shot.add(n);
		return out.length ? out : null;
	},
	stageTimeoutMs: (settings) => {
		const s = (k: string, d: number) => Number(settings[k] ?? d) * 1000;
		return s('warmup_s', 60) + Number(settings.rounds ?? 6) * (s('trading_s', 540) + s('reveal_s', 20) + s('break_s', 40)) + 240_000;
	},
	posterDelayMs: (settings) => Math.round((Number(settings.warmup_s ?? 60) + Number(settings.trading_s ?? 540) * 0.6) * 1000),
	headline(final) {
		const result = final.module_results[0];
		const name = (id: string | null | undefined) => final.seats.find((s) => s.id === id)?.name ?? id ?? '?';
		const top = result?.rows.find((r) => r.rank === 1);
		return top ? `${name(top.seat_id)}: ${top.headline}` : 'No winner';
	},
	async checks(ctx, final) {
		const out = paperTrailChecks(ctx, final);
		out.push(...simChecks(ctx));
		out.push(...(await secrecyChecks(ctx)));
		out.push(...(await organizerMatch(ctx)));
		return out;
	}
};

// ---- Reading the record ---------------------------------------------------------------------------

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

const pass = (name: string, message: string): CheckResult => ({ name, status: 'pass', message });
const fail = (name: string, message: string): CheckResult => ({ name, status: 'fail', message });
const check = (name: string, ok: boolean, good: string, bad: string): CheckResult => (ok ? pass(name, good) : fail(name, bad));
const code = (n: number) => `#${String(n).padStart(4, '0')}`;
const round2 = (x: number) => Math.round(x * 100) / 100;
const clock = (ms: number) => `${Math.floor(ms / 60_000)}:${String(Math.floor((ms % 60_000) / 1000)).padStart(2, '0')}`;

// ---- The kit's random generator and commitments, as `botshot-kit` defines them --------------------

const M64 = (1n << 64n) - 1n;

function fnv1a(text: string): bigint {
	let h = 0xcbf29ce484222325n;
	for (const b of Buffer.from(text)) h = ((h ^ BigInt(b)) * 0x100000001b3n) & M64;
	return h;
}

function splitmix(st: { x: bigint }): bigint {
	st.x = (st.x + 0x9e3779b97f4a7c15n) & M64;
	let z = st.x;
	z = ((z ^ (z >> 30n)) * 0xbf58476d1ce4e5b9n) & M64;
	z = ((z ^ (z >> 27n)) * 0x94d049bb133111ebn) & M64;
	return z ^ (z >> 31n);
}

const rotl = (x: bigint, k: bigint) => ((x << k) | (x >> (64n - k))) & M64;

/** xoshiro256** seeded through SplitMix64: `botshot_kit::Rng::new(seed, label)`. */
class KitRng {
	private s: bigint[];
	constructor(seed: bigint, label: string) {
		const st = { x: seed ^ fnv1a(label) };
		this.s = [splitmix(st), splitmix(st), splitmix(st), splitmix(st)];
	}
	next(): bigint {
		const s = this.s as [bigint, bigint, bigint, bigint];
		const result = (rotl((s[1] * 5n) & M64, 7n) * 9n) & M64;
		const t = (s[1] << 17n) & M64;
		s[2] ^= s[0];
		s[3] ^= s[1];
		s[1] ^= s[2];
		s[0] ^= s[3];
		s[2] ^= t;
		s[3] = rotl(s[3], 45n);
		return result;
	}
	below(n: number): number {
		return Number((this.next() * BigInt(n)) >> 64n);
	}
	uniform(): number {
		return Number(this.next() >> 11n) * (1 / 2 ** 53);
	}
}

/** The draw of `lottery::draw`: slot 1 from the people when `realFirst`, then from everyone left,
 *  then the companies shuffled and dealt in pairs, then each simulated insider's style. */
function redraw(seed: bigint, eligible: { code: number; person: boolean }[], insiders: number, realFirst: boolean) {
	const rng = new KitRng(seed, 'draw');
	const left = [...eligible];
	const picked: typeof eligible = [];
	const slots = Math.min(insiders, eligible.length, COMPANIES / 2);
	for (let slot = 1; slot <= slots; slot++) {
		const people = left.map((c, i) => (c.person ? i : -1)).filter((i) => i >= 0);
		const index = slot === 1 && realFirst && people.length ? people[rng.below(people.length)]! : rng.below(left.length);
		picked.push(left.splice(index, 1)[0]!);
	}
	const companies = [0, 1, 2, 3, 4, 5];
	for (let i = companies.length - 1; i >= 1; i--) {
		const j = rng.below(i + 1);
		[companies[i], companies[j]] = [companies[j]!, companies[i]!];
	}
	const drawn = picked.map((c, i) => ({ slot: i + 1, trader: c.code, kind: c.person ? 'person' : 'backfill', shortlist: [companies[2 * i]!, companies[2 * i + 1]!], style: null as string | null }));
	for (const d of drawn) if (d.kind === 'backfill') d.style = rng.uniform() < 0.5 ? 'careful' : 'obvious';
	return drawn;
}

/** JSON with keys sorted at every depth and no whitespace, as `botshot_kit::commit::canonical`. */
function canonical(value: unknown): string {
	if (Array.isArray(value)) return `[${value.map(canonical).join(',')}]`;
	if (value && typeof value === 'object') {
		const keys = Object.keys(value).sort();
		return `{${keys.map((k) => `${JSON.stringify(k)}:${canonical((value as Record<string, unknown>)[k])}`).join(',')}}`;
	}
	return JSON.stringify(value);
}

const opens = (digest: string, salt: string, value: unknown) => createHash('sha256').update(Buffer.from(salt, 'hex')).update(canonical(value)).digest('hex') === digest;

// ---- The checks -----------------------------------------------------------------------------------

/** The record split by round: frames from each `pt.round` to the next. */
interface Round {
	round: number;
	start: number;
	end: number;
	body: Record<string, any>;
}

function rounds(frames: Frame[]): Round[] {
	const starts = frames.filter((f) => f.kind === 'pt.round');
	return starts.map((f, i) => ({ round: Number(f.body.round), start: f.seq, end: starts[i + 1]?.seq ?? Number.MAX_SAFE_INTEGER, body: f.body }));
}

type TapeRow = [number, number, number, number, number, number, number, number, number | null, number];

function tapeRows(frames: Frame[], from: number, to: number): TapeRow[] {
	return frames.filter((f) => f.kind === 'pt.tape' && f.seq > from && f.seq < to).flatMap((f) => f.body.rows as TapeRow[]);
}

/** A trader's round profit from the tape: what it paid and was paid on every fill it took, its
 *  fees, and its positions settled at the closes. */
function profitFromTape(rows: TapeRow[], trader: number, closes: number[], feeBps: number): number {
	let cash = 0;
	const pos = new Array(COMPANIES).fill(0);
	for (const r of rows) {
		if (r[2] !== 1 || r[7] !== trader) continue;
		const [, , , c, side, price, size] = r;
		cash -= side * size * price + (size * price * feeBps) / 10_000;
		pos[c] += side * size;
	}
	for (let c = 0; c < COMPANIES; c++) cash += pos[c] * closes[c]!;
	return cash;
}

function paperTrailChecks(ctx: Ctx, final: MatchAdminView): CheckResult[] {
	const out: CheckResult[] = [];
	const frames = gameFrames(ctx.record);
	const evs = events(frames);
	const of = (kind: string) => frames.filter((f) => f.kind === kind);
	const name = (id: unknown) => ctx.seats.find((s) => s.seat_id === id)?.name ?? String(id);
	const result = final.module_results[0];
	const entries = of('pt.entries')[0]?.body;
	const settings = (entries?.settings ?? ctx.settings) as Record<string, any>;
	const feeBps = Number(settings.taker_fee_bps ?? 10);
	const threshold = Number(settings.bust_threshold ?? 0.14);
	const holdMs = Number(settings.bust_hold_s ?? 4) * 1000;
	const floorMix = Number(settings.floor_mix ?? 0.02);
	const insiders = Number(settings.insiders ?? 2);
	const realFirst = settings.real_first !== false;
	const eligibleTrades = Number(settings.eligible_trades ?? 2);
	const rs = rounds(frames);
	const reveals = new Map(of('pt.reveal').map((f) => [Number(f.body.round), f]));
	const lotteryOpen = new Map(of('pt.lottery_open').map((f) => [Number(f.body.round), f.body]));
	const lotteryCommit = new Map(of('pt.lottery_commit').map((f) => [Number(f.body.round), f.body]));
	const people = new Map<number, Record<string, any>>(((of('pt.people')[0]?.body.people ?? []) as Record<string, any>[]).map((p) => [Number(p.trader), p]));
	const origins = of('pt.origins').map((f) => f.body);
	const codeOf = new Map(origins.map((o) => [String(o.spectator_id), Number(o.trader)]));

	// 1. The Fixer's uploads: refused for the reasons expected, then the reader passes.
	{
		const wrong = state.uploads.filter((u) => !u.got.endsWith(u.expect));
		out.push(check('pt_entry_refusals', state.uploads.length === 4 && wrong.length === 0,
			state.uploads.map((u) => `${u.what}: ${u.got}`).join('; '),
			wrong.map((u) => `${u.what}: expected ${u.expect}, got ${u.got}`).join('; ') || `${state.uploads.length} uploads tried`));
	}
	// 2. Seats: every digest is the SHA-256 of the file uploaded or checked in.
	{
		const bad: string[] = [];
		const manifest = JSON.parse(readFileSync(join(HOUSE_DIR, 'manifest.json'), 'utf8')) as Record<string, any>;
		for (const seat of (entries?.seats ?? []) as Record<string, any>[]) {
			const s = state.seated.find((x) => x.seat_id === seat.seat_id);
			const want = s?.house ? sha(houseFile(s.house)) : s?.file ? sha(s.file) : null;
			if (!want || seat.digest !== want) bad.push(`${name(seat.seat_id)}: digest ${String(seat.digest).slice(0, 12)}…`);
			if (s?.house) {
				if (manifest.readers?.[s.house]?.sha256 !== want) bad.push(`${s.house}: the manifest's digest differs from the file's`);
			}
			if (seat.dark) bad.push(`${name(seat.seat_id)} is dark`);
		}
		out.push(check('pt_seats', bad.length === 0 && (entries?.seats ?? []).length === ctx.seats.length,
			`${ctx.seats.length} seats, each digest the SHA-256 of its file; none dark`, bad.slice(0, 3).join('; ') || 'no pt.entries'));
	}
	// 3. Ledger: cash sums to zero and positions net to zero in every check frame and organizer document.
	{
		const bad: string[] = [];
		const checks = of('pt.checks').map((f) => f.body);
		for (const c of checks) if (c.ok !== true || Number(c.cash_sum) !== 0 || (c.positions as number[]).some((n) => Number(n) !== 0)) bad.push(`tick ${c.tick}: cash ${c.cash_sum}, ok ${c.ok}`);
		const watch = ctx.notes.ledger_watch as unknown as { samples: number; bad: string[] } | undefined;
		if (watch?.bad.length) bad.push(...watch.bad.map((b) => `live: ${b}`));
		out.push(check('pt_ledger', checks.length > 0 && (watch?.samples ?? 0) > 0 && bad.length === 0,
			`${checks.length} check frames and ${watch?.samples ?? 0} organizer documents: cash sums to 0, every market's positions net to 0`, bad.slice(0, 3).join('; ') || 'nothing sampled'));
	}
	// 4. Lotteries: each opens to its commitment, redraws the same from its seed and eligible list,
	// and the eligible list recomputes from the tape and the opt-outs.
	const drawnBy = new Map<number, { slot: number; trader: number; kind: string; shortlist: number[] }[]>();
	{
		const bad: string[] = [];
		const optedOut = new Set<number>();
		const opts = of('pt.opt');
		let insidersLast = new Set<number>();
		let checked = 0;
		for (const r of rs) {
			if (r.round === 0) continue;
			const open = lotteryOpen.get(r.round);
			const commit = lotteryCommit.get(r.round);
			if (!open || !commit) {
				if (reveals.has(r.round)) bad.push(`round ${r.round}: no lottery commitment or opening`);
				continue;
			}
			checked++;
			if (!opens(String(commit.commitment), String(open.salt), open.value)) bad.push(`round ${r.round}: the opening does not hash to the commitment`);
			const v = open.value as Record<string, any>;
			const ppl = new Set((v.people as number[]).map(Number));
			const eligible = (v.eligible as number[]).map((c) => ({ code: Number(c), person: ppl.has(Number(c)) }));
			const again = redraw(BigInt(String(v.seed)), eligible, insiders, realFirst);
			if (canonical(again) !== canonical(v.insiders)) bad.push(`round ${r.round}: the redraw differs`);
			drawnBy.set(r.round, (v.insiders as any[]).map((d) => ({ slot: Number(d.slot), trader: Number(d.trader), kind: String(d.kind), shortlist: d.shortlist })));
			// Eligibility: taker fills in the phase before, opt-outs before this round's frame.
			const prev = rs.find((x) => x.round === r.round - 1)!;
			const fills = new Map<number, number>();
			for (const row of tapeRows(frames, prev.start, r.start)) if (row[2] === 1) fills.set(row[7], (fills.get(row[7]) ?? 0) + 1);
			for (const o of opts.filter((f) => f.seq < r.start)) {
				if (o.body.out) optedOut.add(Number(o.body.trader));
				else optedOut.delete(Number(o.body.trader));
			}
			const traders = new Set<number>([...fills.keys(), ...(v.eligible as number[]).map(Number)]);
			const mine = [...traders].filter((c) => c !== 0 && (fills.get(c) ?? 0) >= eligibleTrades && !optedOut.has(c) && !insidersLast.has(c)).sort((a, b) => a - b);
			const theirs = (v.eligible as number[]).map(Number);
			if (mine.join() !== theirs.join()) bad.push(`round ${r.round}: ${theirs.length} eligible, recomputed ${mine.length}`);
			for (const d of drawnBy.get(r.round)!) {
				if (optedOut.has(d.trader)) bad.push(`round ${r.round}: ${code(d.trader)} drawn after opting out`);
				if (insidersLast.has(d.trader)) bad.push(`round ${r.round}: ${code(d.trader)} drawn twice running`);
			}
			insidersLast = new Set(drawnBy.get(r.round)!.map((d) => d.trader));
		}
		const optedSpectators = state.optedOut.map((id) => codeOf.get(id)).filter((c): c is number => c !== undefined);
		const everDrawn = new Set([...drawnBy.values()].flat().map((d) => d.trader));
		for (const c of optedSpectators) if (everDrawn.has(c)) bad.push(`the opted-out ${code(c)} was drawn`);
		out.push(check('pt_lotteries', checked > 0 && bad.length === 0,
			`${checked} lotteries open to their commitments and redraw the same from seed and eligible list (re-implemented here); each eligible list recomputes from the tape's taker fills and the opt-outs; nobody drawn twice running; ${optedSpectators.length + 4} opted-out spectators never drawn`,
			bad.slice(0, 4).join('; ') || 'no lottery'));
	}
	// 5. Choices: each opens to its commitment and is on its slot's shortlist.
	const choices = new Map<string, { company: number; event: number; at_ms: number; by: string }>();
	{
		const bad: string[] = [];
		const commits = new Map(of('pt.choice_commit').map((f) => [`${f.body.round}/${f.body.slot}`, f.body]));
		for (const f of of('pt.choice_open')) {
			const key = `${f.body.round}/${f.body.slot}`;
			const c = commits.get(key);
			const value = { round: f.body.round, slot: f.body.slot, company: f.body.company, event: f.body.event };
			if (!c || !opens(String(c.commitment), String(f.body.salt), value)) bad.push(`round ${key}: the choice does not open to its commitment`);
			const slot = drawnBy.get(Number(f.body.round))?.find((d) => d.slot === Number(f.body.slot));
			if (!slot || !slot.shortlist.includes(Number(f.body.company))) bad.push(`round ${key}: ${TICKERS[f.body.company]} is not on the shortlist`);
			choices.set(key, { company: Number(f.body.company), event: outcomeIndex(String(f.body.event)), at_ms: Number(c?.at_ms ?? 0), by: String(c?.by ?? '') });
		}
		const slots = [...drawnBy.values()].flat().length;
		out.push(check('pt_choices', choices.size > 0 && choices.size === slots && bad.length === 0,
			`${choices.size} choices of ${slots} slots open to their commitments, each on its shortlist (${[...choices.values()].map((c) => c.by).join(', ')})`,
			bad.slice(0, 3).join('; ') || `${choices.size} choices opened for ${slots} slots`));
	}
	// 6. Closes: round_to_tick(fair_end × (1 + jump)), the jump left out where a story broke in time.
	{
		const bad: string[] = [];
		for (const [round, f] of reveals) {
			const b = f.body;
			for (let c = 0; c < COMPANIES; c++) {
				const want = round2(Number(b.fair_end[c]) * (1 + Number(b.applied[c])));
				if (Math.abs(want - Number(b.closes[c])) > 1e-9) bad.push(`round ${round} ${TICKERS[c]}: close ${b.closes[c]}, recomputed ${want}`);
				const outcome = outcomeIndex(String(b.outcomes[c]));
				const busted = of('pt.bust').some((x) => Number(x.body.round) === round && Number(x.body.company) === c);
				if (!busted && Number(b.applied[c]) !== JUMPS[outcome]) bad.push(`round ${round} ${TICKERS[c]}: applied ${b.applied[c]} without a bust`);
				if (busted && Number(b.applied[c]) !== 0 && Number(b.applied[c]) !== JUMPS[outcome]) bad.push(`round ${round} ${TICKERS[c]}: applied ${b.applied[c]} after a bust`);
				const chosen = [...choices.entries()].find(([k, v]) => k.startsWith(`${round}/`) && v.company === c);
				if ((chosen ? chosen[1].event : 0) !== outcome) bad.push(`round ${round} ${TICKERS[c]}: outcome ${b.outcomes[c]} against the choices`);
			}
		}
		out.push(check('pt_closes', reveals.size > 0 && bad.length === 0,
			`${reveals.size * COMPANIES} closes are round_to_tick(fair_end × (1 + jump)), the outcomes the opened choices, the jump in fair value already where a story broke`, bad.slice(0, 3).join('; ') || 'no reveal'));
	}
	// 7. Insiders' profits from the tape, forfeits and the pot.
	const insiderRows: Record<string, Json>[] = [];
	{
		const bad: string[] = [];
		const personCodes = new Set([...people.keys()]);
		for (const r of rs) {
			const f = reveals.get(r.round);
			if (!f || r.round === 0) continue;
			const b = f.body;
			const rows = tapeRows(frames, r.start, f.seq);
			const closes = (b.closes as number[]).map(Number);
			const forfeits = new Map(((b.forfeits ?? []) as any[]).map((x) => [Number(x.trader), x]));
			for (const ins of (b.insiders ?? []) as any[]) {
				const t = Number(ins.trader);
				const mine = profitFromTape(rows, t, closes, feeBps);
				if (Math.abs(mine - Number(ins.profit)) > 0.05) bad.push(`round ${r.round} ${code(t)}: profit ${ins.profit}, from the tape ${round2(mine)}`);
				const ff = forfeits.get(t);
				const wantForfeit = ins.busted ? round2(Math.max(0, Number(ins.profit))) : 0;
				if (ins.busted && (!ff || Math.abs(Number(ff.forfeit) - wantForfeit) > 0.011 || ff.by !== 'bust')) bad.push(`round ${r.round} ${code(t)}: busted, forfeit ${ff?.forfeit} by ${ff?.by}, expected ${wantForfeit}`);
				if (!ins.busted && ff?.by === 'bust') bad.push(`round ${r.round} ${code(t)}: a bust forfeit without a bust`);
				const bust = of('pt.bust').find((x) => Number(x.body.round) === r.round && Number(x.body.slot) === Number(ins.slot));
				const choice = choices.get(`${r.round}/${ins.slot}`);
				const style = drawnBy.get(r.round)?.find((d) => d.slot === Number(ins.slot));
				const kind = style?.kind === 'person' ? `person ${state.styles.get(`${r.round}/${code(t)}`) === undefined ? '' : state.styles.get(`${r.round}/${code(t)}`) ? 'obvious' : 'careful'}`.trim() : `backfill ${(lotteryOpen.get(r.round)?.value as any)?.insiders?.find((d: any) => Number(d.slot) === Number(ins.slot))?.style ?? ''}`;
				insiderRows.push({ round: r.round, slot: Number(ins.slot), trader: code(t), kind, choice: choice ? `${TICKERS[choice.company]} ${OUTCOMES[choice.event]} by ${choice.by}` : null, busted: bust ? clock(Number(bust.body.at_ms)) : null, profit: Number(ins.profit), forfeit: Number(ins.forfeit) });
			}
			// The pot: every forfeit in, then equal hundredths to each spectator with a filled order
			// this round who was not an insider.
			const insiderCodes = new Set(((b.insiders ?? []) as any[]).map((x) => Number(x.trader)));
			const recipients = new Set<number>();
			for (const row of rows) if (row[2] === 0 && row[9] > 0 && personCodes.has(row[7]) && !insiderCodes.has(row[7])) recipients.add(row[7]);
			const forfeited = ((b.forfeits ?? []) as any[]).reduce((a, x) => a + Number(x.forfeit), 0);
			const potBefore = round2(Number(b.pot.left) + Number(b.pot.paid));
			const cents = Math.round(potBefore * 100);
			const each = recipients.size ? Math.floor(cents / recipients.size) / 100 : 0;
			if (Math.abs(each - Number(b.pot.each)) > 1e-9) bad.push(`round ${r.round}: each ${b.pot.each}, recomputed ${each} for ${recipients.size}`);
			if ((each > 0 ? recipients.size : 0) !== Number(b.pot.to)) bad.push(`round ${r.round}: paid to ${b.pot.to}, recomputed ${recipients.size}`);
			if (Math.abs(round2(each * (each > 0 ? recipients.size : 0)) - Number(b.pot.paid)) > 0.011) bad.push(`round ${r.round}: paid ${b.pot.paid}`);
			const prevLeft = r.round > 1 ? Number(reveals.get(r.round - 1)?.body.pot.left ?? 0) : 0;
			if (Math.abs(round2(prevLeft + forfeited) - potBefore) > 0.011) bad.push(`round ${r.round}: pot ${potBefore}, but ${prevLeft} carried and ${round2(forfeited)} forfeited`);
		}
		ctx.notes.insiders = insiderRows as unknown as Json;
		out.push(check('pt_profits_and_pot', insiderRows.length > 0 && bad.length === 0,
			`${insiderRows.length} insiders' profits recompute from their fills on the tape, fees and the closes; every busted insider forfeits max(0, profit); each round's pot is the carry plus the forfeits, split in equal hundredths among the spectators with a filled order who were not insiders`,
			bad.slice(0, 4).join('; ') || 'no insiders'));
	}
	// 8. Busts: the first tick at which the pooled belief, recomputed from the case files, had been
	// over the line for the hold; and no unbusted insider had such a window.
	{
		const bad: string[] = [];
		const seats = ((entries?.seats ?? []) as any[]).filter((s) => !s.dark).map((s) => String(s.seat_id));
		const disq = new Map(of('pt.disqualified').map((f) => [String(f.body.seat_id), f.seq]));
		let windows = 0;
		for (const r of rs) {
			if (r.round === 0) continue;
			const k = Number(r.body.k);
			const prior = [1 - k / 6, ...Array(6).fill(k / 36)] as number[];
			const end = reveals.get(r.round)?.seq ?? r.end;
			const tickAt = new Map<number, number>();
			for (const f of frames) if (f.kind === 'pt.tape' && f.seq > r.start && f.seq < end && !f.body.tail) tickAt.set(Number(f.body.tick), Number(f.body.at_ms));
			const cases = frames.filter((f) => f.kind === 'pt.case' && f.seq > r.start && f.seq < end);
			for (const d of drawnBy.get(r.round) ?? []) {
				const choice = choices.get(`${r.round}/${d.slot}`);
				if (!choice) continue;
				const cell = 7 * choice.company + choice.event;
				const bust = of('pt.bust').find((x) => Number(x.body.round) === r.round && Number(x.body.slot) === d.slot);
				let since: number | null = null;
				let found: number | null = null;
				for (const f of cases) {
					const at = tickAt.get(Number(f.body.tick));
					if (at === undefined) continue;
					const pooledSeats = seats.filter((s) => !(disq.get(s)! < f.seq));
					let sum = 0;
					for (const s of pooledSeats) sum += qPrime(String(f.body.files[s]), choice.company, choice.event, prior, floorMix);
					const pooled = pooledSeats.length ? sum / pooledSeats.length : prior[choice.event]!;
					if (pooled >= threshold) {
						since ??= at;
						if (at - since >= holdMs && at >= choice.at_ms && found === null) found = at;
					} else since = null;
					if (found !== null) break;
				}
				if (found !== null) windows++;
				if (bust && Number(bust.body.at_ms) !== found) bad.push(`round ${r.round} slot ${d.slot}: busted at ${bust.body.at_ms}, the first window at ${found}`);
				if (!bust && found !== null) bad.push(`round ${r.round} slot ${d.slot}: over the line for the hold at ${found}, not busted`);
				void cell;
			}
		}
		const busts = of('pt.bust').length;
		out.push(check('pt_bust_windows', bad.length === 0,
			`${busts} busts, each at the first tick the pooled q′ (recomputed here from the case files) had been at or over ${threshold} for ${holdMs / 1000} s; no insider left unbusted had such a window (${windows} windows)`,
			bad.slice(0, 3).join('; ')));
	}
	// 9. At least one bust and one insider who got away.
	{
		const busted = insiderRows.filter((r) => r.busted).length;
		const away = insiderRows.length - busted;
		out.push(check('pt_bust_and_getaway', busted >= 1 && away >= 1, `${busted} busted and ${away} got away of ${insiderRows.length} insiders`, `${busted} busted, ${away} got away`));
	}
	// 10. The people's ranking: final cash, then rounds traded, then earlier join.
	{
		const bad: string[] = [];
		const rows = ((of('pt.people')[0]?.body.people ?? []) as any[]).map((p, i) => ({ ...p, i }));
		const sorted = [...rows].sort((a, b) => Number(b.cash) - Number(a.cash) || Number(b.rounds_traded) - Number(a.rounds_traded) || a.i - b.i);
		const summary = ((result?.summary as any)?.people ?? []) as any[];
		for (const [i, p] of sorted.entries()) {
			const s = summary[i];
			if (s && String(s.trader) !== code(Number(p.trader)) && Number(s.trader) !== Number(p.trader)) bad.push(`rank ${i + 1}: ${s.trader}, recomputed ${code(Number(p.trader))}`);
		}
		const best = sorted[0];
		const worst = sorted.at(-1);
		ctx.notes.crowd_best = best ? { name: best.name, cash: Number(best.cash) } : null;
		ctx.notes.crowd_worst = worst ? { name: worst.name, cash: Number(worst.cash) } : null;
		out.push(check('pt_people_ranking', rows.length > 0 && summary.length > 0 && bad.length === 0,
			`${rows.length} people rank by final cash, rounds traded and join order as the summary says; best ${best?.name} ${best?.cash}, worst ${worst?.name} ${worst?.cash}`, bad.slice(0, 3).join('; ') || 'no people'));
	}
	// 11. The audit names no suspect in an honest match.
	{
		const audit = of('pt.audit').find((f) => f.visibility === 'public')?.body;
		const suspects = (audit?.suspects ?? []) as unknown[];
		const lotteries = (audit?.lotteries ?? []) as any[];
		const lotteriesOk = lotteries.length > 0 && lotteries.every((l) => l.redraw_matches === true && l.eligibility_matches === true);
		out.push(check('pt_audit', !!audit && suspects.length === 0 && lotteriesOk, `the audit redraws all ${lotteries.length} lotteries, re-derives their eligibility and names no suspect`, audit ? `suspects ${JSON.stringify(suspects).slice(0, 120)}; lotteries ${JSON.stringify(lotteries).slice(0, 160)}` : 'no pt.audit'));
	}
	// 12. The pauses: clock, hold and reveal time held, no game frame while paused.
	{
		const pauses = (ctx.notes.pauses ?? []) as unknown as PauseRun[];
		const phases = ctx.record.filter((f) => f.kind === 'phase_changed').map((f) => ({ seq: f.seq, body: f.body as { by?: string; to?: string } }));
		const bad: string[] = [];
		const paused = phases.filter((f) => f.body.to === 'paused');
		for (const [i, p] of pauses.entries()) {
			const { held, before_resume: b, after: a } = p;
			if (!held || !b || !a) {
				bad.push(`pause ${i + 1}: not sampled`);
				continue;
			}
			if (held.clock_ms !== b.clock_ms) bad.push(`pause ${i + 1}: the clock moved (${held.clock_ms} → ${b.clock_ms})`);
			if (held.ends_in_ms !== b.ends_in_ms || held.stage_ends_in_ms !== b.stage_ends_in_ms) bad.push(`pause ${i + 1}: the time to the reveal moved`);
			if (held.tape_id !== b.tape_id || held.prices !== b.prices) bad.push(`pause ${i + 1}: steps ran (tape ${held.tape_id} → ${b.tape_id})`);
			if (JSON.stringify(held.insiders_over) !== JSON.stringify(b.insiders_over) || JSON.stringify(held.hot) !== JSON.stringify(b.hot)) bad.push(`pause ${i + 1}: a hold moved while paused`);
			if (!(a.clock_ms > b.clock_ms)) bad.push(`pause ${i + 1}: the clock did not run after the resume`);
			const start = paused[i];
			const resumed = start && phases.find((f) => f.seq > start.seq && f.body.by === 'resume');
			if (!start || !resumed) bad.push(`pause ${i + 1}: not in the record`);
			else {
				const inside = ctx.record.filter((f) => f.seq > start.seq && f.seq < resumed.seq && f.kind === 'game');
				if (inside.length) bad.push(`pause ${i + 1}: ${inside.length} game frames while paused`);
			}
		}
		const hold = pauses.find((p) => p.kind === 'hold');
		const calmNote = pauses[0]?.kind === 'busy' ? '; the first with cells over the line, as this room was never calm in round 1' : '';
		const counting = hold?.held?.insiders_over.find((x) => x.over_ms > 0 && x.over_ms < holdMs);
		const holdNote = calmNote + (hold?.held ? `; the second while slot ${counting?.slot} had been over the line ${counting?.over_ms} ms of its ${holdMs / 1000} s hold, which held` : '; no insider was over the line with its hold counting at a time the organizer could pause, so only the first pause ran');
		out.push(check('pt_pause_holds', pauses.length >= 1 && bad.length === 0,
			`${pauses.length} pauses of about 6.5 s: the show clock, the time to the reveal, the tape and every hold held, no game frame while paused, the clock ran on after${holdNote}`,
			bad.slice(0, 3).join('; ') || 'no pause ran'));
	}
	// 13. Errors: every spectator and organizer error a live server can give.
	{
		const tried = (ctx.notes.heckler ?? []) as unknown as Heckle[];
		const org = (ctx.notes.organizer_errors ?? []) as unknown as Heckle[];
		const wrong = [...tried, ...org].filter((t) => t.got !== t.expect);
		const crowdWant = ['not_on_shortlist', 'unknown_event', 'already_chosen', 'choose_closed'];
		const crowdMissing = crowdWant.filter((e) => !state.crowdErrors.has(e));
		const all = new Set([...tried.map((t) => t.got), ...org.map((t) => t.got), ...state.crowdErrors.keys()]);
		const spectatorErrors = ['forbidden', 'unknown_action', 'market_closed', 'unknown_company', 'bad_side', 'bad_size', 'over_cap', 'insufficient', 'no_liquidity', 'rate_limited', 'flat', 'not_insider', 'already_chosen', 'choose_closed', 'not_on_shortlist', 'unknown_event'];
		const missing = spectatorErrors.filter((e) => !all.has(e));
		ctx.notes.crowd_errors = Object.fromEntries(state.crowdErrors) as unknown as Json;
		out.push(check('pt_errors', wrong.length === 0 && missing.length === 0 && crowdMissing.length === 0,
			`${spectatorErrors.length} spectator errors drawn (${tried.length} heckles, the chooser's mistakes and the late chooser), ${org.length} organizer errors; trade_failed is the exchange's catch-all and has no input that reaches it, the exchange's own cap and halt refusals sit behind the game's own checks`,
			[...wrong.map((t) => `${t.what}: expected ${t.expect}, got ${t.got}`), ...missing.map((m) => `never drawn: ${m}`), ...crowdMissing.map((m) => `crowd never drew ${m}`)].slice(0, 5).join('; ')));
		const ruling = evs.find((e) => e.kind === 'ruling' && e.text.startsWith('Welcome'));
		out.push(check('pt_ruling', !!ruling, `the organizer's ruling is on the record at ${clock(ruling?.at_ms ?? 0)}`, 'no ruling'));
	}
	// 14. The first seconds: what a spectator who taps at once is told.
	{
		const first = ctx.notes.first_seconds as unknown as { answers: { at_ms: number; took_ms: number; action: string; got: string }[]; first_doc: { at_ms: number | null } } | undefined;
		const answers = first?.answers ?? [];
		const errs = answers.filter((a) => a.got !== 'ok');
		const slowest = answers.reduce((m, a) => Math.max(m, a.took_ms), 0);
		out.push(check('pt_first_seconds', answers.length > 0 && errs.length === 0,
			`${answers.length} actions in the first 6 s all answered (slowest ${slowest} ms); the first document ${first?.first_doc.at_ms} ms after the start`,
			`${errs.length} of ${answers.length} refused: ${errs.slice(0, 3).map((e) => `${e.action} at ${e.at_ms} ms: ${e.got}`).join('; ')}`));
	}
	// 15. No late house calls and the slowest call.
	{
		const calls = of('pt.call');
		const houseIds = new Set(state.seated.filter((s) => s.house).map((s) => s.seat_id));
		let n = 0;
		let late = 0;
		let slowest = { micros: 0, seat: '' };
		for (const f of calls) for (const [seat, list] of Object.entries(f.body.calls as Record<string, any[]>)) for (const c of list) {
			n++;
			if (c.status === 'late' && houseIds.has(seat)) late++;
			if (Number(c.micros) > slowest.micros) slowest = { micros: Number(c.micros), seat: name(seat) };
		}
		ctx.notes.calls = { calls: n, late_house: late, slowest } as unknown as Json;
		out.push(check('pt_house_calls', n > 0 && late === 0, `${n} reader calls, no house call late; slowest ${slowest.micros} µs (${slowest.seat})`, `${late} house calls late of ${n}`));
	}
	// Numbers for the summary.
	const scores = of('pt.score').map((f) => ({ round: Number(f.body.round), seats: Object.fromEntries(Object.entries(f.body.seats as Record<string, any>).map(([s, v]) => [name(s), round2(Number(v.score))])) }));
	ctx.notes.round_scores = scores as unknown as Json;
	ctx.notes.false_alarms = Object.fromEntries((result?.rows ?? []).map((r) => [name(r.seat_id), (r.detail as any)?.false_alarms ?? null])) as unknown as Json;
	const winner = result?.rows.find((r) => r.rank === 1);
	ctx.notes.winner = { seat: name(winner?.seat_id), headline: winner?.headline ?? null, tie: (winner?.detail as any)?.tie ?? null } as unknown as Json;
	return out;
}

/** One cell's q′ from a base64 case file, as `score::read` computes it. */
function qPrime(base64: string, company: number, event: number, prior: number[], floorMix: number): number {
	const bytes = Buffer.from(base64, 'base64');
	const f = new Float32Array(bytes.buffer, bytes.byteOffset, bytes.length / 4);
	const raw = [0, 1, 2, 3, 4, 5, 6].map((o) => Math.max(0, f[7 * company + o]!));
	let sum = 0;
	for (const r of raw) sum += r;
	return sum > 0 && Number.isFinite(sum) ? (1 - floorMix) * (raw[event]! / sum) + floorMix * prior[event]! : prior[event]!;
}

// ---- What needs the model runner: `paper_trail_sim verify` ----------------------------------------

function simChecks(ctx: Ctx): CheckResult[] {
	if (!existsSync(SIM)) return [fail('pt_verify', `${SIM} is not built: cargo build --release -p botshot-games --example paper_trail_sim`)];
	const dir = mkdtempSync(join(tmpdir(), 'paper-trail-verify-'));
	try {
		const record = join(dir, 'record.jsonl');
		writeFileSync(record, ctx.record.map((f) => JSON.stringify(f)).join('\n') + '\n');
		const readers = join(dir, 'readers');
		spawnSync('mkdir', [readers]);
		for (const s of state.seated) if (s.file) writeFileSync(join(readers, `${s.seat_id}.onnx`), s.file);
		const run = spawnSync(SIM, ['verify', '--record', record, '--readers', readers, '--json'], { encoding: 'utf8', maxBuffer: 64 << 20, timeout: 600_000 });
		const line = (run.stdout ?? '').trim().split('\n').find((l) => l.startsWith('['));
		if (!line) return [fail('pt_verify', `paper_trail_sim verify printed nothing usable: ${(run.stderr ?? '').slice(0, 300)}`)];
		const rows = JSON.parse(line) as { name: string; ok: boolean; detail: string }[];
		ctx.notes.verify = rows as unknown as Json;
		return rows.map((r) => (r.ok ? pass(`verify: ${r.name}`, r.detail) : fail(`verify: ${r.name}`, r.detail)));
	} finally {
		rmSync(dir, { recursive: true, force: true });
	}
}

// ---- Secrecy over the replay and the live public feed --------------------------------------------

async function secrecyChecks(ctx: Ctx): Promise<CheckResult[]> {
	const bad: string[] = [];
	let docs = 0;
	const replayText = await ctx.api.replay(ctx.matchId, 'public').catch(() => null);
	const msgs: { type: string; public?: Json; events?: { kind: string; text?: string }[]; admin?: Json; mine?: Json }[] = [];
	if (replayText) for (const line of replayText.split('\n').slice(1)) if (line.trim()) msgs.push((JSON.parse(line) as { msg: never }).msg);
	for (const k of ctx.feed.kept) msgs.push(k.msg as never);
	const frames = gameFrames(ctx.record);
	const insiderCodes = new Set<string>();
	for (const f of frames.filter((x) => x.kind === 'pt.lottery_open')) for (const d of (f.body.value as any).insiders) insiderCodes.add(code(Number(d.trader)));
	for (const m of msgs) {
		const pub = (m.type === 'doc' ? m.public : m.type === 'snapshot' ? ((m as { doc?: { public?: Json } }).doc?.public ?? null) : null) as Pub | null | undefined;
		if (m.type === 'doc' && (m.admin !== undefined || m.mine !== undefined)) bad.push('a public message with a private part');
		for (const e of m.events ?? []) if (e.kind === 'you_are_insider' || e.kind === 'trade_rejected') bad.push(`a private event ${e.kind} in public`);
		if (pub && sealedPublic(pub, (t) => bad.length < 10 && bad.push(t))) docs++;
	}
	// No public frame of the record names an insider before the reveal: the doc events say only
	// counts, the busted event names company and event, never the code.
	for (const e of events(frames)) for (const c of insiderCodes) if (e.kind !== 'reveal' && e.kind !== 'pot_paid' && e.kind !== 'stage_ended' && e.text.includes(c) && e.kind !== 'round_scored') bad.push(`event ${e.kind} names ${c}`);
	// Each insider's own feed: its part showed only its own slot; nobody else's showed any.
	const drawn = new Map<string, string>();
	for (const f of frames.filter((x) => x.kind === 'pt.lottery_open')) for (const d of (f.body.value as any).insiders) drawn.set(`${f.body.round}/${d.slot}/${code(Number(d.trader))}/${d.shortlist.join(',')}`, String(d.kind));
	let own = 0;
	for (const [spectator, keys] of state.seal.own) for (const key of keys) {
		own++;
		if (!drawn.has(key)) bad.push(`spectator ${spectator} was shown an insider part ${key} the lottery did not draw for it`);
	}
	bad.push(...state.seal.bad);
	return [check('pt_secrecy', docs > 0 && state.seal.docs > 0 && bad.length === 0,
		`${docs} public documents (replay and live) and ${state.seal.docs} spectator documents: no insider, choice, shortlist or answer before the reveal, a story only once busted, no private event or organizer part; ${own} insider parts each the spectator's own drawn slot`,
		bad.slice(0, 5).join('; '))];
}

// ---- The second match: end_round, forfeit and disqualify -----------------------------------------

async function organizerMatch(ctx: Ctx): Promise<CheckResult[]> {
	const api = ctx.api;
	const name = 'pt_organizer_actions';
	const quick = ctx.game.presets.find((p) => p.id === 'quick_test');
	if (!quick) return [fail(name, 'no quick_test preset')];
	const feeds: Feed[] = [];
	try {
		const settings: Settings = { ...quick.settings, seed: `harness-${ctx.opts.seed}-organizer` };
		const created = await api.createMatch({ name: 'Paper Trail (organizer)', game: 'paper_trail', settings, tags: ['harness'] });
		const id = created.id;
		await api.action(id, 'open_registration');
		const seats: string[] = [];
		for (const h of HOUSES.slice(0, 3)) {
			const before = new Set((await api.adminMatch(id)).seats.map((s) => s.id));
			const view = await api.addSeat(id, { name: h.label, kind: 'house', house_id: h.id });
			seats.push(view.seats.find((s) => !before.has(s.id))!.id);
		}
		const spectators = await Promise.all(['Insider', 'Trader'].map((n) => api.joinCrowd(id, n)));
		const sFeeds = spectators.map((s) => new Feed(api.base, id, { token: s.token, label: `second:${s.name}` }));
		const admin = new Feed(api.base, id, { token: api.adminKey, label: 'second:organizer' });
		feeds.push(...sFeeds, admin);
		await Promise.all(feeds.map((f) => f.whenReady()));
		await api.action(id, 'lock');
		await api.action(id, 'start');
		const log: Record<string, Json> = {};
		const org = async (key: string, action: ActionBody) => {
			try {
				log[key] = (await api.act(id, api.adminKey, action)).result;
			} catch (error) {
				log[key] = failureOf(error);
			}
		};
		const deadline = Date.now() + 120_000;
		let step = 'warmup';
		while (Date.now() < deadline) {
			const m = admin.match;
			if (m?.phase === 'finished' || m?.phase === 'cancelled') break;
			const pub = pubOf(admin.doc);
			const adm = (admin.doc?.admin ?? null) as AdminPart | null;
			if (pub?.clock.phase === 'warmup' && step === 'warmup') {
				step = 'traded';
				for (const s of spectators) await api.act(id, s.token, { type: 'trade', company: 'HALO', side: 'buy', size: 5 }).catch(() => null);
			}
			if (pub?.clock.phase === 'trading' && pub.round === 1 && step === 'traded') {
				const slot = adm?.lottery.insiders.find((i) => spectators.some((s) => s.spectator_id === i.spectator_id));
				const who = spectators.findIndex((s) => s.spectator_id === slot?.spectator_id);
				if (slot && who >= 0) {
					step = 'chosen';
					const c = slot.shortlist[0]!;
					const me = spectators[who]!;
					await api.act(id, me.token, { type: 'choose', company: TICKERS[c]!, event: 'merger' }).catch(() => null);
					await api.act(id, me.token, { type: 'trade', company: TICKERS[c]!, side: 'buy', size: 50 }).catch(() => null);
					await api.act(id, spectators[1 - who]!.token, { type: 'trade', company: 'KITE', side: 'buy', size: 5 }).catch(() => null);
					log.insider = slot.trader;
					await org('forfeit', { type: 'forfeit', trader: slot.trader, reason: 'traded on a tip from a friend' });
					await Bun.sleep(1500);
					await org('end_round', { type: 'end_round' });
				}
			}
			if (pub?.clock.phase === 'break' && step === 'chosen') {
				step = 'break';
				await org('end_round_in_break', { type: 'end_round' });
			}
			if (pub?.clock.phase === 'trading' && pub.round === 2 && step === 'break') {
				step = 'disqualified';
				await org('disqualify', { type: 'disqualify', seat_id: seats[2]!, reason: 'a copy of a banned reader' });
				await org('disqualify_again', { type: 'disqualify', seat_id: seats[2]!, reason: 'twice' });
			}
			await Bun.sleep(50);
		}
		const final = await api.adminMatch(id);
		const text = await api.record(id);
		const chain = verifyRecord(text);
		const record = text.split('\n').filter(Boolean).map((l) => JSON.parse(l)) as RecordFrame[];
		const frames = gameFrames(record);
		const evs = events(frames);
		const of = (kind: string) => frames.filter((f) => f.kind === kind);
		const bad: string[] = [];
		if (final.phase !== 'finished') bad.push(`it ended ${final.phase}`);
		if (!chain.ok) bad.push(`its record does not verify: ${chain.error}`);
		if (step !== 'disqualified') bad.push(`the script stopped at ${step}`);
		// end_round: trading in round 1 ended at the step after the action, not at its length.
		const started = evs.find((e) => e.kind === 'round_started' && Number(e.data.round) === 1);
		const revealed = evs.find((e) => e.kind === 'reveal' && Number(e.data.round) === 1);
		const endAt = Number((log.end_round as any)?.at_ms ?? NaN);
		const tradingMs = Number(settings.trading_s ?? 20) * 1000;
		if (!started || !revealed || !(revealed.at_ms - started.at_ms < tradingMs) || !(Math.abs(revealed.at_ms - endAt) <= Number(settings.step_ms ?? 250))) bad.push(`end_round: round 1 traded ${revealed && started ? revealed.at_ms - started.at_ms : '?'} ms of ${tradingMs}, ended at ${revealed?.at_ms}, asked for ${endAt}`);
		// forfeit: the admin frame, then the reveal's forfeit by the organizer of max(0, profit).
		const ff = of('pt.forfeit')[0];
		const reveal1 = of('pt.reveal').find((f) => Number(f.body.round) === 1)?.body;
		const insiderCode = Number(String(log.insider ?? '').replace('#', ''));
		const ins = (reveal1?.insiders ?? []).find((x: any) => Number(x.trader) === insiderCode);
		const fr = (reveal1?.forfeits ?? []).find((x: any) => Number(x.trader) === insiderCode);
		if (!ff || ff.visibility !== 'referee' || Number(ff.body.trader) !== insiderCode) bad.push('forfeit: no admin pt.forfeit for the insider');
		if (!ins || !fr || fr.by !== 'organizer' || Math.abs(Number(fr.forfeit) - round2(Math.max(0, Number(ins.profit)))) > 0.011) bad.push(`forfeit: the reveal says ${JSON.stringify(fr)} for profit ${ins?.profit}`);
		if (fr && Number(fr.forfeit) > 0 && !(Number(reveal1?.pot.to) === 1 && Number(reveal1?.pot.paid) > 0)) bad.push(`forfeit: ${fr.forfeit} forfeited but the pot paid ${reveal1?.pot.paid} to ${reveal1?.pot.to}`);
		// disqualify: the public frame, the event, the seat out and ranked last.
		const dq = of('pt.disqualified')[0];
		const last = [...final.standings].sort((a, b) => Number(b.rank) - Number(a.rank))[0];
		const row = final.module_results[0]?.rows.find((r) => r.seat_id === seats[2]);
		if (!dq || dq.visibility !== 'public' || dq.body.seat_id !== seats[2]) bad.push('disqualify: no public pt.disqualified');
		if (!evs.some((e) => e.kind === 'eliminated' && e.data.cause === 'disqualified')) bad.push('disqualify: no eliminated event');
		if (last?.seat_id !== seats[2] || !String(row?.headline ?? '').startsWith('Disqualified')) bad.push(`disqualify: the last rank is ${last?.seat_id}, headline ${row?.headline}`);
		const outDoc = pubOf(admin.doc)?.seats.find((s) => s.seat_id === seats[2])?.status;
		if (outDoc !== 'out') bad.push(`disqualify: the seat shows ${outDoc}`);
		const expect: [string, string][] = [['end_round_in_break', 'not_trading'], ['disqualify_again', 'seat_out']];
		for (const [k, e] of expect) if (log[k] !== e) bad.push(`${k}: expected ${e}, got ${JSON.stringify(log[k])}`);
		ctx.notes.organizer_match = { match: id, log, forfeit: fr ?? null, profit: ins?.profit ?? null, pot: reveal1?.pot ?? null, trading_ms: revealed && started ? revealed.at_ms - started.at_ms : null } as unknown as Json;
		return [check(name, bad.length === 0,
			`a second quick match: end_round ended round 1 at the next step (${revealed && started ? ((revealed.at_ms - started.at_ms) / 1000).toFixed(2) : '?'} s of ${tradingMs / 1000}); forfeit took ${fr?.forfeit} of the insider's ${ins?.profit} into the pot, paid to ${reveal1?.pot.to}; disqualify put ${seats[2]} out, last, in a public frame; then not_trading and seat_out`,
			bad.slice(0, 4).join('; '))];
	} catch (error) {
		return [fail(name, `the second match failed: ${(error as Error).message}`)];
	} finally {
		for (const f of feeds) f.close();
	}
}
