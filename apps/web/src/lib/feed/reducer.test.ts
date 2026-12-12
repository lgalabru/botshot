import { describe, expect, test } from 'bun:test';
import type { FeedMessage, LiveEvent } from '../api/types.ts';
import { live, match } from '../testing/fixtures.ts';
import { applyFeedMessage, emptyFeedState, EVENT_LIMIT, type FeedState } from './reducer.ts';

function snapshot(seq: number, overrides: Partial<Extract<FeedMessage, { type: 'snapshot' }>> = {}): FeedMessage {
	return { type: 'snapshot', seq, tier: 'public', seat_id: null, spectator_id: null, match: match(), live: live(), doc: null, ...overrides } as FeedMessage;
}

function event(id: number, text = `event ${id}`): LiveEvent {
	return {
		id,
		at: '2026-12-01T00:00:00Z',
		stage: 0,
		segment: 'heat',
		step: id,
		kind: 'decision',
		seat_id: null,
		arena_id: null,
		text,
		decision: null
	};
}

function tick(seq: number, step: number, overrides: Partial<Extract<FeedMessage, { type: 'tick' }>> = {}): FeedMessage {
	return {
		type: 'tick',
		seq,
		stage: 0,
		segment: 'heat',
		step,
		turn: 1,
		ticks: [
			{ arena_id: 'a1', step, status: 'running', mark: 101, bid: 100.9, ask: 101.1, equity: 10_050, position: 1, margin_ratio: null, resting: 0 },
			{ arena_id: 'a2', step, status: 'running', mark: 99, bid: 98.9, ask: 99.1, equity: 9_950, position: -1, margin_ratio: null, resting: 2 }
		],
		leaderboard: [{ seat_id: 'seat-a1', rank: 1, ranked: true, value: 0.005, spread: 0, knockouts: 0 }],
		...overrides
	};
}

function apply(state: FeedState, ...messages: FeedMessage[]) {
	let outcome = null;
	for (const message of messages) ({ state, outcome } = applyFeedMessage(state, message));
	return { state, outcome };
}

describe('snapshot', () => {
	test('replaces everything held', () => {
		const first = apply(emptyFeedState(), snapshot(1), tick(2, 3)).state;
		const fresh = snapshot(40, { tier: 'seat', seat_id: 's9', live: null, match: match({ phase: 'intermission' }) });
		const { state, outcome } = applyFeedMessage(first, fresh);
		expect(outcome).toEqual({ kind: 'applied' });
		expect(state.seq).toBe(40);
		expect(state.tier).toBe('seat');
		expect(state.seatId).toBe('s9');
		expect(state.live).toBeNull();
		expect(state.match?.phase).toBe('intermission');
		expect(state.events).toEqual([]);
		expect(state.epoch).toBe(first.epoch + 1);
	});
	test('is accepted whatever its seq, as the start of a connection', () => {
		const { outcome } = apply(emptyFeedState(), snapshot(1), snapshot(500));
		expect(outcome).toEqual({ kind: 'applied' });
	});
	test('takes its events from live', () => {
		const { state } = apply(emptyFeedState(), snapshot(1, { live: live({ events: [event(1), event(2)] }) }));
		expect(state.events.map((e) => e.id)).toEqual([1, 2]);
	});
});

describe('tick', () => {
	test('appends to each arena series and replaces the leaderboard', () => {
		const { state, outcome } = apply(emptyFeedState(), snapshot(1), tick(2, 3));
		expect(outcome).toEqual({ kind: 'applied' });
		const [a1, a2] = state.live!.arenas;
		expect(a1.series.step).toEqual([1, 2, 3]);
		expect(a1.series.mark.at(-1)).toBe(101);
		expect(a1.series.equity.at(-1)).toBe(10_050);
		expect(a2.series.position.at(-1)).toBe(-1);
		expect(a2.series.margin_ratio.at(-1)).toBeNull();
		expect(state.live!.step).toBe(3);
		expect(state.live!.leaderboard[0].value).toBe(0.005);
		expect(state.seq).toBe(2);
	});
	test('changes the version so charts redraw, but not the epoch', () => {
		const before = apply(emptyFeedState(), snapshot(1)).state;
		const after = applyFeedMessage(before, tick(2, 3)).state;
		expect(after.version).toBe(before.version + 1);
		expect(after.epoch).toBe(before.epoch);
		expect(after).not.toBe(before);
	});
	test('a step already held is not appended twice', () => {
		const { state } = apply(emptyFeedState(), snapshot(1), tick(2, 2));
		expect(state.live!.arenas[0].series.step).toEqual([1, 2]);
	});
	test('updates arena status, such as a knockout', () => {
		const t = tick(2, 3);
		if (t.type === 'tick') t.ticks[0].status = 'knocked_out';
		const { state } = apply(emptyFeedState(), snapshot(1), t);
		expect(state.live!.arenas[0].status).toBe('knocked_out');
	});
	test('a tick for another segment asks for a resync', () => {
		const { state, outcome } = apply(emptyFeedState(), snapshot(1), tick(2, 3, { segment: 'leg2' }));
		expect(outcome?.kind).toBe('resync');
		expect(state.seq).toBe(1);
	});
	test('a tick with no live stage asks for a resync', () => {
		const { outcome } = apply(emptyFeedState(), snapshot(1, { live: null }), tick(2, 3));
		expect(outcome?.kind).toBe('resync');
	});
	test('a tick for an unknown arena asks for a resync', () => {
		const t = tick(2, 3);
		if (t.type === 'tick') t.ticks[1].arena_id = 'zz';
		expect(apply(emptyFeedState(), snapshot(1), t).outcome?.kind).toBe('resync');
	});
});

