// Fonts for headless Chromium, shared by this app's Playwright tests and the harness
// (apps/harness/src/recorder.ts imports it).
//
// Chromium needs at least one font it can fall back to, and crashes on its first line of text
// without one. Machines without system fonts are common (containers, CI, this project's dev
// box), so both packages depend on `dejavu-fonts-ttf` and point Chromium's fontconfig at it,
// which also makes screenshots and videos look the same on every machine. FONTCONFIG_FILE in
// the environment overrides this.

import { mkdirSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';

/** Writes a fontconfig file that knows only DejaVu (resolved from `fromDir`'s node_modules) and
 *  maps the generic families to it. Returns its path, or FONTCONFIG_FILE when that is set. */
export function fontconfigFile(fromDir: string): string {
	if (process.env.FONTCONFIG_FILE) return process.env.FONTCONFIG_FILE;
	const require = createRequire(join(fromDir, 'package.json'));
	const fonts = join(dirname(require.resolve('dejavu-fonts-ttf/package.json')), 'ttf');
	const cache = join(fromDir, 'node_modules/.cache/chromium-fonts');
	mkdirSync(cache, { recursive: true });
	const file = join(cache, 'fonts.conf');
	const alias = (generic: string, family: string) => `  <alias><family>${generic}</family><prefer><family>${family}</family></prefer></alias>`;
	writeFileSync(
		file,
		`<?xml version="1.0"?>\n<!DOCTYPE fontconfig SYSTEM "fonts.dtd">\n<fontconfig>\n  <dir>${fonts}</dir>\n  <cachedir>${cache}</cachedir>\n` +
			// Chromium resolves `system-ui` through the family `sans`; without it, regular-weight
			// text in the app's font stack falls back to the serif face.
			[alias('serif', 'DejaVu Serif'), alias('sans-serif', 'DejaVu Sans'), alias('sans', 'DejaVu Sans'), alias('monospace', 'DejaVu Sans Mono'), alias('system-ui', 'DejaVu Sans')].join('\n') +
			'\n</fontconfig>\n'
	);
	return file;
}
