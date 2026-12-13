// The Desk (docs/games/the-desk.md): four desks share one simulated exchange of twelve markets,
// hire stock agents (makers, trend agents, pair arbs, scouts), fund them and pay their wages
// while the exchange changes on a committed schedule. Eight seats play two semi-finals and a
// final; the richest desk at the bell wins each table.
//
// The seats: the six house desk heads the organizer adds, a team whose brief asks for pairs and
// makers at the fast pace, and Console, a team whose person takes the desk in its semi-final.
// The person hires a maker, a trend agent and a scout once the markets show their character,
// sends five orders that must each be refused with the error it expects, recalls an agent when
// its scout warns of a change where it works, stops holding the desk at 60 s so the house takes
// it back, and takes it again at 100 s. If Console reaches the final it plays it the same way
// without the mistakes. The organizer posts a ruling and pauses 4 s in Console's semi-final while
// the person holds the desk: the clock, every desk's wages and worth must hold.
//
// The checks recompute from the record rather than taking the game's word: the ledger's sums,
// every order's fee, every agent's wages from its own frames, positions replayed from the fills,
// every worth at the bell from cash, positions and marks, the schedule from its commitment, the
// advancing seats from the worths, and who held each desk when a console order applied.

import { createHash } from 'node:crypto';
import { ApiFailure } from '../api.ts';
import type { Json, MatchAdminView, Settings } from '../contract.ts';
import type { CheckResult, Ctx, Puppet, PuppetCtx, Scenario } from '../scenario.ts';

/** The house desk heads, by the ids the game offers. */
const HOUSES = ['steady', 'chaser', 'spymaster', 'quant', 'penny', 'swarm'];

const TEAM = { name: 'Pair Shop', brief: 'Only pairs and makers; pull everything before a halt.', pace: 'fast' };
const CONSOLE = { name: 'Console', brief: 'Makers on calm markets, a trend agent on the clearest mover, a scout where the money works. Act on every warning.', pace: 'normal' };

const FOLLOWERS = new Set(['GAS', 'TIN']);
const PAIRS: Record<string, [string, string]> = { 'OIL/GAS': ['OIL', 'GAS'], 'CUP/TIN': ['CUP', 'TIN'] };

// ---- The live document, as far as the harness reads it ------------------------------------------

interface AgentView {
	agent_id: string;
	role: string;
	target: string;
	status: string;
	capital: number;
	equity: number;
	pnl: number;
	wages_paid: number;
}

interface DeskView {
	desk: string;
	seat_id: string | null;
	name: string;
	control: 'house' | 'console';
	worth: number;
	treasury: number;
	wages_paid: number;
	fees_paid: number;
	agents: AgentView[];
}

interface MarketView {
	sym: string;
	sector: string;
	book: string;
	pair: string | null;
	status: string;
	look: string;
	change_5m: number;
	vol_60s: number;
	agents: { agent_id: string; desk: string; role: string }[];
}

interface Pub {
	clock: { phase: string; ends_in_ms: number | null; stage_ends_in_ms: number | null };
	stage: { n: number; kind: string; table: string };
	desks: DeskView[];
	markets: MarketView[];
}

interface Mine {
	desk: string | null;
	control: string;
	scout_reports: { id: number; kind: string; target: string; lands_at_ms: number; detail: Json }[];
}

const pubOf = (doc: { public: Json } | null | undefined) => (doc?.public ?? null) as Pub | null;
const mineOf = (doc: { mine: Json | null } | null | undefined) => (doc?.mine ?? null) as Mine | null;

function setting(ctx: Ctx, final: MatchAdminView | null, key: string, fallback: number): number {
	const v = (final?.settings as Settings | undefined)?.[key] ?? ctx.settings[key];
	return v === undefined || v === null ? fallback : Number(v);
}

/** Seconds of trading before a market's look means something (the game's `ready_s`). */
const readyMs = (tempo: number) => Math.max(60 / tempo, 20) * 1000;

/** The game's error name in a refused action: the host words it `409 conflict on <path>: treasury_short: …`;
 *  a refusal by the host itself (a paused match) has only the host's code. */
function errorName(error: unknown): string {
	if (!(error instanceof ApiFailure)) return String(error);
	const rest = error.message.slice(error.message.indexOf(`on ${error.path}: `) + error.path.length + 5);
	return /^([a-z_]+):/.exec(rest)?.[1] ?? error.code;
}

// ---- The person at the console ------------------------------------------------------------------

interface Tried {
	stage: number;
	what: string;
	expect: string;
	got: string;
}

interface ConsoleNotes {
	stages: { stage: number; table: string; desk: string; took_at_ms: number | null; retook_at_ms: number | null; hired: string[]; recalled_on_reports: string[] }[];
	mistakes: Tried[];
	refused: string[];
}

