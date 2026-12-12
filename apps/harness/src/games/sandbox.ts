// Coin Toss, the reference module game (`sandbox`; crates/botshot-games/src/sandbox/). Each round
// every seat's agent calls heads or tails and stakes part of its stack; spectators stake play
// chips on a seat; seats can send a chat line; two stages, the lowest stack is out after stage 1.
//
// UNTESTED against a running server: the baseline build has no module games. The action names
// and document fields follow the game's own table in crates/botshot-games/src/sandbox/mod.rs and
// are collected in ACTIONS and MINE below, so a change there is a change here.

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
		if (opts.model && 'model' in settings) settings.model = opts.model;
		return settings;
	},

	async setup(ctx) {
		const n = ctx.opts.seats ?? 6;
		const cap = ctx.game.entry?.text?.max_bytes ?? 600;
		const personas = ctx.rng.fork('personas').shuffle(PERSONAS).slice(0, n);
		for (const persona of personas) {
			const joined = await ctx.api.join(ctx.joinCode!, persona.team);
			const seat = { seat_id: joined.seat_id, name: persona.team, token: joined.token, persona, how: 'joined' as const, entries: [] as { stage: number; summary: string; text: string | null; source: string; note: string | null }[] };
			ctx.seats.push(seat);
			const brief = await writeBrief(ctx.llm, ctx.opts.writerModel, { rules: RULES, persona, maxBytes: cap, noun: 'brief' });
			const entry = (await ctx.api.putMyEntry(joined.token, { kind: 'module', text: brief.text, options: { style: style(persona.risk) } })) as { summary?: string; check?: { status: string } };
			seat.entries.push({ stage: 0, summary: entry.summary ?? `${brief.bytes} bytes`, text: brief.text, source: brief.source, note: entry.check?.status ?? null });
		}
	},

	crowd: {
		everyMs: 4000,
		act(view: SpectatorView): ActionBody[] {
			// Once a round, about half the time: back a seat still in with a tenth of the chips,
			// favouring the leader.
			if (MINE.backed(view.mine)) return [];
			const board = ((view.doc?.public as { board?: { seat_id: string; status: string; rank: number }[] } | null)?.board ?? []).filter((r) => r.status === 'in');
			if (!board.length || view.rng.next() < 0.5) return [];
			const pick = view.rng.next() < 0.4 ? board.sort((a, b) => a.rank - b.rank)[0]! : view.rng.pick(board);
			const chips = Math.floor(MINE.chips(view.mine) * 0.1);
			return chips >= 1 ? [ACTIONS.back(pick.seat_id, chips)] : [];
		}
	},

	puppets: (ctx): Puppet[] => [
		{
			// The organizer posts one ruling in the first stage, as a referee would.
			name: 'organizer-ruling',
			role: 'admin' as const,
			async run(p) {
				await p.ctx.untilPhase(['running'], 60_000);
				await p.ctx.sleep(10_000);
				if (!p.ctx.done()) p.ctx.notes.ruling = await p.act(ACTIONS.ruling('Play on: the coin is fair.'));
			}
		},
		...ctx.seats.slice(0, 2).map((_, i): Puppet => ({
			name: `seat-chat-${i + 1}`,
			role: 'seat' as const,
			seatIndex: i,
			async run(p) {
				while (!p.ctx.done()) {
					await p.ctx.sleep(6000 + p.ctx.rng.int(0, 4000));
					if (p.feed.match?.phase !== 'running') continue;
					await p.act(ACTIONS.chat(p.ctx.rng.pick(LINES))).catch(() => {});
				}
			}
		}))
	],

	moment(event) {
		if (event.kind === 'phase') {
			if (event.phase === 'running') return `stage-${event.stage + 1}-start`;
			if (event.phase === 'intermission') return `stage-${event.stage}-end`; // in intermission `stage` is the next one
			return null;
		}
		const msg = event.msg as { type: string; events?: { kind: string }[] };
		if (msg.type === 'doc' && msg.events?.some((e) => e.kind === 'eliminated')) return 'elimination';
		if (msg.type === 'doc' && msg.events?.some((e) => e.kind === 'chat')) return 'first-chat';
		return null;
	},

	stageTimeoutMs: () => 10 * 60_000,
	posterDelayMs: () => 20_000,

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
		return out;
	}
};
