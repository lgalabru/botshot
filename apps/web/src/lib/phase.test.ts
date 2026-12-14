import { describe, expect, test } from 'bun:test';
import { entriesOpen, playerGuidance, stageName } from './phase.ts';
import type { Entry, Seat } from './api/types.ts';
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
	test('an entry that failed its check is not called in', () => {
		const seat: Seat = { id: 's1', name: 'Ada', kind: 'player', has_entry: true, eliminated: false, joined_at: '2026-01-01T00:00:00Z' };
		const sent = (status: 'pending' | 'passed' | 'failed'): Entry => ({
			kind: 'module', seat_id: 's1', stage: 0, submitted_at: '2026-01-01T00:00:00Z', locked: false, digest: 'd', summary: '', text: null,
			options: {}, files: [], house_id: null, check: { status, detail: null }
		});
		const open = match({ phase: 'registration', game: 'the_squeeze' });
		expect(playerGuidance(open, seat, sent('passed'))).toContain('is in');
		expect(playerGuidance(open, seat, sent('failed'))).toContain('failed its check');
		expect(playerGuidance(open, seat, sent('pending'))).toContain('being checked');
		expect(playerGuidance(open, seat)).toContain('is in');
	});
});