async function person(p: PuppetCtx): Promise<void> {
	const notes: ConsoleNotes = { stages: [], mistakes: [], refused: [] };
	p.ctx.notes.console = notes as unknown as Json;
	const tempo = Number(p.ctx.settings.tempo ?? 1);
	const setupMs = Number(p.ctx.settings.setup_s ?? 0) * 1000;
	const idleMs = Number(p.ctx.settings.console_idle_s ?? 30) * 1000;
	await p.ctx.untilPhase(['running'], 120_000);
	const doc = () => p.feed.doc;
	const clock = () => doc()?.clock_ms ?? 0;
	// Waits for a condition on the seat's own view, while the stage that began is still running.
	const until = async (stage: number, pred: () => boolean) => {
		while (!p.ctx.done()) {
			const m = p.feed.match;
			if (m && m.stage !== stage) return false;
			if (doc()?.stage === stage && pred()) return true;
			await p.ctx.sleep(100);
		}
		return false;
	};
	const send = async (stage: number, action: { type: string; [k: string]: Json }): Promise<{ ok: boolean; result: Json; error: string | null }> => {
		// A person waits out the organizer's pause rather than clicking into it.
		while (!p.ctx.done() && p.feed.match?.phase === 'paused') await p.ctx.sleep(100);
		try {
			return { ok: true, result: await p.act(action), error: null };
		} catch (error) {
			const name = errorName(error);
			if (notes.refused.length < 40) notes.refused.push(`stage ${stage + 1} ${action.type}: ${name}`);
			return { ok: false, result: null, error: name };
		}
	};

	for (let stage = 0; stage < 8 && !p.ctx.done(); stage++) {
		// The stage starts running: is Console at this table?
		const live = await until(stage, () => p.feed.match?.phase === 'running' && pubOf(doc()) !== null && mineOf(doc()) !== null);
		if (!live) {
			if (p.ctx.done()) return;
			continue;
		}
		const mine = mineOf(doc())!;
		if (!mine.desk) {
			// Not at this table: wait for the next stage.
			await until(stage, () => false);
			continue;
		}
		const semi = pubOf(doc())!.stage.kind === 'semi';
		const record = { stage, table: pubOf(doc())!.stage.table, desk: mine.desk, took_at_ms: null as number | null, retook_at_ms: null as number | null, hired: [] as string[], recalled_on_reports: [] as string[] };
		notes.stages.push(record);
		const holdUntil = semi ? 60_000 : Number.POSITIVE_INFINITY;
		const retakeAt = 100_000;
		let lastHold = 0;
		let away = false;
		const agents: { id: string; role: string; target: string }[] = [];
		const recalled = new Set<string>();

		// Keeps the desk while the person is there: a hold every 5 s, and the scout's reports
		// acted on. Between 60 s and 100 s of a semi the person is away and sends nothing.
		const tend = async () => {
			const now = clock();
			if (semi && now >= holdUntil && now < retakeAt) {
				away = true;
				return;
			}
			if (away && now >= retakeAt) {
				away = false;
				const r = await send(stage, { type: 'take_desk' });
				if (r.ok) record.retook_at_ms = clock();
				p.ctx.log.line(`console: takes the desk back at ${clock()} ms`);
			}
			if (now - lastHold >= 5_000) {
				lastHold = now;
				await send(stage, { type: 'hold_desk' });
			}
			// Every report still to land, each time round: an agent hired after the report came is
			// as much in the way as one hired before.
			for (const report of mineOf(doc())?.scout_reports ?? []) {
				if (report.lands_at_ms <= now || !['halt', 'vol_shift', 'trend_turn', 'decouple'].includes(report.kind)) continue;
				const legs = PAIRS[report.target] ?? [report.target];
				// Every working agent on the desk the change will hit, the house's hires included.
				const desk = pubOf(doc())?.desks.find((d) => d.desk === mine.desk);
				for (const a of desk?.agents ?? []) {
					if (a.role === 'scout' || a.status !== 'working' || recalled.has(a.agent_id)) continue;
					if (!(legs.includes(a.target) || a.target === report.target || (PAIRS[a.target] ?? []).some((l) => legs.includes(l)))) continue;
					const r = await send(stage, { type: 'recall', agent_id: a.agent_id, note: `Scout says ${report.kind} on ${report.target}; pulling ${a.agent_id}.` });
					if (r.ok) {
						recalled.add(a.agent_id);
						record.recalled_on_reports.push(`${a.agent_id} ${a.role} on ${a.target} before ${report.kind} ${report.target}`);
					}
				}
			}
		};
		const wait = async (pred: () => boolean) => {
			while (!p.ctx.done() && p.feed.match?.stage === stage && doc()?.stage === stage && !pred()) {
				if (p.feed.match?.phase === 'running') await tend();
				await p.ctx.sleep(200);
			}
			return !p.ctx.done() && p.feed.match?.stage === stage;
		};

		// 5 s into the stage the person sits down.
		if (!(await wait(() => clock() >= 5_000))) continue;
		const took = await send(stage, { type: 'take_desk' });
		if (took.ok) record.took_at_ms = clock();
		lastHold = clock();
		p.ctx.log.line(`console: takes desk ${mine.desk} in stage ${stage + 1} at ${clock()} ms`);

		// Once a look means something: a maker on the calmest uncrowded book, a trend agent on the
		// clearest mover, a scout on the trend's sector.
		if (!(await wait(() => clock() >= setupMs + readyMs(tempo)))) continue;
		const pick = () => {
			const warned = new Set((mineOf(doc())?.scout_reports ?? []).filter((r) => r.lands_at_ms > clock()).flatMap((r) => PAIRS[r.target] ?? [r.target]));
			const markets = (pubOf(doc())?.markets ?? []).filter((m) => m.status === 'trading' && !FOLLOWERS.has(m.sym) && !warned.has(m.sym));
			const makers = (m: MarketView) => m.agents.filter((a) => a.role === 'maker').length;
			const calm = markets.filter((m) => m.look === 'ranging').sort((a, b) => makers(a) - makers(b) || (a.book === 'thin' ? 0 : 1) - (b.book === 'thin' ? 0 : 1))[0];
			const mover = markets
				.filter((m) => m.look.startsWith('trending') && m.sym !== calm?.sym)
				.sort((a, b) => Math.abs(b.change_5m) / Math.max(b.vol_60s, 0.01) - Math.abs(a.change_5m) / Math.max(a.vol_60s, 0.01))[0];
			return { calm: calm as MarketView | undefined, mover: mover as MarketView | undefined, any: markets };
		};
		// Up to 10 s more for a clear mover.
		const waitedFrom = clock();
		await wait(() => !!pick().mover || clock() - waitedFrom > 10_000);
		let { calm, mover, any } = pick();
		calm ??= any.find((m) => m.sym !== mover?.sym);
		const hire = async (role: string, target: string, capital: number) => {
			const r = await send(stage, { type: 'hire', role, target, capital, note: `A ${role} on ${target}.` });
			if (r.ok) {
				const id = String((r.result as { agent_id?: string })?.agent_id ?? '');
				agents.push({ id, role, target });
				record.hired.push(`${id} ${role} ${target} ${capital}`);
				return id;
			}
			return null;
		};
		const makerId = calm ? await hire('maker', calm.sym, 30_000) : null;
		const second = mover ?? any.find((m) => m.sym !== calm?.sym && m.look !== 'volatile');
		if (second) await hire(mover ? 'trend' : 'maker', second.sym, 35_000);
		const scouted = (mover ?? calm)?.sector;
		// The house may have hired a scout in setup; the person keeps it rather than hiring a second.
		const scoutNow = () => pubOf(doc())?.desks.find((d) => d.desk === mine.desk)?.agents.find((a) => a.role === 'scout' && a.status === 'working')?.agent_id ?? null;
		const scoutId = scoutNow() ?? (scouted ? await hire('scout', scouted, 0) : null);

		if (semi) {
			// Five orders that must each be refused, with the error each expects.
			const mistake = async (what: string, expect: string, action: { type: string; [k: string]: Json }) => {
				const r = await send(stage, action);
				const got = r.ok ? 'ok' : r.error!;
				notes.mistakes.push({ stage, what, expect, got });
				p.ctx.log.line(`console: ${what}: expected ${expect}, got ${got}`);
			};
			const spare = any.find((m) => !agents.some((a) => a.target === m.sym) && m.look !== 'halted')?.sym ?? 'NET';
			await mistake('a hire it cannot afford', 'treasury_short', { type: 'hire', role: 'trend', target: spare, capital: 40_000 });
			if (makerId) await mistake('a withdrawal larger than the maker can free', 'insufficient_free', { type: 'withdraw', agent_id: makerId, amount: 90_000 });
			await mistake('a recall of an agent it never hired', 'unknown_agent', { type: 'recall', agent_id: `${mine.desk}99` });
			await mistake('a maker on a pair', 'bad_target', { type: 'hire', role: 'maker', target: 'OIL/GAS', capital: 5_000 });
			if (scoutId) await mistake('money for the scout', 'scout', { type: 'fund', agent_id: scoutId, amount: 1_000 });
		}
		// The rest of the stage: holds, the 60 s to 100 s away, the scout's reports.
		await wait(() => p.feed.match?.phase !== 'running' && p.feed.match?.phase !== 'paused');
		p.ctx.log.line(`console: stage ${stage + 1} over (idle after ${idleMs / 1000} s hands the desk back)`);
	}
}

