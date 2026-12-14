// One run of one scenario: start (or attach to) a server, create the match, seat the simulated
// teams, record the spectator page, drive every stage, check the result and write the artefacts.
// Artefacts are written whatever happens; the exit code says whether every check passed.

import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { Api, ApiFailure } from './api.ts';
import { checkFeeds, checkFinished, checkPage, checkRecord, checkReplay, checkWinner, parseReplay, type ParsedReplay } from './checks.ts';
import type { Catalog, FeedMessage, GameInfo, Json, MatchAdminView, Settings } from './contract.ts';
import { Crowd } from './crowd.ts';
import { Feed } from './feed.ts';
import { writeGallery } from './gallery.ts';
import { Llm } from './llm.ts';
import { Log, scrub } from './log.ts';
import { verifyRecord, type ChainCheck } from './record.ts';
import { Recorder, type PageProblems } from './recorder.ts';
import { rng } from './rng.ts';
import { claimRunDir, stamp } from './rundir.ts';
import type { CheckResult, Ctx, MomentEvent, PuppetCtx, RunOptions, Scenario } from './scenario.ts';
import { attachServer, REPO, startServer, type ServerHandle } from './server.ts';
import type { RunSummary } from './summary.ts';

export const RUNS = join(REPO, 'runs');

export interface RunFlags {
	server: string | null;
	keep: boolean;
}

/** Things to undo if the process is interrupted. */
const cleanups = new Set<() => Promise<void>>();
let interrupted = false;
process.on('SIGINT', async () => {
	if (interrupted) process.exit(130);
	interrupted = true;
	console.log('\ninterrupted: stopping the server and the browser');
	for (const c of cleanups) await c().catch(() => {});
	process.exit(130);
});

