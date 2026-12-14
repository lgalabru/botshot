// Secret Ingredient (docs/games/secret-ingredient.md): a market nobody has seen is revealed with a
// dataset; teams train on their own machines and upload model files while tastings open a hidden
// validation stream slice by slice; at the buzzer each seat's latest passing upload is locked and
// the locked models trade one market for profit, with one pit stop each to retrain on what service
// has shown. Spectators back a kitchen. No language model is called.
//
// The field (section 11 of the page): four house kitchens the organizer seats, and six teams that
// join with the code. The script teams really train: they fetch the reveal's files from the
// match's media, run the training kit's chef.py and upload over HTTP with their seat tokens.
// `sprinter` uploads a straight line every 12 s on more and more rows; `slow_cook` searches tanh
// units and uploads three times, the last 5 s before the buzzer; `pitter` and `stayer` upload the
// same random-feature network, and at half of service `pitter` calls a pit stop, retrains on the
// tape with the kit's --tape and comes back, while `stayer` never stops, so every run says whether
// the stop paid; `burnt_toast` makes every mistake an upload can (a text file, a file over the cap,
// one too soon, one too slow, then the same passing file until the limit) and is disqualified;
// `no_show` never uploads and is dark. Twenty spectators back kitchens in several ways (one backs
// every kitchen with a model just before the buzzer, so a backer of the winner is always paid); a
// heckler sends bad actions on purpose and expects the game's errors.
//
// The organizer posts a ruling, pauses in training (the tasting clock and the upload gap must hold,
// and an upload sent while paused is refused) and in service (no step runs, a pit stop sent while
// paused is refused), disqualifies burnt_toast and makes four mistakes of its own.
//
// The checks recompute from the record and the published files rather than taking the game's word:
// every file's SHA-256, every tasting with chef.py on the opened slices, the lock, the stops and
// what ran, the fills, the ledgers, the crowd's pool and odds, the standings. Then two quick_test
// matches of the five house kitchens with one seed, one of them paused twice, must write the same
// upload, taste, lock, pit, fill and action frames and the same standings.
//
// The kit needs Python with numpy and onnx: BOTSHOT_SI_PYTHON names it (the kit's README says how
// to make one); without it, `python3` is tried, and the run stops at once, saying so, when neither
// has the packages.

import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { Api, ApiFailure } from '../api.ts';
import type { Json, MatchAdminView, Settings } from '../contract.ts';
import { Feed } from '../feed.ts';
import { verifyRecord } from '../record.ts';
import type { ActionBody, CheckResult, Ctx, Puppet, PuppetCtx, Scenario, SpectatorView } from '../scenario.ts';
import { REPO } from '../server.ts';
import { canonicalRaw, parseRaw } from './earnings_call.ts';

const KIT = join(REPO, 'apps/harness/kit/secret_ingredient/chef.py');

// ---- The field ----------------------------------------------------------------------------------

type TeamId = 'sprinter' | 'slow_cook' | 'pitter' | 'stayer' | 'burnt_toast' | 'no_show';

type Slot = { house: string; name: string } | { team: TeamId; name: string; note: string };

const BASE: Slot[] = [
	{ house: 'line_cook', name: 'Line cook' },
	{ house: 'forager', name: 'Forager' },
	{ house: 'old_recipe', name: "Last year's recipe" },
	{ house: 'sous_chef', name: 'Sous-chef' },
	{ team: 'sprinter', name: 'Sprinter', note: 'A straight line, refitted on more rows every twelve seconds' },
	{ team: 'slow_cook', name: 'Slow Cook', note: 'Tanh units chosen on held-out episodes; three uploads, the last at the bell' },
	{ team: 'pitter', name: 'Pitter', note: 'Random features, then a pit stop at half time' },
	{ team: 'stayer', name: 'Stayer', note: "The pitter's own model, and it never stops" },
	{ team: 'burnt_toast', name: 'Burnt Toast', note: 'We upload first and ask questions later' },
	{ team: 'no_show', name: 'No Show', note: 'Our model is still in the oven' }
];
/** Seats past the base ten: the taster, then more house kitchens. */
const EXTRA: Slot[] = [
	{ house: 'taster', name: 'Taster' },
	{ house: 'forager', name: 'Forager 2' }
];

function roster(n: number): Slot[] {
	const out = [...BASE, ...EXTRA];
	while (out.length < n) out.push({ house: 'line_cook', name: `Line cook ${out.length - 9}` });
	return out.slice(0, n);
}

/** The five house kitchens of the determinism matches. */
const HOUSE_FIVE = [
	['Line cook', 'line_cook'],
	['Forager', 'forager'],
	['Taster', 'taster'],
	["Last year's recipe", 'old_recipe'],
	['Sous-chef', 'sous_chef']
] as const;

// ---- The live document, as far as the harness reads it ------------------------------------------

interface SeatPub {
	seat_id: string;
	name: string;
	status: string;
	rank: number;
	uploads: number;
	current: { upload_id: number; val: number | null } | null;
	locked: { upload_id: number } | null;
	profit: number;
	stops_left: number;
}

interface Pub {
	clock: { phase: string; label: string; ends_in_ms: number | null; stage_ends_in_ms: number | null };
	tasting: { k: number; of: number; next_in_ms: number | null };
	seats: SeatPub[];
	market: { step: number; steps: number } | null;
	pit: { open: boolean };
	crowd: { open: boolean; pool: number; stakes: Record<string, number>; backers: number; odds?: Record<string, number | null> };
}

interface SeatMine {
	next_upload_in_ms: number;
	uploads_left: number;
}

interface SpectatorMine {
	spectator_id: string;
	name: string;
	balance: number;
	won: number;
	backing: { seat_id: string; stake: number }[];
}

type DocLike = { clock_ms: number; public: Json; mine: Json | null; admin: Json | null; series: Record<string, Json[]> } | null;
const pubOf = (doc: DocLike | undefined) => (doc?.public ?? null) as Pub | null;

// ---- Run state ------------------------------------------------------------------------------------

interface Rules {
	reveal: number;
	training: number;
	tasting: number;
	lock: number;
	step: number;
	steps: number;
	gap: number;
	maxUploads: number;
	maxBytes: number;
	pitOpen: number;
	pitClose: number;
	pitStops: number;
	startEquity: number;
	maxPosition: number;
	feeBps: number;
	crowdStart: number;
}

function rulesOf(settings: Settings): Rules {
	const n = (k: string, d: number) => {
		const v = settings[k];
		return v === undefined || v === null || v === '' ? d : Number(v);
	};
	const step = n('step_ms', 1000);
	return {
		reveal: n('reveal_s', 60) * 1000,
		training: n('training_s', 2400) * 1000,
		tasting: n('tasting_s', 60) * 1000,
		lock: n('lock_s', 20) * 1000,
		step,
		steps: Math.floor((n('service_s', 2100) * 1000) / step),
		gap: n('upload_gap_s', 30) * 1000,
		maxUploads: n('max_uploads', 40),
		maxBytes: n('max_model_bytes', 131072),
		pitOpen: n('pit_open', 0.2),
		pitClose: n('pit_close', 0.75),
		pitStops: n('pit_stops', 1),
		startEquity: n('start_equity', 10000),
		maxPosition: n('max_position', 400),
		feeBps: n('taker_fee_bps', 3),
		crowdStart: n('crowd_start', 1000)
	};
}

/** The pit window's first step and the first step past it, as the game rounds them. */
function pitWindow(r: Rules): [number, number] {
	const at = (share: number) => Math.max(1, Math.max(0, Math.ceil(share * r.steps - 1e-9)));
	return [at(r.pitOpen), at(r.pitClose)];
}

interface Attempt {
	who: string;
	what: string;
	expect: string;
	got: string;
}

interface State {
	rules: Rules;
	python: string;
	kitchen: string;
	seated: { seat_id: string; name: string; slot: Slot; token: string | null }[];
	attempts: Attempt[];
	/** What each script team sent, by upload result. */
	sent: { team: string; file: string; bytes: number; at_ms: number; result: string }[];
	spectatorNames: Map<string, string>;
	decided: Map<string, number>;
	wonSeen: Map<string, number>;
	oddsBad: string[];
	oddsSeen: number;
	pitter: { called_step: number | null; tape: string | null; retrain_ms: number | null; returned_at: number | null; stop_upload: string | null };
	trainMs: number[];
	/** Set by the organizer just before it disqualifies Burnt Toast. */
	toastDisqualified: boolean;
}

let state: State | null = null;
const st = () => state!;

const sha = (bytes: Uint8Array | string) => createHash('sha256').update(bytes).digest('hex');

/** The error name the game puts first in its message (`too_soon: …`), or the host's refusal. */
function errorName(error: unknown): string {
	if (error instanceof ApiFailure) {
		const named = /: ([a-z_]+):/.exec(error.message)?.[1];
		if (named) return named;
		return `${error.status} ${error.code}${/paused/i.test(error.message) ? ' paused' : ''}`;
	}
	return String(error);
}

function note(attempt: Attempt, ctx: Ctx) {
	st().attempts.push(attempt);
	const ok = attempt.got === attempt.expect || attempt.got.startsWith(attempt.expect);
	ctx.log.line(`${attempt.who}: ${attempt.what}: expected ${attempt.expect}, got ${attempt.got}${ok ? '' : '  <-- unexpected'}`);
}

// ---- The kitchen: chef.py -------------------------------------------------------------------------

async function findPython(): Promise<string> {
	const tried: string[] = [];
	for (const candidate of [process.env.BOTSHOT_SI_PYTHON, 'python3'].filter(Boolean) as string[]) {
		try {
			const p = Bun.spawn([candidate, '-c', 'import numpy, onnx'], { stdout: 'ignore', stderr: 'pipe' });
			if ((await p.exited) === 0) return candidate;
			tried.push(`${candidate}: ${(await new Response(p.stderr).text()).trim().split('\n').at(-1)}`);
		} catch (error) {
			tried.push(`${candidate}: ${(error as Error).message}`);
		}
	}
	throw new Error(
		`Secret Ingredient's script teams train with apps/harness/kit/secret_ingredient/chef.py, which needs Python with numpy and onnx. ` +
			`Make a virtual environment outside the repository as apps/harness/kit/secret_ingredient/README.md says and set BOTSHOT_SI_PYTHON to its python. Tried: ${tried.join('; ')}`
	);
}

async function chef(args: string[]): Promise<{ out: string; ms: number }> {
	const started = Date.now();
	const p = Bun.spawn([st().python, KIT, ...args], {
		env: { ...process.env, OPENBLAS_NUM_THREADS: '1', PYTHONDONTWRITEBYTECODE: '1' },
		stdout: 'pipe',
		stderr: 'pipe'
	});
	const [out, err, code] = await Promise.all([new Response(p.stdout).text(), new Response(p.stderr).text(), p.exited]);
	if (code !== 0) throw new Error(`chef.py ${args[0]} failed: ${err.trim().split('\n').slice(-3).join(' ')}`);
	const ms = Date.now() - started;
	if (args[0] === 'train') st().trainMs.push(ms);
	return { out, ms };
}

async function train(name: string, args: string[]): Promise<Uint8Array> {
	const out = join(st().kitchen, name);
	await chef(['train', ...args, '--out', out]);
	return new Uint8Array(readFileSync(out));
}

/** A model too slow for the check: four hundred MatMul and Tanh layers on the observation
 *  repeated two thousand times, every call far over a fifth of the deadline, in a few KiB. The
 *  target is the result times a millionth, not times zero, which the runner folds away with
 *  the whole chain. */
