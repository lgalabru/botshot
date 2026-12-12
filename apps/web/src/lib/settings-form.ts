// The model behind the generated settings form. The form is built from
// `Catalog.games[].settings` alone, so a game can add or change a setting without the web app
// knowing its fields.

import type { GameInfo, Preset, SettingField, SettingValue, Settings } from './api/types.ts';

export interface FieldGroup {
	name: string;
	fields: SettingField[];
}

/** Fields grouped under their headings, groups in the order they first appear. */
export function groupFields(fields: SettingField[]): FieldGroup[] {
	const groups: FieldGroup[] = [];
	for (const field of fields) {
		let group = groups.find((g) => g.name === field.group);
		if (!group) {
			group = { name: field.group, fields: [] };
			groups.push(group);
		}
		group.fields.push(field);
	}
	return groups;
}

function cloneValue(value: SettingValue): SettingValue {
	return Array.isArray(value) ? [...value] : value;
}

/** Every field's default, overlaid with a preset's values and with list lengths made to agree. */
export function initialSettings(game: GameInfo, preset?: Preset | null): Settings {
	const values: Settings = {};
	for (const field of game.settings) values[field.key] = cloneValue(field.default);
	if (preset) {
		for (const [key, value] of Object.entries(preset.settings)) {
			if (game.settings.some((f) => f.key === key)) values[key] = cloneValue(value);
		}
	}
	return normalize(game.settings, values);
}

/** Starts from a match's stored settings, filling any field the match lacks with its default. */
export function settingsFromMatch(fields: SettingField[], stored: Settings): Settings {
	const values: Settings = {};
	for (const field of fields) {
		values[field.key] = cloneValue(field.key in stored ? stored[field.key] : field.default);
	}
	return normalize(fields, values);
}

/** The length a `choice_list` must have, read from the `int` setting it follows. */
export function listLength(field: SettingField, values: Settings): number | null {
	if (field.kind !== 'choice_list' || !field.length_from) return null;
	const raw = values[field.length_from];
	if (typeof raw !== 'number' || !Number.isFinite(raw)) return null;
	return Math.max(0, Math.floor(raw));
}

function firstAvailable(field: SettingField): string | null {
	return field.choices?.find((c) => c.available)?.value ?? field.choices?.[0]?.value ?? null;
}

/** Resizes every `choice_list` to the length its `length_from` setting gives. New items take the
 *  field's default at that position, or else repeat the last item, or else the first available
 *  choice. Returns a new object; `values` is not changed. */
export function normalize(fields: SettingField[], values: Settings): Settings {
	const out: Settings = { ...values };
	for (const field of fields) {
		const length = listLength(field, out);
		if (length == null) continue;
		const current = Array.isArray(out[field.key]) ? [...(out[field.key] as string[])] : [];
		const defaults = Array.isArray(field.default) ? field.default : [];
		if (current.length > length) {
			current.length = length;
		} else {
			while (current.length < length) {
				const fill =
					defaults[current.length] ?? current[current.length - 1] ?? firstAvailable(field);
				if (fill == null) break;
				current.push(fill);
			}
		}
		out[field.key] = current;
	}
	return out;
}

/** Sets one field and re-normalizes, so changing a length setting resizes its lists at once. */
export function setValue(
	fields: SettingField[],
	values: Settings,
	key: string,
	value: SettingValue
): Settings {
	return normalize(fields, { ...values, [key]: value });
}

/** Turns what an input holds into the value the setting stores. Number inputs that are empty or
 *  not numbers give NaN, which `validate` then reports. */
export function parseInput(field: SettingField, raw: string | boolean): SettingValue {
	switch (field.kind) {
		case 'bool':
			return raw === true || raw === 'true';
		case 'int':
		case 'float':
			return typeof raw === 'string' && raw.trim() !== '' ? Number(raw) : Number.NaN;
		default:
			return String(raw);
	}
}

function choiceProblem(field: SettingField, value: string): string | null {
	const choice = field.choices?.find((c) => c.value === value);
	if (!choice) return `“${value}” is not one of the choices`;
	if (!choice.available) {
		return choice.note ? `${choice.label} is not available: ${choice.note}` : `${choice.label} is not available`;
	}
	return null;
}

function rangeProblem(field: SettingField, value: number): string | null {
	const unit = field.unit ? ` ${field.unit}` : '';
	if (field.min != null && value < field.min) return `At least ${field.min}${unit}`;
	if (field.max != null && value > field.max) return `At most ${field.max}${unit}`;
	return null;
}

/** What is wrong with one field's value, in words, or null when it is fine. */
export function fieldProblem(field: SettingField, values: Settings): string | null {
	const value = values[field.key];
	switch (field.kind) {
		case 'int':
			if (typeof value !== 'number' || !Number.isFinite(value)) return 'Enter a number';
			if (!Number.isInteger(value)) return 'Enter a whole number';
			return rangeProblem(field, value);
		case 'float':
			if (typeof value !== 'number' || !Number.isFinite(value)) return 'Enter a number';
			return rangeProblem(field, value);
		case 'bool':
			return typeof value === 'boolean' ? null : 'Choose yes or no';
		case 'text':
			return typeof value === 'string' ? null : 'Enter text';
		case 'choice':
			return typeof value === 'string' ? choiceProblem(field, value) : 'Make a choice';
		case 'choice_list': {
			if (!Array.isArray(value)) return 'Make a choice for each item';
			const length = listLength(field, values);
			if (length != null && value.length !== length) return `Needs ${length} choices`;
			for (let i = 0; i < value.length; i++) {
				const problem = choiceProblem(field, value[i]);
				if (problem) return `${i + 1}: ${problem}`;
			}
			return null;
		}
	}
}

/** Every field's problem, keyed by setting key. Empty when the form can be sent. */
export function validate(fields: SettingField[], values: Settings): Record<string, string> {
	const problems: Record<string, string> = {};
	for (const field of fields) {
		const problem = fieldProblem(field, values);
		if (problem) problems[field.key] = problem;
	}
	return problems;
}

/** The preset whose every setting matches `values`, if any, so the form can show which preset
 *  is still in effect after edits. */
export function matchingPreset(game: GameInfo, values: Settings): Preset | null {
	return (
		game.presets.find((preset) =>
			Object.entries(preset.settings).every(
				([key, value]) => JSON.stringify(values[key]) === JSON.stringify(value)
			)
		) ?? null
	);
}