describe('event and match', () => {
	test('events append in order', () => {
		const { state } = apply(
			emptyFeedState(),
			snapshot(1),
			{ type: 'event', seq: 2, event: event(7) },
			{ type: 'event', seq: 3, event: event(8) }
		);
		expect(state.events.map((e) => e.id)).toEqual([7, 8]);
	});
	test('the event list is capped, dropping the oldest', () => {
		let state = apply(emptyFeedState(), snapshot(1)).state;
		for (let i = 0; i < EVENT_LIMIT + 5; i++) {
			state = applyFeedMessage(state, { type: 'event', seq: 2 + i, event: event(i) }).state;
		}
		expect(state.events.length).toBe(EVENT_LIMIT);
		expect(state.events[0].id).toBe(5);
	});
	test('match replaces the match', () => {
		const { state } = apply(emptyFeedState(), snapshot(1), { type: 'match', seq: 2, match: match({ name: 'Renamed' }) });
		expect(state.match?.name).toBe('Renamed');
	});
});

describe('sequence', () => {
	test('a gap is reported and nothing is applied', () => {
		const held = apply(emptyFeedState(), snapshot(1)).state;
		const { state, outcome } = applyFeedMessage(held, tick(3, 3));
		expect(outcome).toEqual({ kind: 'gap', expected: 2, got: 3 });
		expect(state).toBe(held);
		expect(held.live!.arenas[0].series.step).toEqual([1, 2]);
	});
	test('a repeated seq is a gap too', () => {
		const held = apply(emptyFeedState(), snapshot(5)).state;
		expect(applyFeedMessage(held, { type: 'match', seq: 5, match: match() }).outcome.kind).toBe('gap');
	});
	test('anything before the first snapshot is a gap', () => {
		expect(applyFeedMessage(emptyFeedState(), { type: 'match', seq: 1, match: match() }).outcome).toEqual({
			kind: 'gap',
			expected: null,
			got: 1
		});
	});
	test('an error is passed on and changes nothing', () => {
		const held = apply(emptyFeedState(), snapshot(1)).state;
		const { state, outcome } = applyFeedMessage(held, { type: 'error', code: 'not_found', message: 'No such match' });
		expect(state).toBe(held);
		expect(outcome).toEqual({ kind: 'error', code: 'not_found', message: 'No such match' });
	});
});

// --- Module games: the live document -------------------------------------------------------

import type { Doc, DocEvent } from '../api/types.ts';
import { DOC_EVENT_LIMIT, foldDoc } from './reducer.ts';

function docEvent(id: number, kind = 'fill'): DocEvent {
	return { id, at_ms: id * 100, kind, text: `${kind} ${id}`, seat_id: null, data: null, private: false };
}

function baseDoc(partial: Partial<Doc> = {}): Doc {
	return { stage: 0, clock_ms: 1000, public: { n: 1 }, mine: { me: 1 }, admin: null, series: { price: [[0, 100]] }, events: [docEvent(1)], ...partial };
}

const docSnapshot = (seq: number, doc: Doc | null, extra: Partial<Extract<FeedMessage, { type: 'snapshot' }>> = {}) =>
	snapshot(seq, { live: null, doc, ...extra });