// ---- The organizer ------------------------------------------------------------------------------

interface PauseSample {
	clock_ms: number;
	phase: string | null;
	worths: number[];
	wages: number[];
	controls: string[];
	ledger_wages: number | null;
}

function pauseSample(doc: { clock_ms: number; public: Json; admin: Json | null } | null, match: { phase: string } | null): PauseSample | null {
	const pub = pubOf(doc);
	if (!doc || !pub) return null;
	const ledger = (doc.admin as { ledger?: { wages?: number } } | null)?.ledger;
	return {
		clock_ms: doc.clock_ms,
		phase: match?.phase ?? null,
		worths: pub.desks.map((d) => d.worth),
		wages: pub.desks.map((d) => d.wages_paid),
		controls: pub.desks.map((d) => d.control),
		ledger_wages: ledger?.wages ?? null
	};
}

async function organizer(p: PuppetCtx): Promise<void> {
	await p.ctx.untilPhase(['running'], 120_000);
	const consoleSeat = p.ctx.seats.find((s) => s.name === CONSOLE.name)?.seat_id ?? null;
	while (!p.ctx.done() && !pubOf(p.feed.doc)?.desks?.length) await p.ctx.sleep(200);
	if (p.ctx.done()) return;
	p.ctx.notes.ruling = await p.act({ type: 'ruling', text: 'Welcome to the floor. Every change is committed before the bell; the schedule opens at the end.' });
	// The pause: in Console's semi-final, while the person holds its desk.
	const setupMs = Number(p.ctx.settings.setup_s ?? 0) * 1000;
	for (const stage of [0, 1]) {
		while (!p.ctx.done() && !(p.feed.doc?.stage === stage && pubOf(p.feed.doc)?.desks?.length && p.feed.match?.stage === stage)) await p.ctx.sleep(200);
		if (p.ctx.done()) return;
		const pub = pubOf(p.feed.doc)!;
		const desk = pub.desks.findIndex((d) => d.seat_id === consoleSeat);
		if (desk < 0) continue;
		// After the person's deliberate mistakes, so the pause catches it holding a working desk.
		const ready = () => {
			const d = pubOf(p.feed.doc)?.desks[desk];
			const tried = ((p.ctx.notes.console as unknown as ConsoleNotes | undefined)?.mistakes ?? []).length;
			return (p.feed.doc?.clock_ms ?? 0) >= setupMs + 25_000 && (tried >= 5 || (p.feed.doc?.clock_ms ?? 0) >= 52_000) && d?.control === 'console' && p.feed.match?.phase === 'running';
		};
		const deadline = Date.now() + 120_000;
		while (!p.ctx.done() && !ready() && Date.now() < deadline && p.feed.match?.stage === stage) await p.ctx.sleep(100);
		if (!ready()) {
			p.ctx.notes.pause = { error: 'the console never held its desk after its mistakes' } as unknown as Json;
			return;
		}
		const before = pauseSample(p.feed.doc, p.feed.match);
		await p.ctx.api.action(p.ctx.matchId, 'pause');
		p.ctx.log.line(`organizer paused stage ${stage + 1} at ${before?.clock_ms} ms with the console holding desk ${pub.desks[desk]!.desk}`);
		// A publish already under way may land; after that nothing may move.
		await p.ctx.sleep(1500);
		const held = pauseSample(p.feed.doc, p.feed.match);
		await p.ctx.sleep(2500);
		const beforeResume = pauseSample(p.feed.doc, p.feed.match);
		await p.ctx.api.action(p.ctx.matchId, 'resume');
		p.ctx.log.line('organizer resumed the stage');
		await p.ctx.sleep(3000);
		const after = pauseSample(p.feed.doc, p.feed.match);
		p.ctx.notes.pause = { stage, desk, at: before, held, before_resume: beforeResume, after_resume: after } as unknown as Json;
		return;
	}
}

