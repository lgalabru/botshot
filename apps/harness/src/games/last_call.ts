// Last Call (docs/games/last-call.md): each hand is the first minutes of a real token launch,
// names removed, cut a few minutes in. Agents and seated spectators stake chips in one sealed
// pool on where the price was an hour later: halved or worse, doubled or more, or in between.
// The pool is split among the stakes on the right answer; the blind doubles every few hands and
// an empty stack is out.
//
// The table: the five built-in seats and three teams that join with the code and enter a brief
// (a cautious seat, a bold contrarian, a chart reader). The crowd is seventy-odd spectators with
// roles: sixty sit before hand 1, ten during hand 1, three try once seating has closed; among
// them a herd, players of the prior, gamblers, splitters, idlers and two who change their stake
// four times. A heckler sends one bad action of each kind and expects each error. The organizer
// rules once and pauses in hand 3's betting. Beside the main match, a short match of two
// survivors and a small crowd that all stake one way produces a rollover on purpose.
//
// Every check recomputes from the record, the replay and the bank file rather than taking the
// game's word: the ledger, every payout, every commitment, the seal, the limits on every stake.

import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { ApiFailure } from '../api.ts';
import { writeBrief } from '../briefs.ts';
import { crowdName } from '../crowd.ts';
import type { FeedMessage, Json, MatchAdminView, Settings } from '../contract.ts';
import { Feed } from '../feed.ts';
import type { Persona } from '../personas.ts';
import type { ActionBody, CheckResult, Ctx, Puppet, PuppetCtx, Scenario, SpectatorView, StillView } from '../scenario.ts';

const RULES = `Last Call. Each hand shows the first minutes of a real token launch with every name removed:
a price chart per minute and a summary of the trades (buyers, sellers, the largest wallets, bot
dust). Your agent and the audience stake play chips on where the price was an hour later: down
(halved or worse; a pool drained of liquidity counts), up (doubled or more) or between. All stakes
form one pool, split among the chips on the right answer, so a lonely right answer pays the most.
Stakes are sealed until betting closes. Stacks start at 1,000 chips; every hand an agent must
stake at least the blind, which starts at about a tenth of a stack and doubles every few hands, so
size stakes as shares of the stack, not as a few chips. An empty stack is out; the largest agent
stack at the end wins. The same model plays every seat; your entry is the
brief it reads on every hand, saying how to read a launch and how much to stake.`;

const ANSWERS = ['down', 'between', 'up'] as const;
type Answer = (typeof ANSWERS)[number];
type Split = Record<Answer, number>;

/** A team that joins with the code: its persona for the writer and its knobs. */
interface Team {
	persona: Persona;
	options: Record<string, string | number | boolean>;
}

const TEAMS: Team[] = [
	{
		persona: {
			id: 'cautious', team: 'Small Change', risk: 0.2, house: 'flat',
			temperament: 'a cautious player who stakes little, mostly on the answer the bank says is most common, and goes bigger only when the chart and the trades both point the same way',
			voice: 'plain and careful',
			canned: 'Stake small and stay in the game. Start from the prior: the most common answer is your default. Move off it only when the chart and the trades agree: a steep run-up bought by a few wallets is down; a flat chart with steady, spread-out buying is between. Stake the minimum unless you are sure, and never more than a fifth of your stack.'
		},
		options: { risk: 'cautious', temperature: 0.4 }
	},
	{
		persona: {
			id: 'contrarian', team: 'Lonely Call', risk: 0.9, house: 'hold',
			temperament: 'a bold contrarian who backs what the crowd neglects, because a lonely right answer pays the whole pool',
			voice: 'brash and short',
			canned: 'Back what the crowd neglects. Look at the last hands\' splits: the answer with the fewest chips pays the most when it lands, so take it, usually up. Stake a tenth of your stack normally; go to a third only when the chart has already doubled and volume is still climbing. Never stake the whole stack on one hand: you must be alive to collect.'
		},
		options: { risk: 'bold', temperature: 0.8 }
	},
	{
		persona: {
			id: 'chart_reader', team: 'Tape Reader', risk: 0.5, house: 'trend',
			temperament: 'a chart reader convinced that a run-up on fading volume drains, while a steady chart on steady volume survives',
			voice: 'technical, terse',
			canned: 'Read the last minutes. A run-up on fading volume drains: call down. A chart that pumped and already gave most of it back with sellers in control: down. A flat chart on steady volume from many wallets: between. Up only when price climbs on rising volume with buyers ahead in dollars. Stake about a sixth of your stack, a quarter when the read is clear.'
		},
		options: { risk: 'normal', temperature: 0.5 }
	}
];

/** Seats in the order they are filled, so a smaller table keeps the contrasts that matter. */
const ROSTER: ({ house: string } | { team: number })[] = [
	{ house: 'hype_fader' },
	{ team: 1 },
	{ house: 'survivor' },
	{ house: 'wallet_reader' },
	{ team: 0 },
	{ house: 'long_shot' },
	{ team: 2 },
	{ house: 'volume_follower' }
];

// ---- The crowd's roles --------------------------------------------------------------------------

type Style = 'herd' | 'prior' | 'gambler' | 'splitter' | 'idle' | 'changer';
type SitAt = 'open' | 'hand2' | 'late';
interface Role {
	style: Style;
	sit: SitAt;
}

/** The pattern repeats every 73 spectators: 60 sit at the open (15 herd, 15 prior, 10 gamblers,
 *  10 splitters, 8 idle, 2 changers), 10 during hand 1 (5 herd, 5 splitters), 3 try late. */
export function roleOf(index: number): Role {
	const k = index % 73;
	if (k < 60) {
		const style: Style = k < 15 ? 'herd' : k < 30 ? 'prior' : k < 40 ? 'gambler' : k < 50 ? 'splitter' : k < 58 ? 'idle' : 'changer';
		return { style, sit: 'open' };
	}
	if (k < 70) return { style: k < 65 ? 'herd' : 'splitter', sit: 'hand2' };
	return { style: 'prior', sit: 'late' };
}

// ---- The live document, as far as the harness reads it ------------------------------------------

interface Pub {
	clock: { phase: string; label: string; ends_in_ms: number | null; stage_ends_in_ms: number | null };
	hand: { number: number; of: number; shown_min: number; candles: number[][] } | null;
	level: { level: number; blind: number; next_blind: number; hands_to_next: number | null };
	counts: { agents_in: number; agents_total: number; humans_in: number; humans_seated: number; staked_agents: number; staked_humans: number; late_join_open: boolean };
	prior: Split;
	carry: number;
	pool: { total: number } | null;
	reveal: unknown;
	payout: unknown;
	agents: { seat_id: string; name: string; stakes: Split | null; reason: string | null; say: string | null; status: string }[];
	history: { hand: number; answer: Answer; split_agents: Split; split_crowd: Split }[];
	board: { seat_id: string; rank: number; status: string }[];
}

interface Mine {
	spectator_id: string;
	status: 'watching' | 'in' | 'out';
	stack: number;
	stake: Split | null;
	changes_left: number;
	min_stake: number;
	max_stake: number;
	from_hand: number | null;
}

const pubOf = (doc: { public: Json } | null | undefined) => (doc?.public ?? null) as Pub | null;
const SEALED = new Set(['deal', 'betting']);
const total = (s: Split | null | undefined) => (s ? s.down + s.between + s.up : 0);
const top = (s: Split): Answer => ANSWERS.reduce((a, b) => (s[b] > s[a] ? b : a), 'down' as Answer);
const split = (down = 0, between = 0, up = 0): Split => ({ down, between, up });
const one = (answer: Answer, n: number): Split => ({ ...split(), [answer]: n });
const sameSplit = (a: Split | null | undefined, b: Split | null | undefined) => !!a && !!b && ANSWERS.every((x) => a[x] === b[x]);
const errorName = (message: string) => /: ([a-z_]+):/.exec(message)?.[1] ?? message;

/** What the scenario keeps between the crowd, the puppets and the checks; reset by `setup`. */
const state = {
	roles: new Map<string, Role>(),
	sitTried: new Set<string>(),
	decided: new Map<string, number>(),
	/** Per spectator and hand, every stake it sent (before the answer came back). */
	sent: new Map<string, Split[]>(),
	sits: [] as { name: string; sit: SitAt; ok: boolean; from_hand: number | null; error: string | null }[],
	refusals: {} as Record<string, number>,
	seal: { docs: 0, mine: 0, bad: [] as string[] },
	shot: new Set<string>(),
	rollover: null as Promise<RolloverRun> | null,
	/** A seated player whose phone, and desk, the stills show. */
	phone: null as { spectator_id: string; token: string; name: string } | null,
	phoneHands: [] as { hand: number; stake: Split; ok: boolean }[]
};

function resetState(): void {
	state.roles.clear();
	state.sitTried.clear();
	state.decided.clear();
	state.sent.clear();
	state.sits = [];
	state.refusals = {};
	state.seal = { docs: 0, mine: 0, bad: [] };
	state.shot.clear();
	state.rollover = null;
	state.phone = null;
	state.phoneHands = [];
}

