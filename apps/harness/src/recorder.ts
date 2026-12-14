// Records the spectator page in headless Chromium: /watch/<match>?broadcast=1 at 1600×900 with
// Playwright's video, stills on demand, and every console error and failed request, which the
// common checks turn into a failure. An optional second page records one player's or the
// organizer's point of view, and an optional third shows the spectator page at phone width; every
// still is taken of each page that is open.

import { chromium, type Browser, type BrowserContext, type Page } from 'playwright';
import { mkdirSync, renameSync, existsSync } from 'node:fs';
import { join } from 'node:path';
import { fontconfigFile as sharedFontconfig } from '../../web/e2e/fonts.ts';
import type { Log } from './log.ts';
import type { StillView } from './scenario.ts';

export const SIZE = { width: 1600, height: 900 };
/** A phone, for a spectator's own page. */
export const PHONE = { width: 390, height: 844 };

/** Chromium's fonts: DejaVu from this package's dependencies, shared with the web app's own
 *  Playwright tests (apps/web/e2e/fonts.ts). FONTCONFIG_FILE in the environment overrides it. */
export const fontconfigFile = () => sharedFontconfig(join(import.meta.dir, '..'));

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
	private phone: Recorded | null = null;
	/** Pages shot on demand beside the broadcast, by id: no video. */
	private views = new Map<string, Recorded>();
	readonly shots: string[] = [];
	posterTaken = false;
	private numbered = 0;

	constructor(
		readonly runDir: string,
		readonly log: Log
	) {}

	async start(base: string, matchId: string, pov: { kind: 'seat'; token: string } | { kind: 'admin'; key: string } | null, extra: { phone?: boolean } = {}): Promise<void> {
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
			} else {
				// The recorder only watches over the seat's shoulder. A seat page that reads as visible
				// would keep a game's desk with heartbeats, and the seat's puppet is the person, not it.
				await ctx.addInitScript(() => {
					Object.defineProperty(document, 'visibilityState', { get: () => 'hidden' });
					Object.defineProperty(document, 'hidden', { get: () => true });
				});
			}
			const p = await ctx.newPage();
			this.pov = new Recorded(ctx, p, pov.kind);
			const url = pov.kind === 'admin'
				? `${base}/admin/matches/${encodeURIComponent(matchId)}`
				: `${base}/play/${encodeURIComponent(matchId)}#token=${encodeURIComponent(pov.token)}`;
			await p.goto(url, { waitUntil: 'domcontentloaded' });
		}
		if (extra.phone) {
			const ctx = await this.browser.newContext({ viewport: PHONE, deviceScaleFactor: 2, isMobile: true, hasTouch: true, colorScheme: 'dark' });
			const p = await ctx.newPage();
			this.phone = new Recorded(ctx, p, 'phone');
			await p.goto(`${base}/watch/${encodeURIComponent(matchId)}`, { waitUntil: 'domcontentloaded' });
		}
	}

	/** Opens a page for stills only, at its own size, with its own storage. */
	async addView(base: string, view: StillView, adminKey: string | null): Promise<void> {
		if (!this.browser) return;
		const ctx = await this.browser.newContext({ viewport: view.viewport, colorScheme: 'dark', deviceScaleFactor: 1 });
		const storage: Record<string, string> = { ...(view.storage ?? {}) };
		// The web app keeps the organizer key in localStorage (src/lib/credentials.ts).
		if (view.admin && adminKey) storage['botshot.admin_key'] = adminKey;
		await ctx.addInitScript((entries: Record<string, string>) => {
			for (const [k, v] of Object.entries(entries)) localStorage.setItem(k, v);
		}, storage);
		const page = await ctx.newPage();
		this.views.set(view.id, new Recorded(ctx, page, view.id));
		await page.goto(`${base}${view.path}`, { waitUntil: 'domcontentloaded' });
		this.log.line(`still view ${view.id} at ${view.viewport.width}×${view.viewport.height}: ${view.path}`);
	}

	get viewIds(): string[] {
		return [...this.views.keys()];
	}

	get active(): boolean {
		return this.main !== null;
	}

	/**
	 * A still of the broadcast, with the `--pov` and `--phone` pages beside it, or of the view
	 * `viewId` alone (named `<viewId>-<name>`).
	 */
	async shot(name: string, viewId?: string): Promise<void> {
		const view = viewId ? (this.views.get(viewId) ?? null) : null;
		if (viewId ? !view : !this.main) return;
		if (viewId) name = `${viewId}-${name}`;
		// Numbered when asked, not when written, so two stills taken together keep their order.
		const stem = join(this.runDir, 'shots', `${String(++this.numbered).padStart(2, '0')}-${name}`);
		// The broadcast and the phone fit their screens. A view, a seat's page or the organizer's
		// scrolls, and its still is the whole page so what sits below the fold is seen too.
		const pages: [Recorded | null, string, boolean][] = view
			? [[view, '', true]]
			: [[this.main, '', false], [this.pov, `-${this.pov?.label}`, true], [this.phone, '-phone', false]];
		for (const [rec, suffix, fullPage] of pages) {
			if (!rec) continue;
			const file = `${stem}${suffix}.png`;
			try {
				await rec.page.screenshot({ path: file, fullPage });
				this.shots.push(file);
				if (!suffix) this.log.line(`still: ${name}`);
			} catch (error) {
				this.log.warn(`still ${name}${suffix} failed: ${(error as Error).message}`);
			}
		}
	}

	/**
	 * A still of one spectator's page on a phone: a page of its own at 390×844, signed in as that
	 * spectator the way the web app keeps a crowd token (src/lib/credentials.ts), shot once it
	 * has drawn and closed again. Its console errors and failed requests count as the main page's.
	 */
	async spectatorPhone(name: string, base: string, matchId: string, spectator: { spectator_id: string; token: string; name: string }): Promise<void> {
		if (!this.browser || !this.main) return;
		const file = join(this.runDir, 'shots', `${String(++this.numbered).padStart(2, '0')}-${name}.png`);
		const context = await this.browser.newContext({ viewport: PHONE, colorScheme: 'dark', isMobile: true, hasTouch: true });
		try {
			const held = [{ match_id: matchId, spectator_id: spectator.spectator_id, token: spectator.token, name: spectator.name, saved_at: new Date().toISOString() }];
			await context.addInitScript((value: string) => localStorage.setItem('botshot.crowd', value), JSON.stringify(held));
			const page = await context.newPage();
			const watched = new Recorded(context, page, 'phone');
			await page.goto(`${base}/watch/${encodeURIComponent(matchId)}`, { waitUntil: 'domcontentloaded' });
			await Bun.sleep(2500);
			await page.screenshot({ path: file });
			this.shots.push(file);
			for (const key of ['console_errors', 'page_errors', 'failed_requests'] as const) this.main.problems[key].push(...watched.problems[key]);
			this.log.line(`still: ${name} (phone, as ${spectator.name})`);
		} catch (error) {
			this.log.warn(`phone still ${name} failed: ${(error as Error).message}`);
		} finally {
			await context.close().catch(() => undefined);
		}
	}

	/**
	 * Waits until no full-width banner has been on the page for a second, at most `limitMs`.
	 * Banners queue: a match that ends on several eliminations is still showing them, and then
	 * the winner, seconds after it finishes. A final still or the end of the video taken at a
	 * fixed delay would land on one of them.
	 */
	async quiet(limitMs: number): Promise<void> {
		if (!this.main) return;
		const end = Date.now() + limitMs;
		let clear = 0;
		while (Date.now() < end && clear < 4) {
			const showing = await this.main.page.locator('.host .banner').count().catch(() => 0);
			clear = showing === 0 ? clear + 1 : 0;
			await Bun.sleep(250);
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
		// A still view's page errors count as the broadcast's: it is the same app.
		for (const view of this.views.values()) {
			for (const key of ['console_errors', 'page_errors', 'failed_requests'] as const) problems[key].push(...view.problems[key].map((x) => `${view.label}: ${x}`));
			await view.context.close().catch(() => {});
		}
		this.views.clear();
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
		await this.phone?.context.close();
		await this.browser?.close();
		this.main = null;
		this.pov = null;
		this.phone = null;
		this.browser = null;
		return { ...problems, pov: povProblems };
	}
}
