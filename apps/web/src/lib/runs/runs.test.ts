import { describe, expect, test } from 'bun:test';
import { groupRuns, resultHeadline, runSeconds, sideNote, summaryOf } from './runs.ts';
import type { GameId, MatchView } from '../api/types.ts';

const s = (game: GameId, created: string, tags = ['harness']) => ({ game, tags, created_at: created, media: [] });

describe('runs', () => {
	test('groups harness runs by game, newest first, current formats before retired ones and the reference game', () => {
		const g = groupRuns([s('sandbox', '2026-01-01'), s('stop_hunt', '2026-01-03'), s('sandbox', '2026-01-02'), s('sandbox', '2026-01-05', []), s('the_pit', '2026-01-01'), s('burn_rate', '2025-12-01')]);
		expect(g.map((x) => x.game)).toEqual(['burn_rate', 'the_pit', 'stop_hunt', 'sandbox']);
		expect(g.map((x) => x.name)).toEqual(['Burn Rate', 'The Pit', 'Stop Hunt, stage one', 'Coin Toss']);
		expect(g[3]!.runs.map((r) => r.created_at)).toEqual(['2026-01-02', '2026-01-01']);
	});
	test('side matches come after the main runs of their game', () => {
		const g = groupRuns([
			{ ...s('the_squeeze', '2026-01-03', ['harness', 'replay']), name: 'Run 1 (replay)' },
			{ ...s('the_squeeze', '2026-01-02'), name: 'Run 1' },
			{ ...s('the_squeeze', '2026-01-01'), name: 'Run 0' }
		]);
		expect(g[0]!.runs.map((r) => r.name)).toEqual(['Run 1', 'Run 0', 'Run 1 (replay)']);
	});
	test('a main run has a summary; a side match says what it checks', () => {
		expect(summaryOf({ media: [{ name: 'summary.json', content_type: 'application/json' }] } as never)).not.toBeNull();
		expect(summaryOf({ media: [] })).toBeNull();
		expect(sideNote({ name: 'Harness the_squeeze 1 (replay)', tags: ['harness', 'replay'] })).toContain('played again');
		expect(sideNote({ name: 'first (determinism)', tags: ['harness', 'determinism'] })).toContain('same frames');
		expect(sideNote({ name: 'Paper Trail (organizer)', tags: ['harness'] })).toContain('disqualifying');
		expect(sideNote({ name: 'Harness last_call rollover', tags: ['harness'] })).toContain('pool rolls over');
		expect(sideNote({ name: 'Harness burn_rate 1', tags: ['harness'] })).toBeNull();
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
