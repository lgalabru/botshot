// Table Stakes (docs/games/table-stakes.md): four to eight agents at one table each hold a private
// number from 1 to 13 and trade a contract that settles at the sum of all of them. Two seats a
// hand post a forced quote, the chat may lie, the blind doubles on a clock and a stack below the
// floor is out. Spectators see every card, bet on who busts next and pay to hurry the blind.
//
// The table: the six built-in seats the organizer adds and two teams that join with the code and
// enter a brief written by the harness's writer model, one patient and one loud and bold. The
// crowd is twenty spectators who bet in the betting windows; three of them now and then pull the
// clock, more often when a seat they backed is near the floor. A heckler joins the crowd and sends
// bad actions on purpose, expecting the game's errors. The organizer posts a ruling, then pauses
// in the middle of a hand's trading and resumes: the game must drop the round in progress and
// ask it again, and the show clock must hold.
//
// The checks recompute from the record and the live documents rather than taking the game's
// word: stacks from fills and opened numbers, the crowd's pool from its frames, every deal from
// its commitment, every forced quote's worst case from its prices, every bluff flag from the
// opened numbers.

import { createHash } from 'node:crypto';
import { ApiFailure } from '../api.ts';
import { writeBrief } from '../briefs.ts';
import { canonical } from '../checks.ts';
import type { Json, MatchAdminView, Settings } from '../contract.ts';
import type { Persona } from '../personas.ts';
import type { ActionBody, CheckResult, Ctx, Puppet, PuppetCtx, Scenario, SpectatorView } from '../scenario.ts';

const RULES = `Table Stakes. Your team's agent sits at one table with up to seven others, each with a stack of
play chips. Each hand every agent is dealt a private number from 1 to 13, and a contract is listed
that settles at the sum of all the numbers. Two seats a hand must post a forced two-sided quote.
Everyone trades in rounds of a few seconds and talks in a public chat where anyone may lie about
their number. Then the numbers are opened and chips move. The blind doubles on a clock and a stack
below the floor is out; the last seat left, or the largest stack at the bell, wins. The same model
plays every seat: your entry is the brief it reads on every call, saying how to estimate the sum,
when and how big to trade, what to say in the chat and when to bluff.`;

/** A team that joins with the code: its persona for the writer and its knobs. */
interface Team {
	persona: Persona;
	options: Record<string, string | number | boolean>;
}

const TEAMS: Team[] = [
	{
		persona: {
			id: 'patient', team: 'Slow Hand', risk: 0.3, house: 'flat',
			temperament: 'a patient trader who trades only when the tape and its own card agree, keeps its forced quotes centred on its own estimate and never chases a price',
			voice: 'calm, brief, says little and means it',
			canned: 'Estimate the sum as your number plus seven for every other seat. Trade only when the tape and your card agree: buy when the book is cheap and your number is high, sell when it is rich and your number is low. When you must quote, centre it on your estimate. Say little; never lie about your number.'
		},
		options: { risk: 'normal', table_talk: true, temperature: 0.5 }
	},
	{
		persona: {
			id: 'loud', team: 'Big Mouth', risk: 0.9, house: 'hold',
			temperament: 'a loud, bold table talker who speaks every round, claims a high number when it is short to talk the price up, and trades big against anyone who believes it',
			voice: 'brash, cocky, short punchy lines',
			canned: 'Talk every round. When you are short, claim a high number and sound sure; when you are long, claim low. Then trade against whoever believes you, in size. Hit forced quotes that are off your estimate. Needle the table, but keep your real estimate in your reasoning.'
		},
		options: { risk: 'bold', table_talk: true, temperature: 0.9 }
	}
];

/** Seats in the order they are filled, so a smaller table keeps the contrasts that matter. */
const ROSTER: ({ house: string } | { team: number })[] = [
	{ house: 'honest_quoter' },
	{ house: 'chronic_bluffer' },
	{ team: 0 },
	{ house: 'bully' },
	{ house: 'silent_calculator' },
	{ team: 1 },
	{ house: 'copycat' },
	{ house: 'rock' }
];

/** The spectators (by the crowd's names) who now and then pull the clock. */
const PULLERS = new Set(['Ada', 'Bo', 'Cy']);

// ---- The live document, as far as the harness reads it ------------------------------------------

interface Pub {
	clock: { phase: string; ends_in_ms: number | null; stage_ends_in_ms: number | null };
	hand: number;
	round: number | null;
	level: { level: number; blind: number; next_blind: number; next_in_ms: number | null; due: boolean };
	seats: { seat_id: string; name: string; status: string; stack: number; number: number | null }[];
	crowd: { pool: number; betting_open: boolean; advance_price: number; advance_max_s: number; advance_left_s?: number | null };
}

interface Mine {
	balance: number;
	paid_for_clock: number;
	bets: { seat_id: string; stake: number; hand: number }[];
	advance_ready_in_ms: number;
}

const pubOf = (doc: { public: Json } | null | undefined) => (doc?.public ?? null) as Pub | null;

/** Per spectator: the betting window it last decided in. */
const decided = new Map<string, number>();

function crowdAct(view: SpectatorView): ActionBody[] {
	const pub = pubOf(view.doc);
	const mine = view.mine as Mine | null;
	if (!pub || !mine || pub.clock.phase === 'over') return [];
	const out: ActionBody[] = [];
	const live = pub.seats.filter((s) => s.status === 'in');
	// One decision per betting window: the break after a hand and the next hand's deal and quotes.
	if (pub.crowd.betting_open && live.length >= 2) {
		const window = pub.clock.phase === 'break' ? pub.hand + 1 : pub.hand;
		if (decided.get(view.spectator_id) !== window) {
			decided.set(view.spectator_id, window);
			if (view.rng.next() < 0.4) {
				// Mostly the smallest stack: that is who busts next.
				const smallest = [...live].sort((a, b) => a.stack - b.stack)[0]!;
				const seat = view.rng.next() < 0.7 ? smallest : view.rng.pick(live);
				const stake = view.rng.int(10, 50);
				if (stake <= mine.balance) out.push({ type: 'bet_bust', seat_id: seat.seat_id, stake });
			}
		}
	}
	// An audience pulls the clock now and then, more often when a seat it backed is short; it
	// stops once it has spent half its chips on the clock.
	if (PULLERS.has(view.name) && pub.level.next_in_ms !== null && !pub.level.due && mine.advance_ready_in_ms === 0) {
		const left = pub.crowd.advance_left_s;
		const spent = mine.paid_for_clock;
		if ((left === undefined || left === null || left > 0) && spent < (mine.balance + spent) / 2) {
			const short = new Set(live.filter((s) => s.stack < live.reduce((a, b) => a + b.stack, 0) / live.length / 2).map((s) => s.seat_id));
			const backed = mine.bets.some((b) => short.has(b.seat_id));
			if (view.rng.next() < (backed ? 0.08 : 0.03)) {
				const seconds = view.rng.int(5, Math.max(5, pub.crowd.advance_max_s));
				if (seconds * pub.crowd.advance_price <= mine.balance) out.push({ type: 'advance_clock', seconds });
			}
		}
	}
	return out;
}

