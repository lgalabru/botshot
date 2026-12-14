// Sends an action as the viewer and keeps the game's refusal, so a console can say in its own
// words why it did not go through (the page's `act` would show a toast and return null).

import { act as post, describeFailure } from '../../api/client.ts';
import type { GameAction, Json } from '../../api/types.ts';
import { getAdminKey, seatFor, spectatorFor } from '../../credentials.ts';
import { refusalWords } from './view.ts';

export type Sent = { ok: true; result: Json } | { ok: false; message: string };

export async function sendAs(
	matchId: string,
	as: 'seat' | 'spectator' | 'admin',
	action: GameAction,
	fallback: (action: GameAction) => Promise<Json>
): Promise<Sent> {
	const token = as === 'seat' ? (seatFor(matchId)?.token ?? null) : as === 'spectator' ? (spectatorFor(matchId)?.token ?? null) : getAdminKey();
	if (!token && as !== 'admin') {
		const result = await fallback(action);
		return result == null ? { ok: false, message: 'It did not go through.' } : { ok: true, result };
	}
	try {
		return { ok: true, result: await post(matchId, action, token) };
	} catch (e) {
		return { ok: false, message: refusalWords(describeFailure(e)) };
	}
}
