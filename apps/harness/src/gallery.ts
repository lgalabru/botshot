// runs/index.html: a static, self-contained gallery of every run, grouped by game, newest first.
// Each game's section opens with what the game is, and each run says what happened in it, both
// so that someone who was not there can pick a video and know what they are watching.
// Links are relative so the folder can be copied or opened from disk with no network.

import { existsSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { aboutOf, gameOrder } from '../../web/src/lib/runs/about.ts';
import { storyOf } from '../../web/src/lib/runs/story.ts';
import type { RunSummary } from './summary.ts';

export interface GalleryRun {
	/** Relative to runs/: "<game>/<stamp>". */
	path: string;
	summary: RunSummary;
	hasPoster: boolean;
	hasVideo: boolean;
	/** A second video from another seat: the organizer's console or a player's page. */
	hasPov?: boolean;
}

function esc(text: unknown): string {
	return String(text ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]!);
}

function duration(ms: number): string {
	const s = Math.round(ms / 1000);
	return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}

function tokens(run: RunSummary): string {
	const w = run.model_usage?.writer;
	const writer = w ? w.prompt_tokens + w.completion_tokens : 0;
	const m = run.model_usage?.match as { tokens?: number; calls?: number; cost_usd?: number | null } | null;
	const match = typeof m?.tokens === 'number' ? m.tokens : 0;
	const priced = w?.cost_usd != null || m?.cost_usd != null;
	const cost = priced ? ` · $${((w?.cost_usd ?? 0) + (m?.cost_usd ?? 0)).toFixed(4)}` : '';
	const calls = m?.calls ? `${m.calls.toLocaleString('en-US')} model calls · ` : '';
	return `${calls}${(writer + match).toLocaleString('en-US')} tokens${cost}`;
}

/** The model the match's agents used: the setting the server kept, else the option asked for. */
function modelOf(run: RunSummary): string | null {
	const set = (run.settings as { model?: unknown } | null)?.model;
	return typeof set === 'string' ? set : run.options.model;
}

/** Whose screen the second video shows, when the run asked for one. */
function povOf(run: RunSummary): string | null {
	if (run.options.pov === 'admin') return "the organizer's view";
	if (run.options.pov === 'seat') return "a player's view";
	return null;
}

function checkCounts(run: RunSummary): string {
	const n = (status: string) => run.checks.filter((c) => c.status === status).length;
	const parts = [`${n('pass')} checks passed`];
	if (n('fail')) parts.push(`${n('fail')} failed`);
	if (n('skip')) parts.push(`${n('skip')} skipped`);
	return parts.join(', ');
}