export async function runScenario(scenario: Scenario, opts: RunOptions, flags: RunFlags): Promise<{ passed: boolean; dir: string }> {
	const started = new Date();
	const dir = claimRunDir(join(RUNS, opts.game), stamp(started));
	mkdirSync(join(dir, 'shots'), { recursive: true });
	const log = new Log();
	log.to(join(dir, 'harness.log'));
	log.line(`run ${opts.game} preset ${opts.preset} → ${dir}`);

	const t0 = performance.now();
	let setupMs = 0;
	let matchStart = 0;
	const stageTimes: number[] = [];
	const checks: CheckResult[] = [];
	let error: string | null = null;
	let server: ServerHandle | null = null;
	let recorder: Recorder | null = null;
	let problems: (PageProblems & { pov: PageProblems | null }) | null = null;
	let crowd: Crowd | null = null;
	const feeds: Feed[] = [];
	let publicFeed: Feed | null = null;
	let final: MatchAdminView | null = null;
	let chain: ChainCheck | null = null;
	let replay: ParsedReplay | null = null;
	let replayRaw: string | null = null;
	let settings: Settings = {};
	let catalog: Catalog | null = null;
	let ctx: Ctx | null = null;
	let status: { revision: string | null; version: string } | null = null;
	const llm = new Llm();
	const writerUsed = { any: false };
	let stopping = false;
	const puppetRuns: Promise<void>[] = [];

	const stopAll = async () => {
		stopping = true;
		crowd?.stop();
		if (recorder?.active) problems = await recorder.stop().catch(() => null);
		for (const f of feeds) f.close();
		await server?.stop();
	};
	cleanups.add(stopAll);

	try {
		server = flags.server ? await attachServer(flags.server) : await startServer(dir, log);
		const api = new Api(server.url, server.adminKey);
		const st = await api.status();
		status = { revision: st.revision, version: st.version };
		if (st.admin_auth === 'required' && !server.adminKey) throw new Error('the server needs an organizer key: set BOTSHOT_ADMIN_KEY');
		catalog = await api.catalog();
		const game = catalog.games.find((g) => g.id === opts.game) as GameInfo | undefined;
		if (!game) throw new Error(`the server does not offer the game ${opts.game}; it has ${catalog.games.map((g) => g.id).join(', ')}`);
		settings = scenario.settings(opts, catalog, game);
		log.line(`settings: ${JSON.stringify(settings)}`);

		const body = { name: `Harness ${opts.game} ${stamp(started)}`, game: opts.game, settings, tags: ['harness'] };
		const created = await api.createMatch(body).catch(async (e) => {
			// A server from before section 8 refuses the `tags` field; the match is still worth running.
			if (e instanceof ApiFailure && e.status === 400 && /tags/.test(e.message)) {
				log.line('the server does not take match tags; creating the match without them');
				const { tags: _, ...untagged } = body;
				return api.createMatch(untagged);
			}
			throw e;
		});
		const matchId = created.id;
		log.line(`match ${matchId} created (${created.stage_count} stages)`);
		let opened = await api.action(matchId, 'open_registration');

		publicFeed = new Feed(server.url, matchId, { label: 'public', keep: true });
		const adminFeed = new Feed(server.url, matchId, { label: 'admin', token: server.adminKey });
		feeds.push(publicFeed, adminFeed);
		await Promise.all([publicFeed.whenReady(), adminFeed.whenReady()]);

		// Phase changes come from the organizer's feed; a poll backs it up.
		let current = { phase: opened.phase as string, stage: opened.stage };
		const phaseListeners = new Set<() => void>();
		const onPhase = (phase: string, stage: number) => {
			if (phase === current.phase && stage === current.stage) return;
			current = { phase, stage };
			log.line(`phase ${phase} (stage ${stage + 1})`);
			for (const l of phaseListeners) l();
			if (ctx) handleMoment({ kind: 'phase', phase, stage, match: adminFeed.match! });
		};
		adminFeed.options.onMessage = (msg) => {
			if ((msg.type === 'match' || msg.type === 'snapshot') && msg.match) onPhase(msg.match.phase, msg.match.stage);
		};

		const shotNames = new Set<string>();
		const handleMoment = (event: MomentEvent) => {
			if (!recorder?.active || !ctx) return;
			const asked = scenario.moment?.(event, ctx) ?? null;
			for (const name of Array.isArray(asked) ? asked : asked ? [asked] : []) {
				if (shotNames.has(name) || shotNames.size >= 40) continue;
				shotNames.add(name);
				// `<view>:<name>` is a still of one of the scenario's other pages.
				const [viewId, still] = name.includes(':') ? (name.split(':', 2) as [string, string]) : [undefined, name];
				// Give the page a moment to draw what just arrived.
				setTimeout(() => recorder?.shot(still, viewId), 700);
			}
		};
		publicFeed.options.onMessage = (msg) => {
			if (ctx && msg.type !== 'snapshot' && msg.type !== 'match') handleMoment({ kind: 'feed', msg: msg as { type: string } });
		};

		const untilPhase = async (phases: string[], timeoutMs: number): Promise<MatchAdminView> => {
			const deadline = Date.now() + timeoutMs;
			while (true) {
				if (phases.includes(current.phase)) return api.adminMatch(matchId);
				if (Date.now() > deadline) throw new Error(`waited ${Math.round(timeoutMs / 1000)} s for ${phases.join('/')}; the match is ${current.phase}`);
				await new Promise<void>((resolve) => {
					const t = setTimeout(done, 1000);
					function done() {
						clearTimeout(t);
						phaseListeners.delete(done);
						resolve();
					}
					phaseListeners.add(done);
				});
				if (!phases.includes(current.phase)) {
					const m = await api.adminMatch(matchId);
					onPhase(m.phase, m.stage);
				}
			}
		};

		ctx = {
			api,
			catalog,
			game,
			opts,
			rng: rng(opts.seed),
			llm: llm.configured ? llm : null,
			log,
			matchId,
			dir,
			settings,
			joinCode: opened.join_code,
			seats: [],
			feed: publicFeed,
			admin: () => api.adminMatch(matchId),
			notes: {},
			record: [],
			// Wakes early when the run is stopping, so puppets never hold up the end of a run.
			sleep: async (ms) => {
				const until = Date.now() + ms;
				while (Date.now() < until && !stopping) await Bun.sleep(Math.min(250, until - Date.now()));
			},
			untilPhase,
			done: () => stopping || current.phase === 'finished' || current.phase === 'cancelled',
			crowd: () => crowd?.stats ?? null,
			phoneShot: async (name, spectator) => {
				if (recorder?.active) await recorder.spectatorPhone(name, api.base, matchId, spectator);
			}
		};
		if (!llm.configured) log.line('no BOTSHOT_LLM_URL: entries use canned texts');

		await scenario.setup(ctx);
		writerUsed.any = llm.usage.calls > 0;
		log.line(`seated ${ctx.seats.length}: ${ctx.seats.map((s) => s.name).join(', ')}`);
		for (const seat of ctx.seats) {
			if (!seat.token) continue;
			const f = new Feed(server.url, matchId, { label: `seat:${seat.name}`, token: seat.token });
			feeds.push(f);
			await f.whenReady();
		}

		const crowdSize = opts.crowd ?? scenario.defaultCrowd;
		if (crowdSize > 0) {
			crowd = new Crowd(api, matchId, crowdSize, !!game.crowd, scenario.crowd, ctx.rng.fork('crowd'), log);
			if (game.crowd && !scenario.crowd) log.warn('the game has a crowd but the scenario gives it nothing to do: spectators only watch');
			await crowd.start();
		}

		if (opts.video) {
			recorder = new Recorder(dir, log);
			const pov = opts.pov === 'admin' && server.adminKey
				? ({ kind: 'admin', key: server.adminKey } as const)
				: opts.pov === 'seat' && ctx.seats.find((s) => s.token)
					? ({ kind: 'seat', token: ctx.seats.find((s) => s.token)!.token! } as const)
					: null;
			await recorder.start(server.url, matchId, pov, { phone: !!opts.phone });
			for (const view of scenario.views?.(ctx) ?? []) await recorder.addView(server.url, view, server.adminKey);
			// Let the lobby be seen for a moment before the first stage.
			await Bun.sleep(3000);
			await recorder.shot('lobby');
		}

		setupMs = performance.now() - t0;
		matchStart = performance.now();
		const stageCount = (await api.adminMatch(matchId)).stage_count;
		const middle = Math.floor((stageCount - 1) / 2);
		let puppetsStarted = false;

		for (let stage = 0; stage < 32; stage++) {
			let view = await api.adminMatch(matchId);
			if (view.phase === 'finished' || view.phase === 'cancelled') break;
			if (view.phase === 'registration' || view.phase === 'intermission') {
				try {
					view = await api.action(matchId, 'lock');
				} catch (e) {
					const blockers = (await api.adminMatch(matchId)).blockers;
					throw new Error(`lock refused: ${(e as Error).message}${blockers.length ? `; blockers: ${blockers.join('; ')}` : ''}`);
				}
			}
			await untilPhase(['locked'], 30_000);
			const stageStarted = performance.now();
			await api.action(matchId, 'start');
			log.line(`stage ${view.stage + 1} of ${view.stage_count} started`);
			if (!puppetsStarted && scenario.puppets) {
				puppetsStarted = true;
				for (const puppet of scenario.puppets(ctx)) puppetRuns.push(startPuppet(puppet, ctx, server, feeds, log));
			}
			if (view.stage === middle && recorder) {
				const thisStage = view.stage;
				setTimeout(() => {
					if (current.stage === thisStage && (current.phase === 'running' || current.phase === 'paused')) recorder?.poster();
				}, scenario.posterDelayMs?.(settings) ?? 15_000);
			}
			const after = await untilPhase(['intermission', 'finished', 'cancelled'], scenario.stageTimeoutMs(settings));
			stageTimes.push(Math.round(performance.now() - stageStarted));
			log.line(`stage ${view.stage + 1} ended in ${(stageTimes.at(-1)! / 1000).toFixed(1)} s: ${after.phase}`);
			if (after.phase === 'intermission' && scenario.between) {
				await Bun.sleep(2500); // the results on screen for a moment before the rewrite window
				await scenario.between(ctx, view.stage);
			}
			if (after.phase !== 'intermission') break;
		}

		final = await api.adminMatch(matchId);
		if (final.phase === 'finished' && recorder) {
			// The last banners play out, then the final results stay on screen for five seconds,
			// as an audience would see them.
			await Bun.sleep(2000);
			await recorder.quiet(25_000);
			await recorder.shot('final');
			for (const id of recorder.viewIds) await recorder.shot('final', id);
			await Bun.sleep(3000);
			if (!recorder.posterTaken) await recorder.poster();
		}
	} catch (e) {
		error = scrub(e instanceof Error ? e.message : String(e));
		log.line(`error: ${error}`);
		if (recorder?.active && !recorder.posterTaken) await recorder.poster();
	}

	const matchMs = matchStart ? performance.now() - matchStart : 0;
	stopping = true;
	if (recorder?.active) problems = await recorder.stop().catch((e) => {
		log.warn(`recording did not close cleanly: ${(e as Error).message}`);
		return null;
	});
	await Promise.race([Promise.allSettled(puppetRuns), Bun.sleep(10_000)]);
	crowd?.stop();

	// Collect what the server kept, then check.
	const api = server ? new Api(server.url, server.adminKey) : null;
	const matchId = ctx?.matchId ?? null;
	if (api && matchId) {
		try {
			final ??= await api.adminMatch(matchId);
			final = await api.adminMatch(matchId);
		} catch (e) {
			log.warn(`could not read the final match: ${(e as Error).message}`);
		}
		try {
			const text = await api.record(matchId);
			writeFileSync(join(dir, 'record.jsonl'), text);
			chain = verifyRecord(text);
			if (ctx) ctx.record = text.split('\n').filter(Boolean).map((line) => JSON.parse(line));
		} catch (e) {
			log.warn(`record download failed: ${(e as Error).message}`);
		}
		try {
			replayRaw = await api.replay(matchId, 'public');
			if (replayRaw !== null) {
				writeFileSync(join(dir, 'replay.jsonl'), replayRaw);
				replay = parseReplay(replayRaw);
			}
		} catch (e) {
			log.warn(`replay download failed: ${(e as Error).message}`);
			replay = { header: null, messages: [] };
		}
	}
	// Feeds close after the downloads so a late message is still checked.
	await Bun.sleep(500);
	for (const f of feeds) f.close();
	if (publicFeed) writeFileSync(join(dir, 'feed-public.jsonl'), publicFeed.kept.map((k) => JSON.stringify(k)).join('\n') + '\n');

	const seatName = (id: string) => final?.seats.find((s) => s.id === id)?.name ?? id;
	checks.push(checkFinished(final));
	if (final) checks.push(checkWinner(final, seatName));
	checks.push(checkRecord(chain, final));
	checks.push(checkFeeds([...feeds, ...(crowd?.feeds() ?? [])]));
	checks.push(checkPage(opts.video ? problems : null));
	if (matchId) {
		const redacted = ((ctx?.record ?? []) as { kind?: string; body?: { kind?: string; body?: { text?: unknown } } }[])
			.filter((f) => f.kind === 'game' && f.body?.kind === 'redaction' && typeof f.body.body?.text === 'string')
			.map((f) => String(f.body!.body!.text));
		checks.push(checkReplay(replay, publicFeed?.kept.map((k) => k.msg) ?? [], redacted));
	}
	if (ctx && final && scenario.checks) {
		try {
			checks.push(...(await scenario.checks(ctx, final)));
		} catch (e) {
			checks.push({ name: 'scenario_checks', status: 'fail', message: `threw: ${(e as Error).message}` });
		}
	}
	if (error) checks.push({ name: 'run', status: 'fail', message: error });
	const passed = checks.every((c) => c.status !== 'fail');
	for (const c of checks) log.line(`check ${c.status.toUpperCase().padEnd(4)} ${c.name}: ${c.message}`);

	const summary: RunSummary = {
		harness_version: 1,
		game: opts.game,
		preset: opts.preset,
		passed,
		headline: final && scenario.headline ? safeHeadline(scenario, final) : error ? `Did not finish: ${error.slice(0, 120)}` : defaultHeadline(final, seatName),
		started_at: started.toISOString(),
		ended_at: new Date().toISOString(),
		durations: { total_ms: Math.round(performance.now() - t0), setup_ms: Math.round(setupMs), match_ms: Math.round(matchMs), stages_ms: stageTimes },
		options: {
			seats: ctx?.seats.length ?? 0,
			crowd: crowd?.stats.joined ?? 0,
			model: opts.model,
			video: opts.video,
			pov: opts.pov,
			seed: opts.seed,
			writer_model: opts.writerModel
		},
		settings: (final?.settings ?? settings) as Json,
		server: {
			url_kind: flags.server ? 'attached' : 'started',
			revision: status?.revision ?? null,
			binary_sha256: server?.binary ? fileSha(server.binary) : null,
			version: status?.version ?? null,
			web_app: !!server?.webDir || !!flags.server
		},
		match: { id: matchId, name: final?.name ?? '', phase: final?.phase ?? null, stage_count: final?.stage_count ?? 0, record_head: (final?.record_head ?? null) as Json },
		seats: (final?.seats ?? []).map((seat) => {
			const sim = ctx?.seats.find((s) => s.seat_id === seat.id);
			return {
				seat_id: seat.id,
				name: seat.name,
				kind: seat.kind,
				how: sim?.how ?? (seat.kind === 'baseline' ? 'baseline' : 'server'),
				persona: sim?.persona?.id ?? null,
				temperament: sim?.persona?.temperament ?? null,
				entries: (sim?.entries ?? []) as Json[]
			};
		}),
		standings: (final?.standings ?? []) as unknown as Json,
		stages: [...((final?.results ?? []) as unknown as Json[]), ...(((final?.module_results ?? []) as unknown) as Json[])],
		model_usage: { writer: writerUsed.any || llm.usage.calls ? llm.usage : null, match: chain ? matchModelUsage(join(dir, 'record.jsonl'), publicFeed?.kept.map((k) => k.msg) ?? []) : null },
		crowd: crowd?.stats ?? null,
		feeds: [...feeds, ...(crowd?.feeds() ?? []).slice(0, 5)].map((f) => ({ label: f.options.label, messages: f.messages, gaps: f.seq.gaps.length, repeats: f.seq.repeats.length, errors: f.errors.slice(0, 5) })),
		checks,
		artefacts: {
			'video.webm': existsSync(join(dir, 'video.webm')) ? 'video.webm' : null,
			'video-pov.webm': existsSync(join(dir, 'video-pov.webm')) ? 'video-pov.webm' : null,
			'poster.png': existsSync(join(dir, 'poster.png')) ? 'poster.png' : null,
			'record.jsonl': existsSync(join(dir, 'record.jsonl')) ? 'record.jsonl' : null,
			'replay.jsonl': replayRaw !== null ? 'replay.jsonl' : null,
			'feed-public.jsonl': 'feed-public.jsonl',
			shots: `${recorder?.shots.length ?? 0} stills in shots/`
		},
		scenario: (ctx?.notes ?? {}) as Json,
		error
	};
	const summaryText = scrub(JSON.stringify(summary, null, 2));
	writeFileSync(join(dir, 'summary.json'), summaryText);

	if (api && matchId) await uploadMedia(api, matchId, dir, summaryText, log);
	await server?.stop();
	cleanups.delete(stopAll);
	for (const sub of ['.video-main', '.video-pov']) rmSync(join(dir, sub), { recursive: true, force: true });
	if (!flags.keep && !flags.server) rmSync(join(dir, 'server-data'), { recursive: true, force: true });
	const gallery = writeGallery(RUNS);
	log.line(`${passed ? 'PASSED' : 'FAILED'} in ${(summary.durations.total_ms / 1000).toFixed(0)} s · ${dir} · gallery ${gallery}`);
	return { passed, dir };
}

