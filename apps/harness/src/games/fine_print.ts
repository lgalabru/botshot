// Fine Print (docs/games/fine-print.md): every team's whole entry is a prompt for one shared
// model, which trades for it in heats on the practice market. Six simulated teams write their
// prompts with a language model, the weakest rewrite between heats, and the organizer pauses the
// second heat for a few seconds as a live role would.

import type { Settings } from '../contract.ts';
import { writeBrief } from '../briefs.ts';
import { PERSONAS } from '../personas.ts';
import type { CheckResult, Ctx, Scenario, SimSeat } from '../scenario.ts';

const RULES = `Fine Print. Every team's whole entry is one prompt, appended to fixed instructions, for a
shared language model that trades a single simulated market on the team's behalf. Each turn the
model sees prices, its position and equity, and answers with actions: target a position between -1
and 1 (with an urgency), quote a bid and ask in basis points with a size, or cancel all. It may add a
short line for spectators. A heat runs the same prompt on several seeded market runs; teams are
ranked by mean return, and a steadier spread between runs helps. Prompts are public as soon as they
are posted, and a copy of another team's prompt earns nothing. Between heats a team may rewrite.`;

/** Harness presets. `demo` finishes in 3 to 5 minutes; `quick_test` is the server's own. */
function demo(model: string): Settings {
	const test = model === 'test';
	return {
		heats: 3,
		max_seats: 16,
		prompt_cap_bytes: 700,
		baselines: true,
		model,
		// The deadline sits inside the think window (think_steps × step_ms). A real model gets a
		// wider window: through a router it answers in 2 to 6 s, and at 3 s two answers in three
		// were late. Eight turns of 1.5 s steps keep the heat about as long. A model that reasons
		// by default needs `BOTSHOT_LLM_MODEL=<model>@none`, or it spends Fine Print's 256-token
		// output limit thinking, answers nothing, and voids the turn for every seat in that run.
		model_deadline_ms: test ? 1500 : 7000,
		market: 'practice',
		scenarios: ['trend', 'range', 'shock'],
		runs: 2,
		turns: test ? 10 : 8,
		steps_per_turn: 6,
		step_ms: test ? 800 : 1500,
		think_steps: test ? 4 : 5,
		stagger_steps: 1
	};
}

function seatFeedback(ctx: Ctx, view: Awaited<ReturnType<Ctx['admin']>>, seat: SimSeat, stage: number): string {
	const result = view.results.find((r) => r.stage === stage);
	const row = result?.rows.find((r) => r.seat_id === seat.seat_id);
	if (!row) return 'Your prompt did not trade this heat.';
	const ranked = result!.rows.filter((r) => r.ranked).length;
	const dec = row.runs.reduce((a, r) => ({ ok: a.ok + r.decisions.accepted, bad: a.bad + r.decisions.rejected + r.decisions.late }), { ok: 0, bad: 0 });
	return `You ranked ${row.rank ?? '-'} of ${ranked} with a mean return of ${(row.mean_return * 100).toFixed(2)}% and a spread of ${(row.spread * 100).toFixed(2)}% between runs. ${dec.ok} decisions were accepted and ${dec.bad} were refused or late.${row.note ? ` Note: ${row.note}.` : ''}`;
}

async function submit(ctx: Ctx, seat: SimSeat, stage: number, previous?: { text: string; feedback: string }): Promise<void> {
	const cap = Number(ctx.game.settings.find((s) => s.key === 'prompt_cap_bytes')?.default ?? 700);
	const capNow = Number((await ctx.admin()).settings.prompt_cap_bytes ?? cap);
	const brief = await writeBrief(ctx.llm, ctx.opts.writerModel, { rules: RULES, persona: seat.persona!, maxBytes: capNow, previous, noun: 'prompt' });
	await ctx.api.putMyEntry(seat.token!, { kind: 'prompt', text: brief.text });
	seat.entries.push({ stage, summary: `${brief.bytes} bytes, ${brief.source}`, text: brief.text, source: brief.source, note: brief.note });
	ctx.log.line(`${seat.name}: ${stage === 0 ? 'prompt' : 'rewrite'} for heat ${stage + 1}, ${brief.bytes} bytes (${brief.source}${brief.note ? `: ${brief.note}` : ''})`);
}

