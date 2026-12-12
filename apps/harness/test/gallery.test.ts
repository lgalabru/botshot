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
	expect(html.indexOf('<h2>fine_print')).toBeLessThan(html.indexOf('<h2>stop_hunt'));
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
