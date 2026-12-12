// The catalog the mock serves. Its settings exercise every kind of field the form must handle,
// and it reports MTX and a configured model as unavailable, which is what a development machine
// without either looks like.

import type { Catalog, Choice, ScenarioInfo, SettingField } from '../src/lib/api/types.ts';

const practiceScenarios: ScenarioInfo[] = [
	{ id: 'trend', label: 'Trend', description: 'A steady drift with ordinary noise.', max_steps: null, fixed_steps: false, has_margin: false },
	{ id: 'range', label: 'Range', description: 'Price swings inside a band and keeps coming back.', max_steps: null, fixed_steps: false, has_margin: false },
	{ id: 'shock', label: 'Shock', description: 'Quiet, then one sharp move, then a slow recovery.', max_steps: null, fixed_steps: false, has_margin: false },
	{ id: 'squeeze', label: 'Squeeze', description: 'Volatile, with sudden runs in both directions. Trades on margin.', max_steps: null, fixed_steps: false, has_margin: true },
	{ id: 'cascade', label: 'Cascade', description: 'Falling steps that feed on themselves. Trades on margin.', max_steps: null, fixed_steps: false, has_margin: true }
];

const NO_MTX = 'This server has no MTX simulator.';

const marketChoices: Choice[] = [
	{ value: 'practice', label: 'Practice market', note: 'botshot’s own synthetic market. Its results say nothing about MTX.', available: true },
	{ value: 'mtx', label: 'MTX', note: NO_MTX, available: false }
];

function scenarioChoices(margin: boolean): Choice[] {
	return practiceScenarios
		.filter((s) => s.has_margin === margin)
		.map((s) => ({ value: s.id, label: s.label, note: s.description, available: true }));
}

function f(partial: Partial<SettingField> & Pick<SettingField, 'key' | 'label' | 'kind' | 'group' | 'default'>): SettingField {
	return { help: '', min: null, max: null, step: null, unit: null, choices: null, length_from: null, ...partial };
}

const finePrintSettings: SettingField[] = [
	f({ key: 'market', label: 'Market', kind: 'choice', group: 'Market', choices: marketChoices, default: 'practice', help: 'Where every arena runs.' }),
	f({ key: 'heats', label: 'Heats', kind: 'int', group: 'Shape', min: 1, max: 5, step: 1, default: 3, help: 'Timed rounds with locked prompts.' }),
	f({
		key: 'scenarios',
		label: 'Scenario for each heat',
		kind: 'choice_list',
		group: 'Market',
		choices: scenarioChoices(false),
		length_from: 'heats',
		default: ['trend', 'range', 'shock'],
		help: 'A different scenario each heat, so a prompt tuned to one has something to answer for.'
	}),
	f({ key: 'runs', label: 'Runs per prompt', kind: 'int', group: 'Shape', min: 1, max: 8, step: 1, default: 3, help: 'Independent runs of each prompt, averaged to take out luck.' }),
	f({ key: 'max_seats', label: 'Most teams', kind: 'int', group: 'Shape', min: 2, max: 32, step: 1, default: 16, help: 'Joining stops when this many teams have seats.' }),
	f({ key: 'baselines', label: 'Baselines', kind: 'bool', group: 'Shape', default: true, help: 'Run a do-nothing seat and two fixed rules alongside, for reference. Never ranked.' }),
	f({
		key: 'model',
		label: 'Prompt model',
		kind: 'choice',
		group: 'Model',
		choices: [
			{ value: 'configured', label: 'Configured model', note: 'No model endpoint is configured on this server.', available: false },
			{ value: 'test', label: 'Test model', note: 'Gives random valid answers and ignores the prompt. For trying the flow.', available: true }
		],
		default: 'test'
	}),
	f({ key: 'prompt_cap_bytes', label: 'Prompt cap', kind: 'int', group: 'Model', min: 100, max: 1024, step: 1, unit: 'bytes', default: 700, help: 'Bytes of UTF-8, not characters: an emoji is four.' }),
	f({ key: 'turns', label: 'Turns per heat', kind: 'int', group: 'Clock', min: 2, max: 120, step: 1, default: 60 }),
	f({ key: 'steps_per_turn', label: 'Steps per turn', kind: 'int', group: 'Clock', min: 2, max: 20, step: 1, default: 10 }),
	f({ key: 'step_seconds', label: 'Step length', kind: 'float', group: 'Clock', min: 0.1, max: 5, step: 0.1, unit: 's', default: 1.5 }),
	f({ key: 'note', label: 'Note to players', kind: 'text', group: 'Notes', default: '', help: 'Shown on every player’s dashboard.' })
];