const SLOW_MODEL_PY = `
import sys
import numpy as np
from onnx import TensorProto, helper, numpy_helper
nodes, init = [], []
init.append(numpy_helper.from_array(np.array([2000, 24], dtype=np.int64), "rows"))
init.append(numpy_helper.from_array((np.eye(24) * 0.5).astype(np.float32), "w"))
init.append(numpy_helper.from_array(np.full((1, 1), 1e-6, dtype=np.float32), "zero"))
init.append(numpy_helper.from_array(np.array([[0.5]], dtype=np.float32), "urgency"))
nodes.append(helper.make_node("Expand", ["observation", "rows"], ["x0"]))
src = "x0"
for k in range(400):
    nodes.append(helper.make_node("MatMul", [src, "w"], [f"m{k}"]))
    nodes.append(helper.make_node("Tanh", [f"m{k}"], [f"x{k + 1}"]))
    src = f"x{k + 1}"
nodes.append(helper.make_node("ReduceMean", [src], ["mean"], keepdims=1))
nodes.append(helper.make_node("Reshape", ["mean", "one_by_one"], ["mean2"]))
init.append(numpy_helper.from_array(np.array([1, 1], dtype=np.int64), "one_by_one"))
nodes.append(helper.make_node("Mul", ["mean2", "zero"], ["target"]))
nodes.append(helper.make_node("Concat", ["target", "urgency"], ["action"], axis=1))
nodes.append(helper.make_node("Identity", ["state"], ["state_out"]))
port = lambda name, n: helper.make_tensor_value_info(name, TensorProto.FLOAT, [1, n])
graph = helper.make_graph(nodes, "slow", [port("observation", 24), port("state", 16)], [port("action", 2), port("state_out", 16)], init)
model = helper.make_model(graph, opset_imports=[helper.make_opsetid("", 13)], ir_version=7)
open(sys.argv[1], "wb").write(model.SerializeToString())
`;

async function slowModel(): Promise<Uint8Array> {
	const out = join(st().kitchen, 'slow.onnx');
	const p = Bun.spawn([st().python, '-c', SLOW_MODEL_PY, out], { env: { ...process.env, PYTHONDONTWRITEBYTECODE: '1' }, stdout: 'ignore', stderr: 'pipe' });
	if ((await p.exited) !== 0) throw new Error(`the slow model: ${await new Response(p.stderr).text()}`);
	return new Uint8Array(readFileSync(out));
}

/** A published media file, saved into the run's media folder once. */
async function media(ctx: Ctx, name: string): Promise<string> {
	const dir = join(ctx.dir, 'media');
	mkdirSync(dir, { recursive: true });
	const path = join(dir, name);
	if (existsSync(path)) return path;
	const response = await ctx.api.send(`/api/matches/${encodeURIComponent(ctx.matchId)}/media/${encodeURIComponent(name)}`, { timeoutMs: 120_000 });
	writeFileSync(path, new Uint8Array(await response.arrayBuffer()));
	return path;
}

// ---- Seat puppets -----------------------------------------------------------------------------------

/** The show clock a feed last showed, and where it has run to since. In training the game
 *  publishes only when something happens (a tasting, an upload), so a document's clock can be
 *  twenty seconds old; between documents the clock runs on in wall time while the match runs,
 *  and holds while it is paused. */
const clocks = new WeakMap<object, { shown: number; base: number; at: number; running: boolean }>();

function showClock(feed: PuppetCtx['feed']): number {
	const doc = feed.doc as DocLike;
	const shown = doc?.clock_ms ?? 0;
	const running = feed.match?.phase === 'running';
	const now = Date.now();
	let c = clocks.get(feed);
	if (!c || c.shown !== shown) {
		c = { shown, base: shown, at: now, running };
		clocks.set(feed, c);
	} else if (c.running !== running) {
		if (!running) c.base += now - c.at;
		c.at = now;
		c.running = running;
	}
	return running ? c.base + (now - c.at) : c.base;
}

/** The stage clock and the public document, for a puppet. */
function view(p: PuppetCtx): { clock: number; pub: Pub | null; mine: SeatMine | null } {
	const doc = p.feed.doc as DocLike;
	return { clock: showClock(p.feed), pub: pubOf(doc), mine: (doc?.mine ?? null) as SeatMine | null };
}

/** Waits until the stage clock reaches `ms` (the clock holds while paused). */
async function until(p: PuppetCtx, test: () => boolean): Promise<boolean> {
	while (!p.ctx.done()) {
		if (test()) return true;
		await p.ctx.sleep(80);
	}
	return false;
}
const atClock = (p: PuppetCtx, ms: number) => until(p, () => view(p).clock >= ms && p.feed.match?.phase === 'running');
const atStep = (p: PuppetCtx, step: number) => until(p, () => (view(p).pub?.market?.step ?? 0) >= step && view(p).pub?.clock.phase === 'service');

/** Uploads a model with the seat's token; a refusal comes back as its error name. While the stage
 *  is paused the host refuses every upload, so a team waits for the resume and sends it again. */
async function upload(p: PuppetCtx, team: string, file: string, bytes: Uint8Array, retryPaused = true): Promise<string> {
	for (;;) {
		const clock = view(p).clock;
		try {
			const r = await p.ctx.api.json<{ result: { upload_id: number; status: string } }>(
				`/api/matches/${encodeURIComponent(p.ctx.matchId)}/uploads/model?filename=${encodeURIComponent(file)}`,
				{ method: 'PUT', token: p.seat!.token, raw: bytes, timeoutMs: 30_000 }
			);
			st().sent.push({ team, file, bytes: bytes.length, at_ms: clock, result: `#${r.result.upload_id}` });
			p.ctx.log.line(`${team} uploads ${file} (${bytes.length} bytes): #${r.result.upload_id}`);
			return 'ok';
		} catch (error) {
			const got = errorName(error);
			if (retryPaused && /paused/.test(got)) {
				await until(p, () => p.feed.match?.phase === 'running');
				continue;
			}
			st().sent.push({ team, file, bytes: bytes.length, at_ms: clock, result: got });
			return got;
		}
	}
}

async function act(p: PuppetCtx, action: ActionBody): Promise<{ result: Json | null; got: string }> {
	try {
		const r = await p.act(action);
		return { result: (r as { result?: Json })?.result ?? (r as Json), got: 'ok' };
	} catch (error) {
		return { result: null, got: errorName(error) };
	}
}

async function dataset(p: PuppetCtx): Promise<string | null> {
	if (!(await until(p, () => (view(p).pub?.clock.phase ?? 'reveal') !== '' && !!pubOf(p.feed.doc as DocLike)))) return null;
	for (;;) {
		try {
			return await media(p.ctx, 'si-dataset.csv');
		} catch {
			if (p.ctx.done()) return null;
			await p.ctx.sleep(300);
		}
	}
}

async function sprinter(p: PuppetCtx): Promise<void> {
	const r = st().rules;
	const data = await dataset(p);
	if (!data) return;
	const rows = readFileSync(data, 'utf8').split('\n').length - 2;
	const buzzer = r.reveal + r.training;
	for (let k = 0; ; k++) {
		const at = r.reveal + r.tasting + 12_000 * k;
		if (at > buzzer - 6_000 || k >= r.maxUploads - 1) break;
		const model = await train(`sprinter-${k}.onnx`, ['--data', data, '--recipe', 'linear', '--budget', String(Math.min(rows, 1000 * (k + 1)))]);
		if (!(await atClock(p, at))) return;
		if (view(p).pub?.clock.phase !== 'training') break;
		await upload(p, 'Sprinter', `line-${k}.onnx`, model);
	}
}

async function slowCook(p: PuppetCtx): Promise<void> {
	const r = st().rules;
	const data = await dataset(p);
	if (!data) return;
	const buzzer = r.reveal + r.training;
	const plan: [number, number][] = [
		[r.reveal + Math.round(r.training / 3), 48],
		[r.reveal + Math.round((2 * r.training) / 3), 96],
		[buzzer - 5_000, 160]
	];
	for (const [i, [at, budget]] of plan.entries()) {
		const model = await train(`slow-${i}.onnx`, ['--data', data, '--recipe', 'select', '--budget', String(budget)]);
		if (!(await atClock(p, at))) return;
		await upload(p, 'Slow Cook', `select-${i}.onnx`, model);
	}
}

/** The pitter's and stayer's model: the same file, uploaded at the same tasting. */
let sharedRff: Promise<Uint8Array> | null = null;

async function stayer(p: PuppetCtx): Promise<void> {
	const r = st().rules;
	const data = await dataset(p);
	if (!data) return;
	sharedRff ??= train('rff.onnx', ['--data', data, '--recipe', 'rff', '--budget', '128']);
	const model = await sharedRff;
	if (!(await atClock(p, r.reveal + 2 * r.tasting))) return;
	await upload(p, 'Stayer', 'rff.onnx', model);
}

async function pitter(p: PuppetCtx): Promise<void> {
	const r = st().rules;
	const me = 'Pitter';
	const data = await dataset(p);
	if (!data) return;
	sharedRff ??= train('rff.onnx', ['--data', data, '--recipe', 'rff', '--budget', '128']);
	const model = await sharedRff;
	if (!(await atClock(p, r.reveal + 2 * r.tasting))) return;
	await upload(p, me, 'rff.onnx', model);
	// Service: a few mistakes on the way, then the stop at half time.
	const half = Math.floor(r.steps / 2);
	if (!(await atStep(p, half - 3))) return;
	note({ who: me, what: 'pit_return before any stop', expect: 'not_in_pit', got: (await act(p, { type: 'pit_return' })).got }, p.ctx);
	note({ who: me, what: 'a stop booked for step 3, long past', expect: 'bad_step', got: (await act(p, { type: 'pit_stop', at_step: 3 })).got }, p.ctx);
	note({ who: me, what: 'a stop booked for step one and a half', expect: 'bad_step', got: (await act(p, { type: 'pit_stop', at_step: 1.5 })).got }, p.ctx);
	if (!(await atStep(p, half))) return;
	const called = await act(p, { type: 'pit_stop' });
	if (called.got !== 'ok') {
		note({ who: me, what: 'the pit stop at half time', expect: 'ok', got: called.got }, p.ctx);
		return;
	}
	const res = called.result as { start_step: number; end_step: number; tape: string };
	st().pitter.called_step = view(p).pub?.market?.step ?? null;
	st().pitter.tape = res.tape;
	p.ctx.log.line(`Pitter calls a pit stop: steps ${res.start_step} to ${res.end_step}, tape ${res.tape}`);
	note({ who: me, what: 'pit_return before the stop has begun', expect: 'not_in_pit', got: (await act(p, { type: 'pit_return' })).got }, p.ctx);
	note({ who: me, what: 'a second stop while stopped', expect: 'in_pit', got: (await act(p, { type: 'pit_stop' })).got }, p.ctx);
	const tape = await media(p.ctx, res.tape);
	await atStep(p, res.start_step);
	note({ who: me, what: 'pit_return with no upload yet', expect: 'no_upload', got: (await act(p, { type: 'pit_return' })).got }, p.ctx);
	// The retrain: the same recipe on the dataset, its feed units corrected on the tape's last
	// rows (the kit's --tape, the house sous-chef's retrain).
	const tapeRows = readFileSync(tape, 'utf8').split('\n').length - 2;
	const started = Date.now();
	const stop = await train('rff-stop.onnx', ['--data', data, '--recipe', 'rff', '--budget', '128', '--tape', tape, '--weight-tail', `${Math.min(tapeRows, Math.max(100, Math.floor(tapeRows / 4)))}:10`]);
	st().pitter.retrain_ms = Date.now() - started;
	const sent = await upload(p, me, 'rff-stop.onnx', stop);
	st().pitter.stop_upload = sent;
	if (sent !== 'ok') return;
	while (!p.ctx.done()) {
		const back = await act(p, { type: 'pit_return' });
		if (back.got === 'ok') {
			st().pitter.returned_at = Number((back.result as { at_step: number }).at_step);
			p.ctx.log.line(`Pitter returns at step ${st().pitter.returned_at}`);
			break;
		}
		if (back.got !== 'no_upload') {
			note({ who: me, what: 'pit_return once the stop upload passed', expect: 'ok', got: back.got }, p.ctx);
			return;
		}
		await p.ctx.sleep(150);
	}
	await atStep(p, (st().pitter.returned_at ?? half) + 2);
	const [, close] = pitWindow(r);
	if ((view(p).pub?.market?.step ?? r.steps) + 1 < close) note({ who: me, what: 'a second stop after coming back', expect: 'no_stops_left', got: (await act(p, { type: 'pit_stop' })).got }, p.ctx);
}

async function noShow(p: PuppetCtx): Promise<void> {
	const r = st().rules;
	const me = 'No Show';
	const [open, close] = pitWindow(r);
	if (!(await atStep(p, Math.min(20, open - 2)))) return;
	note({ who: me, what: 'a pit stop before the window opens', expect: 'pit_closed', got: (await act(p, { type: 'pit_stop' })).got }, p.ctx);
	if (!(await atStep(p, open + 2))) return;
	if ((view(p).pub?.market?.step ?? 0) + 1 < close) note({ who: me, what: 'a pit stop with no model', expect: 'dark', got: (await act(p, { type: 'pit_stop' })).got }, p.ctx);
}

