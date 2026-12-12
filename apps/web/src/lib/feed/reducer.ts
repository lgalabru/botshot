// What the client holds for one match's feed, and how each message changes it
// (docs/api.md, "The feed"). Pure apart from one deliberate exception: tick data is appended to
// the arena series arrays in place, because a stage runs to thousands of steps across dozens of
// arenas and copying every array on every tick would be the most expensive thing the page did.
// Every change returns a new top-level state object with `version` bumped, so anything holding
// the arrays can redraw when the version moves.

import type {
	Doc,
	DocEvent,
	DocMessage,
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
/** The most doc events kept: a module game's snapshot carries the last 500. */
export const DOC_EVENT_LIMIT = 500;

export interface FeedState {
	/** The last `seq` applied, or null before the first snapshot. */
	seq: number | null;
	tier: FeedTier | null;
	seatId: SeatId | null;
	/** Set at the `spectator` tier: this browser's member of the crowd. */
	spectatorId: string | null;
	match: MatchView | MatchAdminView | null;
	live: Live | null;
	/** A module game's live document. Null for arena games and between stages without one. */
	doc: Doc | null;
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
	return { seq: null, tier: null, seatId: null, spectatorId: null, match: null, live: null, doc: null, events: [], version: 0, epoch: 0 };
}

/** Options for applying messages that are not from a live connection. */
export interface ApplyOptions {
	/** Replay: messages come from a file in order, so `seq` is not checked and a message before
	 *  the first snapshot is applied where it can be. */
	trustOrder?: boolean;
}

/** Appends events, dropping any whose id is already held (sent again around a reconnect), and
 *  keeps the newest `DOC_EVENT_LIMIT`. */
function appendDocEvents(held: DocEvent[], incoming: DocEvent[]): DocEvent[] {
	if (!incoming.length) return held;
	const lastId = held.length ? held[held.length - 1].id : -Infinity;
	const seen = new Set<number>();
	const fresh = incoming.filter((e) => {
		if (e.id <= lastId || seen.has(e.id)) return false;
		seen.add(e.id);
		return true;
	});
	if (!fresh.length) return held;
	const all = held.concat(fresh);
	return all.length > DOC_EVENT_LIMIT ? all.slice(all.length - DOC_EVENT_LIMIT) : all;
}

/** Folds one `doc` message into the held document. Pure: arrays that change are copied, so a
 *  component deriving from `doc.series.x` sees a new array. Null when the message cannot be
 *  applied (no document held, or one for another stage, and the message does not carry `public`
 *  to start a new one). */
export function foldDoc(doc: Doc | null, message: DocMessage): Doc | null {
	let base = doc;
	if (!base || base.stage !== message.stage) {
		// A message for a stage the client has no snapshot of can still start one, as long as it
		// carries the public part; otherwise the client needs a snapshot.
		if (message.public === undefined) return null;
		base = { stage: message.stage, clock_ms: 0, public: null, mine: null, admin: null, series: {}, events: [] };
	}
	let series = base.series;
	if (message.append) {
		series = { ...series };
		for (const [name, points] of Object.entries(message.append)) {
			if (!points?.length) continue;
			series[name] = (series[name] ?? []).concat(points);
		}
	}
	return {
		stage: message.stage,
		clock_ms: Math.max(base.stage === message.stage ? base.clock_ms : 0, message.clock_ms),
		public: message.public !== undefined ? message.public : base.public,
		mine: message.mine !== undefined ? message.mine : base.mine,
		admin: message.admin !== undefined ? message.admin : base.admin,
		series,
		events: message.events ? appendDocEvents(base.events, message.events) : base.events
	};
}

function capDocSnapshot(doc: Doc | null): Doc | null {
	if (!doc) return null;
	const events = doc.events ?? [];
	return {
		...doc,
		mine: doc.mine ?? null,
		admin: doc.admin ?? null,
		series: doc.series ?? {},
		events: events.length > DOC_EVENT_LIMIT ? events.slice(events.length - DOC_EVENT_LIMIT) : events
	};
}

function capEvents(events: LiveEvent[]): LiveEvent[] {
	return events.length > EVENT_LIMIT ? events.slice(events.length - EVENT_LIMIT) : events;
}

export function applyFeedMessage(
	state: FeedState,
	message: FeedMessage,
	options: ApplyOptions = {}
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
				// Servers from before module games send neither field.
				spectatorId: message.spectator_id ?? null,
				match: message.match,
				live: message.live,
				doc: capDocSnapshot(message.doc ?? null),
				events: capEvents([...(message.live?.events ?? [])]),
				version: state.version + 1,
				epoch: state.epoch + 1
			},
			outcome: { kind: 'applied' }
		};
	}

	if (!options.trustOrder && (state.seq == null || message.seq !== state.seq + 1)) {
		return { state, outcome: { kind: 'gap', expected: state.seq == null ? null : state.seq + 1, got: message.seq } };
	}

	switch (message.type) {
		case 'doc': {
			const doc = foldDoc(state.doc, message);
			if (!doc) {
				return { state, outcome: { kind: 'resync', reason: `doc for stage ${message.stage} without its snapshot` } };
			}
			return {
				state: { ...state, seq: message.seq, doc, version: state.version + 1 },
				outcome: { kind: 'applied' }
			};
		}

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
