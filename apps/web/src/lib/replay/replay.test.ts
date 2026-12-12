import { describe, expect, test } from 'bun:test';
import type { DocEvent, FeedMessage, ReplayLine } from '../api/types.ts';
import { live, match } from '../testing/fixtures.ts';
import { parseReplay, ReplayClock, ReplayEngine, replayMarkers, replayParams } from './replay.ts';

const ev = (id: number, kind = 'fill'): DocEvent => ({ id, at_ms: id, kind, text: `${kind} ${id}`, seat_id: null, data: null, private: false });

function moduleReplay(): string {
	const snapshot: FeedMessage = {
		type: 'snapshot',
		seq: 1,
		tier: 'public',
		seat_id: null,
		spectator_id: null,
		match: match({ game: 'sandbox' }),
		live: null,
		doc: { stage: 0, clock_ms: 0, public: { n: 0 }, mine: null, admin: null, series: { p: [[0, 1]] }, events: [ev(1, 'stage_started')] }
	};
	const lines: ReplayLine[] = [{ t: 0, msg: snapshot }];
	for (let i = 1; i <= 10; i++) {
		lines.push({ t: i * 1000, msg: { type: 'doc', seq: i + 1, stage: 0, clock_ms: i * 1000, public: { n: i }, append: { p: [[i, i]] }, events: i === 5 ? [ev(2, 'eliminated')] : [] } });
	}
	const header = { match_id: 'm1', game: 'sandbox', tier: 'public', duration_ms: 10_000, messages: lines.length };
	return [header, ...lines].map((l) => JSON.stringify(l)).join('\n') + '\n';
}

function arenaReplay(): string {
	const snapshot: FeedMessage = { type: 'snapshot', seq: 7, tier: 'public', seat_id: null, spectator_id: null, match: match(), live: live(), doc: null };
	const tick = (seq: number, step: number): FeedMessage => ({
		type: 'tick',
		seq,
		stage: 0,
		segment: 'heat',
		step,
		turn: 1,
		ticks: [
			{ arena_id: 'a1', step, status: 'running', mark: 100 + step, bid: 0, ask: 0, equity: 10_000, position: 0, margin_ratio: null, resting: 0 },
			{ arena_id: 'a2', step, status: 'running', mark: 100 - step, bid: 0, ask: 0, equity: 10_000, position: 0, margin_ratio: null, resting: 0 }
		],
		leaderboard: []
	});
	const lines: ReplayLine[] = [
		{ t: 0, msg: snapshot },
		{ t: 500, msg: tick(8, 3) },
		{ t: 1000, msg: tick(9, 4) },
		{ t: 1500, msg: { type: 'event', seq: 10, event: { id: 1, at: '', stage: 0, segment: 'heat', step: 4, kind: 'knockout', seat_id: 's', arena_id: 'a1', text: 'Knocked out', decision: null } } },
		{ t: 2000, msg: tick(11, 5) }
	];
	return [{ match_id: 'm1', game: 'fine_print', tier: 'public', duration_ms: 2000, messages: lines.length }, ...lines].map((l) => JSON.stringify(l)).join('\n');
}

describe('parseReplay', () => {
	test('reads the header and frames, skipping damaged lines', () => {
		const text = moduleReplay().replace('\n', '\n{not json\n\n');
		const file = parseReplay(text);
		expect(file.header.match_id).toBe('m1');
		expect(file.frames.length).toBe(11);
		expect(file.duration).toBe(10_000);
	});
	test('refuses an empty file or one with no header', () => {
		expect(() => parseReplay('')).toThrow();
		expect(() => parseReplay('[1,2]\n')).toThrow();
	});
	test('markers for stage starts and eliminations', () => {
		const marks = replayMarkers(parseReplay(moduleReplay()));
		expect(marks.map((m) => [m.t, m.kind])).toEqual([[5000, 'eliminated']]);
		expect(replayMarkers(parseReplay(arenaReplay())).map((m) => m.kind)).toEqual(['eliminated']);
	});
});

describe('ReplayEngine on a module game', () => {
	test('plays forward through the reducer', () => {
		const engine = new ReplayEngine(parseReplay(moduleReplay()));
		engine.advanceTo(0);
		expect(engine.state.doc?.public).toEqual({ n: 0 });
		engine.advanceTo(3500);
		expect(engine.state.doc?.public).toEqual({ n: 3 });
		expect(engine.state.doc?.series.p.length).toBe(4);
	});
	test('seeking back resets and fast-forwards to the same state as playing there', () => {
		const a = new ReplayEngine(parseReplay(moduleReplay()));
		a.advanceTo(9000);
		a.advanceTo(4000);
		const b = new ReplayEngine(parseReplay(moduleReplay()));
		b.advanceTo(4000);
		expect(a.state.doc).toEqual(b.state.doc);
		expect(a.state.doc?.series.p.length).toBe(5);
		expect(a.state.doc?.events.map((e) => e.kind)).toEqual(['stage_started']);
	});
	test('stops at the end', () => {
		const engine = new ReplayEngine(parseReplay(moduleReplay()));
		engine.advanceTo(99_999);
		expect(engine.ended).toBe(true);
		expect(engine.state.doc?.public).toEqual({ n: 10 });
	});
});

describe('ReplayEngine on an arena game', () => {
	test('ticks append to the series, and a seek does not append twice', () => {
		const engine = new ReplayEngine(parseReplay(arenaReplay()));
		engine.advanceTo(2000);
		expect(engine.state.live?.arenas[0].series.step).toEqual([1, 2, 3, 4, 5]);
		expect(engine.state.events.map((e) => e.kind)).toEqual(['knockout']);
		engine.seek(1000);
		expect(engine.state.live?.arenas[0].series.step).toEqual([1, 2, 3, 4]);
		expect(engine.state.events).toEqual([]);
		engine.advanceTo(2000);
		expect(engine.state.live?.arenas[0].series.step).toEqual([1, 2, 3, 4, 5]);
	});
});

describe('ReplayClock', () => {
	test('advances at its speed while playing and holds while paused', () => {
		let now = 0;
		const clock = new ReplayClock(60_000, () => now);
		expect(clock.current()).toBe(0);
		clock.play();
		now = 1000;
		expect(clock.current()).toBe(1000);
		clock.setSpeed(8);
		now = 2000;
		expect(clock.current()).toBe(9000);
		clock.pause();
		now = 50_000;
		expect(clock.current()).toBe(9000);
	});
	test('seeks, clamps to the length, and plays again from the start once ended', () => {
		let now = 0;
		const clock = new ReplayClock(10_000, () => now);
		clock.seek(25_000);
		expect(clock.current()).toBe(10_000);
		clock.play();
		expect(clock.current()).toBe(0);
		clock.seek(4000);
		now = 500;
		expect(clock.current()).toBe(4500);
	});
});

describe('deep links', () => {
	test('reads replay, t, speed, autoplay and tier', () => {
		expect(replayParams(new URLSearchParams('replay=1&t=42&speed=8&autoplay=1'))).toEqual({ replay: true, t: 42_000, speed: 8, autoplay: true, admin: false });
		expect(replayParams(new URLSearchParams('speed=3&t=-2&tier=admin'))).toEqual({ replay: false, t: 0, speed: 1, autoplay: false, admin: true });
	});
});