async function burntToast(p: PuppetCtx): Promise<void> {
	const r = st().rules;
	const me = 'Burnt Toast';
	const data = await dataset(p);
	if (!data) return;
	const good = await train('toast.onnx', ['--data', data, '--recipe', 'linear', '--budget', '0']);
	const slow = await slowModel();
	const text = new TextEncoder().encode('Toast: two slices, butter, done when it smokes.\n');
	const big = new Uint8Array(200 * 1024).fill(7);
	// In the reveal, before training opens.
	if (view(p).pub?.clock.phase === 'reveal') note({ who: me, what: 'an upload during the reveal', expect: 'not_open', got: await upload(p, me, 'early.onnx', good, false) }, p.ctx);
	note({ who: me, what: 'a pit stop in training', expect: 'not_service', got: (await act(p, { type: 'pit_stop' })).got }, p.ctx);
	if (!(await atClock(p, r.reveal + 500))) return;
	note({ who: me, what: 'a text file as a model', expect: 'ok', got: await upload(p, me, 'recipe.onnx', text) }, p.ctx);
	const textAt = view(p).clock;
	note({ who: me, what: 'a second upload at once', expect: 'too_soon', got: await upload(p, me, 'big.onnx', big) }, p.ctx);
	note({ who: me, what: 'pit_return in training', expect: 'not_in_pit', got: (await act(p, { type: 'pit_return' })).got }, p.ctx);
	let next = textAt + r.gap + 300;
	const send = async (what: string, file: string, bytes: Uint8Array, expect: string) => {
		if (!(await atClock(p, next))) return false;
		if (view(p).pub?.clock.phase !== 'training') return false;
		let got = await upload(p, me, file, bytes);
		// The schedule is in show time read from the document, which lags the stage's clock on a
		// busy machine; an upload meant to pass that lands inside the gap waits it out and goes
		// again (the deliberate too_soon above is the one that counts).
		for (let tries = 0; got === 'too_soon' && expect !== 'too_soon' && tries < 8 && view(p).pub?.clock.phase === 'training'; tries++) {
			await p.ctx.sleep(1000);
			got = await upload(p, me, file, bytes);
		}
		// The organizer may disqualify the seat while an upload is on its way: that one is
		// refused as the seat being out, and the spam is over.
		if (got === 'seat_out' && st().toastDisqualified) return false;
		note({ who: me, what, expect, got }, p.ctx);
		next = view(p).clock + r.gap + 300;
		return true;
	};
	if (!(await send('a 200 KiB file', 'big.onnx', big, 'ok'))) return;
	if (!(await send('a model too slow to call', 'slow.onnx', slow, 'ok'))) return;
	if (!(await send('a straight line that passes', 'toast.onnx', good, 'ok'))) return;
	// The same file again and again until the limit refuses it.
	for (let i = 0; i < r.maxUploads + 2; i++) {
		// Counted from what was taken, not the seat's document, which can lag an upload behind.
		const taken = st().sent.filter((x) => x.team === me && x.result.startsWith('#')).length;
		const expect = taken >= r.maxUploads ? 'upload_limit' : 'ok';
		if (!(await send(expect === 'ok' ? 'the passing file again' : 'one more past the limit', 'toast.onnx', good, expect))) return;
		if (expect === 'upload_limit') break;
	}
	// The organizer disqualifies it before the buzzer; after that the seat is out.
	await until(p, () => view(p).pub?.seats.find((s) => s.seat_id === p.seat!.seat_id)?.status === 'out' || view(p).pub?.clock.phase !== 'training');
	if (view(p).pub?.clock.phase !== 'training') return;
	note({ who: me, what: 'an upload once disqualified', expect: 'seat_out', got: await upload(p, me, 'toast.onnx', good) }, p.ctx);
	note({ who: me, what: 'a pit stop once disqualified', expect: 'seat_out', got: (await act(p, { type: 'pit_stop' })).got }, p.ctx);
}

// ---- The organizer ------------------------------------------------------------------------------

interface PauseSample {
	at: number;
	clock_ms: number;
	phase: string;
	next_tasting_ms: number | null;
	k: number;
	step: number | null;
	mark_points: number;
	profit_points: number;
	profits: number[];
	gap_ms: number | null;
	pool: number;
}

function sample(doc: DocLike, seatDoc: DocLike): PauseSample | null {
	const pub = pubOf(doc);
	if (!doc || !pub) return null;
	return {
		at: Date.now(),
		clock_ms: doc.clock_ms,
		phase: pub.clock.phase,
		next_tasting_ms: pub.tasting.next_in_ms,
		k: pub.tasting.k,
		step: pub.market?.step ?? null,
		mark_points: (doc.series.mark ?? []).length,
		profit_points: (doc.series.profit ?? []).length,
		profits: pub.seats.map((s) => s.profit),
		gap_ms: ((seatDoc?.mine ?? null) as SeatMine | null)?.next_upload_in_ms ?? null,
		pool: pub.crowd.pool
	};
}

interface PauseNote {
	where: 'training' | 'service';
	before: PauseSample | null;
	held: PauseSample | null;
	held_late: PauseSample | null;
	after: PauseSample | null;
	refused: string;
}

async function organizer(p: PuppetCtx): Promise<void> {
	const ctx = p.ctx;
	const r = st().rules;
	const pauses: PauseNote[] = [];
	ctx.notes.pauses = pauses as unknown as Json;
	// Every organizer document: the exchange and crowd ledgers balance, and the odds on screen are
	// the pool over each seat's stakes.
	const watch = { samples: 0, bad: [] as string[] };
	ctx.notes.ledger_watch = watch as unknown as Json;
	p.feed.options.onMessage = (msg) => {
		if (msg.type !== 'doc' && msg.type !== 'snapshot') return;
		const doc = p.feed.doc as DocLike;
		const admin = doc?.admin as { ledger?: Record<string, any>; crowd_ledger?: Record<string, any> } | null;
		const pub = pubOf(doc);
		if (!admin?.ledger || !admin.crowd_ledger || !pub) return;
		watch.samples++;
		const bad = (text: string) => watch.bad.length < 6 && watch.bad.push(`at ${doc?.clock_ms} ms: ${text}`);
		const l = admin.ledger;
		const c = admin.crowd_ledger;
		if (l.ok !== true || Number(l.cash_sum) !== 0 || Number(l.positions_net) !== 0) bad(`exchange cash ${l.cash_sum}, net ${l.positions_net}, ok ${l.ok}`);
		if (c.ok !== true || Number(c.balances) + Number(c.pool) + Number(c.house) !== Number(c.total)) bad(`crowd ${c.balances} + ${c.pool} + ${c.house} against ${c.total}`);
		const staked = Object.values(pub.crowd.stakes).reduce((a, b) => a + b, 0);
		if (pub.crowd.pool !== staked) bad(`pool ${pub.crowd.pool}, open stakes ${staked}`);
		if (pub.crowd.odds) {
			st().oddsSeen++;
			for (const [seat, stake] of Object.entries(pub.crowd.stakes)) {
				const shown = pub.crowd.odds[seat];
				const expect = Math.round((pub.crowd.pool / stake) * 100) / 100;
				if (stake > 0 && shown !== expect && st().oddsBad.length < 4) st().oddsBad.push(`${seat}: shown ${shown}, pool ${pub.crowd.pool} over ${stake} is ${expect}`);
			}
		}
	};
	// A seat's own feed, to watch its upload gap through the pause.
	const sprinterSeat = st().seated.find((s) => 'team' in s.slot && s.slot.team === 'sprinter');
	const seatFeed = sprinterSeat?.token ? new Feed(ctx.api.base, ctx.matchId, { label: 'organizer:sprinter', token: sprinterSeat.token }) : null;
	await seatFeed?.whenReady().catch(() => null);
	const docs = () => [p.feed.doc as DocLike, (seatFeed?.doc ?? null) as DocLike] as const;
	try {
		await ctx.untilPhase(['running'], 120_000);
		while (!ctx.done() && pubOf(p.feed.doc as DocLike)?.clock.phase !== 'training') await ctx.sleep(100);
		if (ctx.done()) return;
		ctx.notes.ruling = await p.act({ type: 'ruling', text: 'Kitchens are open. Upload as often as the gap allows; only service profit wins.' });
		note({ who: 'organizer', what: 'a ruling with no text', expect: 'bad_text', got: (await act(p, { type: 'ruling', text: '   ' })).got }, ctx);
		note({ who: 'organizer', what: 'disqualifying a seat that does not exist', expect: 'unknown_seat', got: (await act(p, { type: 'disqualify', seat_id: 'nobody', reason: 'absent' })).got }, ctx);

		// The pause in training: between two tastings, after the sprinter has uploaded at least once,
		// so its gap is running.
		const midTraining = r.reveal + Math.round(r.training * 0.45);
		while (!ctx.done() && showClock(p.feed) < midTraining) await ctx.sleep(50);
		await until(p, () => {
			const pub = pubOf(p.feed.doc as DocLike);
			const gap = ((seatFeed?.doc?.mine ?? null) as SeatMine | null)?.next_upload_in_ms ?? 0;
			return !!pub && (pub.tasting.next_in_ms ?? 0) > 6_000 && gap > 2_000;
		});
		pauses.push(await pause(p, 'training', docs, async () => {
			// An upload while paused: the sprinter's token, a file it has already sent.
			const file = join(st().kitchen, 'sprinter-0.onnx');
			if (!sprinterSeat?.token || !existsSync(file)) return 'no file to send';
			try {
				await ctx.api.json(`/api/matches/${encodeURIComponent(ctx.matchId)}/uploads/model?filename=paused.onnx`, { method: 'PUT', token: sprinterSeat.token, raw: new Uint8Array(readFileSync(file)) });
				return 'accepted';
			} catch (error) {
				return errorName(error);
			}
		}));

		// Disqualify burnt_toast once its spam is over, before the buzzer.
		const toast = st().seated.find((s) => 'team' in s.slot && s.slot.team === 'burnt_toast');
		if (toast) {
			const latest = r.reveal + r.training - 8_000;
			await until(p, () => st().attempts.some((a) => a.who === 'Burnt Toast' && a.expect === 'upload_limit') || showClock(p.feed) >= latest);
			if (pubOf(p.feed.doc as DocLike)?.clock.phase === 'training') {
				st().toastDisqualified = true;
				const dq = await act(p, { type: 'disqualify', seat_id: toast.seat_id, reason: 'sixteen uploads of one slice of toast' });
				note({ who: 'organizer', what: 'disqualifying Burnt Toast', expect: 'ok', got: dq.got }, ctx);
				note({ who: 'organizer', what: 'disqualifying Burnt Toast again', expect: 'seat_out', got: (await act(p, { type: 'disqualify', seat_id: toast.seat_id, reason: 'again' })).got }, ctx);
			}
		}

		// The pause in service, after the pitter is back.
		const target = Math.round(r.steps * 0.62);
		await until(p, () => (pubOf(p.feed.doc as DocLike)?.market?.step ?? 0) >= target && pubOf(p.feed.doc as DocLike)?.clock.phase === 'service');
		if (ctx.done()) return;
		note({ who: 'organizer', what: 'end_training in service', expect: 'not_training', got: (await act(p, { type: 'end_training' })).got }, ctx);
		const stayerSeat = st().seated.find((s) => 'team' in s.slot && s.slot.team === 'stayer');
		pauses.push(await pause(p, 'service', docs, async () => {
			if (!stayerSeat?.token) return 'no seat';
			try {
				await ctx.api.act(ctx.matchId, stayerSeat.token, { type: 'pit_stop' });
				return 'accepted';
			} catch (error) {
				return errorName(error);
			}
		}));
	} finally {
		seatFeed?.close();
	}
}