export function renderGallery(runs: GalleryRun[]): string {
	const byGame = new Map<string, GalleryRun[]>();
	for (const run of runs) {
		const list = byGame.get(run.summary.game) ?? [];
		list.push(run);
		byGame.set(run.summary.game, list);
	}
	const games = [...byGame.keys()].sort(gameOrder);
	const sections = games.map((game) => {
		const about = aboutOf(game);
		const list = byGame.get(game)!.sort((a, b) => b.summary.started_at.localeCompare(a.summary.started_at));
		const cards = list.map((run) => {
			const s = run.summary;
			const failed = s.checks.filter((c) => c.status === 'fail');
			const story = storyOf(s);
			const pov = povOf(s);
			const media = run.hasVideo
				? `<video controls preload="none" ${run.hasPoster ? `poster="${esc(run.path)}/poster.png"` : ''} src="${esc(run.path)}/video.webm"></video>`
				: run.hasPoster
					? `<img alt="Poster of the run" src="${esc(run.path)}/poster.png">`
					: `<div class="none">No video</div>`;
			return `<article class="run ${s.passed ? 'pass' : 'fail'}">
  ${media}
  <div class="meta">
    <div class="top"><span class="badge">${s.passed ? 'PASS' : 'FAIL'}</span> <a href="${esc(run.path)}/summary.json">${esc(s.started_at.replace('T', ' ').slice(0, 19))}</a> · ${esc(s.preset)}${modelOf(s) ? ` · model ${esc(modelOf(s)!)}` : ''}</div>
    <p class="headline">${esc(s.headline)}</p>
    ${story.length ? `<p class="story">${esc(story.join(' '))}</p>` : ''}
    <p class="facts">${duration(s.durations.total_ms)} · ${s.options.seats} seats · crowd ${s.options.crowd} · seed ${esc(s.options.seed)} · ${esc(tokens(s))} · ${checkCounts(s)}</p>
    ${failed.length ? `<ul class="failed">${failed.map((c) => `<li><b>${esc(c.name)}</b>: ${esc(c.message.length > 220 ? `${c.message.slice(0, 220)}…` : c.message)}</li>`).join('')}</ul>` : ''}
    <p class="links">${run.hasPov && pov ? `<a href="${esc(run.path)}/video-pov.webm">${esc(pov)}</a> · ` : ''}<a href="${esc(run.path)}/shots/">stills</a> · <a href="${esc(run.path)}/record.jsonl">record</a> · <a href="${esc(run.path)}/harness.log">harness.log</a> · <a href="${esc(run.path)}/server.log">server.log</a></p>
  </div>
</article>`;
		});
		const tag = about.retired ? '<span class="tag">retired first version</span>' : about.reference ? '<span class="tag">reference game</span>' : '';
		return `<section id="${esc(game)}"><h2>${esc(about.title)} ${tag}<small>${about.title === game ? '' : `${esc(game)} · `}${list.length} run${list.length === 1 ? '' : 's'}</small></h2>
${about.about ? `<p class="about">${esc(about.about)}</p>` : ''}
<div class="grid">${cards.join('\n')}</div></section>`;
	});
	const nav = games.map((game) => `<a href="#${esc(game)}">${esc(aboutOf(game).title)}</a>`).join('');
	return `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>botshot harness runs</title>
<style>
:root { --bg: #f6f6f4; --fg: #1b1b1a; --card: #fff; --line: #ddd; --pass: #1f7a3a; --fail: #b3261e; --muted: #666; }
@media (prefers-color-scheme: dark) { :root { --bg: #121212; --fg: #eee; --card: #1d1d1d; --line: #333; --pass: #5fd07f; --fail: #ff7b72; --muted: #aaa; } }
body { margin: 0; padding: 24px 16px; background: var(--bg); color: var(--fg); font: 15px/1.45 system-ui, sans-serif; }
body > * { max-width: 1400px; margin-left: auto; margin-right: auto; }
h1 { margin: 0 0 4px; } h2 { margin: 40px 0 6px; } h2 small { color: var(--muted); font-weight: 400; font-size: 14px; margin-left: 8px; }
.lede { max-width: 80ch; margin: 6px auto 0 0; }
nav { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 14px; }
nav a { text-decoration: none; font-size: 13px; padding: 3px 10px; border: 1px solid var(--line); border-radius: 999px; background: var(--card); }
.tag { font-size: 11px; font-weight: 600; letter-spacing: 0.04em; text-transform: uppercase; color: var(--muted); border: 1px solid var(--line); border-radius: 4px; padding: 1px 6px; vertical-align: middle; }
.about { max-width: 90ch; margin: 0 auto 14px 0; color: var(--muted); }
.story { margin: 6px 0 8px; }
.grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 420px), 1fr)); gap: 16px; }
.run { max-width: 720px; background: var(--card); border: 1px solid var(--line); border-radius: 10px; overflow: hidden; border-top: 4px solid var(--pass); }
.run.fail { border-top-color: var(--fail); }
.run video, .run img, .none { display: block; width: 100%; aspect-ratio: 16 / 9; background: #000; object-fit: contain; }
.none { color: #888; display: grid; place-items: center; }
.meta { padding: 10px 14px 14px; }
.badge { font-weight: 700; font-size: 12px; padding: 2px 6px; border-radius: 4px; color: #fff; background: var(--pass); }
.fail .badge { background: var(--fail); }
.headline { font-weight: 600; margin: 8px 0 4px; } .facts, .links { color: var(--muted); margin: 4px 0; font-size: 13px; }
.failed { color: var(--fail); font-size: 13px; padding-left: 18px; margin: 6px 0; }
a { color: inherit; }
</style></head>
<body><header><h1>botshot harness runs</h1>
<p class="lede">Each run is one whole match played against the real server by simulated teams and a simulated crowd, filmed from the broadcast page, and then checked from its record. Under each video: who won, what happened, and what the run cost.</p>
<p class="facts">${runs.length} run${runs.length === 1 ? '' : 's'} of ${games.length} game${games.length === 1 ? '' : 's'} · generated ${esc(new Date().toISOString().slice(0, 19).replace('T', ' '))} UTC</p>
${games.length > 1 ? `<nav>${nav}</nav>` : ''}</header>
${sections.join('\n') || '<p>No runs yet.</p>'}
</body></html>
`;
}

/** Reads every runs/<game>/<stamp>/summary.json. Folders without one are skipped. */
export function scanRuns(root: string): GalleryRun[] {
	const runs: GalleryRun[] = [];
	if (!existsSync(root)) return runs;
	for (const game of readdirSync(root)) {
		const gameDir = join(root, game);
		if (!statSync(gameDir).isDirectory()) continue;
		for (const stamp of readdirSync(gameDir)) {
			const file = join(gameDir, stamp, 'summary.json');
			if (!existsSync(file)) continue;
			try {
				const summary = JSON.parse(readFileSync(file, 'utf8')) as RunSummary;
				runs.push({
					path: `${game}/${stamp}`,
					summary,
					hasPoster: existsSync(join(gameDir, stamp, 'poster.png')),
					hasVideo: existsSync(join(gameDir, stamp, 'video.webm')),
					hasPov: existsSync(join(gameDir, stamp, 'video-pov.webm'))
				});
			} catch {
				// A half-written summary from a run that was killed: leave it out.
			}
		}
	}
	return runs;
}

export function writeGallery(root: string): string {
	const file = join(root, 'index.html');
	writeFileSync(file, renderGallery(scanRuns(root)));
	return file;
}
