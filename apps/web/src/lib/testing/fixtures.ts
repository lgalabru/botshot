// Small contract-shaped values for unit tests.

import type { ArenaLive, GameInfo, Live, MatchView, SettingField } from '../api/types.ts';

export function field(partial: Partial<SettingField> & Pick<SettingField, 'key' | 'kind'>): SettingField {
	return {
		label: partial.key,
		help: '',
		group: 'General',
		min: null,
		max: null,
		step: null,
		unit: null,
		choices: null,
		length_from: null,
		default: 0,
		...partial
	};
}

export const scenarioChoices = [
	{ value: 'trend', label: 'Trend', note: null, available: true },
	{ value: 'range', label: 'Range', note: null, available: true },
	{ value: 'shock', label: 'Shock', note: 'Only on MTX', available: false }
];

export function game(): GameInfo {
	return {
		id: 'fine_print',
		name: 'Fine Print',
		summary: '',
		stage_label: 'Heat',
		entry_kind: 'prompt',
		settings: [
			field({ key: 'heats', kind: 'int', min: 1, max: 5, default: 2, group: 'Shape' }),
			field({ key: 'runs', kind: 'int', min: 1, max: 8, default: 3, group: 'Shape' }),
			field({
				key: 'scenarios',
				kind: 'choice_list',
				choices: scenarioChoices,
				length_from: 'heats',
				default: ['trend', 'range'],
				group: 'Market'
			}),
			field({ key: 'step_seconds', kind: 'float', min: 0.1, max: 5, default: 1.5, unit: 's', group: 'Clock' }),
			field({ key: 'baselines', kind: 'bool', default: true, group: 'Shape' }),
			field({ key: 'note', kind: 'text', default: '', group: 'Market' })
		],
		presets: [
			{ id: 'short', label: 'Short', description: '', settings: { heats: 1, runs: 1 } },
			{ id: 'long', label: 'Long', description: '', settings: { heats: 4 } }
		],
		engine: 'arena',
		number: 7,
		tagline: '',
		seats: { min: 2, max: 16 },
		entry: null,
		crowd: null,
		house: []
	};
}

export function match(partial: Partial<MatchView> = {}): MatchView {
	return {
		id: 'm1',
		name: 'Test match',
		game: 'fine_print',
		phase: 'running',
		settings: {},
		stage: 0,
		stage_count: 3,
		stage_label: 'Heat',
		join_open: false,
		seats: [],
		entries: [],
		results: [],
		standings: [],
		bracket: null,
		module_results: [],
		record_head: null,
		created_at: '2026-12-01T00:00:00Z',
		updated_at: '2026-12-01T00:00:00Z',
		has_replay: false,
		media: [],
		tags: [],
		...partial
	};
}

export function arena(id: string, steps: number[] = []): ArenaLive {
	return {
		id,
		seat_id: `seat-${id}`,
		run: 1,
		group: 'run 1',
		pairing: null,
		status: 'running',
		start_equity: 10_000,
		max_position: 10,
		series: {
			step: [...steps],
			mark: steps.map(() => 100),
			equity: steps.map(() => 10_000),
			position: steps.map(() => 0),
			margin_ratio: steps.map(() => null)
		}
	};
}

export function live(partial: Partial<Live> = {}): Live {
	return {
		stage: 0,
		segment: 'heat',
		segment_label: 'Heat 1',
		step: 2,
		steps: 100,
		turn: 1,
		turns: 10,
		step_ms: 500,
		resumes_at: null,
		arenas: [arena('a1', [1, 2]), arena('a2', [1, 2])],
		leaderboard: [],
		events: [],
		...partial
	};
}