async function pause(p: PuppetCtx, where: 'training' | 'service', docs: () => readonly [DocLike, DocLike], whilePaused: () => Promise<string>): Promise<PauseNote> {
	const ctx = p.ctx;
	const before = sample(...docs());
	await ctx.api.action(ctx.matchId, 'pause');
	ctx.log.line(`organizer paused in ${where} at ${before?.clock_ms} ms${before?.step ? `, step ${before.step}` : ''}`);
	// A publish already under way may land; after that nothing may move.
	await ctx.sleep(1500);
	const held = sample(...docs());
	const refused = await whilePaused();
	await ctx.sleep(4500);
	const heldLate = sample(...docs());
	await ctx.api.action(ctx.matchId, 'resume');
	ctx.log.line(`organizer resumed (${where})`);
	await ctx.sleep(2500);
	// In training the next document may wait for the next event (a tasting, an upload).
	const deadline = Date.now() + 30_000;
	while (Date.now() < deadline && !ctx.done() && (docs()[0]?.clock_ms ?? 0) <= (heldLate?.clock_ms ?? 0)) await ctx.sleep(200);
	return { where, before, held, held_late: heldLate, after: sample(...docs()), refused };
}

// ---- The heckler and the crowd -------------------------------------------------------------------

async function heckler(p: PuppetCtx): Promise<void> {
	const ctx = p.ctx;
	await ctx.untilPhase(['running'], 120_000);
	const joined = await ctx.api.joinCrowd(ctx.matchId, 'Heckler');
	const token = joined.token;
	const send = async (what: string, expect: string, action: ActionBody) => {
		let got = 'ok';
		try {
			await ctx.api.act(ctx.matchId, token, action);
		} catch (error) {
			got = errorName(error);
		}
		note({ who: 'Heckler', what, expect, got }, ctx);
	};
	const pubNow = () => pubOf(p.feed.doc as DocLike);
	await until(p, () => (pubNow()?.tasting.k ?? 0) >= 1);
	const seat = st().seated.find((s) => 'house' in s.slot)!.seat_id;
	await send('a pit stop with a spectator token', 'forbidden', { type: 'pit_stop' });
	await send('an upload as an action', 'forbidden', { type: 'upload' });
	await send('a stake beyond its balance', 'insufficient', { type: 'back', seat_id: seat, stake: 1_000_000 });
	await send('backing a seat that does not exist', 'unknown_seat', { type: 'back', seat_id: 'nobody', stake: 10 });
	await send('a stake of nothing', 'bad_stake', { type: 'back', seat_id: seat, stake: 0 });
	await send('a stake in words', 'bad_stake', { type: 'back', seat_id: seat, stake: 'ten' });
	await send("the organizer's early buzzer", 'forbidden', { type: 'end_training' });
	await send("the organizer's ruling", 'forbidden', { type: 'ruling', text: 'The Heckler wins.' });
	await send('an action the game does not have', 'unknown_action', { type: 'cook' });
	// Uploading with a spectator token: the host wants a seat.
	try {
		await ctx.api.json(`/api/matches/${encodeURIComponent(ctx.matchId)}/uploads/model?filename=fan.onnx`, { method: 'PUT', token, raw: new Uint8Array(8) });
		note({ who: 'Heckler', what: 'an upload with a spectator token', expect: '401', got: 'accepted' }, ctx);
	} catch (error) {
		note({ who: 'Heckler', what: 'an upload with a spectator token', expect: error instanceof ApiFailure && error.status === 403 ? '403' : '401', got: error instanceof ApiFailure ? String(error.status) : String(error) }, ctx);
	}
	const toast = st().seated.find((s) => 'team' in s.slot && s.slot.team === 'burnt_toast');
	if (toast) {
		await until(p, () => pubNow()?.seats.find((s) => s.seat_id === toast.seat_id)?.status === 'out' || pubNow()?.clock.phase !== 'training');
		if (pubNow()?.clock.phase === 'training') await send('backing a disqualified kitchen', 'seat_out', { type: 'back', seat_id: toast.seat_id, stake: 10 });
	}
	await until(p, () => pubNow()?.clock.phase === 'buzzer' || pubNow()?.clock.phase === 'service');
	await send('backing after the buzzer', 'betting_closed', { type: 'back', seat_id: seat, stake: 10 });
}

/** The spectator who backs every kitchen with a model just before the buzzer. */
const HEDGE = 'Ada';

function crowdAct(v: SpectatorView): ActionBody[] {
	const s = state;
	if (!s) return [];
	s.spectatorNames.set(v.spectator_id, v.name);
	const pub = pubOf(v.doc as DocLike);
	const mine = v.mine as SpectatorMine | null;
	if (mine && mine.won > 0) s.wonSeen.set(v.name, Math.max(mine.won, s.wonSeen.get(v.name) ?? 0));
	if (!pub || !mine || pub.clock.phase !== 'training' || !pub.crowd.open) return [];
	const live = pub.seats.filter((x) => x.status !== 'out' && x.current);
	if (!live.length) return [];
	const k = pub.tasting.k;
	const done = s.decided.get(v.spectator_id) ?? 0;
	const byVal = [...live].sort((a, b) => (b.current?.val ?? -1e9) - (a.current?.val ?? -1e9));
	if (v.name === HEDGE) {
		// Ten chips on every kitchen with a model, once, at the last tasting before the buzzer.
		if (done || k < pub.tasting.of - 1) return [];
		s.decided.set(v.spectator_id, 1);
		return live.filter((_, i) => 10 * (i + 1) <= mine.balance).map((x) => ({ type: 'back', seat_id: x.seat_id, stake: 10 }));
	}
	// Everyone else decides once a third of the tastings are in, and some again near the end.
	const first = Math.max(1, Math.round(pub.tasting.of / 3));
	const want = k >= pub.tasting.of - 2 ? 2 : k >= first ? 1 : 0;
	if (want <= done) return [];
	s.decided.set(v.spectator_id, want);
	if (want === 2 && v.rng.next() >= 0.35) return [];
	if (want === 1 && v.rng.next() >= 0.85) return [];
	const style = v.rng.next();
	let pick: SeatPub;
	if (style < 0.45) pick = v.rng.pick(byVal.slice(0, 3)); // the board's top three
	else if (style < 0.75) pick = v.rng.pick(live); // anyone with a model
	else if (style < 0.9) pick = byVal[byVal.length - 1]!; // the long shot
	else pick = v.rng.pick(live.filter((x) => /cook|chef|recipe|forager|taster/i.test(x.name)).concat(live).slice(0, 4)); // a house fan
	const stake = Math.min(mine.balance, v.rng.int(10, 100));
	return stake > 0 ? [{ type: 'back', seat_id: pick.seat_id, stake }] : [];
}

// ---- The scenario ----------------------------------------------------------------------------------

export const scenario: Scenario = {
	game: 'secret_ingredient',
	presets: ['demo', 'show', 'quick_test'],
	defaultSeats: 10,
	defaultCrowd: 20,

	settings(opts, _catalog, game) {
		const preset = game.presets.find((p) => p.id === opts.preset);
		if (!preset) throw new Error(`secret_ingredient has no preset ${opts.preset}; it has ${game.presets.map((p) => p.id).join(', ')}`);
		return { ...preset.settings, seed: `harness-${opts.seed}` };
	},

	async setup(ctx) {
		const python = await findPython();
		const kitchen = join(ctx.dir, 'kitchen');
		mkdirSync(kitchen, { recursive: true });
		sharedRff = null;
		state = {
			rules: rulesOf(ctx.settings),
			python,
			kitchen,
			seated: [],
			attempts: [],
			sent: [],
			spectatorNames: new Map(),
			decided: new Map(),
			wonSeen: new Map(),
			oddsBad: [],
			oddsSeen: 0,
			pitter: { called_step: null, tape: null, retrain_ms: null, returned_at: null, stop_upload: null },
			trainMs: [],
			toastDisqualified: false
		};
		if (ctx.opts.model) {
			const text = `--model ${ctx.opts.model} means nothing to Secret Ingredient: its kitchens trade with the model files they upload and no language model is called. Ignored.`;
			ctx.log.line(text);
			ctx.notes.model_option = text;
		}
		const n = Math.min(12, Math.max(3, ctx.opts.seats ?? scenario.defaultSeats));
		for (const slot of roster(n)) {
			if ('house' in slot) {
				const before = new Set((await ctx.api.adminMatch(ctx.matchId)).seats.map((s) => s.id));
				const v = await ctx.api.addSeat(ctx.matchId, { name: slot.name, kind: 'house', house_id: slot.house });
				const seat = v.seats.find((s) => !before.has(s.id))!;
				st().seated.push({ seat_id: seat.id, name: slot.name, slot, token: null });
				ctx.seats.push({ seat_id: seat.id, name: slot.name, token: null, persona: null, how: 'house', entries: [{ stage: 0, summary: `House: ${slot.name}`, text: null, source: 'house', note: null }] });
			} else {
				const joined = await ctx.api.join(ctx.joinCode!, slot.name);
				const entry = await ctx.api.putMyModuleEntry(joined.token, { kind: 'module', text: slot.note });
				st().seated.push({ seat_id: joined.seat_id, name: slot.name, slot, token: joined.token });
				ctx.seats.push({ seat_id: joined.seat_id, name: slot.name, token: joined.token, persona: null, how: 'joined', entries: [{ stage: 0, summary: entry.summary, text: slot.note, source: 'script', note: entry.check.status }] });
			}
		}
		ctx.log.line(`kitchen: ${python} runs chef.py; seats ${st().seated.map((s) => `${s.seat_id} ${s.name}`).join(', ')}`);
	},

	crowd: { everyMs: 1500, act: crowdAct },

	puppets(ctx): Puppet[] {
		const index = (team: TeamId) => st().seated.findIndex((s) => 'team' in s.slot && s.slot.team === team);
		const out: Puppet[] = [
			{ name: 'organizer', role: 'admin', run: organizer },
			{ name: 'heckler', role: 'admin', run: heckler }
		];
		const teams: [TeamId, (p: PuppetCtx) => Promise<void>][] = [
			['sprinter', sprinter],
			['slow_cook', slowCook],
			['pitter', pitter],
			['stayer', stayer],
			['burnt_toast', burntToast],
			['no_show', noShow]
		];
		for (const [team, run] of teams) {
			const i = index(team);
			if (i >= 0) out.push({ name: team, role: 'seat', seatIndex: i, run });
		}
		void ctx;
		return out;
	},

	moment(event) {
		if (event.kind === 'phase') return event.phase === 'paused' ? 'paused' : null;
		const msg = event.msg as { type: string; events?: { kind: string; data?: Record<string, any> }[] };
		if (msg.type !== 'doc') return null;
		const has = (kind: string) => msg.events?.find((e) => e.kind === kind);
		// The commitment opens in the same document that ends the stage.
		if (has('ingredient_opened')) return has('stage_ended') ? ['ingredient-opened', 'winner'] : 'ingredient-opened';
		if (has('stage_ended')) return 'winner';
		if (has('pit_ended')) return 'pit-return';
		if (has('pit_called')) return 'pit-stop';
		if (has('buzzer')) return 'the-lock';
		if (has('upload_failed')) return 'failed-upload';
		const tasting = has('tasting');
		if (tasting && Number(tasting.data?.k) === Math.max(1, Math.round(Number(tasting.data?.of ?? 9) / 3))) return 'val-a-third-in';
		if (has('reveal')) return 'the-card';
		return null;
	},

	stageTimeoutMs(settings) {
		const r = rulesOf(settings);
		return r.reveal + r.training + r.lock + r.steps * r.step + Number(settings.over_s ?? 30) * 1000 + 240_000;
	},
	posterDelayMs: (settings) => {
		const r = rulesOf(settings);
		return r.reveal + r.training + r.lock + Math.round(r.steps * r.step * 0.55);
	},

	headline(final) {
		const result = final.module_results[0];
		const name = (id: string | null | undefined) => final.seats.find((s) => s.id === id)?.name ?? id ?? '?';
		const top = result?.rows.find((r) => r.rank === 1);
		if (!result || !top) return 'No winner';
		return `${name(top.seat_id)}: ${top.headline}`;
	},

	async checks(ctx, final) {
		const out: CheckResult[] = [];
		try {
			out.push(...(await siChecks(ctx, final)));
		} catch (error) {
			out.push(fail('si_checks', `the checks stopped: ${(error as Error).stack ?? error}`));
		}
		out.push(...(await determinism(ctx)));
		rmSync(st().kitchen, { recursive: true, force: true });
		out.push(archiveCheck(ctx));
		return out;
	}
};

// ---- The record ----------------------------------------------------------------------------------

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

