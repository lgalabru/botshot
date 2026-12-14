import { expect, test } from 'bun:test';
import { storyOf } from '../../web/src/lib/runs/story.ts';
import type { RunSummary } from '../src/summary.ts';

function run(game: string, names: string[], points: number[], extra: Partial<RunSummary> = {}): RunSummary {
	return {
		harness_version: 1, game, preset: 'demo', passed: true, headline: '', started_at: '2026-01-01T00:00:00Z', ended_at: '2026-01-01T00:00:00Z',
		durations: { total_ms: 1, setup_ms: 1, match_ms: 1, stages_ms: [] },
		options: { seats: names.length, crowd: 0, model: null, video: false, pov: null, seed: 1, writer_model: 'w' },
		settings: {}, server: { url_kind: 'started', revision: null, binary_sha256: null, version: null, web_app: true },
		match: { id: 'm', name: 'n', phase: 'finished', stage_count: 1, record_head: null },
		seats: names.map((name, i) => ({ seat_id: `s${i + 1}`, name, kind: 'house', how: '', persona: null, temperament: null, entries: [] })),
		standings: names.map((_, i) => ({ seat_id: `s${i + 1}`, rank: i + 1, points: points[i] ?? 0 })),
		stages: [], model_usage: { writer: null, match: null }, crowd: null, feeds: [], checks: [], artefacts: {}, scenario: {}, error: null,
		...extra
	};
}

test('a game without a narrator says who won and who was out', () => {
	const story = storyOf(
		run('new_game', ['Ada', 'Bo', 'Cy', 'Dee'], [4, 3, 2, 1], {
			stages: [{ stage: 0, label: 'Match', voided: false, rows: [{ seat_id: 's1', rank: 1 }, { seat_id: 's4', rank: 4, eliminated: true }] }]
		})
	);
	expect(story).toEqual(['Ada won, ahead of Bo and Cy.', '1 of 4 seats was out by the end.']);
});

test('a run that never reached standings has no story', () => {
	expect(storyOf(run('paper_trail', [], []))).toEqual([]);
});

test('Paper Trail counts the busted, the forfeits and the one who got away', () => {
	const story = storyOf(
		run('paper_trail', ['Hothead', 'Whale watcher', 'Prior'], [432.4, 420, 0], {
			scenario: {
				insiders: [
					{ round: 1, choice: 'ORCA product_launch by person', busted: null, profit: 2149.45, forfeit: 0 },
					{ round: 1, choice: 'KITE merger by person', busted: '1:12', profit: 1354.1, forfeit: 1354.1 },
					{ round: 2, choice: 'VOLT recall by auto', busted: '3:18', profit: 5579.85, forfeit: 5579.85 }
				],
				false_alarms: { Hothead: 73, 'Whale watcher': 51, Prior: 0 },
				crowd_best: { name: 'Pip', cash: 13400.77 }
			}
		})
	);
	expect(story).toEqual([
		'Hothead was the best reader with 432, ahead of Whale watcher and Prior.',
		"Of 3 insiders over 2 rounds, 2 were busted and forfeited 6,934 to the crowd's pot; 1 got away, the best with +2,149 on ORCA product launch.",
		'Hothead raised the most false alarms, 73.',
		"The crowd's top trader, Pip, finished with 13,401 credits."
	]);
});

test('Stop Hunt names the final, how the matches were decided and a cancelled round', () => {
	const story = storyOf(
		run('stop_hunt_full', ['Patient', 'Rider', 'Sitter', 'Brawler'], [2, 1, 0, 0], {
			stages: [
				{ stage: 0, label: 'Round 1', voided: true, rows: [], summary: { cause: 'cancelled' } },
				{ stage: 1, label: 'Semi-finals', voided: false, rows: [], summary: { by: { knockout: 1, equity: 1, tiebreak: 0 } } },
				{ stage: 2, label: 'Final', voided: false, rows: [], summary: { by: { knockout: 0, equity: 1 } } }
			],
			scenario: {
				champion: 'Patient',
				matches: [
					{ round: 1, a: 'Patient', b: 'Sitter', winner: 'Patient', by: 'knockout' },
					{ round: 2, a: 'Rider', b: 'Patient', winner: 'Patient', by: 'equity' }
				],
				crowd: { picks: 12 },
				bracket_payout: { pool: 800, winners: ['Gus'] }
			}
		})
	);
	expect(story).toEqual([
		'Patient won the bracket of 4, beating Rider on equity in the final.',
		'Of the 3 matches, 2 were decided on equity and 1 by knockout.',
		'Round 1 was cancelled by the organizer part-way and played again.',
		'Spectators made 12 picks on the matches, and Gus took the bracket pool of 800 chips.'
	]);
});

test('notes of the wrong shape cost their own sentence and nothing else', () => {
	for (const game of ['burn_rate', 'earnings_call', 'fine_print', 'fine_print_shared', 'last_call', 'paper_trail', 'pick_off', 'sandbox', 'secret_ingredient', 'stop_hunt', 'stop_hunt_full', 'table_stakes', 'the_desk', 'the_pit', 'the_squeeze']) {
		for (const scenario of [null, 'text', [1, 2], { insiders: 'none', jumps: [null, 7], rounds: [null], rings: 'x', matches: [3], console: { stages: [null] }, busts: [null], eliminations: [null], rewrites: 'x' }]) {
			const story = storyOf(run(game, ['Ada', 'Bo'], [2, 1], { scenario: scenario as never, stages: [null, { rows: [null, { seat_id: 's1' }], summary: 7 }] as never }));
			expect(story.length).toBeGreaterThan(0);
			expect(story[0]).toContain('Ada');
			for (const sentence of story) expect(sentence).not.toMatch(/undefined|null|NaN|\[object/);
		}
	}
});
