import { describe, expect, test } from 'bun:test';
import {
	fieldProblem,
	groupFields,
	initialSettings,
	matchingPreset,
	normalize,
	parseInput,
	setValue,
	settingsFromMatch,
	validate
} from './settings-form.ts';
import { field, game, scenarioChoices } from './testing/fixtures.ts';

describe('groups', () => {
	test('keep the order groups first appear in', () => {
		const groups = groupFields(game().settings);
		expect(groups.map((g) => g.name)).toEqual(['Shape', 'Market', 'Clock']);
		expect(groups[0].fields.map((f) => f.key)).toEqual(['heats', 'runs', 'baselines']);
	});
});

describe('initial values', () => {
	test('defaults, with a preset laid over them', () => {
		const g = game();
		expect(initialSettings(g)).toMatchObject({ heats: 2, runs: 3, scenarios: ['trend', 'range'] });
		const short = initialSettings(g, g.presets[0]);
		expect(short).toMatchObject({ heats: 1, runs: 1, scenarios: ['trend'] });
	});
	test('a preset longer than the default list extends it from its last item', () => {
		const g = game();
		expect(initialSettings(g, g.presets[1]).scenarios).toEqual(['trend', 'range', 'range', 'range']);
	});
	test('defaults are copies, not shared with the catalog', () => {
		const g = game();
		const values = initialSettings(g);
		(values.scenarios as string[])[0] = 'range';
		expect(g.settings[2].default).toEqual(['trend', 'range']);
	});
	test('a stored match fills missing keys with defaults', () => {
		const g = game();
		expect(settingsFromMatch(g.settings, { heats: 3 })).toMatchObject({
			heats: 3,
			runs: 3,
			scenarios: ['trend', 'range', 'range']
		});
	});
});

describe('choice_list follows its length setting', () => {
	test('growing and shrinking', () => {
		const g = game();
		let values = initialSettings(g);
		values = setValue(g.settings, values, 'heats', 3);
		expect(values.scenarios).toEqual(['trend', 'range', 'range']);
		values = setValue(g.settings, values, 'heats', 1);
		expect(values.scenarios).toEqual(['trend']);
	});
	test('an empty list fills from the first available choice', () => {
		const fields = [
			field({ key: 'n', kind: 'int', default: 2 }),
			field({ key: 'list', kind: 'choice_list', length_from: 'n', choices: scenarioChoices.slice().reverse(), default: [] })
		];
		expect(normalize(fields, { n: 2, list: [] }).list).toEqual(['range', 'range']);
	});
	test('an invalid length leaves the list alone for validation to report', () => {
		const g = game();
		const values = setValue(g.settings, initialSettings(g), 'heats', Number.NaN);
		expect(values.scenarios).toEqual(['trend', 'range']);
		expect(validate(g.settings, values).heats).toBe('Enter a number');
	});
});

describe('validation', () => {
	const g = game();
	const ok = initialSettings(g);

	test('defaults are valid', () => {
		expect(validate(g.settings, ok)).toEqual({});
	});
	test('ints must be whole and in range', () => {
		const heats = g.settings[0];
		expect(fieldProblem(heats, { ...ok, heats: 1.5 })).toBe('Enter a whole number');
		expect(fieldProblem(heats, { ...ok, heats: 9 })).toBe('At most 5');
		expect(fieldProblem(heats, { ...ok, heats: 0 })).toBe('At least 1');
	});
	test('floats carry their unit in range messages', () => {
		expect(fieldProblem(g.settings[3], { ...ok, step_seconds: 9 })).toBe('At most 5 s');
	});
	test('an unavailable choice is refused with its note', () => {
		expect(fieldProblem(g.settings[2], { ...ok, scenarios: ['trend', 'shock'] })).toBe(
			'2: Shock is not available: Only on MTX'
		);
	});
	test('a list of the wrong length is refused', () => {
		expect(fieldProblem(g.settings[2], { ...ok, scenarios: ['trend'] })).toBe('Needs 2 choices');
	});
	test('unknown choices are refused', () => {
		const choice = field({ key: 'm', kind: 'choice', choices: scenarioChoices, default: 'trend' });
		expect(fieldProblem(choice, { m: 'nope' })).toBe('“nope” is not one of the choices');
	});
});

describe('inputs and presets', () => {
	test('parseInput', () => {
		const g = game();
		expect(parseInput(g.settings[0], '4')).toBe(4);
		expect(parseInput(g.settings[0], '')).toBeNaN();
		expect(parseInput(g.settings[4], false)).toBe(false);
		expect(parseInput(g.settings[5], 'hello')).toBe('hello');
	});
	test('matchingPreset notices when edits leave a preset', () => {
		const g = game();
		const values = initialSettings(g, g.presets[0]);
		expect(matchingPreset(g, values)?.id).toBe('short');
		expect(matchingPreset(g, setValue(g.settings, values, 'runs', 2))).toBeNull();
	});
});