// ---- The scenario -------------------------------------------------------------------------------

export const scenario: Scenario = {
	game: 'the_desk',
	presets: ['demo', 'show', 'quick_test'],
	defaultSeats: 8,
	defaultCrowd: 6,

	settings(opts, catalog, game) {
		const preset = game.presets.find((p) => p.id === opts.preset);
		if (!preset) throw new Error(`the_desk has no preset ${opts.preset}; it has ${game.presets.map((p) => p.id).join(', ')}`);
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
		const n = Math.min(8, Math.max(2, ctx.opts.seats ?? 8));
		for (const team of [CONSOLE, TEAM].slice(0, n)) {
			const seat = await ctx.api.join(ctx.joinCode!, team.name);
			const entry = await ctx.api.putMyModuleEntry(seat.token, { kind: 'module', text: team.brief, options: { pace: team.pace, temperature: 0.5 } });
			ctx.seats.push({ seat_id: seat.seat_id, name: team.name, token: seat.token, persona: null, how: 'joined', entries: [{ stage: 0, summary: entry.summary, text: team.brief, source: 'fixed', note: entry.check.status }] });
			ctx.log.line(`${team.name}: ${entry.summary} (${entry.check.status})`);
		}
		const labels = new Map(ctx.game.house.map((h) => [h.id, h.label]));
		for (const id of HOUSES.slice(0, Math.max(0, n - 2))) {
			const label = labels.get(id) ?? id;
			const before = new Set((await ctx.admin()).seats.map((s) => s.id));
			const view = await ctx.api.addSeat(ctx.matchId, { name: label, kind: 'house', house_id: id });
			const seat = view.seats.find((s) => !before.has(s.id))!;
			ctx.seats.push({ seat_id: seat.id, name: label, token: null, persona: null, how: 'house', entries: [{ stage: 0, summary: `House: ${label}`, text: null, source: 'house', note: null }] });
		}
		ctx.notes.model = String(ctx.settings.model ?? 'default');
	},

	puppets: (): Puppet[] => [
		{ name: 'console', role: 'seat', seatIndex: 0, run: person },
		{ name: 'organizer', role: 'admin', run: organizer }
	],

	moment(event) {
		if (event.kind === 'phase') return event.phase === 'paused' ? 'paused' : null;
		const msg = event.msg as { type: string; events?: { kind: string; data?: Record<string, any> }[] };
		if (msg.type !== 'doc' || !msg.events?.length) return null;
		// The rarer moment wins when one message carries several; each name is shot once.
		const has = (kind: string, pred: (e: { data?: Record<string, any> }) => boolean = () => true) => msg.events!.some((e) => e.kind === kind && pred(e));
		if (has('stage_ended')) return 'results';
		if (has('blown_out')) return 'blow-out';
		if (has('desk_empty')) return 'empty-desk';
		if (has('control', (e) => e.data?.control === 'console')) return 'takeover';
		if (has('resumed')) return 'gap';
		if (has('announced', (e) => e.data?.kind === 'halt')) return 'halt-announced';
		if (has('hired')) return 'first-hire';
		if (has('stage_started')) return 'empty-desks';
		return null;
	},

	stageTimeoutMs: (settings) => (Number(settings.setup_s ?? 30) + Math.max(Number(settings.semi_s ?? 1200), Number(settings.final_s ?? 1200))) * 1000 + 180_000,
	posterDelayMs: (settings) => Math.round((Number(settings.setup_s ?? 30) + Number(settings.semi_s ?? 1200) * 0.6) * 1000),

	headline(final) {
		const name = (id: string | null | undefined) => final.seats.find((s) => s.id === id)?.name ?? id ?? '?';
		const last = final.module_results.at(-1);
		const top = last?.rows.find((r) => r.rank === 1);
		if (!last || !top) return 'No winner';
		return `${name(top.seat_id)}: ${top.headline}`;
	},

	async checks(ctx, final) {
		return deskChecks(ctx, final, await rawRecord(ctx));
	}
};

// ---- Reading the record -------------------------------------------------------------------------

interface Frame {
	seq: number;
	kind: string;
	body: Record<string, any>;
}

/** The game's frames (`desk.*`, document events) in record order. */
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

/** Splits the game's frames into stages at each `desk.tables`. */
function byStage(frames: Frame[]): Frame[][] {
	const out: Frame[][] = [];
	for (const f of frames) {
		if (f.kind === 'desk.tables') out.push([]);
		out.at(-1)?.push(f);
	}
	return out;
}

/** The raw record text, for the schedule's commitment: its seeds are 64-bit integers that a
 *  JavaScript number cannot hold, so the opening is hashed from the text as written. */
