import { expect, test } from '@playwright/test';
import { act, createMatch, joinAs, organizer, phaseOf, playToTheEnd, shots, STAGE_TIMEOUT, tab } from './helpers.ts';

test('Fine Print: create, register, enter, lock, run, results', async ({ browser }) => {
	const admin = await organizer(browser);
	await shots(admin, 'admin-list');
	const name = `E2E Fine Print ${Date.now()}`;
	await createMatch(admin, 'Fine Print', name, { shotAs: 'new-match' });
	await expect(phaseOf(admin)).toHaveAttribute('data-phase', 'draft');

	await act(admin, 'Open registration');
	await expect(phaseOf(admin)).toHaveAttribute('data-phase', 'registration');
	const code = (await admin.locator('code.code').textContent())!.trim();
	expect(code.length).toBeGreaterThan(3);

	// A player joins in their own browser and submits a prompt, watching the byte count.
	const player = await joinAs(browser, code, 'Kestrel', 'join');
	const prompt = player.getByLabel('Your prompt');
	await prompt.fill('Trade the trend. Cut size when wrong. 🚀');
	await expect(player.getByText(/^42 \/ \d+ bytes$/)).toBeVisible();
	await player.getByRole('button', { name: 'Submit prompt' }).click();
	await expect(player.getByText('Saved. Prompts are public')).toBeVisible();
	await shots(player, 'player-prompt');

	// The organizer seats a second team and writes its entry, so the match can lock.
	await tab(admin, 'Seats');
	await admin.getByLabel('Name', { exact: true }).fill('Heron');
	await admin.getByRole('button', { name: 'Add seat' }).click();
	await expect(admin.getByRole('cell', { name: 'Heron' })).toBeVisible();
	await shots(admin, 'console-seats');
	await tab(admin, 'Entries');
	const heron = admin.locator('li', { has: admin.getByText('Heron', { exact: true }) });
	await heron.getByRole('button', { name: 'Write entry' }).click();
	await heron.getByLabel('Prompt for Heron').fill('Fade every spike. Stay small.');
	await heron.getByRole('button', { name: 'Save for this seat' }).click();
	await expect(heron.getByText('Saved.')).toBeVisible();
	await expect(admin.getByText('Kestrel', { exact: true }).first()).toBeVisible();

	await act(admin, 'Lock entries');
	await expect(phaseOf(admin)).toHaveAttribute('data-phase', 'locked');

	await playToTheEnd(admin, async (stage) => {
		// Ticks arrive: the step counter moves and the leaderboard fills.
		const counter = admin.getByText(/^step \d+ \/ \d+/);
		await expect(counter).toBeVisible();
		const first = await counter.textContent();
		await expect(counter).not.toHaveText(first!);
		await expect(admin.getByRole('cell', { name: 'Kestrel' }).first()).toBeVisible();
		if (stage === 0) {
			// Let the heat run a while so the charts and figures have something to show.
			await expect
				.poll(async () => {
					const [, step, steps] = /^step (\d+) \/ (\d+)/.exec((await counter.textContent()) ?? '') ?? [];
					return Number(step) >= Math.min(15, Number(steps));
				}, { timeout: STAGE_TIMEOUT })
				.toBe(true);
			await shots(admin, 'console-live-fine-print');
			await tab(player, 'Live');
			await expect(player.getByText('Feed live')).toBeVisible();
			await expect(player.getByRole('cell', { name: /Kestrel/ }).first()).toBeVisible();
			await shots(player, 'player-live-fine-print');
		}
	});

	await expect(phaseOf(admin)).toHaveAttribute('data-phase', 'finished');
	await tab(admin, 'Results');
	await expect(admin.getByText('Final.')).toBeVisible();
	await expect(admin.getByRole('heading', { name: 'Standings' })).toBeVisible();
	await expect(admin.getByRole('heading', { name: /Heat 1/ })).toBeVisible();
	const download = admin.waitForEvent('download');
	await admin.getByRole('button', { name: 'Download record' }).click();
	expect((await download).suggestedFilename()).toMatch(/\.jsonl$/);
	await shots(admin, 'console-results-fine-print');

	await tab(player, 'Results');
	await expect(player.getByText('Final.')).toBeVisible();

	// A spectator sees the same match without signing in.
	const spectator = await (await browser.newContext()).newPage();
	await spectator.goto('/');
	await expect(spectator.getByRole('link', { name: new RegExp(`^${name}`) })).toBeVisible();
	await shots(spectator, 'home');
	await spectator.getByRole('link', { name: new RegExp(`^${name}`) }).click();
	await expect(spectator.getByRole('heading', { level: 1, name })).toBeVisible();
	await expect(spectator.getByText('Final.')).toBeVisible();
	await shots(spectator, 'watch-results-fine-print');
});