function safeHeadline(scenario: Scenario, final: MatchAdminView): string {
	try {
		return scenario.headline!(final);
	} catch {
		return defaultHeadline(final, (id) => id);
	}
}

function defaultHeadline(final: MatchAdminView | null, seatName: (id: string) => string): string {
	if (!final) return 'No match';
	const top = final.standings.find((s) => s.rank === 1);
	return top ? `${seatName(top.seat_id)} wins` : `Ended ${final.phase}`;
}

function fileSha(path: string): string | null {
	try {
		return createHash('sha256').update(readFileSync(path)).digest('hex');
	} catch {
		return null;
	}
}

/** What the match's own model calls cost, from the record's `model_call` frames and the decision
 *  events the public feed carried. Fields are read loosely: the frame body is the server's. */
export function matchModelUsage(recordPath: string, publicMsgs: FeedMessage[]): Json {
	let calls = 0;
	let tokens = 0;
	let promptTokens = 0;
	let completionTokens = 0;
	let reasoningTokens = 0;
	let cost: number | null = null;
	const outcomes: Record<string, number> = {};
	const callLatencies: number[] = [];
	try {
		for (const line of readFileSync(recordPath, 'utf8').split('\n')) {
			if (!line.includes('"kind":"model_call"')) continue;
			calls++;
			const body = JSON.parse(line).body as Record<string, unknown>;
			const usage = findKey(body, 'usage') as (Record<string, number> & { completion_tokens_details?: { reasoning_tokens?: number } }) | null;
			if (usage) {
				promptTokens += usage.prompt_tokens ?? 0;
				completionTokens += usage.completion_tokens ?? 0;
				// The gateway's usage names it at the top level; Fine Print records the endpoint's raw usage.
				reasoningTokens += usage.reasoning_tokens ?? usage.completion_tokens_details?.reasoning_tokens ?? 0;
			}
			// The gateway records the endpoint's own figure as `cost_usd` (in `usage` and on the
			// body); older frames called it `cost`.
			const spent = [usage?.cost_usd, body.cost_usd, usage?.cost].find((v) => typeof v === 'number') as number | undefined;
			if (spent !== undefined) cost = (cost ?? 0) + spent;
			const latency = findKey(body, 'latency_ms');
			if (typeof latency === 'number') callLatencies.push(latency);
			const outcome = (findKey(body, 'outcome') ?? findKey(body, 'status')) as string | null;
			if (typeof outcome === 'string') outcomes[outcome] = (outcomes[outcome] ?? 0) + 1;
		}
	} catch {
		// No record: nothing to count.
	}
	tokens = promptTokens + completionTokens;
	const latencies: number[] = [];
	const events: Record<string, number> = {};
	for (const msg of publicMsgs) {
		if (msg.type !== 'event') continue;
		const ev = msg.event;
		events[ev.kind] = (events[ev.kind] ?? 0) + 1;
		if (ev.decision?.latency_ms != null) latencies.push(ev.decision.latency_ms);
	}
	const stats = (xs: number[]) => {
		if (!xs.length) return null;
		const sorted = [...xs].sort((a, b) => a - b);
		const q = (p: number) => sorted[Math.min(sorted.length - 1, Math.floor(p * sorted.length))]!;
		return { n: sorted.length, p50: q(0.5), p95: q(0.95), max: sorted.at(-1)! };
	};
	return {
		calls,
		prompt_tokens: promptTokens,
		completion_tokens: completionTokens,
		/** Part of `completion_tokens`, where the endpoint reports it. */
		reasoning_tokens: reasoningTokens,
		tokens,
		cost_usd: cost,
		outcomes,
		decision_events: events,
		/** Every call, from the record, including late and invalid ones. */
		call_latency_ms: stats(callLatencies),
		/** Valid decisions only, from the public feed. */
		decision_latency_ms: stats(latencies)
	};
}

