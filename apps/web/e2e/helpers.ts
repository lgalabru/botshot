import { expect, type Browser, type Locator, type Page } from '@playwright/test';
import { mkdirSync } from 'node:fs';
import { join } from 'node:path';

/** The organizer key: the one the bundled mock is started with, unless running elsewhere. */
export const ADMIN_KEY = process.env.BOTSHOT_E2E_ADMIN_KEY ?? (process.env.BOTSHOT_E2E_URL ? null : 'e2e-organizer-key');

/** How long one stage may take. The mock runs fast; a real server runs at the settings' pace. */
export const STAGE_TIMEOUT = Number(process.env.BOTSHOT_E2E_STAGE_TIMEOUT_MS ?? 120_000);

const SHOTS = process.env.BOTSHOT_E2E_SHOTS;

/** Which preset the new-match form starts from: the first whose name matches. The default takes
 *  a rehearsal-sized one; BOTSHOT_E2E_PRESET (a regular expression) picks another, such as
 *  `quick` for a server whose quickest preset finishes in seconds. */
const PRESET = new RegExp(process.env.BOTSHOT_E2E_PRESET ?? '^(rehears|quick|short|test)', 'i');

/** Saves a screenshot in the current theme and in the other one, when BOTSHOT_E2E_SHOTS is set. */
export async function shots(page: Page, name: string): Promise<void> {
	if (!SHOTS) return;
	mkdirSync(SHOTS, { recursive: true });
	const toggle = page.getByRole('button', { name: /Switch to (light|dark) theme/ });
	const first = (await toggle.getAttribute('aria-label'))?.includes('light') ? 'dark' : 'light';
	await page.screenshot({ path: join(SHOTS, `${name}-${first}.png`), fullPage: true });
	await toggle.click();
	await page.waitForTimeout(250);
	await page.screenshot({ path: join(SHOTS, `${name}-${first === 'dark' ? 'light' : 'dark'}.png`), fullPage: true });
	await toggle.click();
}

export async function organizer(browser: Browser): Promise<Page> {
	const context = await browser.newContext();
	const page = await context.newPage();
	await page.goto('/admin');
	const keyField = page.getByLabel('Key', { exact: true });
	const newMatch = page.getByRole('button', { name: 'New match' });
	await expect(keyField.or(newMatch)).toBeVisible();
	if (await keyField.isVisible()) {
		if (!ADMIN_KEY) throw new Error('The server needs an organizer key: set BOTSHOT_E2E_ADMIN_KEY.');
		await keyField.fill(ADMIN_KEY);
		await page.getByRole('button', { name: 'Sign in' }).click();
	}
	await expect(newMatch).toBeVisible();
	return page;
}

/** Creates a match from the console's form. Picks a rehearsal-like preset when the server offers
 *  one, and the practice market and the test model wherever a setting offers them, since those
 *  are the contract's names for what runs without MTX or a model endpoint. */
export async function createMatch(
	page: Page,
	game: 'Fine Print' | 'Stop Hunt',
	name: string,
	options: { shotAs?: string; tick?: RegExp[] } = {}
): Promise<string> {
	await page.getByRole('button', { name: 'New match' }).click();
	// The form numbers games by their place in the design ("7. Fine Print").
	await page.getByRole('radio', { name: new RegExp(`^(\\d+\\. )?${game}`) }).check();
	const rehearsal = page.getByRole('group', { name: 'Start from' }).getByRole('radio', { name: PRESET }).first();
	if (await rehearsal.count()) await rehearsal.check();
	for (const value of ['practice', 'test']) {
		const radios = page.locator(`input[type=radio][value="${value}"]:not([disabled])`);
		for (const radio of await radios.all()) await radio.check();
	}
	// Switches the test needs on, where the server's form has them.
	for (const label of options.tick ?? []) {
		const box = page.getByRole('checkbox', { name: label });
		if (await box.count()) await box.first().check();
	}
	await page.getByLabel('Match name').fill(name);
	if (options.shotAs) await shots(page, options.shotAs);
	await page.getByRole('button', { name: 'Create match' }).click();
	await page.waitForURL(/\/admin\/matches\/[^/]+$/);
	await expect(page.getByRole('heading', { level: 1, name })).toBeVisible();
	return page.url().split('/').pop()!;
}

export function phaseOf(page: Page): Locator {
	return page.locator('header.head [data-phase]').first();
}

export async function act(page: Page, label: string): Promise<void> {
	const button = page.getByRole('group', { name: 'Match actions' }).getByRole('button', { name: label, exact: true });
	await expect(button).toBeEnabled();
	await button.click();
}

export async function tab(page: Page, name: string): Promise<void> {
	await page.getByRole('tab', { name: new RegExp(`^${name}`) }).click();
}

/** Plays every remaining stage: lock (between stages) and start, until the match is finished. */
export async function playToTheEnd(page: Page, onStage?: (stage: number) => Promise<void>): Promise<void> {
	for (let stage = 0; stage < 10; stage++) {
		const phase = await phaseOf(page).getAttribute('data-phase');
		if (phase === 'finished') return;
		if (phase === 'intermission') {
			await act(page, 'Lock entries');
			await expect(phaseOf(page)).toHaveAttribute('data-phase', 'locked');
		}
		await act(page, 'Start');
		await expect(phaseOf(page)).toHaveAttribute('data-phase', 'running');
		if (onStage) await onStage(stage);
		await expect(phaseOf(page)).toHaveAttribute('data-phase', /intermission|finished/, { timeout: STAGE_TIMEOUT });
	}
	throw new Error('The match did not finish within ten stages.');
}

export async function joinAs(browser: Browser, code: string, team: string, shotAs?: string): Promise<Page> {
	const context = await browser.newContext({ viewport: { width: 420, height: 900 } });
	const page = await context.newPage();
	await page.goto(`/join/${code}`);
	await expect(page.getByLabel('Join code')).toHaveValue(code);
	await page.getByLabel('Team name').fill(team);
	if (shotAs) await shots(page, shotAs);
	await page.getByRole('button', { name: 'Join', exact: true }).click();
	await page.waitForURL(/\/play\/[^/#]+$/);
	await expect(page.getByText(`Playing as`)).toBeVisible();
	return page;
}