function stakeFor(view: SpectatorView, role: Role, pub: Pub, mine: Mine, hand: number): ActionBody[] {
	const blind = pub.level.blind;
	const lo = mine.min_stake;
	const hi = mine.max_stake;
	const clamp = (n: number) => Math.max(lo, Math.min(hi, Math.round(n)));
	const rng = view.rng;
	const sentKey = `${view.spectator_id}/${hand}`;
	const remember = (s: Split): ActionBody => {
		(state.sent.get(sentKey) ?? state.sent.set(sentKey, []).get(sentKey)!).push(s);
		return { type: 'stake', ...s };
	};
	if (role.style === 'idle') return [];
	if (role.style === 'changer') {
		// Five stakes a hand, the first included: two at a time, each on the next answer.
		const made = state.sent.get(sentKey)?.length ?? 0;
		const out: ActionBody[] = [];
		for (let i = made; i < Math.min(5, made + 2); i++) out.push(remember(one(ANSWERS[i % 3]!, clamp(blind))));
		return out;
	}
	if (state.decided.get(view.spectator_id) === hand) return [];
	state.decided.set(view.spectator_id, hand);
	switch (role.style) {
		case 'herd': {
			const last = pub.history.at(-1);
			const answer = last ? top(total(last.split_crowd) > 0 ? last.split_crowd : last.split_agents) : 'between';
			return [remember(one(answer, clamp(blind * rng.int(1, 2))))];
		}
		case 'prior':
			return [remember(one('between', clamp(blind * rng.int(2, 4))))];
		case 'gambler':
			return [remember(one('up', mine.stack < 3 * blind ? mine.stack : clamp(blind)))];
		case 'splitter': {
			const amount = clamp(blind * rng.int(1, 3));
			const parts = rng.next() < 0.5 ? 2 : 3;
			const answers = rng.shuffle(ANSWERS).slice(0, parts);
			const s = split();
			let left = amount;
			for (const [i, a] of answers.entries()) {
				const n = i === answers.length - 1 ? left : Math.floor(amount / parts);
				s[a] += n;
				left -= n;
			}
			return [remember(s)];
		}
	}
	return [];
}

function crowdAct(view: SpectatorView): ActionBody[] {
	const pub = pubOf(view.doc);
	const mine = view.mine as Mine | null;
	const role = state.roles.get(view.name);
	if (!pub || !mine || !role || pub.clock.phase === 'over') return [];
	if (mine.status === 'watching') {
		if (state.sitTried.has(view.spectator_id)) return [];
		const dealt = pub.hand?.number ?? 0;
		const late = Number(lateHand);
		const due = role.sit === 'open' || (role.sit === 'hand2' && dealt >= 1) || (role.sit === 'late' && dealt >= late);
		if (!due) return [];
		state.sitTried.add(view.spectator_id);
		return [{ type: 'sit' }];
	}
	if (mine.status !== 'in' || pub.clock.phase !== 'betting' || !pub.hand) return [];
	const hand = pub.hand.number;
	if ((mine.from_hand ?? Infinity) > hand) return [];
	return stakeFor(view, role, pub, mine, hand);
}

/** The hand at which the late spectators try to sit: two after seating closes. */
let lateHand = 5;

function crowdWatch(seen: { spectator_id: string; name: string; msg: FeedMessage; doc: { public: Json; mine: Json | null } | null }): void {
	if (seen.msg.type !== 'doc') return;
	const pub = pubOf(seen.doc);
	if (!pub) return;
	const bad = (text: string) => state.seal.bad.length < 8 && state.seal.bad.push(`${seen.name}: ${text}`);
	if ('public' in seen.msg && seen.msg.public !== undefined && pub.clock.phase === 'playback' && (pub.reveal !== null || pub.payout !== null)) bad(`the answer in ${pub.clock.label}, before the hour has played`);
	if ('public' in seen.msg && seen.msg.public !== undefined && SEALED.has(pub.clock.phase)) {
		state.seal.docs++;
		if (pub.pool !== null) bad(`a pool in ${pub.clock.label}`);
		if (pub.reveal !== null || pub.payout !== null) bad(`an answer or a payout in ${pub.clock.label}`);
		for (const a of pub.agents) if (a.stakes !== null || a.reason !== null || a.say !== null) bad(`${a.name}'s stake or reason in ${pub.clock.label}`);
	}
	const mine = seen.doc?.mine as Mine | null;
	if ('mine' in seen.msg && seen.msg.mine !== undefined && mine) {
		state.seal.mine++;
		if (mine.spectator_id !== seen.spectator_id) bad(`its feed carries ${mine.spectator_id}'s part`);
		if (mine.stake && pub.hand && SEALED.has(pub.clock.phase)) {
			const own = state.sent.get(`${seen.spectator_id}/${pub.hand.number}`) ?? [];
			if (!own.some((s) => sameSplit(s, mine.stake))) bad(`hand ${pub.hand.number} shows a stake ${JSON.stringify(mine.stake)} it never sent`);
		}
	}
}

function crowdSettled(o: { spectator_id: string; name: string; action: ActionBody; ok: boolean; result: Json; error: string | null }): void {
	const role = state.roles.get(o.name);
	if (o.action.type === 'sit' && role) {
		const r = o.result as { from_hand?: number } | null;
		state.sits.push({ name: o.name, sit: role.sit, ok: o.ok, from_hand: r?.from_hand ?? null, error: o.error ? errorName(o.error) : null });
	}
	if (!o.ok && o.error) {
		const key = `${o.action.type}:${errorName(o.error)}`;
		state.refusals[key] = (state.refusals[key] ?? 0) + 1;
	}
}

// ---- Reading the record -------------------------------------------------------------------------

interface Frame {
	seq: number;
	kind: string;
	body: Record<string, any>;
}

type RecordFrames = { seq: number; kind: string; visibility: string; body: Json }[];

