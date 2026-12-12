// What the client holds for one match's feed, and how each message changes it
// (docs/api.md, "The feed"). Pure apart from one deliberate exception: tick data is appended to
// the arena series arrays in place, because a stage runs to thousands of steps across dozens of
// arenas and copying every array on every tick would be the most expensive thing the page did.
// Every change returns a new top-level state object with `version` bumped, so anything holding
// the arrays can redraw when the version moves.

import type {
	ErrorCode,
	FeedMessage,
	FeedTier,
	Live,
	LiveEvent,
	MatchAdminView,
	MatchView,
	SeatId
} from '../api/types.ts';

/** The most events kept on the client. The server caps the snapshot's list too. */
export const EVENT_LIMIT = 300;

export interface FeedState {
	/** The last `seq` applied, or null before the first snapshot. */
	seq: number | null;
	tier: FeedTier | null;
	seatId: SeatId | null;
	match: MatchView | MatchAdminView | null;
	live: Live | null;
	/** The live event list, oldest first. Kept apart from `live` so it survives a stage ending. */
	events: LiveEvent[];
	/** Rises on every applied message. */
	version: number;
	/** Rises on every snapshot: the set of arenas may have changed, so charts rebuild. */
	epoch: number;
}

export type FeedOutcome =
	| { kind: 'applied' }
	/** A message is missing, or arrived before any snapshot: reconnect for a fresh snapshot. */
	| { kind: 'gap'; expected: number | null; got: number }
	/** The message does not fit what is held (a tick for a stage or segment the client has no
	 *  snapshot of). Also answered by reconnecting. */
	| { kind: 'resync'; reason: string }
	| { kind: 'error'; code: ErrorCode; message: string };

export function emptyFeedState(): FeedState {
	return { seq: null, tier: null, seatId: null, match: null, live: null, events: [], version: 0, epoch: 0 };
}

function capEvents(events: LiveEvent[]): LiveEvent[] {
	return events.length > EVENT_LIMIT ? events.slice(events.length - EVENT_LIMIT) : events;
}

export function applyFeedMessage(
	state: FeedState,
	message: FeedMessage
): { state: FeedState; outcome: FeedOutcome } {
	if (message.type === 'error') {
		return { state, outcome: { kind: 'error', code: message.code, message: message.message } };
	}

	if (message.type === 'snapshot') {
		return {
			state: {
				seq: message.seq,
				tier: message.tier,
				seatId: message.seat_id,
				match: message.match,
				live: message.live,
				events: capEvents([...(message.live?.events ?? [])]),
				version: state.version + 1,
				epoch: state.epoch + 1
			},
			outcome: { kind: 'applied' }
		};
	}

	if (state.seq == null || message.seq !== state.seq + 1) {
		return { state, outcome: { kind: 'gap', expected: state.seq == null ? null : state.seq + 1, got: message.seq } };
	}

	switch (message.type) {
		case 'match':
			return {
				state: { ...state, seq: message.seq, match: message.match, version: state.version + 1 },
				outcome: { kind: 'applied' }
			};

		case 'event': {
			const events = capEvents([...state.events, message.event]);
			return {
				state: { ...state, seq: message.seq, events, version: state.version + 1 },
				outcome: { kind: 'applied' }
			};
		}

		case 'tick': {
			const live = state.live;
			if (!live || live.stage !== message.stage || live.segment !== message.segment) {
				return {
					state,
					outcome: { kind: 'resync', reason: `tick for stage ${message.stage} ${message.segment} without its snapshot` }
				};
			}
			const arenas = new Map(live.arenas.map((arena) => [arena.id, arena]));
			for (const tick of message.ticks) {
				const arena = arenas.get(tick.arena_id);
				if (!arena) {
					return { state, outcome: { kind: 'resync', reason: `tick for unknown arena ${tick.arena_id}` } };
				}
				arena.status = tick.status;
				const series = arena.series;
				const last = series.step.length ? series.step[series.step.length - 1] : -Infinity;
				// A step already held (sent again around a reconnect) is not drawn twice.
				if (tick.step <= last) continue;
				series.step.push(tick.step);
				series.mark.push(tick.mark);
				series.equity.push(tick.equity);
				series.position.push(tick.position);
				series.margin_ratio.push(tick.margin_ratio);
			}
			const nextLive: Live = {
				...live,
				step: message.step,
				turn: message.turn,
				leaderboard: message.leaderboard
			};
			return {
				state: { ...state, seq: message.seq, live: nextLive, version: state.version + 1 },
				outcome: { kind: 'applied' }
			};
		}
	}
}
