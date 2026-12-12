import { describe, expect, test } from 'bun:test';
import type { EntrySpec, ModuleEntry } from '../../api/types.ts';
import { field } from '../../testing/fixtures.ts';
import { checkDraft, checkFile, draftChanged, initialDraft } from './entry-form.ts';

const spec: EntrySpec = {
	text: { label: 'Brief', help: '', max_bytes: 10, placeholder: '' },
	options: [
		field({ key: 'risk', kind: 'choice', default: 'mid', choices: [{ value: 'low', label: 'Low', note: null, available: true }, { value: 'mid', label: 'Mid', note: null, available: true }] }),
		field({ key: 'every', kind: 'int', min: 1, max: 9, default: 3 })
	],
	files: [
		{ slot: 'model', label: 'Model', help: '', max_bytes: 100, required: true, accept: '.onnx' },
		{ slot: 'notes', label: 'Notes', help: '', max_bytes: 100, required: false, accept: 'text/*' }
	],
	rewrite_between_stages: true,
	public: false
};

function entry(partial: Partial<ModuleEntry> = {}): ModuleEntry {
	return {
		kind: 'module',
		seat_id: 's1',
		stage: 0,
		submitted_at: '2026-12-01T00:00:00Z',
		locked: false,
		digest: 'd',
		summary: '',
		text: 'hi',
		options: { risk: 'low', every: 2 },
		files: [],
		house_id: null,
		check: { status: 'passed', detail: null },
		...partial
	};
}

describe('entry form', () => {
	test('starts from the entry, or from defaults', () => {
		expect(initialDraft(spec, null)).toEqual({ text: '', options: { risk: 'mid', every: 3 } });
		expect(initialDraft(spec, entry())).toEqual({ text: 'hi', options: { risk: 'low', every: 2 } });
	});
	test('counts bytes, not characters', () => {
		const p = checkDraft(spec, { text: 'ééééé!', options: { risk: 'mid', every: 3 } }, entry({ files: [{ slot: 'model', filename: 'm.onnx', bytes: 5, digest: 'x' }] }));
		expect(p.text).toContain('11 bytes');
		expect(p.count).toBe(1);
	});
	test('checks options like settings, and required files', () => {
		const p = checkDraft(spec, { text: '', options: { risk: 'mid', every: 12 } }, null);
		expect(Object.keys(p.options)).toEqual(['every']);
		expect(p.files.model).toContain('required');
		expect(p.files.notes).toBeUndefined();
		expect(p.count).toBe(2);
	});
	test('knows when there is something to save', () => {
		const e = entry();
		expect(draftChanged(spec, initialDraft(spec, e), e)).toBe(false);
		expect(draftChanged(spec, { ...initialDraft(spec, e), text: 'new' }, e)).toBe(true);
		expect(draftChanged(spec, initialDraft(spec, null), null)).toBe(true);
	});
	test('refuses files that are too big or of the wrong type', () => {
		const [model, notes] = spec.files;
		expect(checkFile(model, { name: 'm.onnx', size: 50, type: '' })).toBeNull();
		expect(checkFile(model, { name: 'M.ONNX', size: 50, type: '' })).toBeNull();
		expect(checkFile(model, { name: 'm.onnx', size: 500, type: '' })).toContain('limit');
		expect(checkFile(model, { name: 'm.txt', size: 5, type: 'text/plain' })).toContain('.onnx');
		expect(checkFile(notes, { name: 'n.md', size: 5, type: 'text/markdown' })).toBeNull();
		expect(checkFile(notes, { name: 'n', size: 0, type: 'text/plain' })).toContain('empty');
	});
});