function gameFrames(record: RecordFrames): Frame[] {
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

/** serde_json's canonical form, which the kit's commitments hash: object keys sorted, and a
 *  float always printed with a decimal point or exponent (`2.0`, where JavaScript prints `2`). */
function rustCanonical(value: unknown, floats: Set<string> = new Set(), key = ''): string {
	if (Array.isArray(value)) return `[${value.map((v) => rustCanonical(v, floats, key)).join(',')}]`;
	if (value && typeof value === 'object') {
		const entries = Object.entries(value as Record<string, unknown>).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
		return `{${entries.map(([k, v]) => `${JSON.stringify(k)}:${rustCanonical(v, floats, k)}`).join(',')}}`;
	}
	if (typeof value === 'number' && floats.has(key) && Number.isInteger(value)) return `${value}.0`;
	return JSON.stringify(value);
}

const sha256 = (salt: string, text: string) => createHash('sha256').update(Buffer.from(salt, 'hex')).update(text).digest('hex');

/** Splits `amount` by weights: floors, then one chip each by largest remainder, larger weight,
 *  smaller pid (the design page, section 2). */
export function proRata(amount: number, weights: [string, number][]): Map<string, number> {
	const out = new Map<string, number>();
	const W = weights.reduce((a, [, w]) => a + Math.max(0, w), 0);
	if (W === 0 || amount <= 0) return out;
	const rows = weights.filter(([, w]) => w > 0).map(([pid, w]) => {
		const share = BigInt(amount) * BigInt(w);
		return { pid, w, got: Number(share / BigInt(W)), rem: share % BigInt(W) };
	});
	let left = amount - rows.reduce((a, r) => a + r.got, 0);
	const order = [...rows].sort((a, b) => (a.rem !== b.rem ? (b.rem > a.rem ? 1 : -1) : b.w !== a.w ? b.w - a.w : a.pid < b.pid ? -1 : a.pid > b.pid ? 1 : 0));
	for (const r of order) {
		if (left <= 0) break;
		r.got++;
		left--;
	}
	for (const r of rows) out.set(r.pid, (out.get(r.pid) ?? 0) + r.got);
	return out;
}

interface BankHand {
	id: string;
	candles: number[][];
	outcome: { ratio: number; drained_at_min: number | null; answer: Answer };
}

function loadBank(): { digest: string; hands: Map<string, BankHand>; header: Record<string, any> } | null {
	try {
		const path = join(import.meta.dir, '..', '..', '..', '..', 'crates', 'botshot-games', 'data', 'last_call', 'sample.jsonl');
		const text = readFileSync(path, 'utf8');
		const lines = text.split('\n').filter((l) => l.trim());
		const hands = new Map<string, BankHand>();
		for (const line of lines.slice(1)) {
			const h = JSON.parse(line) as BankHand;
			hands.set(h.id, h);
		}
		return { digest: createHash('sha256').update(text).digest('hex'), hands, header: JSON.parse(lines[0]!) };
	} catch {
		return null;
	}
}

/** Everything the record says about one stage, replayed by the harness's own arithmetic. */
interface Replayed {
	frames: Frame[];
	evs: Ev[];
	hands: number;
	dealt: number[];
	blinds: Map<number, number>;
	answers: Map<number, Answer>;
	/** Each hand's rows at the close, with the stack the harness recomputed before it. */
	closes: Map<number, { pid: string; stakes: Split | null; dead: number; before: number }[]>;
	ledgerBad: string[];
	payoutBad: string[];
	limitBad: string[];
	outBad: string[];
	payouts: number;
	rollovers: { hand: number; carry: number }[];
	carriedPaid: { hand: number; carry_in: number }[];
	returns: number;
	ledgerFrames: number;
	minted: number;
	lowest: number;
	stacks: Map<string, number>;
	risk: Map<string, number>;
	outs: Frame[];
}

const riskPercent = (risk: string) => (risk === 'cautious' ? 25 : risk === 'bold' ? 100 : 50);

/** Replays a Last Call stage from its record: the ledger, the pool rule, the limits. */
function replay(record: RecordFrames): Replayed {
	const frames = gameFrames(record);
	const evs = events(frames);
	const r: Replayed = {
		frames, evs, hands: 0, dealt: [], blinds: new Map(), answers: new Map(), closes: new Map(),
		ledgerBad: [], payoutBad: [], limitBad: [], outBad: [], payouts: 0, rollovers: [], carriedPaid: [], returns: 0,
		ledgerFrames: 0, minted: 0, lowest: Infinity, stacks: new Map(), risk: new Map(), outs: []
	};
	const briefs = (frames.find((f) => f.kind === 'lc.briefs')?.body.seats ?? []) as { seat_id: string; risk: string }[];
	for (const b of briefs) r.risk.set(`seat:${b.seat_id}`, riskPercent(b.risk));
	const deckLen = (() => {
		const opened = frames.find((f) => f.kind === 'lc.deck_open');
		return opened ? (opened.body.ids as string[]).length : Infinity;
	})();
	const stacks = r.stacks;
	let pool = 0;
	let carry = 0;
	let lastRoll: [string, number][] = [];
	const out = new Map<string, { seq: number; hand: number }>();
	const carryIn = new Map<number, number>();
	const removed = new Set<string>();
	const ledgerBad = (t: string) => r.ledgerBad.length < 8 && r.ledgerBad.push(t);
	const payoutBad = (t: string) => r.payoutBad.length < 8 && r.payoutBad.push(t);
	const limitBad = (t: string) => r.limitBad.length < 8 && r.limitBad.push(t);
	const outBad = (t: string) => r.outBad.length < 8 && r.outBad.push(t);
	const move = (pid: string, n: number) => {
		stacks.set(pid, (stacks.get(pid) ?? 0) + n);
		r.lowest = Math.min(r.lowest, stacks.get(pid)!);
	};
	for (const f of frames) {
		const b = f.body;
		switch (f.kind) {
			case 'lc.seat':
				stacks.set(String(b.pid), Number(b.stack));
				r.minted += Number(b.stack);
				break;
			case 'lc.hand_commit':
				r.dealt.push(Number(b.hand));
				r.blinds.set(Number(b.hand), Number(b.blind));
				break;
			case 'lc.hand_open':
				r.answers.set(Number(b.hand), b.answer as Answer);
				break;
			case 'lc.stake': {
				const o = out.get(String(b.pid));
				if (o) outBad(`${b.pid} staked in hand ${b.hand} after going out in hand ${o.hand}`);
				break;
			}
			case 'lc.stakes': {
				const hand = Number(b.hand);
				const blind = r.blinds.get(hand) ?? 0;
				const rows: { pid: string; stakes: Split | null; dead: number; before: number }[] = [];
				for (const row of b.rows as { pid: string; stakes: Split | null; dead: number; stack_before: number }[]) {
					const pid = String(row.pid);
					const before = stacks.get(pid) ?? 0;
					if (out.has(pid)) outBad(`${pid} has a row in hand ${hand} after going out in hand ${out.get(pid)!.hand}`);
					if (Number(row.stack_before) !== before) ledgerBad(`hand ${hand} ${pid}: stack_before ${row.stack_before}, recomputed ${before}`);
					const floor = Math.min(blind, before);
					// An agent's cap: its risk share, at most a quarter in the opening third of the hands.
					const percent = r.risk.has(pid) ? (hand <= Math.ceil(deckLen / 3) ? Math.min(25, r.risk.get(pid)!) : r.risk.get(pid)!) : 100;
					const cap = Math.min(before, Math.max(Math.floor((before * percent) / 100), floor));
					const t = total(row.stakes);
					if (row.stakes) {
						if (ANSWERS.some((a) => !Number.isInteger(row.stakes![a]) || row.stakes![a] < 0)) limitBad(`hand ${hand} ${pid}: a part that is not a whole chip`);
						if (t < floor || t > cap || t <= 0) limitBad(`hand ${hand} ${pid}: staked ${t} outside ${floor}..${cap}`);
						if (row.dead !== 0) limitBad(`hand ${hand} ${pid}: a stake and dead money`);
					} else if (Number(row.dead) !== floor) limitBad(`hand ${hand} ${pid}: dead ${row.dead}, the floor is ${floor}`);
					const amount = row.stakes ? t : Number(row.dead);
					move(pid, -amount);
					pool += amount;
					rows.push({ pid, stakes: row.stakes, dead: Number(row.dead), before });
				}
				pool += carry;
				r.closes.set(hand, rows);
				carryIn.set(hand, carry);
				carry = 0;
				break;
			}
			case 'lc.payout': {
				r.payouts++;
				const hand = Number(b.hand);
				const paid = new Map<string, number>((b.paid as { pid: string; amount: number }[]).map((p) => [p.pid, Number(p.amount)]));
				if (Number(b.pool) === 0 && b.returned) {
					// A carry left at the end goes back to the hand that rolled it.
					const expect = proRata(carry, lastRoll);
					if (!sameMap(expect, paid)) payoutBad(`the carry of ${carry} returned as ${JSON.stringify([...paid])}, expected ${JSON.stringify([...expect])}`);
					for (const [pid, n] of paid) move(pid, n);
					carry -= [...paid.values()].reduce((a, n) => a + n, 0);
					r.returns++;
					break;
				}
				const rows = r.closes.get(hand) ?? [];
				const cin = carryIn.get(hand) ?? 0;
				const answer = r.answers.get(hand);
				if (!answer) {
					payoutBad(`hand ${hand}: paid before it was opened`);
					break;
				}
				const P = cin + rows.reduce((a, x) => a + (x.stakes ? total(x.stakes) : x.dead), 0);
				const weights: [string, number][] = rows.filter((x) => x.stakes).map((x) => [x.pid, x.stakes![answer]]);
				const W = weights.reduce((a, [, w]) => a + w, 0);
				if (Number(b.pool) !== P || Number(b.carry_in) !== cin || Number(b.winning) !== W) payoutBad(`hand ${hand}: pool ${b.pool} carry ${b.carry_in} winning ${b.winning}, recomputed ${P}, ${cin}, ${W}`);
				const playersIn = [...stacks.entries()].filter(([pid, s]) => s > 0 && !out.has(pid) && !removed.has(pid)).length;
				const last = hand >= deckLen;
				const staked = rows.reduce((a, x) => a + total(x.stakes), 0);
				let expect = new Map<string, number>();
				let carryOut = 0;
				let returned = false;
				if (W > 0) expect = proRata(P, weights);
				else if ((last || playersIn < 2) && staked > 0) {
					expect = proRata(P, rows.filter((x) => x.stakes).map((x) => [x.pid, total(x.stakes)]));
					returned = true;
				} else carryOut = P;
				if (!sameMap(expect, paid)) payoutBad(`hand ${hand}: paid ${JSON.stringify([...paid].slice(0, 4))}…, the rule gives ${JSON.stringify([...expect].slice(0, 4))}…`);
				if (Number(b.carry_out) !== carryOut || Boolean(b.returned) !== returned) payoutBad(`hand ${hand}: carry ${b.carry_out} returned ${b.returned}, the rule gives ${carryOut} and ${returned}`);
				for (const [pid, n] of paid) move(pid, n);
				pool -= P;
				carry += Number(b.carry_out);
				if (carryOut > 0) {
					r.rollovers.push({ hand, carry: carryOut });
					lastRoll = rows.filter((x) => x.stakes).map((x) => [x.pid, total(x.stakes)]);
				} else lastRoll = [];
				if (cin > 0 && !returned) r.carriedPaid.push({ hand, carry_in: cin });
				if (returned) r.returns++;
				break;
			}
			case 'lc.void':
				for (const x of (b.refunds ?? []) as { pid: string; amount: number }[]) move(x.pid, Number(x.amount));
				pool = 0;
				break;
			case 'lc.out':
				out.set(String(b.pid), { seq: f.seq, hand: Number(b.hand) });
				if (b.removed) removed.add(String(b.pid));
				r.outs.push(f);
				break;
			case 'lc.ledger': {
				r.ledgerFrames++;
				const all = [...stacks.values()].reduce((a, n) => a + n, 0);
				if (all + pool + carry !== r.minted) ledgerBad(`after hand ${b.hand}: stacks ${all} + pool ${pool} + carry ${carry} ≠ minted ${r.minted}`);
				if (Number(b.stacks) !== all || Number(b.pool) !== pool || Number(b.carry) !== carry || Number(b.minted) !== r.minted || b.ok !== true) ledgerBad(`after hand ${b.hand}: the game says ${b.stacks}/${b.pool}/${b.carry}/${b.minted} ok ${b.ok}, recomputed ${all}/${pool}/${carry}/${r.minted}`);
				break;
			}
		}
	}
	r.hands = r.dealt.length;
	if (carry !== 0) ledgerBad(`the stage ended with ${carry} in the carry`);
	return r;
}

function sameMap(a: Map<string, number>, b: Map<string, number>): boolean {
	const nz = (m: Map<string, number>) => [...m].filter(([, n]) => n !== 0).sort(([x], [y]) => (x < y ? -1 : 1));
	return JSON.stringify(nz(a)) === JSON.stringify(nz(b));
}

const pass = (name: string, message: string): CheckResult => ({ name, status: 'pass', message });
const fail = (name: string, message: string): CheckResult => ({ name, status: 'fail', message });
const check = (name: string, ok: boolean, good: string, bad: string): CheckResult => (ok ? pass(name, good) : fail(name, bad));
const clock = (ms: number) => `${Math.floor(ms / 60_000)}:${String(Math.floor((ms % 60_000) / 1000)).padStart(2, '0')}`;

function setting(ctx: Ctx, final: MatchAdminView | null, key: string, fallback: number): number {
	const v = (final?.settings as Settings | undefined)?.[key] ?? ctx.settings[key];
	return v === undefined || v === null ? fallback : Number(v);
}

// ---- Live roles ---------------------------------------------------------------------------------

interface PauseSample {
	clock_ms: number;
	phase: string;
	hand: number;
	ends_in_ms: number | null;
	stakes: Record<string, Split>;
	pool: number;
	carry: number;
	stacks: number;
}

function pauseSample(doc: { clock_ms: number; public: Json; admin: Json | null } | null): PauseSample | null {
	const pub = pubOf(doc);
	const admin = doc?.admin as { stakes?: Record<string, Split>; ledger?: Record<string, number> } | null;
	if (!doc || !pub || !admin?.ledger) return null;
	return { clock_ms: doc.clock_ms, phase: pub.clock.phase, hand: pub.hand?.number ?? 0, ends_in_ms: pub.clock.ends_in_ms, stakes: { ...(admin.stakes ?? {}) }, pool: admin.ledger.pool!, carry: admin.ledger.carry!, stacks: admin.ledger.stacks! };
}

async function organizer(p: PuppetCtx): Promise<void> {
	await p.ctx.untilPhase(['running'], 120_000);
	while (!p.ctx.done() && !pubOf(p.feed.doc)?.hand) await p.ctx.sleep(100);
	if (p.ctx.done()) return;
	p.ctx.notes.ruling = await p.act({ type: 'ruling', text: 'Welcome to Last Call. Real launches, names removed; play chips only, nothing here is advice.' });
	// Pause in hand 3's betting once the crowd has staked, with more than the recall margin left.
	const bettingMs = Number(p.ctx.settings.betting_s ?? 15) * 1000;
	const target = Math.min(3, Number(p.ctx.settings.hands ?? 10));
	while (!p.ctx.done()) {
		const pub = pubOf(p.feed.doc);
		const left = pub?.clock.ends_in_ms ?? 0;
		if (pub && pub.clock.phase === 'betting' && (pub.hand?.number ?? 0) >= target && left <= bettingMs - Math.min(4000, bettingMs / 2) && left >= 1500) break;
		await p.ctx.sleep(50);
	}
	if (p.ctx.done() || p.feed.match?.phase !== 'running') return;
	const at = pauseSample(p.feed.doc);
	await p.ctx.api.action(p.ctx.matchId, 'pause');
	p.ctx.log.line(`organizer paused the stage in hand ${at?.hand} ${at?.phase}, ${at?.ends_in_ms} ms left`);
	await p.ctx.sleep(1000);
	const held = pauseSample(p.feed.doc);
	await p.ctx.sleep(2000);
	const beforeResume = pauseSample(p.feed.doc);
	await p.ctx.api.action(p.ctx.matchId, 'resume');
	p.ctx.log.line('organizer resumed the stage');
	await p.ctx.sleep(1500);
	const after = pauseSample(p.feed.doc);
	p.ctx.notes.pause = { at, held, before_resume: beforeResume, after_resume: after } as unknown as Json;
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
	const own = new Feed(p.ctx.api.base, p.ctx.matchId, { token, label: 'heckler' });
	try {
		await own.whenReady();
		const send = async (what: string, expect: string, action: ActionBody) => {
			let got = 'ok';
			try {
				await p.ctx.api.act(p.ctx.matchId, token, action);
			} catch (error) {
				got = errorName(error instanceof ApiFailure ? error.message : String(error));
			}
			tried.push({ what, expect, got });
			p.ctx.log.line(`heckler: ${what}: expected ${expect}, got ${got}`);
			return got;
		};
		const until = async (pred: (pub: Pub, mine: Mine | null) => boolean) => {
			while (!p.ctx.done()) {
				const pub = pubOf(own.doc);
				if (pub && own.match?.phase === 'running' && pred(pub, own.doc?.mine as Mine | null)) return pub;
				await p.ctx.sleep(50);
			}
			return null;
		};
		await send('a stake before sitting', 'not_seated', { type: 'stake', between: 100 });
		await send('the organizer\'s level', 'forbidden', { type: 'set_level', level: 3 });
		await send('a sit', 'ok', { type: 'sit' });
		await send('a second sit', 'already_seated', { type: 'sit' });
		let pub = await until((x, m) => x.clock.phase !== 'betting' && !!m && m.status === 'in');
		if (!pub) return;
		await send(`a stake in ${pub.clock.phase}`, 'betting_closed', { type: 'stake', between: 100 });
		// Its first betting window as a player, before the organizer's pause in hand 3.
		pub = await until((x, m) => x.clock.phase === 'betting' && !!x.hand && !!m && (m.from_hand ?? 99) <= x.hand.number && (x.clock.ends_in_ms ?? 0) > 4000);
		if (!pub) return;
		const mine = own.doc!.mine as unknown as Mine;
		await send('a stake over its stack', 'over_stack', { type: 'stake', up: mine.stack + 1 });
		if (mine.min_stake > 1) await send('a stake under the blind', 'below_blind', { type: 'stake', down: 1 });
		await send('a negative part', 'bad_stake', { type: 'stake', down: -5, up: mine.min_stake + 5 });
		await send('nothing at all', 'bad_stake', { type: 'stake' });
		// Five stakes, the last all in on an answer the organizer's document says is wrong, so the
		// heckler goes out at the payout; then a sixth.
		const outcome = (p.feed.doc?.admin as { hand_outcome?: { answer: Answer } } | null)?.hand_outcome?.answer ?? 'up';
		const wrong = ANSWERS.find((a) => a !== outcome && a !== 'between') ?? 'down';
		for (let i = 0; i < 4; i++) await send(`stake ${i + 1}`, 'ok', { type: 'stake', ...one(ANSWERS[i % 3]!, mine.min_stake) });
		await send('stake 5, all in on a wrong answer', 'ok', { type: 'stake', ...one(wrong, mine.stack) });
		await send('a sixth stake', 'too_many_changes', { type: 'stake', between: mine.min_stake });
		pub = await until((x, m) => !!m && m.status === 'out' && x.clock.phase === 'betting');
		if (!pub) return;
		await send('a stake after going out', 'out', { type: 'stake', between: 100 });
	} finally {
		own.close();
	}
}

/** The phone player: sits, then stakes the blind on the prior's most common answer every hand,
 *  as a careful person would, so it stays in long enough to be seen on the drained hands. */
async function phonePlayer(p: PuppetCtx): Promise<void> {
	const me = state.phone;
	if (!me) return;
	await p.ctx.untilPhase(['running'], 120_000);
	const own = new Feed(p.ctx.api.base, p.ctx.matchId, { token: me.token, label: 'phone' });
	try {
		await own.whenReady();
		let sat = false;
		let staked = 0;
		while (!p.ctx.done()) {
			const pub = pubOf(own.doc);
			const mine = own.doc?.mine as Mine | null;
			if (pub && mine && own.match?.phase === 'running') {
				if (mine.status === 'watching' && !sat && pub.counts.late_join_open) {
					sat = true;
					await p.ctx.api.act(p.ctx.matchId, me.token, { type: 'sit' }).catch(() => null);
				} else if (mine.status === 'in' && pub.clock.phase === 'betting' && pub.hand && pub.hand.number > staked && (mine.from_hand ?? 99) <= pub.hand.number && (pub.clock.ends_in_ms ?? 0) > 2500) {
					staked = pub.hand.number;
					const stake = one(top(pub.prior), mine.min_stake);
					const ok = await p.ctx.api.act(p.ctx.matchId, me.token, { type: 'stake', ...stake }).then(
						() => true,
						() => false
					);
					state.phoneHands.push({ hand: staked, stake, ok });
				}
			}
			await p.ctx.sleep(200);
		}
	} finally {
		own.close();
		p.ctx.notes.phone_player = { hands: state.phoneHands.length, refused: state.phoneHands.filter((h) => !h.ok).length } as unknown as Json;
	}
}

// ---- The rollover match ----------------------------------------------------------------------

/** A seed that, on the test model with two survivors and graduated pools only, leaves a pool
 *  nobody called before the last hand. Found by trying seeds; the checks recompute everything. */
const ROLLOVER_SEED = 'rollover-1';

interface RolloverRun {
	matchId: string | null;
	record: RecordFrames;
	error: string | null;
	ms: number;
}

async function rolloverMatch(ctx: Ctx): Promise<RolloverRun> {
	const t0 = performance.now();
	const api = ctx.api;
	const run: RolloverRun = { matchId: null, record: [], error: null, ms: 0 };
	const feeds: Feed[] = [];
	try {
		const quick = ctx.game.presets.find((x) => x.id === 'quick_test');
		if (!quick) throw new Error('no quick_test preset');
		// Stacks deep enough that nobody busts, so a pool that rolls over is carried into the next
		// hand rather than given back when the field ends the stage.
		const settings: Settings = { ...quick.settings, model: 'test', mix_graduated: 100, start_stack: 1000, crowd_start: 1000, blind_start: 50, hands_per_level: 4, seed: ROLLOVER_SEED };
		const created = await api.createMatch({ name: 'Harness last_call rollover', game: 'last_call', settings, tags: ['harness'] });
		run.matchId = created.id;
		await api.action(created.id, 'open_registration');
		for (const name of ['Survivor A', 'Survivor B']) await api.addSeat(created.id, { name, kind: 'house', house_id: 'survivor' });
		const crowd = await Promise.all(['Ro', 'Ly', 'Va'].map((n) => api.joinCrowd(created.id, n)));
		for (const c of crowd) {
			const f = new Feed(api.base, created.id, { token: c.token, label: `rollover:${c.spectator_id}` });
			feeds.push(f);
			await f.whenReady();
		}
		await api.action(created.id, 'lock');
		for (let i = 0; i < 100 && (await api.adminMatch(created.id)).phase !== 'locked'; i++) await Bun.sleep(200);
		await api.action(created.id, 'start');
		// The small crowd sits at once and stakes the blind on the prior's most common answer, all
		// one way, as the survivors do.
		const staked = new Set<string>();
		const deadline = Date.now() + 240_000;
		while (Date.now() < deadline) {
			const m = await api.adminMatch(created.id);
			if (m.phase === 'finished' || m.phase === 'cancelled') break;
			await Promise.all(crowd.map(async (c, i) => {
				const f = feeds[i]!;
				const pub = pubOf(f.doc);
				const mine = f.doc?.mine as Mine | null;
				if (!pub || !mine) return;
				const go = async (action: ActionBody) => api.act(created.id, c.token, action).catch(() => null);
				if (mine.status === 'watching' && !staked.has(`${c.spectator_id}/sit`)) {
					staked.add(`${c.spectator_id}/sit`);
					await go({ type: 'sit' });
				} else if (mine.status === 'in' && pub.clock.phase === 'betting' && pub.hand && !staked.has(`${c.spectator_id}/${pub.hand.number}`)) {
					staked.add(`${c.spectator_id}/${pub.hand.number}`);
					await go({ type: 'stake', ...one(top(pub.prior), mine.min_stake) });
				}
			}));
			await Bun.sleep(150);
		}
		run.record = (await api.record(created.id)).split('\n').filter(Boolean).map((l) => JSON.parse(l));
	} catch (error) {
		run.error = error instanceof Error ? error.message : String(error);
	} finally {
		for (const f of feeds) f.close();
		run.ms = Math.round(performance.now() - t0);
	}
	return run;
}

// ---- The scenario -------------------------------------------------------------------------------

export const scenario: Scenario = {
	game: 'last_call',
	presets: ['demo', 'show', 'quick_test'],
	defaultSeats: 8,
	defaultCrowd: 73,

	settings(opts, catalog, game) {
		const preset = game.presets.find((p) => p.id === opts.preset);
		if (!preset) throw new Error(`last_call has no preset ${opts.preset}; it has ${game.presets.map((p) => p.id).join(', ')}`);
		const settings: Settings = { ...preset.settings };
		// The show preset names an event bank; the harness plays the sample.
		settings.bank = 'sample';
		settings.bank_max_age_h = 0;
		if (opts.model) settings.model = opts.model;
		else if (settings.model !== 'test') {
			const menu = new Set(catalog.gateway_models.filter((m) => m.available).map((m) => m.id));
			if (menu.has('fast')) settings.model = 'fast';
		}
		return settings;
	},

	async setup(ctx) {
		resetState();
		const crowd = ctx.opts.crowd ?? scenario.defaultCrowd;
		for (let i = 0; i < crowd; i++) state.roles.set(crowdName(i), roleOf(i));
		lateHand = Math.min(Number(ctx.settings.hands ?? 10), Number(ctx.settings.late_join_hands ?? 3) + 2);
		const n = Math.min(8, Math.max(2, ctx.opts.seats ?? 8));
		const cap = ctx.game.entry?.text?.max_bytes ?? 800;
		const houses = new Map(ctx.game.house.map((h) => [h.id, h.label]));
		const slots = ROSTER.slice(0, n).map((slot) => ('house' in slot ? slot : TEAMS[slot.team]!));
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
		// The player whose phone the stills show; it plays in every run, filmed or not.
		const phone = await ctx.api.joinCrowd(ctx.matchId, 'Phone player');
		state.phone = { spectator_id: phone.spectator_id, token: phone.token, name: phone.name };
		ctx.notes.model = String(ctx.settings.model ?? 'default');
	},

	views(ctx): StillView[] {
		const out: StillView[] = [{ id: 'organizer', path: `/admin/matches/${encodeURIComponent(ctx.matchId)}`, viewport: { width: 1440, height: 900 }, admin: true }];
		const me = state.phone;
		if (me) {
			// The web app keeps a spectator's token in localStorage (src/lib/credentials.ts).
			const held = JSON.stringify([{ match_id: ctx.matchId, spectator_id: me.spectator_id, token: me.token, name: me.name, saved_at: new Date().toISOString() }]);
			const path = `/watch/${encodeURIComponent(ctx.matchId)}`;
			out.push({ id: 'phone', path, viewport: { width: 390, height: 844 }, storage: { 'botshot.crowd': held } });
			out.push({ id: 'player', path, viewport: { width: 1440, height: 900 }, storage: { 'botshot.crowd': held } });
		}
		return out;
	},

	crowd: { everyMs: 1500, act: crowdAct, watch: crowdWatch, settled: crowdSettled },

	puppets: (): Puppet[] => [
		{ name: 'organizer', role: 'admin', run: organizer },
		// The heckler acts with its own spectator token; the organizer's feed tells it the answer.
		{ name: 'heckler', role: 'admin', run: heckler },
		{ name: 'phone', role: 'admin', run: phonePlayer },
		{
			name: 'rollover',
			role: 'admin',
			run: async (p) => {
				state.rollover = rolloverMatch(p.ctx);
				await state.rollover;
			}
		}
	],

	moment(event, _ctx) {
		if (event.kind === 'phase') return event.phase === 'paused' ? ['paused', 'organizer:paused'] : null;
		const msg = event.msg as { type: string; public?: Json; append?: Record<string, Json[]>; events?: { kind: string; data?: Record<string, any> }[] };
		if (msg.type !== 'doc') return null;
		const evs = msg.events ?? [];
		const has = (kind: string, pred: (e: { data?: Record<string, any> }) => boolean = () => true) => evs.find((e) => e.kind === kind && pred(e));
		// One payout document carries several moments at once: the broadcast takes the first not
		// yet shot rather than the same one every hand; the other pages take theirs beside it.
		const names: string[] = [];
		const views: string[] = [];
		// A drain is worth a still once the playback reaches the drop. The answer is not on the
		// feed until the hour has played, so the chart's own point says it: a drained pool's
		// last minute closes at zero.
		const drained = ((msg.append?.reveal ?? []) as number[][]).some((point) => point[5]! <= 0 || point[4]! <= 0);
		if (drained) {
			names.push('drain');
			views.push('phone:drain', 'player:drain');
		}
		if (has('stage_ended')) names.push('winner');
		if (has('rollover')) {
			names.push('rollover');
			views.push('phone:rollover');
		}
		if (has('confidently_wrong')) names.push('confidently-wrong');
		if (has('eliminated')) {
			names.push('agent-out');
			views.push('organizer:agent-out');
		}
		if (has('crowd_out')) names.push('crowd-out');
		if (has('paid', (e) => Number(e.data?.multiple ?? 0) >= 4)) names.push('big-multiple');
		if (has('paid')) views.push('phone:payout');
		if (has('stakes_revealed')) {
			names.push('stake-bars');
			views.push('phone:closed', 'player:closed');
		}
		if (has('blind_up')) names.push('blind-up');
		if (has('hand_dealt')) names.push('first-chart');
		const pub = msg.public as Pub | undefined;
		if (pub && pub.clock.phase === 'betting' && pub.counts.staked_humans >= 20 && pub.counts.staked_agents >= 3) {
			names.push('countdown');
			views.push('phone:betting', 'player:betting', 'organizer:betting');
		}
		if (pub && pub.clock.phase === 'playback' && (pub.hand?.number ?? 0) >= 2) views.push('phone:playback', 'organizer:playback');
		const name = names.find((n) => !state.shot.has(n)) ?? null;
		const out = [...(name ? [name] : []), ...views.filter((v) => !state.shot.has(v))];
		for (const n of out) state.shot.add(n);
		return out.length ? out : null;
	},

	stageTimeoutMs: (settings) => {
		const hand = ['deal_s', 'betting_s', 'closed_s', 'playback_s', 'payout_s', 'break_s'].reduce((a, k) => a + Number(settings[k] ?? 10), 0);
		return (Number(settings.hands ?? 10) * hand + 10) * 1000 + 180_000;
	},
	posterDelayMs: (settings) => {
		const hand = ['deal_s', 'betting_s', 'closed_s', 'playback_s', 'payout_s', 'break_s'].reduce((a, k) => a + Number(settings[k] ?? 10), 0);
		// Mid-match, in the third hand's closed phase: bars and reasons on screen.
		return (2 * hand + Number(settings.deal_s ?? 4) + Number(settings.betting_s ?? 15) + 4) * 1000;
	},

	headline(final) {
		const result = final.module_results[0];
		const name = (id: string | null | undefined) => final.seats.find((s) => s.id === id)?.name ?? id ?? '?';
		const top = result?.rows.find((r) => r.rank === 1);
		if (!result || !top) return 'No winner';
		const out = result.rows.filter((r) => r.eliminated).length;
		return `${name(top.seat_id)}: ${top.headline}; ${out} of ${result.rows.length} out`;
	},

	async checks(ctx, final) {
		return lastCallChecks(ctx, final);
	}
};

// ---- The checks ---------------------------------------------------------------------------------

async function lastCallChecks(ctx: Ctx, final: MatchAdminView): Promise<CheckResult[]> {
	const out: CheckResult[] = [];
	const r = replay(ctx.record);
	const { frames, evs } = r;
	const of = (kind: string) => frames.filter((f) => f.kind === kind);
	const name = (pid: unknown) => {
		const id = String(pid).replace(/^seat:/, '');
		return ctx.seats.find((s) => s.seat_id === id)?.name ?? String(pid);
	};
	const result = final.module_results[0];

	// 1. The ledger after every hand, from the record's own movements.
	out.push(check('lc_ledger', r.ledgerFrames > 0 && r.ledgerBad.length === 0 && r.lowest >= 0,
		`${r.ledgerFrames} hand ledgers recomputed from seats, stakes, payouts and voids: stacks + pool + carry = ${r.minted} minted after every hand, every stack_before matches, the lowest stack was ${r.lowest}`,
		r.ledgerBad.slice(0, 4).join('; ') || `${r.ledgerFrames} ledgers, lowest stack ${r.lowest}`));

	// 2. Every payout is the pool rule on its hand's stakes and opened answer.
	out.push(check('lc_payouts', r.payouts > 0 && r.payoutBad.length === 0,
		`${r.payouts} payouts recomputed (floors, remainders by largest fraction, larger stake, pid; ${r.rollovers.length} rollovers, ${r.returns} returns)`,
		r.payoutBad.slice(0, 4).join('; ') || 'no payouts'));

	// 3. Commitments: every hand opens to its commitment and equals the bank hand of its id; the
	// deck opens to its commitment and the hands follow it without repeats.
	{
		const bad: string[] = [];
		const bank = loadBank();
		const lcBank = of('lc.bank')[0]?.body;
		const sample = lcBank?.name === 'sample';
		if (!bank) bad.push('the sample bank file could not be read');
		else if (sample && lcBank?.digest !== bank.digest) bad.push(`lc.bank digest ${String(lcBank?.digest).slice(0, 12)}… is not the file's ${bank.digest.slice(0, 12)}…`);
		const commits = new Map(of('lc.hand_commit').map((f) => [Number(f.body.hand), String(f.body.commitment)]));
		const dealtEv = new Map(evs.filter((e) => e.kind === 'hand_dealt').map((e) => [Number(e.data.hand), String(e.data.commitment)]));
		const opens = of('lc.hand_open');
		const deckOpen = of('lc.deck_open')[0]?.body;
		const deckCommit = of('lc.deck_commit')[0]?.body.commitment;
		if (!deckOpen || !deckCommit) bad.push('no deck commitment or opening');
		else {
			const digest = sha256(String(deckOpen.salt), rustCanonical({ bank_digest: deckOpen.bank_digest, ids: deckOpen.ids }));
			if (digest !== deckCommit) bad.push(`the deck opens to ${digest.slice(0, 12)}…, committed ${String(deckCommit).slice(0, 12)}…`);
			if (deckOpen.bank_digest !== lcBank?.digest) bad.push('the deck names another bank');
			if (new Set(deckOpen.ids).size !== (deckOpen.ids as string[]).length) bad.push('the deck repeats a hand');
		}
		const seen = new Set<string>();
		for (const f of opens) {
			const b = f.body;
			const hand = Number(b.hand);
			const value = { answer: b.answer, drained_at_min: b.drained_at_min, hand, id: b.id, ratio: b.ratio };
			const digest = sha256(String(b.salt), rustCanonical(value, new Set(['ratio'])));
			if (digest !== commits.get(hand)) bad.push(`hand ${hand}: opens to ${digest.slice(0, 12)}…, committed ${String(commits.get(hand)).slice(0, 12)}…`);
			if (dealtEv.get(hand) !== commits.get(hand)) bad.push(`hand ${hand}: announced another commitment`);
			if (deckOpen && (deckOpen.ids as string[])[hand - 1] !== b.id) bad.push(`hand ${hand}: ${b.id}, the deck says ${(deckOpen.ids as string[])[hand - 1]}`);
			if (seen.has(String(b.id))) bad.push(`hand ${hand}: ${b.id} again`);
			seen.add(String(b.id));
			const h = sample ? bank?.hands.get(String(b.id)) : undefined;
			if (sample && !h) bad.push(`hand ${hand}: ${b.id} is not in the bank`);
			if (h && (h.outcome.answer !== b.answer || h.outcome.ratio !== b.ratio || h.outcome.drained_at_min !== b.drained_at_min)) bad.push(`hand ${hand}: opened ${b.answer} ×${b.ratio}, the bank says ${h.outcome.answer} ×${h.outcome.ratio}`);
		}
		// The chart each hand showed is the bank's, from the public feed.
		let charts = 0;
		for (const k of ctx.feed.kept) {
			const m = k.msg as { type: string; public?: Json };
			if (m.type !== 'doc' || !m.public) continue;
			const pub = m.public as unknown as Pub;
			if (pub.clock.phase !== 'deal' || !pub.hand || !deckOpen || !bank || !sample) continue;
			const id = (deckOpen.ids as string[])[pub.hand.number - 1];
			const h = id ? bank.hands.get(id) : undefined;
			if (h && JSON.stringify(h.candles) !== JSON.stringify(pub.hand.candles)) bad.push(`hand ${pub.hand.number}: the chart shown is not ${id}'s`);
			charts++;
		}
		out.push(check('lc_commitments', opens.length > 0 && bad.length === 0,
			`${opens.length} hands open to their commitments and equal their bank hands; the deck opens to its commitment over the bank file's digest, no hand repeats; ${charts} deal documents showed the bank's chart`,
			bad.slice(0, 4).join('; ') || 'no hands opened'));
	}

	// 4. Sealed: no public document in deal or betting shows a pool, an answer or an agent's
	// stake; no spectator's feed shows another's stake; no stake after its hand's close.
	{
		const bad: string[] = [];
		let docs = 0;
		const replayText = await ctx.api.replay(ctx.matchId, 'public').catch(() => null);
		const msgs: { type: string; public?: Json }[] = [];
		if (replayText) for (const line of replayText.split('\n').slice(1)) if (line.trim()) msgs.push((JSON.parse(line) as { msg: { type: string } }).msg);
		for (const k of ctx.feed.kept) msgs.push(k.msg as { type: string });
		for (const m of msgs) {
			const pub = (m.type === 'doc' ? m.public : m.type === 'snapshot' ? ((m as { doc?: { public?: Json } }).doc?.public ?? null) : null) as Pub | null | undefined;
			if (pub && pub.clock.phase === 'playback' && (pub.reveal !== null || pub.payout !== null)) bad.push(`${pub.clock.label}: the answer before the hour has played`);
			if (!pub || !SEALED.has(pub.clock.phase)) continue;
			docs++;
			if (pub.pool !== null) bad.push(`${pub.clock.label}: a pool`);
			if (pub.reveal !== null || pub.payout !== null) bad.push(`${pub.clock.label}: an answer or a payout`);
			for (const a of pub.agents) if (a.stakes !== null || a.reason !== null || a.say !== null) bad.push(`${pub.clock.label}: ${a.name}'s stake or reason`);
		}
		// The answer reaches the feed with the payout, never while the hour plays.
		let revealed = 0;
		for (const k of ctx.feed.kept) {
			const m = k.msg as { type: string; public?: Json; events?: { kind: string }[] };
			if (m.type !== 'doc' || !(m.events ?? []).some((e) => e.kind === 'revealed')) continue;
			revealed++;
			const phase = (m.public as unknown as Pub | undefined)?.clock.phase;
			if (phase !== 'payout') bad.push(`an answer on the feed in ${phase ?? 'a document without a phase change'}, before the payout`);
		}
		const closes = new Map(of('lc.stakes').map((f) => [Number(f.body.hand), Number(f.body.closed_at_ms)]));
		let late = 0;
		for (const f of of('lc.stake')) if (!(Number(f.body.at_ms) <= (closes.get(Number(f.body.hand)) ?? -1))) late++;
		if (late) bad.push(`${late} accepted stakes after their hand's close`);
		bad.push(...state.seal.bad.map((b) => `crowd ${b}`));
		out.push(check('lc_sealed', docs > 0 && state.seal.docs > 0 && bad.length === 0,
			`${docs} public documents in deal or betting (replay and live feed) and ${state.seal.docs} more on ${ctx.opts.crowd ?? scenario.defaultCrowd} spectators' feeds hold no pool, answer or agent stake, no playback document holds the answer and all ${revealed} answers reached the feed with their payout; ${state.seal.mine} spectator parts show only their own stake; all ${of('lc.stake').length} accepted stakes precede their close`,
			bad.slice(0, 4).join('; ') || 'no sealed document was seen'));
	}

	// 5. Out is out.
	out.push(check('lc_out_is_out', r.outs.length > 0 && r.outBad.length === 0, `${r.outs.length} players went out and none staked or was dealt in after`, r.outBad.slice(0, 4).join('; ') || 'nobody went out'));

	// 6. Every stake within its limits, every dead stake exactly the floor.
	{
		const rows = [...r.closes.values()].flat();
		const dead = rows.filter((x) => !x.stakes).length;
		out.push(check('lc_stake_limits', rows.length > 0 && r.limitBad.length === 0,
			`${rows.length} closing rows: every stake within [min(blind, stack), cap] (the stack for people; for agents the risk share, a quarter at most in the opening third), ${dead} dead stakes each exactly min(blind, stack)`,
			r.limitBad.slice(0, 4).join('; ')));
	}

	// 7. A bust, a blind rise and one winner everywhere.
	const busts = r.outs.filter((f) => !f.body.removed);
	const agentBusts = busts.filter((f) => String(f.body.pid).startsWith('seat:'));
	{
		const ups = evs.filter((e) => e.kind === 'blind_up');
		const ended = evs.find((e) => e.kind === 'stage_ended');
		const winner = ended?.data.winner;
		const topRow = result?.rows.find((x) => x.rank === 1)?.seat_id;
		const standing = final.standings.find((s) => s.rank === 1)?.seat_id;
		const board = (pubOf(ctx.feed.doc)?.board ?? []).slice().sort((a, b) => a.rank - b.rank);
		// The winner has the largest final stack, recomputed.
		const finals = [...r.stacks].filter(([pid]) => pid.startsWith('seat:'));
		const best = Math.max(...finals.map(([, s]) => s));
		const ok = busts.length > 0 && ups.length > 0 && !!winner && winner === topRow && topRow === standing && board[0]?.seat_id === winner && board[0]?.status === 'winner' && r.stacks.get(`seat:${winner}`) === best;
		out.push(check('lc_busts_blinds_winner', ok,
			`${busts.length} busts (${agentBusts.length} agents), ${ups.length} blind rises (${ups.map((e) => e.data.blind).join(', ')}); ${name(winner)} wins with ${r.stacks.get(`seat:${winner}`)} (${ended?.data.by}): end event, results, standings and final board agree with the recomputed stacks`,
			`busts ${busts.length}, blind rises ${ups.length}; winner: event ${name(winner)}, results ${name(topRow)}, standings ${name(standing)}, board ${name(board[0]?.seat_id)} ${board[0]?.status}, best stack ${best}`));
	}

	// The rollover match: a pool nobody called carries, and the next hand's pool pays it out.
	{
		const run = state.rollover ? await state.rollover : null;
		if (!run) out.push(fail('lc_rollover', 'the rollover match never ran'));
		else if (run.error) out.push(fail('lc_rollover', `the rollover match failed: ${run.error}`));
		else {
			const rr = replay(run.record);
			const evRoll = rr.evs.filter((e) => e.kind === 'rollover');
			const bad = [...rr.ledgerBad, ...rr.payoutBad, ...rr.limitBad];
			const rolled = rr.rollovers[0];
			const paidOn = rolled ? rr.carriedPaid.find((c) => c.hand === rolled.hand + 1) : undefined;
			const returnedAtEnd = rolled && !paidOn && rr.returns > 0;
			if (!rolled) bad.push('no pool rolled over');
			else if (!paidOn && !returnedAtEnd) bad.push(`hand ${rolled.hand} rolled ${rolled.carry}, but no later pool carried it`);
			else if (paidOn && paidOn.carry_in !== rolled.carry) bad.push(`hand ${rolled.hand} rolled ${rolled.carry}, hand ${paidOn.hand} carried in ${paidOn.carry_in}`);
			if (evRoll.length !== rr.rollovers.length) bad.push(`${evRoll.length} rollover events for ${rr.rollovers.length} rollovers`);
			ctx.notes.rollover_match = { match: run.matchId, seconds: Math.round(run.ms / 1000), hands: rr.hands, rollovers: rr.rollovers, carried: rr.carriedPaid, returns: rr.returns } as unknown as Json;
			out.push(check('lc_rollover', bad.length === 0,
				`a second match (two survivors, three spectators all on the prior's answer, seed ${ROLLOVER_SEED}): hand ${rolled?.hand} rolled ${rolled?.carry} and ${paidOn ? `hand ${paidOn.hand}'s pool carried it in and paid it out` : 'the end gave it back'}; its ledger and payouts recompute`,
				bad.slice(0, 4).join('; ')));
		}
	}

	// The pause: the clock held, no hand phase moved, stakes made before it stood.
	{
		const p = ctx.notes.pause as { at: PauseSample | null; held: PauseSample | null; before_resume: PauseSample | null; after_resume: PauseSample | null } | undefined;
		const phases = ctx.record.filter((f) => f.kind === 'phase_changed').map((f) => ({ seq: f.seq, body: f.body as { by?: string; to?: string } }));
		const paused = phases.find((f) => f.body.to === 'paused');
		const resumed = phases.find((f) => paused && f.seq > paused.seq && f.body.by === 'resume');
		const bad: string[] = [];
		let stood = 0;
		if (!p?.at || !p.held || !p.before_resume || !p.after_resume) bad.push('the organizer did not sample the pause');
		else {
			const { at, held, before_resume: b, after_resume: a } = p;
			if (held.clock_ms !== b.clock_ms || held.ends_in_ms !== b.ends_in_ms) bad.push(`the clock moved while paused (${held.clock_ms} → ${b.clock_ms}, ${held.ends_in_ms} → ${b.ends_in_ms} left)`);
			if (held.phase !== 'betting' || b.phase !== 'betting' || held.hand !== at.hand || b.hand !== at.hand) bad.push(`the hand moved while paused (${at.phase} ${at.hand} → ${b.phase} ${b.hand})`);
			if (JSON.stringify(held.stakes) !== JSON.stringify(b.stakes) || held.pool !== b.pool || held.stacks !== b.stacks) bad.push('stakes or chips changed while paused');
			if (!(a.clock_ms > b.clock_ms)) bad.push('the clock did not run after the resume');
			// Stakes placed before the pause still stand at the close.
			const rows = new Map((r.closes.get(at.hand) ?? []).map((x) => [x.pid, x]));
			for (const [pid] of Object.entries(at.stakes)) {
				const row = rows.get(pid);
				if (!row?.stakes) bad.push(`${name(pid)} staked before the pause and is dead at the close`);
				else stood++;
			}
		}
		if (!paused || !resumed) bad.push('the record lacks the pause or the resume');
		else {
			const inside = ctx.record.filter((f) => f.seq > paused.seq && f.seq < resumed.seq && f.kind === 'game');
			if (inside.length) bad.push(`${inside.length} game frames while paused (${(inside[0]!.body as { kind?: string }).kind})`);
		}
		const recalled = evs.find((e) => e.kind === 'ruling' && e.data.cause === 'pause');
		out.push(check('lc_pause', bad.length === 0,
			`paused in hand ${p?.at?.hand}'s betting with ${p?.at?.ends_in_ms} ms left for three seconds: the clock and time left held, no game frame while paused, ${stood} stakes made before it stood at the close${recalled ? `; ${recalled.text}` : '; every seat had answered, so nobody was asked again'}`,
			bad.slice(0, 4).join('; ')));
	}

	// The heckler's mistakes and the organizer's ruling.
	{
		const tried = (ctx.notes.heckler ?? []) as unknown as Heckle[];
		const wrong = tried.filter((t) => t.got !== t.expect);
		out.push(check('lc_bad_actions', tried.length >= 10 && wrong.length === 0 && tried.some((t) => t.expect === 'out'),
			`${tried.length} actions by the heckler, each answered as expected: ${tried.map((t) => t.expect).join(', ')}`,
			wrong.length ? wrong.map((t) => `${t.what}: expected ${t.expect}, got ${t.got}`).slice(0, 3).join('; ') : `only ${tried.length} actions sent (${tried.map((t) => t.expect).join(', ')})`));
		const ruling = evs.find((e) => e.kind === 'ruling' && String(e.text).startsWith('Welcome'));
		out.push(check('lc_ruling', !!ruling, `the organizer's ruling is on the record at ${clock(ruling?.at_ms ?? 0)}`, 'no organizer ruling in the record'));
	}

	// Seating: the open sitters play from hand 1, the hand-1 sitters from hand 2, the late ones
	// are refused; the changers made five stakes in a hand and no more.
	{
		const bad: string[] = [];
		const by = (sit: SitAt) => state.sits.filter((s) => s.sit === sit);
		const open = by('open');
		const second = by('hand2');
		const late = by('late');
		const seats = of('lc.seat').filter((f) => String(f.body.pid).startsWith('spec:'));
		if (open.some((s) => !s.ok || s.from_hand !== 1)) bad.push(`${open.filter((s) => !s.ok || s.from_hand !== 1).length} open sitters did not play from hand 1`);
		if (second.some((s) => !s.ok || s.from_hand !== 2)) bad.push(`${second.filter((s) => !s.ok || s.from_hand !== 2).length} hand-1 sitters did not play from hand 2`);
		if (late.some((s) => s.ok || s.error !== 'late_join_closed')) bad.push(`late sitters: ${late.map((s) => s.error ?? 'seated').join(', ')}`);
		const roles = [...state.roles.values()];
		const want = { open: roles.filter((x) => x.sit === 'open').length, hand2: roles.filter((x) => x.sit === 'hand2').length, late: roles.filter((x) => x.sit === 'late').length };
		if (open.length !== want.open || second.length !== want.hand2 || late.length !== want.late) bad.push(`sat ${open.length}/${second.length}/${late.length}, expected ${want.open}/${want.hand2}/${want.late}`);
		const changers = of('lc.stake').filter((f) => Number(f.body.change) === 5).length;
		const over = of('lc.stake').filter((f) => Number(f.body.change) > setting(ctx, final, 'max_changes', 5)).length;
		if (over) bad.push(`${over} stakes past the change limit`);
		if (want.open >= 59 && changers === 0) bad.push('no player made five stakes in one hand');
		ctx.notes.crowd_refusals = state.refusals as unknown as Json;
		out.push(check('lc_seating', bad.length === 0,
			`${open.length} sat before hand 1 and ${second.length} during it (${seats.length} lc.seat frames), ${late.length} refused late with late_join_closed; ${changers} fifth stakes, none past the limit; crowd refusals ${JSON.stringify(state.refusals)}`,
			bad.slice(0, 4).join('; ')));
	}

	// Every hand dealt on its clock: the show clock between deals is one whole hand.
	{
		const handMs = ['deal_s', 'betting_s', 'closed_s', 'playback_s', 'payout_s', 'break_s'].reduce((a, k) => a + setting(ctx, final, k, 0) * 1000, 0);
		const deals = evs.filter((e) => e.kind === 'hand_dealt').map((e) => e.at_ms);
		const gaps = deals.slice(1).map((t, i) => t - deals[i]!);
		const off = gaps.map((g, i) => ({ hand: i + 2, by: g - handMs })).filter((g) => Math.abs(g.by) > 400);
		ctx.notes.deal_gaps_ms = gaps;
		out.push(check('lc_on_clock', deals.length > 1 && off.length === 0,
			`${deals.length} hands dealt ${handMs / 1000} s of show clock apart (largest drift ${Math.max(0, ...gaps.map((g) => Math.abs(g - handMs)))} ms)`,
			off.slice(0, 4).map((o) => `hand ${o.hand} dealt ${o.by} ms off`).join('; ')));
	}

	// Calls answered: every call on the test model; most on a real one.
	const calls = ctx.record.filter((f) => f.kind === 'model_call').map((f) => f.body as { status?: string; tag?: { seat_id?: string } });
	{
		const by = (s: string) => calls.filter((c) => c.status === s).length;
		const test = String(final.settings.model) === 'test';
		out.push(check('lc_calls', calls.length > 0 && (test ? by('ok') === calls.length : by('ok') >= calls.length * 0.8),
			`${by('ok')} of ${calls.length} calls ok (${by('late')} late, ${by('invalid')} invalid, ${by('failed')} failed)`,
			`${by('ok')} of ${calls.length} calls ok (${by('late')} late, ${by('invalid')} invalid, ${by('failed')} failed)`));
	}

	// ---- Numbers for the summary ----
	const prior = (() => {
		const counts = of('lc.bank')[0]?.body.header?.counts as Record<'graduated' | 'curve', Split> | undefined;
		const mix = setting(ctx, final, 'mix_graduated', 60) / 100;
		if (!counts) return 'between' as Answer;
		const share = (a: Answer) => {
			const g = total(counts.graduated) ? counts.graduated[a] / total(counts.graduated) : 0;
			const c = total(counts.curve) ? counts.curve[a] / total(counts.curve) : 0;
			return mix * g + (1 - mix) * c;
		};
		return ANSWERS.reduce((a, b) => (share(b) > share(a) ? b : a), 'down' as Answer);
	})();
	const isRight = (s: Split, answer: Answer) => s[answer] > 0 && ANSWERS.every((a) => s[a] <= s[answer]);
	const perSeat: Record<string, Json> = {};
	for (const seat of ctx.seats) {
		const pid = `seat:${seat.seat_id}`;
		let played = 0;
		let right = 0;
		let dead = 0;
		let baseline = 0;
		let staked = 0;
		const picks: string[] = [];
		for (const [hand, rows] of r.closes) {
			const row = rows.find((x) => x.pid === pid);
			const answer = r.answers.get(hand);
			if (!row || !answer) continue;
			played++;
			if (answer === prior) baseline++;
			if (!row.stakes) {
				dead++;
				picks.push(`${hand}:dead`);
				continue;
			}
			staked += total(row.stakes);
			if (isRight(row.stakes, answer)) right++;
			picks.push(`${hand}:${top(row.stakes)}${Math.round((total(row.stakes) / Math.max(1, row.before)) * 100)}%`);
		}
		const bust = busts.find((f) => f.body.pid === pid);
		perSeat[seat.name] = { played, right, baseline_right: baseline, dead, staked, busted_hand: bust ? Number(bust.body.hand) : null, final: r.stacks.get(pid) ?? 0, picks };
	}
	ctx.notes.baseline_answer = prior;
	ctx.notes.per_seat = perSeat;
	ctx.notes.hands = r.hands;
	ctx.notes.answers = [...r.answers].map(([h, a]) => `${h}:${a}`);
	ctx.notes.busts_by_hand = Object.fromEntries([...new Set(busts.map((f) => Number(f.body.hand)))].map((h) => [String(h), { agents: busts.filter((f) => Number(f.body.hand) === h && String(f.body.pid).startsWith('seat:')).map((f) => name(f.body.pid)), people: busts.filter((f) => Number(f.body.hand) === h && String(f.body.pid).startsWith('spec:')).length }])) as Json;
	ctx.notes.rollovers = r.rollovers as unknown as Json;
	// Whether a pool rolled over in the main match on its own, beside the rollover match made for it.
	ctx.notes.rollover_happened = { main_match: r.rollovers.length > 0, carried_into_next_hand: r.carriedPaid.length, given_back: r.returns } as unknown as Json;
	{
		// The public part's size: a viewer receives it whole on every change.
		let largest = 0;
		let message = 0;
		for (const k of ctx.feed.kept) {
			const m = k.msg as { type: string; public?: Json };
			if (m.type !== 'doc') continue;
			message = Math.max(message, JSON.stringify(m).length);
			if (m.public) largest = Math.max(largest, JSON.stringify(m.public).length);
		}
		ctx.notes.public_doc_max_bytes = largest;
		ctx.notes.doc_message_max_bytes = message;
	}
	ctx.notes.multiples = of('lc.payout').filter((f) => Number(f.body.winning) > 0).map((f) => Math.round((Number(f.body.pool) / Number(f.body.winning)) * 100) / 100);
	ctx.notes.reasons = evs.filter((e) => e.kind === 'stakes_revealed').length;
	ctx.notes.end = (result?.summary ?? null) as Json;
	ctx.notes.final = (result?.rows ?? []).map((x) => ({ rank: x.rank, seat: name(x.seat_id), headline: x.headline, late: (x.detail as { late?: number }).late ?? 0, invalid: (x.detail as { invalid?: number }).invalid ?? 0, tokens: (x.detail as { tokens?: number }).tokens ?? 0 })) as unknown as Json;
	return out;
}
