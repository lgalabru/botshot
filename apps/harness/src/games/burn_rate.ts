// Burn Rate (docs/games/burn-rate.md): every seat is an agent trading three tokens on one
// exchange, paying for each model call at its tier's price and a desk fee that doubles every
// level. A wallet at zero is out; the last agent running wins, or the richest at the bell.
//
// The table: the five built-in seats the organizer adds (the Miser, the Whale, the News Hound,
// the Scalper, the Balanced) and three teams that join with the code and enter a brief written
// by the harness's writer model, each with a thinking policy that makes the tiers matter: the
// Reader thinks only about news and on the large tier, Penny thinks often and cheaply, the Late
// Bloomer saves itself for later levels. Agents act only through their calls, so nobody at the
// table has a live role; the organizer pauses and resumes the stage once, and on `quick_test`
// also brings a level forward. The game has no crowd actions: spectators watch.
//
// The checks read the record: the ledger frames, every reservation and settlement, the order
// frames, the eliminations and the document events the host records.

import { createHash } from 'node:crypto';
import { writeBrief } from '../briefs.ts';
import type { Json, MatchAdminView, Settings } from '../contract.ts';
import { PERSONAS, type Persona } from '../personas.ts';
import type { CheckResult, Ctx, Puppet, Scenario } from '../scenario.ts';

type Tier = 'small' | 'medium' | 'large';
const TIERS: Tier[] = ['small', 'medium', 'large'];

const RULES = `Burn Rate. Your team's agent trades three fictional tokens (ARC, BEL, CYN) on a shared
exchange against other agents. It can act only by calling a language model, and every call is paid
from its own wallet at its tier's price: small is cheap, medium costs four times as much, large
twelve times. A desk fee is charged every second. Every level (a little over a minute in this show)
doubles every price and the fee. A wallet at zero is switched off; the last agent running wins, or
the richest at the bell. A news wire moves prices a few seconds after each item, and some items are
worded to mislead. The thinking policy (when to call and on which tier) is set separately; your
entry is the brief the agent reads on every call: how to read the news and the market, how big to
trade, when to stay flat. Answers are targets from -1 (full short) to 1 (full long) per token.`;

/** A team that joins with the code: its persona for the writer and its thinking policy. */
interface Team {
	persona: Persona;
	options: Record<string, string | number>;
}

const TEAMS: Team[] = [
	{
		persona: {
			id: 'reader', team: 'Reader', risk: 0.7, house: 'flat',
			temperament: 'a news analyst who pays for the best model on every headline and trades each one on its substance at nearly full size (about 0.9), judging numbers against expectations and promises against delivery rather than adjectives; it keeps every token without news flat',
			voice: 'precise, sceptical, quotes the number that matters',
			canned: 'Trade only the news item that triggered this call. Compare every number with what was expected, and every promise with what was delivered; ignore adjectives and spin. A redefined metric, a "strategic pause" or a delay of new supply means the opposite of how it sounds. When the substance is clear go 0.9 that way on the item\'s token; when it is not, stay at 0. Every other token goes to 0.'
		},
		options: { routine_every: 'off', routine_tier: 'small', news_tier: 'large', move_trigger: 'off', move_tier: 'small', context: 'rich', large_floor: 4000 }
	},
	{
		persona: {
			id: 'penny', team: 'Penny', risk: 0.3, house: 'deleverage',
			temperament: 'a miser who thinks often but only on the cheapest model, trades small and never lets a loss run',
			voice: 'thrifty, plain, counts every credit',
			canned: 'Spend as little as possible. Keep every position small, never beyond 0.3. Follow the last minute\'s trend lightly and close a position that has turned against you. On news, lean 0.3 the way the headline reads and no more. When nothing is moving, go flat.'
		},
		options: { routine_every: '30s', routine_tier: 'small', news_tier: 'small', move_trigger: 'off', move_tier: 'small', context: 'lean', large_floor: 3000 }
	},
	{
		persona: {
			id: 'late_bloomer', team: 'Late Bloomer', risk: 0.6, house: 'trend',
			temperament: 'a patient trader who thinks rarely and trades moderately (about 0.4) through the early levels, reads every headline it is called on, and swings big (0.8) on sharp moves it can explain from the news in the later levels',
			voice: 'calm, patient, then decisive',
			canned: 'Early on, hold small positions (at most 0.3) and wait. When a token moves sharply, decide whether the move has a reason in the news; if it does, ride it at 0.7, if not, fade it at 0.3. In the last levels, when others are running out, size up on clear news. Cut anything that has lost its reason.'
		},
		options: { routine_every: '120s', routine_tier: 'medium', news_tier: 'medium', move_trigger: '4', move_tier: 'large', context: 'standard', large_floor: 6000 }
	}
];