describe('doc', () => {
	test('a snapshot carries the doc and the spectator id', () => {
		const { state } = apply(emptyFeedState(), docSnapshot(1, baseDoc(), { tier: 'spectator', spectator_id: 'sp1' }));
		expect(state.doc?.public).toEqual({ n: 1 });
		expect(state.tier).toBe('spectator');
		expect(state.spectatorId).toBe('sp1');
		expect(state.live).toBeNull();
	});
	test('a snapshot from an older server without the new fields still applies', () => {
		const old = { type: 'snapshot', seq: 1, tier: 'public', seat_id: null, match: match(), live: live() } as unknown as FeedMessage;
		const { state, outcome } = applyFeedMessage(emptyFeedState(), old);
		expect(outcome).toEqual({ kind: 'applied' });
		expect(state.doc).toBeNull();
		expect(state.spectatorId).toBeNull();
	});
	test('replaces public, mine and admin when present and keeps them when absent', () => {
		const start = apply(emptyFeedState(), docSnapshot(1, baseDoc())).state;
		const { state } = apply(start, { type: 'doc', seq: 2, stage: 0, clock_ms: 1100, public: { n: 2 } });
		expect(state.doc?.public).toEqual({ n: 2 });
		expect(state.doc?.mine).toEqual({ me: 1 });
		expect(state.doc?.clock_ms).toBe(1100);
		const next = apply(state, { type: 'doc', seq: 3, stage: 0, clock_ms: 1200, mine: null, admin: { secret: true } }).state;
		expect(next.doc?.mine).toBeNull();
		expect(next.doc?.admin).toEqual({ secret: true });
		expect(next.doc?.public).toEqual({ n: 2 });
	});
	test('appends series and events, as new arrays', () => {
		const start = apply(emptyFeedState(), docSnapshot(1, baseDoc())).state;
		const before = start.doc!.series.price;
		const { state } = apply(start, { type: 'doc', seq: 2, stage: 0, clock_ms: 1100, append: { price: [[1, 101]], volume: [[1, 5]] }, events: [docEvent(2)] });
		expect(state.doc?.series.price).toEqual([[0, 100], [1, 101]]);
		expect(state.doc?.series.volume).toEqual([[1, 5]]);
		expect(state.doc?.series.price).not.toBe(before);
		expect(before).toEqual([[0, 100]]);
		expect(state.doc?.events.map((e) => e.id)).toEqual([1, 2]);
	});
	test('drops events already held (sent again around a reconnect)', () => {
		const start = apply(emptyFeedState(), docSnapshot(1, baseDoc({ events: [docEvent(1), docEvent(2)] }))).state;
		const { state } = apply(start, { type: 'doc', seq: 2, stage: 0, clock_ms: 1100, events: [docEvent(2), docEvent(3), docEvent(3)] });
		expect(state.doc?.events.map((e) => e.id)).toEqual([1, 2, 3]);
	});
	test(`keeps the newest ${DOC_EVENT_LIMIT} events`, () => {
		let state = apply(emptyFeedState(), docSnapshot(1, baseDoc({ events: [] }))).state;
		const many = Array.from({ length: DOC_EVENT_LIMIT + 20 }, (_, i) => docEvent(i + 1));
		state = apply(state, { type: 'doc', seq: 2, stage: 0, clock_ms: 0, events: many }).state;
		expect(state.doc?.events.length).toBe(DOC_EVENT_LIMIT);
		expect(state.doc?.events[0].id).toBe(21);
	});
	test('a doc before any snapshot is a gap; a doc for another stage without public asks for a snapshot', () => {
		expect(apply(emptyFeedState(), { type: 'doc', seq: 1, stage: 0, clock_ms: 0, public: {} }).outcome).toMatchObject({ kind: 'gap' });
		const start = apply(emptyFeedState(), docSnapshot(1, baseDoc())).state;
		expect(apply(start, { type: 'doc', seq: 2, stage: 1, clock_ms: 0, mine: {} }).outcome).toMatchObject({ kind: 'resync' });
	});
	test('a doc for a new stage that carries public starts a fresh document', () => {
		const start = apply(emptyFeedState(), docSnapshot(1, baseDoc())).state;
		const { state, outcome } = apply(start, { type: 'doc', seq: 2, stage: 1, clock_ms: 50, public: { n: 9 } });
		expect(outcome).toEqual({ kind: 'applied' });
		expect(state.doc).toEqual({ stage: 1, clock_ms: 50, public: { n: 9 }, mine: null, admin: null, series: {}, events: [] });
	});
	test('a seq gap asks for a reconnect, and the snapshot after it replaces the doc', () => {
		const start = apply(emptyFeedState(), docSnapshot(1, baseDoc()), { type: 'doc', seq: 2, stage: 0, clock_ms: 1100, append: { price: [[1, 101]] } }).state;
		const gap = apply(start, { type: 'doc', seq: 4, stage: 0, clock_ms: 1300, public: { n: 4 } });
		expect(gap.outcome).toMatchObject({ kind: 'gap', expected: 3, got: 4 });
		expect(gap.state).toBe(start);
		const fresh = baseDoc({ clock_ms: 1300, public: { n: 4 }, series: { price: [[0, 100], [1, 101], [2, 102]] }, events: [docEvent(1), docEvent(2)] });
		const { state } = apply(gap.state, docSnapshot(1, fresh), { type: 'doc', seq: 2, stage: 0, clock_ms: 1400, append: { price: [[3, 103]] }, events: [docEvent(2), docEvent(3)] });
		expect(state.doc?.series.price.length).toBe(4);
		expect(state.doc?.events.map((e) => e.id)).toEqual([1, 2, 3]);
		expect(state.epoch).toBe(start.epoch + 1);
	});
	test('trustOrder applies messages without checking seq (replay)', () => {
		const start = apply(emptyFeedState(), docSnapshot(1, baseDoc())).state;
		const { outcome } = applyFeedMessage(start, { type: 'doc', seq: 99, stage: 0, clock_ms: 1, public: {} }, { trustOrder: true });
		expect(outcome).toEqual({ kind: 'applied' });
	});
	test('foldDoc never moves the clock backwards within a stage', () => {
		expect(foldDoc(baseDoc({ clock_ms: 500 }), { type: 'doc', seq: 1, stage: 0, clock_ms: 400 })?.clock_ms).toBe(500);
	});
});
