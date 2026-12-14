import { expect, test } from 'bun:test';
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { renderGallery, scanRuns, writeGallery } from '../src/gallery.ts';
import type { RunSummary } from '../src/summary.ts';

function summary(game: string, started: string, passed: boolean, headline: string): RunSummary {
	return {
		harness_version: 1, game, preset: 'demo', passed, headline, started_at: started, ended_at: started,
		durations: { total_ms: 245_000, setup_ms: 5000, match_ms: 230_000, stages_ms: [] },
		options: { seats: 6, crowd: 20, model: 'test', video: true, pov: null, seed: 1, writer_model: 'w' },
		settings: {}, server: { url_kind: 'started', revision: null, binary_sha256: null, version: null, web_app: true },
		match: { id: 'm', name: 'n', phase: 'finished', stage_count: 3, record_head: null },
		seats: [], standings: [], stages: [],
		model_usage: { writer: { calls: 6, failed: 0, prompt_tokens: 1000, completion_tokens: 500, cost_usd: 0.0012, latency_ms: [] }, match: { tokens: 250 } },
		crowd: null, feeds: [],
		checks: passed ? [{ name: 'finished', status: 'pass', message: 'ok' }] : [{ name: 'record_chain', status: 'fail', message: 'line 3: <bad>' }],
		artefacts: {}, scenario: {}, error: null
	};
}

test('the gallery groups by game, newest first, escapes text and links relatively', () => {
	const html = renderGallery([
		{ path: 'fine_print/20260101-000000', summary: summary('fine_print', '2026-01-01T00:00:00Z', true, 'Old <win>'), hasPoster: true, hasVideo: true },
		{ path: 'fine_print/20260102-000000', summary: summary('fine_print', '2026-01-02T00:00:00Z', false, 'New run'), hasPoster: false, hasVideo: false },
		{ path: 'stop_hunt/20260101-000000', summary: summary('stop_hunt', '2026-01-01T00:00:00Z', true, 'Bracket'), hasPoster: true, hasVideo: true }
	]);
	expect(html.indexOf('New run')).toBeLessThan(html.indexOf('Old &lt;win&gt;'));
	expect(html.indexOf('<section id="fine_print">')).toBeGreaterThan(-1);
	expect(html.indexOf('<section id="fine_print">')).toBeLessThan(html.indexOf('<section id="stop_hunt">'));
	expect(html).toContain('src="fine_print/20260101-000000/video.webm"');
	expect(html).toContain('poster="fine_print/20260101-000000/poster.png"');
	expect(html).toContain('line 3: &lt;bad&gt;');
	expect(html).toContain('1,750 tokens · $0.0012');
	expect(html).toContain('4:05');
	expect(html).not.toMatch(/https?:\/\//);
});

test('scanning skips folders without a summary and writes index.html', () => {
	const root = mkdtempSync(join(tmpdir(), 'harness-gallery-'));
	mkdirSync(join(root, 'stop_hunt', 'a'), { recursive: true });
	mkdirSync(join(root, 'stop_hunt', 'b'), { recursive: true });
	writeFileSync(join(root, 'stop_hunt', 'a', 'summary.json'), JSON.stringify(summary('stop_hunt', '2026-01-01T00:00:00Z', true, 'Only one')));
	writeFileSync(join(root, 'stop_hunt', 'b', 'summary.json'), '{ half written');
	expect(scanRuns(root).length).toBe(1);
	const file = writeGallery(root);
	expect(readFileSync(file, 'utf8')).toContain('Only one');
});

test('each game opens with what it is, current formats before retired ones, and unknown ids as they are', () => {
	const html = renderGallery([
		{ path: 'stop_hunt/a', summary: summary('stop_hunt', '2026-01-01T00:00:00Z', true, 'Old bracket'), hasPoster: false, hasVideo: false },
		{ path: 'the_pit/a', summary: summary('the_pit', '2026-01-01T00:00:00Z', true, 'Pit'), hasPoster: false, hasVideo: false },
		{ path: 'burn_rate/a', summary: summary('burn_rate', '2026-01-01T00:00:00Z', true, 'Burn'), hasPoster: false, hasVideo: false },
		{ path: 'new_game/a', summary: summary('new_game', '2026-01-01T00:00:00Z', true, 'New'), hasPoster: false, hasVideo: false }
	]);
	const at = (id: string) => html.indexOf(`<section id="${id}">`);
	expect(at('burn_rate')).toBeLessThan(at('the_pit'));
	expect(at('the_pit')).toBeLessThan(at('stop_hunt'));
	expect(at('stop_hunt')).toBeLessThan(at('new_game'));
	expect(html).toContain('<h2>Burn Rate');
	expect(html).toContain('prices that double on a clock');
	expect(html).toContain('retired first version');
	expect(html).toContain('<h2>new_game');
	expect(html).toContain('<a href="#the_pit">The Pit</a>');
});

test('a run with standings tells its story, and links its second video when there is one', () => {
	const run = summary('some_game', '2026-01-01T00:00:00Z', true, 'A wins');
	run.seats = ['A <b>', 'B', 'C'].map((name, i) => ({ seat_id: `s${i + 1}`, name, kind: 'house', how: '', persona: null, temperament: null, entries: [] }));
	run.standings = [
		{ seat_id: 's2', rank: 2, points: 5 },
		{ seat_id: 's1', rank: 1, points: 9 },
		{ seat_id: 's3', rank: 3, points: 1 }
	];
	run.options.pov = 'admin';
	const html = renderGallery([{ path: 'some_game/a', summary: run, hasPoster: false, hasVideo: true, hasPov: true }]);
	expect(html).toContain('<p class="story">A &lt;b&gt; won, ahead of B and C.</p>');
	expect(html).toContain('href="some_game/a/video-pov.webm"');
	expect(html).toContain('the organizer&#39;s view');
	// No standings, no story: the card still stands.
	const bare = renderGallery([{ path: 'some_game/b', summary: summary('some_game', '2026-01-01T00:00:00Z', false, 'Stopped early'), hasPoster: false, hasVideo: false }]);
	expect(bare).not.toContain('class="story"');
	expect(bare).toContain('Stopped early');
});