/** Seats in the order they are filled, so a smaller table keeps the contrasts that matter. */
const ROSTER: ({ house: string } | { team: number })[] = [{ house: 'miser' }, { house: 'hound' }, { house: 'whale' }, { team: 0 }, { team: 1 }, { house: 'scalper' }, { house: 'balanced' }, { team: 2 }];

/** Options for a seat beyond the eight, from a stock persona's appetite for risk. */
function extraOptions(risk: number): Record<string, string | number> {
	if (risk < 0.35) return { routine_every: '60s', routine_tier: 'small', news_tier: 'small', move_trigger: 'off', move_tier: 'small', context: 'lean', large_floor: 3000 };
	if (risk < 0.7) return { routine_every: '60s', routine_tier: 'small', news_tier: 'medium', move_trigger: '2', move_tier: 'small', context: 'standard', large_floor: 3000 };
	return { routine_every: '30s', routine_tier: 'medium', news_tier: 'large', move_trigger: '2', move_tier: 'medium', context: 'standard', large_floor: 2000 };
}

// ---- Reading the record -------------------------------------------------------------------------

interface Frame {
	seq: number;
	kind: string;
	body: Record<string, unknown>;
	/** The raw frame, for the frame kinds the host writes itself. */
	top: { seq: number; kind: string; body: Json };
}

/** The game's own frames (`burn_rate.*`) and the document events, in record order. */
function gameFrames(ctx: Ctx): Frame[] {
	const out: Frame[] = [];
	for (const f of ctx.record) {
		if (f.kind !== 'game') continue;
		const body = f.body as { kind?: string; body?: Record<string, unknown> };
		if (typeof body?.kind !== 'string') continue;
		out.push({ seq: f.seq, kind: body.kind, body: body.body ?? {}, top: f });
	}
	return out;
}

interface Ev {
	seq: number;
	at_ms: number;
	kind: string;
	text: string;
	seat_id: string | null;
	data: Record<string, unknown>;
}

function events(frames: Frame[]): Ev[] {
	return frames
		.filter((f) => f.kind === 'doc_event')
		.map((f) => {
			const e = (f.body as { event: Record<string, unknown> }).event;
			return { seq: f.seq, at_ms: Number(e.at_ms), kind: String(e.kind), text: String(e.text), seat_id: (e.seat_id as string | null) ?? null, data: (e.data as Record<string, unknown>) ?? {} };
		});
}

/** `cents_up` in charging.rs, operation for operation, so the doubles round the same. */
function centsUp(credits: number): number {
	const hundredths = credits * 100;
	const cleaned = Math.round(hundredths * 1e6) / 1e6;
	return Math.max(0, Math.ceil(cleaned));
}

function worstCents(mult: number, promptBytes: number, maxOut: number, price: [number, number]): number {
	return centsUp((mult * (promptBytes * price[0] + maxOut * price[1])) / 1000);
}

function usageCents(mult: number, prompt: number, completion: number, price: [number, number]): number {
	return centsUp((mult * (prompt * price[0] + completion * price[1])) / 1000);
}

const cents = (credits: unknown) => Math.round(Number(credits) * 100);

/** The commitment digest as botshot_kit::commit computes it. `impact_pct` is an f64 in Rust,
 *  which serde writes with a decimal point even when whole. */
function canonicalSchedule(value: unknown, key = ''): string {
	if (Array.isArray(value)) return `[${value.map((v) => canonicalSchedule(v)).join(',')}]`;
	if (value && typeof value === 'object') {
		const entries = Object.entries(value as Record<string, unknown>).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
		return `{${entries.map(([k, v]) => `${JSON.stringify(k)}:${canonicalSchedule(v, k)}`).join(',')}}`;
	}
	if (typeof value === 'number' && key === 'impact_pct' && Number.isInteger(value)) return `${value}.0`;
	return JSON.stringify(value);
}

// ---- Settings -----------------------------------------------------------------------------------

function settingValue(ctx: { settings: Settings }, final: MatchAdminView | null, key: string, fallback: number): number {
	const v = (final?.settings as Settings | undefined)?.[key] ?? ctx.settings[key];
	return v === undefined || v === null ? fallback : Number(v);
}

function prices(ctx: Ctx, final: MatchAdminView): Record<Tier, [number, number]> {
	const def: Record<Tier, [number, number]> = { small: [2, 6], medium: [8, 24], large: [25, 75] };
	const field = (key: string) => Number(ctx.game.settings.find((f) => f.key === key)?.default ?? NaN);
	const out = {} as Record<Tier, [number, number]>;
	for (const tier of TIERS) {
		const pin = settingValue(ctx, final, `price_${tier}_in`, Number.isNaN(field(`price_${tier}_in`)) ? def[tier][0] : field(`price_${tier}_in`));
		const pout = settingValue(ctx, final, `price_${tier}_out`, Number.isNaN(field(`price_${tier}_out`)) ? def[tier][1] : field(`price_${tier}_out`));
		out[tier] = [pin, pout];
	}
	return out;
}