async function rawRecord(ctx: Ctx): Promise<string | null> {
	try {
		return await ctx.api.record(ctx.matchId);
	} catch {
		return null;
	}
}

type Raw = { num: string } | string | boolean | null | Raw[] | { obj: [string, Raw][] };

/** A JSON parser that keeps every number as the text it was written as. */
function parseRaw(text: string): Raw {
	let i = 0;
	const ws = () => {
		while (/\s/.test(text[i] ?? '')) i++;
	};
	const value = (): Raw => {
		ws();
		const c = text[i];
		if (c === '{') {
			i++;
			const obj: [string, Raw][] = [];
			ws();
			if (text[i] === '}') {
				i++;
				return { obj };
			}
			while (true) {
				ws();
				const key = value() as string;
				ws();
				i++; // ':'
				obj.push([key, value()]);
				ws();
				if (text[i++] === '}') return { obj };
			}
		}
		if (c === '[') {
			i++;
			const arr: Raw[] = [];
			ws();
			if (text[i] === ']') {
				i++;
				return arr;
			}
			while (true) {
				arr.push(value());
				ws();
				if (text[i++] === ']') return arr;
			}
		}
		if (c === '"') {
			let j = i + 1;
			while (text[j] !== '"') j += text[j] === '\\' ? 2 : 1;
			const s = JSON.parse(text.slice(i, j + 1)) as string;
			i = j + 1;
			return s;
		}
		if (text.startsWith('true', i)) return (i += 4), true;
		if (text.startsWith('false', i)) return (i += 5), false;
		if (text.startsWith('null', i)) return (i += 4), null;
		const m = /^-?\d+(\.\d+)?([eE][+-]?\d+)?/.exec(text.slice(i))!;
		i += m[0].length;
		return { num: m[0] };
	};
	return value();
}

/** The kit's canonical JSON (keys sorted at every depth, no whitespace) of a raw value. */
function canonicalRaw(v: Raw): string {
	if (v === null) return 'null';
	if (typeof v === 'boolean') return String(v);
	if (typeof v === 'string') return JSON.stringify(v);
	if (Array.isArray(v)) return `[${v.map(canonicalRaw).join(',')}]`;
	if ('num' in v) return v.num;
	return `{${[...v.obj].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)).map(([k, x]) => `${JSON.stringify(k)}:${canonicalRaw(x)}`).join(',')}}`;
}

function rawField(v: Raw, key: string): Raw | undefined {
	return v && typeof v === 'object' && !Array.isArray(v) && 'obj' in v ? v.obj.find(([k]) => k === key)?.[1] : undefined;
}

const pass = (name: string, message: string): CheckResult => ({ name, status: 'pass', message });
const fail = (name: string, message: string): CheckResult => ({ name, status: 'fail', message });
const check = (name: string, ok: boolean, good: string, bad: string): CheckResult => (ok ? pass(name, good) : fail(name, bad));
const close = (a: number, b: number, tol = 0.011) => Math.abs(a - b) <= tol;

// ---- The checks ---------------------------------------------------------------------------------