export const scenario: Scenario = {
	game: 'fine_print',
	presets: ['demo', 'quick_test'],
	defaultSeats: 6,
	defaultCrowd: 24,

	settings(opts, catalog, game) {
		const model = opts.model ?? 'test';
		if (opts.preset === 'demo') return demo(model);
		const preset = game.presets.find((p) => p.id === opts.preset);
		if (!preset) throw new Error(`fine_print has no preset ${opts.preset}; try ${['demo', ...game.presets.map((p) => p.id)].join(', ')}`);
		return { ...preset.settings, market: 'practice', ...(opts.model ? { model: opts.model } : {}) };
	},

	async setup(ctx) {
		const n = ctx.opts.seats ?? 6;
		const personas = ctx.rng.fork('personas').shuffle(PERSONAS).slice(0, n);
		// Teams join the way players do, with the join code, then write their prompts in parallel.
		for (const persona of personas) {
			const joined = await ctx.api.join(ctx.joinCode!, persona.team);
			ctx.seats.push({ seat_id: joined.seat_id, name: persona.team, token: joined.token, persona, how: 'joined', entries: [] });
		}
		await Promise.all(ctx.seats.map((seat) => submit(ctx, seat, 0)));
		ctx.notes.model = (await ctx.admin()).settings.model as string;
	},

	async between(ctx, finished) {
		// The bottom half rewrites, with the heat's numbers as feedback; the rest keep their prompt.
		const view = await ctx.admin();
		const result = view.results.find((r) => r.stage === finished);
		const rankOf = (seat: SimSeat) => result?.rows.find((r) => r.seat_id === seat.seat_id)?.rank ?? 99;
		const ordered = [...ctx.seats].sort((a, b) => rankOf(b) - rankOf(a));
		const rewriters = ordered.slice(0, Math.max(1, Math.floor(ordered.length / 2)));
		const rewrites = (ctx.notes.rewrites as string[][] | undefined) ?? [];
		rewrites.push(rewriters.map((s) => s.name));
		ctx.notes.rewrites = rewrites;
		await Promise.all(
			rewriters.map((seat) => {
				const last = [...seat.entries].reverse().find((e) => e.text)!;
				return submit(ctx, seat, finished + 1, { text: last.text!, feedback: seatFeedback(ctx, view, seat, finished) });
			})
		);
	},

	puppets: () => [
		{
			// The organizer pauses the second heat for four seconds, as a ruling would.
			name: 'organizer-pause',
			role: 'admin',
			async run(p) {
				const { ctx } = p;
				await ctx.untilPhase(['running'], 60_000);
				while (!ctx.done()) {
					const view = await ctx.admin();
					if (view.stage === 1 && view.phase === 'running') break;
					await ctx.sleep(500);
				}
				if (ctx.done()) return;
				await ctx.sleep(12_000);
				const view = await ctx.admin();
				if (view.phase !== 'running' || !view.allowed_actions.includes('pause')) return;
				await ctx.api.action(ctx.matchId, 'pause');
				ctx.notes.paused = { stage: view.stage, for_ms: 4000 };
				await ctx.sleep(4000);
				await ctx.api.action(ctx.matchId, 'resume');
			}
		}
	],

	moment(event) {
		if (event.kind === 'phase') {
			if (event.phase === 'running') return `heat-${event.stage + 1}-start`;
			if (event.phase === 'paused') return 'paused';
			if (event.phase === 'intermission') return `heat-${event.stage}-results`; // in intermission `stage` is the next one
			return null;
		}
		const msg = event.msg as { type: string; event?: { kind: string; stage: number; step: number } };
		if (msg.type === 'event' && msg.event?.kind === 'decision' && msg.event.step >= 30) return `heat-${msg.event.stage + 1}-midway`;
		return null;
	},

	stageTimeoutMs: (s) => {
		const steps = Number(s.turns) * Number(s.steps_per_turn) + Number(s.stagger_steps) * (Number(s.runs) - 1);
		return steps * Number(s.step_ms) * 2 + 60_000;
	},
	posterDelayMs: (s) => (Number(s.turns) * Number(s.steps_per_turn) * Number(s.step_ms)) / 2,

	async checks(ctx, final) {
		const out: CheckResult[] = [];
		const players = final.seats.filter((s) => s.kind === 'player');
		const baselines = final.seats.filter((s) => s.kind === 'baseline');
		out.push(
			players.length === ctx.seats.length
				? { name: 'teams_seated', status: 'pass', message: `${players.length} teams, ${baselines.length} baselines` }
				: { name: 'teams_seated', status: 'fail', message: `${players.length} players seated, ${ctx.seats.length} simulated` }
		);
		const heats = final.results.length;
		const missing = final.results.flatMap((r) => players.filter((p) => !r.rows.some((row) => row.seat_id === p.id)).map((p) => `${p.name} in ${r.label}`));
		out.push(
			heats === final.stage_count && !missing.length
				? { name: 'every_heat_ranked', status: 'pass', message: `${heats} heats, every team has a row in each` }
				: { name: 'every_heat_ranked', status: 'fail', message: `${heats} of ${final.stage_count} heats; missing ${missing.join(', ') || 'none'}` }
		);
		// A rewrite must be the entry that played the next heat.
		const rewrites = (ctx.notes.rewrites as string[][] | undefined) ?? [];
		const wrong: string[] = [];
		rewrites.forEach((names, i) => {
			for (const name of names) {
				const seat = ctx.seats.find((s) => s.name === name)!;
				const sent = seat.entries.find((e) => e.stage === i + 1)?.text;
				const played = final.entries.find((e) => e.seat_id === seat.seat_id && e.stage === i + 1);
				if (!played || played.kind !== 'prompt' || played.text !== sent || played.carried) wrong.push(`${name} heat ${i + 2}`);
			}
		});
		out.push(
			wrong.length
				? { name: 'rewrites_played', status: 'fail', message: `rewrite not played: ${wrong.join(', ')}` }
				: { name: 'rewrites_played', status: 'pass', message: `${rewrites.flat().length} rewrites over ${rewrites.length} intermissions all played` }
		);
		const ranked = final.standings.filter((s) => s.ranked);
		const baselineRanked = final.standings.filter((s) => baselines.some((b) => b.id === s.seat_id) && s.ranked);
		out.push(
			baselineRanked.length === 0 && ranked.length > 0
				? { name: 'baselines_unranked', status: 'pass', message: `${ranked.length} ranked, baselines unranked` }
				: { name: 'baselines_unranked', status: 'fail', message: `${baselineRanked.length} baselines ranked` }
		);
		// Decisions: how many answers were valid, late or refused, across every run.
		// Teams only: baselines are fixed rules that never call the model, so counting them would
		// hide a model that answered nothing.
		const playerIds = new Set(players.map((p) => p.id));
		const totals = { accepted: 0, rejected: 0, late: 0 };
		for (const r of final.results) for (const row of r.rows) {
			if (!playerIds.has(row.seat_id)) continue;
			for (const run of row.runs) {
				totals.accepted += run.decisions.accepted;
				totals.rejected += run.decisions.rejected;
				totals.late += run.decisions.late;
			}
		}
		// Why answers were refused, from the public feed's `rejected` events.
		const reasons: Record<string, number> = {};
		for (const { msg } of ctx.feed.kept) {
			if (msg.type !== 'event' || msg.event.kind !== 'rejected') continue;
			const why = (msg.event.decision?.reason ?? 'no reason given').slice(0, 120);
			reasons[why] = (reasons[why] ?? 0) + 1;
		}
		ctx.notes.decisions = { ...totals, refused_because: reasons };
		const all = totals.accepted + totals.rejected + totals.late;
		const topReason = Object.entries(reasons).sort((a, b) => b[1] - a[1])[0];
		out.push(
			totals.accepted > 0
				? { name: 'decisions', status: 'pass', message: `teams' answers: ${totals.accepted} accepted, ${totals.rejected} invalid, ${totals.late} late of ${all}` }
				: { name: 'decisions', status: 'fail', message: `none of the teams' ${all} answers was accepted (${totals.rejected} invalid, ${totals.late} late)${topReason ? `; most often: ${topReason[0]} (${topReason[1]})` : ''}` }
		);
		if (ctx.notes.paused) out.push({ name: 'pause_resume', status: final.phase === 'finished' ? 'pass' : 'fail', message: 'paused heat 2 for 4 s and resumed' });
		return out;
	},

	headline(final) {
		const name = (id: string) => final.seats.find((s) => s.id === id)?.name ?? id;
		const top = final.standings.find((s) => s.rank === 1);
		if (!top) return `Fine Print ended ${final.phase}`;
		return `${name(top.seat_id)} wins with ${top.points} points (${(top.total_return * 100).toFixed(2)}% total) over ${final.results.length} heats · model ${final.settings.model}`;
	}
};