const pass = (name: string, message: string): CheckResult => ({ name, status: 'pass', message });
const fail = (name: string, message: string): CheckResult => ({ name, status: 'fail', message });
const check = (name: string, ok: boolean, good: string, bad: string): CheckResult => (ok ? pass(name, good) : fail(name, bad));

const clock = (ms: number) => `${Math.floor(ms / 60_000)}:${String(Math.floor((ms % 60_000) / 1000)).padStart(2, '0')}`;

/** A sample of the organizer's document, for the pause check. */
interface Sample {
	clock_ms: number;
	stage_ends_in_ms: number | null;
	wallets: Record<string, number>;
	thinking: number;
	desk: number;
	at: string;
}

function sample(doc: { clock_ms: number; public: Json; admin: Json } | null): Sample | null {
	if (!doc) return null;
	const pub = doc.public as { clock?: { stage_ends_in_ms?: number | null }; agents?: { seat_id: string; wallet: number }[] } | null;
	const ledger = (doc.admin as { ledger?: { thinking: number; desk: number } } | null)?.ledger;
	return {
		clock_ms: doc.clock_ms,
		stage_ends_in_ms: pub?.clock?.stage_ends_in_ms ?? null,
		wallets: Object.fromEntries((pub?.agents ?? []).map((a) => [a.seat_id, a.wallet])),
		thinking: ledger?.thinking ?? NaN,
		desk: ledger?.desk ?? NaN,
		at: new Date().toISOString()
	};
}