const stopHuntSettings: SettingField[] = [
	f({ key: 'market', label: 'Market', kind: 'choice', group: 'Market', choices: marketChoices, default: 'practice' }),
	f({ key: 'scenario', label: 'Scenario', kind: 'choice', group: 'Market', choices: scenarioChoices(true), default: 'squeeze' }),
	f({ key: 'max_seats', label: 'Most teams', kind: 'int', group: 'Bracket', min: 2, max: 16, step: 1, default: 16 }),
	f({ key: 'house_choice', label: 'Built-in traders', kind: 'bool', group: 'Bracket', default: true, help: 'Let a seat play a built-in trader instead of uploading a model.' }),
	f({ key: 'leg_steps', label: 'Steps per leg', kind: 'int', group: 'Clock', min: 20, max: 720, step: 10, default: 360 }),
	f({ key: 'step_seconds', label: 'Step length', kind: 'float', group: 'Clock', min: 0.05, max: 2, step: 0.05, unit: 's', default: 0.5 }),
	f({ key: 'break_seconds', label: 'Break between legs', kind: 'int', group: 'Clock', min: 0, max: 300, step: 5, unit: 's', default: 60 }),
	f({ key: 'leverage', label: 'Starting leverage', kind: 'float', group: 'Position', min: 1, max: 20, step: 0.5, unit: '×', default: 5 }),
	f({
		key: 'start_side',
		label: 'Starting side',
		kind: 'choice',
		group: 'Position',
		choices: [
			{ value: 'long', label: 'Long', note: null, available: true },
			{ value: 'short', label: 'Short', note: null, available: true },
			{ value: 'drawn', label: 'Drawn from the seed', note: 'Each leg draws its side, so a Trader cannot know it in advance.', available: true }
		],
		default: 'drawn'
	}),
	f({ key: 'min_exposure', label: 'Minimum exposure', kind: 'float', group: 'Position', min: 0, max: 1, step: 0.05, default: 0.25, help: 'Below this share of the starting position a Trader pays a charge each step.' })
];