function deskChecks(ctx: Ctx, final: MatchAdminView, raw: string | null): CheckResult[] {
	const out: CheckResult[] = [];
	const stages = byStage(gameFrames(ctx));
	const start = setting(ctx, final, 'start_treasury', 100_000);
	const tempo = setting(ctx, final, 'tempo', 1);
	const fees: Record<string, number> = {};
	for (const op of ['hire', 'fund', 'withdraw', 'move', 'recall']) fees[op] = setting(ctx, final, `fee_${op}`, 0);
	const wages: Record<string, number> = {};
	for (const role of ['maker', 'trend', 'arb', 'scout']) wages[role] = setting(ctx, final, `wage_${role}`, 0);
	const name = (id: unknown) => ctx.seats.find((s) => s.seat_id === id)?.name ?? String(id);
	const of = (frames: Frame[], kind: string) => frames.filter((f) => f.kind === kind);

	out.push(check('stages', stages.length === final.stage_count && stages.length > 0, `${stages.length} stages in the record, each opened by desk.tables`, `${stages.length} stages in the record, the match has ${final.stage_count}`));

	// 1. The ledger: treasuries, agents, wages and order fees sum to four treasuries at every frame.
	{
		const bad: string[] = [];
		let n = 0;
		for (const [k, frames] of stages.entries()) {
			for (const f of of(frames, 'desk.ledger')) {
				n++;
				const b = f.body;
				const sum = Number(b.treasuries) + Number(b.agents) + Number(b.wages) + Number(b.order_fees);
				if (!close(sum, 4 * start) || !close(Number(b.total), 4 * start)) bad.push(`stage ${k + 1} seq ${f.seq}: ${sum} against ${4 * start}`);
			}
		}
		out.push(check('ledger_total', n > 0 && bad.length === 0, `${n} ledger frames each sum to ${4 * start} (treasuries + agents + wages + order fees)`, bad.slice(0, 3).join('; ') || 'no ledger frames'));
	}

	// 2. Exchange cash and positions: the frames' own flags, and every agent's positions replayed
	//    from its fills against what desk.result says it held at the bell.
	{
		const bad: string[] = [];
		let agents = 0;
		for (const [k, frames] of stages.entries()) {
			for (const f of of(frames, 'desk.ledger')) {
				if (f.body.exchange_cash_zero !== true || f.body.positions_net_zero !== true || f.body.mirrors !== true) bad.push(`stage ${k + 1} seq ${f.seq}: cash ${f.body.exchange_cash_zero}, positions ${f.body.positions_net_zero}, mirrors ${f.body.mirrors}`);
			}
			const held = new Map<string, number>();
			for (const f of of(frames, 'desk.fills')) {
				for (const [agent, market, side, , size] of f.body.rows as [string, string, string, number, number][]) {
					const key = `${agent} ${market}`;
					held.set(key, (held.get(key) ?? 0) + (side === 'buy' ? size : -size));
				}
			}
			const atBell = new Map<string, number>();
			for (const r of of(frames, 'desk.result')) {
				for (const a of r.body.agents as { agent_id: string; positions: { market: string; size: number }[] }[]) {
					agents++;
					for (const p of a.positions) atBell.set(`${a.agent_id} ${p.market}`, p.size);
				}
			}
			for (const key of new Set([...held.keys(), ...atBell.keys()])) {
				if (!close(held.get(key) ?? 0, atBell.get(key) ?? 0, 1e-6)) bad.push(`stage ${k + 1} ${key}: fills ${(held.get(key) ?? 0).toFixed(2)}, result ${(atBell.get(key) ?? 0).toFixed(2)}`);
			}
		}
		out.push(check('positions', agents > 0 && bad.length === 0, `exchange cash and positions net to zero at every ledger frame; ${agents} agents' positions at the bell replay from their fills`, bad.slice(0, 3).join('; ') || 'no agents'));
	}

	// 3. Fees: an accepted order paid its fee, a refused one nothing, and the stage's fees are
	//    what the ledger's order-fee account holds at the end.
	{
		const bad: string[] = [];
		let accepted = 0;
		let refused = 0;
		for (const [k, frames] of stages.entries()) {
			let sum = 0;
			for (const f of of(frames, 'desk.order')) {
				const b = f.body;
				const want = b.accepted ? fees[b.op] ?? NaN : 0;
				if (b.accepted) accepted++;
				else refused++;
				if (!close(Number(b.fee), want)) bad.push(`stage ${k + 1} ${b.desk} ${b.op} ${b.accepted ? 'accepted' : `refused (${b.reason})`}: fee ${b.fee}, expected ${want}`);
				sum += Number(b.fee);
			}
			const last = of(frames, 'desk.ledger').at(-1);
			if (last && !close(Number(last.body.order_fees), sum)) bad.push(`stage ${k + 1}: orders charged ${sum.toFixed(2)}, the ledger holds ${last.body.order_fees}`);
		}
		out.push(check('order_fees', accepted > 0 && bad.length === 0, `${accepted} accepted orders each paid its fee, ${refused} refused paid nothing, and each stage's fees match the ledger`, bad.slice(0, 3).join('; ') || 'no accepted orders'));
	}

	// 4. Wages: every agent's pay recomputes from its own frames: floor(wage × tempo × 100 ×
	//    active_ms / 60000) hundredths, active from pay_from_ms to pay_to_ms or the bell.
	{
		const bad: string[] = [];
		let n = 0;
		for (const [k, frames] of stages.entries()) {
			const lastAgent = new Map<string, Record<string, any>>();
			for (const f of of(frames, 'desk.agent')) lastAgent.set(f.body.agent_id, f.body);
			const lastPay = new Map<string, { at_ms: number; active_ms: number; paid: number }>();
			for (const f of of(frames, 'desk.wages')) for (const r of f.body.rows) lastPay.set(r.agent_id, { at_ms: Number(f.body.at_ms), active_ms: Number(r.active_ms), paid: Number(r.paid) });
			for (const [id, a] of lastAgent) {
				const pay = lastPay.get(id);
				if (!pay) {
					// Hired and gone before a minute passed and never paid: only a scout recalled in setup.
					if (a.status !== 'gone' || a.pay_to_ms === null || Number(a.pay_to_ms) > Number(a.pay_from_ms)) bad.push(`stage ${k + 1} ${id}: no wages frame`);
					continue;
				}
				n++;
				const until = a.pay_to_ms === null || a.pay_to_ms === undefined ? pay.at_ms : Math.min(Number(a.pay_to_ms), pay.at_ms);
				const active = Math.max(0, until - Number(a.pay_from_ms));
				const due = Math.floor((wages[a.role]! * tempo * 100 * active) / 60_000) / 100;
				if (active !== pay.active_ms) bad.push(`stage ${k + 1} ${id}: active ${pay.active_ms} ms, its frames say ${active}`);
				if (!close(due, pay.paid, 0.005)) bad.push(`stage ${k + 1} ${id} (${a.role}): paid ${pay.paid}, the formula gives ${due}`);
			}
		}
		out.push(check('wages', n > 0 && bad.length === 0, `${n} agents' wages recompute from their desk.agent frames`, bad.slice(0, 3).join('; ') || 'no agents paid'));
	}

	// 5. Fills: none after an agent is gone, and only closing ones once it is recalled or moving.
	{
		const bad: string[] = [];
		let rows = 0;
		for (const [k, frames] of stages.entries()) {
			const state = new Map<string, string>();
			for (const f of frames) {
				if (f.kind === 'desk.agent') state.set(f.body.agent_id, f.body.status);
				if (f.kind !== 'desk.fills') continue;
				for (const [agent, market, , , , , closing] of f.body.rows as [string, string, string, number, number, number, boolean][]) {
					rows++;
					const s = state.get(agent);
					if (s === 'gone') bad.push(`stage ${k + 1} ${agent} trades ${market} after it is gone`);
					else if ((s === 'closing' || s === 'moving') && !closing) bad.push(`stage ${k + 1} ${agent} trades ${market} without closing while ${s}`);
				}
			}
		}
		out.push(check('fills_after_gone', rows > 0 && bad.length === 0, `${rows} agent fills: none after an agent is gone, only closing fills while it closes or moves`, bad.slice(0, 3).join('; ') || 'no fills'));
	}

	// 6. Worth at the bell: treasury plus each agent still on the desk at cash and marked positions.
	{
		const bad: string[] = [];
		let n = 0;
		for (const [k, frames] of stages.entries()) {
			for (const r of of(frames, 'desk.result')) {
				n++;
				let worth = Number(r.body.treasury);
				for (const a of r.body.agents as { status: string; cash: number; positions: { size: number; mark: number }[] }[]) {
					if (a.status === 'gone') continue;
					worth += a.cash + a.positions.reduce((s, p) => s + p.size * p.mark, 0);
				}
				if (!close(worth, Number(r.body.worth), 0.02)) bad.push(`stage ${k + 1} desk ${r.body.desk}: ${worth.toFixed(2)} recomputed, ${r.body.worth} recorded`);
			}
		}
		out.push(check('worth', n > 0 && bad.length === 0, `${n} desks' worth at the bell recomputes from treasury, cash, positions and marks`, bad.slice(0, 3).join('; ') || 'no results'));
	}

	// 7. The schedule: each opening hashes to its commitment, and every change that landed is in it.
	{
		const bad: string[] = [];
		const opens = raw?.split('\n').filter((l) => l.includes('"desk.schedule_open"')) ?? [];
		for (const [k, frames] of stages.entries()) {
			const committed = of(frames, 'desk.schedule_commit')[0]?.body.commitment;
			const opened = of(frames, 'desk.schedule_open')[0];
			if (!committed || !opened) {
				bad.push(`stage ${k + 1}: commit ${!!committed}, open ${!!opened}`);
				continue;
			}
			const line = opens.find((l) => l.includes(`"commitment":"${committed}"`));
			if (!line) bad.push(`stage ${k + 1}: no raw opening for ${String(committed).slice(0, 12)}…`);
			else {
				const body = rawField(rawField(parseRaw(line)!, 'body')!, 'body')!;
				const value = rawField(body, 'value')!;
				const salt = String(rawField(body, 'salt'));
				const digest = createHash('sha256').update(Buffer.from(salt, 'hex')).update(canonicalRaw(value)).digest('hex');
				if (digest !== committed) bad.push(`stage ${k + 1}: opens to ${digest.slice(0, 12)}…, committed ${String(committed).slice(0, 12)}…`);
			}
			const changes = (opened.body.value?.changes ?? []) as { id: number; kind: string; target: string; at_ms: number; detail: Json }[];
			for (const f of of(frames, 'desk.change')) {
				const c = changes.find((x) => x.id === f.body.id);
				if (!c || c.kind !== f.body.kind || c.target !== f.body.target || c.at_ms !== f.body.at_ms || JSON.stringify(c.detail) !== JSON.stringify(f.body.detail)) bad.push(`stage ${k + 1} change ${f.body.id} (${f.body.kind} ${f.body.target}) is not the committed one`);
			}
		}
		const landed = stages.reduce((n, s) => n + of(s, 'desk.change').length, 0);
		out.push(check('schedule', !!raw && bad.length === 0, `${stages.length} schedules open to their commitments (SHA-256 of salt and canonical value); ${landed} landed changes match them`, bad.slice(0, 3).join('; ') || 'no record text'));
	}

	// 8. Advancing: in each semi the top two seats by worth (fillers skipped) go through.
	{
		const bad: string[] = [];
		let semis = 0;
		for (const [k, frames] of stages.entries()) {
			const tables = of(frames, 'desk.tables')[0]?.body;
			const rows = of(frames, 'desk.result').map((f) => f.body);
			const seats = rows.filter((r) => r.seat_id).sort((a, b) => Number(b.worth) - Number(a.worth));
			if (tables?.kind === 'semi') {
				semis++;
				const want = new Set(seats.slice(0, 2).map((r) => r.seat_id));
				for (const r of rows) if (!!r.advance !== want.has(r.seat_id)) bad.push(`stage ${k + 1}: ${name(r.seat_id)} (${r.desk}, ${r.worth}) advance ${r.advance}`);
			} else {
				const top = seats[0]?.seat_id;
				const winner = final.standings.find((s) => s.rank === 1)?.seat_id;
				if (top !== winner) bad.push(`the final's richest seat is ${name(top)}, standings say ${name(winner)}`);
			}
		}
		out.push(check('advancing', bad.length === 0 && stages.length > 0, `${semis} semi(s): the top two seats by worth went through; the final's richest seat is the champion`, bad.slice(0, 3).join('; ')));
	}

	// 9. A console order applied only while its desk was the console's.
	{
		const bad: string[] = [];
		let n = 0;
		for (const [k, frames] of stages.entries()) {
			const control = new Map<string, string>();
			for (const f of frames) {
				if (f.kind === 'desk.control') control.set(f.body.desk, f.body.control);
				if (f.kind === 'desk.order' && f.body.by === 'console') {
					n++;
					if (control.get(f.body.desk) !== 'console') bad.push(`stage ${k + 1} ${f.body.desk} ${f.body.op} at ${f.body.at_ms} ms while ${control.get(f.body.desk) ?? 'house'}`);
				}
				if (f.kind === 'desk.order' && f.body.by === 'house' && control.get(f.body.desk) === 'console') bad.push(`stage ${k + 1} ${f.body.desk}: a house ${f.body.op} while the console held the desk`);
			}
		}
		out.push(check('console_control', n > 0 && bad.length === 0, `${n} console orders, each while desk.control said console; no house order while it did`, bad.slice(0, 3).join('; ') || 'no console orders'));
	}

	// 10. The person at the console: each deliberate mistake got its error, the desk changed hands
	//     as the script says, and the scout's reports were acted on.
	{
		const notes = ctx.notes.console as unknown as ConsoleNotes | undefined;
		const mistakes = notes?.mistakes ?? [];
		const wrong = mistakes.filter((m) => m.got !== m.expect);
		out.push(check('console_mistakes', mistakes.length >= 4 && wrong.length === 0, `${mistakes.length} deliberate mistakes, each refused with the error it expected (${mistakes.map((m) => m.expect).join(', ')})`, wrong.length ? wrong.map((m) => `${m.what}: expected ${m.expect}, got ${m.got}`).join('; ') : `only ${mistakes.length} mistakes sent`));
		const seat = ctx.seats.find((s) => s.name === CONSOLE.name)?.seat_id;
		const semi = notes?.stages.find((s) => s.stage < 2);
		const frames = semi ? stages[semi.stage] ?? [] : [];
		const desk = semi?.desk;
		const ctl = of(frames, 'desk.control').filter((f) => f.body.desk === desk).map((f) => `${f.body.control}@${Math.round(Number(f.body.at_ms) / 1000)}s(${f.body.cause})`);
		const take = of(frames, 'desk.control').find((f) => f.body.desk === desk && f.body.control === 'console');
		const idle = of(frames, 'desk.control').find((f) => f.body.desk === desk && f.body.control === 'house' && f.body.cause === 'idle');
		const retake = of(frames, 'desk.control').find((f) => f.body.desk === desk && f.body.control === 'console' && Number(f.body.at_ms) >= 99_000);
		const idleMs = setting(ctx, final, 'console_idle_s', 30) * 1000;
		const ok = !!take && Number(take.body.at_ms) <= 7_000 && !!idle && Number(idle.body.at_ms) >= 60_000 && Number(idle.body.at_ms) <= 60_000 + idleMs + 6_000 && !!retake && Number(retake.body.at_ms) <= 104_000 && idle.body.seat_id === seat;
		out.push(check('console_hands', ok, `desk ${desk}: ${ctl.join(' → ')}`, `desk ${desk ?? '?'}: ${ctl.join(' → ') || 'no control frames'}`));
	}

	// 11. The pause: the clock, every desk's wages and worth, and the person's hold on its desk.
	{
		const pause = ctx.notes.pause as unknown as { at: PauseSample | null; held: PauseSample | null; before_resume: PauseSample | null; after_resume: PauseSample | null; desk: number; error?: string } | undefined;
		if (!pause || pause.error || !pause.held || !pause.before_resume || !pause.after_resume) out.push(fail('pause', pause?.error ?? 'the organizer did not pause'));
		else {
			const { held, before_resume: br, after_resume: ar } = pause;
			const problems: string[] = [];
			if (held.phase !== 'paused' || br.phase !== 'paused') problems.push(`phase ${held.phase}/${br.phase}`);
			if (held.clock_ms !== br.clock_ms) problems.push(`clock moved ${held.clock_ms} → ${br.clock_ms}`);
			if (JSON.stringify(held.wages) !== JSON.stringify(br.wages)) problems.push(`wages moved ${held.wages} → ${br.wages}`);
			if (JSON.stringify(held.worths) !== JSON.stringify(br.worths)) problems.push(`worth moved ${held.worths} → ${br.worths}`);
			if (held.ledger_wages !== br.ledger_wages) problems.push(`ledger wages moved ${held.ledger_wages} → ${br.ledger_wages}`);
			if (br.controls[pause.desk] !== 'console' || ar.controls[pause.desk] !== 'console') problems.push(`the console's desk went ${br.controls[pause.desk]} / ${ar.controls[pause.desk]}`);
			if (!(ar.clock_ms > br.clock_ms)) problems.push('the clock did not run after the resume');
			out.push(check('pause', problems.length === 0, `paused at ${held.clock_ms} ms with the person holding desk ${'ABCD'[pause.desk]}: clock, wages (${br.wages.join(' / ')}) and worth held; the clock ran on after the resume`, problems.join('; ')));
		}
	}

	// 12. One ruling, as the organizer posted it.
	{
		const rulings = stages.flat().filter((f) => f.kind === 'doc_event' && f.body.event?.kind === 'ruling');
		out.push(check('ruling', rulings.length >= 1, `${rulings.length} ruling(s) in the record`, 'no ruling'));
	}

	// Numbers for the summary: per stage and desk, what the bell found.
	ctx.notes.stages = stages.map((frames, k) => ({
		stage: k + 1,
		kind: of(frames, 'desk.tables')[0]?.body.kind,
		changes: of(frames, 'desk.change').map((f) => `${f.body.kind} ${f.body.target}`),
		desks: of(frames, 'desk.result').map((r) => {
			const orders = of(frames, 'desk.order').filter((f) => f.body.desk === r.body.desk);
			const count = (op: string) => orders.filter((f) => f.body.op === op && f.body.accepted).length;
			const paid = of(frames, 'desk.wages').filter((f) => f.body.desk === r.body.desk);
			const lastPaid = new Map<string, number>();
			for (const f of paid) for (const row of f.body.rows) lastPaid.set(row.agent_id, Number(row.paid));
			return {
				desk: r.body.desk,
				seat: r.body.seat_id ? name(r.body.seat_id) : 'filler',
				worth: r.body.worth,
				rank: r.body.rank,
				wages: Math.round([...lastPaid.values()].reduce((a, b) => a + b, 0)),
				fees: orders.reduce((s, f) => s + Number(f.body.fee), 0),
				hires: count('hire'),
				recalls: count('recall'),
				moves: count('move'),
				refused: orders.filter((f) => !f.body.accepted).length,
				console_orders: orders.filter((f) => f.body.by === 'console').length
			};
		})
	})) as unknown as Json;
	return out;
}