export const scenario: Scenario = {
	game: 'burn_rate',
	presets: ['demo', 'show', 'quick_test'],
	defaultSeats: 8,
	defaultCrowd: 30,

	settings(opts, catalog, game) {
		const preset = game.presets.find((p) => p.id === opts.preset);
		if (!preset) throw new Error(`burn_rate has no preset ${opts.preset}; it has ${game.presets.map((p) => p.id).join(', ')}`);
		const settings: Settings = { ...preset.settings };
		if (opts.model) {
			// `test` (or any one id) on every tier.
			for (const tier of TIERS) settings[`model_${tier}`] = opts.model;
		} else if (preset.settings.model_small !== 'test') {
			// The menu's tier ids when the server offers them; otherwise the game's default.
			const menu = new Set(catalog.gateway_models.filter((m) => m.available).map((m) => m.id));
			for (const tier of TIERS) if (menu.has(tier)) settings[`model_${tier}`] = tier;
		}
		settings.max_seats = Math.min(12, Math.max(Number(settings.max_seats ?? 8), opts.seats ?? 8));
		return settings;
	},

	async setup(ctx) {
		const n = Math.min(12, Math.max(4, ctx.opts.seats ?? 8));
		const cap = ctx.game.entry?.text?.max_bytes ?? 1024;
		const houses = new Map(ctx.game.house.map((h) => [h.id, h.label]));
		const extra = ctx.rng.fork('personas').shuffle(PERSONAS);
		const slots: ({ house: string } | Team)[] = [];
		for (let i = 0; i < n; i++) {
			const slot = ROSTER[i];
			if (slot && 'house' in slot) slots.push(slot);
			else if (slot) slots.push(TEAMS[slot.team]!);
			else {
				const persona = extra[i - ROSTER.length]!;
				slots.push({ persona, options: extraOptions(persona.risk) });
			}
		}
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
		ctx.notes.models = TIERS.map((t) => `${t}=${ctx.settings[`model_${t}`] ?? 'default'}`).join(', ');
	},

	puppets: (ctx): Puppet[] => [
		{
			// The organizer holds the clock once in the first quarter, as a technical timeout would,
			// and checks from its own document that nothing moved or was charged while it was held.
			// It also checks the ledger on every document it receives.
			name: 'organizer',
			role: 'admin' as const,
			async run(p) {
				const ledger = { samples: 0, bad: [] as string[], start: 0 };
				const opts = p.feed.options;
				opts.onMessage = (msg) => {
					if (msg.type !== 'doc') return;
					const l = (p.feed.doc?.admin as { ledger?: Record<string, number | boolean> } | null)?.ledger;
					if (!l || !('admin' in msg) || msg.admin === undefined) return;
					ledger.samples++;
					const parts = ['seats', 'escrow', 'thinking', 'desk', 'fees', 'house'].reduce((a, k) => a + Number(l[k]), 0);
					const total = Number(l.total);
					// Six figures each rounded to hundredths.
					if (l.conserved !== true || Math.abs(parts - total) > 0.06 || Math.abs(total - ledger.start) > 0.06) {
						if (ledger.bad.length < 5) ledger.bad.push(`at ${p.feed.doc?.clock_ms} ms: parts ${parts.toFixed(2)}, total ${total}, start ${ledger.start}, conserved ${l.conserved}`);
					}
				};
				await p.ctx.untilPhase(['running'], 120_000);
				const settings = (await p.ctx.admin()).settings;
				const seats = p.ctx.seats.length;
				ledger.start = seats * Number(settings.start_wallet ?? 10_000);
				const durationMs = Number(settings.duration_s ?? 480) * 1000;
				const stepMs = Number(settings.step_ms ?? 1000);
				const quick = durationMs <= 60_000;
				p.ctx.notes.ledger_watch = ledger as unknown as Json;
				// Pause about a fifth of the way in: well into play, before the first elimination.
				const pauseAt = Math.round(durationMs * 0.2);
				while (!p.ctx.done() && (p.feed.doc?.clock_ms ?? 0) < pauseAt) await p.ctx.sleep(100);
				if (p.ctx.done() || p.feed.match?.phase !== 'running') return;
				await p.ctx.api.action(p.ctx.matchId, 'pause');
				p.ctx.log.line('organizer paused the stage');
				// The step in progress when the pause landed may still publish; then nothing should.
				await p.ctx.sleep(Math.max(600, stepMs * 1.5));
				const held = sample(p.feed.doc);
				await p.ctx.sleep(quick ? 2000 : 4000);
				const before = sample(p.feed.doc);
				await p.ctx.api.action(p.ctx.matchId, 'resume');
				p.ctx.log.line('organizer resumed the stage');
				await p.ctx.sleep(stepMs * 3 + 500);
				const after = sample(p.feed.doc);
				p.ctx.notes.pause = { held, before_resume: before, after_resume: after } as unknown as Json;
				if (quick && !p.ctx.done()) {
					// quick_test only: bring the next level forward, which the timed presets leave alone so
					// their tuning holds.
					p.ctx.notes.advance_level = await p.act({ type: 'advance_level' });
					p.ctx.log.line(`organizer advanced the level: ${JSON.stringify(p.ctx.notes.advance_level)}`);
				}
			}
		}
	],

	moment(event, ctx) {
		if (event.kind === 'phase') {
			if (event.phase === 'paused') return 'paused';
			if (event.phase === 'running') return 'stage-start';
			return null;
		}
		const msg = event.msg as { type: string; events?: { kind: string; seat_id?: string | null; data?: Record<string, unknown> }[] };
		if (msg.type !== 'doc' || !msg.events?.length) return null;
		for (const e of msg.events) {
			if (e.kind === 'level_up') return 'first-level-up';
			if (e.kind === 'big_think') return 'first-big-think';
			if (e.kind === 'big_think_verdict') return e.data?.verdict === 'paid_off' ? 'big-think-paid-off' : 'first-verdict';
			if (e.kind === 'news_landed' && e.data?.class === 'misleading') return 'misleading-news-landed';
			if (e.kind === 'eliminated') {
				const name = ctx.seats.find((s) => s.seat_id === e.seat_id)?.name ?? e.seat_id ?? 'seat';
				return `out-${name.toLowerCase().replace(/[^a-z0-9]+/g, '-')}`;
			}
		}
		return null;
	},

	stageTimeoutMs: (settings) => Number(settings.duration_s ?? 480) * 1000 + 180_000,
	// The poster in the second half, when the wallets have spread and seats start going out.
	posterDelayMs: (settings) => Math.round(Number(settings.duration_s ?? 480) * 1000 * 0.65),

	headline(final) {
		const result = final.module_results[0];
		const name = (id: string | null | undefined) => final.seats.find((s) => s.id === id)?.name ?? id ?? '?';
		const top = result?.rows.find((r) => r.rank === 1);
		if (!result || !top) return 'No winner';
		const out = result.rows.filter((r) => r.eliminated).length;
		return `${name(top.seat_id)}: ${top.headline}; ${out} of ${result.rows.length} out`;
	},

	async checks(ctx, final) {
		const out: CheckResult[] = [];
		const frames = gameFrames(ctx);
		const evs = events(frames);
		const of = (kind: string) => frames.filter((f) => f.kind === kind);
		const name = (id: unknown) => ctx.seats.find((s) => s.seat_id === id)?.name ?? String(id);
		const start = ctx.seats.length * settingValue(ctx, final, 'start_wallet', 10_000);
		const price = prices(ctx, final);
		const result = final.module_results[0];

		// 1. The ledger, at every step the record shows: each level change and the end. The
		// running sums of the record's own reservations, settlements and desk fees must equal the
		// ledger's escrow, thinking and desk at that point, and the parts must sum to the start.
		{
			let escrow = 0;
			let thinking = 0;
			let desk = 0;
			const bad: string[] = [];
			let points = 0;
			let endEscrowEmpty: unknown = null;
			for (const f of frames) {
				if (f.kind === 'burn_rate.reserve') escrow += cents(f.body.worst);
				else if (f.kind === 'burn_rate.settle') {
					escrow -= cents(f.body.charge) + cents(f.body.refund);
					thinking += cents(f.body.charge);
				} else if (f.kind === 'burn_rate.desk') {
					for (const v of Object.values((f.body.seats as Record<string, number>) ?? {})) desk += cents(v);
				} else if (f.kind === 'burn_rate.ledger') {
					if (f.body.voided) continue;
					points++;
					const l = f.body.ledger as Record<string, number | boolean>;
					const parts = ['seats', 'escrow', 'thinking', 'desk', 'fees', 'house'].reduce((a, k) => a + Number(l[k]), 0);
					const where = f.body.end ? `the end (${f.body.end})` : `level ${f.body.level}`;
					if (l.conserved !== true) bad.push(`${where}: conserved is false (${f.body.failure})`);
					if (Math.abs(parts - start) > 0.06 || Math.abs(Number(l.total) - start) > 0.06) bad.push(`${where}: parts sum to ${parts.toFixed(2)}, total ${l.total}, start ${start}`);
					if (cents(l.escrow) !== escrow) bad.push(`${where}: escrow ${l.escrow}, the record's reservations leave ${(escrow / 100).toFixed(2)}`);
					if (cents(l.thinking) !== thinking) bad.push(`${where}: thinking ${l.thinking}, the record's charges sum to ${(thinking / 100).toFixed(2)}`);
					if (cents(l.desk) !== desk) bad.push(`${where}: desk ${l.desk}, the record's desk fees sum to ${(desk / 100).toFixed(2)}`);
					if (f.body.end) endEscrowEmpty = f.body.escrow_empty;
				}
			}
			if (endEscrowEmpty !== true) bad.push(`escrow not empty at the end (${endEscrowEmpty})`);
			const watch = ctx.notes.ledger_watch as { samples: number; bad: string[] } | undefined;
			if (watch?.bad.length) bad.push(...watch.bad.map((b) => `live: ${b}`));
			out.push(check('ledger_conserved', points > 1 && bad.length === 0 && (watch?.samples ?? 0) > 0,
				`${points} ledger frames and ${watch?.samples ?? 0} live documents: wallets, escrow, thinking, desk, fees and house sum to ${start.toLocaleString('en')}; escrow, thinking and desk match the record's own charges; escrow empty at the end`,
				bad.slice(0, 4).join('; ') || `${points} ledger frames, ${watch?.samples ?? 0} live documents`));
		}

		// 2. Every reservation and charge recomputes from its bytes or tokens and the price in force.
		const reserves = new Map<string, Record<string, unknown>>();
		const settles = new Map<string, Record<string, unknown>>();
		{
			const bad: string[] = [];
			let level = 1;
			for (const f of frames) {
				if (f.kind === 'burn_rate.ledger' && typeof f.body.level === 'number') level = f.body.level;
				if (f.kind === 'burn_rate.reserve') {
					const r = f.body;
					reserves.set(String(r.call_id), r);
					const tier = r.tier as Tier;
					const mult = Number(r.mult);
					if (Number(r.level) !== level) bad.push(`${r.call_id}: level ${r.level} while level ${level} was in force`);
					if (mult !== 2 ** (Number(r.level) - 1)) bad.push(`${r.call_id}: multiplier ${mult} at level ${r.level}`);
					const worst = worstCents(mult, Number(r.prompt_bytes), Number(r.max_out), price[tier]);
					if (worst !== cents(r.worst)) bad.push(`${r.call_id}: reserved ${r.worst}, the formula gives ${(worst / 100).toFixed(2)}`);
					if (Number(r.worst) > Number(r.equity) + 0.005) bad.push(`${r.call_id}: reserved ${r.worst} with equity ${r.equity}`);
				}
				if (f.kind === 'burn_rate.settle') {
					const s = f.body;
					settles.set(String(s.call_id), s);
					const r = reserves.get(String(s.call_id));
					if (!r) {
						bad.push(`${s.call_id}: settled but never reserved`);
						continue;
					}
					const worst = cents(r.worst);
					const reported = Number(s.prompt_tokens) + Number(s.completion_tokens) > 0;
					const usage = reported ? usageCents(Number(r.mult), Number(s.prompt_tokens), Number(s.completion_tokens), price[r.tier as Tier]) : null;
					const raw = s.status === 'failed' ? 0 : s.status === 'late' ? (usage ?? worst) : (usage ?? 0);
					const charge = Math.max(0, Math.min(raw, worst));
					if (charge !== cents(s.charge)) bad.push(`${s.call_id} (${s.status}): charged ${s.charge}, the formula gives ${(charge / 100).toFixed(2)}`);
					if (cents(s.charge) + cents(s.refund) !== worst) bad.push(`${s.call_id}: charge ${s.charge} + refund ${s.refund} is not the reservation ${r.worst}`);
					if (Number(s.overrun) !== 0) bad.push(`${s.call_id}: overran its reservation by ${s.overrun}`);
				}
			}
			const unsettled = [...reserves.keys()].filter((id) => !settles.has(id));
			if (unsettled.length) bad.push(`${unsettled.length} calls never settled: ${unsettled.slice(0, 3).join(', ')}`);
			out.push(check('charges_recompute', reserves.size > 0 && bad.length === 0,
				`${reserves.size} reservations and ${settles.size} charges recompute from bytes, tokens, tier price and the level's multiplier; none overran`,
				bad.slice(0, 4).join('; ') || 'no calls in the record'));
		}

		// 3. Orders come only from an earlier `ok` call of the same seat, and nothing (order or
		// call) follows a seat's elimination.
		{
			const bad: string[] = [];
			const okBy = new Map<string, Set<string>>();
			const closedAt = new Map<string, number>();
			let orders = 0;
			for (const f of frames) {
				const seat = String(f.body.seat_id ?? '');
				if (f.kind === 'burn_rate.settle' && f.body.status === 'ok') {
					const r = reserves.get(String(f.body.call_id));
					if (r) (okBy.get(String(r.seat_id)) ?? okBy.set(String(r.seat_id), new Set()).get(String(r.seat_id))!).add(String(f.body.call_id));
				}
				if (f.kind === 'burn_rate.close') closedAt.set(seat, f.seq);
				if (f.kind === 'burn_rate.orders') {
					orders++;
					if (closedAt.has(seat)) bad.push(`${name(seat)} traded after its elimination (frame ${f.seq})`);
					if (!okBy.get(seat)?.has(String(f.body.call_id))) bad.push(`${name(seat)} traded on ${f.body.call_id}, not an earlier ok call of its own`);
				}
				if (f.kind === 'burn_rate.reserve' && closedAt.has(seat)) bad.push(`${name(seat)} started a call after its elimination (${f.body.call_id})`);
			}
			out.push(check('no_trade_after_out', orders > 0 && bad.length === 0,
				`${orders} order frames, each from an earlier ok call of the same seat; no order or call after an elimination`,
				bad.slice(0, 4).join('; ') || 'no orders in the record'));
		}

		// 4. Eliminations: at least one, in clock order, and the results rank them as they went out.
		const outs = evs.filter((e) => e.kind === 'eliminated');
		{
			const bad: string[] = [];
			for (let i = 1; i < outs.length; i++) if (outs[i]!.at_ms < outs[i - 1]!.at_ms) bad.push(`${name(outs[i]!.seat_id)} out at ${outs[i]!.at_ms} after ${name(outs[i - 1]!.seat_id)} at ${outs[i - 1]!.at_ms}`);
			const closes = of('burn_rate.close').map((f) => String(f.body.seat_id));
			if (closes.join() !== outs.map((e) => e.seat_id).join()) bad.push('the close frames and the elimination events disagree');
			const rows = result?.rows ?? [];
			const firstOut = rows.findIndex((r) => r.eliminated);
			if (firstOut >= 0 && rows.slice(firstOut).some((r) => !r.eliminated)) bad.push('a survivor ranks below an eliminated seat');
			const outRows = rows.filter((r) => r.eliminated);
			for (let i = 1; i < outRows.length; i++) {
				const a = Number((outRows[i - 1]!.detail as { out_at_ms: number }).out_at_ms);
				const b = Number((outRows[i]!.detail as { out_at_ms: number }).out_at_ms);
				if (b > a) bad.push(`${name(outRows[i]!.seat_id)} (out ${b}) ranks below ${name(outRows[i - 1]!.seat_id)} (out ${a})`);
			}
			if (outRows.length !== outs.length) bad.push(`${outs.length} elimination events, ${outRows.length} eliminated rows`);
			out.push(check('eliminations', outs.length > 0 && bad.length === 0,
				`${outs.length} out, in order: ${outs.map((e) => `${name(e.seat_id)} ${clock(e.at_ms)}`).join(', ')}`,
				outs.length === 0 ? 'nobody was eliminated' : bad.slice(0, 3).join('; ')));
		}

		// 5. A winner, the same one in the stage's end event, the results and the standings, and
		// the results in the final board's order.
		{
			const ended = evs.find((e) => e.kind === 'stage_ended');
			const winner = ended?.data.winner_seat_id;
			const top = result?.rows.find((r) => r.rank === 1)?.seat_id;
			const standing = final.standings.find((s) => s.rank === 1)?.seat_id;
			const board = ((ctx.feed.doc?.public as { board?: { seat_id: string; rank: number }[] } | null)?.board ?? []).slice().sort((a, b) => a.rank - b.rank).map((r) => r.seat_id);
			const rows = (result?.rows ?? []).map((r) => r.seat_id);
			const ok = !!winner && winner === top && top === standing && board.join() === rows.join();
			out.push(check('burn_winner', ok, `${name(winner)} wins (${ended?.data.end}); results, standings and the final board agree`,
				`end event ${name(winner)}, results ${name(top)}, standings ${name(standing)}; board ${board.map(name).join(' ')} vs results ${rows.map(name).join(' ')}`));
		}

		// 6. The Miser never calls and never trades.
		{
			const miser = final.seats.find((s) => s.kind === 'house' && ctx.seats.find((x) => x.seat_id === s.id)?.name === 'The Miser');
			if (miser) {
				const calls = of('burn_rate.reserve').filter((f) => f.body.seat_id === miser.id).length;
				const orders = of('burn_rate.orders').filter((f) => f.body.seat_id === miser.id).length;
				out.push(check('miser_idle', calls === 0 && orders === 0, 'The Miser made no call and no order', `The Miser made ${calls} calls and ${orders} orders`));
			}
		}

		// 7. The news schedule committed at the start opens to the same digest at the end.
		{
			const commit = of('burn_rate.news_commit')[0]?.body;
			const open = of('burn_rate.news_open')[0]?.body;
			let ok = false;
			let message = 'no commitment or opening in the record';
			if (commit && open) {
				const salt = Buffer.from(String(open.salt), 'hex');
				const digest = createHash('sha256').update(salt).update(canonicalSchedule(open.schedule)).digest('hex');
				ok = commit.commitment === open.commitment && digest === commit.commitment && (open.schedule as unknown[]).length === Number(commit.items);
				message = ok ? `${commit.items} scheduled items open to the committed digest` : `digest ${digest.slice(0, 12)}… against ${String(commit.commitment).slice(0, 12)}…`;
			}
			out.push(check('news_commitment', ok, message, message));
		}

		// 8. The pause held the clock, charged nothing and the clock ran again after the resume;
		// the record has no game frame between the pause and the resume.
		{
			const p = ctx.notes.pause as { held: Sample | null; before_resume: Sample | null; after_resume: Sample | null } | undefined;
			const phases = ctx.record.filter((f) => f.kind === 'phase_changed').map((f) => ({ seq: f.seq, body: f.body as { by?: string; to?: string } }));
			const paused = phases.find((f) => f.body.to === 'paused');
			const resumed = phases.find((f) => paused && f.seq > paused.seq && f.body.by === 'resume');
			const bad: string[] = [];
			if (!p?.held || !p.before_resume || !p.after_resume) bad.push('the organizer did not sample the pause');
			else {
				const { held, before_resume: b, after_resume: a } = p;
				if (held.clock_ms !== b.clock_ms) bad.push(`the clock moved while paused (${held.clock_ms} → ${b.clock_ms})`);
				if (held.stage_ends_in_ms !== b.stage_ends_in_ms) bad.push('the time left moved while paused');
				if (held.thinking !== b.thinking || held.desk !== b.desk) bad.push(`charges while paused: thinking ${held.thinking} → ${b.thinking}, desk ${held.desk} → ${b.desk}`);
				if (JSON.stringify(held.wallets) !== JSON.stringify(b.wallets)) bad.push('wallets changed while paused');
				if (!(a.clock_ms > b.clock_ms)) bad.push('the clock did not run after the resume');
			}
			if (!paused || !resumed) bad.push('the record lacks the pause or the resume');
			else {
				const inside = frames.filter((f) => f.seq > paused.seq && f.seq < resumed.seq && f.kind !== 'doc_event');
				if (inside.length) bad.push(`${inside.length} game frames while paused (${inside[0]!.kind})`);
			}
			out.push(check('pause_holds', bad.length === 0, `paused at ${clock(p?.held?.clock_ms ?? 0)} for a few seconds: clock, time left, wallets, thinking and desk held; the clock ran again after the resume`, bad.join('; ')));
		}

		// 9. Calls answered: on the test model every call is ok; on real models most are.
		{
			const by = (status: string) => [...settles.values()].filter((s) => s.status === status).length;
			const ok = by('ok');
			const total = settles.size;
			const allTest = TIERS.every((t) => String(final.settings[`model_${t}`]) === 'test');
			out.push(check('calls_answered', total > 0 && (allTest ? ok === total : ok >= total * 0.6),
				`${ok} of ${total} calls ok (${by('late')} late, ${by('invalid')} invalid, ${by('failed')} failed)`,
				`${ok} of ${total} calls ok (${by('late')} late, ${by('invalid')} invalid, ${by('failed')} failed)`));
		}

		// ---- Numbers for the summary (warnings, not failures) ----
		const perTier: Record<string, Json> = {};
		for (const tier of TIERS) {
			const calls = [...reserves.values()].filter((r) => r.tier === tier);
			const statuses: Record<string, number> = {};
			for (const r of calls) {
				const s = settles.get(String(r.call_id));
				const status = String(s?.status ?? 'unsettled');
				statuses[status] = (statuses[status] ?? 0) + 1;
			}
			const lat = evs.filter((e) => e.kind === 'decision' && e.data.tier === tier).map((e) => Number(e.data.latency_ms)).sort((a, b) => a - b);
			perTier[tier] = { model: String(final.settings[`model_${tier}`]), calls: calls.length, ...statuses, credits: Math.round([...calls].reduce((a, r) => a + Number(settles.get(String(r.call_id))?.charge ?? 0), 0)), ok_latency_p50_ms: lat.length ? lat[Math.floor(lat.length / 2)]! : null };
		}
		ctx.notes.tiers = perTier;
		ctx.notes.eliminations = outs.map((e) => ({ seat: name(e.seat_id), at: clock(e.at_ms), level: Number(e.data.level) }));
		const bigs = evs.filter((e) => e.kind === 'big_think');
		const verdicts = evs.filter((e) => e.kind === 'big_think_verdict');
		ctx.notes.big_thinks = { started: bigs.length, verdicts: verdicts.length, paid_off: verdicts.filter((e) => e.data.verdict === 'paid_off').length };
		ctx.notes.lead = leadChanges(ctx);
		const summary = (result?.summary ?? {}) as { reads?: Record<string, Record<Tier, { right: number; total: number }>>; end?: string };
		ctx.notes.reads = (summary.reads ?? {}) as unknown as Json;
		ctx.notes.end = summary.end ?? null;
		ctx.notes.final = (result?.rows ?? []).map((r) => ({ rank: r.rank, seat: name(r.seat_id), headline: r.headline })) as unknown as Json;
		const warnings: string[] = [];
		if (!bigs.length) warnings.push('no big think');
		const hard = ['hedged', 'misleading', 'numeric'];
		const rate = (tier: Tier) => {
			const t = hard.reduce((a, c) => ({ right: a.right + (summary.reads?.[c]?.[tier]?.right ?? 0), total: a.total + (summary.reads?.[c]?.[tier]?.total ?? 0) }), { right: 0, total: 0 });
			return t.total ? t.right / t.total : null;
		};
		const small = rate('small');
		const large = rate('large');
		if (small !== null && large !== null && large <= small) warnings.push(`large read the hard classes no better than small (${(large * 100).toFixed(0)}% vs ${(small * 100).toFixed(0)}%)`);
		ctx.notes.warnings = warnings;
		for (const w of warnings) ctx.log.warn(w);
		return out;
	}
};

