import { describe, expect, test } from 'bun:test';
import { groupRuns, resultHeadline, runSeconds } from './runs.ts';
import type { GameId, MatchView } from '../api/types.ts';

const s = (game: GameId, created: string, tags = ['harness']) => ({ game, tags, created_at: created, media: [] });

describe('runs', () => {
	test('groups harness runs by game, newest first', () => {
		const g = groupRuns([s('sandbox', '2026-01-01'), s('stop_hunt', '2026-01-03'), s('sandbox', '2026-01-02'), s('sandbox', '2026-01-05', [])]);
		expect(g.map((x) => x.game)).toEqual(['stop_hunt', 'sandbox']);
		expect(g[1]!.runs.map((r) => r.created_at)).toEqual(['2026-01-02', '2026-01-01']);
	});
	test('duration never negative', () => {
		expect(runSeconds({ created_at: '2026-01-01T00:00:00Z', updated_at: '2026-01-01T00:01:30Z' })).toBe(90);
		expect(runSeconds({ created_at: 'x', updated_at: 'y' })).toBe(0);
	});
	test('headline names the module winner', () => {
		const m = {
			phase: 'finished',
			seats: [{ id: 's1', name: 'Alpha' }],
			standings: [],
			module_results: [{ voided: false, rows: [{ seat_id: 's1', rank: 1, headline: '42 chips', score: 42 }] }]
		} as unknown as MatchView;
		expect(resultHeadline(m)).toBe('Alpha wins · 42 chips');
	});
});
