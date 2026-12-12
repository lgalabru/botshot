// The generic entry form's rules, kept apart from the component so they are tested: the text's
// byte budget, options checked like settings, and file slots (size, required).

import type { EntrySpec, FileSlot, ModuleEntry, SettingValue, Settings } from '../../api/types.ts';
import { utf8Length } from '../../bytes.ts';
import { validate } from '../../settings-form.ts';

export interface EntryDraft {
	text: string;
	options: Settings;
}

export interface EntryProblems {
	text?: string;
	options: Record<string, string>;
	files: Record<string, string>;
	count: number;
}

/** The form's starting values: the entry's own, or each option's default. */
export function initialDraft(spec: EntrySpec, entry: ModuleEntry | null): EntryDraft {
	const options: Settings = {};
	for (const field of spec.options) options[field.key] = (entry?.options?.[field.key] as SettingValue | undefined) ?? field.default;
	return { text: entry?.text ?? '', options };
}

export function checkDraft(spec: EntrySpec, draft: EntryDraft, entry: ModuleEntry | null): EntryProblems {
	const problems: EntryProblems = { options: {}, files: {}, count: 0 };
	if (spec.text) {
		const size = utf8Length(draft.text);
		if (size > spec.text.max_bytes) problems.text = `${size} bytes: ${size - spec.text.max_bytes} over the limit of ${spec.text.max_bytes}.`;
	}
	problems.options = validate(spec.options, draft.options);
	for (const slot of spec.files) {
		if (slot.required && !entry?.files.some((f) => f.slot === slot.slot)) problems.files[slot.slot] = `${slot.label} is required.`;
	}
	problems.count = (problems.text ? 1 : 0) + Object.keys(problems.options).length + Object.keys(problems.files).length;
	return problems;
}

/** Whether the draft differs from what the entry already holds. */
export function draftChanged(spec: EntrySpec, draft: EntryDraft, entry: ModuleEntry | null): boolean {
	const base = initialDraft(spec, entry);
	if (spec.text && (draft.text.trim() ? draft.text : '') !== (base.text.trim() ? base.text : '')) return true;
	return JSON.stringify(draft.options) !== JSON.stringify(base.options) || entry == null;
}

/** Refuses a file before it is sent: too large, or not of a type the slot accepts. */
export function checkFile(slot: FileSlot, file: { name: string; size: number; type: string }): string | null {
	if (file.size === 0) return 'The file is empty.';
	if (file.size > slot.max_bytes) return `${file.name} is ${file.size.toLocaleString('en-US')} bytes; the limit is ${slot.max_bytes.toLocaleString('en-US')}.`;
	const accept = slot.accept
		.split(',')
		.map((a) => a.trim().toLowerCase())
		.filter(Boolean);
	if (!accept.length) return null;
	const name = file.name.toLowerCase();
	const type = file.type.toLowerCase();
	const ok = accept.some((a) => (a.startsWith('.') ? name.endsWith(a) : a.endsWith('/*') ? type.startsWith(a.slice(0, -1)) : type === a));
	return ok ? null : `${slot.label} takes ${slot.accept}.`;
}
