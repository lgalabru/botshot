// Builds the `act` a game's live view is handed (docs/platform.md, section 5). It never rejects:
// a refused action becomes a toast and resolves to null, so a game that forgets to catch cannot
// cause an unhandled rejection. A screen that shows the refusal where the person is looking (a
// console) passes `onError` and gets the words instead of the toast. During a replay it does
// nothing.

import { act as send, describeFailure } from '../api/client.ts';
import type { GameAction, Json } from '../api/types.ts';
import { toast } from '../components/toast.ts';

export interface ActOptions {
	/** Told the refusal's words instead of a toast. */
	onError?: (text: string) => void;
}

export type Act = (action: GameAction, options?: ActOptions) => Promise<Json>;

export function makeAct(matchId: string, token: string | null, options: { replay?: boolean; notify?: (text: string) => void } = {}): Act {
	const notify = options.notify ?? ((text: string) => toast(text, 'bad'));
	return async (action, call) => {
		if (options.replay) return null;
		try {
			return await send(matchId, action, token);
		} catch (error) {
			(call?.onError ?? notify)(describeFailure(error));
			return null;
		}
	};
}

/** For views with nobody to act as (a spectator outside the crowd): explains instead of sending. */
export const watchOnly: Act = async () => {
	toast('Join the crowd to take part.', 'info');
	return null;
};
