import { expect, test } from 'bun:test';
import { existsSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { claimRunDir, stamp } from '../src/rundir.ts';

test('the stamp is the UTC start to the second', () => {
	expect(stamp(new Date(Date.UTC(2026, 11, 2, 7, 5, 9)))).toBe('20261202-070509');
});

test('two runs started in the same second get a folder each', () => {
	const root = mkdtempSync(join(tmpdir(), 'rundir-'));
	try {
		const game = join(root, 'sandbox');
		const a = claimRunDir(game, '20261212-171648');
		const b = claimRunDir(game, '20261212-171648');
		const c = claimRunDir(game, '20261212-171648');
		expect(a).toBe(join(game, '20261212-171648'));
		expect(b).toBe(join(game, '20261212-171648-2'));
		expect(c).toBe(join(game, '20261212-171648-3'));
		for (const dir of [a, b, c]) expect(existsSync(dir)).toBe(true);
	} finally {
		rmSync(root, { recursive: true, force: true });
	}
});
