// Stop Hunt (docs/games/stop-hunt.md), stage one: a one-against-one bracket of Trader models on a
// volatile scripted market, liquidation as the knockout. Eight seats use the built-in traders:
// half join with the code and pick a trader to suit their temperament (the `house_choice`
// setting), half are seated by the organizer.

import type { Settings } from '../contract.ts';
import { PERSONAS } from '../personas.ts';
import type { CheckResult, Scenario } from '../scenario.ts';

function demo(): Settings {
	// Three rounds for eight seats: two 25-second legs and an 8-second break each.
	return {
		max_seats: 16,
		house_choice: true,
		market: 'practice',
		scenario: 'squeeze',
		steps_per_leg: 100,
		step_ms: 250,
		break_ms: 8000,
		decision_deadline_ms: 100,
		leverage: 5,
		start_side: 'long',
		min_exposure: 0.25,
		exposure_charge_bps: 1
	};
}

export const scenario: Scenario = {
	game: 'stop_hunt',
	presets: ['demo', 'quick_test'],
	defaultSeats: 8,
	defaultCrowd: 24,

	settings(opts, _catalog, game) {
		if (opts.preset === 'demo') return demo();
		const preset = game.presets.find((p) => p.id === opts.preset);
		if (!preset) throw new Error(`stop_hunt has no preset ${opts.preset}; try ${['demo', ...game.presets.map((p) => p.id)].join(', ')}`);
		return { ...preset.settings, market: 'practice', house_choice: true };
	},

	async setup(ctx) {
		const n = ctx.opts.seats ?? 8;
		const traders = new Set(ctx.catalog.house_traders.map((t) => t.id));
		const personas = ctx.rng.fork('personas').shuffle(PERSONAS).slice(0, n);
		for (const [i, persona] of personas.entries()) {
			const house = traders.has(persona.house) ? persona.house : ctx.rng.pick([...traders]);
			const label = ctx.catalog.house_traders.find((t) => t.id === house)?.label ?? house;
			if (i % 2 === 0) {
				const joined = await ctx.api.join(ctx.joinCode!, persona.team);
				await ctx.api.putMyEntry(joined.token, { kind: 'house', house_id: house });
				ctx.seats.push({ seat_id: joined.seat_id, name: persona.team, token: joined.token, persona, how: 'joined', entries: [{ stage: 0, summary: `chose ${label}`, text: null, source: 'house', note: null }] });
			} else {
				const before = new Set((await ctx.admin()).seats.map((s) => s.id));
				const view = await ctx.api.addSeat(ctx.matchId, { name: persona.team, kind: 'house', house_id: house });
				const seat = view.seats.find((s) => !before.has(s.id))!;
				ctx.seats.push({ seat_id: seat.id, name: persona.team, token: null, persona, how: 'house', entries: [{ stage: 0, summary: `seated as ${label}`, text: null, source: 'house', note: null }] });
			}
			ctx.log.line(`${persona.team}: ${label} (${i % 2 === 0 ? 'joined and chose it' : 'seated by the organizer'})`);
		}
	},

	moment(event) {
		if (event.kind === 'phase') {
			if (event.phase === 'running') return `round-${event.stage + 1}-start`;
			if (event.phase === 'intermission') return `round-${event.stage}-result`; // in intermission `stage` is the next one
			return null;
		}
		const msg = event.msg as { type: string; event?: { kind: string; stage: number; segment: string } };
		if (msg.type === 'event' && msg.event?.kind === 'knockout') return `round-${msg.event.stage + 1}-first-knockout`;
		if (msg.type === 'event' && msg.event?.kind === 'segment_started' && msg.event.segment === 'sudden_death') return `round-${msg.event.stage + 1}-sudden-death`;
		return null;
	},

	stageTimeoutMs: (s) => (Number(s.steps_per_leg) * Number(s.step_ms) * 3 + Number(s.break_ms) * 2) * 2 + 60_000,
	posterDelayMs: (s) => (Number(s.steps_per_leg) * Number(s.step_ms)) / 2,

	async checks(ctx, final) {
		const out: CheckResult[] = [];
		const bracket = final.bracket;
		if (!bracket) return [{ name: 'bracket', status: 'fail', message: 'no bracket' }];
		const seats = final.seats.length;
		const rounds = Math.ceil(Math.log2(Math.max(2, seats)));
		out.push(
			bracket.rounds.length === rounds
				? { name: 'bracket_rounds', status: 'pass', message: `${rounds} rounds for ${seats} seats` }
				: { name: 'bracket_rounds', status: 'fail', message: `${bracket.rounds.length} rounds for ${seats} seats, expected ${rounds}` }
		);
		const undecided = bracket.rounds.flatMap((r) => r.pairings.filter((p) => !p.winner).map((p) => `${r.label} #${p.index}`));
		out.push(
			undecided.length
				? { name: 'pairings_decided', status: 'fail', message: `undecided: ${undecided.join(', ')}` }
				: { name: 'pairings_decided', status: 'pass', message: `${bracket.rounds.reduce((n, r) => n + r.pairings.length, 0)} pairings, each with a winner` }
		);
		const top = final.standings.find((s) => s.rank === 1);
		out.push(
			bracket.champion && top?.seat_id === bracket.champion
				? { name: 'champion', status: 'pass', message: `champion ${final.seats.find((s) => s.id === bracket.champion)?.name} is rank 1` }
				: { name: 'champion', status: 'fail', message: `champion ${bracket.champion}, rank 1 ${top?.seat_id}` }
		);
		const out_ = final.seats.filter((s) => s.eliminated).length;
		out.push(
			out_ === seats - 1
				? { name: 'eliminations', status: 'pass', message: `${out_} eliminated, one left` }
				: { name: 'eliminations', status: 'fail', message: `${out_} eliminated of ${seats}` }
		);
		const decided: Record<string, number> = {};
		for (const r of bracket.rounds) for (const p of r.pairings) decided[p.decided_by ?? 'none'] = (decided[p.decided_by ?? 'none'] ?? 0) + 1;
		ctx.notes.decided_by = decided;
		return out;
	},

	headline(final) {
		const b = final.bracket;
		const name = (id: string | null) => final.seats.find((s) => s.id === id)?.name ?? '?';
		if (!b?.champion) return `Stop Hunt ended ${final.phase}`;
		const last = b.rounds.at(-1)?.pairings[0];
		const loser = last?.seats.find((s) => s && s !== b.champion) ?? null;
		return `${name(b.champion)} wins the bracket, beating ${name(loser)} in the final (${(last?.decided_by ?? 'undecided').replace(/_/g, ' ')})`;
	}
};