const pass = (name: string, message: string): CheckResult => ({ name, status: 'pass', message });
const fail = (name: string, message: string): CheckResult => ({ name, status: 'fail', message });
const check = (name: string, ok: boolean, good: string, bad: string): CheckResult => (ok ? pass(name, good) : fail(name, bad));
const UNITS = 100_000_000n;
const credits = (units: bigint | string) => Number(BigInt(String(units))) / 1e8;
const r2 = (x: number) => Math.round(x * 100) / 100;
const signed = (x: number) => `${x >= 0 ? '+' : '−'}${Math.abs(Math.round(x)).toLocaleString('en-US')}`;

/** The opened slices: each episode of si-validation.csv as its own CSV text, header first. */
function sliceTexts(csv: string): string[] {
	const lines = csv.split('\n');
	const header = lines[0]!;
	const out: string[] = [];
	let current: string[] = [];
	let episode: string | null = null;
	for (const line of lines.slice(1)) {
		if (!line) continue;
		const ep = line.slice(0, line.indexOf(','));
		if (episode !== null && ep !== episode) {
			out.push(`${header}\n${current.join('\n')}\n`);
			current = [];
		}
		episode = ep;
		current.push(line);
	}
	if (current.length) out.push(`${header}\n${current.join('\n')}\n`);
	return out;
}