function findKey(value: unknown, key: string, depth = 0): unknown {
	if (!value || typeof value !== 'object' || depth > 4) return null;
	if (key in (value as object)) return (value as Record<string, unknown>)[key];
	for (const v of Object.values(value as object)) {
		const found = findKey(v, key, depth + 1);
		if (found != null) return found;
	}
	return null;
}

async function startPuppet(puppet: ReturnType<NonNullable<Scenario['puppets']>>[number], ctx: Ctx, server: ServerHandle, feeds: Feed[], log: Log): Promise<void> {
	const seat = puppet.role === 'seat' ? ctx.seats[puppet.seatIndex ?? 0] ?? null : null;
	const token = puppet.role === 'admin' ? server.adminKey : seat?.token ?? null;
	const feed = new Feed(server.url, ctx.matchId, { label: `puppet:${puppet.name}`, token });
	feeds.push(feed);
	try {
		await feed.whenReady();
		const p: PuppetCtx = {
			ctx,
			seat,
			feed,
			act: async (action) => (await ctx.api.act(ctx.matchId, token, action)).result
		};
		log.line(`puppet ${puppet.name} (${puppet.role}) started`);
		await puppet.run(p);
	} catch (e) {
		const message = e instanceof ApiFailure ? e.message : (e as Error).message;
		log.warn(`puppet ${puppet.name} stopped: ${message}`);
		ctx.notes[`puppet_${puppet.name}_error`] = message;
	}
}

async function uploadMedia(api: Api, matchId: string, dir: string, summaryText: string, log: Log): Promise<void> {
	const files: [string, string, () => Uint8Array][] = [
		['video.webm', 'video/webm', () => readFileSync(join(dir, 'video.webm'))],
		['poster.png', 'image/png', () => readFileSync(join(dir, 'poster.png'))],
		['summary.json', 'application/json', () => new TextEncoder().encode(summaryText)]
	];
	const sent: string[] = [];
	try {
		for (const [name, type, bytes] of files) {
			if (name !== 'summary.json' && !existsSync(join(dir, name))) continue;
			if ((await api.putMedia(matchId, name, bytes(), type)) === null) {
				log.line('media: the server has no media route; nothing uploaded');
				return;
			}
			sent.push(name);
		}
		log.line(`media: uploaded ${sent.join(', ')} to the match`);
	} catch (e) {
		log.warn(`media upload failed: ${(e as Error).message}`);
	}
}
