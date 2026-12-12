// Where a run keeps its files: runs/<game>/<stamp>/.
import { mkdirSync } from 'node:fs';
import { join } from 'node:path';

/** The run's start in UTC, to the second: "20261212-171648". */
export function stamp(d: Date): string {
	const p = (n: number) => String(n).padStart(2, '0');
	return `${d.getUTCFullYear()}${p(d.getUTCMonth() + 1)}${p(d.getUTCDate())}-${p(d.getUTCHours())}${p(d.getUTCMinutes())}${p(d.getUTCSeconds())}`;
}

/**
 * Makes this run's own folder and returns it. Two runs of one game started in the same
 * second would otherwise share a folder and overwrite each other's files, so the second
 * takes "<name>-2".
 */
export function claimRunDir(gameDir: string, name: string): string {
	mkdirSync(gameDir, { recursive: true });
	for (let n = 1; ; n++) {
		const dir = join(gameDir, n === 1 ? name : `${name}-${n}`);
		try {
			mkdirSync(dir);
			return dir;
		} catch (e) {
			if ((e as NodeJS.ErrnoException).code !== 'EEXIST') throw e;
		}
	}
}
