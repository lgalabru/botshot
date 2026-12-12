// Coin Toss, the reference module game (`sandbox`; crates/botshot-games/src/sandbox/). Each round
// every seat's agent calls heads or tails and stakes part of its stack; spectators stake play
// chips on a seat; seats can send a chat line; two stages, the lowest stack is out after stage 1.
//
// It exercises every part of the seam once: joined seats with text, an option and the optional
// notes file; built-in (house) seats the organizer adds; the crowd; seat chat; an organizer ruling
// and a pause and resume; a rewrite in the intermission; both stages, the elimination and the
// results. The action names and document fields follow the game's own table in
// crates/botshot-games/src/sandbox/mod.rs and are collected in ACTIONS and MINE below.

import { writeBrief } from '../briefs.ts';
import type { Json, Settings } from '../contract.ts';
import { PERSONAS } from '../personas.ts';
import type { ActionBody, CheckResult, Puppet, Scenario, SpectatorView } from '../scenario.ts';

/** Every action name this scenario sends. */
export const ACTIONS = {
	/** A spectator backs a seat with play chips, once a round. */
	back: (seat_id: string, chips: number): ActionBody => ({ type: 'back', seat_id, chips }),
	/** A seat's human sends one chat line: at most 140 bytes, one a second. */
	chat: (text: string): ActionBody => ({ type: 'chat', text }),
	/** The organizer posts a ruling. */
	ruling: (text: string): ActionBody => ({ type: 'ruling', text })
};

/** A spectator's `mine` is `{ chips, backing }`; `backing` is this round's stake or null. */
const MINE = {
	chips: (mine: Json | null): number => Number((mine as { chips?: number } | null)?.chips ?? 0),
	backed: (mine: Json | null): boolean => (mine as { backing?: unknown } | null)?.backing != null
};

/** The entry's `style` option, from the persona's appetite for risk. */
const style = (risk: number) => (risk < 0.35 ? 'cautious' : risk < 0.7 ? 'balanced' : 'bold');

const RULES = `Coin Toss. Each round your agent calls heads or tails and stakes part of its stack. A right
call wins the stake, a wrong one loses it. There are two stages; after the first, the seat with the
smallest stack is eliminated. Your entry is a short brief telling your agent how to call and how much
to stake as its stack and the round number change.`;

const LINES = ['Heads never lies.', 'Feeling lucky this round.', 'Tails, obviously.', 'Watch this.', 'Steady stakes win stages.', 'Coin has no memory, but I do.'];

