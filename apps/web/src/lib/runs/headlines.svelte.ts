// Fetches each run's full view, a few at a time, for the one-line result the list shows.

import { getMatch } from '../api/client.ts';
import type { MatchSummary } from '../api/types.ts';
import { resultHeadline } from './runs.ts';

export class Headlines {
	map = $state<Record<string, string>>({});
	#asked = new Set<string>();

	want(runs: readonly MatchSummary[], limit = 40) {
		const todo = runs.filter((r) => !this.#asked.has(`${r.id}:${r.updated_at}`)).slice(0, limit);
		for (const r of todo) this.#asked.add(`${r.id}:${r.updated_at}`);
		const queue = [...todo];
		const worker = async () => {
			for (let r = queue.shift(); r; r = queue.shift()) {
				try {
					const m = await getMatch(r.id);
					this.map[r.id] = resultHeadline(m);
				} catch {
					// Leave the phase showing.
				}
			}
		};
		for (let i = 0; i < 4; i++) void worker();
	}
}
