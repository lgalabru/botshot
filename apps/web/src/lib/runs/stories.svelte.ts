// Fetches each run's harness summary, a few at a time, and turns it into what happened in the
// run (story.ts). A run without a summary, or one that fails to load, simply has no story.

import { mediaUrl } from '../api/client.ts';
import type { MatchSummary } from '../api/types.ts';
import { storyOf, type StorySource } from './story.ts';
import { summaryOf } from './runs.ts';

export class Stories {
	map = $state<Record<string, string[]>>({});
	#asked = new Set<string>();

	want(runs: readonly MatchSummary[], limit = 60) {
		const todo = runs.filter((r) => summaryOf(r) && !this.#asked.has(r.id)).slice(0, limit);
		for (const r of todo) this.#asked.add(r.id);
		const queue = [...todo];
		const worker = async () => {
			for (let r = queue.shift(); r; r = queue.shift()) {
				try {
					const res = await fetch(mediaUrl(r.id, summaryOf(r)!.name));
					if (!res.ok) continue;
					const summary = (await res.json()) as StorySource;
					const story = storyOf({ ...summary, game: summary.game ?? r.game });
					if (story.length) this.map[r.id] = story;
				} catch {
					// No story for this one; the card still shows its headline.
				}
			}
		};
		for (let i = 0; i < 4; i++) void worker();
	}
}
