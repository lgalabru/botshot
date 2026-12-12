import { defineConfig, devices } from '@playwright/test';
import { fontconfigFile } from './e2e/fonts.ts';

// Chromium crashes on a machine with no system fonts: point it at DejaVu (e2e/fonts.ts). Set here,
// so the workers and the browsers they launch inherit it.
process.env.FONTCONFIG_FILE = fontconfigFile(import.meta.dirname);

// Against the mock by default: it is built and started here. Set BOTSHOT_E2E_URL to run the same
// tests against a running botshot-server instead (and BOTSHOT_E2E_ADMIN_KEY if it needs a key).
const external = process.env.BOTSHOT_E2E_URL;
const port = Number(process.env.BOTSHOT_E2E_PORT ?? 4180);

export default defineConfig({
	testDir: 'e2e',
	testMatch: '*.e2e.ts',
	timeout: 300_000,
	expect: { timeout: 15_000 },
	workers: 2,
	reporter: [['list']],
	use: {
		baseURL: external ?? `http://localhost:${port}`,
		trace: 'retain-on-failure',
		...devices['Desktop Chrome'],
		viewport: { width: 1360, height: 900 }
	},
	webServer: external
		? undefined
		: {
				command: 'bun run build && bun mock/main.ts',
				url: `http://localhost:${port}/health`,
				reuseExistingServer: false,
				timeout: 180_000,
				env: {
					BOTSHOT_MOCK_PORT: String(port),
					BOTSHOT_ADMIN_KEY: 'e2e-organizer-key',
					BOTSHOT_MOCK_SPEED: '5',
					BOTSHOT_MOCK_SEED: '0'
				}
			}
});
