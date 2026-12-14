// Which events are "moments": the ones that get a full-width banner, a confetti burst, or a
// marker on the replay scrubber. One vocabulary for both kinds of game: a module game's doc
// events (docs/platform.md, section 6) and an arena game's live events.

import type { DocEvent, LiveEvent } from '../api/types.ts';

/** `level`, `think`, `good`, `news`, `alert` and `hit` are for games' own moments: a price level
 *  going up, an agent's expensive decision, a bet that paid off, a news item that moved the
 *  market, a warning that something is about to happen, a seat that took a loss but plays on. */
export type MomentKind = 'stage' | 'eliminated' | 'winner' | 'ruling' | 'info' | 'level' | 'think' | 'good' | 'news' | 'alert' | 'hit';

export interface Moment {
	/** Stable across re-renders, so a moment is never shown twice. */
	id: string;
	kind: MomentKind;
	/** Big words: "STAGE START", "ELIMINATED", "WINNER". */
	title: string;
	subtitle: string;
	seatId: string | null;
	/** How long it holds the screen. */
	ms: number;
}

const DOC_KINDS: Record<string, MomentKind> = {
	stage_started: 'stage',
	eliminated: 'eliminated',
	bust: 'eliminated',
	knockout: 'eliminated',
	winner: 'winner',
	champion: 'winner'
};

const ARENA_KINDS: Record<string, MomentKind> = {
	segment_started: 'stage',
	knockout: 'eliminated'
};

const TITLE: Record<MomentKind, string> = {
	stage: 'Stage start',
	eliminated: 'Eliminated',
	winner: 'Winner',
	ruling: 'Ruling',
	info: '',
	level: 'Level up',
	think: '',
	good: '',
	news: 'News',
	alert: '',
	hit: ''
};

const HOLD: Record<MomentKind, number> = { stage: 2400, eliminated: 2600, winner: 4200, ruling: 2200, info: 2000, level: 2600, think: 2600, good: 2400, news: 2800, alert: 2600, hit: 2800 };

export function docMoment(event: DocEvent, seatName: (id: string | null) => string): Moment | null {
	const kind = DOC_KINDS[event.kind];
	if (!kind) return null;
	const who = event.seat_id ? seatName(event.seat_id) : '';
	return {
		id: `doc-${event.id}`,
		kind,
		title: TITLE[kind],
		subtitle: kind === 'stage' ? event.text : who || event.text,
		seatId: event.seat_id,
		ms: HOLD[kind]
	};
}

export function arenaMoment(event: LiveEvent, seatName: (id: string | null) => string): Moment | null {
	const kind = ARENA_KINDS[event.kind];
	if (!kind) return null;
	// A Stop Hunt break is announced in its own panel; only the legs are moments.
	if (event.kind === 'segment_started' && event.segment === 'break') return null;
	return {
		id: `arena-${event.id}`,
		kind,
		title: kind === 'eliminated' ? 'Knockout' : TITLE[kind],
		subtitle: kind === 'stage' ? event.text.replace(/\.$/, '') : seatName(event.seat_id) || event.text,
		seatId: event.seat_id,
		ms: HOLD[kind]
	};
}

/** Kinds that mark a place on the replay scrubber. */
export function markerKind(kind: string): MomentKind | null {
	return DOC_KINDS[kind] ?? ARENA_KINDS[kind] ?? (kind === 'stage_ended' || kind === 'segment_ended' ? 'info' : null);
}

/** The moments among `events` newer than `afterId`. When a burst arrives at once (a reconnect
 *  or a replay seek), only the last `max` are kept, so the screen does not replay history. */
export function freshMoments<E extends { id: number }>(
	events: E[],
	afterId: number,
	toMoment: (event: E) => Moment | null,
	max = 2
): Moment[] {
	const out: Moment[] = [];
	for (const e of events) {
		if (e.id <= afterId) continue;
		const m = toMoment(e);
		if (m) out.push(m);
	}
	return out.length > max ? out.slice(out.length - max) : out;
}
