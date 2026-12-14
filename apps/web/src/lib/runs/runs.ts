// Helpers for recorded runs: matches the harness tagged `harness`, shown on /runs and the home page.

import type { MatchSummary, MatchView } from '../api/types.ts';
import { aboutOf, gameOrder } from './about.ts';

export const RUN_TAG = 'harness';

export const isRun = (m: Pick<MatchSummary, 'tags'>) => m.tags.includes(RUN_TAG);

/** Runs grouped by game: main runs newest first, then the side matches the harness played
 *  beside them. Groups in the gallery's order: the event formats by title, then retired first
 *  versions, then the reference game. */
export function groupRuns<T extends Pick<MatchSummary, 'game' | 'tags' | 'created_at'> & { name?: string }>(matches: readonly T[]): { game: string; name: string; runs: T[] }[] {
	const side = (m: T) => (sideNote({ name: m.name ?? '', tags: m.tags }) ? 1 : 0);
	const groups = new Map<string, T[]>();
	for (const m of matches) {
		if (!isRun(m)) continue;
		const list = groups.get(m.game) ?? [];
		list.push(m);
		groups.set(m.game, list);
	}
	return [...groups.entries()]
		.map(([game, runs]) => ({ game, name: aboutOf(game).title, runs: runs.sort((a, b) => side(a) - side(b) || b.created_at.localeCompare(a.created_at)) }))
		.sort((a, b) => gameOrder(a.game, b.game));
}

/** Seconds from creation to the last change: a run starts at once, so this is close to its length. */
export function runSeconds(m: Pick<MatchSummary, 'created_at' | 'updated_at'>): number {
	const ms = Date.parse(m.updated_at) - Date.parse(m.created_at);
	return Number.isFinite(ms) && ms > 0 ? Math.round(ms / 1000) : 0;
}

/** One line on how a match came out: the winner and what they did. */
export function resultHeadline(m: MatchView): string {
	const name = (id: string) => m.seats.find((s) => s.id === id)?.name ?? id;
	if (m.phase === 'cancelled') return 'Cancelled';
	const last = [...(m.module_results ?? [])].reverse().find((r) => !r.voided);
	if (last) {
		const top = [...last.rows].filter((r) => r.rank != null).sort((a, b) => a.rank! - b.rank!)[0];
		if (top) return `${name(top.seat_id)} wins${top.headline ? ` · ${top.headline}` : ''}`;
	}
	const winner = m.standings.find((s) => s.rank === 1);
	if (winner) {
		// Stop Hunt's points are rounds won; Fine Print's are heat points.
		const what = m.game === 'stop_hunt' ? `${winner.points} round${winner.points === 1 ? '' : 's'} won` : `${winner.points} pts`;
		return `${name(winner.seat_id)} wins · ${what}`;
	}
	if (m.phase === 'finished') return 'Finished';
	return 'Not finished';
}

/** The poster still, when the run stored one. */
export const posterOf = (m: Pick<MatchSummary, 'media'>) => m.media.find((f) => f.name === 'poster.png') ?? null;
export const videoOf = (m: Pick<MatchSummary, 'media'>) => m.media.find((f) => f.content_type.startsWith('video/')) ?? null;

/** The harness's summary of the run, stored with the match's media; only a run's main match has one. */
export const summaryOf = (m: Pick<MatchSummary, 'media'>) => m.media.find((f) => f.name === 'summary.json') ?? null;

/** What a run's side match is for. The harness plays a few beside the main match to check one
 *  thing, and they have no summary of their own. Null for a main match. */
export function sideNote(m: Pick<MatchSummary, 'name' | 'tags'>): string | null {
	if (m.tags.includes('determinism')) {
		return 'A short check beside the main run: two matches with one seed and the same entries, the second paused twice, must write the same frames and standings.';
	}
	if (m.tags.includes('replay')) {
		return 'The main run played again from the same seed and entries, with no pause and no organizer action, to check it writes the same match frame for frame.';
	}
	if (/\(organizer\)/.test(m.name)) {
		return "A short second match for the organizer's own actions: ending a round early, forfeiting an insider's profit to the pot and disqualifying a reader, each checked from the record.";
	}
	if (/rollover/i.test(m.name)) {
		return 'A short second match of two survivors and a small crowd that all stake one way, so a hand pays nobody and its pool rolls over to the next, as the rules say it must.';
	}
	return null;
}