export const scenario: Scenario = {
	game: 'sandbox',
	presets: ['demo', 'show', 'quick_test'],
	defaultSeats: 6,
	defaultCrowd: 40,

	settings(opts, _catalog, game) {
		const preset = game.presets.find((p) => p.id === opts.preset);
		if (!preset) throw new Error(`sandbox has no preset ${opts.preset}; it has ${game.presets.map((p) => p.id).join(', ')}`);
		const settings: Settings = { ...preset.settings };
		if (opts.model) settings.model = opts.model;
		// Room for every seat asked for (the game's default is six).
		const seats = opts.seats ?? 6;
		const field = game.settings.find((f) => f.key === 'max_seats');
		if (field) settings.max_seats = Math.max(Number(settings.max_seats ?? field.default), seats);
		return settings;
	},

	async setup(ctx) {
		const n = ctx.opts.seats ?? 6;
		// Two of the seats (one when there are only three) are built-ins the organizer adds.
		const houses = n >= 4 ? 2 : n >= 3 ? 1 : 0;
		const cap = ctx.game.entry?.text?.max_bytes ?? 600;
		const slot = ctx.game.entry?.files.find((f) => f.slot === 'notes') ?? null;
		const personas = ctx.rng.fork('personas').shuffle(PERSONAS).slice(0, n);
		const options = ctx.game.house.map((h) => h.id);
		for (const [i, persona] of personas.entries()) {
			if (i >= n - houses && options.length) {
				const house = options[(n - 1 - i) % options.length]!;
				const before = new Set((await ctx.admin()).seats.map((s) => s.id));
				const view = await ctx.api.addSeat(ctx.matchId, { name: persona.team, kind: 'house', house_id: house });
				const seat = view.seats.find((s) => !before.has(s.id))!;
				const label = ctx.game.house.find((h) => h.id === house)?.label ?? house;
				ctx.seats.push({ seat_id: seat.id, name: persona.team, token: null, persona, how: 'house', entries: [{ stage: 0, summary: `built-in: ${label}`, text: null, source: 'house', note: null }] });
				ctx.log.line(`${persona.team}: built-in ${label}, seated by the organizer`);
				continue;
			}
			const joined = await ctx.api.join(ctx.joinCode!, persona.team);
			const seat = { seat_id: joined.seat_id, name: persona.team, token: joined.token, persona, how: 'joined' as const, entries: [] as { stage: number; summary: string; text: string | null; source: string; note: string | null }[] };
			ctx.seats.push(seat);
			const brief = await writeBrief(ctx.llm, ctx.opts.writerModel, { rules: RULES, persona, maxBytes: cap, noun: 'brief' });
			let entry = await ctx.api.putMyModuleEntry(joined.token, { kind: 'module', text: brief.text, options: { style: style(persona.risk) } });
			// Every other joined seat attaches the optional notes file.
			if (slot && i % 2 === 0) {
				const notes = `${persona.team} scouting notes.\nRisk appetite ${persona.risk.toFixed(2)}. ${persona.temperament}\nThe coin has no memory: never chase a streak.\n`;
				entry = await ctx.api.putMyEntryFile(joined.token, slot.slot, 'notes.txt', new TextEncoder().encode(notes));
			}
			seat.entries.push({ stage: 0, summary: entry.summary, text: brief.text, source: brief.source, note: entry.check.status });
		}
		ctx.notes.house_seats = ctx.seats.filter((s) => s.how === 'house').length;
		ctx.notes.notes_files = ctx.seats.filter((s) => s.entries[0]?.summary.includes('notes') && !s.entries[0].summary.includes('no notes')).length;
	},

	async between(ctx, finished) {
		// The intermission is the rewrite window: the joined seat with the smallest stack that is
		// still in rewrites its brief.
		const view = await ctx.admin();
		const rows = view.module_results.at(-1)?.rows ?? [];
		const candidates = rows.filter((r) => !r.eliminated).sort((a, b) => a.score - b.score);
		const seat = candidates.map((r) => ctx.seats.find((s) => s.seat_id === r.seat_id && s.token)).find(Boolean);
		if (!seat || !seat.persona) return;
		const previous = seat.entries.at(-1)?.text ?? '';
		const score = rows.find((r) => r.seat_id === seat.seat_id)?.headline ?? '';
		const brief = await writeBrief(ctx.llm, ctx.opts.writerModel, {
			rules: RULES,
			persona: seat.persona,
			maxBytes: ctx.game.entry?.text?.max_bytes ?? 600,
			noun: 'brief',
			previous: { text: previous, feedback: `After stage ${finished + 1} your stack is ${score}. You survived the cut but are near the bottom.` }
		});
		const entry = await ctx.api.putMyModuleEntry(seat.token!, { kind: 'module', text: brief.text, options: { style: 'cautious' } });
		seat.entries.push({ stage: finished + 1, summary: entry.summary, text: brief.text, source: brief.source, note: entry.check.status });
		ctx.notes.rewrite = { seat: seat.name, stage: finished + 2, check: entry.check.status };
		ctx.log.line(`${seat.name} rewrote its brief for stage ${finished + 2} (${entry.check.status})`);
	},

	crowd: {
		everyMs: 4000,
		act(view: SpectatorView): ActionBody[] {
			// Once a round, about half the time: back a seat still in with a tenth of the chips,
			// favouring the leader.
			if (MINE.backed(view.mine)) return [];
			// Backing is open only while the agents are calling.
			if ((view.doc?.public as { clock?: { phase?: string } } | null)?.clock?.phase !== 'calling') return [];
			const board = ((view.doc?.public as { board?: { seat_id: string; status: string; rank: number }[] } | null)?.board ?? []).filter((r) => r.status === 'in');
			if (!board.length || view.rng.next() < 0.5) return [];
			const pick = view.rng.next() < 0.4 ? board.sort((a, b) => a.rank - b.rank)[0]! : view.rng.pick(board);
			const chips = Math.floor(MINE.chips(view.mine) * 0.1);
			return chips >= 1 ? [ACTIONS.back(pick.seat_id, chips)] : [];
		}
	},

	puppets: (ctx): Puppet[] => [
		{
			// The organizer posts one ruling in the first stage, as a referee would, then holds the
			// clock for a few seconds (a "technical timeout") and lets it run again.
			name: 'organizer',
			role: 'admin' as const,
			async run(p) {
				await p.ctx.untilPhase(['running'], 60_000);
				const round = Number((p.ctx.settings.round_ms as number | undefined) ?? 5000);
				await p.ctx.sleep(Math.min(10_000, round * 1.5));
				if (p.ctx.done()) return;
				p.ctx.notes.ruling = await p.act(ACTIONS.ruling('Play on: the coin is fair.'));
				await p.ctx.sleep(Math.min(6000, round));
				if (p.ctx.done() || p.feed.match?.phase !== 'running') return;
				await p.ctx.api.action(p.ctx.matchId, 'pause');
				p.ctx.notes.paused_at = new Date().toISOString();
				p.ctx.log.line('organizer paused the stage');
				await p.ctx.sleep(4000);
				await p.ctx.api.action(p.ctx.matchId, 'resume');
				p.ctx.notes.resumed_at = new Date().toISOString();
				p.ctx.log.line('organizer resumed the stage');
			}
		},
		...ctx.seats.flatMap((seat, i) => (seat.token ? [i] : [])).slice(0, 2).map((i, n): Puppet => ({
			name: `seat-chat-${n + 1}`,
			role: 'seat' as const,
			seatIndex: i,
			async run(p) {
				// About one line every round or two: often enough to see, not a wall of text.
				const every = Math.min(6000, Math.max(800, Number(p.ctx.settings.round_ms ?? 5000)));
				while (!p.ctx.done()) {
					await p.ctx.sleep(every + p.ctx.rng.int(0, every));
					if (p.feed.match?.phase !== 'running') continue;
					// A seat cut after stage 1 has nothing left to say at the table.
					const board = (p.feed.doc?.public as { board?: { seat_id?: string; status?: string }[] } | null)?.board;
					if (board?.some((r) => r.seat_id === p.ctx.seats[i].seat_id && r.status === 'out')) continue;
					const sent = await p.act(ACTIONS.chat(p.ctx.rng.pick(LINES))).catch(() => null);
					if (sent != null) p.ctx.notes.chat_lines = Number(p.ctx.notes.chat_lines ?? 0) + 1;
				}
			}
		}))
	],

	moment(event) {
		if (event.kind === 'phase') {
			if (event.phase === 'paused') return 'paused';
			if (event.phase === 'running') return `stage-${event.stage + 1}-start`;
			if (event.phase === 'intermission') return `stage-${event.stage}-end`; // in intermission `stage` is the next one
			return null;
		}
		const msg = event.msg as { type: string; events?: { kind: string }[] };
		if (msg.type === 'doc' && msg.events?.some((e) => e.kind === 'eliminated')) return 'elimination';
		if (msg.type === 'doc' && msg.events?.some((e) => e.kind === 'chat')) return 'first-chat';
		if (msg.type === 'doc' && msg.events?.some((e) => e.kind === 'ruling')) return 'ruling';
		return null;
	},

	stageTimeoutMs: () => 10 * 60_000,
	posterDelayMs: () => 20_000,

	headline(final) {
		const top = final.standings.find((s) => s.rank === 1);
		const out = final.module_results[0]?.rows.find((r) => r.eliminated);
		const name = (id: string | undefined) => final.seats.find((s) => s.id === id)?.name ?? id ?? '?';
		const end = final.module_results.at(-1)?.rows.find((r) => r.seat_id === top?.seat_id);
		return top ? `${name(top.seat_id)} wins with ${end?.headline ?? `${top.points} chips`}${out ? `; ${name(out.seat_id)} cut after stage 1` : ''}` : 'No winner';
	},

	async checks(ctx, final) {
		const out: CheckResult[] = [];
		const results = final.module_results ?? [];
		out.push(
			results.length === final.stage_count
				? { name: 'module_results', status: 'pass', message: `${results.length} stage results` }
				: { name: 'module_results', status: 'fail', message: `${results.length} results for ${final.stage_count} stages` }
		);
		const firstOut = results[0]?.rows.filter((r) => r.eliminated) ?? [];
		out.push(
			firstOut.length === 1
				? { name: 'lowest_eliminated', status: 'pass', message: `${final.seats.find((s) => s.id === firstOut[0]!.seat_id)?.name} out after stage 1` }
				: { name: 'lowest_eliminated', status: 'fail', message: `${firstOut.length} eliminated after stage 1` }
		);
		const board = (ctx.feed.doc?.public as { board?: unknown[] } | null)?.board;
		out.push(Array.isArray(board) && board.length ? { name: 'doc_board', status: 'pass', message: `${board.length} rows on the board` } : { name: 'doc_board', status: 'fail', message: 'no public.board in the doc' });
		const check = (name: string, ok: boolean, pass: string, fail: string): CheckResult => ({ name, status: ok ? 'pass' : 'fail', message: ok ? pass : fail });
		const house = final.seats.filter((s) => s.kind === 'house');
		const ranked = new Set(results.flatMap((r) => r.rows.map((row) => row.seat_id)));
		out.push(check('house_seats', house.length > 0 && house.every((s) => ranked.has(s.id)), `${house.length} built-in seats played`, `${house.length} built-in seats; not all in the results`));
		const files = final.entries.filter((e) => e.kind === 'module' && e.files.length > 0);
		out.push(check('entry_files', files.length > 0, `${files.length} entries carried the notes file`, 'no entry carried a file'));
		const options = final.entries.filter((e) => e.kind === 'module' && e.options && Object.keys(e.options).length > 0);
		out.push(check('entry_options', options.length > 0, `${options.length} entries set a style`, 'no entry carried options'));
		// What the record says happened, by frame kind and body.
		const frames = ctx.record.map((f) => ({ kind: f.kind as string, body: JSON.stringify(f.body ?? {}) }));
		const acts = frames.filter((f) => f.kind === 'action');
		const by = (re: RegExp) => acts.filter((f) => re.test(f.body)).length;
		out.push(check('crowd_backing', by(/"type":"back"/) > 0, `${by(/"type":"back"/)} backing actions recorded`, 'no backing action in the record'));
		out.push(check('seat_chat', by(/"type":"chat"/) > 0, `${by(/"type":"chat"/)} chat actions recorded`, 'no chat action in the record'));
		out.push(check('ruling', by(/"type":"ruling"/) > 0, 'the organizer ruling is recorded', 'no ruling in the record'));
		const paused = frames.some((f) => /"pause"/.test(f.body)) && frames.some((f) => /"resume"/.test(f.body));
		out.push(check('pause_resume', paused && !!ctx.notes.resumed_at, 'paused and resumed in stage 1', `pause/resume not both recorded (notes: ${ctx.notes.paused_at ?? 'no pause'})`));
		out.push(check('rewrite', !!ctx.notes.rewrite, `${(ctx.notes.rewrite as { seat?: string } | undefined)?.seat} rewrote between stages`, 'no rewrite in the intermission'));
		const calls = frames.filter((f) => f.kind === 'model_call');
		const ok = calls.filter((f) => /"status":"ok"/.test(f.body)).length;
		out.push(check('model_calls', calls.length > 0 && ok >= calls.length / 2, `${ok} of ${calls.length} agent calls answered`, `${ok} of ${calls.length} agent calls answered`));
		return out;
	}
};
