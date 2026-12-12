import { describe, expect, test } from 'bun:test';
import { entriesOpen, playerGuidance, stageName } from './phase.ts';
import { match } from './testing/fixtures.ts';

describe('phase words', () => {
	test('stageName counts from one', () => {
		expect(stageName({ stage: 1, stage_label: 'Heat', stage_count: 3 })).toBe('Heat 2 of 3');
		expect(stageName({ stage: 0, stage_label: 'Round', stage_count: 0 })).toBe('Round 1');
	});
	test('entries are open in registration, and between heats only in Fine Print', () => {
		expect(entriesOpen(match({ phase: 'registration' }))).toBe(true);
		expect(entriesOpen(match({ phase: 'intermission' }))).toBe(true);
		expect(entriesOpen(match({ phase: 'intermission', game: 'stop_hunt' }))).toBe(false);
		expect(entriesOpen(match({ phase: 'locked' }))).toBe(false);
	});
	test('guidance names the rewrite window between heats', () => {
		expect(playerGuidance(match({ phase: 'intermission', stage: 1 }), null)).toContain('rewrite');
	});
});
