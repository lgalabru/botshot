import { describe, expect, test } from 'bun:test';
import type { FeedMessage } from '../api/types.ts';
import { live, match } from '../testing/fixtures.ts';
import { backoffDelay, FeedClient, feedUrl, type FeedStatus, type MinimalSocket } from './client.ts';
import type { FeedState } from './reducer.ts';

class FakeSocket implements MinimalSocket {
	readyState = 0;
	onopen: ((ev: unknown) => void) | null = null;
	onmessage: ((ev: { data: unknown }) => void) | null = null;
	onclose: ((ev: unknown) => void) | null = null;
	onerror: ((ev: unknown) => void) | null = null;
	sent: string[] = [];
	closed = false;
	constructor(readonly url: string) {}
	send(data: string) {
		this.sent.push(data);
	}
	close() {
		this.closed = true;
	}
	open() {
		this.readyState = 1;
		this.onopen?.({});
	}
	receive(message: FeedMessage) {
		this.onmessage?.({ data: JSON.stringify(message) });
	}
	drop() {
		this.onclose?.({});
	}
}

function harness() {
	const sockets: FakeSocket[] = [];
	const timers: { fn: () => void; ms: number }[] = [];
	const seen: { state: FeedState; status: FeedStatus; problem: string | null }[] = [];
	const client = new FeedClient({
		url: 'ws://host/api/matches/m1/feed',
		hello: () => ({ type: 'hello', token: 'seat-token' }),
		onChange: (state, status, problem) => seen.push({ state, status, problem }),
		createSocket: (url) => {
			const socket = new FakeSocket(url);
			sockets.push(socket);
			return socket;
		},
		random: () => 1,
		setTimer: (fn, ms) => timers.push({ fn, ms }),
		clearTimer: () => {}
	});
	return { client, sockets, timers, seen, last: () => seen[seen.length - 1] };
}

const snapshot = (seq: number): FeedMessage => ({
	type: 'snapshot',
	seq,
	tier: 'seat',
	seat_id: 's1',
	spectator_id: null,
	match: match(),
	live: live(),
	doc: null
});

describe('FeedClient', () => {
	test('sends the hello first and is live after the snapshot', () => {
		const h = harness();
		h.client.start();
		h.sockets[0].open();
		expect(JSON.parse(h.sockets[0].sent[0])).toEqual({ type: 'hello', token: 'seat-token' });
		h.sockets[0].receive(snapshot(1));
		expect(h.last().status).toBe('live');
		expect(h.last().state.seatId).toBe('s1');
	});

	test('a gap in seq reconnects at once for a fresh snapshot', () => {
		const h = harness();
		h.client.start();
		h.sockets[0].open();
		h.sockets[0].receive(snapshot(1));
		h.sockets[0].receive({ type: 'match', seq: 3, match: match() });
		expect(h.sockets[0].closed).toBe(true);
		expect(h.sockets.length).toBe(2);
		expect(h.last().status).toBe('reconnecting');
		// The held state stays on screen until the new snapshot replaces it.
		expect(h.last().state.seq).toBe(1);
		h.sockets[1].open();
		h.sockets[1].receive(snapshot(9));
		expect(h.last().status).toBe('live');
		expect(h.last().state.seq).toBe(9);
	});

	test('a dropped socket reconnects with growing delays, reset once live again', () => {
		const h = harness();
		h.client.start();
		h.sockets[0].drop();
		expect(h.last().status).toBe('reconnecting');
		expect(h.timers.map((t) => t.ms)).toEqual([500]);
		h.timers[0].fn();
		h.sockets[1].drop();
		h.timers[1].fn();
		h.sockets[2].drop();
		expect(h.timers.map((t) => t.ms)).toEqual([500, 1000, 2000]);
		h.timers[2].fn();
		h.sockets[3].open();
		h.sockets[3].receive(snapshot(1));
		h.sockets[3].drop();
		expect(h.timers.at(-1)!.ms).toBe(500);
	});

	test('a refused credential or missing match stops for good', () => {
		const h = harness();
		h.client.start();
		h.sockets[0].open();
		h.sockets[0].receive({ type: 'error', code: 'not_found', message: 'No such match' });
		expect(h.last().status).toBe('stopped');
		expect(h.last().problem).toBe('No such match');
		h.sockets[0].drop();
		expect(h.timers.length).toBe(0);
	});

	test('other errors are shown and the following close reconnects', () => {
		const h = harness();
		h.client.start();
		h.sockets[0].open();
		h.sockets[0].receive({ type: 'error', code: 'internal', message: 'Restarting' });
		expect(h.last().problem).toBe('Restarting');
		h.sockets[0].drop();
		expect(h.last().status).toBe('reconnecting');
		expect(h.timers.length).toBe(1);
	});

	test('stop closes the socket and cancels reconnecting', () => {
		const h = harness();
		h.client.start();
		h.client.stop();
		expect(h.sockets[0].closed).toBe(true);
		h.sockets[0].drop();
		expect(h.timers.length).toBe(0);
	});
});

describe('backoffDelay and feedUrl', () => {
	test('doubles to a ceiling of ten seconds, with jitter down to half', () => {
		expect([0, 1, 2, 3, 4, 5, 9].map((n) => backoffDelay(n, () => 1))).toEqual([500, 1000, 2000, 4000, 8000, 10000, 10000]);
		expect(backoffDelay(0, () => 0)).toBe(250);
	});
	test('follows the page scheme', () => {
		expect(feedUrl({ protocol: 'https:', host: 'x.test' }, 'a b')).toBe('wss://x.test/api/matches/a%20b/feed');
		expect(feedUrl({ protocol: 'http:', host: 'localhost:5173' }, 'm1')).toBe('ws://localhost:5173/api/matches/m1/feed');
	});
});