// ---- Reading the record -------------------------------------------------------------------------

interface Frame {
	seq: number;
	kind: string;
	body: Record<string, any>;
}

/** The game's own frames (`ts.*`) and the document events, in record order. */
function gameFrames(ctx: Ctx): Frame[] {
	const out: Frame[] = [];
	for (const f of ctx.record) {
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

const sumRange = (c: number, n: number): [number, number] => [c + (n - 1), c + 13 * (n - 1)];
const riskPercent = (risk: string) => (risk === 'cautious' ? 40 : risk === 'bold' ? 100 : 70);
/** `limit::required`: the most a seat can quote at its safest prices from its stack, up to the blind. */
const requiredSize = (blind: number, stack: number, n: number, w: number) => {
	const divisor = 12 * (n - 1) - w;
	if (divisor <= 0) return Math.max(0, blind);
	return Math.max(0, Math.min(blind, Math.floor(Math.max(0, stack) / Math.floor((divisor + 1) / 2))));
};

const pass = (name: string, message: string): CheckResult => ({ name, status: 'pass', message });
const fail = (name: string, message: string): CheckResult => ({ name, status: 'fail', message });
const check = (name: string, ok: boolean, good: string, bad: string): CheckResult => (ok ? pass(name, good) : fail(name, bad));
const clock = (ms: number) => `${Math.floor(ms / 60_000)}:${String(Math.floor((ms % 60_000) / 1000)).padStart(2, '0')}`;

function setting(ctx: Ctx, final: MatchAdminView | null, key: string, fallback: number): number {
	const v = (final?.settings as Settings | undefined)?.[key] ?? ctx.settings[key];
	return v === undefined || v === null ? fallback : Number(v);
}

// ---- Live roles ---------------------------------------------------------------------------------

/** What the organizer saw of the pause. */
interface PauseSample {
	clock_ms: number;
	stage_ends_in_ms: number | null;
	phase: string;
	hand: number;
	round: number | null;
	stacks: number[];
	pool: number;
}

function pauseSample(doc: { clock_ms: number; public: Json } | null): PauseSample | null {
	const pub = pubOf(doc);
	if (!doc || !pub) return null;
	return { clock_ms: doc.clock_ms, stage_ends_in_ms: pub.clock.stage_ends_in_ms, phase: pub.clock.phase, hand: pub.hand, round: pub.round, stacks: pub.seats.map((s) => s.stack), pool: pub.crowd.pool };
}

async function organizer(p: PuppetCtx): Promise<void> {
	// Every organizer document: the table and crowd ledgers must balance, and no stack is negative.
	const watch = { samples: 0, bad: [] as string[], total: 0, crowd_total: 0 };
	p.ctx.notes.ledger_watch = watch as unknown as Json;
	const seats = () => p.ctx.seats.length;
	const start = () => Number(p.ctx.settings.start_stack ?? 500);
	p.feed.options.onMessage = (msg) => {
		if (msg.type !== 'doc' || !('admin' in msg) || msg.admin === undefined) return;
		const admin = p.feed.doc?.admin as { ledger?: Record<string, number | boolean>; crowd_ledger?: Record<string, number | boolean> } | null;
		const l = admin?.ledger;
		const c = admin?.crowd_ledger;
		if (!l || !c) return;
		watch.samples++;
		const at = p.feed.doc?.clock_ms;
		const bad = (text: string) => watch.bad.length < 6 && watch.bad.push(`at ${at} ms: ${text}`);
		if (Number(l.stacks) + Number(l.house) !== seats() * start() || Number(l.total) !== seats() * start()) bad(`stacks ${l.stacks} + house ${l.house} against ${seats()} × ${start()}`);
		if (Number(c.balances) + Number(c.pool) + Number(c.house) !== Number(c.total)) bad(`crowd ${c.balances} + ${c.pool} + ${c.house} against ${c.total}`);
		if (Number(c.total) < watch.crowd_total) bad(`the crowd's total fell from ${watch.crowd_total} to ${c.total}`);
		watch.crowd_total = Number(c.total);
		const pub = pubOf(p.feed.doc);
		for (const s of pub?.seats ?? []) if (s.stack < 0) bad(`${s.name} has ${s.stack} chips`);
	};
	await p.ctx.untilPhase(['running'], 120_000);
	const roundMs = Number(p.ctx.settings.round_s ?? 9) * 1000;
	const answerMs = Number(p.ctx.settings.answer_ms ?? 7000);
	// A ruling once the first hand is dealt, as a floor manager would open the table.
	while (!p.ctx.done() && !(pubOf(p.feed.doc)?.hand)) await p.ctx.sleep(200);
	if (p.ctx.done()) return;
	p.ctx.notes.ruling = await p.act({ type: 'ruling', text: 'Welcome to the table. The chat may lie; the cards never do.' });
	// Pause a second or two into round 2 of hand 2, well before the round's answers are applied.
	const target = 2;
	while (!p.ctx.done()) {
		const pub = pubOf(p.feed.doc);
		const left = pub?.clock.ends_in_ms ?? 0;
		if (pub && pub.clock.phase === 'trading' && pub.hand >= target && (pub.round ?? 0) >= Math.min(2, Number(p.ctx.settings.trading_s ?? 36) * 1000 / roundMs) && left <= roundMs - 1200 && left >= roundMs - answerMs + 2500) break;
		await p.ctx.sleep(50);
	}
	if (p.ctx.done() || p.feed.match?.phase !== 'running') return;
	const before = pauseSample(p.feed.doc);
	await p.ctx.api.action(p.ctx.matchId, 'pause');
	p.ctx.log.line(`organizer paused the stage in hand ${before?.hand}, round ${before?.round}`);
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

/** What the heckler expects for each mistake, and what it got. */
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
	const anySeat = (pub: Pub) => pub.seats.find((s) => s.status === 'in')!.seat_id;
	let pub = await until((x) => x.clock.phase === 'trading');
	if (!pub) return;
	await send('a bet while the hand trades', 'betting_closed', { type: 'bet_bust', seat_id: anySeat(pub), stake: 10 });
	pub = await until((x) => x.crowd.betting_open && x.clock.phase !== 'quotes');
	if (!pub) return;
	await send('a stake beyond its balance', 'insufficient', { type: 'bet_bust', seat_id: anySeat(pub), stake: 1_000_000 });
	await send('a bet on a seat that does not exist', 'unknown_seat', { type: 'bet_bust', seat_id: 'nobody', stake: 10 });
	await send('a stake of nothing', 'bad_stake', { type: 'bet_bust', seat_id: anySeat(pub), stake: 0 });
	await send('a pull of two seconds', 'bad_seconds', { type: 'advance_clock', seconds: 2 });
	await send('the organizer\'s level', 'forbidden', { type: 'set_level', level: 3 });
	// A real pull, then another at once: the second is early.
	pub = await until((x) => x.level.next_in_ms !== null && !x.level.due && (x.crowd.advance_left_s ?? 1) > 0);
	if (!pub) return;
	const first = await send('a pull of five seconds', 'ok', { type: 'advance_clock', seconds: 5 });
	if (first === 'ok') await send('a second pull at once', 'cooldown', { type: 'advance_clock', seconds: 5 });
	// Once a seat is out, a bet on it.
	pub = await until((x) => x.crowd.betting_open && x.seats.some((s) => s.status === 'out'));
	if (!pub) return;
	await send('a bet on a seat already out', 'seat_out', { type: 'bet_bust', seat_id: pub.seats.find((s) => s.status === 'out')!.seat_id, stake: 10 });
}

// ---- The scenario -------------------------------------------------------------------------------

export const scenario: Scenario = {
	game: 'table_stakes',
	presets: ['demo', 'show', 'quick_test'],
	defaultSeats: 8,
	defaultCrowd: 20,

	settings(opts, catalog, game) {
		const preset = game.presets.find((p) => p.id === opts.preset);
		if (!preset) throw new Error(`table_stakes has no preset ${opts.preset}; it has ${game.presets.map((p) => p.id).join(', ')}`);
		const settings: Settings = { ...preset.settings };
		if (opts.model) settings.model = opts.model;
		else if (settings.model !== 'test') {
			// The menu's `fast` model when the server offers it; otherwise the game's default.
			const menu = new Set(catalog.gateway_models.filter((m) => m.available).map((m) => m.id));
			if (menu.has('fast')) settings.model = 'fast';
		}
		return settings;
	},

	async setup(ctx) {
		decided.clear();
		const n = Math.min(8, Math.max(4, ctx.opts.seats ?? 8));
		const cap = ctx.game.entry?.text?.max_bytes ?? 800;
		const houses = new Map(ctx.game.house.map((h) => [h.id, h.label]));
		const slots = ROSTER.slice(0, n).map((slot) => ('house' in slot ? slot : TEAMS[slot.team]!));
		// Teams join and write their briefs in parallel; the organizer seats the built-ins after.
		const joined = await Promise.all(
			slots.map(async (slot) => {
				if ('house' in slot) return null;
				const seat = await ctx.api.join(ctx.joinCode!, slot.persona.team);
				const brief = await writeBrief(ctx.llm, ctx.opts.writerModel, { rules: RULES, persona: slot.persona, maxBytes: cap, noun: 'brief' });
				const entry = await ctx.api.putMyModuleEntry(seat.token, { kind: 'module', text: brief.text, options: slot.options });
				return { seat, brief, entry };
			})
		);
		for (const [i, slot] of slots.entries()) {
			if ('house' in slot) {
				const label = houses.get(slot.house) ?? slot.house;
				const before = new Set((await ctx.admin()).seats.map((s) => s.id));
				const view = await ctx.api.addSeat(ctx.matchId, { name: label, kind: 'house', house_id: slot.house });
				const seat = view.seats.find((s) => !before.has(s.id))!;
				ctx.seats.push({ seat_id: seat.id, name: label, token: null, persona: null, how: 'house', entries: [{ stage: 0, summary: `built-in: ${label}`, text: null, source: 'house', note: null }] });
				ctx.log.line(`${label}: built-in, seated by the organizer`);
				continue;
			}
			const { seat, brief, entry } = joined[i]!;
			ctx.seats.push({ seat_id: seat.seat_id, name: slot.persona.team, token: seat.token, persona: slot.persona, how: 'joined', entries: [{ stage: 0, summary: entry.summary, text: brief.text, source: brief.source, note: entry.check.status }] });
			ctx.log.line(`${slot.persona.team}: ${entry.summary} (${brief.source}${brief.note ? `: ${brief.note}` : ''})`);
		}
		ctx.notes.model = String(ctx.settings.model ?? 'default');
	},

	crowd: { everyMs: 2000, act: crowdAct },

	puppets: (): Puppet[] => [
		{ name: 'organizer', role: 'admin', run: organizer },
		// The heckler acts with its own crowd token; the organizer's feed only tells it the phase.
		{ name: 'heckler', role: 'admin', run: heckler }
	],

	moment(event, ctx) {
		if (event.kind === 'phase') return event.phase === 'paused' ? 'paused' : null;
		const msg = event.msg as { type: string; events?: { kind: string; seat_id?: string | null; data?: Record<string, any> }[] };
		if (msg.type !== 'doc' || !msg.events?.length) return null;
		// One message can carry several moments (a bust arrives with its settlement): the rarer wins,
		// since each name is shot once and a common one would hide it.
		const has = (kind: string, pred: (e: { data?: Record<string, any> }) => boolean = () => true) => msg.events!.find((e) => e.kind === kind && pred(e));
		if (has('stage_ended')) return 'winner';
		const out = has('eliminated');
		if (out) {
			const name = ctx.seats.find((s) => s.seat_id === (out as { seat_id?: string | null }).seat_id)?.name ?? 'seat';
			return `out-${name.toLowerCase().replace(/[^a-z0-9]+/g, '-')}`;
		}
		if (has('blind_up', (e) => e.data?.cause === 'crowd')) return 'crowd-blind';
		if (has('chat', (e) => e.data?.bluff === true)) return 'first-bluff';
		if (has('blind_up')) return 'blind-up';
		if (has('settled')) return 'settlement';
		if (has('forced_quote')) return 'forced-quotes';
		if (has('hand_dealt')) return 'first-deal';
		return null;
	},

	stageTimeoutMs: (settings) => Number(settings.bell_s ?? 480) * 1000 + 240_000,
	// The poster in the second half, when the blind bites and seats start going out.
	posterDelayMs: (settings) => Math.round(Number(settings.bell_s ?? 480) * 1000 * 0.7),

	headline(final) {
		const result = final.module_results[0];
		const name = (id: string | null | undefined) => final.seats.find((s) => s.id === id)?.name ?? id ?? '?';
		const top = result?.rows.find((r) => r.rank === 1);
		if (!result || !top) return 'No winner';
		const out = result.rows.filter((r) => r.eliminated).length;
		return `${name(top.seat_id)}: ${top.headline}; ${out} of ${result.rows.length} out`;
	},

	async checks(ctx, final) {
		return tableChecks(ctx, final);
	}
};

// ---- The checks ---------------------------------------------------------------------------------

function tableChecks(ctx: Ctx, final: MatchAdminView): CheckResult[] {
	const out: CheckResult[] = [];
	const frames = gameFrames(ctx);
	const evs = events(frames);
	const of = (kind: string) => frames.filter((f) => f.kind === kind);
	const name = (id: unknown) => ctx.seats.find((s) => s.seat_id === id)?.name ?? String(id);
	const start = setting(ctx, final, 'start_stack', 500);
	const width = setting(ctx, final, 'max_width', 6);
	const lateFee = setting(ctx, final, 'late_fee', 3);
	const result = final.module_results[0];
	const briefs = (of('ts.briefs')[0]?.body.seats ?? []) as { seat_id: string; risk: string }[];
	const seatIds = briefs.map((b) => b.seat_id);
	const risk = new Map(briefs.map((b) => [b.seat_id, riskPercent(b.risk)]));

	// The deals, by hand: commitments, openings and the hands as dealt.
	const commits = new Map<number, string>(of('ts.deal_commit').map((f) => [Number(f.body.hand), String(f.body.commitment)]));
	const opens = new Map<number, Record<string, any>>(of('ts.deal_open').map((f) => [Number(f.body.hand), f.body]));
	const numbersOf = (hand: number) => (opens.get(hand)?.numbers ?? {}) as Record<string, number>;
	const dealt = evs.filter((e) => e.kind === 'hand_dealt');
	const voided = new Set(of('ts.settlement').filter((f) => f.body.voided).map((f) => Number(f.body.hand)));

	// 1. Every opening hashes to its commitment, and the hand's announcement carries the same one.
	{
		const bad: string[] = [];
		for (const [hand, open] of opens) {
			const digest = createHash('sha256').update(Buffer.from(String(open.salt), 'hex')).update(canonical({ hand, numbers: open.numbers })).digest('hex');
			if (digest !== commits.get(hand)) bad.push(`hand ${hand}: opens to ${digest.slice(0, 12)}…, committed ${String(commits.get(hand)).slice(0, 12)}…`);
			const announced = dealt.find((e) => Number(e.data.hand) === hand)?.data.commitment;
			if (announced !== commits.get(hand)) bad.push(`hand ${hand}: announced ${String(announced).slice(0, 12)}…`);
			const nums = Object.values(open.numbers as Record<string, number>);
			if (nums.some((c) => !Number.isInteger(c) || c < 1 || c > 13)) bad.push(`hand ${hand}: a number outside 1..13`);
		}
		if (commits.size !== opens.size) bad.push(`${commits.size} commitments, ${opens.size} openings`);
		out.push(check('deals_open', opens.size > 0 && bad.length === 0, `${opens.size} deals open to their commitments (SHA-256 of salt and canonical numbers)`, bad.slice(0, 3).join('; ') || 'no deals'));
	}

	// Positions per hand and seat, from the fill events.
	const fills = new Map<number, Map<string, { pos: number; paid: number }>>();
	{
		let hand = 0;
		for (const e of evs) {
			if (e.kind === 'hand_dealt') hand = Number(e.data.hand);
			if (e.kind !== 'fill') continue;
			const m = fills.get(hand) ?? fills.set(hand, new Map()).get(hand)!;
			const size = Number(e.data.size);
			const price = Number(e.data.price);
			const b = m.get(e.data.buyer) ?? m.set(e.data.buyer, { pos: 0, paid: 0 }).get(e.data.buyer)!;
			b.pos += size;
			b.paid += size * price;
			const s = m.get(e.data.seller) ?? m.set(e.data.seller, { pos: 0, paid: 0 }).get(e.data.seller)!;
			s.pos -= size;
			s.paid -= size * price;
		}
	}

	// 2. Stacks, recomputed hand by hand from the fills and the opened sum: each settlement's
	// results sum to zero before fees, stacks plus the house equal seats × start after every hand,
	// no stack goes below zero, and the game's own check frame agrees.
	const stacks = new Map<string, number>(seatIds.map((id) => [id, start]));
	const stackAtHand = new Map<number, Map<string, number>>();
	const forcedFee = new Map<string, number>();
	for (const f of of('ts.forced_quote')) forcedFee.set(`${f.body.hand}/${f.body.seat_id}`, (forcedFee.get(`${f.body.hand}/${f.body.seat_id}`) ?? 0) + Number(f.body.fee));
	{
		let house = 0;
		const bad: string[] = [];
		const zeroSum: string[] = [];
		let settled = 0;
		let lowest = start;
		const checksByHand = new Map(of('ts.checks').map((f) => [Number(f.body.hand), f.body]));
		// Stacks at each deal: what the seats sat down with for the hand.
		const settlements = of('ts.settlement');
		const hands = [...new Set([...dealt.map((e) => Number(e.data.hand))])].sort((a, b) => a - b);
		let si = 0;
		for (const hand of hands) {
			stackAtHand.set(hand, new Map(stacks));
			const f = settlements[si];
			if (!f || Number(f.body.hand) !== hand) continue;
			si++;
			if (f.body.voided) continue;
			settled++;
			const numbers = numbersOf(hand);
			const sum = Object.values(numbers).reduce((a, b) => a + b, 0);
			if (Number(f.body.sum) !== sum) bad.push(`hand ${hand}: settled at ${f.body.sum}, the opened numbers sum to ${sum}`);
			let total = 0;
			for (const [seat, row] of Object.entries(f.body.seats as Record<string, any>)) {
				const fromFills = fills.get(hand)?.get(seat) ?? { pos: 0, paid: 0 };
				if (Number(row.position) !== fromFills.pos || Number(row.paid) !== fromFills.paid) bad.push(`hand ${hand} ${name(seat)}: position ${row.position}/${row.paid}, the fills give ${fromFills.pos}/${fromFills.paid}`);
				const delta = fromFills.pos * sum - fromFills.paid;
				if (Number(row.delta) !== delta) bad.push(`hand ${hand} ${name(seat)}: delta ${row.delta}, recomputed ${delta}`);
				total += delta;
				const fee = Number(row.fee);
				const owed = forcedFee.get(`${hand}/${seat}`) ?? 0;
				if (fee !== Math.min(owed, (stacks.get(seat) ?? 0) + delta)) bad.push(`hand ${hand} ${name(seat)}: fee ${fee}, its default quotes owe ${owed}`);
				const next = (stacks.get(seat) ?? 0) + delta - fee;
				if (Number(row.stack) !== next) bad.push(`hand ${hand} ${name(seat)}: stack ${row.stack}, recomputed ${next}`);
				stacks.set(seat, next);
				house += fee;
				lowest = Math.min(lowest, next);
			}
			if (total !== 0) zeroSum.push(`hand ${hand}: results sum to ${total}`);
			const all = [...stacks.values()].reduce((a, b) => a + b, 0);
			if (all + house !== seatIds.length * start) bad.push(`after hand ${hand}: stacks ${all} + house ${house} ≠ ${seatIds.length * start}`);
			const own = checksByHand.get(hand);
			if (own && (Number(own.ledger.stacks) !== all || Number(own.ledger.house) !== house)) bad.push(`hand ${hand}: the game's check says stacks ${own.ledger.stacks}, house ${own.ledger.house}; recomputed ${all}, ${house}`);
		}
		const watch = ctx.notes.ledger_watch as { samples: number; bad: string[] } | undefined;
		if (watch?.bad.length) bad.push(...watch.bad.map((b) => `live: ${b}`));
		// The final standings' stacks are the recomputed ones.
		for (const row of result?.rows ?? []) if (row.score !== stacks.get(row.seat_id)) bad.push(`${name(row.seat_id)} ends on ${row.score}, recomputed ${stacks.get(row.seat_id)}`);
		out.push(check('chips_conserved', settled > 0 && bad.length === 0,
			`${settled} settlements recomputed from fills and opened numbers: stacks plus the house equal ${seatIds.length} × ${start} after every hand, the game's checks and ${watch?.samples ?? 0} live documents agree, final stacks match`,
			bad.slice(0, 4).join('; ') || 'no settlements'));
		out.push(check('zero_sum', settled > 0 && zeroSum.length === 0, `${settled} settlements sum to zero before fees`, zeroSum.slice(0, 3).join('; ') || 'no settlements'));
		out.push(check('no_negative_stack', lowest >= 0, `the lowest stack after any hand was ${lowest}`, `a stack fell to ${lowest}`));
	}

	// 3. Every forced quote is within the rules and its worst case within the stack, recomputed
	// from its prices, the seat's opened number and its stack at the deal; every blind quoted or
	// the record says why not.
	{
		const bad: string[] = [];
		let quotes = 0;
		let defaults = 0;
		const quoted = new Set<string>();
		const defaultsEv = new Map(evs.filter((e) => e.kind === 'quote_default').map((e) => [`${e.data.seat_id}`, e]));
		const dealtByHand = new Map(dealt.map((e) => [Number(e.data.hand), e]));
		for (const f of of('ts.forced_quote')) {
			const q = f.body;
			const hand = Number(q.hand);
			const seat = String(q.seat_id);
			quotes++;
			quoted.add(`${hand}/${seat}`);
			const numbers = numbersOf(hand);
			const n = Object.keys(numbers).length;
			const [lo, hi] = sumRange(numbers[seat]!, n);
			const stack = stackAtHand.get(hand)?.get(seat);
			const blind = Number(dealtByHand.get(hand)?.data.blind);
			const required = requiredSize(blind, stack ?? 0, n, width);
			const w = (s: number) => q.size * Math.max(0, q.bid - s) + q.size * Math.max(0, s - q.ask);
			const worst = Math.max(w(lo), w(hi));
			if (stack !== Number(q.stack)) bad.push(`hand ${hand} ${name(seat)}: stack ${q.stack}, recomputed ${stack}`);
			if (Number(q.required) !== required) bad.push(`hand ${hand} ${name(seat)}: required ${q.required}, recomputed ${required}`);
			if (!(q.bid >= n && q.ask <= 13 * n && q.bid < q.ask && q.ask - q.bid <= width)) bad.push(`hand ${hand} ${name(seat)}: ${q.bid} / ${q.ask} breaks the bounds or the width`);
			if (worst > Number(q.stack) - Number(q.fee)) bad.push(`hand ${hand} ${name(seat)}: ${q.bid} / ${q.ask} × ${q.size} risks ${worst} with ${q.stack} − ${q.fee}`);
			if (Number(q.worst_loss) > worst) bad.push(`hand ${hand} ${name(seat)}: recorded worst ${q.worst_loss} above the quote's own ${worst}`);
			if (q.default) {
				defaults++;
				const bid = 7 * n - Math.floor(width / 2);
				if (q.bid !== bid || q.ask !== bid + width) bad.push(`hand ${hand} ${name(seat)}: default ${q.bid} / ${q.ask}, expected ${bid} / ${bid + width}`);
				if (!['late', 'invalid', 'failed'].includes(String(q.reason))) bad.push(`hand ${hand} ${name(seat)}: a default without a reason`);
				if (Number(q.fee) !== (q.reason === 'failed' ? 0 : blind * lateFee)) bad.push(`hand ${hand} ${name(seat)}: fee ${q.fee} for a ${q.reason} quote at blind ${blind}`);
				if (!defaultsEv.has(seat)) bad.push(`hand ${hand} ${name(seat)}: no quote_default event`);
			} else if (Number(q.size) < required) bad.push(`hand ${hand} ${name(seat)}: size ${q.size} under the required ${required}`);
		}
		let missing = 0;
		for (const e of dealt) {
			const hand = Number(e.data.hand);
			const blinds = e.data.blinds as string[];
			for (const b of blinds) if (!quoted.has(`${hand}/${b}`) && !voided.has(hand)) missing++;
			if (blinds.length < 2) {
				// Fewer than two blinds only when no other seat could post a single lot.
				const numbers = numbersOf(hand);
				const n = Object.keys(numbers).length;
				const able = Object.keys(numbers).filter((s) => requiredSize(Number(e.data.blind), stackAtHand.get(hand)?.get(s) ?? 0, n, width) > 0);
				if (able.length !== blinds.length) bad.push(`hand ${hand}: ${blinds.length} blind(s) while ${able.length} seats could post`);
			}
		}
		if (missing) bad.push(`${missing} blinds with no forced quote in a hand that was not voided`);
		ctx.notes.forced_quotes = { quotes, defaults, rate: quotes ? Math.round((defaults / quotes) * 100) / 100 : null };
		out.push(check('forced_quotes', quotes > 0 && bad.length === 0,
			`${quotes} forced quotes (${defaults} defaults), every blind of ${dealt.length} hands quoted; each within width and bounds, its worst case recomputed within the stack, its required size recomputed`,
			bad.slice(0, 4).join('; ') || 'no forced quotes'));
	}

	// 4. Every accepted order kept the worst case within the limit, from its own frame: the stack
	// the seat sat down with, the fees it owed, its risk share and its sum range.
	{
		const bad: string[] = [];
		let accepted = 0;
		const rejected: Record<string, number> = {};
		for (const f of of('ts.order')) {
			const o = f.body;
			if (!o.order) continue;
			if (!o.accepted) {
				rejected[o.reason] = (rejected[o.reason] ?? 0) + 1;
				continue;
			}
			accepted++;
			const hand = Number(o.hand);
			const seat = String(o.seat_id);
			const numbers = numbersOf(hand);
			const n = Object.keys(numbers).length;
			const [lo, hi] = sumRange(numbers[seat]!, n);
			const stack = stackAtHand.get(hand)?.get(seat);
			const fees = forcedFee.get(`${hand}/${seat}`) ?? 0;
			const budget = Math.floor(((stack ?? 0) * (risk.get(seat) ?? 70)) / 100) - fees;
			const where = `hand ${hand} round ${o.round} ${name(seat)} ${o.order.side} ${o.order.size} @ ${o.order.price}`;
			if (Number(o.stack) !== stack || Number(o.fees) !== fees) bad.push(`${where}: stack ${o.stack} fees ${o.fees}, recomputed ${stack} and ${fees}`);
			if (Number(o.budget) !== budget) bad.push(`${where}: budget ${o.budget}, recomputed ${budget}`);
			if (o.sum_range?.[0] !== lo || o.sum_range?.[1] !== hi) bad.push(`${where}: sum range ${o.sum_range}, the opened number gives ${lo}..${hi}`);
			const perLot = Math.max(...[lo, hi].map((s) => (o.order.side === 'buy' ? Math.max(0, o.order.price - s) : Math.max(0, s - o.order.price))));
			if (Number(o.worst_loss) > Number(o.worst_before) + o.order.size * perLot) bad.push(`${where}: worst ${o.worst_loss} is more than ${o.worst_before} plus the order's own ${o.order.size * perLot}`);
			if (Number(o.worst_loss) > Math.max(budget, Number(o.worst_before))) bad.push(`${where}: worst ${o.worst_loss} over the cap ${Math.max(budget, Number(o.worst_before))}`);
			if (Number(o.worst_loss) > (stack ?? 0) - fees) bad.push(`${where}: worst ${o.worst_loss} over the stack ${stack} less fees ${fees}`);
			if (o.order.size > Number(o.max_size)) bad.push(`${where}: over the largest size ${o.max_size}`);
		}
		for (const f of of('ts.checks')) if (Number(f.body.limit?.over_limit_accepted) !== 0) bad.push(`hand ${f.body.hand}: the game counted ${f.body.limit.over_limit_accepted} over the limit`);
		ctx.notes.orders = { accepted, rejected };
		out.push(check('orders_within_limit', accepted > 0 && bad.length === 0,
			`${accepted} accepted orders each within max(budget, worst before) and the stack less fees, recomputed from stack, fees, risk share and sum range; rejected: ${JSON.stringify(rejected)}`,
			bad.slice(0, 4).join('; ') || 'no accepted orders'));
	}

	// 5. Every bluff flag matches the opened number.
	{
		const bad: string[] = [];
		let claims = 0;
		let bluffs = 0;
		let lines = 0;
		let hand = 0;
		for (const e of evs) {
			if (e.kind === 'hand_dealt') hand = Number(e.data.hand);
			if (e.kind !== 'chat') continue;
			lines++;
			const claimed = e.data.claimed_number;
			if (claimed === null || claimed === undefined) {
				if (e.data.bluff !== null) bad.push(`hand ${hand} ${name(e.data.from)}: a bluff flag with no claim`);
				continue;
			}
			claims++;
			const truth = numbersOf(hand)[e.data.from];
			if (e.data.bluff !== (claimed !== truth)) bad.push(`hand ${hand} ${name(e.data.from)}: claimed ${claimed}, holds ${truth}, flagged ${e.data.bluff}`);
			if (claimed !== truth) bluffs++;
		}
		ctx.notes.chat = { lines, claims, bluffs };
		out.push(check('bluff_flags', claims > 0 && bad.length === 0, `${lines} chat lines, ${claims} claims, ${bluffs} bluffs: every flag matches the opened number`, bad.slice(0, 3).join('; ') || 'nobody claimed a number'));
	}

	// 6. The bust pool: replayed from the crowd's frames, every payout is the pool split by the
	// stakes on the seats that bust, the remainder to the crowd house, and the pool in each frame
	// is the running one.
	const pulls: { spectator: string; seconds: number; paid: number }[] = [];
	{
		const bad: string[] = [];
		let pool = 0;
		let house = 0;
		let open: { spectator: string; seat: string; stake: number }[] = [];
		let payouts = 0;
		let bets = 0;
		const bustsByHand = new Map<number, string[]>();
		for (const f of of('ts.bust')) if (!f.body.disqualified) (bustsByHand.get(Number(f.body.hand)) ?? bustsByHand.set(Number(f.body.hand), []).get(Number(f.body.hand))!).push(String(f.body.seat_id));
		for (const f of of('ts.crowd')) {
			const c = f.body;
			if (c.kind === 'bet') {
				bets++;
				pool += Number(c.stake);
				open.push({ spectator: c.spectator, seat: c.seat_id, stake: Number(c.stake) });
			} else if (c.kind === 'clock') {
				pool += Number(c.paid);
				pulls.push({ spectator: c.spectator, seconds: Number(c.seconds), paid: Number(c.paid) });
			} else if (c.kind === 'payout') {
				payouts++;
				const seats = c.seats as string[];
				const busted = bustsByHand.get(Number(c.hand)) ?? [];
				if (seats.slice().sort().join() !== busted.slice().sort().join()) bad.push(`hand ${c.hand}: paid on ${seats.map(name)}, the record's busts are ${busted.map(name)}`);
				if (Number(c.pool) !== pool) bad.push(`hand ${c.hand}: pool ${c.pool}, replayed ${pool}`);
				const winning = open.filter((b) => seats.includes(b.seat));
				const total = winning.reduce((a, b) => a + b.stake, 0);
				const expect: Record<string, number> = {};
				for (const b of winning) expect[b.spectator] = (expect[b.spectator] ?? 0) + Math.floor((pool * b.stake) / total);
				const paid = (c.paid ?? {}) as Record<string, number>;
				const paidSum = Object.values(paid).reduce((a, b) => a + Number(b), 0);
				if (total === 0) {
					if (paidSum !== 0 || Number(c.carried) !== pool) bad.push(`hand ${c.hand}: nobody called it, yet ${paidSum} paid and ${c.carried} carried of ${pool}`);
				} else {
					if (canonical(expect) !== canonical(Object.fromEntries(Object.entries(paid).filter(([, v]) => Number(v) > 0)))) bad.push(`hand ${c.hand}: paid ${JSON.stringify(paid)}, the stakes split ${JSON.stringify(expect)}`);
					if (Number(c.remainder) !== pool - paidSum) bad.push(`hand ${c.hand}: remainder ${c.remainder}, replayed ${pool - paidSum}`);
					house += pool - paidSum;
					pool = 0;
				}
				open = [];
			} else if (c.kind === 'close') {
				const refunds: Record<string, number> = {};
				for (const b of open) refunds[b.spectator] = (refunds[b.spectator] ?? 0) + b.stake;
				if (canonical(refunds) !== canonical(c.refunds ?? {})) bad.push(`close: refunds ${JSON.stringify(c.refunds)}, open stakes ${JSON.stringify(refunds)}`);
				const refunded = Object.values(refunds).reduce((a, b) => a + b, 0);
				if (Number(c.kept) !== pool - refunded) bad.push(`close: kept ${c.kept}, replayed ${pool - refunded}`);
				house += pool - refunded;
				pool = 0;
				open = [];
				continue;
			}
			if (c.pool !== undefined && Number(c.pool) !== pool && c.kind !== 'payout') bad.push(`${c.kind}: pool ${c.pool}, replayed ${pool}`);
		}
		const watch = ctx.notes.ledger_watch as { samples: number; bad: string[] } | undefined;
		out.push(check('bust_pool', bets > 0 && payouts > 0 && bad.length === 0,
			`${bets} bets and ${pulls.length} clock payments replayed into ${payouts} payouts, each the pool split by the stakes on the seats that bust; the crowd house took ${house}`,
			bad.slice(0, 4).join('; ') || `${bets} bets, ${payouts} payouts`));
		ctx.notes.crowd_house = house;
		out.push(check('crowd_conserved', (watch?.samples ?? 0) > 0 && !(watch?.bad.some((b) => b.includes('crowd'))),
			`${watch?.samples ?? 0} organizer documents: crowd balances plus the pool plus the crowd house equal the crowd's total in each`,
			(watch?.bad ?? []).filter((b) => b.includes('crowd')).slice(0, 3).join('; ') || 'no organizer document sampled'));
	}

	// 7. Busts and blinds: at least one of each; a bust is below its floor and ranked in order.
	const busts = of('ts.bust').filter((f) => !f.body.disqualified);
	const levels = of('ts.level');
	{
		const bad: string[] = [];
		for (const f of busts) {
			const after = stackAtHand.get(Number(f.body.hand) + 1)?.get(String(f.body.seat_id)) ?? stacks.get(String(f.body.seat_id));
			if (!(Number(f.body.stack) < Number(f.body.floor))) bad.push(`${name(f.body.seat_id)} out with ${f.body.stack} at a floor of ${f.body.floor}`);
			if (after !== undefined && after !== Number(f.body.stack)) bad.push(`${name(f.body.seat_id)} out with ${f.body.stack}, recomputed ${after}`);
			if (Number(f.body.floor) % width !== 0) bad.push(`floor ${f.body.floor} is not a blind × ${width}`);
		}
		const ups = evs.filter((e) => e.kind === 'blind_up');
		out.push(check('busts_and_blinds', busts.length > 0 && ups.length > 0 && bad.length === 0,
			`${busts.length} busts (${busts.map((f) => `${name(f.body.seat_id)} hand ${f.body.hand}`).join(', ')}); ${ups.length} blind rises (${ups.map((e) => `${e.data.blind} by ${e.data.cause}`).join(', ')})`,
			bad.slice(0, 3).join('; ') || `${busts.length} busts, ${ups.length} blind rises`));
	}

	// 8. A winner, the same in the end event, the results, the standings and the final board.
	{
		const ended = evs.find((e) => e.kind === 'stage_ended');
		const winner = ended?.data.winner;
		const top = result?.rows.find((r) => r.rank === 1)?.seat_id;
		const standing = final.standings.find((s) => s.rank === 1)?.seat_id;
		const board = ((ctx.feed.doc?.public as { board?: { seat_id: string; rank: number; status: string }[] } | null)?.board ?? []).slice().sort((a, b) => a.rank - b.rank);
		const ok = !!winner && winner === top && top === standing && board[0]?.seat_id === winner && board[0]?.status === 'winner';
		out.push(check('table_winner', ok, `${name(winner)} wins (${ended?.data.by}, ${ended?.data.hands} hands); end event, results, standings and the final board agree`,
			`end event ${name(winner)}, results ${name(top)}, standings ${name(standing)}, board ${name(board[0]?.seat_id)} (${board[0]?.status})`));
	}

	// 9. The pause: the clock and the time left held, nothing moved, no game frame between the
	// pause and the resume, and the round in progress was dropped and asked again.
	{
		const p = ctx.notes.pause as { at: PauseSample | null; held: PauseSample | null; before_resume: PauseSample | null; after_resume: PauseSample | null } | undefined;
		const phases = ctx.record.filter((f) => f.kind === 'phase_changed').map((f) => ({ seq: f.seq, body: f.body as { by?: string; to?: string } }));
		const paused = phases.find((f) => f.body.to === 'paused');
		const resumed = phases.find((f) => paused && f.seq > paused.seq && f.body.by === 'resume');
		const bad: string[] = [];
		let asked = '';
		if (!p?.at || !p.held || !p.before_resume || !p.after_resume) bad.push('the organizer did not sample the pause');
		else {
			const { held, before_resume: b, after_resume: a } = p;
			if (held.clock_ms !== b.clock_ms) bad.push(`the clock moved while paused (${held.clock_ms} → ${b.clock_ms})`);
			if (held.stage_ends_in_ms !== b.stage_ends_in_ms) bad.push('the time to the bell moved while paused');
			if (held.stacks.join() !== b.stacks.join() || held.pool !== b.pool) bad.push('stacks or the pool changed while paused');
			if (!(a.clock_ms > b.clock_ms)) bad.push('the clock did not run after the resume');
		}
		if (!paused || !resumed) bad.push('the record lacks the pause or the resume');
		else {
			const inside = ctx.record.filter((f) => f.seq > paused.seq && f.seq < resumed.seq && f.kind === 'game');
			if (inside.length) bad.push(`${inside.length} game frames while paused (${(inside[0]!.body as { kind?: string }).kind})`);
			// The game announces the void after the resume and asks the round again.
			const ruling = evs.find((e) => e.seq > resumed.seq && e.kind === 'ruling' && e.data.cause === 'pause');
			const voidFrame = frames.find((f) => f.seq > resumed.seq && f.kind === 'ts.order' && f.body.cause === 'pause');
			if (!ruling || !voidFrame) bad.push('no ruling or void frame for the pause after the resume');
			else {
				const hand = Number(voidFrame.body.hand);
				const round = voidFrame.body.round;
				const phase = String(voidFrame.body.voided);
				// Answers to calls asked before the pause are discarded, chat lines included.
				const stale = evs.filter((e) => e.kind === 'chat' && e.seq > resumed.seq && e.seq < ruling.seq);
				if (stale.length) bad.push(`${stale.length} chat lines from the voided calls said after the resume`);
				// Nothing of the voided round was applied: no order frame for it before the void.
				const early = frames.filter((f) => f.kind === 'ts.order' && f.seq < voidFrame.seq && Number(f.body.hand) === hand && f.body.round === round && !f.body.cause);
				if (early.length) bad.push(`${early.length} order frames of the voided round before the void`);
				// Asked again: the round's calls, counted from the record's model calls by the
				// observation they carry, number twice the seats in the hand.
				const n = Object.keys(numbersOf(hand)).length;
				const purpose = phase === 'quotes' ? 'quote' : 'round';
				const marker = phase === 'quotes' ? null : `\\"hand\\":${hand},\\"round\\":${round},`;
				const calls = ctx.record.filter((f) => {
					if (f.kind !== 'model_call') return false;
					const body = f.body as { tag?: { purpose?: string }; request?: unknown };
					if (body.tag?.purpose !== purpose) return false;
					const text = typeof body.request === 'string' ? body.request : JSON.stringify(body.request ?? '');
					return marker ? text.includes(marker) || text.includes(marker.replaceAll('\\', '')) : text.includes(`"hand":${hand}`) || text.includes(`\\"hand\\":${hand},`);
				}).length;
				const want = phase === 'quotes' ? 4 : 2 * n;
				asked = `hand ${hand} ${phase}${round ? ` round ${round}` : ''} voided and asked again (${calls} calls for it)`;
				if (calls < want) bad.push(`${asked}: expected at least ${want}`);
				const applied = frames.filter((f) => f.kind === 'ts.order' && f.seq > voidFrame.seq && Number(f.body.hand) === hand && f.body.round === round && f.body.order).length;
				ctx.notes.pause_round = { hand, round, phase, calls, applied_after: applied, ruling: ruling.text };
			}
		}
		out.push(check('pause_holds', bad.length === 0, `paused at ${clock(p?.held?.clock_ms ?? 0)} for about six seconds: clock, time to the bell, stacks and pool held, no game frame while paused; ${asked}; the clock ran again after the resume`, bad.join('; ')));
	}

	// 10. The heckler's mistakes were refused with the errors it expected, and the organizer's
	// ruling is on the record.
	{
		const tried = (ctx.notes.heckler ?? []) as unknown as Heckle[];
		const wrong = tried.filter((t) => t.got !== t.expect);
		out.push(check('bad_actions_refused', tried.length >= 7 && wrong.length === 0,
			`${tried.length} deliberate mistakes each refused with the expected error: ${tried.map((t) => t.expect).join(', ')}`,
			wrong.length ? wrong.map((t) => `${t.what}: expected ${t.expect}, got ${t.got}`).slice(0, 3).join('; ') : `only ${tried.length} mistakes sent`));
		const ruling = evs.find((e) => e.kind === 'ruling' && !e.data.cause && String(e.text).startsWith('Welcome'));
		out.push(check('ruling', !!ruling, `the organizer's ruling is on the record at ${clock(ruling?.at_ms ?? 0)}`, 'no organizer ruling in the record'));
	}

	// 11. Calls answered: on the test model every call; on a real model most.
	{
		const calls = ctx.record.filter((f) => f.kind === 'model_call').map((f) => f.body as { status?: string; tag?: { purpose?: string } });
		const by = (s: string) => calls.filter((c) => c.status === s).length;
		const test = String(final.settings.model) === 'test';
		const ok = by('ok');
		const rows = result?.rows ?? [];
		const late = rows.reduce((a, r) => a + Number((r.detail as { late?: number }).late ?? 0), 0);
		const invalid = rows.reduce((a, r) => a + Number((r.detail as { invalid?: number }).invalid ?? 0), 0);
		ctx.notes.calls = { total: calls.length, ok, late: by('late'), invalid: by('invalid'), failed: by('failed'), game_late: late, game_invalid: invalid, quote: calls.filter((c) => c.tag?.purpose === 'quote').length };
		out.push(check('calls_answered', calls.length > 0 && (test ? ok === calls.length : ok >= calls.length * 0.6),
			`${ok} of ${calls.length} calls ok (${by('late')} late, ${by('invalid')} invalid, ${by('failed')} failed)`,
			`${ok} of ${calls.length} calls ok (${by('late')} late, ${by('invalid')} invalid, ${by('failed')} failed)`));
	}

	// ---- Numbers for the summary ----
	const hands = dealt.length;
	ctx.notes.hands = hands;
	ctx.notes.busts = busts.map((f) => {
		const e = evs.find((x) => x.kind === 'eliminated' && x.data.seat_id === f.body.seat_id);
		return { seat: name(f.body.seat_id), hand: Number(f.body.hand), at: clock(e?.at_ms ?? 0), stack: Number(f.body.stack), floor: Number(f.body.floor), rank: Number(f.body.rank) };
	}) as unknown as Json;
	const ups = evs.filter((e) => e.kind === 'blind_up');
	ctx.notes.levels = ups.map((e) => ({ level: Number(e.data.level), blind: Number(e.data.blind), cause: String(e.data.cause), at: clock(e.at_ms) })) as unknown as Json;
	ctx.notes.level_frames = levels.length;
	const pulled = evs.filter((e) => e.kind === 'clock_advanced');
	ctx.notes.crowd_clock = {
		pulls: pulled.length,
		seconds: pulls.reduce((a, b) => a + b.seconds, 0),
		paid: pulls.reduce((a, b) => a + b.paid, 0),
		at: pulled.map((e) => `${clock(e.at_ms)} ${e.data.seconds}s`)
	} as unknown as Json;
	// The leader after every settlement, from the recomputed stacks.
	{
		const lead: string[] = [];
		const run = new Map<string, number>(seatIds.map((id) => [id, start]));
		for (const f of of('ts.settlement')) {
			if (f.body.voided) continue;
			for (const [seat, row] of Object.entries(f.body.seats as Record<string, any>)) run.set(seat, Number(row.stack));
			const top = [...run.entries()].sort((a, b) => b[1] - a[1])[0]!;
			lead.push(`${f.body.hand}:${name(top[0])} ${top[1]}`);
		}
		ctx.notes.leader = lead;
	}
	ctx.notes.end = (result?.summary ?? null) as Json;
	ctx.notes.final = (result?.rows ?? []).map((r) => ({ rank: r.rank, seat: name(r.seat_id), headline: r.headline, defaults: (r.detail as { defaults?: number }).defaults ?? 0, bluffs: (r.detail as { bluffs?: number }).bluffs ?? 0 })) as unknown as Json;
	return out;
}