export const catalog: Catalog = {
	games: [
		{
			id: 'fine_print',
			name: 'Fine Print',
			summary: 'The whole entry is a short prompt for a shared model. Prompts are public.',
			stage_label: 'Heat',
			entry_kind: 'prompt',
			settings: finePrintSettings,
			presets: [
				{
					id: 'rehearsal',
					label: 'Rehearsal',
					description: 'Practice market and the test model, two short heats. For trying the flow.',
					settings: { market: 'practice', model: 'test', heats: 2, scenarios: ['trend', 'shock'], runs: 2, turns: 12, steps_per_turn: 5, step_seconds: 0.3 }
				},
				{
					id: 'alpha',
					label: 'Closed alpha',
					description: 'Three 15-minute heats on MTX with the configured model.',
					settings: { market: 'mtx', model: 'configured', heats: 3, runs: 3, turns: 60, steps_per_turn: 10, step_seconds: 1.5 }
				}
			]
		},
		{
			id: 'stop_hunt',
			name: 'Stop Hunt',
			summary: 'A one-against-one bracket of Trader models in volatile markets. Liquidation knocks you out.',
			stage_label: 'Round',
			entry_kind: 'model',
			settings: stopHuntSettings,
			presets: [
				{
					id: 'rehearsal',
					label: 'Rehearsal',
					description: 'Practice market, short legs, a five-second break.',
					settings: { market: 'practice', leg_steps: 60, step_seconds: 0.15, break_seconds: 5 }
				},
				{
					id: 'alpha',
					label: 'Alpha',
					description: 'Three-minute legs on MTX with a one-minute break.',
					settings: { market: 'mtx', leg_steps: 360, step_seconds: 0.5, break_seconds: 60 }
				}
			]
		}
	],
	markets: [
		{ id: 'practice', label: 'Practice market', description: 'botshot’s own synthetic market: fast and repeatable.', available: true, note: null, scenarios: practiceScenarios },
		{ id: 'mtx', label: 'MTX', description: 'Real Solana programs on an offline copy of mainnet.', available: false, note: NO_MTX, scenarios: [] }
	],
	models: [
		{ id: 'configured', label: 'Configured model', description: 'The model endpoint the server was started with.', available: false, note: 'No model endpoint is configured on this server.' },
		{ id: 'test', label: 'Test model', description: 'Random valid answers; ignores the prompt.', available: true, note: null }
	],
	house_traders: [
		{ id: 'steady', label: 'Steady', description: 'Holds the starting position and never trades.' },
		{ id: 'nervous', label: 'Nervous', description: 'Cuts its position in half when margin gets tight.' },
		{ id: 'momentum', label: 'Momentum', description: 'Leans into the last few moves.' }
	],
	fine_print: {
		fixed_instructions: [
			'You trade one perpetual market. Each turn you see a snapshot: the clock, the market, your account, your limits and the memo you wrote last turn.',
			'Answer with one JSON object and nothing else. Actions: "target" moves toward a position between -1 and 1 of your maximum; "quote" rests a bid and an ask at distances in basis points; "cancel_all" cancels resting orders.',
			'At most four actions and one of each type. "memo" (up to 200 bytes) comes back to you next turn. "say" (up to 100 bytes) is shown to spectators.'
		].join('\n\n'),
		answer_schema: {
			type: 'object',
			additionalProperties: false,
			required: ['actions'],
			properties: {
				actions: { type: 'array', maxItems: 4 },
				memo: { type: 'string', maxLength: 200 },
				say: { type: 'string', maxLength: 100 }
			}
		}
	},
	stop_hunt: {
		layout_version: 1,
		max_model_bytes: 16 * 1024 * 1024,
		tensors: [
			{ name: 'observation', direction: 'input', shape: [1, 24], dtype: 'float32' },
			{ name: 'state', direction: 'input', shape: [1, 16], dtype: 'float32' },
			{ name: 'action', direction: 'output', shape: [1, 2], dtype: 'float32' },
			{ name: 'state_out', direction: 'output', shape: [1, 16], dtype: 'float32' }
		],
		observation: [
			{ index: 0, name: 'time_left', meaning: 'Share of the leg still to run: 1.0 at the first step, falling to 0.0' },
			{ index: 1, name: 'returns[16]', meaning: 'Indexes 1 to 16: one-step log returns of the mark in percent, most recent first; 0.0 before there is history' },
			{ index: 17, name: 'spread', meaning: 'Best ask minus best bid, in percent of the mark' },
			{ index: 18, name: 'imbalance', meaning: '(bid size − ask size) / (bid size + ask size) at the top of the book, from −1.0 to 1.0' },
			{ index: 19, name: 'position', meaning: 'Position as a fraction of the maximum position, from −1.0 to 1.0' },
			{ index: 20, name: 'equity', meaning: 'Account value divided by its value at the start of the leg' },
			{ index: 21, name: 'margin_ratio', meaning: 'Maintenance requirement divided by equity: 0.0 with no position, 1.0 at liquidation' },
			{ index: 22, name: 'unrealized', meaning: 'Unrealized profit divided by starting account value' },
			{ index: 23, name: 'idle_charge', meaning: '1.0 while the minimum-exposure charge is being applied, otherwise 0.0' }
		],
		samples: [
			{ name: 'hold.onnx', description: 'Mock placeholder file for trying the upload. Not a working model.', url: '/api/samples/hold.onnx' },
			{ name: 'flatten.onnx', description: 'Mock placeholder file for trying the upload. Not a working model.', url: '/api/samples/flatten.onnx' }
		]
	}
};

export function game(id: string) {
	return catalog.games.find((g) => g.id === id) ?? null;
}

export function defaults(gameId: string): Record<string, unknown> {
	const g = game(gameId);
	return Object.fromEntries((g?.settings ?? []).map((s) => [s.key, s.default]));
}
