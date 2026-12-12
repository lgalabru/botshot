import { expect, test } from '@playwright/test';
import { act, createMatch, joinAs, organizer, phaseOf, playToTheEnd, shots, STAGE_TIMEOUT, tab } from './helpers.ts';

test('Stop Hunt: built-in traders play the bracket to a winner', async ({ browser }) => {
	const admin = await organizer(browser);
	const name = `E2E Stop Hunt ${Date.now()}`;
	// Players pick built-in traders below, which a match allows only when set up to.
	await createMatch(admin, 'Stop Hunt', name, { tick: [/^Built-in traders/] });

	// Three built-in traders take seats.
	await tab(admin, 'Seats');
	await admin.getByLabel('Kind').selectOption('house');
	const traders = await admin.getByLabel('Trader').locator('option').all();
	expect(traders.length).toBeGreaterThan(0);
	for (let i = 0; i < 3; i++) {
		const value = await traders[i % traders.length].getAttribute('value');
		await admin.getByLabel('Trader').selectOption(value!);
		await admin.getByLabel('Name (optional)').fill(`House ${i + 1}`);
		await admin.getByRole('button', { name: 'Add seat' }).click();
		await expect(admin.getByRole('cell', { name: `House ${i + 1}` })).toBeVisible();
	}

	await act(admin, 'Open registration');
	const code = (await admin.locator('code.code').textContent())!.trim();

	// A player joins and picks a built-in trader too.
	const player = await joinAs(browser, code, 'Osprey');
	await player.getByRole('radio').first().check();
	await player.getByRole('button', { name: 'Use this trader' }).click();
	await expect(player.getByText(/Built-in trader:/)).toBeVisible();
	await shots(player, 'player-model');

	await act(admin, 'Lock entries');
	await expect(phaseOf(admin)).toHaveAttribute('data-phase', 'locked');
	await tab(admin, 'Results');
	await expect(admin.getByRole('list', { name: 'Bracket' })).toBeVisible();

	await playToTheEnd(admin, async (stage) => {
		await expect(admin.getByRole('meter').first()).toBeVisible();
		await expect(admin.getByRole('heading', { name: /Pairing \d/ }).first()).toBeVisible();
		// Seeds start with a position, so the health bars must come to show a margin ratio as
		// ticks arrive, not stay on the empty state they had before the first step.
		await expect(admin.getByText(/^margin ratio \d/).first()).toBeVisible({ timeout: STAGE_TIMEOUT });
		if (stage === 0) {
			await shots(admin, 'console-live-stop-hunt');
			await tab(player, 'Live');
			await expect(player.getByRole('meter').first()).toBeVisible();
			await shots(player, 'player-live-stop-hunt');
		}
	});

	await tab(admin, 'Results');
	await expect(admin.getByText(/wins the bracket/)).toBeVisible();
	await expect(admin.getByText('champion', { exact: true })).toBeVisible();
	await shots(admin, 'console-results-stop-hunt');
});
