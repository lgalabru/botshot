// Helpers for recorded runs: matches the harness tagged `harness`, shown on /runs and the home page.

import type { MatchSummary, MatchView } from '../api/types.ts';
import { nameOf } from '../games/meta.ts';

export const RUN_TAG = 'harness';

export const isRun = (m: Pick<MatchSummary, 'tags'>) => m.tags.includes(RUN_TAG);

/** Runs grouped by game, newest first inside each group; groups ordered by their newest run. */
export function groupRuns<T extends Pick<MatchSummary, 'game' | 'tags' | 'created_at'>>(matches: readonly T[]): { game: string; name: string; runs: T[] }[] {
	const groups = new Map<string, T[]>();
	for (const m of matches) {
		if (!isRun(m)) continue;
		const list = groups.get(m.game) ?? [];
		list.push(m);
		groups.set(m.game, list);
	}
	return [...groups.entries()]
		.map(([game, runs]) => ({ game, name: nameOf(game), runs: runs.sort((a, b) => b.created_at.localeCompare(a.created_at)) }))
		.sort((a, b) => b.runs[0]!.created_at.localeCompare(a.runs[0]!.created_at));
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