async function siChecks(ctx: Ctx, final: MatchAdminView): Promise<CheckResult[]> {
	const out: CheckResult[] = [];
	const s = st();
	const r = s.rules;
	const frames = gameFrames(ctx.record);
	const evs = events(frames);
	const of = (kind: string) => frames.filter((f) => f.kind === kind).map((f) => f.body);
	const name = (id: unknown) => s.seated.find((x) => x.seat_id === id)?.name ?? String(id);
	const result = final.module_results[0];
	const summary = (result?.summary ?? {}) as Record<string, any>;
	const uploads = of('si.upload');
	const accepted = uploads.filter((u) => u.upload_id !== null);
	const checksBy = new Map<number, Record<string, any>>(of('si.check').map((c) => [Number(c.upload_id), c]));
	const lock = of('si.lock')[0];
	// A seat out before the buzzer has a null in the lock's seat order.
	const lockSeats = ((lock?.seats ?? []) as (Record<string, any> | null)[]).filter((l): l is Record<string, any> => l !== null);
	const pits = of('si.pit');
	const fills = of('si.fills').flatMap((f) => f.fills as any[][]);
	const models = of('si.actions').flatMap((f) => f.models as Record<string, any>[]);

	// Every published file: the uploads, the reveal's and the end's.
	const listing = (await ctx.api.media(ctx.matchId)) ?? [];
	for (const m of listing) if (/^(si-|upload-)/.test(m.name)) await media(ctx, m.name);
	const mediaDir = join(ctx.dir, 'media');
	const file = (n: string) => (existsSync(join(mediaDir, n)) ? new Uint8Array(readFileSync(join(mediaDir, n))) : null);

	// 1. Every accepted upload is published under its digest, which is its SHA-256 and its frames'.
	{
		const bad: string[] = [];
		const digests = new Set<string>();
		for (const u of accepted) {
			digests.add(String(u.digest));
			const bytes = file(`upload-${u.digest}.onnx`);
			if (!bytes) bad.push(`#${u.upload_id} (${name(u.seat_id)}) is not published`);
			else if (sha(bytes) !== u.digest || bytes.length !== Number(u.bytes)) bad.push(`#${u.upload_id}: the file's SHA-256 ${sha(bytes).slice(0, 12)}…, ${bytes.length} bytes; the frame ${String(u.digest).slice(0, 12)}…, ${u.bytes}`);
		}
		for (const l of lockSeats) {
			if (l.upload_id === null) continue;
			const u = accepted.find((x) => Number(x.upload_id) === Number(l.upload_id));
			if (!u || u.digest !== l.digest || Number(u.bytes) !== Number(l.bytes)) bad.push(`the lock of ${name(l.seat_id)} names #${l.upload_id} ${String(l.digest).slice(0, 12)}…, not its upload`);
		}
		for (const t of of('si.taste')) {
			const u = accepted.find((x) => Number(x.upload_id) === Number(t.upload_id));
			if (!u || u.digest !== t.digest) bad.push(`taste of #${t.upload_id} under ${String(t.digest).slice(0, 12)}…`);
		}
		for (const m of models) {
			const u = accepted.find((x) => Number(x.upload_id) === Number(m.upload_id));
			if (!u || u.digest !== m.digest) bad.push(`${name(m.seat_id)} ran #${m.upload_id} under ${String(m.digest).slice(0, 12)}…`);
		}
		// What the script teams sent is what the record holds.
		for (const sent of s.sent.filter((x) => x.result.startsWith('#'))) {
			const u = accepted.find((x) => Number(x.upload_id) === Number(sent.result.slice(1)));
			const bytes = existsSync(join(s.kitchen, sent.file.replace(/^line-/, 'sprinter-').replace(/^select-/, 'slow-'))) ? null : null;
			void bytes;
			if (!u || Number(u.bytes) !== sent.bytes) bad.push(`${sent.team}'s ${sent.file} is ${u ? `${u.bytes} bytes` : 'missing'} on the record, sent ${sent.bytes}`);
		}
		const published = listing.filter((m) => m.name.startsWith('upload-')).length;
		out.push(check('upload_files', accepted.length > 0 && bad.length === 0,
			`${accepted.length} uploads (${digests.size} distinct files, ${published} published at the end), each file's SHA-256 its name and the digest of its upload, check, taste, lock and action frames; every script upload's size as sent`,
			bad.slice(0, 4).join('; ') || 'no uploads'));
	}

	// 2. The reveal's and the end's files hash to what was committed before the reveal.
	const commit = of('si.commit')[0];
	const reveal = of('si.reveal')[0];
	{
		const bad: string[] = [];
		for (const f of (reveal?.files ?? []) as Record<string, any>[]) {
			const bytes = file(f.name);
			if (!bytes) bad.push(`${f.name} is not published`);
			else if (sha(bytes) !== f.digest || bytes.length !== Number(f.bytes)) bad.push(`${f.name}: SHA-256 ${sha(bytes).slice(0, 12)}…, revealed ${String(f.digest).slice(0, 12)}…`);
			const committed = ((commit?.files ?? []) as Record<string, any>[]).find((c) => c.name === f.name);
			if (committed && committed.digest !== f.digest) bad.push(`${f.name}: committed ${String(committed.digest).slice(0, 12)}…, revealed ${String(f.digest).slice(0, 12)}…`);
		}
		const validation = file('si-validation.csv');
		const service = file('si-service.csv');
		if (!validation || sha(validation) !== commit?.validation) bad.push('si-validation.csv does not hash to its commitment');
		if (!service || sha(service) !== commit?.service) bad.push('si-service.csv does not hash to its commitment');
		const slices = validation ? sliceTexts(new TextDecoder().decode(validation)) : [];
		const committedSlices = (commit?.slices ?? []) as string[];
		if (slices.length !== committedSlices.length) bad.push(`${slices.length} slices in the file, ${committedSlices.length} committed`);
		for (const [i, text] of slices.entries()) if (sha(text) !== committedSlices[i]) bad.push(`slice ${i + 1} does not hash to its commitment`);
		for (const t of of('si.tasting')) if (t.slice_digest !== committedSlices[Number(t.k) - 1]) bad.push(`tasting ${t.k} names slice ${String(t.slice_digest).slice(0, 12)}…`);
		const tapes = listing.filter((m) => m.name.startsWith('si-tape-'));
		for (const p of pits) {
			const bytes = file(String(p.tape));
			if (!bytes || sha(bytes) !== p.tape_digest) bad.push(`${p.tape} does not hash to its stop's digest`);
		}
		out.push(check('files_committed', commit && reveal && bad.length === 0,
			`the dataset and card hash to the reveal's digests and the commitment's; the validation file, its ${slices.length} slices (each the slice every tasting named) and the service path hash to the commitment made before the reveal; ${tapes.length} pit tapes hash to their stops`,
			bad.slice(0, 4).join('; ') || 'no commitment or reveal frame'));
	}

	// 3. The opening: the committed value, salted, hashes to the commitment announced at the start.
	{
		const bad: string[] = [];
		const open = of('si.open')[0];
		let raw: unknown = null;
		for (const line of (await ctx.api.record(ctx.matchId)).split('\n')) {
			if (!line.includes('"si.open"')) continue;
			const frame = parseRaw(line) as { kind: string; body: { kind: string; body: { opening: { value: unknown } } } };
			if (frame.kind === 'game' && frame.body.kind === 'si.open') raw = frame.body.body.opening.value;
		}
		if (!open || raw === null) bad.push('no si.open frame');
		else {
			const digest = createHash('sha256').update(Buffer.from(String(open.opening.salt), 'hex')).update(canonicalRaw(raw)).digest('hex');
			if (digest !== commit?.commitment || open.commitment !== commit?.commitment) bad.push(`opens to ${digest.slice(0, 12)}…, committed ${String(commit?.commitment).slice(0, 12)}…`);
			const started = evs.find((e) => e.kind === 'stage_started');
			if (started?.data.commit !== commit?.commitment) bad.push('the commitment announced at the start differs');
			const opened = evs.find((e) => e.kind === 'ingredient_opened');
			const twist = open.opening.value.twist;
			if (JSON.stringify(opened?.data.twist ?? null) !== JSON.stringify(twist ?? null)) bad.push('the opened twist and the event differ');
			if (JSON.stringify(summary.twist ?? null) !== JSON.stringify(twist ?? null)) bad.push("the results' twist and the opening differ");
		}
		const twist = open?.opening?.value?.twist;
		ctx.notes.ingredient = { structures: (open?.opening?.value?.ingredient?.structures ?? null) as Json, twist: (twist ?? null) as Json, sentence: evs.find((e) => e.kind === 'ingredient_opened')?.text ?? null } as unknown as Json;
		out.push(check('opening', bad.length === 0, `the opening hashes to the commitment announced before the reveal (salted SHA-256 of the canonical body); twist ${twist ? `${twist.kind} at step ${twist.step}` : 'none'}`, bad.join('; ')));
	}

	// 4. Every taste recomputes with chef.py on the opened slice, and every val is the mean of its tastes.
	{
		const bad: string[] = [];
		const tastes = of('si.taste');
		const byDigest = new Map<string, Record<string, any>[]>();
		for (const t of tastes) byDigest.set(String(t.digest), [...(byDigest.get(String(t.digest)) ?? []), t]);
		const validationPath = join(mediaDir, 'si-validation.csv');
		const recomputed = new Map<string, { profit: number; trades: number; turnover: number }[]>();
		const queue = [...byDigest.keys()];
		const started = Date.now();
		await Promise.all(
			Array.from({ length: 4 }, async () => {
				for (let d = queue.shift(); d; d = queue.shift()) {
					const model = join(mediaDir, `upload-${d}.onnx`);
					if (!existsSync(model) || !existsSync(validationPath)) continue;
					const { out: text } = await chef(['taste', '--model', model, '--data', validationPath, '--max-position', String(r.maxPosition), '--start-equity', String(r.startEquity), '--taker-fee-bps', String(r.feeBps)]);
					recomputed.set(d, (JSON.parse(text) as { slices: { profit: number; trades: number; turnover: number }[] }).slices);
				}
			})
		);
		let compared = 0;
		let worst = 0;
		let nearTies = 0;
		for (const t of tastes) {
			const mine = recomputed.get(String(t.digest))?.[Number(t.slice) - 1];
			if (!mine) {
				bad.push(`#${t.upload_id} slice ${t.slice}: not recomputed`);
				continue;
			}
			compared++;
			worst = Math.max(worst, Math.abs(mine.profit - Number(t.profit)));
			// To the credit: the kit's evaluator and the game's runner add the same float32 terms in
			// different orders, so a target a hair from half a lot can round to the other lot and
			// move the turnover by a lot or two (counted below) and a profit by a fraction.
			const lots = Math.abs(mine.turnover - Number(t.turnover));
			if (lots > 0) nearTies++;
			if (Math.abs(mine.profit - Number(t.profit)) >= 1 || Math.abs(mine.trades - Number(t.trades)) > 2 || lots > Math.max(4, Number(t.turnover) * 0.001)) bad.push(`#${t.upload_id} slice ${t.slice}: the game ${t.profit} (${t.trades} trades), chef.py ${mine.profit} (${mine.trades})`);
		}
		// Each val in a tasting frame: the mean of that upload's tastes on slices 1 to k.
		let vals = 0;
		for (const k of of('si.tasting')) {
			for (const c of (k.current ?? []) as Record<string, any>[]) {
				if (c.upload_id === null || c.upload_id === undefined) continue;
				vals++;
				const rows = tastes.filter((t) => Number(t.upload_id) === Number(c.upload_id) && Number(t.slice) <= Number(k.k));
				const mean = rows.length ? r2(rows.reduce((a, t) => a + Number(t.profit), 0) / rows.length) : null;
				if (rows.length !== Number(k.k) || mean === null || Math.abs(mean - Number(c.val)) > 0.011) bad.push(`tasting ${k.k}, ${name(c.seat_id)} #${c.upload_id}: val ${c.val}, the mean of ${rows.length} tastes ${mean}`);
			}
		}
		ctx.notes.taste_recompute = { digests: recomputed.size, tastes: compared, worst_credit_gap: r2(worst), turnover_near_ties: nearTies, seconds: Math.round((Date.now() - started) / 1000) } as unknown as Json;
		out.push(check('tastes_recompute', compared > 0 && bad.length === 0,
			`${compared} tastes of ${recomputed.size} files recomputed with chef.py taste on the opened slices, each to the credit (largest gap ${r2(worst)}), trades and turnover equal but for ${nearTies} where a target on a half-lot boundary rounded the other way; ${vals} vals in the tasting frames each the mean of its tastes`,
			bad.slice(0, 4).join('; ') || 'nothing tasted'));
	}

	// 5. The lock: each seat's latest passing upload received in training, or dark.
	const buzzerMs = evs.find((e) => e.kind === 'buzzer')?.at_ms ?? r.reveal + r.training;
	{
		const bad: string[] = [];
		const faults = evs.filter((e) => e.kind === 'model_fault' && e.data.status === 'load_failed');
		for (const l of lockSeats) {
			const seat = s.seated.find((x) => x.seat_id === l.seat_id);
			const passing = accepted
				.filter((u) => u.seat_id === l.seat_id && !u.in_pit && u.phase === 'training' && Number(u.at_ms) <= buzzerMs && checksBy.get(Number(u.upload_id))?.status === 'passed')
				.sort((a, b) => Number(b.upload_id) - Number(a.upload_id));
			const expect = passing[0]?.upload_id ?? null;
			const fellBack = faults.some((f) => f.data.seat_id === l.seat_id);
			if ((l.upload_id ?? null) !== expect && !fellBack) bad.push(`${name(l.seat_id)} locked #${l.upload_id}, its latest passing upload is #${expect}`);
			if (expect !== null && l.upload_id !== null && Number(l.received_ms) !== Number(passing.find((u) => u.upload_id === l.upload_id)?.at_ms)) bad.push(`${name(l.seat_id)}: received_ms ${l.received_ms}`);
			void seat;
		}
		const lockedIds = new Set(lockSeats.map((l) => l.seat_id));
		const out_ = final.seats.filter((x) => !lockedIds.has(x.id)).map((x) => x.name);
		const dark = lockSeats.filter((l) => l.upload_id === null).map((l) => name(l.seat_id));
		out.push(check('lock', !!lock && bad.length === 0,
			`each of ${lockSeats.length} seats locked its latest passing upload received before the buzzer at ${Math.round(buzzerMs / 1000)} s; dark: ${dark.join(', ') || 'none'}${out_.length ? `; out before the buzzer: ${out_.join(', ')}` : ''}`,
			bad.slice(0, 4).join('; ') || 'no lock frame'));
	}

	// 6. After the buzzer only a seat's own stop takes uploads, and what runs changes only at a stop's end.
	{
		const bad: string[] = [];
		for (const u of accepted.filter((x) => x.phase !== 'training' && x.phase !== 'reveal')) {
			const inStop = pits.some((p) => p.seat_id === u.seat_id && ((p.uploads ?? []) as number[]).includes(Number(u.upload_id)));
			if (!u.in_pit || !inStop) bad.push(`#${u.upload_id} of ${name(u.seat_id)} was taken in ${u.phase} outside its stop`);
		}
		for (const u of uploads.filter((x) => x.upload_id === null && x.phase !== 'training' && x.result !== 'not_open' && x.result !== 'seat_out')) bad.push(`a refusal in ${u.phase}: ${u.result}`);
		const seats = new Set(models.map((m) => String(m.seat_id)));
		for (const seat of seats) {
			const mine = models.filter((m) => m.seat_id === seat).sort((a, b) => Number(a.from_step) - Number(b.from_step));
			const locked = lockSeats.find((l) => l.seat_id === seat);
			if (mine[0] && Number(mine[0].upload_id) !== Number(locked?.upload_id)) bad.push(`${name(seat)} began service on #${mine[0].upload_id}, locked #${locked?.upload_id}`);
			for (const m of mine.slice(1)) {
				const p = pits.find((x) => x.seat_id === seat && Number(x.end_step) === Number(m.from_step));
				if (!p) bad.push(`${name(seat)} switched to #${m.upload_id} at step ${m.from_step}, not at a stop's end`);
				else if (Number(p.resumed_with) !== Number(m.upload_id) && m.upload_id !== locked?.upload_id) bad.push(`${name(seat)} came back on #${m.upload_id}, the stop says #${p.resumed_with}`);
			}
		}
		out.push(check('uploads_after_buzzer', bad.length === 0,
			`${accepted.filter((x) => x.in_pit).length} uploads after the buzzer, each in its seat's own stop; ${models.length} running models, each seat starting on its locked file and changing only where a stop ended`,
			bad.slice(0, 4).join('; ')));
	}

	// 7. In a stop the seat is flattened by the host and its model is not called; stops inside the window.
	const [open, close] = pitWindow(r);
	{
		const bad: string[] = [];
		const perSeat = new Map<string, number>();
		for (const p of pits) {
			perSeat.set(p.seat_id, (perSeat.get(p.seat_id) ?? 0) + 1);
			const startStep = Number(p.start_step);
			const endStep = Number(p.end_step);
			if (startStep < open || startStep >= close) bad.push(`${name(p.seat_id)}'s stop starts at step ${startStep}, the window is ${open} to ${close - 1}`);
			for (const f of fills.filter((x) => (x[1] === p.seat_id || x[2] === p.seat_id) && Number(x[0]) >= startStep && Number(x[0]) < endStep)) {
				if (f[6] !== true || f[1] !== p.seat_id) bad.push(`${name(p.seat_id)} filled at step ${f[0]} in its stop without pit_flatten`);
			}
			// A model's frame runs to the step before the next one took over, a stop included;
			// that it was not called in the stop is the call count below.
		}
		for (const m of models) {
			const steps = Number(m.to_step) - Number(m.from_step) + 1;
			const stopped = pits.filter((p) => p.seat_id === m.seat_id).reduce((a, p) => a + Math.max(0, Math.min(Number(m.to_step) + 1, Number(p.end_step)) - Math.max(Number(m.from_step), Number(p.start_step))), 0);
			if (Number(m.calls) !== steps - stopped) bad.push(`#${m.upload_id} of ${name(m.seat_id)}: ${m.calls} calls over steps ${m.from_step} to ${m.to_step}`);
		}
		for (const f of fills.filter((x) => x[6] === true)) {
			const seat = String(f[1]);
			const inStop = pits.some((p) => p.seat_id === seat && Number(f[0]) >= Number(p.start_step) && Number(f[0]) < Number(p.end_step));
			const out_ = final.seats.find((x) => x.id === seat && x.eliminated);
			if (!inStop && !out_) bad.push(`a pit_flatten fill of ${name(seat)} at step ${f[0]} outside its stop`);
		}
		for (const [seat, n] of perSeat) if (n > r.pitStops) bad.push(`${name(seat)} stopped ${n} times`);
		out.push(check('pit_stops', pits.length > 0 && bad.length === 0,
			`${pits.length} stops (${pits.map((p) => `${name(p.seat_id)} ${p.start_step}–${p.end_step}`).join(', ')}) inside the window, steps ${open} to ${close - 1}, at most ${r.pitStops} a seat; every fill in a stop a host flatten, no model called in one, and every model's calls one a step it ran`,
			bad.slice(0, 4).join('; ') || 'no stops'));
	}

	// 8. Conservation: every check frame and every organizer document.
	{
		const bad: string[] = [];
		const checks = of('si.checks');
		for (const c of checks) if (String(c.cash_sum) !== '0' || Number(c.positions_net) !== 0 || c.ok !== true || c.crowd?.ok !== true) bad.push(`step ${c.step}: cash ${c.cash_sum}, net ${c.positions_net}, crowd ok ${c.crowd?.ok}`);
		const watch = ctx.notes.ledger_watch as unknown as { samples: number; bad: string[] } | undefined;
		if (watch?.bad.length) bad.push(...watch.bad.map((b) => `live: ${b}`));
		out.push(check('conservation', checks.length > 0 && (watch?.samples ?? 0) > 0 && bad.length === 0,
			`${checks.length} check frames with cash summing to 0 and positions netting to 0, the crowd's chips balanced; ${watch?.samples ?? 0} organizer documents balanced, the pool equal to the open stakes in each`,
			bad.slice(0, 4).join('; ') || 'nothing sampled'));
	}

	// 9. Standings recompute from si.result: profit, then locked val, then fewer uploads; the
	// disqualified last.
	const resultRows = ((of('si.result')[0]?.seats ?? []) as Record<string, any>[]).map((x) => ({ seat: String(x.seat_id), profit: BigInt(String(x.profit)), e0: BigInt(String(x.E0)), e1: BigInt(String(x.E1)), idle: BigInt(String(x.idle_paid)) }));
	const winnerId = final.standings.find((x) => x.rank === 1)?.seat_id ?? null;
	{
		const bad: string[] = [];
		const out_ = new Set(final.seats.filter((x) => x.eliminated).map((x) => x.id));
		for (const ev of evs.filter((e) => e.kind === 'disqualified')) out_.add(String(ev.data.seat_id));
		const lockVal = (seat: string) => {
			const l = lockSeats.find((x) => x.seat_id === seat);
			return l && l.val !== null && l.val !== undefined ? Number(l.val) : -Infinity;
		};
		const counted = (seat: string) => accepted.filter((u) => u.seat_id === seat).length;
		for (const x of resultRows) if (x.e1 - x.e0 !== x.profit) bad.push(`${name(x.seat)}: E1 − E0 ≠ profit`);
		const live = resultRows.filter((x) => !out_.has(x.seat));
		const cmp = (a: (typeof live)[number], b: (typeof live)[number]) => (a.profit !== b.profit ? (a.profit > b.profit ? -1 : 1) : lockVal(b.seat) - lockVal(a.seat) || counted(a.seat) - counted(b.seat));
		const order = [...live].sort(cmp).map((x) => x.seat);
		const theirs = [...final.standings].sort((a, b) => Number(a.rank) - Number(b.rank)).map((x) => x.seat_id);
		for (const [i, seat] of order.entries()) {
			if (theirs[i] !== seat) {
				const a = live.find((x) => x.seat === seat)!;
				const b = live.find((x) => x.seat === theirs[i]);
				if (!b || cmp(a, b) !== 0) bad.push(`place ${i + 1}: ${name(theirs[i])}, recomputed ${name(seat)}`);
			}
		}
		for (const seat of theirs.slice(order.length)) if (!out_.has(seat)) bad.push(`${name(seat)} ranked among the disqualified`);
		for (const row of result?.rows ?? []) {
			const mine = resultRows.find((x) => x.seat === row.seat_id);
			if (!mine || Math.abs(credits(mine.profit) - Number(row.score)) > 0.006) bad.push(`${name(row.seat_id)}: score ${row.score}, si.result ${mine ? credits(mine.profit) : '?'}`);
		}
		out.push(check('standings', resultRows.length > 0 && bad.length === 0,
			`${theirs.length} places recomputed from si.result (E1 − E0 the profit, ties by locked val then fewer uploads), the disqualified last; every result row's score its profit`,
			bad.slice(0, 4).join('; ') || 'no result frame'));
	}

	// 10. One winner everywhere.
	{
		const ended = evs.find((e) => e.kind === 'stage_ended');
		const top = result?.rows.find((x) => x.rank === 1)?.seat_id;
		const ones = final.standings.filter((x) => x.rank === 1).length;
		out.push(check('one_winner', ones === 1 && ended?.data.winner === winnerId && top === winnerId && summary.winner === winnerId,
			`${name(winnerId)} wins (${ended?.text}); the end event, results, summary and standings agree`,
			`end event ${name(ended?.data.winner)}, standings ${name(winnerId)} (${ones} at rank 1), results ${name(top)}, summary ${name(summary.winner)}`));
	}

	// 11. The crowd's pool, replayed from its frames: stakes on the winner share it pro rata, and
	// with none on the winner every stake goes back; the odds on screen mean that.
	{
		const bad: string[] = [];
		const crowd = of('si.crowd');
		let pool = 0;
		let open_: { spectator: string; seat: string; stake: number }[] = [];
		let backs = 0;
		let staked = 0;
		let payout: Record<string, any> | null = null;
		for (const c of crowd) {
			if (c.kind === 'back') {
				backs++;
				staked += Number(c.stake);
				pool += Number(c.stake);
				open_.push({ spectator: String(c.spectator_id), seat: String(c.seat_id), stake: Number(c.stake) });
				if (Number(c.pool) !== pool) bad.push(`backing ${c.backing_id}: pool ${c.pool}, replayed ${pool}`);
			} else if (c.kind === 'refund') {
				const back = open_.filter((b) => b.seat === c.seat_id);
				const want: Record<string, number> = {};
				for (const b of back) want[b.spectator] = (want[b.spectator] ?? 0) + b.stake;
				if (JSON.stringify(Object.entries(want).sort()) !== JSON.stringify(Object.entries(c.refunds as Record<string, number>).map(([k, v]) => [k, Number(v)]).sort())) bad.push(`the refund for ${name(c.seat_id)}: ${JSON.stringify(c.refunds)}, the stakes ${JSON.stringify(want)}`);
				open_ = open_.filter((b) => b.seat !== c.seat_id);
				pool -= back.reduce((a, b) => a + b.stake, 0);
				staked -= back.reduce((a, b) => a + b.stake, 0);
			} else if (c.kind === 'payout') {
				payout = c;
				if (Number(c.pool) !== pool) bad.push(`payout pool ${c.pool}, replayed ${pool}`);
				if ((c.winner ?? null) !== winnerId) bad.push(`paid on ${name(c.winner)}, the winner is ${name(winnerId)}`);
				const winning = open_.filter((b) => b.seat === winnerId);
				const total = winning.reduce((a, b) => a + b.stake, 0);
				const want: Record<string, number> = {};
				if (total > 0) for (const b of winning) want[b.spectator] = (want[b.spectator] ?? 0) + Math.floor((pool * b.stake) / total);
				else for (const b of open_) want[b.spectator] = (want[b.spectator] ?? 0) + b.stake;
				const paid = Object.fromEntries(Object.entries((c.paid ?? {}) as Record<string, number>).map(([k, v]) => [k, Number(v)]));
				const refunded = Object.fromEntries(Object.entries((c.refunded ?? {}) as Record<string, number>).map(([k, v]) => [k, Number(v)]));
				const got = total > 0 ? paid : refunded;
				if (JSON.stringify(Object.entries(want).sort()) !== JSON.stringify(Object.entries(got).sort())) bad.push(`${total > 0 ? 'paid' : 'refunded'} ${JSON.stringify(got)}, replayed ${JSON.stringify(want)}`);
				const sum = Object.values(got).reduce((a, b) => a + b, 0);
				if (Number(c.remainder) !== pool - sum) bad.push(`remainder ${c.remainder}, replayed ${pool - sum}`);
				// The odds the winner's backers were shown at the buzzer, against what a chip earned.
				if (total > 0) {
					const odds = pool / total;
					for (const b of winning) {
						const each = Math.floor((pool * b.stake) / total);
						if (each > b.stake * odds + 1e-9 || each < b.stake * odds - 1) bad.push(`a stake of ${b.stake} earned ${each} at odds ${odds.toFixed(2)}`);
					}
				}
			}
		}
		if (!payout && staked > 0) bad.push('no payout frame');
		if (Number(summary.crowd?.staked) !== staked) bad.push(`the summary says ${summary.crowd?.staked} staked, the frames ${staked}`);
		bad.push(...s.oddsBad.map((x) => `odds on screen: ${x}`));
		const paidTo = Object.keys((payout?.paid ?? {}) as Record<string, number>);
		const seenWon = [...s.wonSeen.entries()].map(([n, w]) => `${n} ${w}`);
		if (paidTo.length > 0 && seenWon.length === 0) bad.push('the paid backers never saw their winnings in their own documents');
		const paidEv = evs.find((e) => e.kind === 'backing_paid');
		ctx.notes.crowd = { backs, staked, pool: payout ? Number(payout.pool) : 0, paid: (payout?.paid ?? {}) as Json, refunded: (payout?.refunded ?? {}) as Json, remainder: payout ? Number(payout.remainder) : 0, event: paidEv?.text ?? null, seen_won: seenWon, odds_docs: s.oddsSeen, by_seat: Object.fromEntries([...new Set(open_.map((b) => b.seat))].map((seat) => [name(seat), open_.filter((b) => b.seat === seat).reduce((a, b) => a + b.stake, 0)])) } as unknown as Json;
		out.push(check('crowd_pool', backs > 0 && bad.length === 0,
			`${backs} backings (${staked} chips) replayed: pool ${payout?.pool}; ${paidTo.length ? `${paidTo.length} who backed ${name(winnerId)} paid pro rata (${Object.values((payout?.paid ?? {}) as Record<string, number>).reduce((a, b) => a + Number(b), 0)} chips), remainder ${payout?.remainder} to the house` : 'nobody backed the winner: every stake refunded'}; seen in their own documents: ${seenWon.join(', ') || 'none'}; odds on screen the pool over each seat's stakes in ${s.oddsSeen} documents (“${paidEv?.text ?? ''}”)`,
			bad.slice(0, 4).join('; ') || 'nobody backed'));
	}

	// 12. The pauses.
	{
		const notes = (ctx.notes.pauses ?? []) as unknown as PauseNote[];
		const phases = ctx.record.filter((f) => f.kind === 'phase_changed').map((f) => ({ seq: f.seq, body: f.body as { by?: string; to?: string } }));
		const bad: string[] = [];
		for (const where of ['training', 'service'] as const) {
			const p = notes.find((x) => x.where === where);
			if (!p || !p.held || !p.held_late || !p.after || !p.before) {
				bad.push(`no pause sampled in ${where}`);
				continue;
			}
			const { held, held_late: late, after } = p;
			if (held.clock_ms !== late.clock_ms) bad.push(`${where}: the clock moved while paused (${held.clock_ms} → ${late.clock_ms})`);
			if (held.next_tasting_ms !== late.next_tasting_ms || held.k !== late.k) bad.push(`${where}: the tasting clock moved while paused`);
			if (where === 'training') {
				if (held.gap_ms === null || held.gap_ms !== late.gap_ms) bad.push(`training: the upload gap moved while paused (${held.gap_ms} → ${late.gap_ms})`);
				// After the resume the gap counts on from where it held, in show time.
				if (held.gap_ms !== null && after.gap_ms !== null && held.gap_ms > 0) {
					const ran = after.clock_ms - held.clock_ms;
					const expect = Math.max(0, held.gap_ms - ran);
					if (Math.abs(after.gap_ms - expect) > 600) bad.push(`training: the gap after the resume is ${after.gap_ms} ms, ${expect} expected`);
				}
				if (!/409 conflict paused/.test(p.refused)) bad.push(`training: an upload while paused got ${p.refused}`);
			} else {
				if (held.step !== late.step || held.mark_points !== late.mark_points || held.profit_points !== late.profit_points || held.profits.join() !== late.profits.join()) bad.push(`service: steps ran while paused (step ${held.step} → ${late.step})`);
				if (!/409 conflict paused/.test(p.refused)) bad.push(`service: a pit stop while paused got ${p.refused}`);
				if (!(after.step !== null && held.step !== null && after.step > held.step)) bad.push('service: no step ran after the resume');
			}
			if (!(after.clock_ms > late.clock_ms)) bad.push(`${where}: the clock did not run on after the resume`);
		}
		const pausedAt = phases.filter((f) => f.body.to === 'paused');
		for (const pz of pausedAt) {
			const resumed = phases.find((f) => f.seq > pz.seq && f.body.by === 'resume');
			if (!resumed) bad.push('a pause with no resume on the record');
			else {
				const inside = ctx.record.filter((f) => f.seq > pz.seq && f.seq < resumed.seq && f.kind === 'game');
				if (inside.length) bad.push(`${inside.length} game frames while paused (${(inside[0]!.body as { kind?: string }).kind})`);
			}
		}
		if (pausedAt.length < 2) bad.push(`${pausedAt.length} pauses on the record`);
		const t = notes.find((x) => x.where === 'training');
		const v = notes.find((x) => x.where === 'service');
		out.push(check('pauses_hold', bad.length === 0,
			`paused in training at ${Math.round((t?.held?.clock_ms ?? 0) / 1000)} s (tasting ${t?.held?.k}, next in ${t?.held?.next_tasting_ms} ms, the sprinter's gap ${t?.held?.gap_ms} ms) and in service at step ${v?.held?.step}, about six seconds each: clock, tasting clock, upload gap, steps, series and profits held, no game frame while paused; an upload (${t?.refused}) and a pit stop (${v?.refused}) sent while paused refused; both ran on after the resume`,
			bad.slice(0, 5).join('; ')));
	}

	// 13. Every deliberate mistake got the error it expected; the ruling and the disqualification.
	{
		const wrong = s.attempts.filter((a) => !(a.got === a.expect || a.got.startsWith(a.expect)));
		const errors = [...new Set(s.attempts.map((a) => a.expect).filter((e) => !['ok', '401', '403'].includes(e)))].sort();
		const failedCodes = [...new Set(of('si.check').filter((c) => c.status === 'failed').map((c) => String(c.code)))].sort();
		ctx.notes.mistakes = s.attempts as unknown as Json;
		const game = ['bad_stake', 'bad_step', 'betting_closed', 'dark', 'forbidden', 'in_pit', 'insufficient', 'no_stops_left', 'no_upload', 'not_in_pit', 'not_open', 'not_service', 'not_training', 'pit_closed', 'seat_out', 'too_soon', 'unknown_action', 'unknown_seat', 'upload_limit', 'bad_text'];
		const missing = game.filter((e) => !errors.includes(e));
		const checksMissing = ['not_a_model', 'over_cap', 'slow'].filter((c) => !failedCodes.includes(c));
		out.push(check('bad_actions_refused', wrong.length === 0 && missing.length === 0 && checksMissing.length === 0,
			`${s.attempts.length} deliberate mistakes by the heckler, Burnt Toast, the pitter, No Show and the organizer, each answered as expected; errors drawn: ${errors.join(', ')}; failed checks: ${failedCodes.join(', ')}. Not reachable over HTTP: bad_file (the host refuses another slot first)`,
			[...wrong.map((a) => `${a.who}: ${a.what}: expected ${a.expect}, got ${a.got}`), ...(missing.length ? [`never drawn: ${missing.join(', ')}`] : []), ...(checksMissing.length ? [`no failed check ${checksMissing.join(', ')}`] : [])].slice(0, 5).join('; ')));
		const ruling = evs.find((e) => e.kind === 'ruling' && e.text.startsWith('Kitchens are open'));
		const dq = evs.find((e) => e.kind === 'disqualified');
		out.push(check('ruling', !!ruling && !!dq, `the organizer's ruling at ${Math.round((ruling?.at_ms ?? 0) / 1000)} s and “${dq?.text}” are on the record`, `ruling ${!!ruling}, disqualification ${!!dq}`));
	}

	// 14. The dark seat never beats a kitchen that made money; the pitter against the stayer.
	{
		const dark = lockSeats.filter((l) => l.upload_id === null).map((l) => String(l.seat_id));
		const rank = (seat: string) => Number(final.standings.find((x) => x.seat_id === seat)?.rank ?? 99);
		const bad: string[] = [];
		for (const d of dark) for (const x of resultRows.filter((y) => y.profit > 0n && !dark.includes(y.seat))) if (rank(x.seat) > rank(d)) bad.push(`${name(d)} (dark) ranks above ${name(x.seat)} at ${signed(credits(x.profit))}`);
		out.push(check('dark_seat', bad.length === 0, `${dark.map(name).join(', ') || 'nobody'} dark, ranked below every kitchen that made money`, bad.join('; ')));
	}

	// ---- Numbers for the summary and the report.
	const pitterSeat = s.seated.find((x) => 'team' in x.slot && x.slot.team === 'pitter')?.seat_id;
	const stayerSeat = s.seated.find((x) => 'team' in x.slot && x.slot.team === 'stayer')?.seat_id;
	const twist = (ctx.notes.ingredient as { twist?: { kind: string; step: number } | null } | undefined)?.twist ?? null;
	const profitPoints = (ctx.record.length ? frames : []) && null;
	void profitPoints;
	const rows = (result?.rows ?? []) as { seat_id: string; rank: number; score: number; headline: string; detail: Record<string, any> }[];
	const seatsTable = s.seated.map((x) => {
		const row = rows.find((y) => y.seat_id === x.seat_id);
		const mine = uploads.filter((u) => u.seat_id === x.seat_id);
		const passed = mine.filter((u) => u.upload_id !== null && checksBy.get(Number(u.upload_id))?.status === 'passed').length;
		const failedOnes = mine.filter((u) => u.upload_id !== null && checksBy.get(Number(u.upload_id))?.status === 'failed').map((u) => checksBy.get(Number(u.upload_id))?.code);
		const refused = mine.filter((u) => u.upload_id === null).map((u) => u.result);
		const l = lockSeats.find((y) => y.seat_id === x.seat_id);
		const pit = pits.find((p) => p.seat_id === x.seat_id);
		return {
			seat: x.seat_id,
			name: x.name,
			rank: row?.rank ?? null,
			uploads: { passed, failed: failedOnes, refused },
			val_at_buzzer: l?.val ?? null,
			profit_at_twist: row?.detail?.profit_at_twist ?? null,
			profit: row?.score ?? null,
			pit: pit ? { called: pit.called_step, start: pit.start_step, end: pit.end_step, uploads: pit.uploads, resumed_with: pit.resumed_with, profit_before: row?.detail?.pit?.profit_before ?? null, profit_after: row?.detail?.pit?.profit_after ?? null } : null,
			slowest_call_us: row?.detail?.slowest_call_us ?? null,
			slowest_call_step: row?.detail?.slowest_call_step ?? null,
			faults: row?.detail?.faults ?? null
		};
	});
	ctx.notes.seats = seatsTable as unknown as Json;
	const slowestCheck = [...checksBy.values()].sort((a, b) => Number(b.ms) - Number(a.ms))[0];
	ctx.notes.slowest = {
		check_ms: slowestCheck ? Number(slowestCheck.ms) : null,
		check_upload: slowestCheck ? `#${slowestCheck.upload_id} ${name(accepted.find((u) => Number(u.upload_id) === Number(slowestCheck.upload_id))?.seat_id)} ${slowestCheck.status}${slowestCheck.code ? ` ${slowestCheck.code}` : ''}` : null,
		slowest_passing_check_ms: Math.max(0, ...[...checksBy.values()].filter((c) => c.status === 'passed').map((c) => Number(c.ms))),
		qualify_call_us: Math.max(0, ...[...checksBy.values()].filter((c) => c.status === 'passed').map((c) => Number(c.qualify?.slowest_us ?? 0))),
		model_call_us: Math.max(0, ...rows.map((x) => Number(x.detail?.slowest_call_us ?? 0))),
		train_ms: { count: s.trainMs.length, slowest: Math.max(0, ...s.trainMs) }
	} as unknown as Json;
	// The pitter against its twin that never stopped.
	if (pitterSeat && stayerSeat) {
		const p = pits.find((x) => x.seat_id === pitterSeat);
		const pr = rows.find((x) => x.seat_id === pitterSeat);
		const sr = rows.find((x) => x.seat_id === stayerSeat);
		const profitSeries = await profitAt(ctx, [pitterSeat, stayerSeat], Number(p?.called_step ?? 0));
		const gain = pr && sr && profitSeries ? pr.score - profitSeries[0]! - (sr.score - profitSeries[1]!) : null;
		ctx.notes.pit_vs_stay = {
			twist: twist as Json,
			called_step: (p?.called_step ?? null) as Json,
			after_twist: twist && p ? Number(p.called_step) > Number(twist.step) : null,
			end_step: (p?.end_step ?? null) as Json,
			retrain_ms: s.pitter.retrain_ms,
			pitter: pr?.score ?? null,
			stayer: sr?.score ?? null,
			gain_from_the_call: gain === null ? null : r2(gain),
			paid: gain === null ? null : gain > 0
		} as unknown as Json;
	}
	ctx.notes.uploads_sent = s.sent as unknown as Json;
	ctx.notes.winner = { seat: name(winnerId), headline: rows.find((x) => x.rank === 1)?.headline ?? null } as unknown as Json;
	return out;
}

