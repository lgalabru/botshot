// Builds the `act` a game's live view is handed (docs/platform.md, section 5). It never rejects:
// a refused action becomes a toast and resolves to null, so a game that forgets to catch cannot
// cause an unhandled rejection. A screen that shows the refusal where the person is looking (a
// console) passes `onError` and gets the words instead of the toast. During a replay it does
// nothing.

import { act as send, admin, describeFailure, uploadLive } from '../api/client.ts';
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

/** What a live upload came back with: the game's answer, or why it was refused, in one line. */
export type UploadOutcome = { ok: true; result: Json } | { ok: false; error: string };

/** Sends a file to a live slot while a stage runs (docs/platform.md, section 5). `seatId` names
 *  the seat when an organizer uploads for one. It never rejects: the caller shows the refusal
 *  where the file was dropped, so it is not also a toast. */
export type Upload = (slot: string, file: File, seatId?: string | null) => Promise<UploadOutcome>;

/** A seat uploads with its token; an organizer (`organizer: true`) with its key, or none when the
 *  server knows it, through the organizers' route for the named seat. */
export function makeUpload(matchId: string, token: string | null, options: { replay?: boolean; organizer?: boolean } = {}): Upload {
	return async (slot, file, seatId) => {
		if (options.replay) return { ok: false, error: 'A replay cannot upload.' };
		try {
			if (options.organizer) {
				if (!seatId) return { ok: false, error: 'Pick the seat to upload for.' };
				return { ok: true, result: (await admin.upload(token, matchId, seatId, slot, file))?.result ?? null };
			}
			return { ok: true, result: await uploadLive(matchId, slot, file, token) };
		} catch (error) {
			return { ok: false, error: describeFailure(error) };
		}
	};
}

/** For views with nobody to upload as. */
export const noUpload: Upload = async () => ({ ok: false, error: 'Only a seat in this match can upload.' });