/** How often the lead changed, from the wallet series on the public feed (a point every 2 s).
 *  `held` counts only a new leader that stayed in front for 10 s or more, which is what a
 *  viewer notices. */
function leadChanges(ctx: Ctx): Json {
	const points = new Map<number, Map<string, number>>();
	for (const k of ctx.feed.kept) {
		const msg = k.msg as { type: string; append?: Record<string, [number, number][]> };
		if (msg.type !== 'doc' || !msg.append) continue;
		for (const [series, rows] of Object.entries(msg.append)) {
			if (!series.startsWith('wallet:')) continue;
			const seat = series.slice('wallet:'.length);
			for (const [t, w] of rows) (points.get(t) ?? points.set(t, new Map()).get(t)!).set(seat, w);
		}
	}
	const times = [...points.keys()].sort((a, b) => a - b);
	let leader: string | null = null;
	let changes = 0;
	const runs: { seat: string; from: number }[] = [];
	for (const t of times) {
		const row = [...points.get(t)!.entries()].sort((a, b) => b[1] - a[1]);
		const top = row[0]?.[0] ?? null;
		if (top && top !== leader) {
			if (leader !== null) changes++;
			leader = top;
			runs.push({ seat: top, from: t });
		}
	}
	let held = 0;
	let current: string | null = null;
	for (let i = 0; i < runs.length; i++) {
		const until = runs[i + 1]?.from ?? times.at(-1) ?? 0;
		if (until - runs[i]!.from < 10_000) continue;
		if (current !== null && runs[i]!.seat !== current) held++;
		current = runs[i]!.seat;
	}
	const name = (id: string) => ctx.seats.find((s) => s.seat_id === id)?.name ?? id;
	return { changes, held, leaders: [...new Set(runs.map((r) => name(r.seat)))] };
}