/** Each seat's profit at a step, read from the `profit` series in the record's documents: a point
 *  every ten steps, so the nearest point at or before it. */
async function profitAt(ctx: Ctx, seats: string[], step: number): Promise<number[] | null> {
	const doc = ctx.feed.doc as DocLike;
	const points = (doc?.series?.profit ?? []) as number[][];
	const pub = pubOf(doc);
	if (!pub || !points.length) return null;
	const index = Math.max(0, Math.floor(step / 10) - 1);
	const point = points[Math.min(index, points.length - 1)]!;
	return seats.map((seat) => {
		const i = pub.seats.findIndex((x) => x.seat_id === seat);
		return Number(point[1 + i] ?? 0);
	});
}

// ---- Determinism: quick_test twice ----------------------------------------------------------------

const SAME = ['si.upload', 'si.taste', 'si.lock', 'si.pit', 'si.fills', 'si.actions'];

async function determinism(ctx: Ctx): Promise<CheckResult[]> {
	const name = 'determinism';
	const api = ctx.api;
	const game = ctx.catalog.games.find((g) => g.id === 'secret_ingredient');
	const preset = game?.presets.find((p) => p.id === 'quick_test');
	if (!preset) return [fail(name, 'the server has no quick_test preset')];
	const settings: Settings = { ...preset.settings, seed: `harness-determinism-${ctx.opts.seed}` };
	const started = Date.now();
	const play = async (label: string, pauses: boolean) => {
		const created = await api.createMatch({ name: `${label} (determinism)`, game: 'secret_ingredient', settings, tags: ['harness', 'determinism'] });
		const id = created.id;
		await api.action(id, 'open_registration');
		for (const [n, house] of HOUSE_FIVE) await api.addSeat(id, { name: n, kind: 'house', house_id: house });
		const feed = new Feed(api.base, id, { label: `determinism:${label}`, token: api.adminKey });
		await feed.whenReady();
		await api.action(id, 'lock');
		await api.action(id, 'start');
		const r = rulesOf(settings);
		const paused: string[] = [];
		const deadline = Date.now() + scenario.stageTimeoutMs(settings);
		const pauseOnce = async (test: () => boolean, what: string) => {
			while (Date.now() < deadline && feed.match?.phase !== 'finished' && !test()) await Bun.sleep(25);
			if (feed.match?.phase !== 'running') return;
			await api.action(id, 'pause');
			await Bun.sleep(2500);
			await api.action(id, 'resume');
			paused.push(what);
		};
		if (pauses) {
			await pauseOnce(() => ((feed.doc as DocLike)?.clock_ms ?? 0) >= r.reveal + Math.round(r.training / 2), 'training');
			await pauseOnce(() => (pubOf(feed.doc as DocLike)?.market?.step ?? 0) >= Math.round(r.steps * 0.6), 'service');
		}
		while (feed.match?.phase !== 'finished' && feed.match?.phase !== 'cancelled') {
			if (Date.now() > deadline) throw new Error(`${label} overran its timeout`);
			await Bun.sleep(200);
		}
		feed.close();
		const view = await api.adminMatch(id);
		const text = await api.record(id);
		const chain = verifyRecord(text);
		const frames = gameFrames(text.split('\n').filter(Boolean).map((line) => JSON.parse(line)) as RecordFrame[]);
		return { id, view, chain, frames, paused };
	};
	try {
		const [a, b] = await Promise.all([play('first', false), play('second, paused twice', true)]);
		const bad: string[] = [];
		if (!a.chain.ok || !b.chain.ok) bad.push('a record does not verify');
		const counts: string[] = [];
		for (const kind of SAME) {
			const x = a.frames.filter((f) => f.kind === kind).map((f) => JSON.stringify(f.body));
			const y = b.frames.filter((f) => f.kind === kind).map((f) => JSON.stringify(f.body));
			counts.push(`${x.length} ${kind}`);
			const at = x.findIndex((v, i) => v !== y[i]);
			// A quick_test may draw no stop (the sous-chef stops only on a fall), so pit frames may be none.
			if ((!x.length && kind !== 'si.pit') || x.length !== y.length || at >= 0) bad.push(`${kind}: ${x.length} against ${y.length} frames${at >= 0 ? `, first difference at frame ${at + 1}` : ''}`);
		}
		if (JSON.stringify(a.view.standings) !== JSON.stringify(b.view.standings)) bad.push('the standings differ');
		if (b.paused.length < 2) bad.push(`the second match paused only in ${b.paused.join(', ') || 'nothing'}`);
		const winner = a.view.module_results[0]?.rows.find((x) => x.rank === 1);
		ctx.notes.determinism = { matches: [a.id, b.id], seconds: Math.round((Date.now() - started) / 1000), paused: b.paused, winner: winner ? `${a.view.seats.find((x) => x.id === winner.seat_id)?.name}: ${winner.headline}` : null } as unknown as Json;
		return [check(name, bad.length === 0,
			`two quick_test matches of the five house kitchens with one seed, the second paused in training and in service: ${counts.join(', ')} and the standings equal byte for byte`,
			bad.slice(0, 4).join('; '))];
	} catch (error) {
		return [fail(name, `the determinism matches failed: ${(error as Error).message}`)];
	}
}

