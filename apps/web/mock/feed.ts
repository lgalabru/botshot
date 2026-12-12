// The mock's live feed: one hub per match, three tiers (docs/api.md, "The feed").

import type { ServerWebSocket } from 'bun';
import type { FeedHello, FeedMessage, FeedTier, LiveEvent, MatchView, SeatId } from '../src/lib/api/types.ts';
import { adminView, findByToken, getMatch, listeners, view, type MockMatch } from './store.ts';
import { MockError } from './util.ts';

export interface SocketData {
	matchId: string;
	tier: FeedTier | null;
	seatId: SeatId | null;
}

export type FeedSocket = ServerWebSocket<SocketData>;

const hubs = new Map<string, Set<FeedSocket>>();
const seqs = new Map<string, number>();

let adminKey: string | null = null;
export function setAdminKey(key: string | null): void {
	adminKey = key;
}

function nextSeq(matchId: string): number {
	const seq = (seqs.get(matchId) ?? 0) + 1;
	seqs.set(matchId, seq);
	return seq;
}

function matchFor(m: MockMatch, ws: FeedSocket): MatchView {
	return ws.data.tier === 'admin' ? adminView(m) : view(m);
}

/** Removes what a tier may not see: decision memos and raw answers belong to their own seat and
 *  to organizers. */
function eventFor(event: LiveEvent, ws: FeedSocket): LiveEvent {
	if (!event.decision) return event;
	if (ws.data.tier === 'admin' || (ws.data.tier === 'seat' && ws.data.seatId === event.seat_id)) return event;
	const { memo: _memo, raw: _raw, ...rest } = event.decision;
	return { ...event, decision: rest };
}

function send(ws: FeedSocket, message: FeedMessage): void {
	ws.send(JSON.stringify(message));
}

function snapshotFor(m: MockMatch, ws: FeedSocket, seq: number): FeedMessage {
	const live = m.live
		? { ...m.live, events: m.live.events.map((e) => eventFor(e, ws)) }
		: null;
	return { type: 'snapshot', seq, tier: ws.data.tier!, seat_id: ws.data.seatId, match: matchFor(m, ws), live };
}

function clients(matchId: string): FeedSocket[] {
	return [...(hubs.get(matchId) ?? [])].filter((ws) => ws.data.tier != null);
}

export function broadcastTick(m: MockMatch, tick: Omit<Extract<FeedMessage, { type: 'tick' }>, 'type' | 'seq'>): void {
	const seq = nextSeq(m.id);
	const text = JSON.stringify({ type: 'tick', seq, ...tick } satisfies FeedMessage);
	for (const ws of clients(m.id)) ws.send(text);
}

listeners.match = (m) => {
	const seq = nextSeq(m.id);
	for (const ws of clients(m.id)) send(ws, { type: 'match', seq, match: matchFor(m, ws) });
};

listeners.snapshot = (m) => {
	const seq = nextSeq(m.id);
	for (const ws of clients(m.id)) send(ws, snapshotFor(m, ws, seq));
};

listeners.event = (m: MockMatch, event: LiveEvent) => {
	const seq = nextSeq(m.id);
	for (const ws of clients(m.id)) send(ws, { type: 'event', seq, event: eventFor(event, ws) });
};

export const feedHandlers = {
	open(ws: FeedSocket) {
		let set = hubs.get(ws.data.matchId);
		if (!set) hubs.set(ws.data.matchId, (set = new Set()));
		set.add(ws);
	},
	message(ws: FeedSocket, raw: string | Buffer) {
		if (ws.data.tier != null) return;
		let hello: FeedHello;
		try {
			hello = JSON.parse(String(raw));
			if (hello?.type !== 'hello') throw new Error('not a hello');
		} catch {
			send(ws, { type: 'error', code: 'bad_request', message: 'The first message must be a hello.' });
			ws.close(1008);
			return;
		}
		let m: MockMatch;
		try {
			m = getMatch(ws.data.matchId);
		} catch (error) {
			send(ws, { type: 'error', code: 'not_found', message: error instanceof MockError ? error.message : 'No such match.' });
			ws.close(1008);
			return;
		}
		const token = hello.token ?? null;
		if (token && adminKey && token === adminKey) {
			ws.data.tier = 'admin';
		} else if (token) {
			const found = findByToken(token);
			if (!found || found.m !== m) {
				send(ws, { type: 'error', code: 'unauthorized', message: 'That token does not belong to this match.' });
				ws.close(1008);
				return;
			}
			ws.data.tier = 'seat';
			ws.data.seatId = found.seatId;
		} else if (hello.as === 'admin' && adminKey == null) {
			ws.data.tier = 'admin';
		} else {
			ws.data.tier = 'public';
		}
		if (m.phase === 'draft' && ws.data.tier !== 'admin') {
			send(ws, { type: 'error', code: 'not_found', message: 'No such match.' });
			ws.close(1008);
			return;
		}
		send(ws, snapshotFor(m, ws, seqs.get(m.id) ?? 0));
	},
	close(ws: FeedSocket) {
		hubs.get(ws.data.matchId)?.delete(ws);
	}
};
