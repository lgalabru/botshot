// Records the spectator page in headless Chromium: /watch/<match>?broadcast=1 at 1600×900 with
// Playwright's video, stills on demand, and every console error and failed request, which the
// common checks turn into a failure. An optional second page records one player's or the
// organizer's point of view.

import { chromium, type Browser, type BrowserContext, type Page } from 'playwright';
import { mkdirSync, renameSync, existsSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import type { Log } from './log.ts';

export const SIZE = { width: 1600, height: 900 };

/** Chromium needs at least one font it can fall back to, and crashes on its first line of text
 *  without one. Machines without system fonts are common (containers, CI), so the harness ships
 *  DejaVu as a dependency and points Chromium's fontconfig at it, which also makes the videos look
 *  the same on every machine. FONTCONFIG_FILE in the environment overrides this. */
export function fontconfigFile(): string {
	if (process.env.FONTCONFIG_FILE) return process.env.FONTCONFIG_FILE;
	const fonts = join(dirname(require.resolve('dejavu-fonts-ttf/package.json')), 'ttf');
	const cache = join(import.meta.dir, '../node_modules/.cache/harness-fonts');
	mkdirSync(cache, { recursive: true });
	const file = join(cache, 'fonts.conf');
	const alias = (generic: string, family: string) => `  <alias><family>${generic}</family><prefer><family>${family}</family></prefer></alias>`;
	writeFileSync(
		file,
		`<?xml version="1.0"?>\n<!DOCTYPE fontconfig SYSTEM "fonts.dtd">\n<fontconfig>\n  <dir>${fonts}</dir>\n  <cachedir>${cache}</cachedir>\n` +
			[alias('serif', 'DejaVu Serif'), alias('sans-serif', 'DejaVu Sans'), alias('monospace', 'DejaVu Sans Mono'), alias('system-ui', 'DejaVu Sans')].join('\n') +
			'\n</fontconfig>\n'
	);
	return file;
}

export interface PageProblems {
	console_errors: string[];
	page_errors: string[];
	failed_requests: string[];
}

class Recorded {
	readonly problems: PageProblems = { console_errors: [], page_errors: [], failed_requests: [] };
	constructor(
		readonly context: BrowserContext,
		readonly page: Page,
		readonly label: string
	) {
		page.on('console', (m) => {
			if (m.type() === 'error') this.problems.console_errors.push(m.text().slice(0, 300));
		});
		page.on('pageerror', (e) => this.problems.page_errors.push(e.message.slice(0, 300)));
		page.on('requestfailed', (r) => {
			// A request cut off because the page is closing is not the page's fault.
			const why = r.failure()?.errorText ?? '';
			if (!/ERR_ABORTED/.test(why)) this.problems.failed_requests.push(`${r.method()} ${new URL(r.url()).pathname}: ${why}`);
		});
		page.on('response', (r) => {
			if (r.status() >= 400) this.problems.failed_requests.push(`${r.request().method()} ${new URL(r.url()).pathname}: ${r.status()}`);
		});
	}
}

export class Recorder {
	private browser: Browser | null = null;
	private main: Recorded | null = null;
	private pov: Recorded | null = null;
	readonly shots: string[] = [];
	posterTaken = false;
	private numbered = 0;

	constructor(
		readonly runDir: string,
		readonly log: Log
	) {}

	async start(base: string, matchId: string, pov: { kind: 'seat'; token: string } | { kind: 'admin'; key: string } | null): Promise<void> {
		mkdirSync(join(this.runDir, 'shots'), { recursive: true });
		this.browser = await chromium.launch({ headless: true, env: { ...process.env, FONTCONFIG_FILE: fontconfigFile() } });
		const mainCtx = await this.browser.newContext({
			viewport: SIZE,
			recordVideo: { dir: join(this.runDir, '.video-main'), size: SIZE },
			colorScheme: 'dark'
		});
		const page = await mainCtx.newPage();
		this.main = new Recorded(mainCtx, page, 'watch');
		await page.goto(`${base}/watch/${encodeURIComponent(matchId)}?broadcast=1`, { waitUntil: 'domcontentloaded' });
		this.log.line(`recording ${base}/watch/${matchId}?broadcast=1`);
		if (pov) {
			const ctx = await this.browser.newContext({
				viewport: SIZE,
				recordVideo: { dir: join(this.runDir, '.video-pov'), size: SIZE },
				colorScheme: 'dark'
			});
			if (pov.kind === 'admin') {
				// The web app keeps the organizer key in localStorage (src/lib/credentials.ts).
				await ctx.addInitScript((key: string) => localStorage.setItem('botshot.admin_key', key), pov.key);
			}
			const p = await ctx.newPage();
			this.pov = new Recorded(ctx, p, pov.kind);
			const url = pov.kind === 'admin'
				? `${base}/admin/matches/${encodeURIComponent(matchId)}`
				: `${base}/play/${encodeURIComponent(matchId)}#token=${encodeURIComponent(pov.token)}`;
			await p.goto(url, { waitUntil: 'domcontentloaded' });
		}
	}

	get active(): boolean {
		return this.main !== null;
	}

	async shot(name: string): Promise<void> {
		if (!this.main) return;
		// Numbered when asked, not when written, so two stills taken together keep their order.
		const file = join(this.runDir, 'shots', `${String(++this.numbered).padStart(2, '0')}-${name}.png`);
		try {
			await this.main.page.screenshot({ path: file });
			this.shots.push(file);
			this.log.line(`still: ${name}`);
		} catch (error) {
			this.log.warn(`still ${name} failed: ${(error as Error).message}`);
		}
	}

	async poster(): Promise<void> {
		if (!this.main || this.posterTaken) return;
		try {
			await this.main.page.screenshot({ path: join(this.runDir, 'poster.png') });
			this.posterTaken = true;
			this.log.line('poster taken');
		} catch (error) {
			this.log.warn(`poster failed: ${(error as Error).message}`);
		}
	}

	/** Closes the pages, which writes the videos, and moves them to video.webm and video-pov.webm. */
	async stop(): Promise<PageProblems & { pov: PageProblems | null }> {
		const problems = this.main?.problems ?? { console_errors: [], page_errors: [], failed_requests: [] };
		const povProblems = this.pov?.problems ?? null;
		const finish = async (rec: Recorded | null, target: string) => {
			if (!rec) return;
			const video = rec.page.video();
			await rec.context.close();
			const path = await video?.path();
			if (path && existsSync(path)) renameSync(path, join(this.runDir, target));
		};
		await finish(this.main, 'video.webm');
		await finish(this.pov, 'video-pov.webm');
		await this.browser?.close();
		this.main = null;
		this.pov = null;
		this.browser = null;
		return { ...problems, pov: povProblems };
	}
}