// ---- The archive -------------------------------------------------------------------------------------

function archiveCheck(ctx: Ctx): CheckResult {
	const size = (dir: string): number => {
		if (!existsSync(dir)) return 0;
		if (!statSync(dir).isDirectory()) return statSync(dir).size;
		let total = 0;
		for (const entry of readdirSync(dir)) {
			const path = join(dir, entry);
			const info = statSync(path);
			total += info.isDirectory() ? size(path) : /^video|^\.video/.test(entry) ? 0 : info.size;
		}
		return total;
	};
	const mb = (b: number) => Math.round((b / 1e6) * 10) / 10;
	// What is published with the match: the server's archive of it, the copy a deployment keeps
	// in its bucket (record, replay, media with every upload).
	const matchDir = join(ctx.dir, 'archive', 'matches', ctx.matchId);
	const parts: Record<string, number> = {};
	for (const entry of existsSync(matchDir) ? readdirSync(matchDir) : []) parts[entry] = size(join(matchDir, entry));
	const total = Object.values(parts).reduce((a, b) => a + b, 0);
	const uploads = existsSync(join(matchDir, 'media')) ? readdirSync(join(matchDir, 'media')).filter((n) => n.startsWith('upload-')) : [];
	const uploadsBytes = uploads.reduce((a, n) => a + statSync(join(matchDir, 'media', n)).size, 0);
	// The run folder as kept, without the video and the started server's working directory
	// (removed when the server stops); it holds the archive above plus the harness's own copies.
	const runFolder = readdirSync(ctx.dir).filter((n) => n !== 'server-data' && !/^video/.test(n)).reduce((a, n) => a + size(join(ctx.dir, n)), 0);
	ctx.notes.archive = { match_mb: mb(total), parts_mb: Object.fromEntries(Object.entries(parts).map(([k, v]) => [k, mb(v)])), uploads: uploads.length, uploads_mb: mb(uploadsBytes), run_folder_mb: mb(runFolder) } as unknown as Json;
	const top = Object.entries(parts).sort((a, b) => b[1] - a[1]).slice(0, 3).map(([k, v]) => `${k} ${mb(v)} MB`);
	return check('archive_size', total > 0 && total < 60e6,
		`the match's archive without the video is ${mb(total)} MB (${top.join(', ')}; ${uploads.length} upload files, ${mb(uploadsBytes)} MB); the whole run folder without the video ${mb(runFolder)} MB`,
		total ? `the match's archive without the video is ${mb(total)} MB, over 60 MB: ${top.join(', ')}` : 'no archive of the match');
}

void UNITS;
void Api;
