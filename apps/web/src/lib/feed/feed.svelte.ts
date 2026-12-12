// A live feed as Svelte state. `data` is raw state: the reducer appends tick data in place and
// replaces the top-level object, so components react to `data` changing (and read
// `data.version`) without Svelte proxying thousands of numbers.

import type { FeedHello } from '../api/types.ts';
import { FeedClient, feedUrl, type FeedStatus } from './client.ts';
import { emptyFeedState, type FeedState } from './reducer.ts';

/** What a live view draws from: the live feed, or a replay playing through the same reducer. */
export interface FeedSource {
	readonly data: FeedState;
	readonly status: FeedStatus;
	readonly problem: string | null;
	reconnect(): void;
}

export class LiveFeed implements FeedSource {
	data: FeedState = $state.raw(emptyFeedState());
	status: FeedStatus = $state('connecting');
	problem: string | null = $state(null);
	private client: FeedClient;

	constructor(matchId: string, hello: () => FeedHello) {
		this.client = new FeedClient({
			url: feedUrl(window.location, matchId),
			hello,
			onChange: (data, status, problem) => {
				this.data = data;
				this.status = status;
				this.problem = problem;
			}
		});
		this.client.start();
	}

	reconnect(): void {
		this.client.reconnectNow();
	}

	close(): void {
		this.client.stop();
	}
}
